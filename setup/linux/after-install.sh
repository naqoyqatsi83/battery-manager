#!/bin/sh
# Runs as root after every installation and update of the package. Nothing in here may make the installation fail.

# lets the logged-in user read the charger, without plugging it in again
if command -v udevadm >/dev/null 2>&1; then
  udevadm control --reload || true
  udevadm trigger --subsystem-match=tty || true
fi

# After an update the old program would run on until the next login. Like the Windows installer: it ends, the recorder
# starts again, and the window is opened by whoever wants it.
bin=/usr/bin/battery-manager
unit=battery-recorder.service

# only what runs from this package, not a copy that somebody has built
running() {
  for p in /proc/[0-9]*; do
    case "$(readlink "$p/exe" 2>/dev/null)" in "$bin" | "$bin (deleted)") echo "${p#/proc/}" ;; esac
  done
}

# systemctl for the recorder of this user: root has no access to it
theirs() {
  uid=$1
  shift
  timeout 20 runuser -u "$(id -un "$uid")" -- env XDG_RUNTIME_DIR="/run/user/$uid" systemctl --user "$@" </dev/null
}

old=$(running)
if [ -n "$old" ]; then
  # asked before anything ends: who has a recorder that is a service?
  again=
  for d in /run/user/[0-9]*; do
    [ -S "$d/systemd/private" ] || continue
    uid=${d##*/}
    if theirs "$uid" is-active -q "$unit" 2>/dev/null || theirs "$uid" is-enabled -q "$unit" 2>/dev/null; then
      again="$again $uid"
    fi
  done

  # all together, or a window that is still open starts the recorder itself
  kill $old 2>/dev/null || true
  for _ in 1 2 3 4 5; do
    [ -n "$(running)" ] || break
    sleep 1
  done
  left=$(running)
  [ -z "$left" ] || kill -9 $left 2>/dev/null || true

  for uid in $again; do
    theirs "$uid" daemon-reload || true
    theirs "$uid" restart "$unit" || echo "Battery manager: the recorder didn't start. Open the window, that starts it."
  done
  if [ -n "$again" ]; then
    echo "Battery manager: updated, and the recorder runs again. If the window was open, open it again."
  else
    echo "Battery manager: updated, and closed. Nothing is recorded until you open it again."
  fi
fi
exit 0
