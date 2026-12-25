#!/bin/sh
# lets the logged-in user read the charger, without plugging it in again
if command -v udevadm >/dev/null 2>&1; then
  udevadm control --reload || true
  udevadm trigger --subsystem-match=tty || true
fi
exit 0
