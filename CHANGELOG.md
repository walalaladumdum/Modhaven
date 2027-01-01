# Changelog

## 0.2.0 – 2027-01-01

The first release with tested Linux support (Arch, Fedora, Ubuntu, Linux Mint).

### New
- Open `modrinth://` and `curseforge://` links from your browser (on Windows: opt-in in Settings)
- Log page with live Minecraft log for each instance
- Reorder instance cards by dragging them, move them between groups via the "⋯" menu, reorder groups
- The popular modpacks list in Discover is cached and also shown offline

### Improved
- Blocked CurseForge mods are moved from your Downloads folder into the instance and reused by other modpacks
- Java 8 instances use a current Eclipse Temurin build
- Errors and notices are written to the Modhaven log
- Ctrl+Q quits; the tray menu shows or hides the window

### Fixed
- Forge up to Minecraft 1.12.2 installs correctly
- Installation failed with "QuotaExceededError" when large instance icons filled the storage
- Blocked mods larger than 150 MB were not detected
- Exporting instances did not open the save dialog
- Discord status on Linux
- Blank or striped window on some Linux systems
- Settings: only the launch commands collapse now

**Full Changelog**: https://github.com/walalaladumdum/Modhaven/compare/v0.1.0...v0.2.0

## 0.1.0 – 2026-12-20

First release. Windows is the main platform; Linux packages are included but had not been tested yet.

### Features
- Search Modrinth and CurseForge together for modpacks, mods, resource packs and shaders
- Install modpacks as separate instances or create custom ones, with Java and memory settings per instance
- Import and export `.mrpack` and CurseForge `.zip` packs, import instances from other launchers
- Manage mods: add, update, remove, enable or disable, with required dependencies installed automatically
- Sign in with a Microsoft account, launch Minecraft, manage skins and capes
- Group and reorder instances, system tray, portable mode

**Full Changelog**: https://github.com/walalaladumdum/Modhaven/commits/v0.1.0
