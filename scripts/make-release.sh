#!/bin/sh
# Builds the phone release tarball: RedCtrl-Linux-<version>-aarch64-alpine.tar.gz
# (redctrl, icon, desktop entry, install.sh).
set -eu
cd "$(dirname "$0")/.."
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
sh scripts/build-phone.sh --release
R=target/release-pkg/RedCtrl-Linux-$V-aarch64-alpine
rm -rf "$R"; mkdir -p "$R"
cp target/aarch64-unknown-linux-musl/release/redctrl "$R/"
cp data/com.vknxworks.RedCtrl.desktop data/com.vknxworks.RedCtrl.metainfo.xml data/icons/com.vknxworks.RedCtrl.png LICENSE "$R/"
cat > "$R/install.sh" <<'INST'
#!/bin/sh
# Installs RedCtrl for the current user (no root). Run on the phone:  sh install.sh
# Needs GTK, libadwaita, the keyring (your sign-in, the app lock) and GStreamer with its good, bad
# (HLS) and libav plugins and the GTK 4 video sink for Reddit's videos (most are on Phosh already):
#   sudo apk add gtk4.0 libadwaita gnome-keyring gst-plugins-good gst-plugins-bad gst-libav gst-plugins-rs-gtk4
set -eu
cd "$(dirname "$0")"
mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons/hicolor/256x256/apps
install -m 755 redctrl ~/.local/bin/.redctrl.new && mv -f ~/.local/bin/.redctrl.new ~/.local/bin/redctrl
sed "s#^Exec=redctrl#Exec=$HOME/.local/bin/redctrl#" com.vknxworks.RedCtrl.desktop > ~/.local/share/applications/com.vknxworks.RedCtrl.desktop
install -m 644 com.vknxworks.RedCtrl.png ~/.local/share/icons/hicolor/256x256/apps/
update-desktop-database -q ~/.local/share/applications 2>/dev/null || true
gtk4-update-icon-cache -q -t -f ~/.local/share/icons/hicolor 2>/dev/null || true
echo "RedCtrl installed. Open it from the app grid: it explains how to make your free Reddit app id on first start."
INST
chmod +x "$R/install.sh"
tar -czf "$R.tar.gz" -C target/release-pkg "$(basename "$R")"
sha256sum "$R.tar.gz" | sed 's# .*/#  #' > "$R.tar.gz.sha256"
echo "$R.tar.gz"
