# Ausstehende Tests

Hier steht, was getestet werden muss. Oben das, was vor dem Merge in `master` geprüft sein soll; darunter, was danach laufen darf. Haken setzen, wenn getestet; Fehler mit Log (Einstellungen → Log) melden.

**Was blockiert den Merge/die Version nicht:** Modpack-Installation und -Start in den Linux-VMs (Ubuntu, Fedora, Mint) lassen sich dort nicht testen; geprüft wird sie nur auf Arch (echte Hardware) und Windows. In den VMs zählen Installieren, Starten der App, Anmeldung und der Start von Minecraft.

**Pakete testen ohne Release:** Auf GitHub unter Actions → „Release“ → „Run workflow“ (Branch `master`) bauen. Ohne Tag entsteht kein Release; die Pakete hängen als Artefakte `linux` und `windows` am Lauf. `.deb`, `.rpm`, AppImage und Windows-Installer von dort testen. `modhaven-bin` lokal: die `.deb` neben den PKGBUILD legen und im Feld `source` die Adresse durch den lokalen Dateinamen ersetzen (nur eine Testkopie, nicht den PKGBUILD im Repo ändern), dann `makepkg -si`.

Erledigte Punkte stehen hier nicht mehr (Zusammenfassung in `HANDOFF.md`, Abschnitt „Linux“ und „Offene Punkte“). Bereits bestätigt: Discord-Status (Arch, Windows), Minecraft-Start und Anmeldung auf Arch, Ubuntu, Fedora und Mint.

## Branch `fix-0.2.1`

- [ ] Instanz, die auf der Platte liegt, aber nicht in der Liste steht (z. B. Instanzordner von Hand in `instances` kopiert, mit neuer `id` in `modhaven-instance.json`), erscheint nach dem Neustart; Reihenfolge und Gruppen der anderen bleiben.
- [ ] (Windows) Portabel neu entpackt: es entsteht `Modhaven-Data`. Mit vorhandenem `Modhaven-Daten` daneben werden die alten Instanzen weiter angezeigt.

## Darf danach laufen

- [ ] (Linux) Titelleisten-Symbol: GNOME (Ubuntu/Fedora) und X11 (Mint): Symbol im Dock/Taskleiste, nur ein Fenster pro Start (Single-Instance). (KDE/Wayland ist mit den PKGBUILDs bestätigt.)
