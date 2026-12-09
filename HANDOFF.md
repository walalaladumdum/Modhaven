# Modhaven – Übergabe für eine andere KI

Stand: 9. Dezember 2026

Diese Datei beschreibt Modhaven und den aktuellen Entwicklungsstand. Vor Codeänderungen zuerst den Arbeitsbaum prüfen: Es gibt bereits **nicht committete Änderungen**, die erhalten bleiben müssen.

## Projektziel

Modhaven ist ein Desktop-Launcher für Minecraft: Java Edition. Er soll Modpacks von **CurseForge und Modrinth gleichzeitig** auffindbar machen, Instanzen installieren und verwalten sowie Minecraft mit dem Microsoft-Konto der Nutzer starten. Die Oberfläche orientiert sich an einem modernen Launcher und ist keine eingebettete Website. Die App verwendet Tauri, nicht Electron; Details eines Modpacks werden innerhalb der App gezeigt.

## Technik und Entwicklung

- Tauri 2: Rust-Backend in `src-tauri/src/lib.rs`, Frontend mit TypeScript, Vite und CSS in `src/main.ts` und `src/styles.css`.
- Projektordner: `outputs/Modhaven.Tauri` (dieser Ordner).
- Start im Entwicklungsmodus: `pnpm install`, danach `pnpm tauri dev`.
- Frontend prüfen/bauen: `pnpm build`.
- Rust prüfen: `cargo check --offline --manifest-path src-tauri/Cargo.toml -j 1`.
- Release erstellen: `pnpm tauri build`.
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
- RAM wird anhand der Systemspeichergrenze empfohlen; CurseForge-`recommendedRam` und ausdrückliche Autorenempfehlungen werden berücksichtigt.
- Pro Instanz einstellbar: Minecraft-Anzeigemodus, Vollbild oder feste Fenstergröße. Diese Werte werden in `.minecraft/options.txt` geschrieben.
- Optionales globales Ausblenden des Modhaven-Fensters während Minecraft läuft; das Fenster soll nach Spielende wieder erscheinen.
- Spielzeit wird pro Instanz addiert und nach Ende des Spielprozesses über ein Tauri-Event in der Instanzenliste aktualisiert.

### Konto, Skins und Richtlinien

- Microsoft Device Code Login, Token-Erneuerung und Speicherung des Refresh-Tokens im Betriebssystem-Schlüsselspeicher.
- Verbindungstest kann den Minecraft-Spielernamen anzeigen, ohne Minecraft zu starten.
- Skin-PNG für Steve/Alex hochladen; vorhandene Minecraft-Capes aktivieren oder ausblenden. Eigene Capes können nicht hochgeladen werden.
- CurseForge-Downloads beachten Verfügbarkeit und Dritthersteller-Downloadbeschränkungen. Blockierte Dateien nicht über alternative Quellen oder durch Umgehung laden.
- CurseForge API-Key kann in den Einstellungen eingetragen werden. Die Microsoft Client-ID ist als Konstante im Backend hinterlegt.

## Git- und Arbeitsbaumstatus

- Branch: `master`; Remote: `https://github.com/walalaladumdum/Modhaven.git`.
- Letzter bekannter Commit: `9b03512` – `Add launch options and playtime tracking`.
- Beim letzten Statusabgleich waren `HEAD` und lokaler `origin/master` auf demselben Commit. Der Nutzer hatte den Push selbst übernommen, nachdem die GitHub-CLI-Anmeldung in der Codex-Umgebung einen ungültigen Token meldete.
- **Der Arbeitsbaum ist aktuell nicht sauber.** Zuletzt geändert, aber nicht committet: `src-tauri/src/lib.rs`, `src/main.ts`, `src/styles.css`.
- Diese uncommitteten Änderungen scheinen Diagnose-/Startverbesserungen zu enthalten: neue Log-Seite in der Seitenleiste, `modhaven.log` im App-Konfigurationsordner, Log lesen/leeren/Ordner öffnen, ausführliche Minecraft-Startlogs, Fallback-Auswahl für Mojang-Java-Runtimes und das Entfernen des Windows-`\\?\`-Pfadpräfixes aus Java-Argumenten. `src-tauri/src/lib.rs` wurde dabei deutlich umgebaut.
- Vor Änderungen `git status --short` und `git diff` lesen. Änderungen nicht verwerfen, zurücksetzen oder versehentlich überschreiben. Erst nach Sichtung dieser Diagnoseänderungen entscheiden, ob sie fertig sind und in einen eigenen Commit gehören.
- Im Projektstamm liegt eine `modhaven.exe`, die im letzten `git status` nicht angezeigt wurde (wahrscheinlich ignoriert). Nicht annehmen, dass sie die nicht committeten Quellen enthält.

## Verifikation und bekannte offene Punkte

- Für den Commit `9b03512` waren `pnpm build`, `cargo check` und `git diff --check` erfolgreich.
- Die danach hinzugekommenen, uncommitteten Log-/Java-Änderungen wurden beim letzten Stand **nicht von uns neu gebaut oder manuell in der GUI getestet**. Erst nach Prüfung dieser Änderungen erneut `pnpm build` und `cargo check` ausführen.
- Der Release-Build hatte zuvor lange beim optimierten Rust-Build/Linken gedauert und wurde in einer früheren Sitzung abgebrochen. Nicht behaupten, dass eine aktuelle Release-EXE erstellt wurde, ohne Zeitstempel/Inhalt zu prüfen.
- Fenstergröße und Vollbild über Minecrafts `options.txt`, das Wiederanzeigen des versteckten Tauri-Fensters und die Spielzeit sollten in einem echten Minecraft-Start noch praktisch geprüft werden.
- Spielzeit wird erst nach Prozessende geschrieben. Wird Modhaven während der laufenden Sitzung beendet, kann die aktuelle Sitzung ungezählt bleiben. Bei Wrappern muss geprüft werden, ob die Laufzeit dem Minecraft-Prozess und nicht nur einem kurzlebigen Launcher-Prozess entspricht.
- Der Nutzer berichtete früher den Microsoft-Fehler `HTTP 403 Forbidden: Invalid app registration` und reichte eine Anfrage zur Prüfung der Minecraft-App-ID ein. Später funktionierte die Anmeldung in Modhaven zeitweise, aber beim GitHub-Push war der gespeicherte `gh`-Token ungültig. Microsoft- und GitHub-Status jeweils frisch prüfen, statt ältere Meldungen als aktuellen Zustand anzunehmen.
- Keine Tests hinzufügen oder ausführen, sofern der Nutzer nicht darum bittet. Build-/Typprüfungen sind davon zu unterscheiden.

## Zusammenarbeit mit dem Nutzer

Der Nutzer bevorzugt konkrete Änderungen an der App und verständliche, knappe Erklärungen auf Deutsch. Er baut die App häufig selbst. Vorhandene Funktionen und nicht committete Änderungen sorgfältig erhalten. Ein Commit- oder Push-Wunsch ist ausdrücklich auszuführen, wenn die Zugangsdaten funktionieren; die letzte Commit-Nachricht allein beschreibt nicht notwendigerweise alle enthaltenen älteren Änderungen.
