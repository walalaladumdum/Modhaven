// Baut beide Installer plus portable ZIP und legt alles in release/ ab.
import { execSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const out = "release";
const version = JSON.parse(readFileSync(join("src-tauri", "tauri.conf.json"), "utf8")).version;
const prefix = `Modhaven-${version}-Windows-x86_64`;
const nsisDir = join("src-tauri", "target", "release", "bundle", "nsis");
mkdirSync(out, { recursive: true });

function build(extraArgs, target) {
  execSync(`pnpm tauri build ${extraArgs}`, { stdio: "inherit" });
  const newest = readdirSync(nsisDir)
    .filter((name) => name.endsWith("-setup.exe"))
    .map((name) => ({ name, time: statSync(join(nsisDir, name)).mtimeMs }))
    .sort((a, b) => b.time - a.time)[0];
  if (!newest) throw new Error("Kein Installer gefunden in " + nsisDir);
  copyFileSync(join(nsisDir, newest.name), join(out, target));
  console.log("Fertig:", join(out, target));
}

build("", `${prefix}-Setup-User.exe`);
build("--config src-tauri/tauri.system.conf.json", `${prefix}-Setup-System.exe`);

// Portable ZIP: modhaven.exe + portable.txt (schaltet den portablen Modus ein)
const stage = join(out, "portable");
rmSync(stage, { recursive: true, force: true });
mkdirSync(stage, { recursive: true });
copyFileSync(join("src-tauri", "target", "release", "modhaven.exe"), join(stage, "Modhaven.exe"));
writeFileSync(join(stage, "portable.txt"), "Diese Datei schaltet den portablen Modus ein: Alle Daten liegen im Ordner Modhaven-Daten neben Modhaven.exe.\r\n");
const zip = join(out, `${prefix}-Portable.zip`);
rmSync(zip, { force: true });
execSync(`powershell -NoProfile -Command "Compress-Archive -Path '${stage}\\*' -DestinationPath '${zip}' -Force"`, { stdio: "inherit" });
rmSync(stage, { recursive: true, force: true });
console.log("Fertig:", zip);
