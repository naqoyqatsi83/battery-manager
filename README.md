# Battery manager

A replacement for the Windows software of the **Voltcraft Charge Manager 2016** (CM 2016) battery charger, for Linux and
Windows, with an Android app. It records every charge and keeps the life of each battery, so you know which ones are still
good.

![The charger, with made-up batteries](docs/charger.png)

- **The charger at a glance:** what is in which slot, how far it is, and when it is ready
- **Every battery has a life:** its measured capacity in percent, how it ages, and all its charges with their curves
- **No typing:** small stickers on the batteries, one look with the phone's camera, and it knows which one is in which slot.
  The phone asks by itself when something new is in the charger
- **Warnings** for Li-ion batteries in the charger, a wrong NiZn setting, and charging that is too fast for the battery
- **Several computers, one history**, through any common folder: a NAS, Nextcloud, Syncthing, Dropbox, OneDrive
- **Everything stays at home:** no account, no cloud, no server

![One battery](docs/battery.png)

*The batteries in the pictures are made up. `battery-manager --demo` shows the same.*

> Work in progress. In daily use on Linux; the Windows version is new.

## Start

**Linux:** connect the charger over USB, copy `setup/70-cm2016.rules` to `/etc/udev/rules.d/` (how: see the file), then

```bash
cargo build --release -p battery-manager
sh setup/linux/install.sh
```

**Windows:** start `battery-manager.exe`. Keep it in a place where it can stay: *Start at login* remembers it.

A small recorder runs in the background from then on, also while the window is closed. *Settings > Recording* shows it.

**Phone:** install the app, then *Settings > Pair a phone* and scan the code. The computer connects to the phone and never the
other way round, so no firewall needs an exception. Both must be in the same network.

## Good to know

- The charger only talks. Programs and currents are chosen on the charger; nothing can be started or stopped from the computer.
- **Capacity** comes from the programs CYCLE and ALIVE: they charge first, then measure a full discharge. It depends on the
  discharge current, so always use the same. The page of a battery shows the one the manual recommends.
- **Stickers** go on with the number towards the plus pole. The app takes the order of the slots from that, however the phone is
  held. They are Data Matrix codes that contain only the number, 1 to 9999.
- The warnings only know what you entered. A Li-ion battery without a number is not recognised: always look at the print.
- The charger falls asleep about a minute after everything is finished.

## Files

| | |
|---|---|
| `core/` | the charger's packets, the history, the diaries for several computers, the connection to the phone |
| `app/` | the window and the recorder |
| `android/` | the app |
| `*.py`, `web/` | the earlier version in Python. The new one takes over its database (*Settings*) |

Tests: `cargo test`. `tools/pretend.sh` lets the app's code talk to the computer's.

## Thanks

The packet layout was first documented by [Markus Fritze](https://sarnau.info/charge-master-2016-serial-protocol/). New here: the
fourth byte of a slot is the battery symbol on the charger's display. The checksum at the end of a packet is still unknown.

The app reads codes with [zxing-cpp](https://github.com/zxing-cpp/zxing-cpp).

Not connected with Voltcraft or Conrad in any way. MIT licence.
