# Modhaven – Übergabe für eine andere KI

Stand: 18. Dezember 2026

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
- Windows ist der bisherige Build-Zielzustand und wird vom Nutzer getestet. Linux läuft nachweislich auf Arch (KDE, Wayland; siehe „Linux-Teststand“) und wird über GitHub Actions als `.deb`/`.rpm`/`.AppImage` gebaut, diese Pakete sind aber noch nie gestartet worden; weitere Distributionen (Fedora, Ubuntu, Mint, Zorin u. a.) sollen vom Arch-Nutzer in VMs getestet werden; macOS ist nicht verifiziert.

## Bereits umgesetzte Funktionen

### Entdecken und Instanzen

- Gemeinsame Suche in Modrinth und CurseForge, Filter für Minecraft-Version und Loader, Sortierung, Favoriten und Modpack-Vergleich.
- CurseForge-Ergebnisse werden anhand der Suchrelevanz einsortiert; vorher waren irrelevante Modrinth-Treffer vor passenden CurseForge-Modpacks. Der Nutzer bestätigte, dass die Suche danach wieder funktioniert.
- Modpack-Karten zeigen Bilder. Beim Anklicken öffnet sich die Detailseite innerhalb Modhaven.
- Instanzen erstellen und verwalten; Mods, Ressourcenpakete und Shader hinzufügen/entfernen und Mods aktivieren/deaktivieren.
- Pack-Updates prüfen, ohne sie automatisch anzuwenden.
- `.mrpack`- und CurseForge-`.zip`-Import sowie Export in Modrinth-/CurseForge-Formate; zusätzlich Modhaven-Archivformat.
- Instanzen umbenennen, optional auch den Ordnernamen ändern, Icons per Klick auswählen und Speicherordner verschieben oder scannen/wiederverbinden.
- Datenordner kann auf ein anderes Laufwerk gelegt und unter Windows/Linux geteilt werden. App-Konfiguration und Tokens bleiben betriebssystemspezifisch; die verwaltete Java-Laufzeit liegt im Speicherort.
- Globale und instanzbezogene Vor-/Nachbefehle, Wrapper und Umgebungsvariablen. Instanz-Wrapper überschreibt den globalen Wrapper, wenn er gesetzt ist; ein leeres Instanzfeld übernimmt den globalen. Vorbefehle laufen global, dann für die Instanz; Nachbefehle laufen zuerst für die Instanz, dann global. Umgebungsvariablen der Instanz überschreiben globale Werte; Modhaven-Kontextvariablen werden danach gesetzt.
- Arbeitsspeicher wird pro Instanz manuell in GB eingestellt (die frühere automatische Zuweisung wurde entfernt). Beim Installieren eines Packs wird die Autorenempfehlung (`recommendedRam`) als Maximalwert übernommen, begrenzt durch das sichere Systemmaximum; höhere Nutzerwerte werden nicht gesenkt.
- Pro Instanz einstellbar: Minecraft-Anzeigemodus, Vollbild oder feste Fenstergröße. Diese Werte werden in `.minecraft/options.txt` geschrieben.
- Optionales globales Ausblenden des Modhaven-Fensters während Minecraft läuft; das Fenster soll nach Spielende wieder erscheinen.
- Spielzeit wird pro Instanz addiert und nach Ende des Spielprozesses über ein Tauri-Event in der Instanzenliste aktualisiert.

### Konto, Skins und Richtlinien

- Microsoft Device Code Login, Token-Erneuerung und Speicherung des Refresh-Tokens im Betriebssystem-Schlüsselspeicher.
- Der frühere Knopf „Verbindung testen“ wurde entfernt (der Backend-Befehl `test_microsoft_login` existiert noch).
- Skin-PNG hochladen (Steve/Alex-Modell wird in der Skin-Bibliothek automatisch aus dem Bild erkannt, im alten Bereich oben wählbar); vorhandene Minecraft-Capes aktivieren oder ausblenden. Eigene Capes können nicht hochgeladen werden.
- CurseForge-Downloads beachten Verfügbarkeit und Dritthersteller-Downloadbeschränkungen. Blockierte Dateien nicht über alternative Quellen oder durch Umgehung laden.
- CurseForge API-Key kann in den Einstellungen eingetragen werden. Die Microsoft Client-ID ist als Konstante im Backend hinterlegt.

### Seit dem 9. Dezember ergänzt

- **Start:** Gemeinsamer Cache unter `<Speicherort>/shared` (Bibliotheken, Assets, Versionen, `verified-files.json`, Mod-Cache mit Hardlinks), parallele Downloads, lokale Versions-JSON zuerst, Java-Prüfung gecacht, Modloader wird schon nach dem Erstellen/Installieren vorinstalliert (Marker `.modhaven-installed`), Microsoft-Login beim App-Start erneuert und nur im RAM gehalten (12 h). Forge/NeoForge: Classpath ohne Duplikate, `${version_name}` = Client-JAR, Natives für alte LWJGL-Versionen (MC ≤ 1.18.x) werden extrahiert, Microsoft-429-Wiederholung.
- **Blockierte CurseForge-Mods:** werden nicht umgangen. Sie landen in `modhaven-blocked-mods.json` der Instanz und im Dialog/Kartenknopf „Fehlende Mods“. Der Downloads-Ordner wird nach `.jar` und `.zip` durchsucht (Treffer per CurseForge-Fingerprint, gespeichertem Hash oder Dateiname); Resource Packs gehen nach `resourcepacks`, Shader nach `shaderpacks`.
- **Mod-Erkennung:** Hash-Abgleich (Modrinth SHA-1, CurseForge MurmurHash2-Fingerprint) und echte Dateinamen; Knopf „Dateinamen korrigieren“ im Inhalte-Dialog. Die Erkennung läuft im Hintergrund, Befehle wie `list_instance_mods` und `get_blocked_mods` sind async (`spawn_blocking`), damit die Oberfläche nicht einfriert.
- **Oberfläche:** animierte 3D-Skin-Vorschau mit Cape (reines Canvas), Instanzen per Griff ziehen und gruppieren (Gruppen und Reihenfolge nur im localStorage), Instanz-Einstellungen scrollbar mit Abschnitt „Instanz verwalten“, Versionsfilter der Suche mit 15 festen Versionen, Log-Ordner öffnen (`open_log_folder`), Pfadanzeigen ohne `\\?\`.
- **Tray und Links:** Tray-Symbol, optionales „Beim Schließen in die Systemablage“ (Standard an, `localStorage`-Schlüssel `modhaven-close-to-tray`), Single-Instance, `curseforge://install?addonId=…&fileId=…` (Deep-Link-Plugin, Installationsdialog für das Pack).
- **Einstellungen:** `modhaven-settings.json` im App-Konfigurationsordner (`storageRoot`, `javaFolder`, `launch`); die früheren Dateien `storage-root.txt`, `java-folder.txt`, `launch-settings.json` werden beim Start übernommen und gelöscht. `microsoft-profile.json` bleibt getrennt.
- **Verteilung:** Nur NSIS-Installer. Benutzer-Installer `Modhaven-Setup-User.exe` (Standard, ohne Admin) und System-Installer `Modhaven-Setup-System.exe` (`src-tauri/tauri.system.conf.json`), gebaut mit `pnpm installers` (`scripts/build-installers.mjs`). Portabler Modus: `portable.txt` neben der exe, Daten in `Modhaven-Daten` (auch WebView-Daten über `WEBVIEW2_USER_DATA_FOLDER`). Eine GitHub-Actions-Automatik für Windows/Linux-Pakete wurde besprochen, aber noch nicht gebaut.

### Seit dem 13. Dezember ergänzt (Commit `325e12a`)

- **Menü „Hinzufügen“:** `manageMods` zeigt nur installierte Inhalte; das Suchfeld filtert sie live. `addContent` ist ein eigenes Menü mit Tabs (Mods/Ressourcenpakete/Shader), Suche und – bei Mods – Empfehlungen (`suggest_mods`, feste Modrinth-Slug-Liste `SUGGESTED_MODS`, gefiltert nach Version und Loader über die Modrinth-Versions-API; Vanilla hat keine Empfehlungen).
- **Abhängigkeiten:** `get_required_dependencies` (Modrinth `dependency_type == required`, CurseForge `relationType == 3`); `installDependencies` im Frontend installiert rekursiv bis Tiefe 3 und überspringt vorhandene Mods (Abgleich über Quelle+ID oder Titel). Nicht installierbare Abhängigkeiten stehen in der Meldung.
- **Mod suchen:** Knopf auf „Meine Instanzen“ (`findModDialog`, `findModDetail`); `get_mod_compatibility` liefert unterstützte Release-Versionen und Loader (Modrinth: alle Versionen, CurseForge: `latestFilesIndexes`, braucht API-Key); legt die Instanz mit empfohlener Loader-Version an und installiert Mod plus Abhängigkeiten.
- **Oberfläche:** Instanzen als Kacheln/Liste/Tabelle (`instanceViewMode`, localStorage `modhaven-instance-view`); Favoriten und Vergleich nicht mehr in der Seitenleiste, sondern als Knöpfe in „Entdecken“; Skin-Vorschau lädt Mojang-Texturen über https (CSP erlaubt nur https für Bilder).
- **Start:** Fenster-Hintergrund `#111713`; `FRONTEND_READY`/`frontend_ready` und ein Watchdog in `setup` (Log der WebView2-Version, nach 10 s Neuladen, nach weiteren 10 s einmaliger Selbstneustart mit Umgebungsvariable `MODHAVEN_RESTART`, kein Neustart-Loop). Im Debug-Build ist Single-Instance aus und Schließen-in-die-Ablage standardmäßig aus. Ursache des leeren Fensters laut Nutzer: WebView2 startet ab und zu nicht.

### Seit dem 14. Dezember ergänzt (Skripte 39–53)

- **Kommandozeile:** `-h/--help`, `-V/--version`, `-l/--launch NAME`, `-w/--show NAME`, `-I/--import DATEI|curseforge://`, `-d/--dir ORDNER` (`parse_cli`, `CLI_DIR` überschreibt `portable_dir()`, überspringt Single-Instance). Ausgabe über `print_console` (Windows: AttachConsole + WriteConsoleW). Läuft Modhaven schon, leitet der Single-Instance-Callback die Argumente weiter (`PENDING_CLI`, `take_cli_actions`, Event `cli-action`). Instanz-Desktop-Verknüpfung (`create_instance_shortcut`: Windows .lnk per PowerShell, Linux .desktop). Windows-GUI-Programme zeigen die Konsolenausgabe nur nach `start /wait`.
- **Beenden:** `stop_instance(instance_id, force)`; sanft = `taskkill /T` bzw. `kill -TERM`, nach 15 s bietet die Oberfläche „Erzwingen“ (`/F` bzw. `-KILL`). PIDs in `instance_pids()`.
- **Java-Argumente:** global (`LaunchSettings.java_args`) und pro Instanz (`InstanceInfo.java_args`), nach `-Xms/-Xmx`; eigene `-Xms/-Xmx` werden ignoriert (`split_arguments`).
- **Themes:** Farben in `styles.css` als `hsl(calc(H + var(--hue-shift)) calc(S% * var(--sat)) L%)`; Themes per `:root[data-theme=…]`, gespeichert in localStorage `modhaven-theme`, `index.html` setzt es vor dem ersten Zeichnen.
- **Optionen abgleichen:** optional pro Instanz (`sync_options`) und global nach Kategorien (controls, graphics, sound, language, servers); Master `<shared>/synced-options.json` und `synced-servers.dat`; getrennt nach alt (<1.13) und modern. Ablauf: `sync_options_before_launch` / `sync_options_after_exit`.
- **Discord Rich Presence:** Crate `discord-rich-presence`, `DISCORD_APP_ID` in `lib.rs`, Standard aus (Settings-Schlüssel `discordRpc`).
- **Sprachen (Deutsch/Englisch):** `src/i18n.ts` übersetzt zur Laufzeit per DOM-Overlay (MutationObserver); deutscher Quelltext bleibt im Code, Wörterbuch `src/i18n-en.ts` (Schlüssel deutsch mit `{}`-Platzhaltern, Werte englisch mit `{0}`, `{1}`). Sprache: localStorage `modhaven-language` (auto/de/en), auto = Systemsprache. Dialogtitel über `tr()`. Backend-Texte (Fehler, Status) kommen als Strings und werden im Frontend übersetzt; `UI_LANG`/`ui_german()` nur für `--help`, Discord-Text und Tray (`set_tray_language`). Der Log bleibt deutsch. Neue Texte: Eintrag in `i18n-en.ts` ergänzen, sonst bleibt der Text deutsch. NSIS-Installer: Deutsch + Englisch.
- **Icon:** neues App-Icon (isometrischer Grasblock, eigene Zeichnung) in `src-tauri/icons`; Seitenleisten-Logo als Inline-SVG. Installer-Dateiname: `Modhaven-Setup-User.exe`.

### Seit dem 16. Dezember ergänzt (Skripte 54–58)

- **Stilles Starten:** Das Hauptfenster ist in `tauri.conf.json` `visible: false`; `setup` zeigt es, außer bei `--launch` (ohne `--show`/`--import`) mit eingeschaltetem „Modhaven beim Spielen ausblenden“ (`quiet_launch`). Bei Fehlern/nicht gefundener Instanz zeigt das Frontend es über `show_window` wieder.
- **Start-Lag:** Mod-Erkennung (`identifyAllMods`) startet erst nach 8 s und höchstens einmal pro Instanz und Tag (localStorage `modhaven.identified`), Größenberechnung läuft nacheinander (`sizeQueue`). Startseite ist „Meine Instanzen“, wenn Instanzen existieren (außer bei Rückkehr von einer Anbieterseite).
- **Pack verknüpfen:** `InstanceInfo.pack_source`; beim Import liest `read_pack_link` die CurseForge-App (`minecraftinstance.json`: `installedModpack`/`projectID`/`fileID`, Format nicht an echten Dateien geprüft) und ältere Modrinth-Profile (`profile.json` → `linked_data`). Manuell über Instanz-Einstellungen → „Modpack verknüpfen“ (`linkPackDialog`, Befehl `link_instance_pack`). Die Update-Prüfung betrifft nur Instanzen mit Modpack-Daten; Imports ohne Daten (z. B. selbst erstellte) werden übersprungen.
- **Skin-Bibliothek:** lokale PNGs in `<Config>/skins/` mit `library.json` (`skin_library_*`-Befehle, Anlegen über `upload_minecraft_skin`); Karten mit festen 3D-Vorschauen (`createSkinViewer(canvas,{still:true})`), Modell wird per Bild erkannt (`detectSlim`). Cape-Galerie mit Vorschau (`drawCapeThumb`), Klick legt das Cape direkt an bzw. blendet es aus. Dropdown und Knöpfe der alten Cape-Steuerung sind nur noch per CSS versteckt (Handler bleiben).
- Compiler-Warnungen `mods_dir`/`system_memory` entfernt.

### Seit dem 17. Dezember ergänzt (Skripte 59–62)

- **Java-Download repariert (59):** Mojangs Runtime-Dateien (`lzma`-Variante) sind altes LZMA, kein XZ. `download_file` in `vendor/mc-launcher-core/src/utils/helper.rs` wählt den Decoder am Dateikopf (`FD 37 7A 58 5A 00` = XZ, sonst `lzma_decompress`). Vorher: „Invalid XZ magic“, wenn kein System-Java gefunden wurde.
- **Java-Ordner (61):** Verwaltete Laufzeit liegt flach in `<Speicherort>/runtime/<mojang-name>-<plattform>/` (z. B. `java-runtime-delta-windows-x64`, darin `bin/`, `.version`, `<name>.sha1`), also neben `instances` und `shared`, nicht mehr in AppData. `runtime_dir()` in `vendor/mc-launcher-core/src/runtime/mod.rs`; der Name kommt aus `javaVersion.component` der Versions-JSON. Skript 60 war eine Vorstufe und wird von 61 ersetzt.
- **Java-Abgleich (62):** `is_runtime_outdated` vergleicht die `.version`-Datei mit dem Manifest-Stand bei Mojang (höchstens alle 12 h, Marker `.last-check`, 8 s Timeout). Fehlende `.version` = unvollständige Installation → neu laden. Bei Netzfehler oder fehlgeschlagenem Update wird die vorhandene Laufzeit weiter benutzt. Ein manuell gesetztes oder gefundenes System-Java (z. B. Modrinth) bleibt unberührt. Der Nutzer hat bestätigt, dass die Laufzeit im neuen Ordner landet; der Update-Pfad selbst wurde noch nicht auf echtem Windows ausgelöst.

### Veröffentlichung (Skript 63)

- **Release-Workflow:** `.github/workflows/release.yml`, Auslöser: Tag `v*` oder manuell (`workflow_dispatch`). Jobs `windows` (`pnpm installers` → Benutzer-/System-Installer, portable ZIP), `linux` (ubuntu-22.04, `pnpm tauri build --bundles deb,rpm,appimage`) und `publish` (legt einen **Release-Entwurf** mit `softprops/action-gh-release` an, nur bei Tags). Der Workflow lief beim Schreiben noch nie; Fehler beim ersten Lauf anhand des Actions-Logs beheben.
- **Linux:** Kompilierfehler (E0716) in `total_physical_memory_bytes` behoben (`meminfo`-String vorher an eine Variable binden). Release-Build unter Linux kompiliert; das Verpacken konnte lokal nicht geprüft werden (fehlende `libayatana-appindicator`), der Workflow installiert sie. Außer dem Start auf Arch/KDE ist das Linux-Laufzeitverhalten (Tray, Deep-Link, Discord, Fenster) nicht im Einzelnen geprüft.
- **Paketangaben:** `publisher`, `category: Game`, `license: MIT`, Kurz-/Langbeschreibung in `tauri.conf.json`; `description`/`authors` in `Cargo.toml`.
- **Neue Version:** Versionsnummer in `package.json`, `tauri.conf.json` und `Cargo.toml` erhöhen, dann Tag `vX.Y.Z` pushen. Windows-Installer sind nicht signiert (SmartScreen-Warnung).

### Seit dem 19. Dezember ergänzt (Skripte 64–71)

- **Version (64, 66):** Die Seitenleiste zeigt die Version aus `package.json` (Vite-`define` `__APP_VERSION__`, Import mit `with { type: "json" }`), nicht mehr fest „0.2“. Die User-Agent-Strings der Netzwerkanfragen in `lib.rs` nutzen `env!("CARGO_PKG_VERSION")`. Die Version muss in `package.json`, `tauri.conf.json` und `Cargo.toml` gleich sein.
- **Beispielpfad (65):** Das Feld „Java-Ordner“ zeigt `C:/Users/Name/AppData/Roaming/ModrinthApp/meta/java_versions` als Beispiel.
- **Linux (67, Rückmeldung eines Arch-Nutzers):** `java_installations_in` durchsucht unter Linux/macOS jetzt `/usr/lib/jvm`, `/usr/lib64/jvm`, `/usr/java`, `/usr/local/java`, `/opt/java`, `/opt/jdk`, unter macOS `/Library/Java/JavaVirtualMachines` und im Home `.sdkman/candidates/java`, `.jdks`, Modrinth-/Prism-Ordner, `.minecraft/runtime`; Symlinks werden per `canonicalize` aufgelöst (keine Duplikate). `color-scheme: dark` in `styles.css` gegen hellen Hintergrund nativer Bedienelemente (Vermutung, vom Nutzer noch nicht bestätigt). `packaging/linux/modhaven.desktop` für das Symbol unter Wayland (app_id vermutlich `modhaven`, ungeprüft).
- **Aktuell beliebte Modpacks (71):** Die Startliste (ohne Suchbegriff) ist nicht mehr nach Gesamt-Downloads sortiert. `search_modrinth` holt bei Modpacks ohne Suchbegriff drei Listen (`downloads`, `follows`, `newest`, je 100), behält nur Packs mit `date_modified` in den letzten 120 Tagen (sonst alle, wenn weniger als 10 übrig) und sortiert nach `trend_score` = Downloads·100 / (Alter in Tagen + 30), dann die ersten 40; `iso_days`/`today_days` rechnen Datumsangaben ohne `chrono`. `search_packs` mischt ohne Suchbegriff Modrinth (Trend) und CurseForge (`sortField=2`, Beliebtheit) abwechselnd. Überschrift „Aktuell beliebte Modpacks“. Die Modrinth-Bewertung ist eine Annäherung (die Schnittstelle hat keinen Trend-Index) und wurde nicht gegen die echte API getestet; der Nutzer fand die Liste gut. Das Java-Beispiel im Einstellungsfeld richtet sich nach dem Betriebssystem (`javaFolderExample`).
- **Wayland/KDE-Symbol (Rückmeldung Arch-Nutzer):** Fenster-app_id und Desktop-Datei heißen `modhaven` (per KWin `queryWindowInfo` bestätigt). Mit der von Hand nach `~/.local/share/icons` kopierten Variante zeigte die KDE-Titelleiste das Wayland-Logo; nach dem Entfernen und mit den systemweit installierten Symbolen aus dem Paket (32/128/512 px) stimmt es. Die README-Anleitung nennt jetzt alle drei Größen. `optdepends` der PKGBUILDs nutzt `java-runtime` (virtuelles Paket) statt `jre-openjdk`.
- **Arch-Pakete (68):** `packaging/linux/arch/modhaven-git` (letzter Commit), `modhaven` (Tag `v$pkgver`) und `modhaven-bin` (`.deb` aus dem Release; Prüfsummen nach dem Release mit `updpkgsums`). Abhängigkeiten stehen explizit drin; gebaut wird mit `pnpm tauri build --no-bundle`. `makepkg` lief beim Arch-Nutzer für `modhaven-git` erfolgreich, nachdem `options=('!lto')` ergänzt wurde (ohne das scheitert der Linker mit `undefined symbol ring_core_*`, weil makepkg LTO-Bitcode aus den C-Teilen von `ring` erzeugt); `modhaven` und `modhaven-bin` sind noch ungetestet. Die PKGBUILDs liegen unter `packaging/linux/arch/`. Alle Linux-Änderungen sind unter Windows nicht testbar; der Nutzer hat unter Windows getestet („passt alles“).
- **Linux-Teststand:** Getestet nur auf Arch Linux, KDE Plasma, Wayland (`modhaven-git` per `makepkg`): Start, Java-Erkennung inkl. Java 8, Bedienung laufen. Bekannt offen: Symbol in der Titelleiste fehlt teilweise bzw. zeigt das Wayland-Logo. Ungetestet: `.deb`/`.rpm`/AppImage, PKGBUILDs `modhaven` und `modhaven-bin`, andere Distributionen, X11, GNOME.
- **Discord-Diagnose (73):** `discord_refresh` schreibt ins Log: „Discord: Verbindung hergestellt.“, „Discord: Status gesetzt.“, bei Fehlern den Fehlertext, und „Status ist in den Einstellungen ausgeschaltet“. Anlass: Unter Arch (Discord per pacman, Schalter an) erscheint die Presence weder bei anderen noch unter den eigenen Aktivitäten, im Log fehlte jede Discord-Zeile. Ursache noch offen; die Bibliothek `discord-rich-presence` durchsucht Flatpak/Snap/Vesktop-Pfade selbst. Die Standardeinstellung ist „aus“.
- **Linux-Anzeige und Tray (Rückmeldung Ubuntu/Mint-VMs):** `run` setzt unter Linux `WEBKIT_DISABLE_DMABUF_RENDERER=1`, wenn der Nutzer sie nicht selbst gesetzt hat (ohne: bunte Streifen unter Ubuntu/GNOME, leeres Fenster unter Mint/X11; vom Nutzer mit der Variable bestätigt, ob auf echter Hardware nötig ist unbekannt). „Beim Schließen im Tray weiterlaufen“ hat jetzt einen Standard vom Backend (`close_to_tray_default`): aus, wenn `XDG_CURRENT_DESKTOP` GNOME enthält (Tray nur mit AppIndicator-Erweiterung sichtbar, sonst käme man nicht an das versteckte Fenster), sonst an; die Wahl des Nutzers (localStorage `modhaven-close-to-tray`) hat Vorrang. Die Rust-Voreinstellung vor dem Laden der Oberfläche ist unter Linux „aus“. Ungetestet: das Tray-Verhalten unter KDE/Cinnamon mit dem neuen Standard.
- **Java 8 (69):** `collect_java_executables` prüft zusätzlich `<ordner>/jre/bin/java` (Java-8-Aufbau, z. B. Arch `java-8-openjdk/jre/bin/java`); vom Arch-Nutzer bestätigt.
- **Pack-Cover (70):** Das Logo wird komplett und scharf in der Mitte der Karte gezeigt (`img.cover-icon`), dahinter dieselbe Grafik unscharf als Hintergrund (`img.cover-blur`). Vorher wurde das quadratische Logo auf die breite Fläche zugeschnitten und war nicht zu erkennen. Vom Nutzer bestätigt.
- Der Tag `v0.1.0` wurde einmal gesetzt, das Release wieder gelöscht (falsche Versionsanzeige); der Tag muss nach diesem Commit neu gesetzt werden. Aus der Claude-Umgebung ist das Pushen von Tags gesperrt (403), der Nutzer setzt den Tag selbst.

## Git- und Arbeitsbaumstatus

- Branch: `master`; Remote: `https://github.com/walalaladumdum/Modhaven.git`.
- Der große Block aus Start-, Mod-, Oberflächen- und Verteilungsänderungen ist in `80f956f` gepusht; die Änderungen vom 13./14. Dezember in `325e12a`, die Skripte 39–53 in `a93c762`, die Skripte 54–58 in `548e6e6` (vom Nutzer getestet: „funktioniert soweit alles“), die Skripte 59, 61 und 62 in `ac2e5a7` (Java-Download im Speicherort funktioniert laut Nutzer), Skript 63 (Release-Automatik) in `8730085`, die Skripte 64–68 in `fa422ad` (Nutzer: „passt alles“ unter Windows), die Skripte 69–70 in `6c66b15`, Skript 71 im darauffolgenden Commit (Nutzer: „passt so“). Claude kann jetzt selbst committen und pushen, und zwar nur auf Wunsch des Nutzers und erst nach dessen Test. Bei jedem Commit/Push auch README.md und HANDOFF.md aktualisieren (ausdrücklicher Wunsch des Nutzers).
- Konsolen-Wrapper `modhaven.com` und helles Theme wurden vom Nutzer verworfen. Die PKGBUILDs (Skript 68) existieren, `modhaven-git` ist mit `makepkg` geprüft; `modhaven-bin` braucht nach dem Release noch `updpkgsums`. Die Actions im Workflow sind auf Node-24-Versionen angehoben (checkout v5, setup-node v6, pnpm/action-setup v6.0.9, upload-artifact v6, download-artifact v7, action-gh-release v3); ein Probelauf über „Run workflow“ steht noch aus.
- Vor Änderungen `git status --short` und `git diff` lesen. Änderungen nicht verwerfen, zurücksetzen oder versehentlich überschreiben.
- Im Projektstamm liegen möglicherweise `modhaven.exe` und `release/`; nicht annehmen, dass sie die aktuellen Quellen enthalten. `release/` gehört nicht ins Repository (steht in `.gitignore`).

## Verifikation und bekannte offene Punkte

- Für den Stand nach Skript 63 waren `tsc`, `cargo check` (auch unter Linux) und ein Linux-Release-Kompilieren erfolgreich; der Nutzer hat die Skripte 54–63 unter Windows getestet. Vor weiteren Änderungen erneut `pnpm build` und `cargo check` ausführen.
- Release-Pakete entstehen über GitHub Actions (Tag `v*`, noch nie gelaufen) oder lokal mit `pnpm installers`. Nicht behaupten, dass eine aktuelle Release-EXE existiert, ohne Zeitstempel/Inhalt zu prüfen.
- Fenstergröße und Vollbild über Minecrafts `options.txt`, das Wiederanzeigen des versteckten Tauri-Fensters und die Spielzeit sollten in einem echten Minecraft-Start noch praktisch geprüft werden.
- Spielzeit wird erst nach Prozessende geschrieben. Wird Modhaven während der laufenden Sitzung beendet, kann die aktuelle Sitzung ungezählt bleiben. Bei Wrappern muss geprüft werden, ob die Laufzeit dem Minecraft-Prozess und nicht nur einem kurzlebigen Launcher-Prozess entspricht.
- Der Nutzer berichtete früher den Microsoft-Fehler `HTTP 403 Forbidden: Invalid app registration` und reichte eine Anfrage zur Prüfung der Minecraft-App-ID ein. Später funktionierte die Anmeldung in Modhaven zeitweise, aber beim GitHub-Push war der gespeicherte `gh`-Token ungültig. Microsoft- und GitHub-Status jeweils frisch prüfen, statt ältere Meldungen als aktuellen Zustand anzunehmen.
- Keine Tests hinzufügen oder ausführen, sofern der Nutzer nicht darum bittet. Build-/Typprüfungen sind davon zu unterscheiden.

## Zusammenarbeit mit dem Nutzer

Der Nutzer bevorzugt konkrete Änderungen an der App und verständliche, knappe Erklärungen auf Deutsch. Er baut die App häufig selbst. Änderungen wurden zuletzt als Python-Skripte mit Textanker (`apply_*.py`) geliefert, die der Nutzer im Projektordner ausführt; sie brechen ohne Änderung ab, wenn ein Anker nicht passt. Die Linux-Prüfumgebung von Claude kompiliert nur (`cargo check`, `tsc`); GUI und Windows-Verhalten sind dort nicht getestet. Vorhandene Funktionen und nicht committete Änderungen sorgfältig erhalten. Ein Commit- oder Push-Wunsch ist ausdrücklich auszuführen, wenn die Zugangsdaten funktionieren; die letzte Commit-Nachricht allein beschreibt nicht notwendigerweise alle enthaltenen älteren Änderungen.
