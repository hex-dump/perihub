# Corsair legacy protocol, mice (SCIMITAR RGB, HARPOON RGB): what PeriHub relies on

This page describes, in our own words, how the Corsair **SCIMITAR RGB** (`1b1c:1b1e`), **HARPOON RGB** (`1b1c:1b3c`)
and **SCIMITAR PRO RGB** (`1b1c:1b3e`) talk, as far as PeriHub uses them. It goes with [corsair-legacy.md](corsair-legacy.md),
which has the common part (packet size, the `07`/`0e` commands, the identification) for the K55 RGB. PeriHub's code
(`crates/perihub-core/src/peripheral/corsair_legacy_mouse.rs`) is written from these two pages only. No code from other
projects was copied or translated.

Sources (read only, for the protocol facts; none of them was run):

- **A USB recording of iCUE** on Windows, published by a tester in the device request
  [#298](https://github.com/hex-dump/perihub/issues/298), of a SCIMITAR RGB with release number `0x0304` (USBPcap, made by
  PeriHub's own recorder). It is the only source that shows this firmware: what is marked **(recording)** below is in it.
- **Device request [#412](https://github.com/hex-dump/perihub/issues/412)** (Windows x86_64, PeriHub 0.16.0): a Corsair
  HARPOON RGB (`1b1c:1b3c`, USB product string `Corsair Gaming HARPOON RGB Mouse`, release number `0x0308`) with the exact
  same HID interfaces and collections as the SCIMITAR RGB below.
- **Device request [#601](https://github.com/hex-dump/perihub/issues/601)** (Windows x86_64, PeriHub 0.19.0): a Corsair
  Gaming SCIMITAR PRO RGB Mouse (`1b1c:1b3e`, release number `0x0314`), with its HID report descriptors and the start
  of a USBPcap recording of iCUE (truncated at +2.070 s).
- [corsair-protocol](https://github.com/ckb-next/corsair-protocol) by the ckb-next project (CC BY-SA 4.0, a protocol
  description, not code): the commands and fields, and a sniff of a `1b1e` with firmware 2.04. Facts only; nothing of its
  text is reproduced here. Marked **(notes)**. Also [ckb-next](https://github.com/ckb-next/ckb-next) (GPL-2.0-only,
  `usb.h`, facts only, no code copied): lists `0x1b3c` (`P_HARPOON`) as a legacy (non-Bragi) Corsair mouse and
  `0x1b3e` (`P_SCIMITAR_PRO`) as a legacy Corsair mouse using file-based hardware profile saving (`USES_FILE_HWSAVE`).
- [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL-2.0-or-later), its Corsair peripheral driver
  (`CorsairPeripheralControllerDetect.cpp`, facts only, no code copied): detects both the SCIMITAR RGB (`1b1c:1b1e`) and
  the HARPOON RGB (`1b1c:1b3c`) on interface 1, usage page `0xFFC2`, with the same legacy Corsair peripheral controller,
  and documents the lighting switch for mice; also tracks the SCIMITAR PRO RGB (`1b1c:1b3e`), where issue #580 reports
  the 12 side buttons becoming unresponsive after interaction until reconnected. Marked **(OpenRGB)**.

The first test report of the SCIMITAR RGB ([#318](https://github.com/hex-dump/perihub/issues/318), PeriHub 0.14.0, Windows,
firmware 3.04) read as documented (identification, firmware, polling, the answers of the six settings at the same offsets
as the recording); what it does and does not settle is in the section "What #318 showed" below. No USB recording of iCUE
exists for the HARPOON RGB (`1b1c:1b3c`) yet, so PeriHub keeps it strictly **read-only**.

## The mouse's interfaces

From the requests (#298 for SCIMITAR RGB firmware 3.04, #412 for HARPOON RGB release `0x0308`), both mice have the exact
same two HID interfaces and collections:

| Interface | Collections | What it is |
|---|---|---|
| 0 | mouse (`0001/0002`, report 1, 10 bytes in), vendor `ffc1/0002` (report 3, 64 bytes in), vendor `ffc2/0003` (report `0e`, 64 bytes in) | the pointer, Corsair's own events, **the answers** |
| 1 | vendor `ffc2/0004`: no report id, 64 bytes in, 64 out, 64 feature | **the requests** |

**(recording)** iCUE sends every request as a 64-byte output report on interface 1 (endpoint 02) and the answer comes
back as an input report of report id `0e` on interface **0** (endpoint 81), 64 bytes with the id: the first byte is the
echo of the request's. Nothing ever came on interface 1's own input endpoint (82). iCUE first tries the same request as
a feature report (SET_REPORT then GET_REPORT on interface 1) and the mouse refuses it, twice; it then uses the output
report. Firmware 2.04 (**notes**) has three interfaces, and the sniff does not say which one answered: PeriHub reads
the answers on both interface 0's collection and interface 1, whichever has the echo.

OpenRGB opens interface 1 only (usage page `ffc2`) and reads there: on this firmware it would not see an answer.

PeriHub opens **interface 1** for the requests and the `ffc2/0003` collection of **interface 0** for the answers (on
Windows each is a path of its own; on Linux interface 0 is one hidraw node with the mouse's movements, which PeriHub only
reads from after a request, skipping every report that is not the answer). Neither carries anything typed. On Linux the
udev rule opens the whole mouse for it.

## Packets

- Every packet is **64 bytes**, zero-padded; reports have no id on the way out (hidapi: a `00` byte first).
- `07` writes and gets no answer **(recording, notes)**; `0e` reads and echoes the first four bytes of the request **(notes: "the
  first four bytes of the command are echoed")**, which is what PeriHub waits for. Reports of the mouse that are not that
  echo (report 1, the `03` events of the DPI buttons) are skipped.

### Identification (`0e 01`)

The same layout as the keyboard's (corsair-legacy.md), with the mouse's own kind and zone bytes. In the **recording**:

| Bytes | Meaning |
|---|---|
| 8, 9 | firmware, little endian: `04 03` is **3.04**, which is also the USB release number `0x0304` |
| 10, 11 | bootloader (`02 00`, version 2) |
| 12, 13 | vendor, little endian (`1c 1b`) |
| 14, 15 | product, little endian (`1e 1b` for SCIMITAR RGB `1b1e`, `3c 1b` for HARPOON RGB `1b3c`; the recording settles the byte order that the K55's page leaves open) |
| 16 | polling interval in milliseconds (1) |
| 20 | kind: `c1`, a mouse |
| 24 | `5e`: **(notes)** call such a byte a bitmask of the lighting zones; PeriHub shows the answer's first bytes in the test report and does not use it (it does not match the five zones iCUE sends) |

PeriHub keeps the page read-only, with the reason, if the vendor is not Corsair (`1b1c`), the product does not match the
opened model (`1b1e` for SCIMITAR RGB, `1b3c` for HARPOON RGB), or the kind is not a mouse (`c1`).

### The six DPI settings (`0e 13 dN 01`, N from 0 to 5)

**(recording, notes)** The answer repeats `0e 13 dN 01` and goes on:

| Bytes | Meaning |
|---|---|
| 4 | `00` in every answer of the recording (PeriHub leaves the page read-only if it reads another value: it would write over it) |
| 5, 6 | DPI on the X axis, little endian |
| 7, 8 | DPI on the Y axis |
| 9, 10, 11 | the colour of the DPI light: red, green, blue |

The last byte of the request, `01`, is what the sources call the mode: **(notes)** a read takes `00` or `01`; iCUE reads `01` in the
recording, and writes both: `00` first (the profile iCUE keeps in the computer: 800, 1500, 3000, 6000, 9000 DPI and 400 for `d0`),
then `01` with the values it had just read, which is the mouse's own profile. PeriHub reads and writes `01` only.

In the recording the mouse's own profile reads: `d1` 400 DPI (red), `d2` 800 (white), `d3` 1500 (green), `d4` 3000 (yellow), `d5` 6000
(cyan), `d0` 800 (red). PeriHub shows `d1` to `d5` as the five DPI levels and `d0` as "Sniper DPI". The written sources do not say what `d0` is for;
the tester of #318 and #320 showed it is the sniper button's setting. With iCUE's Device Memory Mode on, iCUE lists the sniper at
100 DPI with a dark light while PeriHub read `d0` as 100 DPI, light `00 00 02` (#318); after the tester set the mouse's own profile
to iCUE's values, `d0` read 400 DPI with light `#008080`, which is iCUE's sniper (400, teal) in the screenshots of #318 (#320).

### The stage in use and the stages that are on (`0e 13 02 01`, `0e 13 05 01`)

The answer holds one byte, at position 4 (the bytes after it are left over from the previous answer and mean nothing).

- `02`: the stage in use, **(recording)** 3 in the mouse's own profile. Both the recording's profile (stage 2 in the
  computer's, 1500 DPI, the DPI the step began with) and the mouse's (stage 3, 1500 DPI) fit the number being the
  `dN` of the stage, from 1. PeriHub shows it as the stage in use.
- `05`: **(notes)** a mask with one bit per DPI setting, bit N for `dN`; **(recording)** `0f` in the mouse's own profile (settings 0 to 3) and
  `3f` in iCUE's (all six). PeriHub shows which settings are on and does not change it.

### Writing a stage (`07 13 dN 01 00 xl xh yl yh r g b`)

**(recording)** The same bytes as the read's answer, from byte 3: the mode, `00`, the two DPI and the colour. PeriHub sends it
for stages 1 to 5 only, with the same DPI on both axes (and keeps the colour it just read), and never when the mouse
reports different X and Y. The mouse keeps it in its own profile, as far as the recording goes (the values iCUE wrote
there are the ones it had read). The task reads the mouse again afterwards, and a change that does not read back is undone.

### Lighting

1. `07 05 02 00 01`: lighting to software. **(notes, OpenRGB)** the last byte is 1 on mice (3 on keyboards), and the packet
   turns all the lights off. The recording has no such packet before the colours: iCUE sent only the colours (and the
   special-function switch, below).
2. `07 22 05 01` and then, for each of **five zones**, the zone's number (1 to 5) and red, green, blue: 20 bytes
   from byte 4. **(recording)** iCUE sends one such packet about every 40 ms while it animates, and the numbers are 1
   to 5. **(notes)** `07 22 ZZ 01` with `ZZ` the number of zones and `NN RR GG BB` for each. OpenRGB writes the packet with `00` in
   byte 3 and the zones numbered from 0, which the recording does not show: PeriHub follows the recording.
   Which of the five lights is which is not documented: PeriHub calls them zone 1 to zone 5.
3. Nothing reads the colours back. Giving the mouse its own lighting back: `07 05 01` (**notes**: "I can't get anything from it"),
   and unplugging it does it for certain.

## What PeriHub sends

- **SCIMITAR RGB (`1b1c:1b1e`)**: the list `COMMANDS` of the module is everything the driver may send, and the connection
  refuses any other packet: the identification, the reads above, the writes of stages 1 to 5, the two lighting switches
  and the zone colours. Changes go through the same task as every experimental change: the No warranty box, a backup, the
  read-back and the 15-second undo.
- **HARPOON RGB (`1b1c:1b3c`), read-only**: no iCUE USB capture exists for `1b1c:1b3c` yet, so the driver uses
  `READ_ONLY_COMMANDS` (only the nine `0e` reads: `0e 01`, `0e 13 02 01`, `0e 13 05 01`, `0e 13 d0..d5 01`), exposes no
  writable DPI limits and no blind lighting settings, calls `io.forbid_changes()`, and refuses every `07` write command.
- **SCIMITAR PRO RGB (`1b1c:1b3e`), read-only (identification only)**: see the section below. Uses `IDENT_ONLY_COMMANDS`
  (`0e 01` only), opens interface 1 only, calls `io.forbid_changes()`, and refuses every DPI read and every `07` write.

## SCIMITAR PRO RGB (`1b1c:1b3e`), read-only (identification only)

From device request [#601](https://github.com/hex-dump/perihub/issues/601) (Windows x86_64, PeriHub 0.19.0, release
number `0x0314`), the mouse exposes two HID interfaces:

| Interface | Collections | What it is |
|---|---|---|
| 0 | mouse (`0001/0002`, report `01`, 10 bytes in), **keyboard (`0001/0006`, report `10`, 21 bytes in)**, consumer (`000c/0001`, report `02`, 5 bytes in), vendor `ffc1/0002` (report `03`, 64 bytes in), vendor `ffc2/0003` (report `0e`, 64 bytes in) | pointer, keyboard events from mapped buttons, media, vendor events |
| 1 | vendor `ffc2/0004`: no report id, 64 bytes in, 64 out, 64 feature | **control interface** |

Because interface 0 carries a keyboard collection (`0001/0006`, report `10`), **PeriHub never opens interface 0** for
`1b1c:1b3e` (neither on Linux nor on Windows). On Linux the udev rule opens only interface 1 (`ENV{ID_USB_INTERFACE_NUM}=="01"`).

What the USBPcap recording in [#601](https://github.com/hex-dump/perihub/issues/601) observed before it was truncated at
+2.070 s:

- `SET_REPORT feature id 00 if1`: `0e 01` (zero-padded to 64 bytes) followed by `GET_REPORT feature id 00 if1` returning
  `0e 01 00 00 01 01 00 01 14 03 01 01 1c 1b 3e 1b 01 01 01 30 c1 ff 40 01 46 00 01 01 00 00 00 00 00 00 00 00 01 00 00 02 00 00 00 01 00 01 aa 00 6c dc 02`
  plus 13 zero bytes:
  - Bytes 8, 9 (`14 03`): firmware `3.14` (matches `bcdDevice` `0x0314`).
  - Bytes 10, 11 (`01 01`): bootloader `1.01`.
  - Bytes 12, 13 (`1c 1b`): vendor `1b1c` (Corsair).
  - Bytes 14, 15 (`3e 1b`): product `1b3e` (`SCIMITAR PRO RGB`).
  - Byte 16 (`01`): polling interval 1 ms (1000 Hz).
  - Byte 20 (`c1`): kind mouse.
  - Byte 24 (`46`): not parsed by PeriHub.
- `SET_REPORT feature id 00 if1`: `0e 00` followed by `GET_REPORT feature id 00 if1` returning `0e 00 00 00 02` (not used).
- On output endpoint `ep02` of interface 1: `07 04 02` (special-function switch), `07 22 05 01` with five zone slots
  numbered 1 to 5, `07 40 11 00 ...` (mouse button input table), and `0e 17 04` (truncated right here).

PeriHub sends `0e 01` as a feature report first on interface 1 (falling back to an output report on interface 1 if
refused or timed out), shows firmware, bootloader, polling rate and raw identification bytes, and leaves DPI, lighting,
polling changes and profile saving out until a complete untruncated capture confirms them:

- The recording in #601 is truncated right after `0e 17 04` and does not include any `0e 13` or `07 13` DPI packets.
- ckb-next classifies `0x1b3e` (`P_SCIMITAR_PRO`) as `USES_FILE_HWSAVE` (Corsair's published specs list 3 onboard
  profiles, a PMW3367 16,000 DPI sensor, 4-zone RGB and 1000/500/250/125 Hz polling), unlike the single-profile
  SCIMITAR RGB.
- OpenRGB issue #580 reports the 12 side buttons becoming unresponsive after interaction until the mouse is reconnected
  or cycled with iCUE, and the #601 capture shows iCUE sending a mouse-specific `07 40 11` button input table after
  `07 04 02`.

In the Windows test report [#653](https://github.com/hex-dump/perihub/issues/653) (PeriHub 0.21.0, Windows x86_64),
interface 1 exposed the same `ffc2/0004` descriptor as #601, `SET_REPORT feature` `00 0e 01` (65 bytes) succeeded,
`GET_REPORT feature` failed with a Windows HID error (not recorded in the transcript because failed `get_feature` calls
are omitted, and hidden in 0.21.0 because `info.raw` is suppressed when a transcript is present), and the fallback
`write` `00 0e 01` on interface 1 received no interrupt reply. PeriHub now surfaces the feature-report `hidapi` error
in `Reading::details` (`Feature report error`) whenever the fallback also times out.

## What #318 showed

A tester's mouse (firmware 3.04, iCUE installed) answered PeriHub's mode-`01` reads with the stage in use `01`, the mask `0f`, and DPI
settings `d1`, `d3`, `d5` and `d0` at 100 DPI on both axes with the light `00 00 02`, `d2` at 800 DPI `ff ff ff` and `d4` at 3000 DPI
`ff ff 00`. The same bytes sit at the same places as in the recording of #298 (`00`, X low and high, Y low and high, red, green, blue),
so the parse is right. iCUE showed 800, 800, 3000, 6000 and 9000 for stages 1 to 5 and 400 for the sniper button: the same list the
recording has iCUE write with **mode `00`** (800, 1500, 3000, 6000, 9000, and 400 with a teal light for `d0`), with stage 2 edited to
800. So what iCUE shows is its own profile in the computer, and what PeriHub reads is the mouse's own memory, which the tester's
mouse holds differently. What is **not** known: why the mouse's own memory has 100 DPI in four settings (`d2` and `d4` equal the values
the recording's mouse had), whether a mode-`00` read would return iCUE's values (the notes say a read takes `00` or `01`; no capture
shows one), and which of the two the mouse uses while iCUE runs. PeriHub says on the page that its rows are the mouse's own memory.

The same report's save test wrote and restored the DPI of stage 1 (read back both times), then the undo step stopped with no answer
to a read before the third write (the write log shows two writes). PeriHub now asks a read that got no answer once more.

## Left out, and why

- **The special-function switch** (`07 04 02`, sent first by iCUE): **(notes)** on mice it makes the DPI and sniper buttons send
  events instead of acting. PeriHub never sends it, so the buttons keep working; the mouse's lighting needs no such switch
  in OpenRGB's sequence.
- **The key input table** (`07 40 11 …`, sent by iCUE): it changes what the buttons send.
- **The mode-00 DPI settings, the stage in use and the mask** (`07 13 …` with mode 00, `07 13 02`, `07 13 05`): the recording shows iCUE
  writing them but the cut-off recording never shows what it sends when a DPI button is pressed, and nothing documents
  them as safe on a mouse that keeps them.
- **DPI setting 0**: nobody says what it is for.
- **Lift-off distance** (`0e 13 03 01`: **notes**, five levels, read only in the notes), **button remapping**, the **polling rate**
  and the **hardware zone colours** (`0e 13 1X 01`, `07 13 1X 01`: notes): no capture of this mouse shows them, and the notes do not
  say how to change the first two.
- **Resets, firmware update** (`07 02`, `07 0c`, `07 0d`): never sent.

## Cautions for the first tester

- Close iCUE (and ckb-next, OpenRGB) first: two programs talking to the same mouse get in each other's way.
- iCUE's own profile is the mouse's own profile too: after PeriHub changes a stage, iCUE will write its own back when it starts.
- If the lights do not come back after "The mouse itself", unplug the mouse and plug it in again, and tell us in the test report.
