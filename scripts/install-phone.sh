#!/bin/sh
# Build RedCtrl for the phone here, then install it into the phone user's ~/.local (no root
# needed): binary, app-grid entry and icon. A RedCtrl that is running keeps the old binary until
# it is closed (nothing is killed).
#   PHONE=user@172.16.42.1 scripts/install-phone.sh
set -eu
cd "$(dirname "$0")/.."
PHONE="${PHONE:-user@172.16.42.1}"
SSH_OPTS="${SSH_OPTS:-}"
sh scripts/build-phone.sh --release
tar -cf - -C target/aarch64-unknown-linux-musl/release redctrl -C "$PWD/data" com.vknxworks.RedCtrl.desktop -C "$PWD/data/icons" com.vknxworks.RedCtrl.png |
ssh $SSH_OPTS "$PHONE" 'set -e
  d=$(mktemp -d); tar -xf - -C "$d"
  mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons/hicolor/256x256/apps
  install -m 755 "$d/redctrl" ~/.local/bin/.redctrl.new && mv -f ~/.local/bin/.redctrl.new ~/.local/bin/redctrl
  sed "s#^Exec=redctrl#Exec=$HOME/.local/bin/redctrl#" "$d/com.vknxworks.RedCtrl.desktop" > ~/.local/share/applications/com.vknxworks.RedCtrl.desktop
  install -m 644 "$d/com.vknxworks.RedCtrl.png" ~/.local/share/icons/hicolor/256x256/apps/
  rm -rf "$d"
  gtk4-update-icon-cache -q -t -f ~/.local/share/icons/hicolor 2>/dev/null || true
  update-desktop-database -q ~/.local/share/applications 2>/dev/null || true
  echo "installed: ~/.local/bin/redctrl"'
