# Ausstehende Tests

Hier steht, was getestet werden muss. Oben das, was vor dem Merge in `master` geprüft sein soll; darunter, was danach laufen darf. Haken setzen, wenn getestet; Fehler mit Log (Einstellungen → Log) melden.

## Branch `fix-0.2.1`

- [ ] Instanz, die auf der Platte liegt, aber nicht in der Liste steht (z. B. Instanzordner von Hand in `instances` kopiert, mit neuer `id` in `modhaven-instance.json`), erscheint nach dem Neustart; Reihenfolge und Gruppen der anderen bleiben.
- [ ] (Windows) Portabel neu entpackt: es entsteht `Modhaven-Data`. Mit vorhandenem `Modhaven-Daten` daneben werden die alten Instanzen weiter angezeigt.

## Darf danach laufen

- [ ] (Linux) Titelleisten-Symbol: GNOME (Ubuntu/Fedora) und X11 (Mint): Symbol im Dock/Taskleiste, nur ein Fenster pro Start (Single-Instance). (KDE/Wayland ist mit den PKGBUILDs bestätigt.)
