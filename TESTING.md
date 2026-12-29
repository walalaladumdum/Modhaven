# Ausstehende Tests (Branch `refactor-module-3`)

Hier steht, was vor dem Merge in `master` noch geprüft werden muss. Haken setzen, wenn getestet; Fehler mit Log (Einstellungen → Log) melden.
**Was blockiert den Merge/die Version nicht:** Modpack-Installation und -Start in den Linux-VMs (Ubuntu, Fedora, Mint) lassen sich dort nicht testen; geprüft wird sie nur auf Arch (echte Hardware) und Windows. In den VMs zählen Installieren, Starten der App, Anmeldung und der Start von Minecraft.

**Pakete testen ohne Release:** Auf GitHub unter Actions → „Release“ → „Run workflow“ (Branch `refactor-module-3`) bauen. Ohne Tag entsteht kein Release; die Pakete hängen als Artefakte `linux` und `windows` am Lauf. `.deb`, `.rpm`, AppImage und Windows-Installer von dort testen. `modhaven-bin` lokal: die `.deb` neben den PKGBUILD legen und im Feld `source` die Adresse durch den lokalen Dateinamen ersetzen (nur eine Testkopie, nicht den PKGBUILD im Repo ändern), dann `makepkg -si`.

Zuletzt bestätigt: Discord-Status (Arch, Windows), Minecraft-Start und Anmeldung auf Arch, Ubuntu, Fedora und Mint.

## Windows

- [x] CurseForge-Modpack-Seite: Gibt es dort einen Installieren-Knopf? Wenn ja: Klick führt zurück zu Modhaven und öffnet den Installationsdialog.
- [x] „Zurück zu Modhaven“ von einer Modrinth-/CurseForge-Seite (lädt die App neu, bekannt).
- [x] Gesperrte Mods (einmaliger Fall, nicht reproduzierbar, abgehakt): Modpack neu installieren, Dialog „Fehlende Mods“; bei einer nicht gefundenen Mod die Log-Zeilen „Gesperrte Mod …“ schicken (`PlayerAnimationLibMerged-1.3.1-mc.26.x.jar`, Firefox).
- [x] Forge-1.12.2-Modpack installieren und starten (neuer Installer für alte Forge-Versionen).
- [x] Java 8: ohne installiertes Java 8 ein Modpack bis 1.16 starten (lädt Temurin 8 nach `runtime/temurin-8-…`; wenn der Download scheitert, steht der Grund im Log).
- [ ] Geräte-Code beim Anmelden wird automatisch kopiert.

## Linux (Arch, Ubuntu, Fedora, Mint)

- [x] CurseForge-Seite: Installieren-Knopf führt zurück zur App und öffnet den Installationsdialog (vorher leere Seite).
- [ ] Grüne Leiste „Zurück zu Modhaven“ verschwindet in der App.
- [ ] Forge-1.12.2-Modpack und Java 8 (siehe oben).
- [x] Strg+Q beendet Modhaven; Tray-Menü „Modhaven anzeigen / ausblenden“ schaltet um (bei Tray-Symbol ohne Klick-Ereignisse nur über das Menü).
- [ ] Standard „Im Tray weiterlaufen“ auf KDE und Cinnamon.
- [ ] Modpack-Installation auf Ubuntu, Fedora und Mint (in VMs nicht testbar, blockiert nichts; auf Arch geprüft).
- [ ] AppImage starten.
- [x] `curseforge://`-Link im Browser öffnen: startet Modhaven bzw. öffnet den Installationsdialog? Besonders unter KDE, wo beim Start `xdg-mime: qtpaths: Kommando nicht gefunden` erscheint (harmlos, aber prüfen, ob die Eintragung trotzdem klappt).
- [ ] Titelleisten-Symbol unter KDE/Wayland (Arch): `modhaven-git`, `modhaven` und `modhaven-bin` neu bauen bzw. installieren (alte lokale `modhaven.desktop` vorher löschen); Symbol in Titelleiste, Taskleiste und Menü, nur ein Menüeintrag. Außerdem GNOME (Ubuntu/Fedora) und X11 (Mint): Symbol im Dock/Taskleiste, nur ein Fenster pro Start (Single-Instance).
- [ ] Weitere Distributionen (z. B. Zorin).
- [ ] DMABUF-Variable (`WEBKIT_DISABLE_DMABUF_RENDERER=1`) auf echter Hardware gegenprüfen.

## Beide Systeme

- [ ] Instanz exportieren: der Speichern-Dialog öffnet sich (vorher Fehler „plugin:dialog|save not allowed by ACL“).
- [ ] Gesperrte Mods: Eine gesperrte Mod in Modpack A von Hand laden und erkennen lassen; danach Modpack B mit derselben Mod installieren: sie darf dort nicht mehr als fehlend erscheinen (Datei in beiden Instanzen, gleicher Inhalt; Hardlink, falls das Dateisystem es kann).
- [ ] Gesperrte Mods: nach dem Erkennen verschwindet die heruntergeladene `.jar` aus dem Downloads-Ordner und liegt in der Instanz; andere Dateien im Ordner bleiben.

- [x] modrinth://-Links: Auf einer Modrinth-Modpack-Seite in Modhaven „Installieren“ klicken: kommt der Installationsdialog? Dasselbe bei einer einzelnen Mod (Mod-Dialog). Ein Shader/Ressourcenpaket zeigt nur einen Hinweis.
- [ ] Windows: Einstellung „modrinth://-Links mit Modhaven öffnen“ an: Link aus dem Browser öffnet Modhaven; aus: Modrinth-App bekommt ihn wieder (oder sie trägt sich neu ein).
- [ ] Windows: frische Installation trägt curseforge:// nicht mehr von selbst ein; Schalter „curseforge://-Links mit Modhaven öffnen“ an: Installieren-Knopf auf curseforge.com im Browser öffnet Modhaven.
- [ ] Linux: Paket installieren, im Browser einen modrinth:// oder curseforge://-Link öffnen: Firefox/Chromium fragt nach der Anwendung und listet Modhaven; ein vorhandener Standard (Modrinth-App) bleibt unverändert.

- [x] Instanzgruppen: Überschriften („Ohne Gruppe“ eingeschlossen) per „⋮⋮“ verschieben; Gruppenwechsel friert nicht mehr ein.
- [x] Mod suchen → Detail → „Anbieter-Seite öffnen“ und zurück.
- [ ] Fenstergröße/Vollbild über `options.txt`, Wiederanzeigen des versteckten Fensters, Spielzeit in einem echten Start.

## Bekannt und bewusst offen

- Nichts mehr offen für das Titelleisten-Symbol unter KDE/Wayland außer der Prüfung unten.
