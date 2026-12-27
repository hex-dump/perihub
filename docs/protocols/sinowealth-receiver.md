# Mice behind the SinoWealth receiver 258a:002f

A 2.4 GHz receiver with a SinoWealth controller, USB id `258a:002f`, comes with wireless mice of several brands. The
id does not say which mouse is behind it: only the mouse's own answers do. PeriHub only reads. The request is
[issue #332](https://github.com/hex-dump/perihub/issues/332); the
[Windows 0.18.1 follow-up report #568](https://github.com/hex-dump/perihub/issues/568) shows that the identifier,
link and battery reads work with a mouse reporting `9201`. Its settings layout and actual mouse model are not known,
and no setting was read or written.

The transport is the one of the [Glorious mice](sinowealth-glorious.md) with other report numbers and lengths: a short
command on feature report 5, a settings block on another report.

## Sources

[OpenMouse mouse-protocol](https://github.com/OpenMouse-Project/mouse-protocol) (AGPL-3.0, commit `f9aa90b`), facts
only, no code and none of its recordings copied:

- `captures/redragon-m690-pro/`: USBPcap recordings on Windows, exported to text, of the official app of the Redragon
  M690 PRO with three mice, over the cable (`258a:002e`) and through the receiver (`258a:002f`), some of OpenMouse
  itself with the same mice, and the report descriptors.
- `docs/redragon-m690-pro-testing.md`, only for what its author saw while recording: what the official app showed, the
  measured report intervals and the colours of the LED.
- `captures/cosmic-byte-kilonova-3335ic/`: every answer of a Cosmic Byte Kilonova 3335IC through its receiver, read
  with node-hid on Windows, no official app involved; and pull request #249, where the owner says what the DPI button
  did and that changing the DPI and the polling rate works on the mouse.

Left out on purpose: what those pages take from the configuration files of the official app and not from traffic (its
list of 24 DPI values, the scale of brightness and speed, which button each slot is). Other projects describe this
receiver from the disassembly of the official app: nothing is taken from them.

[Wireless-Device-Battery-Monitor](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor) (GPL-3.0, commit
`b999fc7`) follows the same OpenMouse page and says it checked the link and battery reads on a third mouse, a Redragon
M602-KS. It adds no other fact.

## Transport

- USB interface 1. The descriptor in issue #332 has, on that interface, a keyboard collection (report 1), media keys
  (report 2) and four vendor collections: page `ff00` with report 5 (feature, 8 bytes with the number), report 7 (input,
  8 bytes) and report 8 (feature, 520 bytes), and page `ff01` with report 6 (feature, 8 bytes). The M690 PRO's
  receiver declares the same reports with the same lengths.
- **A read** sends the 8 bytes `05 CC 00 00 00 00 00 00` as feature report 5, where `CC` is the command, then reads a
  feature report: report 5 for a short answer, report 8 for a block. Byte 1 of the answer repeats the command. That
  is how the official app reads: the notes of the recordings say each answer follows a `05 CC`, and leave those lines
  out of the text except where no answer came.
- Report 5 must be read with a length of 8. The recording of a browser that asks for 520 shows the mouse refusing it.
- Without a request first, report 5 holds something else: in issue #332 it reads `05 00 65 00 6f 00 75 00`. So an
  answer that does not repeat the command is not an answer.
- On Windows each collection is a device of its own: PeriHub finds the one with report 5 and the one with report 8 by
  their descriptors, as for the Glorious mice, and sends nothing if either is missing or has another length.
- **On Linux** one hidraw node holds the whole interface, the keyboard collection included, and a receiver shared by
  several products may have more than a mouse's own keys behind it: PeriHub does not open it, and no udev rule does.

## Reads

| Command | Answer | Recorded from |
|---|---|---|
| `01` identifier | `05 01`, four ASCII characters | M690 PRO: `2945` (mouse firmware 2.95 and 2.97); Kilonova: `2315`. Four zeros until the mouse has reached its receiver for the first time |
| `80` link | `05 80 01 01` linked, `05 80 00 01` or `05 80 00 02` not | both mice linked; the M690 PRO turned off (`01`) and asleep (`02`). What byte 3 means is not known |
| `90` battery | `05 90 11`, level in percent | M690 PRO: `64`, then `63`; Kilonova: `46`, 70 % |
| `21` settings | report 8: `08 21`, 154 bytes in all | both |

Issue #568 records the identifier `9201`, link `05 80 01 01 00 00 00 00` and battery
`05 90 11 30 00 00 00 00` (48 %). The replay in `sinowealth-receiver-568.json` holds the exact requests and
answers, including both collection descriptors. No settings request was made for this identifier.

The rest of a short answer is zeros. The receiver answers the identifier, the battery and the settings from its own copy
also while the mouse is off: the battery is then the last level it knew, so PeriHub shows the level only while the link
answers `01`. No recording has a level of 0, so PeriHub does not show one.

Not sent, though the recordings have them: `22` (the buttons: the slots are recorded, not which button each one is),
`11` and `12` (the same blocks for the cable, `258a:002e`, which PeriHub does not know), `30` and `31`
(macros), and every write (a block on report 8). Report 6 was never used by the official app.

## The settings block

154 bytes with the report number. A longer reading (Windows may give the whole 520) has zeros after them. The recorded
blocks have zeros in bytes 2–7 and end with `a5 00`. Byte 9 is `13` in every block of the M690 PRO and `11` in the
Kilonova's: PeriHub decodes a block only when the identifier and this byte both belong to the same mouse.

| Byte | M690 PRO (`2945`, `13`) | Kilonova 3335IC (`2315`, `11`) |
|---|---|---|
| `0a` | polling rate: `1` 125, `2` 250, `3` 500, `4` 1000 Hz | `04` |
| `0b` | high 4 bits: DPI level in use, from 1; low 4 bits: how many levels, always 5 | the same, 6 levels |
| `0c` | `00` in every recording | `00` |
| `0d` + 2n | DPI of level n + 1, a number; the next byte is `00` | the same |
| `2d` + 3n | colour of level n + 1: red, green, blue | not known |
| `45` | lighting effect: `1` Colorful Streaming, `2` Steady, `3` Breathing | not known |

How each was seen on the M690 PRO:

- **Polling rate**: the official app wrote `1`, `2` and `3` when 125, 250 and 500 Hz were chosen, and OpenMouse wrote
  `4` for 1000 Hz; the time between the mouse's reports followed each one (8, 4, 2 and 1 ms).
- **Level in use**: pressing the DPI button through the receiver sends input report 7 with the level and its number
  (`07 11 01 05 18`: level 5, number `18`), and the next reading of byte `0b` is `55`; the same for levels 1 and 3.
- **DPI**: the number is a place in a list, not the DPI. The app wrote `01`, `0c` and `18` on each of the five levels when
  250, 3000 and 8000 were chosen; `02`, `04` and `08` are the levels it showed as 500, 1000 and 2000. The other numbers
  are only in the app's configuration file, so PeriHub does not turn them into a DPI: when a level has one, it shows
  the numbers as they are stored and no DPI.
- **Colours**: the app wrote five colours chosen by the author at these bytes, and the LED showed them.
- **Effect**: the app wrote `2`, `3` and `1` when those effects were chosen.

On the Kilonova:

- **DPI**: the six numbers are `03 07 0f 1f 3f 9f`, which are 400, 800, 1600, 3200, 6400 and 16000 as
  `number × 100 + 100`, the rule of several mice with this kind of controller (see the Glorious page). The owner went
  through the six levels with the DPI button and got the same numbers in the same order, and says the DPI written
  with this rule works. No official app was compared, so this is weaker than the M690 PRO's.
- **Polling rate**: only the number `04` was read, and nobody measured the rate: PeriHub shows the number.

## What PeriHub does

- Its command list holds exactly the four reads above, all 8 bytes of each. Everything else is refused before it leaves.
- It reads the descriptors, then the identifier, the link, the battery (only when linked), and the settings (only for the two
  identifiers above). It waits 100 ms before reading an answer, a margin of its own, and reads up to three times
  when the answer is refused or still repeats another command.
- With any other identifier it shows the identifier, the link and the battery, and says that the settings of that mouse are
  not known. The identifier in a test report is what tells which recording is missing.
- An answer of another length, with another command, or with a value not in the tables above is not shown: the
  page says "unexpected answer" and what it was.
