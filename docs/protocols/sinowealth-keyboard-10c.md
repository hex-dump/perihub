# SinoWealth keyboards with the USB id 258a:010c

How PeriHub identifies the keyboards that answer to `258a:010c`. **Nobody has tried one with PeriHub's driver yet.**
PeriHub sends only the read-only identification command on feature report `0x06` and changes nothing.

`258a` is SinoWealth, who makes the controller. Like `258a:013b`, this id is shared across several brands and models
(such as the Kreo Swarm, AULA F75, AULA F99, AULA F87 Pro, LEOBOG Hi75C Pro, Redragon K686 Eisa Pro and the BY Tech
Gaming Keyboard of issue #558), so PeriHub names the keyboard by its USB id and shows the detected model when the
identification byte matches a known one.

## Sources

No code was copied. Only protocol facts are documented here.

- **[OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB)** (GPL-2.0-or-later), commit `be4e3c0`: the 520-byte feature
  report `0x06`, the identification request header, the model id byte at offset `13` with its known values, and the fact
  that direct lighting mode streams frames on report `0x06` (`06 08 00 00 01 00 7a 01`) with a keepalive and no
  read-back or save command.
- **The device request of issue #558** (PeriHub 0.18.1 on Windows, `BY Tech Gaming Keyboard`, `bcdDevice 0x1100`): the
  HID report descriptors of interfaces `0` and `1`, and the fact that feature report `0x05` (6 bytes) returned no
  answer.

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

2. Read back feature report `0x06`, 520 bytes.
3. Require a full 520-byte answer whose byte `0` is `0x06` and whose bytes `1..520` are not all zero.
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

## What PeriHub does

1. On Windows only, opens the `ff00`/`0001` collection on interface `1` whose descriptor declares feature report `06`
   of 520 bytes. A keyboard with this id and other collections is asked for nothing.
2. Sends only `[0x06, 0x82, 0x01, 0x00, 0x01, 0x00, 0x06, 0x00, ...]` (520 bytes, listed as `Effect::Read`), then reads
   feature report `0x06` (520 bytes). Retries up to 3 times (after 120 and 240 ms) if the keyboard refuses or gives an
   unexpected answer.
3. If the answer matches the shape above, shows the `Model ID` in hex and either the matching model name or `unknown
   (0x..)` as read-only details. If the answer is short, long, has another report id or is all zeros after byte `0`,
   PeriHub reports "unexpected answer" and shows no values.

The driver's `commands()` list contains only the `06 82 01 00 01 00 06` read command (`Effect::Read`). No write command
may leave PeriHub.

## Not done

OpenRGB documents a direct lighting write on feature report `0x06` starting with `06 08 00 00 01 00 7a 01`, with RGB
triples starting at offset `8 + i * 3`, requiring a keepalive about every second. There is no read-back, no onboard
save and no hardware test with PeriHub yet, so PeriHub implements **no** lighting writes and stays strictly read-only.
