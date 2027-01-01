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
# an open window is still the old program, and so is a recorder that it has started
bin=$(readlink -f "$HOME/.local/bin/battery-manager")
window=
for p in /proc/[0-9]*; do
  if [ "$(readlink "$p/exe" 2>/dev/null)" = "$bin (deleted)" ]; then
    # the window is the one without arguments
    [ "$(tr '\0' '\n' <"$p/cmdline" 2>/dev/null | wc -l)" != 1 ] || window=yes
    kill "${p#/proc/}" 2>/dev/null || true
  fi
done
systemctl --user restart battery-recorder
echo "installed; the recorder runs."
# by the user's systemd: it knows the screen, and the window stays when this terminal closes
if [ -n "$window" ]; then
  systemd-run --user --collect --quiet "$bin" || echo "The window was open. Please open it again."
fi
