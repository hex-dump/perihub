# Logitech PRO K/DA keyboard on its cable

How PeriHub reads and changes the Logitech PRO K/DA (`046d:c339`, the same id as the G PRO mechanical keyboard in
g810-led and OpenRGB) on its USB cable. It speaks Logitech's HID++ 2.0 on a vendor collection of its own. The code is
`crates/perihub-core/src/peripheral/logitech_pro_kda.rs`, written from this page alone. The keyboard ships as
experimental. The first test report of [issue #40](https://github.com/hex-dump/perihub/issues/40) (a test build,
Windows, 2026-11-29) showed that everything PeriHub read matched this page except one answer, described under
"0x8070 colour LED effects" below; `crates/perihub-core/tests/fixtures/transcripts/logitech-pro-kda.json` replays it.
The second (2026-11-30), after the tester tried every change, showed two effects that did not do what this page
expected, starlight and the colours per key (see "Starlight on the K/DA" and "0x8080 per-key lighting");
`logitech-pro-kda-effects.json` replays its readings.

The Windows transcript from [#365](https://github.com/hex-dump/perihub/issues/365) has the same USB ID and firmware
as #40, but feature `0x0005` returns `PRO Gaming Keyboard`. PeriHub uses that exact name for this variant.
The report rate read returned 1 ms (1000 Hz). The tester disputed the rate, so the actual rate remains unconfirmed.

The Windows transcript from [#393](https://github.com/hex-dump/perihub/issues/393) is a third keyboard with this id and
firmware: `0x0005` returns `PRO League of Legends`, which PeriHub shows as its name, and `0x4540` returns `0x37` (see
[keyboard-layouts.md](keyboard-layouts.md)). `logitech-pro-league-of-legends.json` replays it.

## Sources

- **The keyboard itself** ([issue #40](https://github.com/hex-dump/perihub/issues/40), PeriHub test builds on Windows,
  2026-11): its HID collections, HID++ 4.2 at device index `ff` on `ff43/0602`, firmware U1 13.04.0019 and BOT
  14.00.c4b1, its feature table in order, the polling rates (1, 2, 4 and 8 ms), and its two zones of `8070` with the
  effects each lists. Everything marked **(K/DA)**.
- **Logitech's own specifications**, from its public HID++ folder on Google Drive, read from the copy kept in
  [logirgb](https://github.com/mevdschee/logirgb) (MIT, commit ac77dbb, `research/drive-download.zip`): "x8070 - Color
  LED Effects" version 7, "x8060 - Report Rate" version 0, "x4522 - Disable Keys By Usage" version 0, "x40A2 Fn
  Inversion" (legacy), and the HID++ 2.0 draft of 2012-06-04 (the report layout and the error codes).
- **g810-led** (GPL-3.0, commit of master in 2026-11, `src/classes/Keyboard.cpp` and `Keyboard.h`), whose authors
  drove these keyboards on real hardware and list `046d:c339` as the G PRO: facts only. The feature indexes it sends
  to this keyboard, the per-key packet, the "commit", the effect packet with its storage byte, the startup effect.
- **OpenRGB** (GPL-2.0-or-later, master of 2026-11, `Controllers/LogitechController/LogitechHIDPP20Controller/`), its
  unified HID++ 2.0 controller and its merge requests 3360, 3485, 3547 and 3761, tested by users on the G810, G910,
  G410, G512 and G513: facts only. The read functions of `8080`, the very long report on the second collection, the
  key types, the keys of the G PRO (no numpad), that the per-key frame is written without taking the lights over
  first, and that these keyboards ignore the intensity byte of the effects. OpenRGB says its walk of `8080` matches
  what the official application sends; PeriHub takes from it only the bytes and the answers seen on hardware.
- **Solaar** (GPL-2.0, master of 2026-11, `lib/logitech_receiver/hidpp20_constants.py`, `hidpp20.py` and
  `settings_templates.py`): facts only. The names of features, how it reads `40a2` and `8060`, that it reads a zone's
  effect with function 14 and sets it with function 3 without the persistence byte.
- No decompiled Logitech software was used, nor any project that took facts from one (OpenLogi is left out, as on the
  other Logitech pages).

What comes from one source only is marked **unconfirmed**. The test report carries every request and answer.

## The collections

Interface 1 has `0001/0006` (a keyboard), `000c/0001` (media keys), `ff43/0602` (HID++ long reports, id `11`, 20 bytes)
and `ff43/0604` (very long reports, id `12`, 64 bytes) **(K/DA)**. PeriHub opens `0602` for every request, and also
`0604` on Windows, where each collection has a path of its own: the per-key colours go out as very long reports, and
the keyboard answers `8080` function 2 with one. Answers are read from both. Nothing that is typed reaches either
collection on Windows. On Linux one hidraw node holds the whole interface, typing included, so PeriHub does not open
the keyboard there and the udev rule leaves it closed.

## Requests

A request is `11` (or `12`), `ff` (the device index of a device on its own cable), the feature index, the function in
the high four bits and a software id in the low four (PeriHub sends `a`), then the parameters. An error answer is
`11 ff ff`, the feature index, the function byte, then the error code (2 invalid argument, 5 not allowed, 7 invalid
function, 8 busy…).

## The feature table

The keyboard lists, from index 1 **(K/DA)**:

| Index | Feature | What it is | What PeriHub does |
|---|---|---|---|
| `01` | `0001` | feature set | reads the table |
| `02` | `0003` | device information | reads the firmware (function 1) |
| `03` | `4522` | disable keys by usage: the keys game mode turns off | function 0 read; functions 1–3 sent on request (below) |
| `04` | `0005` | device name and type | reads the name |
| `05` | `1e00` | "enable hidden features" (Solaar's name), hidden | never called |
| `06` | `4540` | keyboard layout | reads it |
| `07` | `1eb0` | no public source names it; hidden and internal | never called |
| `08` | `8060` | report rate | reads and changes it |
| `09` | `00c2` | "DFU control, signed" (Solaar's name): firmware updates | never called |
| `0a` | `1801` | no public source names it; hidden and internal | never called |
| `0b` | `1802` | "device reset" (Solaar's name), hidden and internal | never called |
| `0c` | `8080` | per-key lighting | reads and changes it |
| `0d` | `8070` | colour LED effects | reads and changes it |
| `0e` | `1821` | no public source names it | never called |
| `0f` | `1bc0` | "report HID usage" (Solaar's name); no source says what it does | never called |
| `10` | `1806` | "configurable device properties" (Solaar's name), hidden and internal | never called |
| `11` | `40a2` | Fn inversion | reads and changes it |

g810-led sends the per-key colours to index `0c` and the effects to `0d` on the G PRO, as the table above says. PeriHub
knows these indexes ahead (its list of commands is fixed before anything is read), so it asks the root (feature index
0, function 0, the feature id as parameter) where each feature is: if the keyboard lists one of them at another index,
the page is read-only with the reason.

## 0x8060 report rate

Function 0: byte 0 is a bitmask of the rates offered, bit *n* = *n*+1 ms (1, 2, 4 and 8 ms on the K/DA, `8b` **(K/DA)**). Function
1: byte 0 is the rate in use, in ms. Function 2 with byte 0 = the rate in ms sets it; Logitech says it is accepted
"only in host mode" and refused with error 2 otherwise. The keyboard has no onboard profiles, so what host mode
means here is not known: a refusal shows on the page. Whether the keyboard keeps the rate after it is unplugged is not
known either: PeriHub reads it back and undoes it like any change.

## 0x40a2 Fn inversion

Function 0: byte 0 bit 0 is the state (1: the F keys do their special function alone and need Fn to type F1–F12), byte
1 bit 0 the default (Logitech's legacy specification; Solaar reads it the same way). Function 1 with byte 0 = 0 or 1
sets it, and answers like function 0. PeriHub reads it back with function 0.

## 0x4522 game mode: the keys it turns off

Logitech's specification:

| Function | Parameters | What it does |
|---|---|---|
| 0 capabilities | none | byte 0: how many keys may be turned off at most |
| 1 disable keys | HID usages of the keyboard page, ended by `00` | adds them to the keys turned off |
| 2 enable keys | the same | takes them out of the list |
| 3 enable all keys | none | empties the list |

A keyboard with a game mode switch, it says, turns the keys off only while game mode is on, and keeps the Windows and
Menu keys off whatever is enabled. **No function reads the list back.** The specification also asks a device with
this feature for "reset policy #3" and the configuration change feature `0020`, which is what a host needs to send
settings again after the device forgets them: PeriHub reads that as the list not being kept after a reset or an unplug
(**unconfirmed**; the K/DA lists no `0020`). So PeriHub offers these as settings that are only sent, under the
warning of a setting it cannot check: "turn off in game mode" (function 1 with one key), "turn back on" (function 2
with one key) and "turn every key back on" (function 3), which always brings the list back to empty.

## 0x8070 colour LED effects

| Function | Parameters | Reply | Kind |
|---|---|---|---|
| 0 info | none | byte 0 zones, 1–2 non-volatile capabilities, 3–4 extended capabilities | read |
| 1 zone info | zone | 0 zone, 1–2 location (1 keys, 2 logo), 3 number of effects, 4 persistency capabilities | read |
| 2 effect info | zone, effect index | 0 zone, 1 index, 2–3 effect id, 4–5 capabilities, 6–7 period unit | read |
| 3 set effect | zone, effect **index**, ten parameters, persistence | – | change (below) |
| 4 non-volatile setting | capability (2 bytes) | 0–1 capability, 2 state | read |
| 5 set non-volatile setting | capability, state | – | **stored at once** |
| 14 zone effect | zone, persistence (0 the effect playing, in RAM; 1 the one saved) | 0 zone, 1 effect index, 2–11 the ten parameters | read, if extended capability `0001` is set (version 2 on; the persistence byte from version 3) |

**Observed on the K/DA (issue #40): function 14 with persistence 1 (the saved effect) is answered with HID++ error 4,
HW_ERROR** (`11 ff ff 0d ea 04` to `11 ff 0d ea 00 01`), while function 14 with persistence 0 (the effect playing)
is answered (zone 0 reads as effect 0, off). So the K/DA reports extended capability `0001` (`0007` in all) and
`8070` version 5, which by Logitech's specification means function 14 reads the saved effect too, and it does not.
PeriHub therefore takes an error answer to any read it can do without (this one, the startup effect, the polling rate,
the Fn inversion, the name, the layout, the colours per key…) as "not supported" for that read alone: the page keeps
everything else and lists the read under "Not read". When the saved effect cannot be read back, PeriHub does not offer
**Save to memory** (it checks every save by reading it back) nor the startup effect, which only a save changes;
**Apply** and the other settings stay. Whether a save would work anyway is not known: nothing was sent.

The K/DA has `8070` version 5, zone 0 at location 1 (the keys) with effects 0, 1, 10, 3, 4, 5 and zone 1 at location 2
(the logo) with 0, 1, 10, 3 **(K/DA)**. Never sent: 6 and 15 (the LED calibration made in the factory), 7 and 8 (who
drives the lights: OpenRGB writes per-key colours on these keyboards without taking them, and setting it is not
needed for function 3), 9, 10 (clears a zone's settings back to "default mode"), 11, 13, and function 5 for anything
but the startup effect: capability `0002` (demo mode) leaves the keyboard without HID and HID++, `0004` is a user demo.

**The persistence byte of function 3** (byte 12 of the parameters, byte 16 of the report): 0 the effect plays until
the keyboard is turned off (RAM), 1 it is also saved, 2 it is only saved (EEPROM). Logitech added it in version 2.
g810-led sends 0 or, for "user-stored lighting", 1 to the G PRO; Solaar sends none (so 0). PeriHub sends 0 for
**Apply** and 1 for **Save to memory**, then reads the saved effect back with function 14 and persistence 1, zone by
zone. Saving is offered only when the keyboard reports function 14 (extended capability `0001`) and `8070` version 3
or newer.

**Effects** (Logitech's table; parameter *n* is byte *n*+1 of the request, after the zone and the effect index):

| Id | Effect | Parameters |
|---|---|---|
| 0 | off | none |
| 1 | fixed colour | 1–3 colour; 4: 0 default, 1 ramp, 2 at once |
| 3 | colour cycle | 6–7 period in ms (high byte first), 8 intensity (0 default) |
| 4 | colour wave | 1–3 start colour, 4–6 stop colour, 7 period low byte, 8 direction, 9 intensity, 10 period high byte |
| 5 | starlight | 1–3 the sky's colour, 4–6 the stars' colour (7–10 left blank: see "Starlight on the K/DA") |
| 10 | breathing | 1–3 colour, 4–5 period (high byte first), 6 waveform (0 default), 7 intensity |

Wave directions: 0 the keyboard's default, 1 horizontal, 2 vertical, 3 from the centre out, 4 inward, 5 outward, 6 the
other way horizontally, 7 the other way vertically, 8 to the centre. An effect's capabilities say which it has (`0020`
horizontal, `0040` vertical, `0080` centre out, `0100` inward, `0200` outward, `0400` and `0800` the reverse ones,
`1000` to the centre); 0 means the "Raptor" set: horizontal, vertical, centre out. A period should be a multiple of
the effect's period unit (function 2, bytes 6–7). g810-led's effects for the G PRO use the same bytes (it numbers
effects by their index, which on the K/DA lines up: 0 off, 1 fixed, 2 breathing, 3 cycle, 4 wave, 5 what it calls
ripple and Logitech starlight) and sends intensity 100 for the wave; OpenRGB found the intensity ignored on the G810
and G910. PeriHub sends 0 (the default) for the intensity, 100 for the wave as g810-led does, black start and stop
colours for the wave (a rainbow), and keeps the parameters it does not show (the ramp byte, the waveform) as the
keyboard reported them while the effect stays the same. A wave on the logo: the K/DA's logo zone lists none.

**Starlight on the K/DA.** What is known, apart from what is not:

- *Logitech's table* (0x8070 version 7, and 0x8071 version 4 the same): parameters 1–3 are the sky's colour, 4–6 the
  stars' colour, 7–10 are left blank. Nothing public describes the number of stars the official application offers.
- *g810-led* sends effect index 5 to the G PRO (it calls it "ripple") with no colour, no period and **100 in parameter
  9** (the same byte as the wave's intensity); its code notes that this index gives "a star-like effect" on the G410
  and G810.
- *Observed on the K/DA* (issue #40, second report): PeriHub sent index 5 with the sky, the stars and parameters 7–10
  at 0; the keyboard answered, and its lights stayed frozen as the effect before had left them. The colours per key
  sent after it stayed too (they do not after any other effect): the effect drew nothing.
- *What PeriHub sends since* (**unconfirmed**): the sky and the stars where Logitech puts them, and parameter 9 at 100
  as g810-led does. Parameters 7, 8 and 10, and parameter 9 when the keyboard reports a starlight with another value
  than 0 there (one the official application set), are sent back as read. If the keyboard still freezes, the byte
  that gives the stars is elsewhere, and only a recording of what the official application sends can tell which.
- On the page the zone's colour is the stars' colour; the sky is a setting of its own ("Keys: Starlight, colour of
  the sky"), one of ten colours (a setting holds a number), or the sky the keyboard reported when it is none of them.

**The startup effect** is non-volatile capability `0001`: state 0 "no change (on)", 1 on, 2 off (function 4 reads it,
function 5 `00 01` state sets it). g810-led sends the same to the G PRO (`0d 5a 00 01` with 1 or 2) and notes that on
the G PRO, 1 brings back the user-stored effect at startup. It is stored at once, so PeriHub sends it only with
**Save to memory** (No warranty box, backup, read-back, undo), and only when function 0 lists the capability.

## 0x8080 per-key lighting

No Logitech document: OpenRGB (reads and writes) and g810-led (writes) agree on the writes; the reads are OpenRGB's
alone (**unconfirmed**).

| Function | Parameters | Reply | Kind |
|---|---|---|---|
| 0 info | none | 0–1 key types (bitmask), 3–4 number of key types, 5–6 most keys | read |
| 1 key type info | key type (2 bytes) | 0–1 keys of that type | read |
| 2 key colours | key type (2), first entry (2), persistence 0 | a very long report: 4 bytes, then up to 14 entries `key r g b`, key 0 = empty | read |
| 3 set key colours | key type (2), count (2), up to 14 `key r g b` | – | change, sent as a very long report on `0604` |
| 5 commit | none | – | change: the colours show only after it |

Key types: `0001` the keyboard's keys, by HID usage (A = `04`, left Ctrl = `e0`), `0002` media keys, `0004` G keys,
`0008` buttons, `0010` the logo (key 1), `0040` the indicators (OpenRGB on the G PRO: 1 the lighting key, 2 game mode,
3 Caps Lock, 4 Scroll Lock). The G PRO has no numpad and no media keys with their own light. g810-led sends the same
packet (`00 type 00 count`, then the keys) and its commit (`0c 5a`); OpenRGB waits for each write's answer before the
next (its G513 lost writes sent back to back) and then commits. Each write is answered on `0602`.

PeriHub reads the keys and their colours with functions 0, 1 and 2 when it connects, and again after it sent colours
(its read-back). It sends every key in each frame and the logo zone's effect after it.

**The keys' effect paints over the colours per key** (observed on the K/DA, issue #40, second report): a frame sent
while the keys played an effect showed for a moment, then the effect came back; after the frozen starlight (above) it
stayed. OpenRGB's HID++ 2.0 controller notes, for the G810, that the full sequence before per-key colours is the host
mode, taking the lights over (0x8070 function 8 with 1, 1), then each zone's effect set to off; it sends none of it to
these keyboards, because a part of it alone broke the per-key colours of the G810. And in both reports the K/DA read
at connection with its keys' zone at effect index 0 (off) and no parameters, while function 2 read colours in the
per-key buffer (whether the keys showed them is not known). So, when the keys start
showing colours per key, PeriHub first sets the keys' zone to its "off" effect (0x8070 function 3, effect index of id
0, no parameters, persistence 0: for the session, nothing stored), then sends the frame and the commit
(**unconfirmed**: that "off" leaves the frame on is what the next test report should show). It does not do it again
for the next frames while the keys show them. The keyboard cannot say which of the two it shows: PeriHub shows
"Colours per key" as the keys' effect while the keys' zone reads effect "off" after PeriHub sent a frame, and the
effect it reads otherwise (one something else set). Not sent: the host mode and 0x8070 function 8 of OpenRGB's
sequence; they are the next step only if "off" alone is not enough.
Whether the keyboard keeps the colours after it is unplugged is not known: g810-led sends its profile again every time
the keyboard is plugged in, so PeriHub takes it that it does not, and never offers to save them.

## 0x4540 layout

Function 0, byte 0. The codes PeriHub names are in [keyboard-layouts.md](keyboard-layouts.md). The K/DA answers `01` **(K/DA)**, and its tester confirmed the keyboard is US ANSI (issue #40). Solaar reads 1 as ANSI, but the German G915 X LS of issue #30
answers 4 where Solaar says AZERTY, so PeriHub names the code only once a test report says which keyboard gave it.

## What the next test report should show

From the person who tries it: whether the colours per key now stay (after a wave, a colour cycle, a fixed colour);
whether starlight now shows stars, and how the sky and the stars' colours come out; and whether "Off" on the keys
turns them dark or shows the colours per key (both reports read the keys at "off" at connection, with colours in
the per-key buffer). If starlight still freezes, a recording of the official application setting it (two different
numbers of stars) would show which byte it needs.
