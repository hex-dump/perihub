# Corsair legacy protocol, keyboards (K55 RGB, K70 RGB MK.2, K95 RGB): what PeriHub relies on

This page describes, in our own words, the facts about the older protocol that Corsair keyboards, mice and mousepads
spoke before the Bragi generation ([corsair-bragi.md](corsair-bragi.md)), as far as the **K55 RGB** (`1b1c:1b3d`), the
**K70 RGB MK.2** (`1b1c:1b49`, only read: [its own section](#k70-rgb-mk2-1b1c1b49-read-only)) and the
**K95 RGB** (`1b1c:1b11`, only read: [its own section](#k95-rgb-1b1c1b11-read-only)) need it. PeriHub's code
(`crates/perihub-core/src/peripheral/corsair_legacy.rs`) is written from this page only. No code from other projects was
copied or translated.

Sources (read only, for the protocol facts; none of them was run):

- [corsair-protocol](https://github.com/ckb-next/corsair-protocol) by the ckb-next project (CC BY-SA 4.0, a protocol
  description, not code): the command and field bytes, the identification answer, the two switches; its recordings of
  the answers of other keyboards (`sniffs`) and the `lsusb` listing of a K70 RGB MK.2 with release number `0x0312`. Facts
  only; nothing of its text is reproduced here.
- [ckb-next](https://github.com/ckb-next/ckb-next) (GPL-2.0-only), its daemon (`src/daemon`): the K55's lighting
  packet, the activation order, where the identification holds the firmware and the polling interval, that the K55
  cannot report its layout and has no hardware profile, the key ids of its G keys; the id of the K70 RGB MK.2, and that
  it belongs to this protocol and not to Bragi (`usb.h`, commit e22eaf2).
- [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL-2.0-or-later), its Corsair peripheral driver: the detection
  of the K55 RGB (interface 1, usage page `ffc2`), the same lighting packet and activation order, the fallback that
  reads the identification as a feature report, the three zones' names; the detection of the K70 RGB MK.2 (the same
  interface and usage page) and how it answers after being plugged in (commit a4d6ce2).
- The device request [#255](https://github.com/hex-dump/perihub/issues/255): the K55 RGB's USB interfaces and report
  descriptors, as PeriHub 0.11.1 read them on Windows (bcdDevice `0x3009`, iCUE).
- The device request [#491](https://github.com/hex-dump/perihub/issues/491): the same of a K70 RGB MK.2, read by PeriHub
  0.18.0 on Windows (bcdDevice `0x0324`).
- The device request [#645](https://github.com/hex-dump/perihub/issues/645): the USB interfaces and report descriptors of
  a K95 RGB (`1b1c:1b11`), read by PeriHub 0.20.0 on Linux (bcdDevice `0x0308`), and its real-hardware read-only test
  report from PeriHub 0.21.0 on Linux (`feature_get` answer for `0e 01`, saved as
  `crates/perihub-core/tests/fixtures/transcripts/corsair-k95-rgb.json`).
- For the K95 RGB (`1b1c:1b11`), from ckb-next (`src/daemon/usb.h`, `FIRMWARE.unsigned`): its product id (`0x1b11`,
  distinct from the older non-RGB K95 `0x1b08`, the K95 PLATINUM `0x1b2d` and the K95 PLATINUM XT `0x1b89`), that it
  uses this older protocol rather than Bragi, is not in the file-based hardware-save or adjustable-polling-rate sets,
  uses 9-bit rather than 24-bit per-key colour, requires an unclean exit workaround for Linux `usbhid`, and has firmware
  `3.08` (`K95 RGB_App_v308.bin`). From `corsair-protocol` (`lsusb/1b1c/1b11/0130` and `0205`): the USB interface layouts
  of its earlier firmware revisions (`1.30` and `2.05`). From OpenRGB (`CorsairPeripheralControllerDetect.cpp`): its
  detection on interface 1, usage page `ffc2`.

Nothing here was verified on a K55 RGB or a K70 RGB MK.2 by PeriHub yet. Facts both code bases agree on are marked
**(both)**, facts from one only are marked with it, and facts from ckb-next's notes are marked **(notes)**.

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
| `7f` | a stream of up to 60 data bytes per packet (the full-keyboard colours, firmware): **not used by the K55 and not sent** |

Byte 1 is the field. The ones this page needs:

| Field | Name | |
|---|---|---|
| `01` | identification | read |
| `04` | special functions: `01` the keyboard handles its own keys, `02` PeriHub or another program does | write |
| `05` | lighting: `01` hardware, `02` software | write |
| `25` | the K55's three zone colours | write |
| `40` | the key input table: which kind of event each key sends | write |

### Identification (`0e 01`)

Bytes of the 64-byte answer, counted without a report id **(notes: layout; ckb-next: parsing)**:

| Bytes | Meaning |
|---|---|
| 0, 1 | `0e 01`, the request echoed |
| 8, 9 | firmware, little endian: `08 30` is **30.08**, the name of Corsair's update file for the K55 RGB (`K55_App_v3008`, listed by ckb-next); the keyboard of #255 has release number `0x3009` |
| 10, 11 | bootloader, little endian |
| 12, 13 | vendor id, little endian (`1c 1b`) |
| 14, 15 | product id. ckb-next reads it **little endian** (`3d 1b`); OpenRGB reads the two bytes of a keyboard as big endian (and those of a mousepad as little endian). **They disagree**. The recordings of seven other keyboards in the notes (such as `4f 1b` for the K68, `1b4f`) and the SCIMITAR RGB's are all little endian; nobody has recorded a K55's or a K70 RGB MK.2's answer, so PeriHub accepts either order, and shows the raw bytes of the answer in the test report |
| 16 | polling interval in milliseconds (1, 2, 4 or 8) |
| 20 | kind: `c0` keyboard, `c1` mouse, `c2` mousepad or stand **(both)** |
| 23 | physical layout of a keyboard (ANSI, ISO, ABNT, JIS, Dubeolsik) **(both)**, which ckb-next says **the K55 cannot report**: PeriHub does not read it there. On the other keyboards: `00` ANSI, `01` ISO, `02` ABNT, `03` JIS, `04` Dubeolsik **(both)**; the recordings have `00` on US keyboards, `01` on a UK and a German one, `02` on a Brazilian and `03` on a Japanese one |

PeriHub keeps the page read-only, with the reason, if the vendor is not Corsair, the product is not the one of its USB id
(`1b3d`, `1b49` or `1b11`, in either order), or the kind is not a keyboard.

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
  `48` is F12, 120 to 129 are G1 to G10, 130 and 131 the volume wheel up and down, 97 to 101 mute, stop, previous, play and next.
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

## K70 RGB MK.2 (`1b1c:1b49`), read-only

Asked for in [#491](https://github.com/hex-dump/perihub/issues/491). ckb-next lists it with the keyboards of this protocol, and
OpenRGB drives it with the same code as the K55 RGB, on interface 1, usage page `ffc2` **(both)**. Interface 1 of the request has
that one collection and nothing else (47 bytes of descriptor: 64 bytes in, 64 out and 64 feature, without a report id), so
nothing typed arrives there. The listing in the notes, of an older firmware (3.12), has the same two interfaces, with a
descriptor of 29 bytes on interface 1: too short for the three reports, so that firmware may have no feature report. PeriHub
takes a refused feature report as no answer.

**PeriHub sends it the identification (`0e 01`) and nothing else**, and shows the firmware, the bootloader, the polling interval
and the physical layout. The firmware should read 3.24 on the keyboard of the request, whose release number is `0x0324`.

What is known of its answer:

- Nobody has published one. The recordings of its siblings in the notes have the layout of the table above; the nearest is
  the K68 (`1b4f`).
- **It can be late.** OpenRGB notes that this keyboard gives no answer for some seconds after it is plugged in and the
  computer first talks to it: the first reading gave only zeros, the second was right. PeriHub shows "no answer to the
  identification" meanwhile and asks again by itself; zeros are never taken for an answer.
- **Where it answers is not certain.** ckb-next listens on every interface at once and does not say which one it was.
  OpenRGB opens interface 1 only, waits a second for an input report, then asks with a feature report. PeriHub does the same.
  The SCIMITAR RGB answers on interface 0, in report `0e` ([corsair-legacy-mouse.md](corsair-legacy-mouse.md)), and this
  keyboard has the same collection there. PeriHub does not listen to it: on Linux it shares its node with what is typed. If a
  test report says that the keyboard gave no answer, that is the first thing to look at, and on Windows, where that
  collection has a path of its own, it could be opened by itself.

Left out until an owner tests the reading, and why (the rule for new keyboards is in
[CONTRIBUTING.md](../../CONTRIBUTING.md#new-devices): changes only in a family where a tester has confirmed a keyboard, and
nobody has confirmed one of this protocol):

- **Lighting per key.** Both sources drive it: the two switches as on the K55 RGB, then the colours in `7f` packets, one
  colour channel at a time, each channel closed by a `07 28` packet. Nothing reads them back, OpenRGB sends one more setup
  packet to this keyboard that its notes do not explain (`07 05 08`), and the special-function switch takes the keyboard's own
  keys (brightness, Windows lock) away until it is given back.
- **Polling rate** (`07 0a`): ckb-next lists this keyboard among those that take it. The field can only be written, and
  ckb-next warns that the device also keeps an invalid value.
- **The lighting and profiles stored in the keyboard.** ckb-next puts this keyboard among those that keep them as files, a
  format it does not support yet; no source says how to only read them.
- **Key remapping and macros**: as for the K55 RGB below.

## K95 RGB (`1b1c:1b11`), read-only

Asked for and tested in [#645](https://github.com/hex-dump/perihub/issues/645) (descriptor from PeriHub 0.20.0 on
Linux, `bcdDevice 0x0308`; read-only test report from PeriHub 0.21.0 on Linux x86_64).
ckb-next places `1b1c:1b11` in this older protocol (not Bragi), and OpenRGB detects it on interface 1, usage page
`ffc2` **(both)**. It is distinct from the K95 non-RGB (`1b08`), K95 PLATINUM (`1b2d`) and K95 PLATINUM XT (`1b89`).

### Firmware revisions and Linux interface safety

The USB interface layout of `1b1c:1b11` changes across firmware revisions:

| `bcdDevice` | Source | USB interfaces | Interface 1 contents |
|---|---|---|---|
| `0x0130` (`1.30`) | `corsair-protocol` (`lsusb/1b1c/1b11/0130`) | 4 (`0`..`3`) | Keyboard collection (`0001/0006`, report id `01`, 66 bytes, 21-byte IN endpoint): **carries typing** |
| `0x0205` (`2.05`) | `corsair-protocol` (`lsusb/1b1c/1b11/0205`) | 3 (`0`..`2`) | 112-byte HID descriptor on a 64-byte IN endpoint (descriptor unavailable in the listing; control OUT is on interface 2) |
| `0x0308` (`3.08`) | Request [#645](https://github.com/hex-dump/perihub/issues/645) | 2 (`0`, `1`) | Vendor `ffc2/0004` only (29-byte descriptor, no report id: 64 bytes in, 64 out, 64 feature) |

On firmware `3.08` (`#645`), interface 0 carries the keyboard (`0001/0006`, id `01`), consumer (`000c/0001`, id `02`)
and vendor collections `ffc0/0002` (id `03`) and `ffc2/0003` (id `0e`). Because firmware `1.30` carries typing on
interface 1 and firmware `2.05` has an unverified 112-byte descriptor there, the Linux udev rule
(`packaging/linux/70-perihub.rules`) opens interface 1 of `1b1c:1b11` **only** when `ATTRS{bcdDevice}=="0308"`. Earlier
firmware revisions stay closed on Linux. PeriHub also checks `node_carries_typing` before opening any keyboard node on
Linux.

### What PeriHub sends and leaves out

**PeriHub sends it the identification (`0e 01`) and nothing else**, using the same interrupt-then-feature-report path as
the K70 RGB MK.2, and shows the firmware, bootloader, polling interval and physical layout (byte 23).

Verified on real hardware in [#645](https://github.com/hex-dump/perihub/issues/645) (PeriHub 0.21.0 on Linux x86_64,
`bcdDevice 0x0308`, replay fixture `crates/perihub-core/tests/fixtures/transcripts/corsair-k95-rgb.json`):

- After `write` (`00 0e 01`, 65 bytes) received no interrupt answer, the keyboard answered via `feature_get` (report
  ID `0`, 65 bytes):
  `00 0e 01 00 00 01 01 00 01 08 03 11 00 1c 1b 11 1b 01 01 03 06 c0 ff 40 01 03 00 00 00 02 44` (zero-padded to 65
  bytes).
- Decoded fields: firmware `08 03` (`3.08`, matching `bcdDevice 0x0308`), bootloader `11 00` (`0.11`), vendor `1c 1b`
  (`1b1c`), product ID bytes 14-15 `11 1b` (little-endian `0x1b11`, matching ckb-next), polling interval `01` (`1 ms`,
  `1000 Hz`), kind `c0` (keyboard), physical layout `01` (ISO, matching system layout `se`).
- The driver still accepts the product ID in either byte order (shared helper with the K55 RGB and K70 RGB MK.2).
- In the report, `answers` and `checks` were empty (`{}`). The tester noted that PeriHub's generic Nordic 100% keyboard
  drawing omits the media buttons, M1-M3 and MR profile buttons, 18 G-buttons, brightness button and Windows-lock
  button, and shows no lighting effects (expected while the device is read-only).

Left out (read-only):

- No tester has confirmed any write command on a keyboard of this older protocol (the K70 RGB MK.2 report in #599 and
  the K95 RGB report in #645 cover read-only identification only). Under
  [CONTRIBUTING.md](../../CONTRIBUTING.md#new-devices), a new keyboard of this family stays read-only.
- **Per-key lighting (`7f` stream):** uses 9-bit colours per key (not in ckb-next's `IS_FULLRANGE`), has no read-back,
  and requires the special-function switch (`07 04 02`) and key input table. ckb-next also marks this model with
  `NEEDS_UNCLEAN_EXIT` for Linux `usbhid`.
- **Polling rate (`07 0a`):** ckb-next does not list `1b11` in `SUPPORTS_ADJRATE`; the interval is only read.
- **Onboard profiles, key remapping and macros:** not in ckb-next's `USES_FILE_HWSAVE`; no source documents a safe
  read-only layout for them. The reporter notes in #645 that onboard profiles only store lighting while iCUE stores
  local profiles for lighting, remapping and macros.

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
- **Other legacy Corsair keyboards** (K70 RGB, STRAFE and others): they use the 7f stream with 24-bit colours per
  key or 9-bit ones, and nobody has asked for them yet. The K70 RGB MK.2 and K95 RGB have their own sections above.

## Cautions for the first tester

- Both sources send the special-function switch (`07 04 02`) before the lighting, and nothing says the K55's lighting works without
  it. It takes the brightness and lock keys away from the keyboard until it is given back, and it is why PeriHub asks, with a
  countdown, whether the keys still type. **If they do not, wait for the countdown to end, or unplug the keyboard and plug it in again.**
- Another program that drives the keyboard (iCUE, ckb-next, OpenRGB) should be closed first: two programs sending to
  the same keyboard get in each other's way.
