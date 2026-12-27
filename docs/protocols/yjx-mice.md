# Mice on the YJX platform

Many wireless mice (MAMBASNAKE M4, Rajin Blaze Claws, K-Snake X11, EWEADN GS02 Pro, Noir M2-NEX…) use a
receiver that calls itself "YJX-CHIP USB Receiver", USB id `a8a5:2255`, and `a8a4:2255` on the cable. The same id
stands for different mice, configured from web pages on `yjx2012.com`. For now PeriHub only reads. The first report of
a mouse with report number `f0` is [issue #325](https://github.com/hex-dump/perihub/issues/325) (its descriptor below);
PeriHub had sent nothing to it. The first mouse to answer PeriHub's `f0` reads is the one of
[issue #493](https://github.com/hex-dump/perihub/issues/493), on its cable (`a8a4:2255`, PeriHub 0.18.0, Windows):
version, settings and battery, at the bytes below, and its owner confirmed the DPI levels
(`yjx-report-f0-493.json` replays it). The first mouse without report number `f0` to answer through its receiver
(`a8a5:2255`, PeriHub 0.18.1, Windows) is the one of [issue #555](https://github.com/hex-dump/perihub/issues/555),
whose owner confirmed the DPI levels (`800 / 1600 / 3200 / 4800 / 6400 / 12000`, active level `3`) and battery
(`81 %` first reading, `82 %` latest reading, not charging); `yjx-receiver-555.json` replays it.

Sources, in PeriHub's own words:
- [claws-mouse-linux](https://github.com/naevui/claws-mouse-linux) (MIT, commit ed9e0e9), from a capture of the
  Rajin Claws' official app: the transport, the version and settings commands and the settings layout.
- [EWEADN-GS02-Pro-Control](https://github.com/mimuruu/EWEADN-GS02-Pro-Control) (MIT, commit f31692d): the same
  commands sent with report number `f0` on that mouse, and the battery command.
- [OpenMouse mouse-protocol](https://github.com/OpenMouse-Project/mouse-protocol) (AGPL-3.0, commit 5a4f643), its
  K-Snake driver, facts only: the battery request and where the settings hold the lift-off distance.

## Transport

- USB interface 2, a vendor collection (usage page `ff01`, usage `10`) with 64-byte input and output reports. The
  receiver's interfaces 0 and 1 are the mouse and a keyboard: PeriHub never opens them.
- Two sources send the reports **without a report number**: a request starts with `55`, then the command; the
  answer starts with `aa`, then the same command. EWEADN's mouse uses **report number `f0`** instead: the request is
  the `f0` report number, then the command (EWEADN's `_send` puts `f0` in byte 0 and the command in byte 1, the place
  of `55`), and its code reads an answer by dropping the `f0` and taking the command from the next byte. So the
  commands and the layout of the answers are the same, with `f0` in the place of `55` and `aa`; the layout of the
  settings write in EWEADN (`f0 0f ae 0a 2f 01 01 01 …`) is the one of claws-mouse-linux's (`55 0f ae 0a 2f 01 01 01 …`),
  which is how the two are known to be the same format.
- The descriptor of the collection in the report of issue #325 (receiver `a8a5:2255`, Windows) declares exactly that:
  `06 01 ff 09 10 a1 01 85 f0 19 01 29 08 15 00 26 ff 00 75 08 95 3f 81 02 19 01 29 08 15 00 26 ff 00 75 08 95 3f 91 02 c0`,
  page `ff01`, usage `10`, report number `f0`, 63 bytes in and 63 out: 64 bytes with the number.
- So PeriHub first reads the collection's report descriptor (a request to the system, nothing reaches the mouse's
  configuration). It sends its reads with `55` when the descriptor has no report number, and with report number `f0`
  when `f0` is the only one it declares. Any other numbering is left alone: the mouse is shown read-only, with the
  descriptor in its test report.
- The mouse also sends reports by itself (`aa fa ae …` when its DPI button is pressed): PeriHub takes only an
  answer whose second byte is the command it sent.
- Through the receiver a mouse that is off does not answer: PeriHub asks again later.

## Reads

| Request | Answer |
|---|---|
| `55 03`, zeros | the version: text from byte 8 up to a zero byte (the mouse of #493 ends it with `aa`: PeriHub stops at the first byte that is not printable) |
| `55 0e`, zeros | the settings, below |
| `55 30 a5 0b 2e 01 01 00 00 00`, zeros | battery in percent at byte 8, `01` at byte 9 while charging |

With report number `f0` (EWEADN-GS02-Pro-Control, `backend/hid.py`) the same reads go out as `f0 0e a5 0b 2e 01 01 01 00 00`
for the settings and `f0 30 a5 0b 2e 01 01 01 00 00` for the battery, with a `01` at byte 7 where OpenMouse's battery
request has `00`; PeriHub sends EWEADN's bytes with `f0`, since that is what ran on a mouse of that format. The answers
begin with `f0` and the command, and the settings and the battery sit at the same bytes (EWEADN reads them one byte
lower, after dropping the `f0`). PeriHub asks for the version with `f0 03`, as claws-mouse-linux does without a number.
EWEADN asks for its "version" with command `04`, which claws-mouse-linux says is the serial number (UTF-16LE), so PeriHub
does not send it. Through the receiver a mouse that is off answers the settings with zeros only (EWEADN): PeriHub reads
that as "no answer yet" and asks again later.

The settings answer: byte 9 the lighting mode, byte 10 the polling rate (`1`–`4`: 125, 250, 500, 1000 Hz), byte
11 the number of DPI levels (1–6), byte 12 the level in use (from 1), bytes 13–24 the six levels as 16-bit
little-endian DPI, byte 49 the lift-off distance. Out-of-range values make the page show what was read and change
nothing.

Observed in [issue #555](https://github.com/hex-dump/perihub/issues/555) (plain `55`/`aa` framing, receiver
`a8a5:2255`):
- Version answer (`aa 03 00 2d 38 00 00 00`): printable ASCII `YJX.co.mouse271223Nov 12 202518:49:27Feb 20 202420:18:19`
  across bytes 8–63 with no terminator.
- Settings answer (`aa 0e 00 2f 2e ...`): byte 9 (`0x00`, lighting mode `0`), byte 10 (`0x02`, decoded as `250 Hz`,
  tester answered "not sure"), byte 11 (`0x06`, 6 levels), byte 12 (`0x03`, level 3 in use), bytes 13–24
  (`800 / 1600 / 3200 / 4800 / 6400 / 12000` DPI), byte 49 (`0xff`, reported as `255`), and bytes 50–53 `01 0a ff ff`.
- Battery answer (`aa 30 a5 0b 0a 01 01 00 51` in the first reading, `52` in the latest reading): `81 %` / `82 %`, byte 9
  `0x00` (not charging).

The MAMBASNAKE M4's vendor page, in the tester's screenshots, shows six levels from 200 to 24000 DPI, 125 to
1000 Hz, the scroll direction, a lighting mode list of its own, five buttons, macros and a factory reset.

## Not known

- **Which mice the reports of issues #325, #493 and #555 are from** is not in them. The mouse of #493 names itself
  `YJX.co.mouse`, the platform rather than a model; what follows that name (`aa 02 03`, `213`, a date and time twice) is
  not used. The mouse of #555 reports `YJX.co.mouse271223Nov 12 202518:49:27Feb 20 202420:18:19` with no separator
  byte, so PeriHub shows the full text.
- **Byte 49 = `0xff` in #555** (followed by `01 0a ff ff` at bytes 50–53): none of the documented sources define `0xff`
  as "unsupported" or "absent", so PeriHub leaves the parser unchanged and shows `255` as read. The tester also answered
  "not sure" for polling rate code `0x02` (`250 Hz`).
- No `f0` mouse has been read through its receiver yet. The layout of the reports a mouse sends by itself with
  `f0` (`aa fa ae …` is known without a number only) is not known: PeriHub takes only an answer whose second byte is the
  command it sent.

## Left out for now

Writing the settings (`55 0f`, the whole block written back), buttons (`08`/`09`), lighting and macros. A
malformed settings write can stop the sensor until the mouse is turned off (claws-mouse-linux), and the bytes after
the command differ between models, so PeriHub will write only what a tester's own mouse shows in a capture of its
vendor page, and only the fields it knows, the rest written back exactly as read.
