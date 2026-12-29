# Ausstehende Tests (Branch `refactor-module-3`)

Hier steht, was vor dem Merge in `master` noch geprüft werden muss. Haken setzen, wenn getestet; Fehler mit Log (Einstellungen → Log) melden.
Zuletzt bestätigt: Discord-Status (Arch, Windows), Minecraft-Start und Anmeldung auf Arch, Ubuntu, Fedora und Mint.

## Windows

- [ ] CurseForge-Modpack-Seite: Gibt es dort einen Installieren-Knopf? Wenn ja: Klick führt zurück zu Modhaven und öffnet den Installationsdialog.
- [ ] „Zurück zu Modhaven“ von einer Modrinth-/CurseForge-Seite (lädt die App neu, bekannt).
- [ ] Gesperrte Mods: Modpack neu installieren, Dialog „Fehlende Mods“; bei einer nicht gefundenen Mod die Log-Zeilen „Gesperrte Mod …“ schicken (`PlayerAnimationLibMerged-1.3.1-mc.26.x.jar`, Firefox).
- [ ] Forge-1.12.2-Modpack installieren und starten (neuer Installer für alte Forge-Versionen).
- [ ] Java 8: ohne installiertes Java 8 ein Modpack bis 1.16 starten (lädt Temurin 8 nach `runtime/temurin-8-…`; wenn der Download scheitert, steht der Grund im Log).
- [ ] Geräte-Code beim Anmelden wird automatisch kopiert.

## Linux (Arch, Ubuntu, Fedora, Mint)

- [ ] CurseForge-Seite: Installieren-Knopf führt zurück zur App und öffnet den Installationsdialog (vorher leere Seite).
- [ ] Grüne Leiste „Zurück zu Modhaven“ verschwindet in der App.
- [ ] Forge-1.12.2-Modpack und Java 8 (siehe oben).
- [ ] Strg+Q beendet Modhaven; Tray-Menü „Modhaven anzeigen / ausblenden“ schaltet um (bei Tray-Symbol ohne Klick-Ereignisse nur über das Menü).
- [ ] Standard „Im Tray weiterlaufen“ auf KDE und Cinnamon.
- [ ] Modpack-Installation auf Ubuntu, Fedora und Mint (bisher nur Start bestätigt).
- [ ] AppImage starten.
- [ ] Titelleisten-Symbol unter KDE/Wayland: `modhaven-bin` neu bauen (PKGBUILD benennt die Desktop-Datei um), danach `.rpm` und AppImage prüfen.
- [ ] Weitere Distributionen (z. B. Zorin).
- [ ] DMABUF-Variable (`WEBKIT_DISABLE_DMABUF_RENDERER=1`) auf echter Hardware gegenprüfen.

## Beide Systeme

- [ ] Instanzgruppen: Überschriften („Ohne Gruppe“ eingeschlossen) per „⋮⋮“ verschieben; Gruppenwechsel friert nicht mehr ein.
- [ ] Mod suchen → Detail → „Anbieter-Seite öffnen“ und zurück.
- [ ] Fenstergröße/Vollbild über `options.txt`, Wiederanzeigen des versteckten Fensters, Spielzeit in einem echten Start.

## Bekannt und bewusst offen

- Nichts mehr offen für das Titelleisten-Symbol unter KDE/Wayland außer der Prüfung unten.
