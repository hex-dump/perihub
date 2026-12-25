# Corsair legacy protocol, keyboards (K55 RGB, K70 RGB MK.2): what PeriHub relies on

This page describes, in our own words, the facts about the older protocol that Corsair keyboards, mice and mousepads
spoke before the Bragi generation ([corsair-bragi.md](corsair-bragi.md)), as far as the **K55 RGB** (`1b1c:1b3d`) and the
**K70 RGB MK.2** (`1b1c:1b49`) need it. PeriHub's code
(`crates/perihub-core/src/peripheral/corsair_legacy.rs`) is written from this page only. No code from other projects was
copied or translated.

Sources (read only, for the protocol facts; none of them was run):

- [corsair-protocol](https://github.com/ckb-next/corsair-protocol) by the ckb-next project (CC BY-SA 4.0, a protocol
  description, not code): the command and field bytes, the identification answer, the two switches, the `7f` stream
  format and the `07 28` 24-bit colour commit packet; its recordings of the answers of other keyboards (`sniffs`) and
  the `lsusb` listing of a K70 RGB MK.2 with release number `0x0312`. Facts only; nothing of its text is reproduced here.
- [ckb-next](https://github.com/ckb-next/ckb-next) (GPL-2.0-only), its daemon (`src/daemon`) and GUI keymap
  (`src/gui/keymap.cpp`): the K55's lighting packet, the activation order, the 152-entry key input table (`07 40`), where
  the identification holds the firmware and the polling interval, that the K55 cannot report its layout and has no
  hardware profile, the key ids of its G keys; the id of the K70 RGB MK.2, that it belongs to this protocol and not to
  Bragi, that it uses 24-bit colour on every firmware (`IS_FULLRANGE`), its per-channel `7f` + `07 28` lighting packets,
  its key and logo LED indices (logo at `0x2f` and `0x3b`, profile at `0x7d`, brightness at `0x89`, Windows lock at
  `0x08`), and that `07 05 08` is STRAFE sidelighting (`usb.h`, `led_keyboard.c`, `device_keyboard.c`, `keymap.c`).
- [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL-2.0-or-later), its Corsair peripheral driver: the detection
  of the K55 RGB (interface 1, usage page `ffc2`), the same lighting packet and activation order, the fallback that
  reads the identification as a feature report, the three zones' names; the detection of the K70 RGB MK.2 (the same
  interface and usage page), how it answers after being plugged in, its 144-byte (`60 + 60 + 24`) per-channel `7f` +
  `07 28` packet lengths and LED indices (including logo left `0x2f`, logo right `0x3b`, profile `0x7d`, keys up to
  `0x8d`).
- The device request [#255](https://github.com/hex-dump/perihub/issues/255): the K55 RGB's USB interfaces and report
  descriptors, as PeriHub 0.11.1 read them on Windows (bcdDevice `0x3009`, iCUE).
- The device request [#491](https://github.com/hex-dump/perihub/issues/491) and test reports
  [#502](https://github.com/hex-dump/perihub/issues/502) and [#503](https://github.com/hex-dump/perihub/issues/503): the
  K70 RGB MK.2's USB interfaces, report descriptors and real identification answer on Windows (PeriHub 0.18.1, firmware
  3.24, bootloader 3.03, 1000 Hz, ANSI layout `00`, little-endian product id `49 1b`, answered via feature report).

Nothing here about writing or lighting was verified on a K55 RGB or a K70 RGB MK.2 by PeriHub yet; reading the K70 RGB
MK.2's identification was verified in [#503](https://github.com/hex-dump/perihub/issues/503). Facts both code bases
agree on are marked **(both)**, facts from one only are marked with it, and facts from ckb-next's notes are marked
**(notes)**.

## The keyboard's interfaces

From the requests, the K55 RGB and the K70 RGB MK.2 have the same two HID interfaces (the K70 RGB MK.2 also has a mouse
collection, `0001/0002`, report 5, on interface 0):

| Interface | Collections | What it is |
|---|---|---|
| 0 | keyboard (`0001/0006`, report 1), consumer (`000c/0001`, report 2), vendor `ffc0/0002` (report 3, 64 bytes in), vendor `ffc2/0003` (report `0e`, 64 bytes in) | typing, media keys, and Corsair's own key events |
| 1 | vendor `ffc2/0004`: no report id, 64 bytes in, 64 out, 64 feature | the control interface |

PeriHub opens **interface 1 only**: it carries nothing that is typed (OpenRGB detects the keyboard there as well,
**(both)** with the usage page). Interface 0 stays closed. The udev rule opens `1b1c:1b3d` and `1b1c:1b49` on interface 1.
The usage page alone does not tell the two apart, because interface 0 has an `ffc2` collection too: PeriHub looks at the
interface number as well.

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
| `7f` | a stream of up to 60 data bytes per packet (per-key colour channels on the K70 RGB MK.2; not sent to the K55 RGB) **(both)** |

Byte 1 is the field. The ones this page needs:

| Field | Name | |
|---|---|---|
| `01` | identification | read |
| `04` | special functions: `01` the keyboard handles its own keys, `02` PeriHub or another program does | write |
| `05` | lighting: `01` hardware, `02` software | write |
| `25` | the K55's three zone colours | write |
| `28` | commit one 8-bit colour channel sent via `7f` packets (K70 RGB MK.2) | write |
| `40` | the key input table: which kind of event each key sends | write |

### Identification (`0e 01`)

Bytes of the 64-byte answer, counted without a report id **(notes: layout; ckb-next: parsing)**:

| Bytes | Meaning |
|---|---|
| 0, 1 | `0e 01`, the request echoed |
| 8, 9 | firmware, little endian: `08 30` is **30.08**, the name of Corsair's update file for the K55 RGB (`K55_App_v3008`, listed by ckb-next); the keyboard of #255 has release number `0x3009` |
| 10, 11 | bootloader, little endian |
| 12, 13 | vendor id, little endian (`1c 1b`) |
| 14, 15 | product id. ckb-next reads it **little endian** (`3d 1b`, `49 1b`); OpenRGB reads the two bytes of a keyboard as big endian (and those of a mousepad as little endian). **They disagree**. The recordings of seven other keyboards in the notes, the SCIMITAR RGB's answer, and the real K70 RGB MK.2 answer in [#503](https://github.com/hex-dump/perihub/issues/503) (`49 1b` for `1b49`) are all little endian; PeriHub still accepts either order and shows the raw bytes in the test report |
| 16 | polling interval in milliseconds (1, 2, 4 or 8) |
| 20 | kind: `c0` keyboard, `c1` mouse, `c2` mousepad or stand **(both)** |
| 23 | physical layout of a keyboard (ANSI, ISO, ABNT, JIS, Dubeolsik) **(both)**, which ckb-next says **the K55 cannot report**: PeriHub does not read it there. On the other keyboards: `00` ANSI, `01` ISO, `02` ABNT, `03` JIS, `04` Dubeolsik **(both)**; the recordings have `00` on US keyboards, `01` on a UK and a German one, `02` on a Brazilian and `03` on a Japanese one |

PeriHub keeps the page read-only, with the reason, if the vendor is not Corsair, the product is not the one of its USB id
(`1b3d` or `1b49`, in either order), or the kind is not a keyboard.

### Taking control without losing the keys (`07 04 02` and field `40`)

`07 04 02` hands the special functions to a program, and it does more than its name says: **on its own it can leave a keyboard
that types nothing**. What the sources show, from tests on hardware:

- OpenRGB once sent `07 04 02` to every keyboard of this protocol without anything else for the keys. The owner of a K95
  Platinum could set the colours, but the keyboard typed nothing until it was plugged in again (OpenRGB issue 334, June 2020);
  the packet was then removed for keyboards (commit bd4f3728) until it could be sent with the key input table.
- With the table, the keys in it type and the keys missing from it do not: on a UK and a German K95 Platinum the keys left out
  of OpenRGB's table (F12, `#` and `\`) were dead while OpenRGB ran, and typed once their ids were added, as iCUE's own
  packets have them (OpenRGB issues 1347 and 2351).
- With the table a K70 RGB MK.2 types in software mode (OpenRGB issue 3247; ckb-next issue 196).

The **key input table** is `07 40 N 00`, then `N` pairs of a key id and an action, at most 30 pairs in a packet **(both)**. The
action is a set of bits: `80` the normal HID event, `40` Corsair's own event, `c0` both **(both)**. The program chooses it for every
key; there is no read.

- **The ids are not those of the LEDs.** They are ckb-next's own numbering of the keys (its key index): 0 is Esc, 1 to 11 are F1 to F11,
  `48` is F12, 70 is profile switch, 71 is brightness, 96 is Windows lock, 97 to 101 are mute, stop, previous, play and
  next, 120 to 129 are G1 to G10, and 130 and 131 are the volume wheel up and down.
- Because all 152 ids (0 to 151) receive `c0` (`80` normal HID | `40` Corsair event), normal typing keys on every
  physical layout, the five media keys (97 to 101) and the volume wheel (130 and 131) continue emitting their standard
  HID keyboard and consumer reports on interface 0 while software lighting is active **(both)**.
- ckb-next sends **every id from 0 to 151** with `c0`, to every keyboard of this protocol: five packets of 30 and one of 2. OpenRGB
  sends 120 ids, with a list of ids to skip for each layout. PeriHub sends ckb-next's: a key left out is a dead key, and an
  id the keyboard does not have changes nothing (ckb-next sends the same 152 to all of them).
- `c0` is what both projects use. `80` alone would do for PeriHub, which does not listen to Corsair's events, but nobody has tried
  it in software mode. With `c0` the keyboard sends each key twice, once as a normal key and once in the vendor collection of
  interface 0, which Windows and Linux ignore. FreeBSD's driver does not, and types each letter twice (OpenRGB issue 3247).

**The order PeriHub sends** is ckb-next's, which leaves the shortest time without a table: `07 04 02`, 30 ms, the six table packets,
then the lighting packet. If any of them fails, PeriHub gives the keyboard back at once.

**What stops working meanwhile:** the keys the keyboard acts on by itself (brightness, Windows lock, and profile keys where there are any) only send an
event to the program, which PeriHub does not use. They work again when the keyboard is given back.

**Giving it back** is `07 04 01`, and the keys are the keyboard's own again: on the FreeBSD computer above, going back to a hardware mode
ended the double letters. ckb-next sends it twice, 30 ms apart, and says that once is not always enough; PeriHub does the same.
PeriHub gives the keyboard back when it is asked to, when a packet fails, when nobody confirms within 20 seconds that the keys still
type, when another program that drives Corsair devices starts, before read-only mode, before an update and when it quits. If it
is killed, the keyboard stays as it is, with its keys typing, until it is unplugged.

### Lighting of the K55 RGB

The K55 RGB has **three zones** (left, middle, right: OpenRGB's names) and no per-key lighting.

1. `07 04 02`: special functions to software **(both)**. ckb-next says this makes the keys that normally act by
   themselves (the brightness and Windows-lock keys; M keys on other keyboards) send events instead. Both code bases
   send it before the lighting on this keyboard, **with the key input table** of the section above. PeriHub 0.13.0 to
   0.18.1 left the table out, so the keys may stop typing while its lighting is on; no test report says either way.
2. `07 05 02 00 03`: lighting to software. The last byte is 3 on keyboards **(both)**. **(notes)**: this turns all the lights off.
   ckb-next waits about 30 ms after the first packet.
3. `07 25 00 00`, then red, green and blue of the left, middle and right zone, one byte each: nine bytes from byte 4 **(both)**.
   One packet sets all three zones, and each later packet replaces them: a zone cannot be set alone, so PeriHub
   remembers what it sent to the others.

Nothing in the sources reads the zones back, so PeriHub cannot show what the keyboard has.

Giving the keyboard back: ckb-next sends `07 05 01` (lighting to hardware: **(notes)** "I can't get anything from it",
perhaps it needs a colour set first) and, when it stops, `07 04 01` twice (special functions to hardware). PeriHub
does the same. Unplugging the keyboard gives it back for certain: nobody has seen it keep
what a program sent. **If the lights do not come back, unplug it and plug it in again**, and tell us in the test report.

## K70 RGB MK.2 (`1b1c:1b49`)

Asked for in [#491](https://github.com/hex-dump/perihub/issues/491) and read in
[#502](https://github.com/hex-dump/perihub/issues/502) and [#503](https://github.com/hex-dump/perihub/issues/503).
ckb-next lists it with the keyboards of this protocol, and OpenRGB drives it with the same code as the K55 RGB, on
interface 1, usage page `ffc2` **(both)**. Interface 1 of the request has that one collection and nothing else (47 bytes
of descriptor: 64 bytes in, 64 out and 64 feature, without a report id), so nothing typed arrives there. The listing in
the notes, of an older firmware (3.12), has the same two interfaces, with a descriptor of 29 bytes on interface 1: too
short for the three reports, so that firmware may have no feature report. PeriHub takes a refused feature report as no
answer.

### Identification (verified in #503)

In [#503](https://github.com/hex-dump/perihub/issues/503) (Windows, PeriHub 0.18.1), the keyboard ignored the interrupt
read and answered the **feature report** query with:

```text
0e 01 00 00 01 01 00 01 24 03 03 03 1c 1b 49 1b 01 01 00 01 c0 ff 40 00 01 00 00 00 02 00 02 02 01 ...
```

This matches the layout above: firmware **3.24** (`24 03`), bootloader **3.03** (`03 03`), vendor `1b1c`, product
`1b49` (little endian), polling interval 1 ms (1000 Hz), kind `c0` (keyboard), physical layout `00` (ANSI). OpenRGB also
notes that this keyboard can return zeros for a few seconds after cold boot before answering validly; PeriHub waits
with changes disabled until a valid identification arrives.

### Session lighting (24-bit colour per channel)

Unlike the first-generation legacy keyboards (original K65, K70, K95, STRAFE non-RGB, which used 3-bit / 9-bit colour
via `07 27`), the K70 RGB MK.2 uses **8-bit per channel (24-bit RGB)** on every firmware: ckb-next treats every model
except those four as full-range, and OpenRGB sends only the 24-bit packets to every keyboard **(both)**.

1. **Enter software mode**: the same order as on the K55 RGB, namely `07 04 02`, 30 ms, the six `07 40` key input table
   packets (ids 0 to 151, action `c0`), `07 05 02 00 03`, 30 ms **(both)**. OpenRGB also sends `07 05 08 00 01` before
   the key table with an uncertain comment; ckb-next identifies `07 05 08` as STRAFE sidelight control and does not send
   it to the K70 RGB MK.2, so PeriHub leaves it out.
2. **Colour stream (`7f`) and channel commit (`07 28`)**: colours are sent one channel at a time in the order **red
   (`01`), green (`02`), blue (`03`)**, with 5 ms between packets **(both; notes)**.
   Each channel consists of three `7f` stream packets followed by one `07 28` commit packet (12 packets per full colour
   update):
   - `7f 01 3c 00` + 60 channel bytes (LED indices `0x00` to `0x3b`, i.e. 0 to 59)
   - `7f 02 3c 00` + 60 channel bytes (LED indices `0x3c` to `0x77`, i.e. 60 to 119)
   - `7f 03 18 00` + 24 channel bytes (LED indices `0x78` to `0x8f`, i.e. 120 to 143; 144 LEDs total)
   - Commit packet: `07 28 <channel> 03 <finish>`, where `<channel>` is `01` (red), `02` (green), `03` (blue), `03` is
     the packet count (3 packets), and `<finish>` is `01` for red and green and `02` for blue (final channel, displays
     the frame) **(both; notes)**.
   - **Packet 3 length (`24` vs `48`)**: OpenRGB sends `0x18` (24 bytes, 144 LEDs total) for the K70 RGB MK.2 and only
     uses `0x30` (48 bytes, 168 LEDs) on the K95 Platinum for its 19-LED lightbar (`0x90` to `0xa2`). ckb-next sends
     `0x30` for all full-range keyboards. Every LED of the K70 RGB MK.2 lies in `0x00..=0x8d` (0 to 141): all typing
     keys across ANSI, ISO, ABNT, JIS and Dubeolsik (`0x00` to `0x8d`), Windows lock (`0x08`), mute (`0x14`), stop
     (`0x20`), previous (`0x2c`), play/pause (`0x38`), next (`0x44`), profile switch (`0x7d`), brightness (`0x89`), and
     the two Corsair logo LEDs at `0x2f` (left / `m3`) and `0x3b` (right / `g11`) **(both)**. The volume roller has no
     LED of its own. PeriHub therefore uses 24 bytes (`0x18`, 144 LEDs) in packet 3.
3. **No keep-alive**: unlike Bragi devices, legacy NXP keyboards hold the last committed software colour until another
   frame is sent, hardware mode is restored, or the keyboard is unplugged **(both)**.
4. **Giving the keyboard back**: `07 05 01` (lighting to hardware), 30 ms, then `07 04 01` twice, 30 ms apart (special
   functions and lighting back to hardware), as in the section above **(both)**.

### What PeriHub sends to the K70 RGB MK.2

Everything the driver may send is the list `FULL_RANGE_COMMANDS` of the module, and `Io` refuses every other packet:
the identification (`0e 01`), the two switches in both directions (`07 04 02`/`01`, `07 05 02 00 03`/`01`), the key input
table (`07 40` of 30 and 2 pairs), the three `7f` stream packets (`01/3c`, `02/3c`, `03/18`), and the three `07 28`
channel commits. Nothing is stored in the keyboard's memory. PeriHub offers one colour for the whole keyboard (all 144
LEDs set to that colour, lighting every key and both logo LEDs) and "Who controls the lighting", behind the No warranty
box, refusing while iCUE or another Corsair program runs, with the 15-second confirmation (20-second fallback in the
core) and automatic handback on error, timeout, tray menu, read-only mode, update or exit.

### Left out on the K70 RGB MK.2, and why

- **Per-key colours**: left out until whole-keyboard lighting and key/media/wheel behaviour are confirmed on real
  hardware. No source reads software colours back, and OpenRGB and ckb-next differ on several non-ANSI key LED indices
  (OpenRGB omits JIS/ABNT extras such as `yen`, `ro`, `muhenkan`, `henkan`, `katahira`).
- **Sidelight packet (`07 05 08`)**: STRAFE sidelighting in ckb-next; omitted.
- **Polling rate (`07 0a`)**: ckb-next lists this keyboard among those that take it, but the field is write-only and
  ckb-next warns that the keyboard can keep an invalid value. The polling interval is read and shown.
- **Hardware profiles and built-in effects stored in the keyboard** (`07 14`, `07 17`): ckb-next lists this keyboard as
  using file-based hardware profiles it does not support yet, and OpenRGB's hardware effects write directly to flash
  with no read-back. Never sent.
- **Key remapping and macros**: as for the K55 RGB below.
- **Resets (`07 02`), firmware update (`07 0c`, `07 0d`), 9-bit colour (`07 27`), K55 zones (`07 25`)**: never sent.

## What PeriHub sends to the K55 RGB

Everything the driver may send is the list `COMMANDS` of the module, and the connection refuses any other packet:
the identification, the two switches in both directions, the key input table and the zone colours. Nothing is stored in the keyboard: it
has no hardware profile (ckb-next lists the K55 among the keyboards without one), so there is nothing to back up or
undo, and the page sends its three colours and the choice "Who controls the lighting" one at a time, under the warning
of every setting that cannot be read back. Before the first one PeriHub asks for the No warranty box, and then to confirm that the keys
still type.

## Left out on the K55 RGB, and why

- **G keys (G1 to G6) and macros.** The keyboard has no memory for them: with iCUE they are macros run by the computer, so
  PeriHub would have to run them (the software macros of the app) from the keyboard's key events. What the sources give:
  the six keys have the ids 120 to 125 in the key input table (ckb-next's key map; `0a`, `16`, `22`, `2e`, `3a` and `46`, which this
  page gave before, are the ids of their LEDs); a key sends an event of its own only with the `40` bit in that table; and the Corsair events are 64-byte input reports with id 3
  whose bytes after the id are a bitmap, one bit per key id (ckb-next). Those reports are not on the control interface but on
  interface 0 (the `ffc0/0002` collection of the request), which PeriHub does not open because it also carries what is
  typed. No capture of a K55 shows any of it: it is described, not
  implemented. A tester's capture of iCUE assigning a macro to a G key would settle it.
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
  key or 9-bit ones, and nobody has asked for them yet. The K70 RGB MK.2 has its own section above.

## Cautions for the first tester

- Both sources send the special-function switch (`07 04 02`) before the lighting, and nothing says the K55's lighting works without
  it. It takes the brightness and lock keys away from the keyboard until it is given back, and it is why PeriHub asks, with a
  countdown, whether the keys still type. **If they do not, wait for the countdown to end, or unplug the keyboard and plug it in again.**
- Another program that drives the keyboard (iCUE, ckb-next, OpenRGB) should be closed first: two programs sending to
  the same keyboard get in each other's way.
