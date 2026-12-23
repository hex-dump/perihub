# Attack Shark X11

How PeriHub reads and changes the Attack Shark X11, on its cable (`1d57:fa55`) and through its 2.4 GHz receiver
(`1d57:fa60`). Asked for in [issue #335](https://github.com/hex-dump/perihub/issues/335). **Nobody has tried it with
PeriHub yet**: everything below comes from other projects' USB recordings and tests on their own mouse.

## Sources

- [attack-shark-x11-driver](https://github.com/HarukaYamamoto0/attack-shark-x11-driver) (MIT, HarukaYamamoto0), commit
  `247eda6`. Used: the USB recordings of the official software that its history holds (`docs/samples` at `8e48558`,
  `a4e8b46`, `c3d92d3` and `3bfd9bc`, among them 320 recorded DPI writes from 50 to 22000 DPI, and the recorded reports in
  `docs` before `dab0162` and `2fb7e64`), the report descriptors (`docs/descriptors`), how a report is asked for, and what
  its author saw the mouse do and send.
- [attack-shark-x11-windows](https://github.com/omarbhl/attack-shark-x11-windows) (MIT, omarbhl), commit `2ce5a58`. It
  starts from the project above. Used: its author's own tests on an X11 (`docs/history/hardware-investigation.md` and
  `assignment-macro-session-2026-12-06.md`): every settings report read back through the receiver and on the cable, byte for
  byte the same, and 24 changes made through the receiver, read back and put back.
- [OpenSharkX11](https://github.com/clevim/OpenSharkX11) (MIT, Clevs), commit `7a4c5d3`, a fork of the first. Used: its
  tests of the lighting modes, the speed, the colours of the DPI levels, and its warning about report `0b`.
- [libratbag pull request 1822](https://github.com/libratbag/libratbag/pull/1822) (MIT): its tester's notes on the time
  between writes and the debounce range.
- [mouse-battery-tray](https://github.com/incconutwo/mouse-battery-tray) (MIT), commit `c1c6059`: which USB ids belong to
  which Attack Shark mice, and that the receiver's id is shared.

These projects are not independent of each other: four of them start from the first. The tests of the second are its own.

This page describes those facts in our own words, and `crates/perihub-core/src/peripheral/attack_shark.rs` was written
from it. No code was copied.

**Not used**: anything taken from the maker's program or firmware by reading its code. Two more projects,
[HolyJoey/attack-shark-x11](https://github.com/HolyJoey/attack-shark-x11) and
[MiguelSanzBr/attackshark-x11-linux](https://github.com/MiguelSanzBr/attackshark-x11-linux), say that they disassembled
`AttackShark.exe`, so nothing comes from them. The first source above also has some commits that quote the code of the maker's
program and firmware (October 2026): what only they say was left out.

## Which mouse, which interface

| USB id | What |
| --- | --- |
| `1d57:fa55` | the X11 on its cable |
| `1d57:fa60` | the 2.4 GHz receiver, **shared with other Attack Shark mice** such as the R1 |

So the receiver's id does not say that the mouse is an X11. The mouse says it by itself: byte 1 of each report it sends
(below) is its model, `55` for the X11 and `10` for the R1. Through the receiver PeriHub sends nothing until it has heard one
of the reports explained below with `55`. With another model the page is read only and says the number.

Both ids have four interfaces. 0 and 3 are keyboards, 1 is the mouse. Interface 2 has four collections, none of which carries
typed keys:

| Usage page | Reports | PeriHub |
| --- | --- | --- |
| `0001`, usage `80` | input `01`, system keys | not used |
| `000c` | input `02`, media keys | not used |
| `000a`, usage `00` | input `03`, what the mouse sends by itself | listens |
| `000b`, usage `00` | feature reports `04` to `0c`, `10`, `22` to `2e`, `a0` | asks and writes here |

On Windows the last two are separate devices to open. Before anything else PeriHub reads the report descriptor, which asks the
system and not the mouse, and goes on only if the five settings reports and `a0` are there with the lengths below. The mouse
declares them as constant data, though, and Windows leaves constant data out of the descriptor it rebuilds. So a descriptor
with no feature report at all is accepted there, when the collection `000a` is beside it.

**Not opened on Linux for now.** Report `10` is on the same interface and in the same collection. It restarts the mouse in its
bootloader and makes it stay there, even when it is only read, and the sources have no way back. Linux has one hidraw node for
the interface, so a rule that opened it would let any program running as the user do that by accident.

## Reading a report

1. Set feature `a0 ID LEN 00 PROFILE 00 00 00`: the report wanted, its length, and the profile (0 for report `0c`).
2. After 250 ms, get feature `a0` (8 bytes). Byte 1 is `01` when the report may be read, `00` when not yet, as when the
   mouse is asleep. PeriHub looks again up to 8 times and does not ask twice.
3. Get feature `ID`, once: the permission is good for one read.

| Report | What | Length | On the cable |
| --- | --- | --- | --- |
| `0c` | profile in use and how many | 10 | 6 |
| `04` | DPI | 56 | 52 |
| `05` | lighting, sleep, debounce | 15 | 13 |
| `06` | polling rate | 9 | 9 |
| `08` | buttons | 59 | 59 |

Lengths include the report number. Byte 1 is always the length of the third column, on the cable too, and the bytes missing on
the cable are zeros after the end. Byte 2 is the profile. A read that comes back wrong is asked for once more; if it is
wrong again the mouse stays read only.

The mouse needs 250 ms between two reports sent to it, or it stops answering for a while. To let it sleep, PeriHub does not
ask for the settings every few seconds: it reads them when it finds the mouse, before and after a change, and when the mouse
says that its DPI level or profile changed.

### `0c`: profile

`0c 0a 02 fd 05 fa 00 00 00 00`: profile 2 of 5, each number followed by its complement. The first source writes the two pairs
one byte later; PeriHub takes either, since the complements tell them apart.

### `04`: DPI

| Byte | What |
| --- | --- |
| 3 | low half: angle snapping (0, 1). High half: kept as read |
| 4 | low half: ripple control (0, 1). High half: kept as read |
| 5 | which of the 8 levels are on, one bit each |
| 6, 7 | levels above 12000 DPI, one bit each, twice |
| 8 to 15 | the levels |
| 16 to 23 | a flag for each level |
| 24 | the level in use, from 1 |
| 25 to 48 | the colour of each level, RGB |
| 49 | the light when the level changes: 0 off, 1 blinks, 2 stays on for a few seconds |
| 50, 51 | sum of bytes 3 to 49, high byte first |

The byte of a level counts steps of 42.5 DPI from 42.5: `(2 x DPI - 1) / 85`, rounded down. The flag and the bit stretch it:

| DPI | Byte of | Flag | Bit in 6 and 7 | Steps |
| --- | --- | --- | --- | --- |
| 50 to 10000 | DPI | 0 | 0 | 50 |
| 10100 to 12000 | DPI / 2 | 1 | 0 | 100 |
| 12100 to 20000 | DPI / 2 | 0 | 1 | 100 |
| 20200 to 22000 | DPI / 4 | 1 | 1 | 200 |

This gives the bytes of 319 of the 320 recorded writes. 300 DPI is recorded as `06` instead of `07`, and PeriHub does the same.
The one left out is 20100 DPI, whose recorded bytes do not follow any row. Above 20000 the official software offers steps of 100
but writes the same bytes for two of them, so PeriHub offers 200. A value above 22000 DPI is shown as not known, and the DPI is
then not changed.

### `05`: lighting, sleep, debounce

| Byte | What |
| --- | --- |
| 3 | high half: mode. 0 off, 1 static, 2 breathing, 3 neon, 4 colour breathing, 5 static and 6 breathing in the colour of the DPI level |
| 4 | low half: speed, 1 the fastest and 5 the slowest. High half: see byte 5 |
| 5 | low half: brightness, 1 to 8. High half: with the one of byte 4, minutes before the deep sleep |
| 6 to 8 | colour, RGB |
| 9 | half minutes before the sleep |
| 10 | debounce time, in units of 2 ms (4 to 50 ms) |
| 11, 12 | sum of bytes 3 to 10, high byte first |

### `06`: polling rate

Byte 3 is `08` for 125 Hz, `04` for 250, `02` for 500, `01` for 1000, and byte 4 is its complement.

### `08`: buttons

18 places of 3 bytes from byte 3, and the sum of bytes 3 to 56 at 57 and 58. The first byte of a place: `01` disabled, `02`
left click, `03` right click, `04` middle click, `05` back, `06` forward, `09` and `0a` scroll up and down, `0d` next DPI level.
Others are shown as stored. The sources do not agree on which button each place is, so PeriHub only numbers them.

## What the mouse sends by itself

Input report `03`: `03 MODEL WHAT A B`.

| WHAT | Meaning |
| --- | --- |
| `10` | the DPI level was changed to A |
| `40`, `41` | battery: A is 1 on battery, 2 full, 3 charging; B is the percentage |
| `50` | the answer to a write: A is 0 if it was taken, B is the report |
| `80` | the profile was changed |

Others were seen and are not explained (`03 55 fe ff 00`): PeriHub skips them and does not take the model from them. The
battery is what the mouse said last: the first report after it wakes up may be wrong.

## Writing

A write is the same report as the one read, with the new values and the sum. The mouse stores it at once: there is no
separate save, so PeriHub offers only **Save to memory**. PeriHub sends reports `04`, `05` and `06`, only those that change,
to the profile in use, always starting from what it has just read, so that what it does not know stays as it was. It waits for
the mouse's answer (10 to 61 ms in the tests). The answer is lost now and then: then PeriHub reads the report back, and sends the
same one a second time only if it is not there. On the cable a write can fail once, and is sent again the same way.

On the cable the lengths of the last column of the table above are used. **No source wrote reports `04` to `06` on the cable and read them back**: only the
official software's writes were recorded there. The polling rate is not changed on the cable: OpenSharkX11 says that only 125 Hz is
available there.

## Known and not used

| What | Why |
| --- | --- |
| Buttons (`08`) | in the second source's test on the cable the mouse said yes, but did not always read back what was sent, and putting it back failed at first |
| Macros (`09`) | an empty macro could not be read back in a form that can be restored |
| Sleep and deep sleep times (`05`) | after they were changed the mouse stopped allowing reads |
| Switching profile and their number (`0c`) | the other profiles were not tested |
| Turning DPI levels on and off (`04`, byte 5) | the one time the second source tried it, it did not read back |
| DPI above 22000 | not recorded |
| `0b` | the receiver lost its mouse in OpenSharkX11's test |
| `10` | restarts the mouse in its bootloader, also when read |
| `07`, `0a`, `22` to `2e` | not known, or known only from the maker's code |
