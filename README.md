# Modhaven

Modhaven is a desktop launcher for discovering Minecraft: Java Edition modpacks from Modrinth and CurseForge, then organizing them as separate game instances. It is built with Tauri 2, TypeScript, and Rust.

> **Development status:** Modhaven is an early-stage project. Windows is the main build target and Linux has been tested on Arch Linux (KDE Plasma, Wayland); other distributions and macOS are untested. Microsoft sign-in and game launch are implemented.

## Features

- Search Modrinth and CurseForge together for modpacks, mods, resource packs, and shaders.
- View project details and provider pages inside the app; filter by Minecraft version and loader.
- Save favorites and compare modpacks.
- Install supported modpacks as separate Minecraft instances, or create a custom instance.
- Add, update, and remove compatible mods, resource packs, and shaders. A separate "Add" menu suggests well-known mods (Sodium, JEI, Mouse Tweaks, …) that fit the instance's Minecraft version and loader; the search field in the content dialog only filters what is already installed.
- Required dependencies of a mod are installed automatically (Modrinth `required`, CurseForge relation type 3).
- Search a mod, see which Minecraft versions and loaders it supports, and install it into a new instance ("Mod suchen" on the instances page).
- Enable or disable individual mods without deleting their files.
- Check for newer versions of installed modpacks; updates are not applied automatically.
- Configure Java and memory separately for each instance.
- Start each instance in Minecraft's configured display mode, fullscreen, or a chosen window size.
- Optionally hide Modhaven while Minecraft is running; the window returns when the game closes.
- Track total play time separately for each instance.
- Configure global and per-instance pre-launch, post-exit, and wrapper commands, plus environment variables.
- Set the maximum memory per instance in GB. When a pack is installed, the pack author's `recommendedRam` value from CurseForge manifests or an explicitly stated RAM recommendation is applied (never lowering a higher value, limited by the system memory).
- Import Modrinth `.mrpack` and CurseForge `.zip` packs, and export instances in either ecosystem's format.
- Scan for and reconnect a shared instance folder after reinstalling the app or when using Windows/Linux dual boot. App settings and login tokens stay in the current operating system's own configuration/data folders.
- Export and import Modhaven instance archives, including saves and configuration files.
- Rename instances and change their icons by clicking the name or icon; move the instance storage location.
- Reorder instances by dragging the handle on a card and group them (group headings; drop onto another card or heading to move between groups).
- Open the instance folder, export or delete an instance from its settings, which scroll.
- Show per-instance size and pack statistics; delete instances including their data.
- Import instances from other launchers (bulk import, icons, open folder).
- Sign in with a Microsoft account, check the account connection, and launch Minecraft.
- Upload a Java Edition skin (the Steve/Alex model is detected from the image in the skin library), and equip or hide capes already owned by the account.
- Respect CurseForge file availability and third-party download restrictions; blocked files are not fetched through alternate sources. Blocked mods, resource packs and shaders are listed per instance ("Fehlende Mods"); download them manually and Modhaven finds them in the Downloads folder (by file hash or name) and copies them into the instance.
- Identify mods by file hash (Modrinth SHA-1, CurseForge fingerprint) and keep their real file names; a button in the content dialog renames leftover `projectId-fileId.jar` files.
- Start quickly: shared cache for libraries, assets, versions and Java checks across instances, hard-linked mod cache, parallel downloads, loader pre-installation, and the Microsoft login refreshed at app start and kept only in RAM.
- Show an animated 3D skin preview with cape in the settings.
- Show currently popular modpacks on the discover page (Modrinth ranked by downloads per day among recently updated packs, CurseForge by its own popularity) instead of an all-time download ranking.
- Download Mojang's Java runtime automatically when no suitable Java is found. It is stored next to `instances` and `shared` (`runtime/<name>-<platform>`, e.g. `java-runtime-delta-windows-x64`) and compared with Mojang's current build at launch (at most every 12 hours), so Java security updates are picked up automatically.
- Show instances as tiles, a list or a table. Favorites and comparison are reached from the search page instead of the sidebar.
- Recover from a WebView2 that fails to start: the window is reloaded after 10 s and Modhaven restarts itself once if the interface still does not respond.
- Run in the system tray, optionally keeping Modhaven running when the window is closed. Only one Modhaven instance runs at a time.
- Open `curseforge://install?addonId=…&fileId=…` links (the install button on curseforge.com) with the install dialog for that modpack and file; blocked files stay blocked.
- Keep all app settings (storage location, Java folder, global launch options) in one file, `modhaven-settings.json`.
- Offer a portable mode: a `portable.txt` next to the executable keeps all data in `Modhaven-Daten` beside it.
- Use command-line arguments (`--help`, `--version`, `--launch NAME`, `--show NAME`, `--import FILE|curseforge://…`, `--dir FOLDER`); a running Modhaven receives the command. Create a desktop shortcut for an instance from its settings.
- Stop a hanging instance with the "Beenden" button (soft stop first, "Erzwingen" after 15 s).
- Add extra Java arguments globally and per instance (appended after the memory flags).
- Choose the interface color (green, teal, blue, violet, pink, amber, gray) in Settings → Design.
- Use the interface in German or English. The language follows the system language (German system → German, otherwise English) and can be changed in Settings → Design. Translations live in `src/i18n-en.ts` (German text → English; `{}` marks a placeholder in the key, `{0}`, `{1}` … in the value).
- Optionally sync selected Minecraft options (controls, graphics, sound, language, server list) between instances.
- Optionally show a Discord Rich Presence ("Playing <instance>") while Minecraft runs (off by default).
- Start a modpack through a shortcut or `--launch` without the window flashing up (when "hide Modhaven while playing" is on).
- Keep several skins in a local library with fixed 3D previews, apply one with a click, and equip capes from a preview gallery.
- Link an instance to a Modrinth/CurseForge modpack (automatic for CurseForge-app imports) so modpack updates can be checked.
- Write a log (`modhaven.log`) with detailed start information and open its folder from the log page. Minecraft's own output is not copied into it; see `logs/latest.log` inside the instance.

Some provider features require API credentials configured by the user in **Settings**. CurseForge search and downloads require a CurseForge API key.

## Requirements

- Node.js and pnpm
- Rust and Cargo
- Tauri's native build prerequisites for your operating system

See the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for platform-specific setup. This repository is developed and tested on Windows; see [Linux](#linux) for what has been tested there. macOS builds have not been verified.

## Develop

From the repository root:

```sh
pnpm install
pnpm tauri dev
```

To create a release build for the current operating system:

```sh
pnpm tauri build
```

This builds the per-user Windows installer (no administrator rights). To build everything for a release on Windows:

```sh
pnpm installers
```

The `release/` folder then contains `Modhaven-Setup-User.exe` (per user), `Modhaven-Setup-System.exe` (all users, asks for administrator rights) and `Modhaven-Portable.zip`.

Build output is written under `src-tauri/target/` and `release/` and is intentionally excluded from Git.

### Project layout

- `src-tauri/src/` – Rust backend, one module per topic (`launch`, `java`, `catalog`, `modpack`, `instances`, `importing`, `account`, `discord`, …). `lib.rs` only registers the commands.
- `src/` – TypeScript frontend, one file per area (`discover`, `instances`, `launch`, `mods`, `settings`, …). `main.ts` wires events and shows the first page; `state.ts` holds the variables several files change.

## Linux

Packages for Linux come from the [Releases](https://github.com/walalaladumdum/Modhaven/releases) page (`.deb`, `.rpm`, AppImage) and, for Arch, from the PKGBUILDs in `packaging/linux/arch/`:

- `modhaven-git` builds the latest commit, `modhaven` builds the latest release tag, `modhaven-bin` repackages the release `.deb` (run `updpkgsums` after publishing a new release). Build and install with `makepkg -si` inside the chosen folder.
- The two source-built PKGBUILDs set `options=('!lto')`: with makepkg's default LTO the C parts of `ring` are built as bitcode that the Rust linker cannot read (undefined `ring_core_*` symbols).
- For a manual install, copy `packaging/linux/modhaven.desktop` to `~/.local/share/applications/` and the icons `src-tauri/icons/32x32.png`, `128x128.png` and `icon.png` to `~/.local/share/icons/hicolor/32x32/apps/`, `…/128x128/apps/` and `…/512x512/apps/` (each named `modhaven.png`). A copy in the home folder takes precedence over the system-wide one from a package.

**Notes**

- On GNOME the tray icon only appears with the "AppIndicator" shell extension (preinstalled on Ubuntu, otherwise `gnome-shell-extension-appindicator`). Because of that, "keep running in the tray when closing" is off by default on GNOME and on elsewhere; you can change it in Settings.
- Modhaven sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` on Linux unless you set it yourself. Without it WebKitGTK showed colored stripes or an empty window in some virtual machines.
- The secure storage for the Microsoft login needs a running keyring (`gnome-keyring` or `kwallet`).

**Tested**

- Arch Linux, KDE Plasma (Wayland): all three PKGBUILDs build and run; Java detection (including Java 8) works.
- Ubuntu (GNOME) and Linux Mint (Cinnamon, X11), both in virtual machines: the `.deb` installs and starts.
- Not tested yet: `.rpm`, AppImage and other distributions.
- Known issues: the title bar icon is missing in some cases (KDE/Wayland); the Discord status does not show up on the tested Arch system.

### Publishing a release

Pushing a tag such as `v0.1.0` starts `.github/workflows/release.yml`. It builds on Windows (user installer, system installer, portable ZIP) and Linux (`.deb`, `.rpm`, `.AppImage`) and creates a **draft** release to review and publish. Raise the version in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml` before tagging. The Windows installers are not code-signed, so SmartScreen shows an "unknown publisher" warning.

## Microsoft sign-in

The launcher uses Microsoft's device-code sign-in flow, followed by Xbox Live, XSTS, and Minecraft Services authentication. Refresh tokens are stored in the operating system's credential store.

Users must sign in with a Microsoft account that owns Minecraft: Java Edition. Modhaven does not bypass Microsoft authentication or Minecraft ownership checks.

## Third-party code

Modhaven's original code is provided under the MIT License; see [`LICENSE`](LICENSE). The vendored `mc-launcher-core` crate has its own MIT license in `src-tauri/vendor/mc-launcher-core/LICENSE`.
