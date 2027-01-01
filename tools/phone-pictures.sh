#!/bin/sh
# The pictures of the app for the README: the real app in an emulator, connected with the demo and its made-up batteries.
#   emulator -avd <name>                                then, with its name from "adb devices":
#   sh tools/phone-pictures.sh emulator-5554 <folder>   charger.png, battery.png, curves.png, set.png, fleet.png
# It replaces the app and its data there, so it only takes an emulator and never a phone.
set -eu
cd "$(dirname "$0")/.."
case "${1:-}" in emulator-*) phone=$1 ;; *) echo "only for an emulator, see the beginning of this file" >&2; exit 1 ;; esac
out=${2:?a folder for the pictures}
app=app.batterymanager
port=48161
mkdir -p "$out"
sh() { adb -s "$phone" shell "$@"; }

[ -f android/app/build/outputs/apk/debug/app-debug.apk ] || (cd android && ./gradlew assembleDebug)
cargo test -p battery-manager --no-run
adb -s "$phone" uninstall $app >/dev/null 2>&1 || true
adb -s "$phone" install android/app/build/outputs/apk/debug/app-debug.apk
sh pm grant $app android.permission.POST_NOTIFICATIONS

# paired without a camera: a key for this one time
key=$(head -c 32 /dev/urandom | base64 | tr -d '\n')
echo "<?xml version='1.0' encoding='utf-8' standalone='yes' ?><map><string name=\"computers\">$key 0 </string></map>" |
  adb -s "$phone" shell "run-as $app sh -c 'mkdir -p shared_prefs && cat > shared_prefs/computer.xml'"

# sometimes the emulator starts with a bar at the top that cuts the clock in half. Turned once, it measures again
sh cmd window user-rotation lock 1
sleep 2
sh cmd window user-rotation lock 0
sleep 2

# a dark screen in English with a tidy top: full, and nobody has written. The right time, because the app says when something is ready
sh cmd uimode night yes >/dev/null
sh cmd locale set-app-locales $app --locales en-GB
sh settings put global sysui_demo_allowed 1
demo() { sh am broadcast -a com.android.systemui.demo -e command "$@" >/dev/null; }
demo enter
demo clock -e hhmm "$(date +%H%M)"
demo battery -e level 100 -e plugged false
demo network -e wifi show -e level 4 -e fully true
demo network -e mobile hide
demo notifications -e visible false

adb -s "$phone" forward tcp:$port tcp:48160 >/dev/null
sh am start -W -n $app/.MainActivity >/dev/null
PHONE="$port $(echo "$key" | tr '+/' '-_' | tr -d '=')" cargo test -q -p battery-manager a_computer_for_the_emulator -- --ignored &
computer=$!
trap 'sh am force-stop $app; demo exit; adb -s "$phone" forward --remove tcp:$port; wait $computer || true' EXIT

# the middle of what has this text, or is described by it; waits until it is there
where() {
  for _ in 1 2 3 4 5 6 7 8 9 10 11 12; do
    found=$(sh 'uiautomator dump /data/local/tmp/ui.xml >/dev/null 2>&1; cat /data/local/tmp/ui.xml' | tr '>' '\n' | grep -E "(text|content-desc)=\"$1\"" | head -1 |
      sed -n 's/.*bounds="\[\([0-9]*\),\([0-9]*\)\]\[\([0-9]*\),\([0-9]*\)\]".*/\1 \2 \3 \4/p')
    [ -z "$found" ] || { echo "$found" | awk '{ print int(($1 + $3) / 2), int(($2 + $4) / 2) }'; return; }
    sleep 1
  done
  echo "not on the screen: $1" >&2
  return 1
}
tap() { at=$(where "$1"); sh input tap $at; }
picture() { sleep 2; adb -s "$phone" exec-out screencap -p >"$out/$1.png"; echo "$out/$1.png"; }

where "In the charger" >/dev/null
picture charger
tap 1
where "All about it" >/dev/null
picture curves
tap "All about it"
where "Charges" >/dev/null
picture battery
tap Back
# the buttons are below the batteries
sleep 1
sh input swipe 500 1500 500 500
tap Fleet
where Health >/dev/null
picture fleet
tap Back
tap Batteries
where "12 batteries" >/dev/null
tap "Find a set"
where "Take them" >/dev/null
picture set
