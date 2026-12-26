#!/bin/sh
# The app's code (on this computer's Java) against the computer's side: the keys of both paired computers must work, a wrong one must not.
# Needs JAVA_HOME (17 or newer) and the Android SDK.
set -eu
cd "$(dirname "$0")/.."
cargo build -q -p battery-core --example phone
dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
key() { head -c 32 /dev/urandom | base64 | tr '+/' '-_' | tr -d '=\n'; }
key > "$dir/right"; key > "$dir/second"; key > "$dir/wrong"
(cd android && PHONE_AT=127.0.0.2 PHONE_CODE="BMP1.$(cat "$dir/right") BMP1.$(cat "$dir/second")" ./gradlew -q testDebugUnitTest --rerun --tests '*pretendPhone') &
i=0; until ss -ltn | grep -q '127.0.0.2.*:48160'; do i=$((i+1)); [ $i -lt 90 ] || { echo "the pretend phone didn't start"; exit 1; }; sleep 1; done
ok=0
for k in right second; do
  PHONE_KEY="$dir/$k" target/debug/examples/phone at 127.0.0.2 | tee "$dir/out"; grep -q "Pretend phone, paired and encrypted" "$dir/out" || ok=1
done
PHONE_KEY="$dir/wrong" target/debug/examples/phone at 127.0.0.2 | tee "$dir/out"; grep -q "not the paired phone" "$dir/out" || ok=1
# refused: the pretend phone was gone already, and nothing was tested
if grep -q "refused" "$dir/out"; then ok=1; fi
wait; [ $ok = 0 ] && echo "both as they should be" || { echo FAILED; exit 1; }
