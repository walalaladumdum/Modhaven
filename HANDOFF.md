# Modhaven – Übergabe für eine andere KI

Stand: 13. Dezember 2026

Diese Datei beschreibt Modhaven und den aktuellen Entwicklungsstand. Vor Codeänderungen zuerst den Arbeitsbaum prüfen

## Projektziel

Modhaven ist ein Desktop-Launcher für Minecraft: Java Edition. Er soll Modpacks von **CurseForge und Modrinth gleichzeitig** auffindbar machen, Instanzen installieren und verwalten sowie Minecraft mit dem Microsoft-Konto der Nutzer starten. Die Oberfläche orientiert sich an einem modernen Launcher und ist keine eingebettete Website. Die App verwendet Tauri, nicht Electron; Details eines Modpacks werden innerhalb der App gezeigt.

## Technik und Entwicklung

- Tauri 2: Rust-Backend in `src-tauri/src/lib.rs`, Frontend mit TypeScript, Vite und CSS in `src/main.ts` und `src/styles.css`.
- Projektordner: `outputs/Modhaven.Tauri` (dieser Ordner).
- Start im Entwicklungsmodus: `pnpm install`, danach `pnpm tauri dev`.
- Frontend prüfen/bauen: `pnpm build`.
- Rust prüfen: `cargo check --offline --manifest-path src-tauri/Cargo.toml -j 1`.
- Release erstellen: `pnpm tauri build` (nur Benutzer-Installer) oder `pnpm installers` (Benutzer-Installer, System-Installer und portable ZIP im Ordner `release/`).
- Windows ist der bisherige Build-Zielzustand. Linux/macOS sind noch nicht verifiziert.

## Bereits umgesetzte Funktionen

### Entdecken und Instanzen

- Gemeinsame Suche in Modrinth und CurseForge, Filter für Minecraft-Version und Loader, Sortierung, Favoriten und Modpack-Vergleich.
- CurseForge-Ergebnisse werden anhand der Suchrelevanz einsortiert; vorher waren irrelevante Modrinth-Treffer vor passenden CurseForge-Modpacks. Der Nutzer bestätigte, dass die Suche danach wieder funktioniert.
- Modpack-Karten zeigen Bilder. Beim Anklicken öffnet sich die Detailseite innerhalb Modhaven.
- Instanzen erstellen und verwalten; Mods, Ressourcenpakete und Shader hinzufügen/entfernen und Mods aktivieren/deaktivieren.
- Pack-Updates prüfen, ohne sie automatisch anzuwenden.
- `.mrpack`- und CurseForge-`.zip`-Import sowie Export in Modrinth-/CurseForge-Formate; zusätzlich Modhaven-Archivformat.
- Instanzen umbenennen, optional auch den Ordnernamen ändern, Icons per Klick auswählen und Speicherordner verschieben oder scannen/wiederverbinden.
- Datenordner kann auf ein anderes Laufwerk gelegt und unter Windows/Linux geteilt werden. App-Konfiguration, Tokens und verwaltete Java-Laufzeiten bleiben betriebssystemspezifisch.
- Globale und instanzbezogene Vor-/Nachbefehle, Wrapper und Umgebungsvariablen. Instanz-Wrapper überschreibt den globalen Wrapper, wenn er gesetzt ist; ein leeres Instanzfeld übernimmt den globalen. Vorbefehle laufen global, dann für die Instanz; Nachbefehle laufen zuerst für die Instanz, dann global. Umgebungsvariablen der Instanz überschreiben globale Werte; Modhaven-Kontextvariablen werden danach gesetzt.
- Arbeitsspeicher wird pro Instanz manuell in GB eingestellt (die frühere automatische Zuweisung wurde entfernt). Beim Installieren eines Packs wird die Autorenempfehlung (`recommendedRam`) als Maximalwert übernommen, begrenzt durch das sichere Systemmaximum; höhere Nutzerwerte werden nicht gesenkt.
- Pro Instanz einstellbar: Minecraft-Anzeigemodus, Vollbild oder feste Fenstergröße. Diese Werte werden in `.minecraft/options.txt` geschrieben.
- Optionales globales Ausblenden des Modhaven-Fensters während Minecraft läuft; das Fenster soll nach Spielende wieder erscheinen.
- Spielzeit wird pro Instanz addiert und nach Ende des Spielprozesses über ein Tauri-Event in der Instanzenliste aktualisiert.

### Konto, Skins und Richtlinien

- Microsoft Device Code Login, Token-Erneuerung und Speicherung des Refresh-Tokens im Betriebssystem-Schlüsselspeicher.
- Der frühere Knopf „Verbindung testen“ wurde entfernt (der Backend-Befehl `test_microsoft_login` existiert noch).
- Skin-PNG für Steve/Alex hochladen; vorhandene Minecraft-Capes aktivieren oder ausblenden. Eigene Capes können nicht hochgeladen werden.
- CurseForge-Downloads beachten Verfügbarkeit und Dritthersteller-Downloadbeschränkungen. Blockierte Dateien nicht über alternative Quellen oder durch Umgehung laden.
- CurseForge API-Key kann in den Einstellungen eingetragen werden. Die Microsoft Client-ID ist als Konstante im Backend hinterlegt.

### Seit dem 9. Dezember ergänzt

- **Start:** Gemeinsamer Cache unter `<Speicherort>/shared` (Bibliotheken, Assets, Versionen, `verified-files.json`, Mod-Cache mit Hardlinks), parallele Downloads, lokale Versions-JSON zuerst, Java-Prüfung gecacht, Modloader wird schon nach dem Erstellen/Installieren vorinstalliert (Marker `.modhaven-installed`), Microsoft-Login beim App-Start erneuert und nur im RAM gehalten (12 h). Forge/NeoForge: Classpath ohne Duplikate, `${version_name}` = Client-JAR, Natives für alte LWJGL-Versionen (MC ≤ 1.18.x) werden extrahiert, Microsoft-429-Wiederholung.
- **Blockierte CurseForge-Mods:** werden nicht umgangen. Sie landen in `modhaven-blocked-mods.json` der Instanz und im Dialog/Kartenknopf „Fehlende Mods“. Der Downloads-Ordner wird nach `.jar` und `.zip` durchsucht (Treffer per CurseForge-Fingerprint, gespeichertem Hash oder Dateiname); Resource Packs gehen nach `resourcepacks`, Shader nach `shaderpacks`.
- **Mod-Erkennung:** Hash-Abgleich (Modrinth SHA-1, CurseForge MurmurHash2-Fingerprint) und echte Dateinamen; Knopf „Dateinamen korrigieren“ im Inhalte-Dialog. Die Erkennung läuft im Hintergrund, Befehle wie `list_instance_mods` und `get_blocked_mods` sind async (`spawn_blocking`), damit die Oberfläche nicht einfriert.
- **Oberfläche:** animierte 3D-Skin-Vorschau mit Cape (reines Canvas), Instanzen per Griff ziehen und gruppieren (Gruppen und Reihenfolge nur im localStorage), Instanz-Einstellungen scrollbar mit Abschnitt „Instanz verwalten“, Versionsfilter der Suche mit 15 festen Versionen, Log-Ordner öffnen (`open_log_folder`), Pfadanzeigen ohne `\\?\`.
- **Tray und Links:** Tray-Symbol, optionales „Beim Schließen in die Systemablage“ (Standard an, `localStorage`-Schlüssel `modhaven-close-to-tray`), Single-Instance, `curseforge://install?addonId=…&fileId=…` (Deep-Link-Plugin, Installationsdialog für das Pack).
- **Einstellungen:** `modhaven-settings.json` im App-Konfigurationsordner (`storageRoot`, `javaFolder`, `launch`); die früheren Dateien `storage-root.txt`, `java-folder.txt`, `launch-settings.json` werden beim Start übernommen und gelöscht. `microsoft-profile.json` bleibt getrennt.
- **Verteilung:** Nur NSIS-Installer. Benutzer-Installer (Standard, ohne Admin) und System-Installer (`src-tauri/tauri.system.conf.json`), gebaut mit `pnpm installers` (`scripts/build-installers.mjs`). Portabler Modus: `portable.txt` neben der exe, Daten in `Modhaven-Daten` (auch WebView-Daten über `WEBVIEW2_USER_DATA_FOLDER`). Eine GitHub-Actions-Automatik für Windows/Linux-Pakete wurde besprochen, aber noch nicht gebaut.

## Git- und Arbeitsbaumstatus

- Branch: `master`; Remote: `https://github.com/walalaladumdum/Modhaven.git`.
- Der große Block aus Start-, Mod-, Oberflächen- und Verteilungsänderungen (siehe oben) wurde vom Nutzer lokal getestet (alle bisher probierten Modpacks starteten) und soll in einem gemeinsamen Commit auf `master` landen. Claude hatte für diesen Push keinen GitHub-Zugriff; der Nutzer committet und pusht selbst.
- Vor Änderungen `git status --short` und `git diff` lesen. Änderungen nicht verwerfen, zurücksetzen oder versehentlich überschreiben.
- Im Projektstamm liegen möglicherweise `modhaven.exe` und `release/`; nicht annehmen, dass sie die aktuellen Quellen enthalten. `release/` gehört nicht ins Repository (steht in `.gitignore`).

## Verifikation und bekannte offene Punkte

- Für den Commit `9b03512` waren `pnpm build`, `cargo check` und `git diff --check` erfolgreich.
- Die danach hinzugekommenen, uncommitteten Log-/Java-Änderungen wurden beim letzten Stand **nicht von uns manuell in der GUI getestet**. Erst nach Prüfung dieser Änderungen erneut `pnpm build` und `cargo check` ausführen.
- Der Release-Build hatte zuvor lange beim optimierten Rust-Build/Linken gedauert und wurde in einer früheren Sitzung abgebrochen. Nicht behaupten, dass eine aktuelle Release-EXE erstellt wurde, ohne Zeitstempel/Inhalt zu prüfen.
- Fenstergröße und Vollbild über Minecrafts `options.txt`, das Wiederanzeigen des versteckten Tauri-Fensters und die Spielzeit sollten in einem echten Minecraft-Start noch praktisch geprüft werden.
- Spielzeit wird erst nach Prozessende geschrieben. Wird Modhaven während der laufenden Sitzung beendet, kann die aktuelle Sitzung ungezählt bleiben. Bei Wrappern muss geprüft werden, ob die Laufzeit dem Minecraft-Prozess und nicht nur einem kurzlebigen Launcher-Prozess entspricht.
- Der Nutzer berichtete früher den Microsoft-Fehler `HTTP 403 Forbidden: Invalid app registration` und reichte eine Anfrage zur Prüfung der Minecraft-App-ID ein. Später funktionierte die Anmeldung in Modhaven zeitweise, aber beim GitHub-Push war der gespeicherte `gh`-Token ungültig. Microsoft- und GitHub-Status jeweils frisch prüfen, statt ältere Meldungen als aktuellen Zustand anzunehmen.
- Keine Tests hinzufügen oder ausführen, sofern der Nutzer nicht darum bittet. Build-/Typprüfungen sind davon zu unterscheiden.

## Zusammenarbeit mit dem Nutzer

Der Nutzer bevorzugt konkrete Änderungen an der App und verständliche, knappe Erklärungen auf Deutsch. Er baut die App häufig selbst. Änderungen wurden zuletzt als Python-Skripte mit Textanker (`apply_*.py`) geliefert, die der Nutzer im Projektordner ausführt; sie brechen ohne Änderung ab, wenn ein Anker nicht passt. Die Linux-Prüfumgebung von Claude kompiliert nur (`cargo check`, `tsc`); GUI und Windows-Verhalten sind dort nicht getestet. Vorhandene Funktionen und nicht committete Änderungen sorgfältig erhalten. Ein Commit- oder Push-Wunsch ist ausdrücklich auszuführen, wenn die Zugangsdaten funktionieren; die letzte Commit-Nachricht allein beschreibt nicht notwendigerweise alle enthaltenen älteren Änderungen.
