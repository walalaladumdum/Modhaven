# Ausstehende Tests

Haken setzen, wenn getestet; Fehler mit Log (Einstellungen → Log) melden.

## Branch `dev`

- [ ] Update-Hinweis: In `src-tauri/Cargo.toml` kurz `version = "0.1.0"` eintragen und `pnpm tauri dev` starten. Unten links erscheint „Version 0.2.0 ist verfügbar“, ein Klick öffnet die Release-Seite im Browser. Danach `git checkout src-tauri/Cargo.toml src-tauri/Cargo.lock`.
- [ ] Update-Hinweis: Mit der richtigen Version (0.2.0) erscheint nichts.
- [ ] (Windows) `pnpm installers` läuft durch; in `release/` liegen Setup-User (ohne Administratorrechte), Setup-System (mit) und die portable ZIP.
