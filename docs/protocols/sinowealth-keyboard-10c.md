# SinoWealth keyboards with the USB id 258a:010c

How PeriHub identifies the keyboards that answer to `258a:010c`. A ZIFRIEND ZT98 (`bcdDevice 0x0103`, issue #610) was
tried with PeriHub 0.20.0 on Windows and answered with a 14-byte feature report `0x06`, which PeriHub previously
rejected because it expected 520 bytes. PeriHub sends only the read-only identification command on feature report `0x06`
and changes nothing.

`258a` is SinoWealth, who makes the controller. Like `258a:013b`, this id is shared across several brands and models
(such as the Kreo Swarm, AULA F75, AULA F99, AULA F87 Pro, LEOBOG Hi75C Pro, Redragon K686 Eisa Pro, the BY Tech
Gaming Keyboard of issue #558 and the ZIFRIEND ZT98 of issue #610), so PeriHub names the keyboard by its USB id and
shows the detected model when the identification byte matches a known one.

## Sources

No code was copied. Only protocol facts are documented here.

- **[OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB)** (GPL-2.0-or-later), commit `be4e3c0`: the 520-byte feature
  report `0x06`, the identification request header, the model id byte at offset `13` with its known values, and the fact
  that direct lighting mode streams frames on report `0x06` (`06 08 00 00 01 00 7a 01`) with a keepalive and no
  read-back or save command. OpenRGB does not require `GET_REPORT` to return all 520 bytes.
- **[aula-rgb-controller](https://github.com/veysiemrah/aula-rgb-controller)** (GPL-3.0), commit `3d73b1b`
  (`tools/protocol_notes.md`, facts only): a USB capture of an AULA F87 TK (`258a:010c`) showing that the `GET_REPORT`
  answer to `06 82 01 00 01 00 06` is **14 bytes** (not 520), that bytes `0..7` echo the query, and that bytes `12..14`
  were `03 66` on that unit (whereas OpenRGB lists `0x0B` for the AULA F87 Pro).
- **The device request of issue #558** (PeriHub 0.18.1 on Windows, `BY Tech Gaming Keyboard`, `bcdDevice 0x1100`): the
  HID report descriptors of interfaces `0` and `1`, and the fact that feature report `0x05` (6 bytes) returned no
  answer.
- **The test report of issue #610** (PeriHub 0.20.0 on Windows 11, `ZIFRIEND ZT98`, `bcdDevice 0x0103`): the Windows
  feature-report descriptor for collection `0x06` (rebuilt without the input report) and six 14-byte answers to the
  identification request (`06 82 01 00 01 00 06 00 03 00 00 00 00 41` five times, and
  `06 82 01 00 01 00 06 00 06 82 00 00 00 41` on the third retry of the first pass). On Windows, `hidapi` calls
  `IOCTL_HID_GET_FEATURE` and returns `bytes_returned` directly for numbered reports, so a 14-byte USB control IN
  transfer returns `14` instead of the descriptor length `520`.

## Collections

From the descriptors of issue #558. Interface `0` carries boot keyboard typing; interface `1` holds several top-level
collections:

| Usage page, usage | Reports | What it is |
|---|---|---|
| `0001`/`0002` | `07` in, 8 bytes | mouse |
| `0001`/`0006` | `04` in, 16 bytes (120 bits) | **what is typed** (NKRO keys) |
| `0001`/`0080` | `01` in, 2 bytes | system control keys |
| `000c`/`0001` | `02` in, 3 bytes | media / consumer keys |
| `ff00`/`0001` | `03` in, 4 bytes | vendor input report (not used) |
| `ff00`/`0001` | `05` feature, 6 bytes | vendor feature report (no answer in #558; not used) |
| `ff00`/`0001` | `06` in, 8 bytes; **feature, 520 bytes** | vendor channel used for identification |

Lengths count the report id byte. The raw descriptor of collection `0x06` in issue #558 is:

```text
06 00 ff 09 01 a1 01 85 06 09 02 15 00 26 ff 00 75 08 95 07 81 00 19 01 29 02 15 00 26 ff 00 75 08 96 07 02 b1 02 c0
```

**On Windows** each top-level collection has its own path, and three of them share usage page `ff00` and usage `0001`.
PeriHub picks the one whose descriptor declares usage page `ff00`, usage `0001` and feature report `06` with length
520 bytes; it never asks collections `03` or `05` for anything.

**On Linux** interface `1` is one hidraw node that also carries report `04` (what is typed). Opening it would let any
program running as the user read keystrokes, so PeriHub has no udev rule for `258a:010c` and leaves it closed on Linux.

## Identification (read-only)

1. Send feature report `0x06`, 520 bytes:

   ```text
   06 82 01 00 01 00 06 00 ... 00   (520 bytes total)
   ```

2. Read back feature report `0x06` (passing a 520-byte buffer). On Windows (`GET_REPORT` via `IOCTL_HID_GET_FEATURE`)
   and in the USB capture from `aula-rgb-controller`, the keyboard sends back **14 bytes** (the 8-byte header followed
   by the 6-byte payload requested by byte `6` = `0x06`):

   ```text
   ZIFRIEND ZT98 (issue #610):         06 82 01 00 01 00 06 00 03 00 00 00 00 41
   ZIFRIEND ZT98 (issue #610, retry):  06 82 01 00 01 00 06 00 06 82 00 00 00 41
   AULA F87 TK (aula-rgb-controller):  06 82 01 00 01 00 06 00 03 00 00 00 03 66
   ```

   Backends that pad to the descriptor length may still return 520 bytes.
3. Require either **14 bytes** or **520 bytes**, whose byte `0` is `0x06`, whose byte `1` is `0x82` (echo of the
   identification command), and whose bytes `2..` are not all zero.
4. Read the model id at byte index `13`:

| Byte 13 | Model (OpenRGB `be4e3c0`) |
|---|---|
| `0xBE` | Kreo Swarm |
| `0xCD` | AULA F75 |
| `0xA4` | AULA F99 |
| `0x0B` | AULA F87 Pro |
| `0xA3` | LEOBOG Hi75C Pro |
| `0x20` or `0x05` | Redragon K686 Eisa Pro |
| other | unknown (shown as its hex value, read-only) |

Bytes `8..13` are not yet fully documented across models: in issue #610 the ZIFRIEND ZT98 (`bcdDevice 0x0103`) returned
`03 00 00 00 00 41` five times and `06 82 00 00 00 41` on the third retry of the first pass (byte `13` remained `0x41`
in all six reads), while `aula-rgb-controller` saw `03 00 00 00 03 66` on an AULA F87 TK (noting `03 66` matched its
`Psd` entry, different from OpenRGB's `0x0B` for the AULA F87 Pro). Because `0x41` has only one report and bytes
`8..12` may also help tell models apart, PeriHub leaves `0x41` as `unknown (0x41)` until more models are reported.

## What PeriHub does

1. On Windows only, opens the `ff00`/`0001` collection on interface `1` whose descriptor declares feature report `06`
   of 520 bytes. A keyboard with this id and other collections is asked for nothing.
2. Sends only `[0x06, 0x82, 0x01, 0x00, 0x01, 0x00, 0x06, 0x00, ...]` (520 bytes, listed as `Effect::Read`), then reads
   feature report `0x06` into a 520-byte buffer. Retries up to 3 times (after 120 and 240 ms) if the keyboard refuses or
   gives an unexpected answer.
3. If the answer is 14 or 520 bytes and matches the shape above, shows the `Model ID` in hex and either the matching
   model name or `unknown (0x..)` as read-only details, and keeps that identification for the rest of the connection
   without re-sending `06 82 01 00 01 00 06` on subsequent 5-second refreshes. Previously, repeating the query on every
   refresh provoked flaky replies (such as report id `0x03`) and Windows `IOCTL_HID_GET_FEATURE` errors
   (`DeviceIoControl: 0x0000001F` on the ZIFRIEND ZT98 in issue #610) that overwrote the details with "no answer yet".
   If the initial read fails, PeriHub keeps retrying on subsequent refreshes until it receives one valid answer.
   Otherwise, on an unexpected answer, PeriHub reports "unexpected answer" and shows no values.

The driver's `commands()` list contains only the `06 82 01 00 01 00 06` read command (`Effect::Read`). No write command
may leave PeriHub.

## Not done

OpenRGB documents a direct lighting write on feature report `0x06` starting with `06 08 00 00 01 00 7a 01`, with RGB
triples starting at offset `8 + i * 3`, requiring a keepalive about every second. There is no read-back, no onboard
save and no hardware test with PeriHub yet, so PeriHub implements **no** lighting writes and stays strictly read-only.
