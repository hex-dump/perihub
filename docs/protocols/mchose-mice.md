# MCHOSE mice behind the receiver 3837:100b

How PeriHub asks the MCHOSE receiver `3837:100b` which mouse it serves. **Nobody has tried it with PeriHub yet**, and
PeriHub only reads. The receiver was asked for in [issue #175](https://github.com/hex-dump/perihub/issues/175), where it
calls itself "MCHOSE A7 V2 Ultra+".

No recording of this receiver exists. What follows comes from a recording of **another MCHOSE mouse**, the L7 Pro+, on
its cable and through another receiver. So PeriHub first checks that this receiver speaks the same protocol, then shows
only what identifies the mouse. The settings are asked for and kept for the test report, but not shown.

## Sources

- [OpenMouse mouse-protocol](https://github.com/OpenMouse-Project/mouse-protocol) (AGPL-3.0), folder
  `captures/mchose-l7-pro-plus` at commit `f9aa90b`: 27 recordings of the HID traffic between MCHOSE's web page and an
  L7 Pro+ (mouse firmware 5.32.5.0, receiver firmware 5.7.6.0), one setting changed in each. Pull request 275, which added
  them, says they were made on the cable (`3837:4015`) and through the receiver `5253:1020`.
- The descriptors and feature reports of the receiver `3837:100b` in issue #175 (PeriHub 0.9.8, Windows).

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

## Why the settings are not shown

The recording covers one mouse, `3837:4015`, and that mouse uses the receiver `5253:1020`, not this one. What a different
mouse puts in the same bytes is not known, and a wrong DPI or battery would look like a real one. A test report that shows
the answer to `67` next to what MCHOSE's page says for the same mouse settles it.

## Left out

Every write the recording shows (DPI `40`, polling rate `41`, lift-off and mode `42`, debounce `43`, profile `58`), the
profile names (`68`, text the owner writes), `02`, whose purpose the recording does not show, buttons, lighting and macros.
