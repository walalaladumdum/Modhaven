# Ausstehende Tests

Hier steht, was getestet werden muss. Oben das, was vor dem Merge in `master` geprüft sein soll; darunter, was danach laufen darf. Haken setzen, wenn getestet; Fehler mit Log (Einstellungen → Log) melden.

**Was blockiert den Merge/die Version nicht:** Modpack-Installation und -Start in den Linux-VMs (Ubuntu, Fedora, Mint) lassen sich dort nicht testen; geprüft wird sie nur auf Arch (echte Hardware) und Windows. In den VMs zählen Installieren, Starten der App, Anmeldung und der Start von Minecraft.

**Pakete testen ohne Release:** Auf GitHub unter Actions → „Release“ → „Run workflow“ (Branch `master`) bauen. Ohne Tag entsteht kein Release; die Pakete hängen als Artefakte `linux` und `windows` am Lauf. `.deb`, `.rpm`, AppImage und Windows-Installer von dort testen. `modhaven-bin` lokal: die `.deb` neben den PKGBUILD legen und im Feld `source` die Adresse durch den lokalen Dateinamen ersetzen (nur eine Testkopie, nicht den PKGBUILD im Repo ändern), dann `makepkg -si`.

Erledigte Punkte stehen hier nicht mehr (Zusammenfassung in `HANDOFF.md`, Abschnitt „Linux“ und „Offene Punkte“). Bereits bestätigt: Discord-Status (Arch, Windows), Minecraft-Start und Anmeldung auf Arch, Ubuntu, Fedora und Mint.

## Muss vor dem Merge geprüft sein

- [x] (Windows) Geräte-Code beim Anmelden wird automatisch kopiert.
- [x] (Windows) Einstellung „modrinth://-Links mit Modhaven öffnen“ (und curseforge://) an: Link aus dem Browser öffnet Modhaven; der bisherige Eintrag der Modrinth-/CurseForge-App wird vorher in `<Konfigurationsordner>\<Typ>-handler-backup.reg` gesichert; aus: Eintrag ist wiederhergestellt (Link öffnet wieder die App) und die .reg-Datei ist weg.
- [x] (Linux, Arch) Forge-1.12.2-Modpack und Java 8 (unter Windows bestätigt).
- [x] Entdecken: erster Start lädt die Liste, danach (App neu starten) erscheint sie sofort mit „gespeichert vor …“; „Liste aktualisieren“ lädt neu; ohne Internet zeigt sie die gespeicherte Liste.
- [x] Instanz exportieren: der Speichern-Dialog öffnet sich (vorher Fehler „plugin:dialog|save not allowed by ACL“).
- [x] Gesperrte Mods: Eine gesperrte Mod in Modpack A von Hand laden und erkennen lassen; danach Modpack B mit derselben Mod installieren: sie darf dort nicht mehr als fehlend erscheinen (Datei in beiden Instanzen, gleicher Inhalt; Hardlink, falls das Dateisystem es kann).
- [x] Gesperrte Mods: nach dem Erkennen verschwindet die heruntergeladene `.jar` aus dem Downloads-Ordner und liegt in der Instanz; andere Dateien im Ordner bleiben.
- [x] Gesperrte Mods über 150 MB (z. B. The Immersive Music Mod, `timm-1.0.4.jar`): Die Datei im Downloads-Ordner wird erkannt und in die Instanz übernommen.
- [x] Speicher voll: Nach dem Update startet Modhaven mit allen Instanz-Icons, und ein Modpack lässt sich installieren, ohne `QuotaExceededError` im Log.

## Branch `fix-0.2.1`

- [ ] Instanz, die auf der Platte liegt, aber nicht in der Liste steht (z. B. Instanzordner von Hand in `instances` kopiert, mit neuer `id` in `modhaven-instance.json`), erscheint nach dem Neustart; Reihenfolge und Gruppen der anderen bleiben.
- [ ] (Windows) Portabel neu entpackt: es entsteht `Modhaven-Data`. Mit vorhandenem `Modhaven-Daten` daneben werden die alten Instanzen weiter angezeigt.

## Darf danach laufen

- [x] (Linux) Paket installieren, danach im Browser einen modrinth:// oder curseforge://-Link öffnen: Firefox/Chromium fragt nach der Anwendung und listet Modhaven; ein vorhandener Standard (Modrinth-App) bleibt unverändert. **Braucht ein sauberes System (VM, Windows Sandbox, frisches Konto), weil Einträge der anderen Apps sonst schon vorhanden sind.**
- [x] (Windows) Frische Installation: curseforge:// wird nicht mehr von selbst eingetragen (das Einschalten prüft der Punkt zu den Link-Schaltern oben). **Braucht ein sauberes System (VM, Windows Sandbox, frisches Konto), weil Einträge der anderen Apps sonst schon vorhanden sind.**
- [x] Log-Seite: Auswahl „Modhaven“ / Instanz; Instanz-Log läuft während des Spiels live mit; Kopieren und Ordner öffnen.
- [x] Instanz-Karten ohne Griff ziehen (Kacheln, Liste, Tabelle): Verschieben und Gruppenwechsel klappen; Knöpfe, Name und Icon reagieren weiter auf Klick.
- [x] Kachel-Menü „⋯“: In Gruppe verschieben (bestehende, neue, „Aus Gruppe nehmen“) und „Log anzeigen“.
- [x] Fenstergröße/Vollbild über `options.txt`, Wiederanzeigen des versteckten Fensters, Spielzeit in einem echten Start.
- [ ] (Linux) Titelleisten-Symbol: GNOME (Ubuntu/Fedora) und X11 (Mint): Symbol im Dock/Taskleiste, nur ein Fenster pro Start (Single-Instance). (KDE/Wayland ist mit den PKGBUILDs bestätigt.)
- [x] (Linux) Standard „Im Tray weiterlaufen“ auf KDE und Cinnamon.
- [x] (Linux) AppImage starten.
- [x] (Linux) Modpack-Installation auf Ubuntu, Fedora und Mint (in VMs nicht testbar, blockiert nichts; auf Arch geprüft).
