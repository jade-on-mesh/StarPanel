#!/bin/sh
# StarPanel for Linux: installs the app for you (no root needed) and, with --udev, the rule that
# lets you open panels' USB ports (needs sudo).
#
#   ./install.sh             copy StarPanel to ~/.local/opt/StarPanel and add it to your app menu
#   sudo ./install.sh --udev install the USB rule only
#   ./install.sh --uninstall remove the app and its menu entry (your settings stay in ~/.local/share/StarPanel)
set -e
HERE=$(cd "$(dirname "$0")" && pwd)

if [ "$1" = "--udev" ]; then
  if [ "$(id -u)" != 0 ]; then echo "Run it with sudo: sudo $0 --udev"; exit 1; fi
  install -m 644 "$HERE/70-starpanel.rules" /etc/udev/rules.d/70-starpanel.rules
  udevadm control --reload-rules && udevadm trigger --subsystem-match=tty || true
  echo "USB rule installed. Unplug the panel and plug it in again."
  if command -v brltty >/dev/null 2>&1; then
    echo "Note: brltty is installed. It grabs CH340 serial chips (many CrowPanels) on some distros;"
    echo "if the panel's port keeps disappearing, remove it (e.g. sudo apt remove brltty)."
  fi
  exit 0
fi

if [ "$(id -u)" = 0 ]; then echo "Run it as yourself, not with sudo (only --udev needs sudo)."; exit 1; fi
DEST="${XDG_DATA_HOME:-$HOME/.local/share}"
OPT="$HOME/.local/opt/StarPanel"
APPS="$DEST/applications"
ICONS="$DEST/icons/hicolor"

if [ "$1" = "--uninstall" ]; then
  rm -rf "$OPT"
  rm -f "$APPS/starpanel.desktop" "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/starpanel.desktop"
  for s in 64 256 512; do rm -f "$ICONS/${s}x${s}/apps/starpanel.png"; done
  echo "StarPanel removed. Your settings are still in $DEST/StarPanel."
  exit 0
fi

# The app updates itself in place, so it lives in a folder you own.
if [ "$HERE" != "$OPT" ]; then
  mkdir -p "$OPT"
  cp -r "$HERE"/. "$OPT"/
fi
chmod 755 "$OPT/StarPanel" "$OPT/starpanel-bridge" "$OPT/install.sh"
for s in 64 256 512; do
  mkdir -p "$ICONS/${s}x${s}/apps"
  cp "$OPT/icons/starpanel-$s.png" "$ICONS/${s}x${s}/apps/starpanel.png"
done
mkdir -p "$APPS"
sed "s|@EXEC@|\"$OPT/StarPanel\"|" "$OPT/starpanel.desktop" > "$APPS/starpanel.desktop"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APPS" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q "$ICONS" >/dev/null 2>&1 || true
echo "StarPanel installed in $OPT and added to your app menu."
if [ ! -f /etc/udev/rules.d/70-starpanel.rules ]; then
  echo "To use panels over USB, also run once: sudo $OPT/install.sh --udev"
fi
