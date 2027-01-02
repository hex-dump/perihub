# EVision keyboards (320f and 0c45 ids, vendor collection `ff1c`)

Keyboards on an EVision controller, sold under many brands (Redragon, Glorious, Ajazz, Tecware, Cosmic Byte, Surmen…).
Their lighting, key assignments and macros are configured through one vendor HID collection, usage page `ff1c`, on
USB interface 1 (interface 2 on a Redragon K708 Pro on its cable). **On Linux PeriHub does not open them** (see "Linux"
below); on Windows the collection is a device of its own. PeriHub reads every listed id, and on three ids it changes, as an experimental feature, everything the
sources document: the lighting header, the colours per key and the key table.

## Sources, in PeriHub's own words

Both are GPL-2.0, so only facts were taken (commands, byte layouts, ids, safety notes) and written here; the Rust
was written from this page alone, with neither project open. No code was copied.

- [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL-2.0-or-later, commit 91714d1, 18 November 2026), its
  EVision controllers (`Controllers/EVisionKeyboardController`, and the `EVisionV2KeyboardController` folder next to
  it): the packet format, the commands, the lighting header, the id lists and the interface and usage page. Its
  older controller ("V1") never reads anything back; its newer one ("V2") does. Looked at again at commit 6b681e3
  (20 November 2026) for the colours per key of the older controller: the packet size, the 126 LEDs and their map
  (`RGBController_EVisionKeyboard.cpp`), and the header parameters it names but never sends (polling rate, Surmount's
  colour).
- [OpenEVision](https://github.com/iefedev/OpenEVision) (GPL-2.0-only, commit 1cca304, 3 November 2026), a Windows app
  for **`320f:505b`**, tried on a full-size ISO keyboard with 126 LEDs. It uses OpenRGB's command set and says what it
  checked on that keyboard (`docs/PROTOCOL.md`): the reads below answer, the layout of the configuration memory, the
  key table, and which regions it never writes. How it reads and writes the colours per key and the key table, what it
  lets a key be set to, and which key each LED is on its keyboard, are in its `app/Device` folder
  (`KeyboardService.cs`, `HidKeyboard.cs`, `KeyActions.cs`, `DeviceProfile.cs`).

Looked at and **not used**:

- ak820-rs (MIT), phantom-tkl-driver (GPL-3.0) and OpenKey (MIT) take their facts for `320f:505b` from an analysis
  or decompilation of the keyboard makers' own Windows software. PeriHub does not use facts that come from reading
  or decompiling the official software, even when someone else did it.
- DotJazz (MIT) lists `320f:505b` as an Ajazz AK820 whose lighting it has **not** tried (the keyboard is "Direct",
  everything else "not captured"), with effect codes that differ from OpenRGB's, and vendors a layout file from the
  maker's software. Nothing was taken from it.
- No project, and no maker's publication, documents macros or onboard profiles of these keyboards.

The Surmen V400 (issue #80) has no public documentation. `320f:505b` is one id shared by keyboards of several brands
and layouts (the OpenEVision keyboard is a full-size ISO, the AJAZZ AK820 and the Cosmic Byte Phantom TKL report it
too): the layout and the number of LEDs are not the same on all of them, and the DotJazz and ak820-rs projects show
that other firmware on that id uses other usage pages. PeriHub opens only the collection with usage page `ff1c`.

## Transport

- USB interface 1, usage page `ff1c` (usage `92` on the Surmen V400, from its device request), report number `04`.
  The captures of a Redragon K708 Pro on its cable put the requests on interface 2 ([redragon-k708.md](redragon-k708.md)).
  PeriHub picks the collection by its usage page, whatever the interface.
  Output and input reports are 64 bytes **including** the report number: 63 bytes after it.
- A request is sent as an output report, and the keyboard answers with an input report of the same size.
  Every program that has the collection open receives every answer: a request must flush what is waiting first and
  accept only the answer whose command and offset match its own.

| Byte | Request | Answer |
|---|---|---|
| 0 | `04` | `04` |
| 1–2 | checksum: the sum of bytes 3 to 63, 16 bits, low byte first | the same checksum as the request (not one of the answer's own bytes) |
| 3 | command | the command |
| 4 | number of data bytes (at most 56) | number of data bytes |
| 5–6 | offset, low byte first | the offset |
| 7 | `00` | status: `00` is success, any other value is an error |
| 8– | data, zeros after it | data |

`04 01 00 01` and `04 02 00 02` (rest zeros) are complete "begin" and "end" requests: with nothing after the command,
the checksum is the command itself.

## Commands

| Command | Meaning | Source | Kind |
|---|---|---|---|
| `01` | begin a configuration change | OpenRGB V2; OpenEVision | change |
| `02` | end a configuration change | OpenRGB V2; OpenEVision | change |
| `03` | read the capabilities: 7 bytes, `aa 55`, then 3 bytes not described, then the size of the key map (byte 5), then the macro memory in blocks of 128 bytes (byte 6) | OpenRGB V2 only | read |
| `05` | read the configuration memory at an offset | both; OpenEVision on `320f:505b` | read |
| `06` | write the configuration memory at an offset | both; OpenEVision on `320f:505b` | **change, stays in flash** |
| `10` | read the custom (per-key) colours, at an offset, up to 56 bytes a request | OpenEVision on `320f:505b`; named but not used by OpenRGB V1 | read |
| `11` | write the custom colours at an offset: 54 bytes a request in OpenRGB V1, up to 56 in OpenEVision | both | change, stays in flash |
| `0a` / `0b` | read / write the custom colours on the V2 controller (512 bytes per colour set, 10 sets) | OpenRGB V2 | read / change |
| `12` / `13` | send live colours (RAM only, dropped after a short idle time, so re-sent every 150 ms) / end live mode | OpenRGB V2; OpenEVision | change, not stored |

A read of more than 56 bytes is several requests, each with the offset moved on by the bytes that came back.

## Where the settings are

There are two layouts of the configuration memory, told apart by the controller, not by anything the keyboard says:

**Layout 1** (OpenRGB's older controller, `320f:505b` checked by OpenEVision, and `320f:5000` and `320f:5064` read on a keyboard, see
"Seen on a keyboard" below): the lighting header is at offset 0,
8 bytes, and covers offsets `00`–`bf` (the rest of that range is not described). The key table follows at `c0`.

**Layout 2** (OpenRGB's newer controller): offset 0 is one byte, the profile in use (0 to 2; OpenRGB treats a larger
value as 0). Each profile has 64 bytes, starting at `01`, `41` and `81`; the lighting header is the first 8 bytes of
the profile, followed by parameters for a logo light and an edge light.

The lighting header (8 bytes, both layouts):

| Byte | Meaning |
|---|---|
| 0 | mode, a number from the list below |
| 1 | brightness, 0 (off) to 4 in OpenRGB and OpenEVision; a Redragon K580 (`320f:5000`) answered 5 (issue #117), which PeriHub reads as 100 % and writes back unchanged when the brightness is not changed |
| 2 | speed, 0 (fastest) to 5 (slowest); 3 is the normal setting |
| 3 | direction, a number: OpenRGB V1 writes its own direction numbers, 0 left and 1 right for the waves and the colour wheel, 2 up and 3 down for the vertical rainbow; OpenEVision writes 0 to 3 ("Direction 1" to "4") and says their meaning depends on the mode and is not documented. A GMMK TKL (`320f:5064`) reads 255 after its own Fn shortcuts set the lighting (see "Seen on a keyboard") |
| 4 | random colour: 0 or 1 when written on layout 1 (OpenRGB V1 and OpenEVision); OpenRGB's V2 writes 255. The GMMK TKL reads 255 with random colour on, set by its own shortcuts |
| 5–7 | colour, R G B (used by the modes that have one) |

Modes: 1 wave (short), 2 wave (long), 3 colour wheel, 4 spectrum cycle, 5 breathing, 6 static, 7 reactive,
8 reactive ripple, 9 reactive line, 10 starlight (fast), 11 blooming, 12 vertical rainbow wave, 13 hurricane,
14 accumulate, 15 starlight (slow), 16 visor, 17 surmount, 18 circular rainbow wave, 20 custom (per-key colours).
A Redragon K708 Pro numbers its modes otherwise, and its brightness goes from 0 to 5 in steps of 20 %: see "Seen on a
keyboard" below.

OpenRGB's older controller offers all of them except 15 and 17; OpenEVision offers all of them on `320f:505b`, 15 and
17 included, and writes them like the others. "Surmount" takes its colour from a separate parameter instead of the RGB
bytes: OpenRGB names it at offset `11` with the values 1 to 4 (red, yellow, green, blue) for the older controller,
but never sends it there (its older controller does not offer Surmount); its newer controller writes 0 to 3 (red,
yellow, green, cyan) at offset `11` of the profile. OpenEVision does not write it. OpenRGB also names offset `0f` the
polling rate (0 to 3: 125, 250, 500, 1000 Hz) and never sends it; OpenEVision found that it does not match the USB
descriptor (see below). Which modes use the colour, the
speed or the direction differs: spectrum cycle, circular rainbow wave and blooming take no colour; visor, static and circular rainbow wave have no speed.

Every OpenRGB mode of both controllers is flagged "saved automatically": a header written with command `06` stays
in the keyboard's memory. OpenEVision confirms it on `320f:505b` ("saved to the keyboard, so they keep running
without the app").

**Key table** (layout 1, offset `c0`, 128 entries of 3 bytes, OpenEVision): `02 02 <usage>` a key (its HID usage;
usage 0 disables the key), `02 01 <bit>` a modifier (its bit in the modifier byte: `01` left Ctrl, `02` left Shift,
`04` left Alt, `08` left Win, `10` to `80` the right ones), `03 <lo> <hi>` a consumer (media) usage, `05 …` the Fn
key. The entries are in the order the keyboard's own live colours use; which entry is which physical key is only
known from the keyboard's factory table (OpenEVision keeps a backup of it, taken the first time it reads the keyboard,
before any write, and names each entry by what it held then), so a key cannot be named from the table alone once it
is changed. Two more copies of the table (at `2c0` and `4c0`) have an unknown purpose. An entry of any other shape is not
described by any source: the test report prints the bytes of those, grouped, to tell what they are.

**A second form of the key table**, described by no source, seen on two `320f:505b` (issues #220 and #341) and a
MageGee MK-AXE `320f:50c4` (issue #643): `20` where
the documented form has `02`, with the modifier bits in the middle byte and the usage in the last (`20 00 29` Esc,
`20 02 00` left Shift), `30 lo hi` for a media usage, `a0 01 00` (`a0 01 01` on the MK-AXE) where the documented table has its Fn entry, `20 00 00`
empty, and the same `d0 a2 NN` entries. That reading comes from the keyboards' own answers only: entry by entry, the
table of #341 is the table of the Glorious GMMK TKL of issue #218 (documented form) with those bytes swapped, except
entry 93 (the Application key `20 00 65`, where the GMMK has `02 02 11`) and entry 104 (mute `30 e2 00`, where the GMMK has
Print Screen); the one of #220 differs in the international keys, which are `20 00 00` there. Whether
`20 <bit> <usage>` with both set is a key with a modifier is not known (no entry has both). PeriHub counts such a table by
kinds in the test report, and never writes it.

How OpenEVision changes the table: one write of 3 bytes per changed entry, command `06` at `c0 + 3 × entry`, all of
them between one begin and one end, in the order of the entries; entries that do not change are not sent. "Writing
an entry remaps that key; remaps are stored in flash and survive unplugging." What it lets an entry be set to: a key
(usages `04` to `65` of the keyboard page, without `31`, which its ISO keyboard has not), one of the eight modifier
bits, one of twelve media usages (`e9` volume up, `ea` volume down, `e2` mute, `cd` play/pause, `b5` next, `b6`
previous, `b7` stop, `183` media player, `192` calculator, `196` browser, `18a` e-mail, `194` my computer), or
disabled (`02 02 00`). The Fn key is never changed ("Fn never reaches the PC … and is not remappable"), and nothing
writes the copies.

**Custom colours** (command `10` to read, `11` to write): 3 bytes per LED, LED `row * 21 + column` (126 LEDs, 378
bytes), the same matrix in OpenRGB's older controller and on the keyboard OpenEVision tried. OpenEVision reads them in
requests of up to 56 bytes from offset 0 (and `0x200` bytes for a backup); a write "shows immediately but takes about
22 ms per packet (flash)". OpenRGB's older controller writes all 378 bytes from offset 0 in seven requests of 54
bytes (18 LEDs each), with no begin and end; OpenEVision writes them in requests of up to 56 bytes between a begin and
an end, and to show them, writes the mode byte (offset 0) with 20 in the same bracket.

Which key each LED is, from OpenRGB's map of the older controller (a full-size ANSI board) and OpenEVision's map of
its full-size ISO `320f:505b`. The two agree; the three positions only one of them has are marked. Columns count
from 0; a column not listed has no key in either map.

| Row (LEDs) | Keys by column |
|---|---|
| 0 (0–20) | 0 Esc, 1–12 F1–F12, 14 Print Screen, 15 Scroll Lock, 16 Pause |
| 1 (21–41) | 0 \`, 1–10 the digits 1 to 0, 11 -, 12 =, 13 Backspace, 14 Insert, 15 Home, 16 Page Up, 17 Num Lock, 18 keypad /, 19 keypad *, 20 keypad - |
| 2 (42–62) | 0 Tab, 1–10 Q to P, 11 [, 12 ], 13 the ANSI backslash (OpenRGB only), 14 Delete, 15 End, 16 Page Down, 17–19 keypad 7 8 9, 20 keypad + |
| 3 (63–83) | 0 Caps Lock, 1–9 A to L, 10 ;, 11 ', 12 the ISO key left of Enter (OpenEVision only), 13 Enter, 17–19 keypad 4 5 6 |
| 4 (84–104) | 0 left Shift, 1 the ISO key right of it (OpenEVision only), 2–11 Z to /, 13 right Shift, 15 Up, 17–19 keypad 1 2 3, 20 keypad Enter |
| 5 (105–125) | 0 left Ctrl, 1 left Win, 2 left Alt, 3 Space, 4 right Alt, 5 Fn, 6 Menu, 8 right Ctrl, 14 Left, 15 Down, 16 Right, 18 keypad 0, 19 keypad . |

These tables are now the shipped map `evision-default` ([../led-maps.md](../led-maps.md)): the user can pick another map for
a keyboard, or edit one, because the same id is shared by boards with other LED orders (issue #218). Maps only name LEDs;
what is written is unchanged.

Neither map has keys a keyboard adds to a full-size board (a K580's five macro keys and its media keys): those LEDs,
if the keyboard has them, are among the positions without a name.

Other facts OpenEVision found on `320f:505b`: offset `0f`, which OpenRGB calls the polling rate, reads 0 although
the USB descriptor says 1 ms (so it is not trusted); the memory from `700` on changes on its own; the firmware
version is the USB device version (`bcdDevice`), not something the HID commands return (for example `0104`).

## What the sources say about danger

- OpenRGB has no warning about these keyboards. It sends no "begin"/"end" with its older controller, and sends every
  lighting write, the colours per key included, straight to the flash (`automatic save`).
- OpenEVision's README warns that it **writes to the keyboard's flash**, that the protocol is undocumented, that "a
  wrong write could leave the keyboard misconfigured or, in the worst case, unusable", and that it uses the keyboard at
  your own risk. It therefore backs up the keyboard's original configuration first and refuses any write outside the
  lighting header, the key table, and the custom colours (and the live colours): it never writes offsets above
  `ff` except the key table, never the table copies, never offset `0f` or `700` and above, and no custom colour past
  the 126 LEDs. Flash writes of colours take about 22 ms per packet.
- Nothing in either source reads or writes the firmware, a bootloader or a factory reset, and PeriHub never sends
  any of them. No command in the table above is one.

## Which keyboards

From OpenRGB's detection lists, interface 1 and usage page `ff1c` for each:

- Older controller (layout 1), vendor `320f`: `5000`, `502a`, `505b`, `5064`, `5078`, `5084`; vendor `0c45` (Sonix, whose
  controller EVision rebranded): `5004`, `5104`, `5204`, `652f`, `7672`, `7698`, `8513`, `8520`. OpenRGB names none of them by
  product. Only `320f:505b` (by OpenEVision), `320f:5000` and `320f:5064` (see below) have been seen answering the reads.
- Newer controller (layout 2): `320f:5041` (OpenRGB's source calls it Bygg CSB-ICL01), `320f:5055` (Ronin Hive Rainy in
  OpenRGB's source; the Linux hardware database names it an X-Bows ergonomic keyboard, and the Wobkey Rainy 75 uses it),
  `320f:50f6` (KeebMonkey WK870, added to OpenRGB on 2026-12-06, commit 5e0ac67) and `3299:0012` (the Endorfy Omnis,
  another maker's id; OpenRGB gives it its own key layout, the same controller and reads). PeriHub only reads them.

Not in OpenRGB's lists: `320f:50c4`, a MageGee MK-AXE wired one-handed keypad; `320f:511b`, a Redragon K708 Pro on its
cable; and `320f:511c`, its 2.4 GHz dongle. They are here because the keyboards themselves answered the reads of layout 2
(see "Seen on a keyboard"). PeriHub shows them as EVision MageGee MK-AXE and Redragon K708 Pro, on its cable and
through its receiver.

## What PeriHub does

- Reads, on every listed id and with no write command in its list (read-only): the lighting header (layout 1 at `00`;
  on the layout 2 ids (`320f:5041`, `5055`, `50c4`, `50f6`, `511b`, `511c` and `3299:0012`) the profile in use at `00` and then the profile's header, after the capabilities read `03`, which
  must answer `aa 55`), and on layout 1 the key table, once, for the test report. A header that is out of range
  (mode not in the list, brightness over 5, speed over 5) makes the page read-only with the reason. Where PeriHub
  does not change the speed, it shows it as the number read.
- On a Redragon K708 Pro (`320f:511b`, `320f:511c`), from [redragon-k708.md](redragon-k708.md): the mode names are its
  app's, for the six numbers that were captured (`01` Normal, `02` Breath, `03` Spectrum, `05` Rain, `0a` Corrugated,
  `13` Custom). Any other number is shown with no name and is not taken for a wrong answer. Brightness 5 is 100 % (2
  is 40 %), and a lower speed number is faster.
- On `320f:505b`, `320f:5000` and `320f:5064` only, at every reading: the header, the key table (seven reads from `c0`) and the
  colours per key (seven reads of command `10` from 0, 378 bytes). A keyboard that does not answer the colours, or
  refuses them, is not asked for them again while it stays connected, and the page says why.
- On those three ids, as an **experimental** feature, PeriHub changes:
  - the **lighting**: mode, brightness, colour, speed, and the direction (0 to 3) and random colour flag (0 or 1) when
    they read in those ranges or as 255, the value the GMMK TKL's own shortcuts leave there (otherwise they are written
    back as read). 255 is offered only when it was read, as "as the keyboard set it", and the undo may write it back;
    no other value is sent. Every mode of the older controller's list;
    Custom (20) once the colours per key were read; Starlight (slow) and Surmount only on `320f:505b`, where
    OpenEVision sets them. All 8 bytes of the header go to offset 0;
  - the **colours per key**, LED by LED or all at once: only the 54-byte packets that hold a changed LED, at offsets
    0, 54 … 324, so no LED is split over two requests and nothing is written past the 126th LED;
  - the **key table**: an entry that holds a key, a modifier or a media usage can be set to any of what OpenEVision
    offers, plus the ANSI backslash (`31`), F13 to F24 (`68` to `73`: standard keyboard-page usages, encoded `02 02 NN` like the others; OpenEVision does not offer them, PeriHub's own choice) and the international keys (`87` to `8b`, `90`, `91`) that the K580's
    own table holds: one write of 3 bytes at the entry's offset per changed entry. Each entry is named by what it
    held the first time PeriHub read the keyboard, before any change: PeriHub keeps that table in the keyboard's
    backup folder (`first-reading.bin`). The Fn entries, the entries no source describes (`02 00 00`, `d0 a2 NN` on
    the K580) and the copies at `2c0` and `4c0` are never written. If the table read later does not fit the one
    kept (an entry that is not a key, a modifier or a media usage has other bytes than then, as on another keyboard
    with the same id), remapping is not offered and the page says which entry differs.

  The colours go first, then the key entries, then the header, so that a keyboard switched to Custom shows its new
  colours; all of it between one begin and one end, and the end is sent also after a refused write. The command list
  holds only these writes: 8 bytes at offset 0, 3 bytes at each entry's own offset, 54 bytes at each packet's own
  offset. Every change stays in the keyboard's flash, so it goes through PeriHub's No warranty box, a backup of the
  settings (header, colours, table), the whole reading again after the change (a change that does not read back is
  undone at once) and the 15-second undo. Modes that are not offered are shown when the keyboard is in them and can
  be put back.
- The test report lists the changes sent with the keyboard's answer to each, and the entries that differ from the
  table PeriHub first read.
- Never sent: the live colours (`12`/`13`, RAM only: the colours per key are written as they are kept, with no
  preview), offsets `0f` and `11`, any other offset, and anything on the other ids.

## Seen on a keyboard

Two `320f:505b` that do not answer as the keyboard OpenEVision tried, on Windows (issue #220, PeriHub 0.10.0; issue #341,
PeriHub 0.14.1; read only, the answers are in `crates/perihub-core/tests/fixtures/transcripts/evision-505b-341.json`).
Both have the key table in the second form (see above), and the colours per key (command `10` at 0) come back with status
`ff`. Their lighting header at 0 is `00 03 02 02 00 00 80 00` (#220) and `00 01 04 00 00 01 ff 72` (#341). Read as layout 1
that is mode **0**, which no source names (both of OpenRGB's controllers and OpenEVision number the modes from 1), then
brightness, speed, direction, random colour and the colour (#341: brightness 1, speed 4, #01ff72). Read as layout 2 (a
profile number at 0, then the profile's header, as OpenRGB's newer controller has it) the same bytes are profile 0, then
mode 3 (colour wheel) and mode 1 (wave, short): OpenRGB issue #6128 captured that arrangement on another `505b`. Which of the
two it is has not been answered by any keyboard yet: PeriHub now sends, once, the capabilities read (`03`) that
OpenRGB's newer controller uses, and when it answers `aa 55` also the profile in use and its header, and lists every
answer in the test report. Until then these keyboards are only read.

A wired MageGee MK-AXE, `320f:50c4` (35 physical keys including G1 to G6 macro keys), on Windows (issue #643, read only,
`crates/perihub-core/tests/fixtures/transcripts/evision-magegee-mk-axe-643.json`). Two initial reports with the test
build of issue #632 (`test/evision-magegee-mk-axe-632`, commit `280296b`, PeriHub 0.20.0) read offset `00` as layout 1
(`00 04 04 02 00 00 00 00`, then `00 10 04 02 00 00 00 00`), giving mode **0** and brightness **4** then **16**. Two
follow-up reports on PeriHub 0.21.0 (2027-01-01) ran the one-time capabilities read (`03`) and confirmed layout 2, each
with status `00`:

- capabilities (`03`, 7 bytes): `aa 55 00 00 06 aa 18` (170 key slots, `0x18 * 0x80 = 3072` bytes of macro memory);
- profile in use (`05`, 1 byte at `00`): `00` (Profile 1);
- lighting of profile 1 (`05`, 8 bytes at `01`): `10 04 02 00 00 00 00 00` (mode 16 Visor, brightness 4 = 100 %,
  speed 2, direction 0, random colour off, `#000000`).

Across all four reports, byte 1 at offset `00` changed `04 -> 10 -> 06 -> 08`, matching layout 2 (profile `00`, mode
`04`/`10`/`06`/`08`, brightness `04` = 100 %, speed `02`). The tester confirmed both the model name and the 100 %
brightness in both 0.21.0 reports. PeriHub now reads `320f:50c4` as layout 2 (`PROFILED`), strictly read-only, with no
layout 2 writes enabled.

Its 128-entry key table at `c0` is in the second form (`20 …`) and identical across all four reports in issue #643:

- 29 keys (`20 00 <usage>`): digits `1` to `5`, `9`, `0`; letters `A` to `G`, `M`, `Q` to `T`, `V`, `W`, `X`, `Z`;
  `Esc`, `Tab`, `Caps Lock`, `Space`, ANSI `\` (`31`) and ISO `\` (`64`).
- 3 modifiers (`20 <bit> 00`): left Ctrl (entry 85, bit `01`), left Shift (entry 110, bit `02`), left Alt (entry 19,
  bit `04`).
- 1 Fn entry: `a0 01 01` (entry 79; #341 had `a0 01 00`).
- 6 entries `d0 a2 01` to `d0 a2 06` (entries 43, 37, 31, 73, 60, 36; scattered across positions within the 8-entry
  groups rather than aligned to the end of each group as on the GMMK TKL and #341). The reporter notes they may be G1
  to G6, which is not confirmed (the GMMK TKL and #341 have `d0 a2 01` to `d0 a2 08` with no macro keys).
- 2 trailing `00 00 00` entries (entries 126 and 127) and 87 empty `20 00 00` entries.

That is 39 non-empty entries (`29 + 3 + 1 + 6`) for a 35-key keypad; entries such as `9`, `0`, `M`, ANSI `\` and ISO
`\` may be unused matrix slots in a shared firmware table, though PeriHub does not assume which physical key maps to
which entry. PeriHub also draws it as 100 % from the model name because it has no one-handed/keypad form factor yet
and read-only EVision devices provide no key usages to size detection.

A Redragon K708 Pro through its 2.4 GHz dongle, `320f:511c`, on Windows (issues #423, #424, #427 and #429, all from one
tester, with their own fork of PeriHub; read only, the answers are in
`crates/perihub-core/tests/fixtures/transcripts/evision-511c-k708-pro.json`). It has the vendor collection described above
(usage page `ff1c`, usage `92`, report `04`) and answers the three reads of layout 2, each with status `00`:

- capabilities (`03`): `aa 55 00 00 03 80 18`, so a key map of 128 and 24 blocks (3072 bytes) of macro memory, as OpenRGB
  names those bytes;
- the profile in use (`05`, 1 byte at `00`): 0;
- its header (`05`, 8 bytes at `01`): `0a 05 03 00 01 ff ff ff`, that is mode 10 (Corrugated on this keyboard),
  brightness 5, speed 3, direction 0, random colour 1, colour #ffffff. The tester confirmed the brightness PeriHub shows
  for it, 100 %; the other values were not asked about. Later (issue #456, PeriHub 0.18.0, on the cable) the tester set
  Corrugated, brightness at its maximum, speed 3 and multicolour in Redragon's software, and the read matched.

The second reading in #424 has no such answers. An input report `04 0a 00 ff 07` was already waiting: the checksum and
the size of a capabilities read, with `ff` where the command should be. The capabilities read sent after it got
nothing. The "mode 254" in that report is not from the keyboard: it is a number the tester's fork uses for "the
lighting could not be read". The same report came back to the same tester through the dongle while the keyboard was on
its cable (issue #456), and it is all the receiver answered in the captures of [redragon-k708.md](redragon-k708.md),
made with the keyboard on its cable. So `ff` seems to say that the receiver does not reach the keyboard; whether it is
also sent when the keyboard is asleep or off is not known. PeriHub does not take it for the keyboard's answer: on
`320f:511c`, when the capabilities read gets nothing else and this report came, or was waiting, the page says that the
receiver answered and the keyboard did not, possibly because it is on its cable. No lighting is shown until a read is
answered.

The same keyboard on its cable, `320f:511b` (issue #456, same tester and fork, on Windows, read only,
`crates/perihub-core/tests/fixtures/transcripts/evision-511b-k708-pro.json`): the same collection, and the same three
requests with byte for byte the same answers. The report does not name the interface; the captures of
[redragon-k708.md](redragon-k708.md) put the app's requests on interface 2, and PeriHub finds the collection by its
usage page, `ff1c`. The interface of the dongle's collection is not known.

The owner says (issue #429) that it is an 81-key 75% board with a knob and a small screen, ANSI. PeriHub draws it as
75% from its name; the shape (ANSI, ISO) is not something PeriHub reads from this keyboard, so it follows the
system's layout until the user picks one.

What the maker's app does with this keyboard on its cable, the writes included, is in
[redragon-k708.md](redragon-k708.md), from a contributor's USB captures: the 49-byte lighting and settings table (`05`,
`06`; the header above is its bytes 1 to 8), the key table (`07`, `09`), the colours per key (`0b`), a macro (`15`),
the battery (`1a`), the key-to-LED table (`1b`) and the screen image (`23`, `21`). PeriHub sends this keyboard only the
reads of `03` and `05` listed above. Still not known: the numbers of the other 16 modes, whether the byte at offset 0 is the profile in use
(it stayed 0 after the app switched to its second profile), and whether the dongle relays anything to the keyboard or
answers a write.

[Redragon-K708-signalrgb-plugin](https://github.com/Hamza-ELAKLY/Redragon-K708-signalrgb-plugin) (commit bc0ce62) drives
the colours per key of this keyboard. Its author found which LED is under each key by lighting them on a K708AK, but
its colour protocol is, in its own words, the one of SignalRGB's built-in EVision plugin, unchanged, and its MIT licence leaves
that part out. Where SignalRGB has it from is not stated, so nothing from the plugin is used here.

A Redragon K580 RGB, `320f:5000`, on Windows with PeriHub 0.9.7 (issue #117, read only): it answers the reads as
documented. Header `14 04 00 00 00 …`: mode 20 (custom, per key), brightness 4, colour 0 (so the page shows #000000).
The key table is 128 entries read in seven requests from `c0` (the answers are in
`crates/perihub-core/tests/fixtures/transcripts/evision-k580.json`). Entries seen, by shape:

- 94 keys (`02 02 <usage>`), 7 modifiers (`02 01 <bit>`), 3 media (`03 <lo> <hi>`: b6, cd, b5), 3 Fn (`05 02 02`,
  `05 1b 00`, `05 1d 00`: the Fn key is not always `05 00 00`).
- 16 entries `02 00 00`, one at the end of every group of 8 entries, and 5 entries `d0 a2 01` to `d0 a2 05`, the
  seventh of five consecutive groups. **No source documents either shape.** They are only an observation: the first
  looks like an empty position at the end of each group, the second like five numbered entries, and the K580 has five macro keys, but nobody has checked this, so PeriHub does not name them.
- The firmware version is not in the answers; OpenEVision says it is the USB device version (`bcdDevice`), which is
  not a command, so PeriHub does not read it from the keyboard.

A second `320f:5000` keyboard (model name not stated in the report), on Windows with PeriHub 0.18.1 (issue #520,
`crates/perihub-core/tests/fixtures/transcripts/evision-rgb-keyboard-320f-5000.json`): it answered the lighting header,
the key table and all 126 LEDs of the colours per key (command `10`). Header `0a 05 00 ff 00 80 00 ff`: mode 10
(Starlight fast), brightness 5 (100 %), speed 0 (fastest), direction 255 (as the keyboard set it), random colour 0
(off), colour `#8000ff`. Its 128-entry key table matches the GMMK TKL (`320f:5064`, issue #218) byte for byte except
entry 93, which is `02 02 65` (Application) instead of `02 02 11` (106 keys, 7 modifiers, 4 media, 1 Fn, 2× `02 00 00`,
and `d0 a2 01` to `d0 a2 08`). The tester confirmed the name and brightness (100 %), and the brightness save test
(100 % to 75 %, session lighting header write) passed `write_roundtrip`, `restored` and `undo_restored`.

A Glorious GMMK TKL (GMMK-TKL-RGB), `320f:5064`, on Windows with PeriHub 0.11.0 and 0.11.1 (issue #218): it answers
the reads as documented (lighting header, key table, and all 126 LEDs of the colours per key via command `10`), and
with 0.11.1 the tester confirmed that writing the lighting header, colours per key and key remaps all answer `status 00`,
take effect on the keyboard and survive unplugging. In Vertical rainbow (mode 12), the keyboard uses `0` for down and
any value `> 0` (including `255` from its own shortcuts) for up, so PeriHub labels direction values neutrally (`0` to
`3`, plus `255` when read). Earlier 0.11.0 headers seen:
`0b 00 03 ff ff …` (blooming, brightness 0), `04 03 03 ff ff …` (spectrum cycle, brightness 3, random colour on),
`04 02 03 ff 00 00 ff ff` (spectrum cycle, brightness 2, random colour off, colour #00ffff), `04 00 03 00 ff`. So on
this keyboard the direction and the random colour byte read **255** after the keyboard's own shortcuts set them,
which no source writes on layout 1 (OpenRGB's newer controller writes 255 as the random colour). The key table, read
from `c0` in seven requests (`crates/perihub-core/tests/fixtures/transcripts/evision-gmmk-tkl.json`): 106 keys, 7
modifiers, 4 media, 1 Fn, 2 entries `02 00 00` and eight `d0 a2 01` to `d0 a2 08` (no source names them; the GMMK TKL
has no macro keys). A tester's map of its LEDs (issue #218, `crates/perihub-core/data/led-maps/evision-gmmk-tkl-rgb.json`) shows that the colours per key also run down the columns of the keyboard (Esc is LED 2, the digit row follows it). The tester also reports that remapping media keys does not work on this keyboard ("the remap of media keys doesn't work"). Why is not known, and no source says; PeriHub keeps offering the change and says so on the page. Its entries come in groups of 8 by column of the keyboard (Esc, `, Tab, Caps Lock, left Shift,
left Ctrl, then a numpad key and one `d0 a2 NN`), which is not the order of the colours per key (`row * 21 +
column`): the table does not say which LED is which key. The colours per key were not asked on a read-only id, so it
is not known yet whether this keyboard answers command `10`; PeriHub offers Custom only once it does, with the names
of the full-size maps (OpenRGB uses its one full-size map for every id of the older controller, `5064` included).

Why `320f:5000` and `320f:5064` may be changed: OpenRGB's older controller lists them next to `505b` and sends all
three the same writes (the header and the colours per key), and these keyboards answered as the documented layout 1,
their key tables in the documented forms. The other ids of OpenRGB's older controller are listed the same way, but no
report has shown one yet, so those stay read only.

## Left out: waiting for captures

What the official software changes and no source documents, so PeriHub does not invent it (captures of the official
software from a tester's keyboard, see `docs/captures.md`):

- **Macros and the macro keys** (the K580's G1 to G5): no source describes the macro memory (only its size is in the
  newer controller's capabilities read) nor what the `d0 a2 01` to `d0 a2 05` entries of the K580's key table do.
- **Onboard profiles** on layout 1: no source.
- **Fn layers** (what a key does with Fn held): no source; the Fn entries themselves are never written.
- **Polling rate** (offset `0f`): OpenRGB names its values but never sends it, and OpenEVision found that it reads 0
  while the keyboard polls at 1 ms.
- **Surmount's colour** (offset `11`): no source writes it on layout 1, and the two controllers give it other values.
- **Which LED is which key on the K580** and on the other keyboards with these ids: the colours per key are changed by
  position, with the names of OpenRGB's and OpenEVision's maps, which are not checked on them.
- The entries no source describes (`02 00 00` at the end of each group of 8, `d0 a2 NN`) and the table copies.
- Anything the Surmen or Redragon software offers beyond this, and every change on the other ids, which wait for a
  test report each.

## Linux

A Redragon K708 Pro on its cable has the collection on interface 2; what else that interface carries has not been looked
at, so it stays closed like the others. On the Surmen V400, interface 1 holds, besides the vendor collection, a keyboard (`0001/0006`), a mouse (`0001/0002`), a system-control
(`0001/0080`) and a consumer-control (`000c/0001`) collection, as its device request shows. On Linux there
is one hidraw node per **interface**, not per collection, so opening the node for the vendor collection also gives
access to what is typed. A udev rule that opened it would let any program running as the user read the typing, so, as
for most Razer keyboards, **the udev rule does not open these keyboards, and PeriHub does not open them on Linux**.
**Send a report** lists them with their interfaces. On Windows the system keeps typed keys from programs and the
vendor collection has a path of its own.
