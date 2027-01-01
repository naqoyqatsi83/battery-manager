<p align="center">
  <img src="https://img.shields.io/badge/rust-1.100-orange?style=for-the-badge&logo=rust&logoColor=white" alt="Rust 1.100">
  <img src="https://img.shields.io/badge/Linux-1793D1?style=for-the-badge&logo=linux&logoColor=white" alt="Linux">
  <img src="https://img.shields.io/badge/Windows-0078D6?style=for-the-badge&logo=windows&logoColor=white" alt="Windows">
  <img src="https://img.shields.io/badge/app-Android%2013%2B-3DDC84?style=for-the-badge&logo=android&logoColor=white" alt="App for Android 13 and newer">
  <img src="https://img.shields.io/badge/GUI-egui-4B8BBE?style=for-the-badge" alt="egui">
  <img src="https://img.shields.io/badge/charger-Voltcraft%20CM%202016-C8102E?style=for-the-badge" alt="Voltcraft Charge Manager 2016">
  <img src="https://img.shields.io/badge/cloud-none-2E7D32?style=for-the-badge" alt="No cloud">
  <img src="https://img.shields.io/badge/status-beta-yellow?style=for-the-badge" alt="Beta">
  <img src="https://img.shields.io/badge/made%20with-Claude%20Code-D97757?style=for-the-badge&logo=claude&logoColor=white" alt="Made with Claude Code">
  <img src="https://img.shields.io/badge/license-MIT-green?style=for-the-badge" alt="MIT License">
</p>

# Battery manager

A replacement for the Windows software of the **Voltcraft Charge Manager 2016** (CM 2016) battery charger, for Linux and
Windows, with an Android app. It records every charge and keeps the life of each battery, so you know which ones are still
good.

![The charger, with made-up batteries](docs/charger.png)

- **The charger at a glance:** what is in which slot, how far it is, and when it is ready
- **Compare batteries:** Ctrl + click on several slots shows their curves one below the other
- **Every battery has a life:** its measured capacity in percent, how it ages, and all its charges with their curves
- **The whole fleet on one page:** how many are good, which types last, and which batteries still have to be measured. On the
  phone, too
- **Batteries that fit together:** say that you need three AA, and it suggests a set that holds about the same
- **No typing:** small stickers on the batteries, one look with the phone's camera, and it knows which one is in which slot.
  The phone asks by itself when something new is in the charger, and tells when the batteries are finished
- **The charger on the phone:** the app shows live what is in the charger, how far it is, and when it is ready. Next to the torch
  with the phone in your hand, it also takes down what the batteries are used in
- **Warnings** for Li-ion batteries in the charger, a wrong NiZn setting, and charging that is too fast for the battery
- **Made for testing, too:** a charge that was only a try can be removed from the history, and put back
- **Lists your way:** sorted by any column, with dates in the format you like, and back and forward with the mouse
- **Several computers, one history**, through any common folder: a NAS, Nextcloud, Syncthing, Dropbox, OneDrive
- **Two systems on one computer:** with a common folder, a charge goes on as one when the computer is started with the other
  system in the middle of it
- **Everything stays at home:** no account, no cloud, no server. The only thing it asks the internet for, about once a day, is the
  number of the newest release on GitHub; *Settings > Newer versions* switches that off. The app never asks anything

![All batteries](docs/batteries.png)

![One battery](docs/battery.png)

![All batteries together](docs/fleet.png)

**On the phone:** what is in the charger, its curves, one battery, a set that fits together, and all of them

<p align="center">
  <img src="docs/phone-charger.png" width="19%" alt="App: what is in the charger">
  <img src="docs/phone-curves.png" width="19%" alt="App: the curves of a battery in the charger">
  <img src="docs/phone-battery.png" width="19%" alt="App: one battery and its charges">
  <img src="docs/phone-set.png" width="19%" alt="App: batteries that fit together">
  <img src="docs/phone-fleet.png" width="19%" alt="App: all batteries together">
</p>

*The batteries in the pictures are made up. `battery-manager --demo` shows the same.*

> In daily use on Linux and on the phone; the Windows version is used less. If something goes wrong, please open an
> [issue](https://github.com/naqoyqatsi83/battery-manager/issues).

## Start

Everything to install is on the [releases page](https://github.com/naqoyqatsi83/battery-manager/releases/latest):

| | |
|---|---|
| Windows 10 and 11 | `battery-manager-...-setup.exe` |
| Ubuntu, Debian, Mint | `battery-manager_..._amd64.deb` |
| Fedora, openSUSE | `battery-manager-...x86_64.rpm` |
| Android 13 and newer | `battery-manager-....apk` |

**Windows:** connect the charger over USB, then start the installer. Windows warns about an unknown publisher: *More info > Run
anyway*. If Windows has no driver for the charger's cable yet, it gets it from Windows Update; only that asks for an administrator. If the cable is plugged in
later, the window offers the same. Should Windows Update not have it: the "CP210x Universal Windows Driver" from
[Silicon Labs](https://www.silabs.com/software-and-tools/usb-to-uart-bridge-vcp-drivers).

**Linux:** install the package, for example `sudo apt install ./battery-manager_..._amd64.deb`, connect the charger over USB and
open *Battery manager* from the menu.

A small recorder runs in the background from then on, also while the window is closed. *Settings > Recording* shows it.

**Updates:** the window and the app say when there is a newer version. Install it over the old one; the recorder starts again by
itself. On Windows open the window again after that; on Linux it comes back if it was open.

**Phone:** open the `.apk` on the phone. Android asks whether the browser may install apps; allow it for this
once. Then choose *Settings > Pair a phone* in the window on the computer and scan the code with the app. The computer connects to
the phone and never the other way round, so no firewall needs an exception. Both must be in the same network. A phone can be paired with several
computers, or with both systems of one: *Settings* in the app shows them.

**From the source, on Linux:** copy `setup/70-cm2016.rules` to `/etc/udev/rules.d/` (how: see the file), then

```bash
cargo build --release -p battery-manager
sh setup/linux/install.sh
```

## Home Assistant

Not needed for anything here, but it can show the charger, too: *Settings > Home Assistant* in the window takes an MQTT broker. It is
off until then. Home Assistant finds the entities by itself (MQTT discovery), one device *Battery charger* with

- a sensor for every slot, with the battery, what it does, mAh and when it is full or empty in the attributes
- its state (empty, working, ready, not heard), when all are ready, and a problem, for example a battery that should be full
- how many batteries there are, how many are weak or worn out, and how many should be measured

The program only sends and never listens, and it only works while the computer with the charger is on. A broker's own certificate is
trusted by its fingerprint, like with SSH. A user who may write `battery-manager/#` and `homeassistant/+/battery-manager/+/config` is
enough. *Switch off* takes the entities away again.

## Good to know

- The charger only talks. Programs and currents are chosen on the charger; nothing can be started or stopped from the computer.
- **Capacity** comes from the programs CYCLE and ALIVE: they charge first, then measure a full discharge. It depends on the
  discharge current, so always use the same. The page of a battery shows the one the manual recommends.
- **Stickers:** *Batteries > Stickers* makes a sheet to print, as a PDF. They go on the side that faces up
  in the charger, with the **+** towards the plus pole, on 9 V blocks away from the contacts: the app takes the order of the
  slots from that, however the phone is held. They are Data Matrix codes that contain only the number, 1 to
  9999. Stickers from a label printer work, too, as Data Matrix, QR or micro QR: only the number in the code, turned
  so that the right edge of the code points to the plus pole. Plastic labels last; paper needs clear tape over it.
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
fourth byte of a slot is the battery symbol on the charger's display. The header has the charger's temperature (bytes 13 and 14,
high byte first), in a unit that is still unknown. The checksum at the end of a packet is still unknown.

The app reads codes with [zxing-cpp](https://github.com/zxing-cpp/zxing-cpp).

Not connected with Voltcraft or Conrad in any way. MIT licence.
