# Changelog

What is new for the people who use it. The files are on the
[releases page](https://github.com/naqoyqatsi83/battery-manager/releases).

## Not released yet

### New

- **Phone, "Used in":** on the page of a battery, and "Take them" and "Release" for a whole set. It is the only thing of a battery that the app can
  change; the computer checks and keeps it. Both need this version

### Changed

- **Curves:** the voltage has the colors of what happens, too: blue while charging, orange while discharging, and green when the
  battery is ready. After the end one sees how it settles, and whether a battery loses its charge
- **Sizes of the batteries:** in the window and the app, C, AA and AAA are drawn shorter, so that a D is clearly the largest

### Fixed

- **The tick on a full AAA** was wider than the battery
- **Two systems or computers with one charger:** the window, the app and Home Assistant showed the batteries that this computer had
  seen last, also when others were put in since. Now they show what was heard last, and the window says that it was another computer

## 0.9.0 - 2027-01-01

### New

- **Home Assistant:** shows there what is in the charger and how good the batteries are, by an MQTT broker. Off until a broker is
  entered in the settings; the program and the app don't need it (#73)
- **Newer versions:** the window and the app say when there is a newer release, with a button to its page. About once a day the
  program asks GitHub for its number. Nothing about you or your batteries is sent, and the settings can switch it off. Nothing is
  downloaded or installed by itself (#18)

### Fixed

- **Copy and paste:** nothing could be pasted into the fields of the window, and what was copied there stayed in it

## 0.8.0 - 2027-01-01

Install it on the computer and on the phone: some of the new things need both. Computers that share a history should all get it.

### New

- **Fleet, a page about all batteries together:** how many there are and how good they are, cakes of the sizes and the vendors,
  the types from the best to the worst, and a small tile for every single battery. A click opens the list with exactly these
  batteries. Retired ones don't count (#53)
- **Phone, Fleet:** the same in the app, a bit simpler. Without the computer it shows the last list
- **Batteries, Find a set:** for a device that needs several batteries. Say which size and how many, and it suggests those that
  hold about the same, in mAh and not in percent of the label, the same type first. "Take them" says at once what they are used
  in. The app has it, too, but there it only suggests them (#52)
- **Phone, from one page to the next:** the curves of a battery in the charger have "All about it", like in the window. The page of
  a battery says when it is in the charger, and a tap shows the live curves. A message about one battery opens that battery.
  One that was never measured says how to do it: start CYCLE
- **Stickers from a label printer:** the app also reads QR and micro QR codes, if only the battery's number is in them. It says what
  it sees when a code has something else
- **Phone, charger:** says why charging is too fast, and which current is gentler. The batteries have their real shapes, like in
  the window
- **Batteries, more filters:** by health, also those that aren't measured yet, and without the retired ones. In the window and in
  the app (#51)

### Fixed

- **9 V batteries:** current and capacity were shown 10 times too high. What was recorded before gets corrected by itself, also
  when it comes from another computer. Update all computers that share a history (#35)
- **Phone, one battery:** its page stayed empty when it was opened before the computer was connected. Now it asks again

### Changed

- **Measure again:** a year after its last measurement a battery is due for a new CYCLE. The list has a column that says in how
  many days, "To measure" on the page Fleet and in the list finds them, and the charger says it when one is only charged. In
  the settings it can be 6 months, 2 years or never. The app shows it, too, as it is set on the computer, and can remind once a
  month; that is off at first (#57)
- **Phone, Settings:** a page of its own for the messages and the paired computers. The first page has more room for the charger.
  What was chosen before stays. "Last connected" is now the end of the connection, not its beginning (#57)
- **Phone, buttons:** the same style everywhere, with gaps between them. The most important one of a page is blue
- **Batteries and History:** only the list scrolls. The search, the filters and the titles of the columns stay where they are
- **Linux, updates:** an update starts the recorder again, and the window, too, if it was open. Before, the old program ran on
  until the next login or until the window was closed. A form that is only half filled in is lost, so save it before (#49)
- **Phone, battery:** the screen stays on only while the camera scans. Before, it never went off while the app was open. The
  phone also sleeps again right after a message, and a computer that can't connect tries less and less often

## 0.7.0 - 2026-12-29

Install it on the computer and on the phone: a lot of the new things need both. **9 V batteries:** current and capacity may be
shown 10 times too high. That couldn't be checked yet (#35).

### New

- **Two systems on one computer:** a charge goes on when the computer is started with its other system: one battery, one
  curve, one capacity. Both need this version and the common folder (#7)
- **Compare batteries:** Ctrl + click on several slots shows their curves one below the other (#3)
- **Phone, the charger live:** while the app is open it shows every battery in the charger, how far it is, and when it is
  ready. When the computer is gone it shows the last state, marked as old. Needs the new version on both sides (#14)
- **Phone, curves:** a tap on a battery in the charger shows its voltage, current and capacity. Two fingers zoom, one finger
  reads the values, or moves the curve when it is zoomed. Needs the new version on both sides (#14)
- **Phone, all batteries:** the list with their health, a search and filters; one battery with its capacity over its life, its
  charges, and the curves of old ones. Scanning a sticker opens its battery. Only to read; the last list stays on the phone
  for when the computer isn't there. Needs the new version on both sides (#37)
- **Phone, several computers:** it stays connected with every paired computer, and each one can be removed (#8)
- **Phone, every finished battery:** if wanted, it tells about each one, also with a sound (#11)
- **Phone, every step:** if wanted, it also tells when a battery is charged and is being discharged, and what it holds as
  soon as that is known. It buzzes, without a sound. Off at first; needs the new version on both sides (#31)
- **Phone and computer, the same version:** if the app or the program is older than the other one, both say which one should
  be updated (#18)
- **Phone, a light** for scanning in the dark (#1)
- **Lists:** the notes have a column. A click on a column's title sorts, a second one the other way round, a third one
  brings back the usual order (#28). They use the whole width of the window, and the borders between the titles can be
  moved with the mouse (#21)
- **Batteries, in the charger:** the list shows which ones are in it, in which slot, and what they do (#22)
- **Batteries, filters:** by size, vendor, type and place, or only the ones in a charger (#24)
- **Should be full:** a hint when a battery has taken much more than it holds, or more than its label says, and is still
  charging: it can be hot. In the window and on the phone, which also pops up with a sound if wanted. The program can't measure or stop
  anything. Needs the new version on both sides (#40)
- **Charged again:** a hint when the charger starts to charge a finished battery again by itself, because it lost its charge
  while it stayed in. Such a battery isn't worth keeping, and it can get hot (#47)
- **Batteries, several at once:** tick them in the list, with Shift a whole row of them, and say for all together what they
  are used in
- **Temperature:** the charger's own number for it is recorded with every charge. It isn't shown yet: first it has to be
  found out what it means in degrees (#29)
- **Curves:** the highest and the lowest value are always marked (#27). The current is blue while the battery is charged and
  orange while it is discharged, like the capacity
- **Curves, closely:** drag over a part of a curve, or Ctrl + wheel. Then a drag moves it, and Shift + drag
  looks closer. Close enough, it shows every recorded value
- **Capacity on the label:** the charger's page and the phone show it, and what the battery held before (#23)
- **Dates** in the format you like
- **Back and forward** with the buttons of the mouse, or Alt with the arrows
- **Windows:** gets the driver for the charger's cable, from the installer or with a button in the window

### Changed

- The curves always say which slot they belong to
- **Curves:** no solid triangle in the current any more when the charger says two values in turn, and an empty battery's first
  minute near 0 V doesn't make the rest of the voltage flat. And none any more after hours in which the computer slept (#45)
- **Phone:** what was in the charger some time ago is pale and says when that was. Batteries that were taken out don't come
  back when the computer was started again (#20)
- After the discharge of CYCLE the program doesn't show the mAh of the first charge for two more minutes
- **How full a battery looks:** the same charge looks the same if the batteries were empty at the start
- The windows for types, batteries and stickers are wider, and their lists use the height that is there
- After a pause, a charge can't be overwritten any more with the numbers of another battery. If in doubt, a new one
  begins (#7)
- **When a battery is empty:** if it was never measured, the time was often hours too late. Now the program expects that a
  used battery holds less than its label says, and says "maybe". The idea came from someone who beat the
  program just by looking at the numbers (#16)

## 0.6.1 - 2026-12-25

- **Phone:** the app shows its version at the bottom, and *Connected* in green
- **Phone:** in light mode the clock and the symbols at the top can be read again

## 0.6.0 - 2026-12-25

- **Stickers from the program itself:** a sheet with the next free numbers, as a PDF in real size, for A4 and Letter
- A **+** on every sticker shows which way it goes on
- A single sticker again, from the battery's own page

## 0.5.0 - 2026-12-25

The first release, for Linux and Windows, with an Android app.

- Records every charge in the background, also while the window is closed
- The life of each battery: measured capacity, ageing, curves
- The phone asks which battery is in the charger and reads the stickers with its camera
- One history for several computers through a common folder
