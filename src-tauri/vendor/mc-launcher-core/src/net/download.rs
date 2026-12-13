//! Download plans and execution.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Mutex, OnceLock,
    },
};

use crate::{
    io::hash::sha1_file,
    progress::{ProgressEvent, ProgressReporter, SkipReason},
    LauncherError, Result,
};

/// Supported checksum validation methods for downloaded files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checksum {
    /// SHA-1 checksum.
    Sha1(String),
    /// SHA-256 checksum.
    Sha256(String),
    /// URL of a `.sha1` file (as served next to Maven artifacts). The hash is
    /// fetched right before the download; if it cannot be fetched the file is
    /// only checked for being non-empty.
    RemoteSha1(String),
}

/// One file download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadTask {
    /// Source URL.
    pub url: String,
    /// Destination path.
    pub destination: PathBuf,
    /// Optional checksum used for skip and validation decisions.
    pub checksum: Option<Checksum>,
    /// Human-readable task label reported in progress events.
    pub label: String,
}

/// A batch of download tasks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DownloadPlan {
    /// Tasks to execute in order.
    pub tasks: Vec<DownloadTask>,
}

/// Returns whether an existing destination file can be reused.
///
/// # Errors
///
/// Returns [`crate::LauncherError`] if checksum calculation fails.
pub fn should_skip_existing(task: &DownloadTask) -> Result<bool> {
    if !task.destination.is_file() {
        return Ok(false);
    }

    match &task.checksum {
        Some(Checksum::Sha1(expected)) => Ok(sha1_file(&task.destination)? == *expected),
        Some(Checksum::Sha256(_)) => Ok(false),
        // Remote hashes are resolved in `execute_plan`; without a resolved
        // hash only reject empty files.
        Some(Checksum::RemoteSha1(_)) | None => Ok(task.destination.metadata()?.len() > 0),
    }
}

/// Fetches a Maven-style `.sha1` file and returns the lowercase hex hash.
fn fetch_remote_sha1(client: &reqwest::blocking::Client, url: &str) -> Option<String> {
    let text = client.get(url).send().ok()?.error_for_status().ok()?.text().ok()?;
    let hash = text.split_whitespace().next()?.to_ascii_lowercase();
    (hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hash)
}

struct VerifiedCache {
    path: Option<PathBuf>,
    map: HashMap<String, String>,
    dirty: bool,
}

fn verified_cache() -> &'static Mutex<VerifiedCache> {
    static CACHE: OnceLock<Mutex<VerifiedCache>> = OnceLock::new();
    CACHE.get_or_init(|| {
        Mutex::new(VerifiedCache {
            path: None,
            map: HashMap::new(),
            dirty: false,
        })
    })
}

/// Sets the file that remembers which files were already verified by SHA-1.
/// Verified files are later recognised by size and modification time only.
pub fn set_verified_cache(path: PathBuf) {
    if let Ok(mut cache) = verified_cache().lock() {
        if cache.path.as_ref() == Some(&path) {
            return;
        }
        cache.map = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        cache.path = Some(path);
        cache.dirty = false;
    }
}

fn file_stamp(path: &Path) -> Option<String> {
    let meta = path.metadata().ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some(format!("{}:{}", meta.len(), modified.as_nanos()))
}

fn is_verified(path: &Path) -> bool {
    let Some(stamp) = file_stamp(path) else {
        return false;
    };
    verified_cache()
        .lock()
        .ok()
        .and_then(|cache| cache.map.get(&path.to_string_lossy().to_string()).cloned())
        .is_some_and(|saved| saved == stamp)
}

fn mark_verified(path: &Path) {
    if let (Some(stamp), Ok(mut cache)) = (file_stamp(path), verified_cache().lock()) {
        cache.map.insert(path.to_string_lossy().to_string(), stamp);
        cache.dirty = true;
    }
}

fn save_verified_cache() {
    if let Ok(mut cache) = verified_cache().lock() {
        if !cache.dirty {
            return;
        }
        if let Some(path) = cache.path.clone() {
            if let Ok(bytes) = serde_json::to_vec(&cache.map) {
                let _ = fs::write(path, bytes);
            }
        }
        cache.dirty = false;
    }
}

enum Msg {
    Event(ProgressEvent),
    Error(LauncherError),
}

fn run_task(
    client: &reqwest::blocking::Client,
    planned: &DownloadTask,
    tx: &mpsc::Sender<Msg>,
) -> Result<()> {
    let send = |event: ProgressEvent| {
        let _ = tx.send(Msg::Event(event));
    };
    if is_verified(&planned.destination) {
        send(ProgressEvent::TaskSkipped {
            label: planned.label.clone(),
            reason: SkipReason::ChecksumMatched,
        });
        return Ok(());
    }

    let mut resolved = planned.clone();
    if let Some(Checksum::RemoteSha1(url)) = &planned.checksum {
        resolved.checksum = fetch_remote_sha1(client, url).map(Checksum::Sha1);
    }
    let task = &resolved;
    if should_skip_existing(task)? {
        if matches!(task.checksum, Some(Checksum::Sha1(_))) {
            mark_verified(&task.destination);
        }
        send(ProgressEvent::TaskSkipped {
            label: task.label.clone(),
            reason: if task.checksum.is_some() {
                SkipReason::ChecksumMatched
            } else {
                SkipReason::FileExistsWithoutChecksum
            },
        });
        return Ok(());
    }

    send(ProgressEvent::TaskStarted {
        label: task.label.clone(),
        path: task.destination.clone(),
    });

    if let Some(parent) = task.destination.parent() {
        fs::create_dir_all(parent)?;
    }
    // Download into a temporary file first so an aborted download never
    // leaves a truncated file at the final destination.
    let mut part_name = task.destination.as_os_str().to_owned();
    part_name.push(".part");
    let part = PathBuf::from(part_name);

    let mut response = client.get(&task.url).send()?.error_for_status()?;
    {
        let mut file = File::create(&part)?;
        io::copy(&mut response, &mut file)?;
    }
    if part.metadata()?.len() == 0 {
        let _ = fs::remove_file(&part);
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Leere Datei heruntergeladen: {}", task.url),
        )
        .into());
    }

    if let Some(Checksum::Sha1(expected)) = &task.checksum {
        let actual = sha1_file(&part)?;
        if actual != *expected {
            let _ = fs::remove_file(&part);
            return Err(LauncherError::ChecksumMismatch {
                path: task.destination.clone(),
                expected: expected.clone(),
                actual,
            });
        }
    }
    fs::rename(&part, &task.destination)?;
    if matches!(task.checksum, Some(Checksum::Sha1(_))) {
        mark_verified(&task.destination);
    }
    send(ProgressEvent::TaskFinished {
        label: task.label.clone(),
    });
    Ok(())
}

/// Executes a download plan with several parallel workers.
///
/// Files already verified earlier are skipped without hashing them again.
/// Every completed SHA-1 download is verified.
///
/// # Errors
///
/// Returns [`crate::LauncherError`] for network, filesystem, or checksum
/// failures.
pub fn execute_plan(plan: &DownloadPlan, reporter: &mut dyn ProgressReporter) -> Result<()> {
    let client = super::http::client()?;
    let mut seen = HashSet::new();
    let tasks: Vec<&DownloadTask> = plan
        .tasks
        .iter()
        .filter(|task| seen.insert(task.destination.clone()))
        .collect();
    reporter.report(ProgressEvent::PlanStarted { total: tasks.len() });

    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let (tx, rx) = mpsc::channel::<Msg>();
    let workers = tasks.len().clamp(1, 8);
    let result = std::thread::scope(|scope| {
        let (client, tasks, next, failed) = (&client, &tasks, &next, &failed);
        for _ in 0..workers {
            let tx = tx.clone();
            scope.spawn(move || loop {
                if failed.load(Ordering::Relaxed) {
                    break;
                }
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(task) = tasks.get(index) else {
                    break;
                };
                if let Err(error) = run_task(client, task, &tx) {
                    failed.store(true, Ordering::Relaxed);
                    let _ = tx.send(Msg::Error(error));
                    break;
                }
            });
        }
        drop(tx);
        let mut first_error = None;
        for message in rx {
            match message {
                Msg::Event(event) => reporter.report(event),
                Msg::Error(error) => {
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                }
            }
        }
        first_error
    });
    save_verified_cache();
    match result {
        Some(error) => Err(error),
        None => Ok(()),
    }
}
