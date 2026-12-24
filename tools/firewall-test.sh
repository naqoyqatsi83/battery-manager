#!/bin/sh
# Pretends this Linux computer has a strict firewall towards the phone: whatever the phone sends is dropped, unless it
# answers something this computer asked. Then looks for the phone. The rule is gone again at the end.
#   cargo build -p battery-core --example phone && sudo sh tools/firewall-test.sh <address of the phone>
set -eu
phone=${1:?address of the phone}
case $phone in *[!0-9.]*) echo "not an IPv4 address"; exit 1 ;; esac
here=$(cd "$(dirname "$0")/.." && pwd)
trap 'nft delete table inet battery_test 2>/dev/null || true' EXIT INT TERM
nft -f - <<RULES
table inet battery_test {
  chain incoming {
    type filter hook input priority -10; policy accept;
    ip saddr $phone ct state established,related counter accept
    ip saddr $phone counter drop
  }
}
RULES
sudo -u "${SUDO_USER:-root}" "$here/target/debug/examples/phone" at "$phone"
echo "-- the rule: packets let in as answers, and dropped"
nft list table inet battery_test | grep counter
