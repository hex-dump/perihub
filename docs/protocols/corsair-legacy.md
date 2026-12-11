# Corsair legacy protocol (K55 RGB): what PeriHub relies on

This page describes, in our own words, the facts about the older protocol that Corsair keyboards, mice and mousepads
spoke before the Bragi generation ([corsair-bragi.md](corsair-bragi.md)), as far as the **K55 RGB** (`1b1c:1b3d`) needs
it. PeriHub's code (`crates/perihub-core/src/peripheral/corsair_legacy.rs`) is written from this page only. No code
from other projects was copied or translated.

Sources (read only, for the protocol facts; none of them was run):

- [corsair-protocol](https://github.com/ckb-next/corsair-protocol) by the ckb-next project (CC BY-SA 4.0, a protocol
  description, not code): the command and field bytes, the identification answer, the two switches. Facts only; nothing
  of its text is reproduced here.
- [ckb-next](https://github.com/ckb-next/ckb-next) (GPL-2.0-only), its daemon (`src/daemon`): the K55's lighting
  packet, the activation order, where the identification holds the firmware and the polling interval, that the K55
  cannot report its layout and has no hardware profile, the key ids of its G keys.
- [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL-2.0-or-later), its Corsair peripheral driver: the detection
  of the K55 RGB (interface 1, usage page `ffc2`), the same lighting packet and activation order, the fallback that
  reads the identification as a feature report, the three zones' names.
- The device request [#255](https://github.com/hex-dump/perihub/issues/255): the K55 RGB's USB interfaces and report
  descriptors, as PeriHub 0.11.1 read them on Windows (bcdDevice `0x3009`, iCUE).

Nothing here was verified on a K55 RGB by PeriHub yet. Facts both code bases agree on are marked **(both)**, facts from
one only are marked with it, and facts from ckb-next's notes are marked **(notes)**.

## The keyboard's interfaces

From the request, the K55 RGB has two HID interfaces:

| Interface | Collections | What it is |
|---|---|---|
| 0 | keyboard (`0001/0006`, report 1), consumer (`000c/0001`, report 2), vendor `ffc0/0002` (report 3, 64 bytes in), vendor `ffc2/0003` (report `0e`, 64 bytes in) | typing, media keys, and Corsair's own key events |
| 1 | vendor `ffc2/0004`: no report id, 64 bytes in, 64 out, 64 feature | the control interface |

PeriHub opens **interface 1 only**: it carries nothing that is typed (OpenRGB detects the keyboard there as well,
**(both)** with the usage page). Interface 0 stays closed. The udev rule opens `1b1c:1b3d` on interface 1.

## Transport

- Every packet is **64 bytes**, zero-padded. The reports have no id: with hidapi the write starts with a `00` byte.
- A request is an output report (the interrupt endpoint); the answer to a read request arrives as an input report of
  64 bytes on the same interface. ckb-next uses this for firmware 1.20 and later; older firmware took the request as
  a SET_REPORT and the answer as a GET_REPORT on the control endpoint (**notes**: "URB control packets" and a table of
  protocol versions).
- OpenRGB asks the identification on the interrupt endpoint and, if nothing comes within a second, sends the same
  request as a **feature report** and reads the answer back as one. PeriHub does the same.
- A write (`07`) gets no answer **(notes)**. A read (`0e`) echoes its first bytes.

## Commands

| Byte 0 | Meaning |
|---|---|
| `07` | set a field **(both)** |
| `0e` | get a field **(both)** |
| `7f` | a stream of up to 60 data bytes per packet (the full-keyboard colours, firmware): **not used by the K55 and not sent** |

Byte 1 is the field. The ones this page needs:

| Field | Name | |
|---|---|---|
| `01` | identification | read |
| `04` | special functions: `01` the keyboard handles its own keys, `02` PeriHub or another program does | write |
| `05` | lighting: `01` hardware, `02` software | write |
| `25` | the K55's three zone colours | write |

### Identification (`0e 01`)

Bytes of the 64-byte answer, counted without a report id **(notes: layout; ckb-next: parsing)**:

| Bytes | Meaning |
|---|---|
| 0, 1 | `0e 01`, the request echoed |
| 8, 9 | firmware, little endian: `08 30` is **30.08**, the name of Corsair's update file for the K55 RGB (`K55_App_v3008`, listed by ckb-next); the keyboard of #255 has release number `0x3009` |
| 10, 11 | bootloader, little endian |
| 12, 13 | vendor id, little endian (`1c 1b`) |
| 14, 15 | product id. ckb-next reads it **little endian** (`3d 1b`); OpenRGB reads the two bytes of a keyboard as big endian (and those of a mousepad as little endian). **They disagree**, and nobody has recorded a K55's answer: PeriHub accepts either order, and shows the raw bytes of the answer in the test report so that the first report settles it |
| 16 | polling interval in milliseconds (1, 2, 4 or 8) |
| 20 | kind: `c0` keyboard, `c1` mouse, `c2` mousepad or stand **(both)** |
| 23 | physical layout of a keyboard (ANSI, ISO, ABNT, JIS, Dubeolsik) **(both)**, which ckb-next says **the K55 cannot report**: PeriHub does not read it |

PeriHub keeps the page read-only, with the reason, if the vendor is not Corsair, the product is not `1b3d` (in either
order), or the kind is not a keyboard.

### Lighting

The K55 RGB has **three zones** (left, middle, right: OpenRGB's names) and no per-key lighting.

1. `07 04 02`: special functions to software **(both)**. ckb-next says this makes the keys that normally act by
   themselves (the brightness and Windows-lock keys; M keys on other keyboards) send events instead. Both code bases
   send it before the lighting on this keyboard.
2. `07 05 02 00 03`: lighting to software. The last byte is 3 on keyboards **(both)**. **(notes)**: this turns all the lights off.
   ckb-next waits about 30 ms after the first packet.
3. `07 25 00 00`, then red, green and blue of the left, middle and right zone, one byte each: nine bytes from byte 4 **(both)**.
   One packet sets all three zones, and each later packet replaces them: a zone cannot be set alone, so PeriHub
   remembers what it sent to the others.

Nothing in the sources reads the zones back, so PeriHub cannot show what the keyboard has.

Giving the keyboard back: ckb-next sends `07 05 01` (lighting to hardware: **(notes)** "I can't get anything from it",
perhaps it needs a colour set first) and, when it stops, `07 04 01` twice (special functions to hardware). PeriHub
sends the first, then the second once. Unplugging the keyboard gives it back for certain: nobody has seen it keep
what a program sent. **If the lights do not come back, unplug it and plug it in again**, and tell us in the test report.

## What PeriHub sends

Everything the driver may send is the list `COMMANDS` of the module, and the connection refuses any other packet:
the identification, the two switches in both directions, and the zone colours. Nothing is stored in the keyboard: it
has no hardware profile (ckb-next lists the K55 among the keyboards without one), so there is nothing to back up or
undo, and the page sends its three colours and the choice "Who controls the lighting" one at a time, under the warning
of every setting that cannot be read back.

## Left out, and why

- **G keys (G1 to G6) and macros.** The keyboard has no memory for them: with iCUE they are macros run by the computer, so
  PeriHub would have to run them (the software macros of the app) from the keyboard's key events. What the sources give:
  the six keys have the ids `0a`, `16`, `22`, `2e`, `3a`, `46` (ckb-next's key map); a key sends an event of its own only
  after the key input table is changed (field `40`: pairs of key id and action, where `80` asks for the normal HID event
  and `40` for Corsair's, so `c0` for both, in packets of 30 pairs); and the Corsair events are 64-byte input reports with id 3
  whose bytes after the id are a bitmap, one bit per key id (ckb-next). Those reports are not on the control interface but on
  interface 0 (the `ffc0/0002` collection of the request), which PeriHub does not open because it also carries what is
  typed, and the table changes what **every** key sends. No capture of a K55 shows any of it: it is described, not
  implemented. A tester's capture of iCUE assigning a macro to a G key, and of the key input table, would settle it.
- **Key remapping.** The sources document no per-key remapping on this keyboard other than the key input table above,
  which only chooses which kind of event a key sends, not what it sends.
- **The Windows-lock light** (`07 05 09 00 01`, ckb-next, also the K68): the packet may also lock the key, which no source
  says either way, and the keyboard's own key does it.
- **Brightness.** The last byte of the software lighting packet is brightness on the K95 Platinum (OpenRGB comment) and
  nothing is said of the K55; it is set with its own key.
- **Polling rate** (`07 0a`): the K55 is not among the keyboards ckb-next lets change it. The interval is read and shown.
- **Hardware effects.** No source selects the K55's built-in effects from the computer; they are on its keys.
- **Resets, firmware update, hardware colour, the sidelight packet** (`07 05 08`, which OpenRGB also sends on this
  keyboard for reasons its notes do not give) and the 7f stream: never sent.
- **Other legacy Corsair keyboards** (K70 RGB, K95 RGB, STRAFE and others): they use the 7f stream with 24-bit colours per
  key or 9-bit ones, and nobody has asked for them yet.

## Cautions for the first tester

- Both sources send the special-function switch (`07 04 02`) before the lighting, and nothing says the lighting works without
  it. It also takes the brightness and lock keys away from the keyboard until it is given back.
- Another program that drives the keyboard (iCUE, ckb-next, OpenRGB) should be closed first: two programs sending to
  the same keyboard get in each other's way.
