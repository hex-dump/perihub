# MCHOSE mice behind the receiver 3837:100b

How PeriHub asks the MCHOSE receiver `3837:100b` which mouse it serves. PeriHub only reads this receiver. One read-only
test report exists from Windows ([issue #530](https://github.com/hex-dump/perihub/issues/530), mouse id `3837:4021`),
from the same reporter as [issue #175](https://github.com/hex-dump/perihub/issues/175), where the receiver calls itself
"MCHOSE A7 V2 Ultra+".

The framing below was first derived from recordings of **another MCHOSE mouse**, the L7 Pro+, on its cable and through
another receiver. Issue #530 confirmed that receiver `3837:100b` speaks the same five read requests and answered all of
them, but the model name, the firmware string mismatch marked by the tester, and the layout of the settings reply are
not yet confirmed. So PeriHub still shows only what identifies the mouse, and keeps the settings answer for the test
report.

## Sources

- [OpenMouse mouse-protocol](https://github.com/OpenMouse-Project/mouse-protocol) (AGPL-3.0), folder
  `captures/mchose-l7-pro-plus` at commit `f9aa90b`: 27 recordings of the HID traffic between MCHOSE's web page and an
  L7 Pro+ (mouse firmware 5.32.5.0, receiver firmware 5.7.6.0), one setting changed in each. Pull request 275, which added
  them, says they were made on the cable (`3837:4015`) and through the receiver `5253:1020`.
- The descriptors and feature reports of the receiver `3837:100b` in issue #175 (PeriHub 0.9.8, Windows).
- One read-only transcript from receiver `3837:100b` with mouse id `3837:4021` in issue #530 (PeriHub 0.18.1, Windows),
  saved as `crates/perihub-core/tests/fixtures/transcripts/mchose-100b-4021.json`.

This page describes the recorded bytes in our own words, and `crates/perihub-core/src/peripheral/mchose.rs` was written
from it. No code was copied. The same project also has notes and a driver partly taken from the vendor's own program: they
were not used, and neither was any other description that comes from reading that program.

## Which collection

The receiver of issue #175 has three interfaces: the mouse (0), a keyboard and media keys (1), and interface 2 with two
vendor collections:

| Usage page | Reports | PeriHub |
| --- | --- | --- |
| `ff01`, usage `01` | feature `11` (20 bytes), `12` (64), `14` (20); input `11`–`14`; output `13`, `14` | asks here, with `11` and `12` only |
| `ff0b`, usage `0104` | `2a`–`2d`, up to 60 bytes | never opened: taken to be the firmware updater |

The feature reports `11` and `12` have the sizes of the recording. On Windows each collection is opened by itself, and
PeriHub picks this one by its usage page alone, never by the interface number, which the other shares. On Linux one hidraw
node holds both: a rule that opened it would let any program of the user reach the updater, so PeriHub does not open this
receiver there for now.

## Requests and answers

**Every byte after the report number is inverted** (XOR `ff`), both ways. It can be seen in the recording, where the
firmware versions become readable text, and on this receiver: read without a request, its reports `11` and `12` held its
own USB name, "MCHOSE A7 V2 Ultra+", inverted. Below, bytes are shown after undoing it, and byte 0 is the report number.

1. The request is a set-feature of report `11` or `12`: the command in byte 1, a parameter in byte 2, zeros up to the end.
2. The device sends input report `13` with `e5` and the command: the answer is ready. In the recording it came after 4 to
   125 ms, and came before all 156 answers.
3. A get-feature of the same report gives the answer, whose byte 1 is the command.

A get-feature without step 2 returns whatever was in the buffer (the USB name above, whose first byte is not even the
report number). PeriHub therefore waits for step 2 and takes only an answer with the right length, report number and
command. A request that got no `e5` was sent again by the vendor's page, twice in the recording; PeriHub also asks twice.

Input report `13` also carries reports the mouse sends by itself (`e2`, below). PeriHub skips them.

## What PeriHub sends

These five requests, whole, are all the driver may send:

| Report | Request | Answer in the recording |
| --- | --- | --- |
| `11` | `03` | `03 01 53 52 20 10 01`, zeros: bytes 3–6 are the receiver's own USB id, `5253:1020`, low byte first |
| `11` | `06` | `06 37 38 15 40 20 05 05 00 …`: bytes 2–5 are the mouse's id, `3837:4015`, low byte first |
| `11` | `04` | `04 08` and the text `5.32.5.0`: the length, then the mouse's firmware version |
| `11` | `04 aa` | `04 07` and the text `5.7.6.0`: the same for the receiver |
| `12` | `67` | `67` and 63 bytes: the settings, below |

The vendor's page sends each of them only to read: `06`, `67` and `04` when it connects, `03` and `04 aa` only through the
receiver.

PeriHub asks in this order:

1. `03`. The answer must name `3837:100b`, the id the receiver has on USB. That is the check that this receiver speaks the
   recorded protocol: with any other answer PeriHub says "unexpected answer" and sends nothing else. Bytes 2 and 7 were
   `01` in all 24 answers and their meaning is not known, so they are not looked at.
2. `06`. The mouse's vendor must be `3837`. The id is shown as a number: the recording names only `4015`, the L7 Pro+.
3. `04` and `04 aa`, taken only if they are digits and dots of the length they say, followed by zeros.
4. `67`, only once the mouse has said its id. The answer goes in the test report as it came and nothing of it is shown.

An answer to `06` or `04` with only zeros after the command counts as no answer yet: the author of pull request 259 of the
same project saw that on the receiver of another model, the A7 Ultra.

## The settings of the L7 Pro+

Not used by PeriHub yet: written down so that a test report of the receiver `3837:100b` can be compared with it. Each row
was seen changing alone, right after the vendor's page changed that setting.

| Byte of `67` | What |
| --- | --- |
| 2 | profile in use, from 0 |
| 3 | high half: polling rate on the cable (2 = 1000 Hz, 3 = 2000, 4 = 4000, 5 = 8000); low half: DPI stage in use, from 0 |
| 4 | the same through the receiver |
| 5 | DPI stage in use again |
| 6–17 | DPI of six stages, 16-bit, low byte first |
| 18 | how many stages are on |
| 19 | bits 0–1: lift-off distance (1 = 1 mm, 2 = 2 mm); bits 6–7: mode (0 performance, 2 gaming, 3 extreme) |
| 20 | debounce time in ms |
| 53–64 | the six DPI values again |

Byte 21 was `02` in the first profile and `03` in the second; bytes 22–52 never changed. Neither is known.

The answer to `06` also holds the battery on the L7 Pro+: percent at bytes 11 and 13, and `01` at byte 12 on the cable. The
reports it sends by itself (`13`, `e2`) have the battery at byte 5, the DPI stage at byte 6 and the mouse's name as text.
PeriHub shows none of it for a mouse the recording does not cover.

## Observed answers from receiver 3837:100b (issue #530)

Replay fixture: `crates/perihub-core/tests/fixtures/transcripts/mchose-100b-4021.json` (PeriHub 0.18.1, Windows). All
five requests received `13 e5 <cmd>` (after XOR `ff`) followed by a feature report of the expected length:

| Report | Request | Answer after XOR `ff` (byte 0 is the report number) | Notes |
| --- | --- | --- | --- |
| `11` | `03` | `11 03 01 37 38 0b 10 01 00 …` | Receiver USB id `3837:100b` (little-endian at bytes 3-6); bytes 2 and 7 are `01`, bytes 8-20 are `00`, matching the L7 Pro+ shape |
| `11` | `06` | `11 06 37 38 21 40 05 2e 02 04 09 08 00 08 00 …` | Mouse id `3837:4021` (little-endian at bytes 2-5). Bytes 6-9 are `05 2e 02 04` (decimal `5, 46, 2, 4`); on the L7 Pro+ recording bytes 6-9 were `20 05 05 00` (decimal `32, 5, 5, 0`). Bytes 10-13 are `09 08 00 08` (L7 Pro+: `09 64 00 64`). Meaning of bytes 6-13 on `3837:4021` is not confirmed |
| `11` | `04` | `11 04 08 35 2e 34 36 2e 32 2e 34 00 …` | Length `08`, exact ASCII `"5.46.2.4"`, followed by zeros |
| `11` | `04 aa` | `11 04 08 35 2e 31 37 2e 32 2e 30 00 …` | Length `08`, exact ASCII `"5.17.2.0"`, followed by zeros |
| `12` | `67` | `12 67 00 21 31 01 29 02 ee 02 40 06 80 0c 00 19 10 a4 06 8e 08 01 00 00 00 00 10 00 00 00 20 00 00 00 30 00 00 00 40 00 00 00 50 00 00 00 00 00 00 00 00 00 80 29 02 ee 02 40 06 80 0c 00 19 10 a4` | 65 bytes total; compared with L7 Pro+ below |

Firmware string note: `mchose.rs` does not reformat the version bytes. Both `04` answers are plain ASCII strings preceded
by their length byte (`0x08`). In issue #530 the tester marked `[no]` for `5.46.2.4`, so we need to hear what version
the official MCHOSE software displays for both the mouse and the receiver before changing how firmware is shown.

Comparison of command `67` from `3837:4021` (issue #530) with the L7 Pro+ (`3837:4015`) recording (facts only, meanings
on `3837:4021` are **not** confirmed yet):

| Byte(s) | `3837:4021` (issue #530) | L7 Pro+ (`3837:4015`) | Observation |
| --- | --- | --- | --- |
| 2 | `00` | `00` | Same value (`00`) |
| 3 | `21` (high `2`, low `1`) | `20` (high `2`, low `0`) | Low nibble matches byte 5 |
| 4 | `31` (high `3`, low `1`) | `20` (high `2`, low `0`) | Low nibble matches byte 5 |
| 5 | `01` | `00` | Matches low nibble of bytes 3 and 4 |
| 6-17 | `29 02 ee 02 40 06 80 0c 00 19 10 a4` | `20 03 20 03 40 06 80 0c 00 19 90 65` | As six 16-bit LE values: `[553, 750, 1600, 3200, 6400, 42000]` on `3837:4021`, vs `[800, 800, 1600, 3200, 6400, 26000]` on L7 Pro+ |
| 18 | `06` | `01` | Different |
| 19 | `8e` (bits 0-1: `2`, bits 2-5: `3`, bits 6-7: `2`) | `81` (bits 0-1: `1`, bits 2-5: `0`, bits 6-7: `2`) | Bits 2-5 are non-zero on `3837:4021`, unlike the L7 Pro+ example |
| 20 | `08` | `00` | Different |
| 21 | `01` | `02` | Different (L7 Pro+ showed `02` in profile 0 and `03` in profile 1) |
| 22-52 | `00 00 00 00 10 00 00 00 20 00 00 00 30 00 00 00 40 00 00 00 50 00 00 00 00 00 00 00 00 00 80` | Identical | Byte-for-byte identical |
| 53-64 | `29 02 ee 02 40 06 80 0c 00 19 10 a4` | `20 03 20 03 40 06 80 0c 00 19 90 65` | Exact copy of bytes 6-17 in both |

## Why the settings are not shown

The L7 Pro+ recording covers one mouse, `3837:4015`, behind receiver `5253:1020`. Issue #530 gave the raw `67` answer
for `3837:4021` behind `3837:100b`, and its structure is very close, including the duplicated 12-byte table at bytes
6-17 and 53-64 and the identical bytes 22-52. Still, none of those values have been confirmed against what the official
MCHOSE software shows (for example, byte 6-7 as 16-bit LE gives `553`, and byte 19 has bits 2-5 set). PeriHub keeps
showing none of them until the tester shares the active settings.

## Left out

Every write the recording shows (DPI `40`, polling rate `41`, lift-off and mode `42`, debounce `43`, profile `58`), the
profile names (`68`, text the owner writes), `02`, whose purpose the recording does not show, buttons, lighting and macros.
