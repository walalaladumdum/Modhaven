use futures_util::{join, stream, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::{BTreeMap, HashSet}, sync::{Mutex, OnceLock}, fs, io::{Cursor, Write}, path::{Path, PathBuf}, process::{Command, ExitStatus, Stdio}, time::{Instant, SystemTime, UNIX_EPOCH}};
use tauri::{Emitter, Manager};
use mc_launcher_core::{account::Account, auth::microsoft_account as msa, launcher::Launcher, install::InstallRequest, loader::{common::{LoaderSpec, LoaderVersion}}, command::builder::LaunchOptions};

mod account;
mod blocked;
mod catalog;
mod cli;
mod content;
mod discord;
mod exporting;
mod importing;
mod instances;
mod java;
mod launch;
mod logging;
mod memory;
mod models;
mod modpack;
mod mods;
mod paths;
mod settings;
mod skins;
mod storage;
mod sync;
mod update;
mod window;

// Alle Module sehen die Elemente der anderen über `use crate::*;`.
#[allow(unused_imports)]
use {
    account::*,
    blocked::*,
    catalog::*,
    cli::*,
    content::*,
    discord::*,
    exporting::*,
    importing::*,
    instances::*,
    java::*,
    launch::*,
    logging::*,
    memory::*,
    models::*,
    modpack::*,
    mods::*,
    paths::*,
    settings::*,
    skins::*,
    storage::*,
    sync::*,
    update::*,
    window::*,
};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Fensterklasse/app_id unter Linux: "Modhaven" wie die von Tauri gebauten Pakete (.deb/.rpm/AppImage enthalten Modhaven.desktop).
    // Muss vor der GTK-Initialisierung gesetzt werden; sonst wäre es der Programmname "modhaven" und KDE/Wayland fände das Titelleisten-Symbol nicht.
    #[cfg(target_os = "linux")]
    glib::set_prgname(Some("Modhaven"));
    // WebKitGTK: Der DMABUF-Zeichenweg verursacht in VMs und mit manchen Treibern Streifen oder ein leeres Fenster
    // (Ubuntu/GNOME, Linux Mint/X11). Wer die Variable selbst setzt, behält seinen Wert.
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        // SAFETY: ganz am Anfang aufgerufen, bevor Threads gestartet werden.
        unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1"); }
    }
    let cli = parse_cli(&std::env::args().skip(1).collect::<Vec<_>>());
    if cli.help { print_console(cli_help()); std::process::exit(0); }
    if cli.version { print_console(&format!("Modhaven {}\n", env!("CARGO_PKG_VERSION"))); std::process::exit(0); }
    if let Some(error) = &cli.error { print_console(&format!("{error}\n\n{}", cli_help())); std::process::exit(2); }
    let isolated = cli.dir.is_some();
    if let Some(dir) = &cli.dir {
        let mut path = PathBuf::from(dir);
        if path.is_relative() { if let Ok(current) = std::env::current_dir() { path = current.join(path); } }
        let _ = fs::create_dir_all(&path);
        let _ = CLI_DIR.set(path);
    }
    if std::env::var_os("MODHAVEN_RESTART").is_some() {
        // Neustart nach hängender Oberfläche: kurz warten, bis der alte Prozess beendet ist.
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
    if let Some(dir) = portable_dir() {
        let webview = dir.join("webview");
        let _ = fs::create_dir_all(&webview);
        unsafe { std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &webview); }
    }
    let builder = tauri::Builder::default();
    // Nur im Release-Build: Neustarts im Entwicklungsmodus sollen nicht an einen alten, versteckten Prozess gehen.
    #[cfg(not(debug_assertions))]
    let builder = if isolated { builder } else {
        builder.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            for arg in args.iter().skip(1) { handle_curseforge_link(app, arg); handle_modrinth_link(app, arg); }
            let forwarded = parse_cli(&args.iter().skip(1).cloned().collect::<Vec<_>>());
            if !quiet_launch(app, &forwarded) { show_main_window(app); }
            queue_cli(app, forwarded, Some(cwd.as_str()));
        }))
    };
    #[cfg(debug_assertions)]
    let _ = isolated;
    builder
        .on_page_load(|webview, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started | tauri::webview::PageLoadEvent::Finished) {
                let host = payload.url().host_str().unwrap_or_default();
                let is_provider = host == "modrinth.com" || host.ends_with(".modrinth.com") || host == "curseforge.com" || host.ends_with(".curseforge.com");
                if is_provider {
                    let _ = webview.eval(r#"(() => {
                      if (window.top !== window.self) return;
                      if (!/(^|\.)(modrinth|curseforge)\.com$/.test(location.hostname)) return;
                      const install = () => {
                        if (!document.documentElement) return;
                        if (document.getElementById('modhaven-return-bar')) return;
                        const bar = document.createElement('div'); bar.id = 'modhaven-return-bar';
                        bar.style.cssText = 'position:fixed;z-index:2147483647;top:0;left:0;right:0;height:48px;display:flex;align-items:center;padding:0 18px;background:#151b17;color:#eef4ed;border-bottom:1px solid #405143;font:600 13px Segoe UI,Arial,sans-serif;box-shadow:0 3px 14px #0008;box-sizing:border-box';
                        const button = document.createElement('button'); button.textContent = '←  Zurück zu Modhaven';
                        button.style.cssText = 'height:32px;padding:0 12px;border:1px solid #536a4e;border-radius:6px;background:#a8e88b;color:#172018;font:700 12px Segoe UI,Arial,sans-serif;cursor:pointer';
                        button.onclick = () => { if (history.length > 1) history.back(); else location.href = navigator.userAgent.includes('Windows') ? 'http://tauri.localhost/' : 'tauri://localhost/'; };
                        const label = document.createElement('span'); label.textContent = 'Modpack-Seite'; label.style.cssText = 'margin-left:14px;color:#aab7ac;font-size:11px';
                        bar.append(button,label); document.documentElement.appendChild(bar); document.documentElement.style.scrollPaddingTop = '52px'; if (document.body) document.body.style.paddingTop = '48px';
                      };
                      document.addEventListener('DOMContentLoaded', install, {once:true});
                      install();
                    })();"#);
                }
            }
        })
        .plugin(tauri_plugin_deep_link::init())
        .plugin(navigation_plugin())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if CLOSE_TO_TRAY.load(std::sync::atomic::Ordering::Relaxed) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let quiet = quiet_launch(app.handle(), &cli);
            queue_cli(app.handle(), cli, None);
            if !quiet { show_main_window(app.handle()); }
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                // Token beim Start im Hintergrund erneuern (nur im RAM halten).
                if auth_entry().ok().and_then(|e| e.get_password().ok()).is_some() {
                    let _ = obtain_login(&handle, None);
                }
            });
            {
                let ready_app = app.handle().clone();
                let engine = if cfg!(windows) { "WebView2" } else if cfg!(target_os = "macos") { "WebKit" } else { "WebKitGTK" };
                // Nur bei einem Problem ins Log (Versionsangabe im Normalfall nicht nötig).
                if let Err(error) = tauri::webview_version() { log_error(&ready_app, format!("{engine} nicht gefunden oder nicht nutzbar: {error}")); }
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(10));
                    if FRONTEND_READY.load(std::sync::atomic::Ordering::Relaxed) { return; }
                    log_info(&ready_app, "Die Oberfläche hat sich nach 10 Sekunden nicht gemeldet – sie wird neu geladen.");
                    if let Some(window) = ready_app.get_webview_window("main") { let _ = window.eval("window.location.reload()"); }
                    std::thread::sleep(std::time::Duration::from_secs(10));
                    if FRONTEND_READY.load(std::sync::atomic::Ordering::Relaxed) { return; }
                    if std::env::var_os("MODHAVEN_RESTART").is_some() {
                        log_info(&ready_app, "Die Oberfläche startet auch nach einem Neustart nicht (WebView2/WebKitGTK prüfen).");
                        return;
                    }
                    log_info(&ready_app, "Die Oberfläche reagiert nicht – Modhaven startet sich einmal neu.");
                    if let Ok(exe) = std::env::current_exe() {
                        let spawned = std::process::Command::new(exe)
                            .args(std::env::args_os().skip(1))
                            .env("MODHAVEN_RESTART", "1")
                            .spawn();
                        if spawned.is_ok() { ready_app.exit(0); }
                    }
                });
            }
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let link_handle = app.handle().clone();
                app.deep_link().on_open_url(move |event| {
                    for url in event.urls() { handle_curseforge_link(&link_handle, url.as_str()); handle_modrinth_link(&link_handle, url.as_str()); }
                });
                // curseforge:// und modrinth:// werden nicht mehr von selbst als Standard eingetragen (Windows: Schalter in den Einstellungen,
                // Linux: Desktop-Datei nennt Modhaven nur als mögliche Anwendung). Links aus der Kommandozeile werten wir selbst aus.
                apply_link_registration(app.handle());
                for arg in std::env::args().skip(1) { handle_curseforge_link(app.handle(), &arg); handle_modrinth_link(app.handle(), &arg); }
                if let Ok(Some(urls)) = app.deep_link().get_current() {
                    for url in urls { handle_curseforge_link(app.handle(), url.as_str()); handle_modrinth_link(app.handle(), url.as_str()); }
                }
            }
            let show = tauri::menu::MenuItem::with_id(app, "show", "Modhaven anzeigen / ausblenden", true, None::<&str>)?;
            let quit = tauri::menu::MenuItem::with_id(app, "quit", "Beenden", true, None::<&str>)?;
            let menu = tauri::menu::Menu::with_items(app, &[&show, &quit])?;
            app.manage(TrayItems(show.clone(), quit.clone()));
            let mut tray = tauri::tray::TrayIconBuilder::with_id("modhaven-tray")
                .tooltip("Modhaven")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => toggle_main_window(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let tauri::tray::TrayIconEvent::Click { button: tauri::tray::MouseButton::Left, button_state: tauri::tray::MouseButtonState::Up, .. } = event {
                        toggle_main_window(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() { tray = tray.icon(icon.clone()); }
            tray.build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![catalog::fetch_pack_icon, mods::identify_instance_mods, window::quit_app, window::take_pending_modrinth_link, window::get_link_handler, window::set_link_handler, catalog::get_modrinth_project, blocked::get_blocked_mods, blocked::collect_blocked_mods, launch::prepare_instance, catalog::search_packs, catalog::search_mods, content::suggest_mods, content::get_mod_compatibility, content::get_required_dependencies, catalog::search_assets, catalog::get_loader_versions, catalog::get_minecraft_versions, content::get_content_versions, catalog::get_project_icon, catalog::get_pack_versions, modpack::check_pack_update, java::get_java_installations, java::get_java_folder, java::set_java_folder, memory::get_system_memory, memory::get_pack_memory_recommendation, storage::get_storage_location, storage::scan_storage_folders, storage::set_storage_location, storage::list_stored_instances, update::check_for_update, launch::get_linux_tools, update::open_release_page, instances::create_instance, instances::rename_instance, instances::save_instance_settings, settings::get_global_launch_settings, settings::save_global_launch_settings, instances::set_instance_icon, modpack::link_instance_pack, exporting::export_instance_archive, exporting::export_instance_pack, importing::import_instance_archive, modpack::install_pack, content::install_mod, mods::list_instance_mods, mods::set_mod_enabled, mods::remove_mod, account::get_auth_status, skins::get_minecraft_cosmetics, skins::upload_minecraft_skin, skins::skin_library_list, skins::skin_library_add, skins::skin_library_add_current, skins::skin_library_rename, skins::skin_library_set_variant, skins::skin_library_delete, skins::skin_library_apply, skins::select_minecraft_cape, skins::hide_minecraft_cape, account::start_microsoft_login, account::poll_microsoft_login, account::test_microsoft_login, account::sign_out_microsoft, launch::launch_instance, instances::delete_instance, instances::get_instance_size, catalog::get_pack_stats, importing::find_importable_instances, importing::import_instance_folder, importing::restore_import_icons, instances::open_instance_folder, logging::get_log_path, logging::open_log_folder, window::set_close_to_tray, window::set_tray_language, window::show_window, window::take_pending_link, cli::take_cli_actions, launch::stop_instance, sync::get_options_sync, sync::set_options_sync, window::close_to_tray_default, discord::get_discord_rpc, discord::set_discord_rpc, instances::create_instance_shortcut, catalog::get_curseforge_pack, window::frontend_ready, logging::log_ui_message, logging::read_log, logging::read_instance_log, logging::get_instance_log_path, logging::open_instance_log_folder, logging::clear_log])
        .run(tauri::generate_context!())
        .expect("error while running Modhaven");
}

// Im Debug-Build ist Single-Instance aus; so bleibt die Abhängigkeit trotzdem "benutzt" (keine Cargo-Warnung).
#[cfg(debug_assertions)]
use tauri_plugin_single_instance as _;
