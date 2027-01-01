#!/bin/sh
# Runs as root after every installation and update of the package. Nothing in here may make the installation fail.

# lets the logged-in user read the charger, without plugging it in again
if command -v udevadm >/dev/null 2>&1; then
  udevadm control --reload || true
  udevadm trigger --subsystem-match=tty || true
fi

# After an update the old program would run on until the next login. Like the Windows installer: it ends, the recorder
# starts again, and so does a window that was open.
bin=/usr/bin/battery-manager
unit=battery-recorder.service

# only what runs from this package, not a copy that somebody has built
running() {
  for p in /proc/[0-9]*; do
    case "$(readlink "$p/exe" 2>/dev/null)" in "$bin" | "$bin (deleted)") echo "${p#/proc/}" ;; esac
  done
}

# a command as this user, for the own systemd: root has no access to it
as() {
  uid=$1
  shift
  timeout 20 runuser -u "$(id -un "$uid")" -- env XDG_RUNTIME_DIR="/run/user/$uid" "$@" </dev/null
}
theirs() {
  uid=$1
  shift
  as "$uid" systemctl --user "$@"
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

  # and who has a window open? That is the one without arguments
  windows=
  for pid in $old; do
    [ "$(tr '\0' '\n' <"/proc/$pid/cmdline" 2>/dev/null | wc -l)" = 1 ] || continue
    uid=$(stat -c %u "/proc/$pid" 2>/dev/null) || continue
    case " $windows " in *" $uid "*) ;; *) windows="$windows $uid" ;; esac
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
  # by their systemd, because that knows the screen
  closed=
  for uid in $windows; do
    as "$uid" systemd-run --user --collect --quiet "$bin" || closed=yes
  done
  [ -z "$closed" ] || echo "Battery manager: the window was open. Please open it again."
  if [ -n "$again" ]; then
    echo "Battery manager: updated, and the recorder runs again."
  elif [ -n "$windows" ] && [ -z "$closed" ]; then
    echo "Battery manager: updated, and the window is open again."
  else
    echo "Battery manager: updated, and closed. Nothing is recorded until you open it again."
  fi
fi
exit 0
