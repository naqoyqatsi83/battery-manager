#!/bin/sh
# Installs the program for this user (no sudo): cargo build --release -p battery-manager && sh setup/linux/install.sh
set -eu
cd "$(dirname "$0")/../.."
data=${XDG_DATA_HOME:-$HOME/.local/share}
mkdir -p "$HOME/.local/bin" "$data/applications" "$data/icons/hicolor/scalable/apps"
# a new file, because the old one may be running
install -m 755 target/release/battery-manager "$HOME/.local/bin/battery-manager.new"
mv "$HOME/.local/bin/battery-manager.new" "$HOME/.local/bin/battery-manager"
install -m 644 setup/linux/battery-manager.svg "$data/icons/hicolor/scalable/apps/"
sed "s#^Exec=.*#Exec=\"$HOME/.local/bin/battery-manager\"#" setup/linux/battery-manager.desktop > "$data/applications/battery-manager.desktop"
"$HOME/.local/bin/battery-manager" --at-login
systemctl --user restart battery-recorder
echo "installed; the recorder runs"
