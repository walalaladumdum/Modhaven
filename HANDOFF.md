# Modhaven – Übergabe

Stand: 20. Dezember 2026

Diese Datei beschreibt Modhaven und den aktuellen Stand für alle, die daran weiterarbeiten. Vor Codeänderungen `git status --short` und `git diff` lesen; vorhandene Funktionen und nicht committete Änderungen erhalten.

## Projektziel

Modhaven ist ein Desktop-Launcher für Minecraft: Java Edition. Er macht Modpacks von **CurseForge und Modrinth gleichzeitig** auffindbar, installiert und verwaltet Instanzen und startet Minecraft mit dem Microsoft-Konto der Nutzer. Die Oberfläche orientiert sich an einem modernen Launcher und ist keine eingebettete Website. Die App verwendet Tauri, nicht Electron; Details eines Modpacks werden innerhalb der App gezeigt.

## Technik und Entwicklung

- Tauri 2: Rust-Backend in `src-tauri/src/` (eingebundenes Crate `src-tauri/vendor/mc-launcher-core`), Frontend mit TypeScript, Vite und CSS in `src/*.ts` und `src/styles.css`. Aufbau siehe „Code-Aufbau“.
- Start im Entwicklungsmodus: `pnpm install`, dann `pnpm tauri dev`. Frontend prüfen/bauen: `pnpm build`. Rust prüfen: `cargo check --offline --manifest-path src-tauri/Cargo.toml -j 1`.
- Release lokal: `pnpm tauri build` (Benutzer-Installer) oder `pnpm installers` (Benutzer-Installer, System-Installer, portable ZIP in `release/`). `release/` gehört nicht ins Repository.
- Plattformen: Windows wird vom Nutzer getestet; Linux siehe Abschnitt „Linux“; macOS ist nicht verifiziert.
- Version: steht in `package.json`, `src-tauri/tauri.conf.json` und `src-tauri/Cargo.toml` (immer gleich halten). Die Seitenleiste zeigt sie über das Vite-`define` `__APP_VERSION__`, die User-Agent-Strings über `env!("CARGO_PKG_VERSION")`.
- Speicher: Einstellungen in `modhaven-settings.json` (App-Konfigurationsordner; `storageRoot`, `javaFolder`, `launch`, `discordRpc`), `microsoft-profile.json` getrennt, Oberflächenzustand in localStorage (Favoriten, Instanzen, Ansicht, Gruppen, Theme, Sprache, `modhaven-close-to-tray`), Instanzdaten in `modhaven-instance.json` der Instanz.

## Code-Aufbau

`lib.rs` und `main.ts` sind in Module aufgeteilt (reine Verschiebung, Verhalten unverändert). `lib.rs` enthält nur noch `run` mit der Befehlsliste (`modul::befehl`); Rust-Elemente sind `pub(crate)`, Module sehen sich über `use crate::*;`.

- **Rust (`src-tauri/src/`):** `models` (gemeinsame Datentypen), `memory`, `paths`, `settings`, `logging`, `window` (Fenster/Tray/Deep-Link), `cli`, `account`, `skins`, `java`, `discord`, `sync` (options.txt), `launch`, `blocked`, `catalog` (Suche/Metadaten), `content` (einzelne Mods/Ressourcen), `modpack` (Installation/Update), `instances`, `storage`, `importing`, `exporting`, `mods`.
- **Frontend (`src/`):** `types`, `state` (Variablen, die mehrere Dateien ändern; Zuweisung nur über `setX(...)`), `core` (Seitengerüst, Hilfsfunktionen, Themes), `ui` (toast/Dialoge), `skinviewer`, `account`, `settings`, `discover`, `instances`, `instanceSettings`, `launch`, `importing`, `mods`, `views` (`render`), `main` (Ereignisse verdrahten, erste Seite). `globals.d.ts` deklariert `__APP_VERSION__`. Die Anweisungen, die das Seitengerüst aufbauen (`initI18n()`, `applyTheme(...)`, `app.innerHTML = …`), stehen in `core.ts` vor den Abfragen von `#view`, `#modal`, `#toast`; ihre Reihenfolge nicht ändern.
- Neue Rust-Funktionen als `pub(crate)` ins passende Modul legen und Befehle in `run` mit Modulpräfix eintragen. Ältere Apply-Skripte, die Text in `lib.rs`/`main.ts` suchen, passen nicht mehr.

## Funktionen

### Entdecken und Instanzen

- Gemeinsame Suche in Modrinth und CurseForge mit Filter (Minecraft-Version, Loader), Sortierung, Favoriten und Vergleich (als Knöpfe in „Entdecken“). CurseForge-Ergebnisse werden nach Suchrelevanz einsortiert.
- **Startliste „Aktuell beliebte Modpacks“** (ohne Suchbegriff): Modrinth hat keinen Trend-Index, deshalb holt `search_modrinth` drei Listen (`downloads`, `follows`, `newest`, je 100), behält Packs mit `date_modified` in den letzten 120 Tagen (sonst alle, wenn weniger als 10) und sortiert nach `trend_score` = Downloads·100 / (Alter in Tagen + 30), dann die ersten 40 (`iso_days`/`today_days` rechnen ohne `chrono`). `search_packs` mischt abwechselnd mit CurseForge (`sortField=2`, Beliebtheit). Die Bewertung ist eine Annäherung; der Nutzer fand die Liste gut.
- Pack-Karten zeigen das Logo komplett in der Mitte (`img.cover-icon`) vor derselben Grafik unscharf (`img.cover-blur`).
- Instanzen erstellen, umbenennen (optional mit Ordnername), Icon per Klick, löschen, Größe anzeigen, als Kacheln/Liste/Tabelle (`instanceViewMode`), per Griff ziehen und gruppieren. Pack-Updates prüfen (nie automatisch anwenden).
- Pack verknüpfen: `InstanceInfo.pack_source`; beim Import liest `read_pack_link` die CurseForge-App (`minecraftinstance.json`, Format nicht an echten Dateien geprüft) und ältere Modrinth-Profile (`profile.json` → `linked_data`); manuell über „Modpack verknüpfen“ (`link_instance_pack`). Die Update-Prüfung überspringt Instanzen ohne Modpack-Daten.
- Import: `.mrpack`, CurseForge-`.zip`, Modhaven-Archiv, andere Launcher (Sammelimport); Export in Modrinth-/CurseForge-Format und als Modhaven-Archiv.
- Speicherort: Datenordner kann auf ein anderes Laufwerk gelegt und unter Windows/Linux geteilt werden (scannen/wiederverbinden). App-Konfiguration und Tokens bleiben betriebssystemspezifisch.
- Mods, Ressourcenpakete, Shader hinzufügen/entfernen, Mods aktivieren/deaktivieren. Das Menü „Hinzufügen“ zeigt bei Mods Empfehlungen (`suggest_mods`, feste Modrinth-Slug-Liste `SUGGESTED_MODS`, gefiltert nach Version und Loader). Abhängigkeiten (`get_required_dependencies`: Modrinth `required`, CurseForge `relationType == 3`) werden rekursiv bis Tiefe 3 installiert. „Mod suchen“ (`findModDialog`, `get_mod_compatibility`) legt eine Instanz mit passender Loader-Version an.
- Mod-Erkennung per Hash (Modrinth SHA-1, CurseForge MurmurHash2) mit echten Dateinamen; läuft im Hintergrund erst nach 8 s und höchstens einmal pro Instanz und Tag; Befehle wie `list_instance_mods` sind async (`spawn_blocking`).
- **Blockierte CurseForge-Mods** werden nie umgangen: Sie landen in `modhaven-blocked-mods.json` der Instanz und im Dialog „Fehlende Mods“. Der Downloads-Ordner wird nach `.jar`/`.zip` durchsucht (Fingerprint, gespeicherter Hash oder Dateiname). CurseForge-Downloads beachten Dritthersteller-Beschränkungen.
- Arbeitsspeicher pro Instanz manuell in GB. Beim Pack-Install wird `recommendedRam` des Autors als Maximalwert übernommen (begrenzt durch das sichere Systemmaximum, höhere Nutzerwerte werden nicht gesenkt).
- Anzeigemodus/Vollbild/Fenstergröße pro Instanz (schreibt `.minecraft/options.txt`), Java-Argumente global und pro Instanz (nach `-Xms/-Xmx`, eigene `-Xms/-Xmx` werden ignoriert), Vor-/Nachbefehle, Wrapper und Umgebungsvariablen (Instanz überschreibt global; Vorbefehle global dann Instanz, Nachbefehle Instanz dann global; Modhaven-Kontextvariablen zuletzt).
- Optionen zwischen Instanzen abgleichen (optional pro Instanz und global nach Kategorien; Master `<shared>/synced-options.json` und `synced-servers.dat`, getrennt nach alt <1.13 und modern).
- Spielzeit pro Instanz, nach Prozessende per Tauri-Event aktualisiert. Optional blendet Modhaven sein Fenster beim Spielen aus; das Fenster ist in `tauri.conf.json` `visible: false`, `setup` zeigt es außer bei `--launch` (`quiet_launch`).
- Beenden: `stop_instance(instance_id, force)` (sanft `taskkill /T` bzw. `kill -TERM`, nach 15 s „Erzwingen“ mit `/F` bzw. `-KILL`).

### Start, Java und Log

- Gemeinsamer Cache unter `<Speicherort>/shared` (Bibliotheken, Assets, Versionen, Mod-Cache mit Hardlinks), parallele Downloads, Modloader-Vorinstallation (Marker `.modhaven-installed`). Forge/NeoForge: Classpath ohne Duplikate, Natives für alte LWJGL-Versionen (MC ≤ 1.18.x).
- **Java:** Gesucht wird in den vom Nutzer gesetzten Ordnern und an üblichen Orten (Windows-Launcher-Ordner; Linux/macOS `/usr/lib/jvm`, `/usr/lib64/jvm`, `/usr/java`, `/opt/java`, `/opt/jdk`, `/Library/Java/JavaVirtualMachines`, im Home `.sdkman/candidates/java`, `.jdks`, Modrinth-/Prism-Ordner, `.minecraft/runtime`; Symlinks per `canonicalize`). Java 8 hat den Aufbau `<ordner>/jre/bin/java` (`collect_java_executables` prüft ihn zusätzlich).
- **Mojang-Laufzeit:** Wird kein passendes Java gefunden, lädt Modhaven die Mojang-Runtime nach `<Speicherort>/runtime/<name>-<plattform>/` (z. B. `java-runtime-delta-windows-x64`; der Name kommt aus `javaVersion.component`). Mojangs `lzma`-Dateien sind altes LZMA, kein XZ: `download_file` wählt den Decoder am Dateikopf (`FD 37 7A 58 5A 00` = XZ). Die Datei `.version` wird zuletzt geschrieben (fehlt sie, ist die Installation unvollständig). `is_runtime_outdated` vergleicht sie höchstens alle 12 h (Marker `.last-check`, 8 s Timeout) mit Mojangs Stand; bei Netzfehler bleibt die vorhandene Laufzeit. Ein manuell gesetztes System-Java bleibt unberührt. Der Update-Pfad wurde auf echtem Windows noch nicht ausgelöst.
- **Log (`modhaven.log`):** Start- und Statusmeldungen von Modhaven selbst (deutsch). Die Ausgabe von Minecraft wird nicht mehr hineingespiegelt (stdout/stderr gehen an `Stdio::null()`); Details stehen in `.minecraft/logs/latest.log` der Instanz.
- Start-Watchdog: `FRONTEND_READY`/`frontend_ready` und ein Watchdog in `setup` (nach 10 s Neuladen, nach weiteren 10 s einmaliger Selbstneustart mit `MODHAVEN_RESTART`) gegen den leeren Bildschirm, wenn WebView2 nicht startet. Im Debug-Build ist Single-Instance aus und Schließen-in-die-Ablage aus.

### Konto, Skins, Tray, Discord

- Microsoft Device-Code-Login, Xbox/XSTS/Minecraft-Services, Refresh-Token im Schlüsselspeicher des Betriebssystems (Linux: gnome-keyring oder kwallet), Login beim App-Start erneuert und nur im RAM gehalten (12 h). `test_microsoft_login` existiert noch im Backend, der Knopf wurde entfernt. Die Microsoft-Client-ID ist eine Konstante im Backend; der CurseForge-API-Key wird in den Einstellungen eingetragen.
- Skins: lokale Bibliothek in `<Config>/skins/` mit `library.json` (`skin_library_*`), feste 3D-Vorschauen (`createSkinViewer(canvas,{still:true})`), Modell (Steve/Alex) wird aus dem Bild erkannt (`detectSlim`); vorhandene Capes aktivieren/ausblenden (`drawCapeThumb`); keine eigenen Capes. Dropdown/Knöpfe der alten Cape-Steuerung sind nur per CSS versteckt.
- Tray, Single-Instance, `curseforge://install?addonId=…&fileId=…` (Deep-Link-Plugin). „Beim Schließen im Tray weiterlaufen“: Standard vom Backend (`close_to_tray_default`): **aus unter GNOME** (Tray-Symbole nur mit AppIndicator-Erweiterung sichtbar, sonst käme man nicht mehr an das versteckte Fenster), sonst an; die Wahl des Nutzers (`modhaven-close-to-tray`) hat Vorrang. Die Rust-Voreinstellung vor dem Laden der Oberfläche ist unter Linux „aus“.
- Discord Rich Presence (Crate `discord-rich-presence`, `DISCORD_APP_ID` in `discord.rs`, Standard aus, Schlüssel `discordRpc`). `discord_refresh` schreibt „Discord: …“-Zeilen ins Log (Verbindung, Status gesetzt, Fehlertext, ausgeschaltet). Die Startzeit wird in Sekunden gesendet (Discord erwartet Unix-Sekunden).
- Kommandozeile: `-h/--help`, `-V/--version`, `-l/--launch NAME`, `-w/--show NAME`, `-I/--import DATEI|curseforge://`, `-d/--dir ORDNER` (`parse_cli`; läuft Modhaven schon, leitet der Single-Instance-Callback die Argumente weiter: `PENDING_CLI`, Event `cli-action`). Instanz-Verknüpfung auf dem Desktop (`create_instance_shortcut`: Windows `.lnk`, Linux `.desktop`). Portabler Modus: `portable.txt` neben der exe, Daten in `Modhaven-Daten`.
- Oberfläche: Farbthemen (`:root[data-theme=…]`, Farben als `hsl(calc(H + var(--hue-shift)) …)`, `index.html` setzt es vor dem ersten Zeichnen), `color-scheme: dark`. Deutsch/Englisch: `src/i18n.ts` übersetzt zur Laufzeit per DOM-Overlay (MutationObserver); der deutsche Quelltext bleibt im Code, das Wörterbuch `src/i18n-en.ts` hat deutsche Schlüssel mit `{}`-Platzhaltern und englische Werte mit `{0}`, `{1}`; Sprache in `modhaven-language` (auto/de/en). Neue Texte: Eintrag in `i18n-en.ts` ergänzen, sonst bleibt der Text deutsch. Das Backend liefert Texte als Strings, das Frontend übersetzt sie; `ui_german()` nur für `--help`, Discord-Text und Tray.

## Linux

- **Getestet (Rückmeldungen des Arch-Nutzers und Tests in VMs):**
  - Arch Linux, KDE Plasma, Wayland: alle drei PKGBUILDs gebaut und lauffähig, Java-Erkennung inkl. Java 8, Bedienung läuft.
  - Ubuntu (GNOME) und Linux Mint (Cinnamon, X11) in VMs: `.deb` aus dem Release-Workflow installiert und gestartet. Fedora: `.rpm` installiert und gestartet (Angabe des Nutzers).
  - Nur auf Arch durchgespielt (Anmelden, Modpack, Start). Auf Fedora, Ubuntu und Mint ist bisher nur Installieren und Starten geprüft, Anmeldung und Modpack-Start dort nicht (Angabe des Nutzers).
  - Noch nicht getestet: AppImage, weitere Distributionen (z. B. Zorin), Tray-Verhalten unter KDE/Cinnamon mit dem neuen Standard.
- **DMABUF:** `run` setzt unter Linux `WEBKIT_DISABLE_DMABUF_RENDERER=1`, wenn der Nutzer es nicht selbst gesetzt hat. Ohne zeigte WebKitGTK bunte Streifen (Ubuntu-VM) bzw. ein leeres Fenster (Mint/X11-VM). Ob es auf echter Hardware nötig ist, ist unbekannt.
- **Wayland/KDE-Symbol:** app_id (per `WAYLAND_DEBUG=1` bestätigt) und Desktop-Datei heißen `modhaven` (`packaging/linux/modhaven.desktop`), KDE erkennt die Datei, Menü und Taskleiste zeigen das richtige Symbol, die Paket-Symbole (32/128/512 px) sind gültig. Nur die von KWin gezeichnete Titelleiste zeigt das allgemeine Wayland-Logo. Unter X11 (`GDK_BACKEND=x11`) erscheint das Symbol, weil Tauri es dort selbst am Fenster setzt. Ohne Wirkung probiert: Zwischenspeicher neu aufbauen (`kbuildsycoca6 --noincremental`), `Icon=` als absoluter Pfad in einer lokalen Desktop-Datei. Wahrscheinlich ein Zusammenspiel aus GTK3 und KWin; ein Weg wäre das Protokoll `xdg-toplevel-icon-v1`, das GTK3 nicht kann. Bewusst offen gelassen (nur Schönheitsfehler, in der README unter „Known issues“).
- **Arch-Pakete** (`packaging/linux/arch/`): `modhaven-git` (letzter Commit), `modhaven` (Tag `v$pkgver`), `modhaven-bin` (`.deb` aus dem Release, Prüfsumme eingetragen; nach neuem Release `updpkgsums`). Alle drei sind getestet. Abhängigkeiten stehen explizit drin (`webkit2gtk-4.1 gtk3 libayatana-appindicator openssl xdotool hicolor-icon-theme`), optional `gnome-keyring`, `kwallet`, `java-runtime`. Die Source-Pakete brauchen `options=('!lto')`: mit makepkgs LTO werden die C-Teile von `ring` als Bitcode gebaut, den `rust-lld` nicht lesen kann (`undefined symbol ring_core_*`).
- **Discord unter Linux (gelöst auf `refactor-module-3`, bestätigt vom Arch-Nutzer):** Der Status kam auf einem Arch-System nicht an, obwohl das Log „Verbindung hergestellt“ und „Status gesetzt“ meldete (`pypresence` mit derselben Anwendungs-ID zeigte ihn). Ursache war nicht die Nachricht, sondern die Wahl des Sockets: Auf `discord-ipc-0` lauschte `arRPC` (Brücke für Discord im Browser, Prozess `node`), das echte Discord auf `discord-ipc-1`; das Crate nimmt nur den ersten Socket, und `arRPC` leitet den Status nur an eine geöffnete Webseite weiter (der Status erschien tatsächlich im Browser). Betroffen sind Systeme mit zwei Programmen auf den Sockets (arRPC, Vesktop, zwei Discord-Instanzen). Lösung: Unter Linux/macOS verbindet `discord.rs` (Modul `ipc`) mit **allen** `discord-ipc-N`-Sockets, liest `READY` und die Antwort auf `SET_ACTIVITY` (Timeout 3 s) und schreibt je Socket eine „Discord:“-Zeile ins Log; unter Windows bleibt das Crate. Die Felder `type`, `status_display_type`, `instance` und die Startzeit in Sekunden (wie `pypresence`) sind drin, waren aber nicht die Ursache. Auf `master` gilt das erst nach dem Merge des Branches.

## Veröffentlichung

- `.github/workflows/release.yml` startet bei einem Tag `v*` (oder manuell über „Run workflow“): Windows (`pnpm installers` → `Modhaven-<Version>-Windows-x86_64-Setup-User.exe`, `…-Setup-System.exe`, `…-Portable.zip`), Linux (ubuntu-22.04, `pnpm tauri build --bundles deb,rpm,appimage`, danach umbenannt zu `Modhaven-<Version>-Debian-Ubuntu-x86_64.deb`, `…-Fedora-x86_64.rpm`, `…-Linux-x86_64.AppImage`; Schema `Modhaven-<Version>-<System>-<Architektur>-<Art>`), danach ein **Release-Entwurf** (`softprops/action-gh-release`, nur bei Tags), den der Nutzer prüft und veröffentlicht. Der Workflow läuft; Windows-Installer sind nicht signiert (SmartScreen-Warnung).
- Neue Version: Nummer in den drei Dateien erhöhen, committen, Tag `vX.Y.Z` setzen und pushen. Das Pushen von Tags ist aus der Claude-Umgebung gesperrt (HTTP 403), der Nutzer setzt den Tag selbst. Danach `modhaven-bin` mit `updpkgsums` aktualisieren. Achtung: `modhaven-bin` lädt den `.deb` unter dem neuen Namen; für v0.1.0 (alter Name `Modhaven_0.1.0_amd64.deb`) funktioniert es erst ab dem nächsten Release.

## Zusammenarbeit mit dem Nutzer

- Der Nutzer bevorzugt konkrete Änderungen und verständliche, knappe Erklärungen auf Deutsch. Er baut die App oft selbst. Größere Änderungen kamen als Python-Skripte mit Textanker (`apply_*.py`), die er im Projektordner ausführt; kleine Änderungen (eine Zeile) nennt man ihm besser direkt.
- Git: Claude committet und pusht nur auf ausdrücklichen Wunsch und erst, wenn der Nutzer getestet hat, direkt auf `master` (außer bei größeren Umbauten, die auf einem Branch liegen). Bei jedem Commit/Push auch `README.md` und `HANDOFF.md` aktualisieren.
- Keine Tests hinzufügen oder ausführen, wenn der Nutzer nicht darum bittet. Build-/Typprüfungen sind davon zu unterscheiden (`pnpm build`, `cargo check`).
- Die Prüfumgebung von Claude kompiliert nur (Linux); GUI und Windows-Verhalten sind dort nicht getestet. `cfg(windows)`-Code lässt sich dort nicht kompilieren.
- Verworfen: Konsolen-Wrapper `modhaven.com`, helles Theme, `.tar.gz` im Release.

## Offene Punkte

- Titelleisten-Symbol unter KDE/Wayland (siehe Linux; bewusst offen).
- Gesperrte Mods (Windows, Firefox): Eine Mod im Downloads-Ordner wurde trotz gleichem Dateinamen nicht gefunden (Datei neu, 1,42 MB, Name und Fingerabdruck stehen in `modhaven-blocked-mods.json`). Der Link öffnet jetzt `<Projektseite>/download/<Datei-ID>` (wie Prism), die Suche schließt ältere Dateien nicht mehr aus, und `blocked.rs` schreibt „Gesperrte Mod …“-Zeilen ins Log (Ordner, Grund, Kopierfehler). Zu prüfen: Log nach neuem Test.
- Windows: Nach „Zurück zu Modhaven“ von einer Modrinth-/CurseForge-Seite lädt die App neu (Entdecken beginnt von vorn); unter Linux bleibt der Zustand. Möglich: Seite in zweitem Fenster öffnen oder Ansicht merken.

## Geplante Funktionen (noch nicht begonnen; erst nach dem Merge von `refactor-module-3`, je auf eigenem Branch)

- **Kategorie-Suche für Modpacks:** Auswahlfeld „Kategorie“ neben Version und Loader, gemeinsame Liste (Abenteuer/RPG, Quests, Magie, Technik, Kampf, Multiplayer, Skyblock, Hardcore, Leichtgewicht, Groß), eine Kategorie gleichzeitig. Modrinth: Filter `categories:…` in den Facetten; CurseForge: `categoryId`, Liste per `/v1/categories?gameId=432&classId=4471` abfragen und nach Namen zuordnen. Wo ein Anbieter keine Entsprechung hat, wird er bei dieser Auswahl nicht abgefragt. Später auch für die Mod-Suche.
- **Einrichtungs-Assistent beim ersten Start** (Schritte einzeln überspringbar, später in den Einstellungen änderbar, merkt sich den Abschluss, erneut aufrufbar): 1. Ordner (Instanzen, Java, Daten) mit portablem Modus, 2. Microsoft-Konto anmelden, 3. CurseForge-Schlüssel mit Erklärung, Link zur Beantragung und Test-Knopf. Sprache, Farbthema und Optionen bleiben in den Einstellungen.
- **Danach, nur wenn gewünscht:** CurseForge-Schlüssel über eigenen Proxy statt je Nutzer; Flatpak für immutable Distributionen; Kopieren-Knopf für den Geräte-Code ist bereits eingebaut.
- Praktisch zu prüfen: Fenstergröße und Vollbild über `options.txt`, Wiederanzeigen des versteckten Fensters und die Spielzeit in einem echten Start. Spielzeit wird erst nach Prozessende geschrieben; wird Modhaven währenddessen beendet, bleibt die Sitzung ungezählt. Bei Wrappern prüfen, ob die Laufzeit dem Minecraft-Prozess und nicht einem kurzlebigen Launcher-Prozess entspricht.
- AppImage und weitere Distributionen testen; DMABUF-Variable auf echter Hardware gegenprüfen.
