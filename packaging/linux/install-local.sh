#!/bin/sh
# Installiert Modhaven nur für den aktuellen Benutzer (nach ~/.local), ohne Paketverwaltung und ohne root.
#   ./packaging/linux/install-local.sh [Pfad/zur/modhaven-Programmdatei]   installieren oder aktualisieren
#   ./packaging/linux/install-local.sh --uninstall                         wieder entfernen
# Ohne Pfad wird src-tauri/target/release/modhaven (nach `pnpm tauri build`) oder `modhaven` aus dem PATH verwendet.
# Install for the current user only (into ~/.local); pass the path to a built `modhaven` binary or use --uninstall.
set -eu

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
root=$(CDPATH= cd -- "$here/../.." && pwd)
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="${HOME}/.local/bin"
apps="$data/applications"
icons="$data/icons/hicolor"

refresh() {
  command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$apps" >/dev/null 2>&1 || true
  command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t -f "$icons" >/dev/null 2>&1 || true
  command -v kbuildsycoca6 >/dev/null 2>&1 && kbuildsycoca6 >/dev/null 2>&1 || true
}

if [ "${1:-}" = "--uninstall" ]; then
  rm -f "$bin/modhaven" "$apps/Modhaven.desktop" "$apps/modhaven.desktop" \
        "$icons/32x32/apps/modhaven.png" "$icons/128x128/apps/modhaven.png" "$icons/512x512/apps/modhaven.png"
  refresh
  echo "Modhaven wurde entfernt (Instanzen und Einstellungen bleiben erhalten)."
  exit 0
fi

src="${1:-}"
if [ -z "$src" ]; then
  if [ -x "$root/src-tauri/target/release/modhaven" ]; then src="$root/src-tauri/target/release/modhaven"
  elif command -v modhaven >/dev/null 2>&1; then src=$(command -v modhaven)
  fi
fi
if [ -z "$src" ] || [ ! -f "$src" ]; then
  echo "Keine Programmdatei gefunden. Erst bauen (pnpm tauri build) oder den Pfad angeben:" >&2
  echo "  $0 /Pfad/zu/modhaven" >&2
  exit 1
fi

mkdir -p "$bin" "$apps" "$icons/32x32/apps" "$icons/128x128/apps" "$icons/512x512/apps"
if [ "$(readlink -f "$src")" != "$(readlink -f "$bin/modhaven" 2>/dev/null || true)" ]; then
  install -m 755 "$src" "$bin/modhaven"
fi
# Exec mit absolutem Pfad, damit der Eintrag auch funktioniert, wenn ~/.local/bin nicht im PATH der Sitzung liegt.
rm -f "$apps/modhaven.desktop"
sed "s|^Exec=modhaven|Exec=$bin/modhaven|" "$here/Modhaven.desktop" > "$apps/Modhaven.desktop"
chmod 644 "$apps/Modhaven.desktop"
install -m 644 "$root/src-tauri/icons/32x32.png"   "$icons/32x32/apps/modhaven.png"
install -m 644 "$root/src-tauri/icons/128x128.png" "$icons/128x128/apps/modhaven.png"
install -m 644 "$root/src-tauri/icons/icon.png"    "$icons/512x512/apps/modhaven.png"
refresh
echo "Modhaven wurde nach $bin/modhaven installiert und steht im Anwendungsmenü."
echo "Entfernen mit: $0 --uninstall"
