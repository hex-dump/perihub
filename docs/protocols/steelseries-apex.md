# SteelSeries Apex Pro, Apex 7, Apex 7 TKL, Apex 5 and Apex 9 TKL

Five SteelSeries keyboards that share the vendor HID collection on USB interface 1 (usage page `ffc0`):

- **First generation**: the **Apex Pro** (`1038:1610`, issue #111), the **Apex 7** (`1038:1612`), the **Apex 7 TKL** (`1038:1618`) and the **Apex 5** (`1038:161c`). The Windows transcript
  in [#364](https://github.com/hex-dump/perihub/issues/364) shows the Apex 7 TKL answering both firmware requests
  with `4.16.6` without an echo. The brightness request (`a3`) received no answer.
- **Apex 9 TKL** (`1038:1634`, issue #376): uses the second-generation and third-generation direct-lighting commands
  on the same vendor collection, with a 512-byte feature report and no OLED display.

What PeriHub reads, and what it changes as an experimental feature, is listed under "What
PeriHub does". The Apex 3 TKL uses the 8-zone protocol (`crates/perihub-core/src/apex`), and the full-size
Apex 3 (`1038:161a`) uses a separate 10-zone protocol (`docs/protocols/steelseries-apex-3.md`); neither is described here.

## Sources, in PeriHub's own words

- [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL-2.0-or-later, commit 6b681e3c, 19 November 2026; and commit
  e4ed1f93, 20 December 2026), its SteelSeries Apex controller (`Controllers/SteelSeriesController`:
  `SteelSeriesApexController`, `SteelSeriesApexBaseController`, `SteelSeriesApexRegions.h`,
  `SteelSeriesControllerDetect.cpp`, `SteelSeriesDevices.h`). OpenRGB says it is based on the public plugins of SignalRGB.
  GPL, so only facts were taken (ids, interface, report sizes, commands, bytes, answers, firmware threshold) and written
  here; the Rust was written from this page alone, with neither project open. No code was copied.
- [apex-tux](https://github.com/not-jan/apex-tux) (Unlicense, commit d0911fe, 10 September 2026): the picture the OLED
  display of the first-generation keyboards takes, which it sends to them from Linux. Public domain, so no attribution is
  needed; it is credited anyway. Its code lists the Apex Pro, 7, 7 TKL, 5 and Pro TKL; the comment above the first four
  says "never tested", and its README says that it supports the Apex Pro, 5 and 7.
- The device request of issue #111 (an Apex Pro on Windows, with PeriHub 0.9.6): the USB interfaces and what each
  carries, which agrees with OpenRGB's choice of interface 1.
- The device request of issue #376 (an Apex 9 TKL on Linux, with PeriHub 0.15.0, `bcdDevice` `0x0119`): its five USB
  interfaces and report sizes, confirming interface 1 (`ffc0/0001`, input 64 bytes, output 64 bytes, feature 512 bytes)
  carries no keyboard typing.
- A pull request of another project (steelseriesgg-rs #318, an Apex Pro of 2024, `1038:1640`) says the `3a` colour frame below was
  tried on that keyboard: a colour held without being sent again, and a sweep lit every key at its HID usage. That is another
  keyboard, so it only supports the frame, and PeriHub does not add that id.

Looked at and **not used**:

- OpenMouse's keyboard-protocol (AGPL-3.0) says in its own notes that its SteelSeries commands come from the device
  descriptions shipped with SteelSeries GG, "extracted locally". PeriHub does not use facts that come from reading the
  official software, even when someone else did it. Its notes list the legacy Apex Pro (`1610`, `1614`, `1640`) among the families it does not cover.
- apex-control (MIT) controls the wired Apex Pro TKL Gen 3 (`1642`) only and says the other Apex models use different commands.
- apex-analog-mapper (MIT) reads how far each key is pressed on the original Apex Pro TKL (`1614`) with a command PeriHub has no
  page for, and marks the full-size Apex Pro "untested". Not used.
- Nothing public documents the per-key **actuation point** (OmniPoint) of the original Apex Pro, nor its key remapping, macros
  or onboard profiles: they wait for a recording of SteelSeries GG made by a tester (docs/captures.md).

## The five models

| USB id | Name | Interface | Collection | Feature report | Protocol |
|---|---|---|---|---|---|
| `1038:1610` | Apex Pro | 1 | usage page `ffc0`, usage `0001` | 642 bytes | first generation (`3a`, `3b`, OLED `61`) |
| `1038:1612` | Apex 7 | 1 | the same | 642 bytes | first generation |
| `1038:1618` | Apex 7 TKL | 1 | the same | 642 bytes | first generation |
| `1038:161c` | Apex 5 | 1 | the same | 642 bytes | first generation |
| `1038:1634` | Apex 9 TKL | 1 | the same | 512 bytes | Gen 2 / Gen 3 (`40`, `3b` or `4b` + `41`, no OLED) |

OpenRGB detects all five by USB interface 1 alone; it says the same 112-key colour list is sent whatever the model, and
the keyboard picks the keys it has and ignores the others.

The Apex Pro of issue #111 shows its collections like this: interface 1 is the vendor collection (usage page `ffc0`, no report
number, input 64 bytes, output 64 bytes, feature 642 bytes), interface 4 a second vendor collection (usage page `ffc1`, input 64
bytes), and interfaces 0, 2 and 3 carry a keyboard, a mouse and media keys.

The Apex 9 TKL of issue #376 (`bcdDevice` `0x0119`, Linux) exposes five USB interfaces:

- interface 0: `0001/0006` (keyboard, input 8 bytes, output 1 byte)
- interface 1: `ffc0/0001` (vendor, no report number, input 64 bytes, output 64 bytes, **feature 512 bytes**)
- interface 2: `0001/0006` (keyboard, input 32 bytes, output 1 byte)
- interface 3: `000c/0001` + `0001/0002` (media + mouse)
- interface 4: `ffc1/0001` (vendor, input 64 bytes)

**PeriHub opens only interface 1.** The others carry what is typed or unrelated input.

Left out on purpose, although OpenRGB lists them:

- **Apex Pro TKL** (`1614`): OpenRGB gives the Apex Pro TKL the first-generation protocol until firmware 1.19.7 and the
  third-generation one (`4b`, `40`, `41`) from then on, by a test (major version above 1, or 1.19.7 and later) that puts
  every unit with the firmware 4.x seen in other projects in the newer kind, while another project says the `3a` frame
  works on a Gen 3 keyboard with firmware 4.16.8. PeriHub cannot tell which one a Pro TKL is, so it leaves it out.
- **Apex 9 Mini** and the **2023 and Gen 3 models**: not requested yet, and the wireless versions use yet another command
  for their colours.
- **Apex Pro 3** (`1640`): OpenRGB gives it this protocol, but apex-tux gives it another picture format for the display.
- **Apex M750, Apex (OG), Apex 350**: other protocols.

## Transport

- Report number 0 everywhere. An **output report** is 64 bytes: the command, then its arguments, then zeros. The keyboard answers
  with an **input report** of 64 bytes.
- A **feature report** is:
  - **642 bytes** (643 with report number 0) on the first-generation models (Apex Pro, Apex 7, Apex 7 TKL, Apex 5).
  - **512 bytes** (513 with report number 0) on the **Apex 9 TKL**. Sending the 642-byte Gen 1 report stalls the control
    transfer on the Apex 9 TKL.
  In both cases the report holds the command, its data, and trailing zeros. OpenRGB says that a feature report of any
  other size makes the keyboard stall the control transfer.
- OpenRGB reads every answer from the input endpoint, after an output report.
- Other programs that have the collection open (SteelSeries GG) receive the same answers: a request has to accept only the answer
  that carries its own command.

## Reads (output report, answer on the input endpoint)

| Request | Answer | Models |
|---|---|---|
| `90 00` | the keyboard's firmware version as ASCII text with two dots (`1.2.3`). OpenRGB drops the first byte when it is `90` (an echo of the command) and removes the zeros, so the echo is optional | all five |
| `90 01` | the same for the LED controller (the first generation has two versions, OpenRGB prints "KBD: x / LED: y"). Gen 2+ models report only keyboard firmware and ignore `90 01`, so PeriHub never sends `90 01` to the Apex 9 TKL | Gen 1 only |
| `a3` | `a3 00 LL`: the brightness, `LL` from 0 to 10. A keyboard that does not have it answers with `ff` in the second byte, and OpenRGB then leaves the brightness alone | all five |
| `f5` | region: **PeriHub does not read it** | none |
| `ff` | the serial number in the first 19 bytes, whose first five digits are the product number (the region): **PeriHub does not read it**, because it tells units apart and OpenRGB's table of product numbers has the layout of only a few of them | none |

OpenRGB waits 2 ms for the firmware and 100 ms for the brightness. PeriHub waits longer.

## Changes

| Command | What it does | Models | Kind |
|---|---|---|---|
| `23 LL` (output, 64 bytes) | sets the brightness, 0 to 10, "the same setting the brightness keys on the keyboard step through". OpenRGB says it applies to the keyboard's own lighting and that direct-lighting colours do not depend on it. Whether it is stored in the keyboard is not documented | all five (when `a3` answered a level) | change |
| `3a NN (KK RR GG BB) x NN` (feature, 642 bytes) | **direct lighting (Gen 1)**: `NN` keys, each a HID usage `KK` with its colour. The colours last until the keyboard is told to go back to its own lighting; nothing documents what happens to a key that is not in the frame, so PeriHub always sends all 112 of them | Gen 1 | change, not stored |
| `40 NN (KK RR GG BB) x NN` (feature, 512 bytes) | **direct lighting (Apex 9 TKL, Gen 2 and Gen 3)**: same layout (`2 + 112 * 4 = 450 <= 512` bytes, padded to 512 bytes) with command byte `40` | Apex 9 TKL | change, not stored |
| `4b` (feature, 512 bytes) | **direct lighting initialisation (Gen 3)**: sent before `40` (on first entry into direct lighting, and again after returning to onboard lighting with `41`) when the Apex 9 TKL firmware is `1.19.7` or newer (`major.minor.patch >= 1.19.7`). Padded to 512 bytes to match the HID descriptor on Windows and Linux without stalling | Apex 9 TKL (`>= 1.19.7`) | change, not stored |
| `3b` (output, 64 bytes) | **back to the keyboard's own lighting** (its profile). OpenRGB sends it when it leaves direct mode and when it closes | Gen 1, and Apex 9 TKL (`< 1.19.7`) | change |
| `41` (output, 64 bytes) | **back to the keyboard's own lighting** on Gen 3 firmware | Apex 9 TKL (`>= 1.19.7`) | change |
| `61` + 640 bytes + `00` (feature, 642 bytes) | **the OLED display**: a picture of 128 x 40 pixels, one bit each, row by row from the top, 16 bytes per row, the leftmost pixel in the highest bit | Gen 1 only (Apex 9 TKL has no display) | change, not stored |

apex-tux sends the display's feature report with `61` as its report number; the bytes on the wire are the same as with report
number 0 and `61` first, which is how PeriHub sends it (every report with report number 0, the one the descriptor declares).

The keys of the frame, as OpenRGB sends them, in order (HID usages): `04` to `1d` (A to Z), `1e` to `27` (1 to 0), `28` Enter, `29`
Esc, `2a` Backspace, `2b` Tab, `2c` Space, `2d` to `30` (minus, equals, the two brackets), `32` (the key next to Enter on ISO),
`33` to `38` (semicolon, quote, grave, comma, period, slash), `39` Caps Lock, `3a` to `45` (F1 to F12), `46` to `4e` (Print Screen,
Scroll Lock, Pause, Insert, Home, Page Up, Delete, End, Page Down), `4f` right, `50` left, `51` down, `52` up, `64` (the key next
to the left Shift on ISO), `e0` to `e7` (the eight modifiers), `f0` (the SteelSeries key), `31` (the backslash of ANSI keyboards),
`87` to `8b` (the Japanese keys), `53` to `63` (the number pad) and `fb` (media play/pause): **112 keys**, so the payload uses 450 bytes
(451 with report number 0), fitting inside both the 642-byte Gen 1 feature report and the 512-byte Apex 9 TKL feature report.

## What PeriHub does

- **Reads** the keyboard firmware (and, on Gen 1 models only, the LED controller firmware) and the brightness, with the
  commands above and nothing else. An answer that is not a version (or, on the Apex 9 TKL, cannot be parsed as
  `major.minor.patch` to select Gen 2 vs Gen 3), or a brightness above 10, leaves the keyboard read-only with the reason.
  A keyboard that does not answer the brightness or answers `a3 ff` is shown without it. The firmware is read once, the
  brightness again every few seconds.
- **Brightness**, in tens of percent, as an experimental change (when brightness read-back succeeded): a backup of the
  settings first, the change, a read-back, and the 15-second undo. Nothing is saved to the keyboard (no command that does
  is listed).
- **Colours**, one colour for the whole keyboard or one for each group of keys (letters, number row, F1 to F12, navigation keys and
  arrows, number pad, modifiers and the SteelSeries key, all the other keys), sent as one frame with all 112 keys (`3a`
  in 642 bytes on Gen 1; `40` in 512 bytes on Apex 9 TKL, preceded by the 512-byte `4b` init feature report on firmware
  `>= 1.19.7`). The keyboard cannot be asked what it shows, so PeriHub cannot read it back or undo it, and says so:
  unplugging the keyboard brings back its own lighting. A group never sent is dark.
- **Back to the keyboard's own lighting** with `3b` on Gen 1 and on Apex 9 TKL firmware `< 1.19.7`, or `41` on Apex 9
  TKL firmware `>= 1.19.7`.
- **Colours per key** (experimental, made for the Apex 7 TKL, on the four Gen 1 models only; the Apex 9 TKL keeps the lighting above): the page's lighting has two
  modes, "Keyboard's own lighting" (`3b`) and "Per key (PeriHub)" (the `3a` frame); neither number on the page (0 and 255) is
  sent. The colours are edited on PeriHub's own grid of a full-size keyboard, 22 columns by 6 rows (main block, navigation keys,
  number pad), each cell a HID usage of the frame's list; the keyboard lights the keys it has, so the TKL shows no number pad.
  The six keys of the frame that are not on the grid take the colour of a neighbour (the Japanese keys `87` to `8b` that of
  Space, `fb` that of Pause), so the frame always carries all 112 keys. A change in this mode is backed up, read back from what
  was sent (the keyboard cannot be asked) and undone after 15 seconds unless kept, like the brightness. PeriHub keeps the colours
  per key and whether the mode is on in `steelseries-apex-colours.json` in its settings folder, by USB id, and sends the frame
  again once when the keyboard is connected again and has answered the firmware read; a connection that may not change
  anything sends nothing. The session-only colours above (whole keyboard, groups, game lighting) take the keys over and show the
  per-key mode as off until it is chosen again; the kept colours come back at the next connection.
- **No built-in effects**: OpenRGB's controller for this generation has only its direct mode, and no source documents the
  keyboard's own effects, so none are offered. No new command was added for them.
- **The display** (Gen 1 only): clear it, light every pixel, or a test pattern, as one 128 x 40 picture. Not exposed on
  the Apex 9 TKL, and command `61` is not listed in its allowed commands.

Never sent: `89` (select a profile, which OpenRGB defines and never sends), `f5` (region), `ff` (serial number), or any
save/reset/bootloader command. First-generation models never allow `40`, `41` or `4b`; the Apex 9 TKL never allows
`90 01`, `3a` or `61`.
