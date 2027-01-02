# Razer keyboards

How PeriHub talks to a Razer keyboard. **Only reads of one keyboard (a BlackWidow V4 X) have been tried with PeriHub.**
PeriHub reads every keyboard below; it also changes the BlackWidow V4 Mini HyperSpeed, the Tartarus V2 and Tartarus Pro keypads and, from OpenRazer's facts alone,
the BlackWidow V3 and V4 families, the Huntsman, the Ornata V3 and the Cynosa V2, and (since issue #451) the BlackWidow 2019
and Elite, the Cynosa Chroma, the DeathStalker V2 family and the Ornata Chroma and V2, as an experimental feature (see
"Changes", "The other keyboards PeriHub changes", "Tartarus V2" and "Tartarus Pro"). The
transport is the one of the Razer mice (`razer-mice.md`): one 90-byte feature report, number 0, read back after a
wait, with the status, transaction id, command class and id, arguments and an XOR checksum. The facts below were
found in [OpenRazer](https://github.com/openrazer/openrazer) (GPL-2.0, commit cd5c424) and are written here in
PeriHub's own words. No code was copied.

The facts of each keyboard are written into `crates/perihub-core/src/peripheral/razer_keyboard_models.rs` by
`tools/openrazer_facts.py --keyboards`, which reads OpenRazer's keyboard driver, the commands it builds and its daemon
as text. It leaves out
Razer laptops and keypads (Tartarus, Orbweaver, Nostromo), and any product id another OpenRazer driver also
claims, such as a receiver shared with a mouse. The Tartarus V2 and Tartarus Pro keypads are kept by hand in `razer_keyboard::KEYPADS`
alongside the generated table from the facts below.

## Per keyboard

| | Where it comes from in OpenRazer | Values |
|---|---|---|
| USB interface of the reports | the interface the keyboard driver sends its requests to and reads the answers from (the index of the USB request) | 1 on most keyboards, 2 or 3 on the newer ones |
| Wait before reading the answer | the same place | 600 µs on a cable, 4.9 ms through a HyperSpeed receiver |
| Battery and charging | the keyboards whose daemon offers the battery, where both reads use the same transaction id | `1f` on a cable, `9f` through the receiver, `3f` for the BlackWidow V3 Pro on its cable |
| Backlight brightness | the read of the backlight (LED `05`) from the stored values (`01`): the extended command or the standard one | extended with `1f`, `3f` or `9f`; standard with `ff` |
| Game mode | the read of the game mode light (LED `08`) from the stored values, where the daemon offers the game mode | `ff`; the Huntsman V2 and V2 Tenkeyless read it without storage, with `1f`: only read, and changed, where PeriHub changes the keyboard |
| Firmware, layout | the same on every keyboard | `ff` |

A keyboard with no brightness or game mode read in OpenRazer is not asked for it.

## BlackWidow V4 Mini HyperSpeed

| | On its cable | Through its HyperSpeed receiver |
|---|---|---|
| USB id | `1532:02b9` | `1532:02ba` |
| USB interface of the reports | 3 | 3 |
| Wait before reading the answer | 600 µs | 4.9 ms |
| Transaction id: battery, charging, brightness | `1f` | `9f` |
| Transaction id: firmware, game mode | `ff` | `ff` |
| Transaction id: the custom frame and showing it | `1f` | `9f` |
| Transaction id: the lighting effects (all stored, on the backlight) | `1f` | `9f` |
| Transaction id: the macro light's state, read and write (stored) | `ff` | `ff` |
| The macro light's effect | written without storage, `1f` | written stored, `ff` |
| Matrix of the custom frame | 5 rows of 14 columns | 5 rows of 14 columns |

Interface 3 holds, through the receiver, only a consumer control collection (usage page `000c`, the media keys),
as the device request in [issue #24](https://github.com/hex-dump/perihub/issues/24) shows. On its cable it has not
been seen yet. The receiver belongs to this keyboard: OpenRazer gives it a product id of its own and the
keyboard's commands.

## Linux

On Linux the udev rule opens a keyboard's interface only where a tester showed that it carries no typed keys:
the BlackWidow V4 Mini HyperSpeed's interface 3 ([issue #24](https://github.com/hex-dump/perihub/issues/24)),
the Tartarus V2's interface 2 ([issue #347](https://github.com/hex-dump/perihub/issues/347)) and
the Tartarus Pro's interface 2 ([issue #663](https://github.com/hex-dump/perihub/issues/663)). On most Razer keyboards the interface OpenRazer
sends to also carries what is typed: OpenRazer's daemon reads the key presses of these keyboards from interface 0
and 1. A rule that opened such an interface would let any program running as the user read the typing, so
PeriHub does not open the other keyboards on Linux, and **Send a report** lists them with their interfaces. On
Windows the system keeps typed keys from programs.

On Linux PeriHub also reads each keyboard node's report descriptor first and does not open one that declares typed
keys (the Keyboard/Keypad page, or a keyboard or keypad of the Generic Desktop page), whatever rule gave access to it.

## Reads

| Class, command | Size | Arguments | Answer |
|---|---|---|---|
| `00 81` | `02` | none | firmware major, minor |
| `07 80` | `02` | none | battery level 0–255 in the second byte |
| `07 84` | `02` | none | `01` while charging, in the second byte |
| `0f 84` | `03` | `01` (stored), `05` (backlight) | storage, LED, brightness 0–255 (extended) |
| `03 83` | `03` | `01` (stored), `05` (backlight) | storage, LED, brightness 0–255 (standard, older keyboards) |
| `03 80` | `03` | `01` (stored), `08` (game mode light) | storage, LED, `01` on or `00` off |
| `03 80` | `03` | `01` (stored), `07` (macro light) | the same for the macro light; only the V4 Mini, see "The macro light" |
| `03 82` | `03` | `01` (stored), `07` (macro light) | storage, LED, the macro light's effect (`00` static, `01` blinking); only the V4 Mini through its receiver |
| `00 86` | `02` | none | the keyboard's region (`11` Italian, `06` UK…), with transaction id `ff`: see `keyboard-layouts.md` |

Status `05` means the keyboard does not take the command: PeriHub then shows that value as not supported. Status
`04` (timed out), which a receiver may give while its keyboard is off, makes PeriHub ask again later.

## Changes

Only on the keyboards listed here and in "The other keyboards PeriHub changes": the BlackWidow V4 Mini HyperSpeed, on its cable
and through its receiver, in the tables, and the others with the transaction ids and effects of their own table.
PeriHub sends nothing else to a keyboard than the reads above, the two reads of the macro light below, and the commands in the tables below. Every
transaction id is the one OpenRazer sends for that keyboard and command. The brightness and game mode changes use
the same transaction id as their reads, and the custom frame and the lighting effects the one of the brightness.

| Class, command | Size | Arguments | What |
|---|---|---|---|
| `0f 04` | `03` | `01` (stored), `05` (backlight), brightness 0–255 | The backlight brightness. Transaction id `1f` on the cable, `9f` through the receiver. |
| `03 00` | `03` | `01` (stored), `08` (game mode light), `01` on or `00` off | The game mode. Transaction id `ff`. |
| `0f 03` | `47` | `00 00`, row, first column, last column, then red, green and blue of each column | One row of the custom colour frame. The V4 Mini's matrix has 5 rows of 14 columns (the daemon's matrix size). Same transaction id as the brightness, `1f` or `9f`. |
| `0f 02` | `0c` | `00` (not stored), `00`, `08` | Shows the custom frame, with the transaction id of the frame. |
| `0f 02` | `06`, `09` or `0c` | `01` (stored), `05` (backlight), the effect number and its values | A lighting effect of the keyboard's own memory: see below. Same transaction id as the brightness. |
| `03 00` | `03` | `01` (stored), `07` (macro light), `01` on or `00` off | The macro light's state. Transaction id `ff`. |
| `03 02` | `03` | storage, `07` (macro light), `00` static or `01` blinking | The macro light's effect: see below. |

OpenRazer sends the brightness, the game mode and the macro light's state with "variable storage" (`01`): the keyboard keeps
them in its memory. PeriHub therefore treats them as changes that stay: the No warranty box the first time, a backup of
the settings, a read-back with the commands above, and the settings put back after 15 seconds unless the user keeps the
change. The undo writes back the exact brightness byte first read, not the nearest percent.

OpenRazer draws a custom frame by sending each row, then the custom effect, with storage `00`. PeriHub does the same
for **one colour**, the same in all 70 positions, and never with storage `01`. Nothing reads the frame back, so
PeriHub cannot show it or put back what was there: it is offered as a setting it cannot read, with the warning always
on screen. What the keyboard shows after it is turned off, unplugged or put to sleep has not been checked.

### Lighting effects of the keyboard's own memory

OpenRazer's driver builds each effect with `0f 02`; the arguments are the storage, the LED, the effect number and what
follows below. It sends **every one of them with storage `01` on the backlight LED `05`** (the daemon's `set_none_effect`,
`set_static_effect`, `set_breath_*_effect`, `set_spectrum_effect`, `set_wave_effect`, `set_reactive_effect` and
`set_starlight_*_effect` are all in the V4 Mini's method list), with the transaction id `1f` on the cable and `9f`
through the receiver, one request each. PeriHub sends them the same way and offers every one of them:

| Effect | Number | Size | Arguments 3 to the end | Values |
|---|---|---|---|---|
| none (off) | `00` | `06` | `00 00 00` | |
| static | `01` | `09` | `00 00 01`, r g b | one colour |
| breathing, random colours | `02` | `06` | `00 00 00` | |
| breathing, one colour | `02` | `09` | `01 00 01`, r g b | |
| breathing, two colours | `02` | `0c` | `02 00 02`, r g b, r g b | |
| spectrum | `03` | `06` | `00 00 00` | |
| wave | `04` | `06` | direction, `28`, `00` | direction `01` (OpenRazer's client: to the right, left to right) or `02` (to the left), the two the daemon accepts for this keyboard; the speed byte is always `28` (lower is faster): the effect takes no speed |
| reactive | `05` | `09` | `00`, speed, `01`, r g b | speed 1 to 4: 500, 1000, 1500, 2000 ms (OpenRazer's client constants) |
| starlight, random colours | `07` | `06` | `00`, speed, `00` | speed 1 to 3: fast, normal, slow |
| starlight, one colour | `07` | `09` | `00`, speed, `01`, r g b | |
| starlight, two colours | `07` | `0c` | `00`, speed, `02`, r g b, r g b | |

The driver clamps the speeds and the wave direction to those ranges; PeriHub refuses any other value instead. OpenRazer's
daemon also offers a "ripple" effect: it is not a command of the keyboard, it is the daemon drawing rings on the custom
frame around the keys that were just pressed, from the key presses it reads. PeriHub never reads what is typed, so it
leaves ripple out.

**No command reads the effect in use.** OpenRazer's driver creates the files of these effects write-only for the V4 Mini,
and its daemon has no method that reads the effect: it keeps its own record of the effect, colours and speed it sent last
(its persistence config, "state for persisting across sessions"). PeriHub does the same, and is open about what that can
and cannot do:

- PeriHub keeps the last effect it sent, with its colours and speed, and up to 8 before it, in `remembered-settings.json`
  in its settings folder, by USB id (`1532:02b9` on the cable, `1532:02ba` through the receiver: the two connections do
  not share it, and nothing tells two units of one model apart).
- **Put back** sends the effect before the last one again, with the bytes of the first time, and drops the last. Every
  change after the first one can be undone this way, one step at a time.
- The effect the keyboard had before PeriHub's first change was set by Razer Synapse (or is the keyboard's own default)
  and **cannot be read, so it cannot be put back**. The page says so before the first change and suggests noting that
  effect in Synapse first. What PeriHub last sent is out of date if the effect was changed elsewhere since.
- The effects are stored changes (storage `01`): the No warranty box the first time, as for the brightness. There is no
  15-second countdown: nothing reads the effect back to check it.
- The test report lists each lighting command with its bytes, the transaction id and the keyboard's answer: `accepted
  (status 02)`, `not accepted` with the status the keyboard gave (`05` is "not supported"), or no answer. A refused
  effect is not remembered.

### The macro light

OpenRazer's driver reads and writes the macro light for the V4 Mini (`macro_led_state` and `macro_led_effect` files, and
`get_macro_mode`, `set_macro_mode`, `get_macro_effect`, `set_macro_effect` in the daemon). LED id `07`.

| Class, command | Size | Arguments | Transaction id | What |
|---|---|---|---|---|
| `03 80` | `03` | `01`, `07` | `ff` | Reads the state: `01` on, `00` off, in the third argument |
| `03 00` | `03` | `01`, `07`, state | `ff` | Sets the state, stored |
| `03 82` | `03` | `01`, `07` | `ff` | Reads the effect: `00` static, `01` blinking (the client accepts only these two; the driver clamps to 5) |
| `03 02` | `03` | `00`, `07`, effect | `1f` on the cable | Sets the effect **without storage** |
| `03 02` | `03` | `01`, `07`, effect | `ff` through the receiver | Sets the effect **stored** |

The state is stored and has a read, so PeriHub treats it like the game mode: backup, read-back and the 15-second undo. The
effect through the receiver is stored and read with the same transaction id, so it is treated the same way. On the
cable OpenRazer sends the effect without storage, so the stored effect that the read returns is not what that write
changes: PeriHub offers it as a setting that cannot be read back ("Macro light effect, not saved"), with the warning
always on screen, and does not read the stored effect there. A V4 Mini has no key row for macros, so the keyboard may
not have this light at all: if it answers the read with status `05`, or with an answer that does not look right, PeriHub
leaves the macro light out, shows why and sends nothing to it.

## The other keyboards PeriHub changes

The commands are the ones of the tables above, the same bytes, as OpenRazer's driver builds them. What differs per
keyboard is written into `razer_keyboard_models.rs` by `tools/openrazer_facts.py --keyboards`, which stops unless the
driver and the daemon give it each fact in the shape PeriHub sends it: the transaction id of every effect (stored, on the
backlight), of the rows of the custom frame and of the command that shows them, of the brightness change and of the
macro light's effect; the effects the daemon offers and the driver builds; the numbers the daemon sends the wave. A
keyboard whose facts do not fit stays read-only (the Huntsman V3 Pro 8KHz and V3 HE: the driver picks their storage while
it runs). The brightness is changed only where OpenRazer reads it back, and always with the extended command (`0f 04`);
where OpenRazer reads it with the standard one (`03 83`, `ff`: Huntsman V2 Analog, Mini Analog, V3 Pro, V3 Pro Mini) that
read is the read-back.

| Keyboards | Effects (stored) | Custom frame: rows, show | Macro light's effect | Wave: right, left | Not offered |
|---|---|---|---|---|---|
| BlackWidow V3, V3 TK, V3 Pro on its cable | `3f` | `1f`, `3f` | not stored, `3f` | 1, 2 | |
| BlackWidow V3 Pro through its receiver | `9f` | `9f`, `9f` | not stored, `3f` | 1, 2 | |
| BlackWidow V3 Mini HyperSpeed, cable / receiver | `1f` / `9f` | same as the effects | not stored `1f` / stored `ff` | 1, 2 | |
| BlackWidow V4, V4 Pro, V4 75% | `1f` | `1f`, `1f`, **no answer read** | not stored, `1f` | 1, 2 | |
| BlackWidow V4 X | `1f`, except static and reactive `3f` | `1f`, `1f` | not stored, `1f` | 1, 2 | |
| BlackWidow V4 Tenkeyless and Low-profile Tenkeyless HyperSpeed, cable / receiver | `1f` / `9f` | same as the effects | no macro light in the daemon | 1, 2 | |
| Huntsman, Elite (9 rows), Tournament Edition, Mini, Mini JP | `3f` | `3f`, `3f` | not stored, `3f` | 1, 0 | |
| Huntsman V2, V2 Tenkeyless | `1f` | `1f`, `1f` | stored, `ff`; game mode not stored, `1f` | 1, 2 | |
| Huntsman V2 Analog, Mini Analog | `1f` | `1f`, `1f` | stored, `ff` | 1, 2 | starlight |
| Huntsman V3 Pro, V3 Pro Mini | `1f` | `1f`, `1f` | stored, `ff` | 1, 2 (Mini: 1, 0) | |
| Huntsman V3 Pro TKL | `1f` | `1f`, `1f` | none in the driver; no brightness read, so no brightness change | 1, 2 | |
| Ornata V3, V3 (alternate): 1 row of 10 | `1f` | `1f`, `1f` | not stored, `1f` | 1, 2 | reactive, starlight |
| Ornata V3 Tenkeyless: 1 row of 8 | `1f` | `1f`, `1f` | not stored, `1f` | 1, 2 | starlight |
| Ornata V3 X, V3 X (alternate): 1 row of 1 | `1f` | `1f`, `1f` | not stored, `1f` | | breathing with random colours, wave, reactive, starlight |
| Cynosa V2 | `1f` | `1f`, `1f` | stored, `ff` | 1, 0 | |

The daemon sends a wave to the right as 1 and to the left as 2; where a keyboard takes 0 and 1 (its `WAVE_DIRS`) it sends
the first of them for what the keyboard does not have, so PeriHub sends 1 for left to right and 0 for right to left.
The custom frame is as large as the daemon's matrix for the keyboard (rows up to 9, columns up to 23; a row is sent with
the size `47` OpenRazer gives every keyboard). On the BlackWidow V4, V4 Pro and V4 75% OpenRazer sends the rows and the
command that shows them without reading an answer ("some devices don't like us asking for responses"): PeriHub sends
them the same way, waits the keyboard's usual time after each one, and cannot tell whether the keyboard took them.
The macro light's state is read and sent stored with `ff` on every keyboard whose daemon has a macro light; the
Huntsman V3 Pro TKL has its state but OpenRazer's driver names no effect for it.

**What a tester has confirmed:** only reads of a BlackWidow V4 X (firmware, brightness with `1f`, game mode with `ff`,
layout with `ff`), in [issue #170](https://github.com/hex-dump/perihub/issues/170). No change has been tried on any of
these keyboards; they are experimental until a report says what happened.

## Tartarus V2

The Razer Tartarus V2 (`1532:022b`) is a wired one-handed gaming keypad requested in
[issue #347](https://github.com/hex-dump/perihub/issues/347). It uses the same 90-byte feature report transport and
commands as the keyboards above, with a few differences documented in OpenRazer (`cd5c424`, facts only; no code copied)
and in the report descriptors of issue #347:

| | Value |
|---|---|
| USB id | `1532:022b` |
| USB interface of the reports | `2` (the only interface declaring the 90-byte feature report) |
| Wait before reading the answer | 600 µs |
| Battery | none (wired) |
| Backlight brightness read and write | extended (`0f 84` / `0f 04`), size `03`, stored (`01`), **LED `00`** (not LED `05`), transaction id `1f` |
| Game mode read and write | `03 80` / `03 00`, size `03`, stored (`01`), LED `08`, transaction id `ff` |
| Macro light state read and write | `03 80` / `03 00`, size `03`, stored (`01`), LED `07`, transaction id `ff` |
| Macro light effect write | `03 02`, size `03`, not stored (`00`), LED `07`, transaction id `1f` |
| Custom frame rows and show | `0f 03` (size `47`) and `0f 02` (size `0c`, `00 00 08`), transaction id `1f`, answers read; **4 rows of 6 columns** |
| Lighting effects (stored, LED `05`) | disabled in PeriHub because the previous effect cannot be read back. OpenRazer documents (off, static, breathing, spectrum, wave `1`/`2`, reactive, starlight); transaction id `1f`, except **breathing (`02`) which uses `3f`** |
| Firmware and layout reads | `00 81` and `00 86`, transaction id `ff` (if the keypad declines layout with status `05`, PeriHub leaves it out) |

**Interface and Linux access:** The report descriptors captured on Windows in issue #347 show three HID interfaces:
interface 0 (`0001/0006`, boot keyboard, no feature report), interface 1 (`0001/0000`, `0001/0006`, `0001/0080`,
`000c/0001`, no feature report) and interface 2 (`0001/0002`, mouse/scroll wheel and vendor `ff00/0040`, with an 8-byte
input report and the **90-byte feature report**). OpenRazer binds its control attributes to the mouse interface
(interface 2) and uses index `01` by default for raw USB control transfers; over HID, only interface 2 declares the
90-byte feature report and it carries no keyboard or keypad usages, so PeriHub opens interface 2 alone on both Windows
and Linux (`70-perihub.rules`), while still checking the report descriptor for typed keys on Linux.

**Left out for now on the Tartarus V2:** the three profile indicator LEDs (red `0c`, green `0d`, blue `0e`, read and
written stored with `03 80` / `03 00` and transaction id `ff` in OpenRazer), key remapping, thumb D-pad and scroll
wheel assignments, onboard profiles, macros, Hypershift and the ripple effect (which needs key presses).

**The first report** ([issue #436](https://github.com/hex-dump/perihub/issues/436), PeriHub 0.17.0 on Windows, firmware
v1.0) confirms the brightness: read at 100 %, set to 99 % and read back, and put back, also by the timed undo. That
keypad answered status `05` (not supported) to the stored reads of the game mode (`03 80 01 08`) and of the macro light
(`03 80 01 07`), so PeriHub offers neither on it. Not known: whether other firmware versions take them, or this one
without storage. The temporary colour was not part of the test, and nobody has tried the keypad on Linux.

## Tartarus Pro

The Razer Tartarus Pro (`1532:0244`) is a wired one-handed analog-optical gaming keypad requested in
[issue #663](https://github.com/hex-dump/perihub/issues/663). It uses the same 90-byte feature report transport and
extended lighting commands as the keyboards above and the Tartarus V2, with the differences documented in OpenRazer
(`cd5c424`, facts only; no code copied) and in the Windows report descriptors of issue #663:

| | Value |
|---|---|
| USB id | `1532:0244` |
| USB interface of the reports | `2` (explicitly index `02` in OpenRazer, and the only interface declaring the 90-byte feature report) |
| Wait before reading the answer | 600 µs |
| Battery | none (wired) |
| Backlight brightness read and write | extended (`0f 84` / `0f 04`), size `03`, stored (`01`), **LED `00`** (not LED `05`), transaction id `1f` |
| Game mode | not supported in OpenRazer |
| Macro light | not created by OpenRazer's driver and not offered by its daemon (the driver contains an unreachable `03 02` `NOSTORE` case with transaction id `1f`, but PeriHub does not expose or send it) |
| Profile indicator LEDs | not supported in OpenRazer |
| Custom frame rows and show | `0f 03` (size `47`) and `0f 02` (size `0c`, `00 00 08`), transaction id `1f`, answers read; **1 row of 21 columns** |
| Lighting effects (stored, LED `05`) | disabled in PeriHub because the previous effect cannot be read back. OpenRazer documents off, static, breathing (transaction id `3f`), spectrum, wave (`1`/`2`), reactive and starlight with transaction id `1f` |
| Firmware and layout reads | `00 81` and `00 86`, transaction id `ff` (if the keypad declines layout with status `05`, PeriHub leaves it out) |
| Device mode (`00 04`) | **never sent**: OpenRazer notes that the Tartarus Pro resets if it receives the device mode command |

**Interface and Linux access:** The report descriptors captured on Windows in issue #663 (`bcdDevice 0x0200`) show
three HID interfaces: interface 0 (`0001/0006`, boot keyboard, no feature report), interface 1 (`0001/0000`,
`0001/0006`, `0001/0080`, `000c/0001`, no feature report) and interface 2 (`0001/0002`, mouse/scroll wheel and vendor
`ff00/0040`, with an 8-byte input report and the **90-byte feature report**). The 85-byte raw descriptor on interface 2
is byte-for-byte identical to the Tartarus V2's and carries no keyboard or keypad usages, so PeriHub opens interface 2
alone on both Windows and Linux (`70-perihub.rules`), while still checking the report descriptor for typed keys on
Linux.

**Left out for now on the Tartarus Pro:** stored lighting effects (cannot be read back), analog optical actuation and
dual-function keys, key remapping, thumb D-pad and scroll wheel assignments, the 8 onboard profiles, macros, Hypershift
and the ripple effect (which needs key presses). Nobody has tried PeriHub on a Tartarus Pro yet, so it ships as
experimental (brightness was confirmed on the Tartarus V2 in #436 with the same `0f 84` / `0f 04` LED `00` command).

## Left out for now

- **The ripple effect**, as above: it needs the key presses.
- Colours for single keys or groups: the frame's rows and columns are known, but no source PeriHub may use says which
  key sits at which position of the matrix of a keyboard.
- The device mode, key remapping, the Hypershift layer, macros and onboard profiles. Key remapping,
  the Hypershift layer and profiles are not described by any source PeriHub may use: they would need USB captures
  of Razer Synapse from a tester. OpenRazer gives the V4 Mini no polling rate, no idle time and no low-battery
  threshold.
- Changes on the keyboards not listed above (the older Chroma models: the BlackWidow Chroma, Chroma V2, Tournament
  Edition, Overwatch, X Chroma and X Tournament Edition, the DeathStalker Chroma and the Cynosa Lite): OpenRazer builds
  their brightness or their custom frame with the standard commands, which `tools/openrazer_facts.py` refuses. The ones
  that use the same commands as the families above (the BlackWidow 2019 and Elite, the Cynosa Chroma, the DeathStalker
  V2 family, the Ornata Chroma and Ornata V2) were added in issue #451, through the tool's checks. They stay read-only; the Huntsman V3 Pro 8KHz and V3 HE because
  OpenRazer picks their storage while it runs.
