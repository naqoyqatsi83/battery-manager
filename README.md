# Battery manager

A replacement for the Windows software of the **Voltcraft Charge Manager 2016** (CM 2016) battery charger. It listens to
the charger over USB, shows every slot live in the browser, and keeps the history of each battery, so you know which ones
are still good.

![The page with demo data](docs/screenshot.png)

*Demo data.*

- all six slots live: program, voltage, current, charged and discharged capacity
- curves of voltage, current and capacity for every charge, also as CSV
- describe a battery type once (vendor, name, size, technology, capacity), then add as many batteries of it as you have
- each battery has a number, a history, and its health in percent of the rated capacity
- a loud warning when a Li-ion battery is in a slot, or when the charger's NiZn setting doesn't match the battery
- no dependencies: Python 3.9 or newer on Linux, SQLite for the data, one HTML page

## Start

1. Connect the charger over USB and copy `setup/70-cm2016.rules` to `/etc/udev/rules.d/` (how: see the file).
2. `python3 battery_manager.py`
3. Open <http://127.0.0.1:8016>.

`setup/battery-manager.service` starts it at login. The page is only reachable from the same computer; `--host 0.0.0.0`
opens it to your network. It has no password.

## Good to know

- The charger only talks. Programs are chosen on the charger; nothing can be started or stopped from the computer.
- It can't tell batteries apart. Write a number on each one, and pick it with *Which battery?* on the slot.
- **Stickers for the phone app** go on with the number towards the plus pole. The app takes the order of the slots from that,
  however the phone is held.
- The warnings only know what you entered. A Li-ion battery without a number is not recognised: always look at the print.
- **Capacity** comes from the programs CYCLE and ALIVE: they charge first, then measure a full discharge. CHECK and
  DISCHARGE start with the discharge, so they only tell what was left.
- The charger falls asleep about a minute after everything is finished.

## Files

| file | |
|---|---|
| `cm2016.py` | the charger's packets |
| `store.py` | database, and what makes a charging session |
| `battery_manager.py` | the program and its small web server |
| `web/index.html` | the page |
| `record_raw.py` | saves the raw packets, to study the protocol; `--import` reads such a file |

Tests: `python3 -m unittest discover -s tests`, and `node tests/page.mjs` clicks through the page (Node 22, Chromium).
`python3 tests/demo.py` starts the page with a pretend charger.

## Thanks

The packet layout was first documented by [Markus Fritze](https://sarnau.info/charge-master-2016-serial-protocol/). The
checksum at the end of a packet is still unknown.

Not connected with Voltcraft or Conrad in any way. MIT licence.
