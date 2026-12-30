# Logitech keyboards: lighting through HID++ 2.0 features

What PeriHub reads of the lighting of a Logitech HID++ 2.0 device it knows only by its features (see
`UnsupportedDevice` in `crates/perihub-core/src/hidpp/receiver.rs`), and what it sends when it drives a
keyboard's lights in host mode (experimental, see below). The first one is the **G915 X LS**
keyboard behind a LIGHTSPEED receiver c547 ([issue #30](https://github.com/hex-dump/perihub/issues/30)):
firmware MPK 26.00.0012, HID++ 4.2, with features 8071 v4, 8081 v0, 8040 v0, 8101 v0, 4523 v1, 4540 v1,
1b05 v1, 1b10 v0 and 8051 v0. The G515 LS TKL has the same set (see below, issue #253).

**Sources.** Facts only. Logitech's own specifications of the features: "x8071 – RGB Effects" version 4,
"x8081 – Per-Key Lighting" version 0, "x8040 – Brightness Control" version 1 and the HID++ 2.0 draft of
2012-06-04 for the error codes, from Logitech's public HID++ folder on Google Drive, read from the copy kept in
[logirgb](https://github.com/mevdschee/logirgb) (MIT, commit ac77dbb, `research/drive-download.zip`).
[Solaar](https://github.com/pwr-Solaar/Solaar) (GPL-2.0, commit e7304c4c, `lib/logitech_receiver/`:
`settings_templates.py`, `hidpp20.py`, `rgb_power.py`, `notifications.py`, `special_keys.py`, and the G HUB
captures and hardware tests in its pull request 3149). [libratbag](https://github.com/libratbag/libratbag) (MIT,
`src/hidpp20.c`, `src/hidpp20.h`). [logi-ghub-linux](https://github.com/theo-antonescu/logi-ghub-linux) (GPL-2.0,
commit 021f4a2): its notes of a USB capture of G HUB on a G915 X (`docs/g915x-profile-management.md`) and its
tests on a G915 X LS TKL. No code was copied: the Rust in `crates/perihub-core/src/hidpp/lighting.rs` and
`crates/perihub-core/src/hidpp/host.rs` was written from this page. No decompiled Logitech software was used;
OpenLogi was left out because it says it was checked against G HUB by static analysis. What comes from one source
only is marked **unconfirmed**, and the test report carries every reply as it came, so that a tester's report
confirms or corrects it.

Functions are numbered as in the request (`function << 4 | software id` in byte 3). "Read" means the call
changes nothing on the device, not even in RAM. Calls not listed as read are never sent: `READ_ONLY_CALLS`
and `READ_ONLY_GETS` in `crates/perihub-core/src/hidpp/mod.rs` refuse them on a read-only device.

## 0x8040 brightness

| Function | Parameters | Reply | Kind |
|---|---|---|---|
| 0 info | none | bytes 0–1 maximum (big-endian); byte 2 low 4 bits: levels of the brightness key; byte 3 bit 0x04: the lights can be turned off apart from the brightness; bytes 4–5 minimum | read |
| 1 brightness | none | bytes 0–1 brightness now | read |
| 2 set brightness | bytes 0–1, no persistence byte | – | change: kept after a power cycle unless capability bit 0x10 ("transient") is set; the G915 X LS has it clear |
| 3 on/off | none | byte 0 bit 0: on | read |
| 4 set on/off | byte 0: 1 on, 0 off | – | change |

Solaar steps the brightness by halves (maximum, half, quarter… and 0), like the key on the G515. The device
sends event 0 with the new brightness when the key is pressed, and event 1 when the lights go on or off.

## 0x8071 RGB effects

Functions 3, 5 and 7 read or change by their first parameter: **0 reads**, 1 changes.

| Function | Parameters | Reply | Kind |
|---|---|---|---|
| 0 info, device | `ff ff 00` | byte 2 number of zones, 3–4 what the settings can keep (nvCapabilities), 5–6 extCapabilities, 7 multi-zone effects (the specification; libratbag reads 5–6 from the wrong byte) | read |
| 0 info, zone | `zone ff 00` | bytes 2–3 location (1 primary, 2 logo, 3 left side, 4 right side, 5 combined, 6–11 primary 1–6), byte 4 number of effects | read |
| 0 info, effect | `zone effect 00` | bytes 2–3 effect id, 4–5 capabilities, 6–7 the effect's period unit in ms (the specification asks colour cycles and waves to use a multiple of it) | read |
| 1 set effect | zone, effect **index** (not id), 10 bytes of settings, then byte 12: bits 0–1 persistence (0x01 RAM, 0x02 the device's memory, 0x03 both), bits 2–3 power mode (0 full, 1 power save) | – | change; refused (error 5) unless a program has the lights (function 5). PeriHub sends 0x01 only |
| 2, 4, 6 | – | – | never sent |
| 3 startup/shutdown effect | `00` then the effect: `00 01` startup, `00 40` shutdown | bytes 0–2 repeat the request, byte 3 1 on / 2 off, bytes 4–6 and 7–9 two colours | read with 0; with 1 **written to the device's memory** |
| 5 who drives the lights | `00` | byte 1: 0 the device, 3 a program | read with 0; with 1 a program takes the lights over (below) |
| 7 light timers | `00` | bytes 1–2 flags, 3–4 seconds without use before the lights dim, 5–6 seconds from dimming to off; 0xffff never | read with 0; with 1 kept in the device's memory, never sent |
| 8 power mode | `01`, then 1 full, 2 power save, 3 off | – | change; refused unless a program has the power modes (function 5, bit 0x02) |
| 9 shutdown | – | – | never sent: it plays the shutdown effect and takes the device offline (the G915 X LS lists no such function: extCapabilities 0x0004) |
| 14 | – | error 7 (no such function) on 8071 v0 and v4 | never sent |

There is **no function that reads the effect in use**: what the keys show now cannot be read back.

Effect ids as Solaar names them: 0 off, 1 fixed colour, 2 pulse, 3 cycle, 4 wave, 8 startup, 9 demo,
0x0a breathing, 0x0b ripple, 0x0e decomposition, 0x0f signature 1, 0x10 signature 2, 0x15 cycle, 0x16 wave,
0x17 ripple. Older keyboards with 0x8071 v0 (such as the G915, issue #157) list 0x03, 0x04 and 0x0b instead of
0x15, 0x16 and 0x17; PeriHub maps them to the newer ids in its settings and sends the byte layout of the id each
keyboard lists.

**The ten effect bytes of function 1** (the specification's table; offsets from the first of them, which is byte 2
of the request). Periods are milliseconds, big-endian. Intensity: 0 the default (100), else 1–100.

| Id | Effect | Bytes |
|---|---|---|
| 0x00 | off | – |
| 0x01 | fixed colour | 0–2 colour, 3: 0 default, 1 ramp, 2 at once (PeriHub sends 2) |
| 0x0a | breathing | 0–2 colour, 3–4 period, 5 waveform (0 default, 1 sine … 6 exponential), 6 intensity |
| 0x15 | colour cycle | 1 saturation, 6–7 period, 8 intensity |
| 0x16 | colour wave | 1 saturation, 6–7 period, 8 intensity, 9 direction: 0 default, 1 horizontal, 2 vertical, 3 centre out, 4 inward, 5 outward, 6 reverse horizontal, 7 reverse vertical, 8 centre in |
| 0x17 | ripple | 0–2 colour, 3 saturation, 4: 1 skips the start animation, 6–7 period |

The capabilities of an effect (function 0) tell the wave's directions: 0x0020 horizontal, 0x0040 vertical, 0x0080
centre out, 0x0100 inward, 0x0200 outward, 0x0400 reverse horizontal, 0x0800 reverse vertical, 0x1000 centre in;
0x4000 sync, 0x8000 period. The G915 X LS wave has 0xdce1: no inward and outward, as Solaar also notes for the
G515.

### Host mode: what PeriHub does when it drives the lights

To set effects and per-key colours a program takes the lights over, as G HUB does with its "on-board memory
mode" off. `crates/perihub-core/src/hidpp/host.rs` does it on a keyboard that lists 0x8071 and either 0x8101
(profile management, G915 X LS / G515) or 0x8100 together with 0x8081 (onboard profiles on a per-key keyboard,
such as the G915 of issue #157), once the user asked for it (see below for when it does it again by itself),
never while G HUB or Solaar runs, and only when function 5 says the keyboard drives its own lights (0):

1. Host mode: on 0x8101, function 6 `05` (G HUB, Solaar and logi-ghub-linux send it); on 0x8100, function 1 `02`
   (host mode, as Solaar and g810-led send it; back to onboard profiles is function 1 `01`). Both end at a power
   cycle.
2. 0x8071 function 5 `01 03 06`. Byte 1 hands over the zones (0x01) and the power modes (0x02); byte 2 asks for
   the notices of effect sync (0x01), user activity (0x02) and no activity (0x04). Solaar sends `04`,
   logi-ghub-linux `06`: with `04` alone, it notes, a G915 X puts its own lighting back over the host's after a
   minute (**unconfirmed**, one source). G HUB re-arms the one notice it waits for: `01 03 05` while the keyboard
   is in use (effect sync and no activity) and `01 03 03` once it is idle (effect sync and activity), within 9 ms
   of each notice (USB captures by the tester of issue #30 on the G915 X LS, and ksanislo's on a G515). PeriHub
   keeps `06`: with it the G915 X LS of issue #30 dimmed after a minute, turned off later and lit again at the
   first key, and PeriHub has no use for the effect sync events (event 0) that `05` adds.
3. Function 8 `01 01 00`: lights on (tried three times, 100 ms apart). Until the take-over the keyboard dims its
   lights and turns them off by itself when nobody types; once the power modes are the program's, it stays as it
   was. Without it the keys stayed dark at a first take-over in issue #30 (the user had been clicking with the
   mouse; a second take-over, after typing, was right). G HUB sends no function 8 in the captures, which never
   reach the off timer.
4. The effect of the keys' zone (function 1, persistence 0x01), the per-key colours (0x8081), then the effects of
   the other zones, the logo last. The first per-key frame after the take-over is sent twice, as Solaar does: it
   can come before the keyboard has left its own mode. (G HUB never sets the logo zone on its own in the
   captures: it sends one effect on all zones, `ff 06 …`, the keyboard's multi-zone effect 0x18 with two colours,
   a 3000 ms period and intensity 100, or 50 while idle.)

**The logo under colours per key.** While a per-key frame is shown (the keys' zone on a fixed colour, then 0x8081
functions 6 and 7), the G915 X LS shows the logo with the frame's colour for the logo's key (210), whatever the
logo zone's effect, and a key left out of the frame keeps the colour it had. In issue #30 the logo's breathing
never showed and its colour cycle stayed red, first with the logo's key in the frame, then with it left out and
the logo's effect sent after the frame; with the keys on a wave (no frame) both showed at once. That the frame
hides the logo zone, rather than the order of the calls, is PeriHub's reading of these three tests
(**unconfirmed** by another source). So with colours per key PeriHub gives the logo's key the logo zone's look
itself: its colour when fixed, black when off, and for breathing and colour cycle the colour of the moment,
sent every 100 ms when it changed (0x8081 function 6 with the one key, then function 7 `00…`, in RAM; a quarter of
the colour while idle, nothing while the lights are off). Breathing goes from the colour to dark and back as a
cosine over the period; the colour cycle goes once round the hue wheel per period, rounded to the keyboard's unit
as for the zone's own effect. The logo zone's own effect is still sent, last.

A new look is sent the same way, without the take-over. Leaving a wave "to the centre" (direction 8) is the
exception: the G915 X LS of issue #30 kept that wave, its period too, through every later effect of the zone
until the lights were given back and taken again, so PeriHub does just that (function 5 `01 00 00`, 0x8101 `03`,
150 ms, then steps 1–4). That this direction alone does it is **unconfirmed**: the test report counts the looks
shown and these resets.

The keyboard then sends 0x8071 **event 1** (software id 0) with byte 0 = 0 when nobody has used it for the time in
function 7 (60 s on the G915 X LS), and 1 when it is used again, each several times in a row. PeriHub dims the
colours to a quarter (intensity 25 for the effects that have one), and turns the lights off itself with
function 8 `01 03 00` after the second timer of function 7 (270 s): testers of the G515 report that the second
notice never comes while a program drives the lights. On use it sends function 8 `01 01 00` (tried three times,
100 ms apart), function 5 again and the look at full strength. Every 5 seconds it reads function 5: 0 means the
keyboard went back to its own lights (it restarted), and PeriHub takes them again.

To give the lights back: function 5 `01 00 00`, then 0x8101 function 6 `03`. PeriHub does it when the user asks,
when G HUB or Solaar starts, and before it quits or installs an update. (G HUB, when its on-board memory mode is
turned on, sends function 5 `01 00 00` and 0x8101 function 6 `0f`, which answers `03 00 01`: issue #30
captures.)

When a call fails while PeriHub drives the lights:

- no answer in time (1 s): the next tick paints the look again. The keyboard can be slow: in the captures of
  issue #30 it took 1 s to answer G HUB's first call and 1.4 s while another G HUB client was busy with it. After
  three in a row, as when the keyboard is gone (the receiver says it is asleep or out of reach), the device's
  thread ends **without** giving the lights back;
- refused (such as error 5 once the keyboard left host mode on its own): PeriHub takes the lights again, and
  gives them back only if that fails too. The same goes for a look the user shows: refused while function 5
  reads 0, the lights are taken again with that look (issue #157, a G915 that answered error 5 to **Show on the
  keyboard** and was given back); refused while it reads 3, they are given back as before.

Before, any failed call gave the lights back, and a keyboard that went away for a moment came back still in host
mode (function 5 reads 3): PeriHub then refused to take it again, as if another program drove it, and its page
showed **Drive the lights** with the editor back to white (issue #30, "after a while"). Now, when the keyboard
answers again, PeriHub takes the lights again and shows the same look even if function 5 reads 3, unless G HUB or
Solaar runs; when the user asks, 3 is still refused. A keyboard that was turned off or slept deeply has its own
lights when it comes back, and PeriHub shows its look again too, for the rest of the session.

The last look shown is saved in PeriHub's settings, with the user's wish that PeriHub drives the lights: set by
"Drive the lights", cleared only by "Give the lights back" (on the page: "Stop driving them" while PeriHub waits)
and by the tray's "Turn off experimental lighting". Giving the lights back on its own (G HUB or Solaar started, a
failed take-over) or when quitting or updating leaves the wish as it is. While it is set, PeriHub takes the lights
with the saved look every time the keyboard connects, at every start too, with the checks of a manual take-over:
G HUB and Solaar not running, and function 5 reading 0 (or 3 when PeriHub itself had them before the keyboard went
away, this session). The "No warranty" box needs no new answer: the wish only exists once it was accepted. When a
check fails the page says why ("Not now: …") and PeriHub checks again every 5 seconds, so it takes the lights
again once G HUB or Solaar quit; after a take-over that failed it waits until the keyboard connects again. The
test report counts, over the whole session, the take-overs (and
those on a reconnection), the give-backs and the last reason, the calls not answered in time, the notices, the
looks shown and the wave resets: the counts of one take-over alone started again from 0 at each one.

A reply with error 8 (busy) is asked again after 30, 60 and 90 ms, as Solaar does; a per-key frame that failed
half-way gets no end of frame. Calls that keep something in the keyboard's memory are refused even in host mode
(`is_host_call` in `crates/perihub-core/src/hidpp/mod.rs`): functions 3 and 7 with 1, function 1 with another
persistence than 0x01, 0x8081 function 7 with anything but 0, 0x8101 functions other than 0, 6, 8 and 12.

0x0020 (configuration change) function 1 with the value `00 00` hands the lights back on the G515, Solaar
notes. PeriHub never calls 0x0020.

## 0x8081 per-key lighting

| Function | Parameters | Reply | Kind |
|---|---|---|---|
| 0 keys | `00 page`, pages 0, 1, 2 | bytes 2–15: a bitmap, bit *i* (low bit first) over the pages one after the other = key id *i* has its own colour (confirmed by the G915 X LS below) | read |
| 1 set colours | up to 4 `key r g b`; a key id 0x00 or 0xff ends the list | – | change (RAM, shown at function 7) |
| 2, 3, 4 | 5 colours from a key on; the same with 5-bit and 4-bit differences | – | never sent |
| 5 set ranges | up to 3 `first last r g b` | – | change (RAM) |
| 6 one colour | `r g b`, then up to 13 key ids | – | change (RAM); what PeriHub sends; a key not listed keeps its colour (issue #30, below) |
| 7 end of frame | byte 0 persistence (0 RAM), 1–2 frame, 3–4 frames until the next change: everyone sends zeros | – | change; PeriHub sends only `00…` |

There is **no function that reads the colours back**. Key ids (not in the specification; Solaar, logi-ghub-linux and
g915x-rgb agree): the keyboard usage code minus 3 for 0x04–0x65 (A = 1 … Z = 26, 1 = 27 … 0 = 36, F1–F12 = 55–66,
the numpad 80–96), the usage minus 0x78 for the modifiers (left Ctrl 104 … right Windows 111), 153 the brightness
key, 155–158 the media keys, 180 on the G keys, 210 the logo. The G515 lists some that are no keys (47 and 97 on
ANSI, 99–103, 254). The keyboard shows the per-key colours only while the keys' zone has a fixed colour (Solaar,
logi-ghub-linux), and a key never written shows white: PeriHub always sends every key.

## 0x4540 layout

Function 0, no parameters: byte 0 is the layout. Solaar reads 1 as ANSI; 2, 5, 8, 0x0b, 0x0d–0x0f, 0x16, 0x1d,
0x21, 0x24 as ISO; 3 and 7 as ISO QWERTZ; 4 as ISO AZERTY; 9 and 0x3e as JIS. Real keyboards disagree with that table
for 4: they answered 1 = US ANSI (PRO K/DA, issue #40), 4 = German ISO, QWERTZ (G915 X LS, issue #30) and
5 = French ISO, AZERTY (G915 X LS TKL, issue #152), 0x37 = Slovenian / Croatian with a two-row Enter and a wide left
Shift (G PRO on its cable, issue #393; see [keyboard-layouts.md](keyboard-layouts.md)). PeriHub names only these four
codes.

## What a G915 X LS answered (issue #30, 2026-11-15, Windows, through its c547 receiver)

| Call | Reply (trailing zeros left out) | Reading |
|---|---|---|
| 8040 0 | `00 64 05 03` | maximum 100, 5 levels, byte 3 = 0x03: no separate on/off (bit 0x04 clear) |
| 8040 1 | 50 with G HUB running, 100 after it was closed | follows the brightness key |
| 8071 0 `ff ff 00` | `ff 00 02 00 63 00 04 08` | 2 zones |
| 8071 0 `00 ff 00` | `00 00 00 01 06` | zone 0: location 1 (keys), 6 effects |
| 8071 0 `01 ff 00` | `01 00 00 02 04` | zone 1: location 2 (logo), 4 effects |
| 8071 0 `00 ee 00` | ids 0x00, 0x01, 0x0a, 0x15, 0x16, 0x17 | off, fixed colour, breathing, cycle, wave, ripple |
| 8071 0 `01 ee 00` | ids 0x00, 0x01, 0x0a, 0x15 | off, fixed colour, breathing, cycle |
| 8071 3 `00 00 01` | `00 00 01 02 ff 00 81 80 aa ff` | startup effect off (G HUB: unchecked), colours #ff0081 #80aaff |
| 8071 3 `00 00 40` | `00 00 40 01 ff 00 81 80 aa ff` | shutdown effect on |
| 8071 5 `00` | 3 with G HUB running, 0 after it was closed | who drives the lights |
| 8071 7 `00` | `00 00 00 00 3c 01 0e` | dims after 60 s (G HUB: 1 minute), off 270 s later: G HUB writes `01 00 00 00 3c 01 0e` for its "5 minutes" (a G HUB capture on a G915 X TKL, in logi-ghub-linux's notes) |
| 8081 0 pages 0–2 | page 0 all `ff`; page 1 `… 00 00 00 00 00 7a 00 00 f0 1f 00 00 04`; page 2 empty | 126 keys: 1–111, 153, 155–158, 180–188 (G1–G9), 210 (logo) |
| 4540 0 | `04` | German ISO |

The bytes after the effect id are the capabilities and the period unit of the specification: `c0 01 1e 0b` for
breathing is colour, sync and period, 7691 ms; `dc e1 00 1e` for the wave is six directions, 30 ms. A G915 X LS TKL
in logi-ghub-linux reports the same. With G HUB closed the keys went back to the keyboard's own effect (a fixed colour)
at the brightness set before.

**The G915 X on its cable** (`046d:c359`, issue #476, 2026-12-23, Windows, firmware U1 68.00.0007) lists the same
lighting features and answers the same: 8040 0, every 8071 0 reply (zones, effects, capabilities) and the three pages of
8081 0. Three things differ: its startup effect is on (`00 00 01 01 …`), it turns off 300 s after dimming
(`3c 01 2c`), and `4540` answers `01` (US ANSI). PeriHub drives its lights as those of the G915 X LS; nobody has tried
that on one yet.

## What a G515 LS TKL answered (issue #253, 2026-12-10, Windows, through its c547 receiver)

The G515 LS TKL (wireless id `40b4`; its answer to `0x0003` function 0 names `b389` over Bluetooth Low Energy, `40b4`
behind a receiver and `c355` on its cable, the last two also in OpenRGB's list of Logitech ids, GPL-2.0, facts only) lists the same features as the G915 X LS: 8071 v4, 8081 v0, 8040 v0, 8101 v0,
4523 v1, 4540 v1, 1b05 v1, 1b10 v0, 8051 v0, and no 0x8010, 0x8020, 0x8030 or onboard profiles, so it has no G keys. The test
report is kept as `tests/fixtures/transcripts/logitech-g515-ls-tkl-receiver.json`.

| Call | Reply (trailing zeros left out) | Reading |
|---|---|---|
| 8040 0 | `00 64 05 03` | maximum 100, 5 levels, no separate on/off |
| 8071 0 `ff ff 00` | `ff 00 01 00 63 00 26 06` | one zone; nvCapabilities 0x0063: startup effect (0x01), demo (0x02), ramp-down to off (0x20), shutdown effect (0x40); extCapabilities 0x0026; 6 multi-zone effects |
| 8071 0 `00 ff 00` | `00 00 00 01 06` | zone 0: location 1 (keys), 6 effects, **byte 5 and 6 (persistency capabilities) are 0**: no effect of the zone can be kept in the keyboard's memory |
| 8071 0 `00 01..05 00` | ids 0x01, 0x0a, 0x15, 0x16, 0x17 (and 0x00 off) | fixed colour, breathing, cycle, wave, ripple, as on the G915 X LS |
| 8071 3 `00 00 01` | `00 00 01 02 ff 00 81 80 aa ff` | startup effect off, colours #ff0081 #80aaff |
| 8071 3 `00 00 40` | `00 00 40 01 ff 00 81 80 aa ff` | shutdown effect on |
| 8071 7 `00` | `00 00 00 02 58 03 84` | dims after 600 s, off 900 s later |
| 8081 0 pages 0–2 | 95 keys: 1–79, 97–111, 254 | no G keys, no logo key (the keyboard has one zone) |
| 4540 0 | `0d` | layout code 13: US ANSI, as the tester wrote |

The tester wrote "light effects + brightness look good. no save button". PeriHub 0.11.1 showed and drove the lights in
host mode (RAM only) and had nothing that writes to the keyboard. The specification above says what is left that the
keyboard can keep: only the startup and shutdown effects (function 3) and the two light timers (function 7).

### What a G515 LS TKL answered over Bluetooth (issue #504, 2026-12-24, Windows)

The G515 Lightspeed TKL Tactile (`046d:b390`, firmware BL2 19.01.0011, type 5 00.00.0125, MPK 25.01.0011, HID++ 4.2)
lists `b390` (Bluetooth Low Energy), `40b4` (receiver) and `c355` (USB) in `0x0003` function 0, with the exact same
lighting features, `0x8040` reply (`00 64 05 03`), `0x8071` zone 0 and effects (`nvCapabilities 0x0063`,
`extCapabilities 0x0026`), and 95 `0x8081` keys (`1-79, 97-111, 254`) as the unit in #253. Its startup effect is on
(`#0bc7fd #80aaff`), its shutdown effect is on (`#ff0081 #80aaff`), and its light timers are 60 s and 300 s
(`00 3c 01 2c`). Its `0x4540` layout code is `0x41` (65), left unnamed until the owner confirms the physical layout
(see [keyboard-layouts.md](keyboard-layouts.md)).

Over Bluetooth Low Energy, only the 20-byte report (id `0x11`) exists. Every host-mode call fits in 20 bytes: `0x8101`
function 6 takes 1 parameter byte, `0x8040` function 2 takes 2, `0x8071` function 1 takes 13 (17 bytes total), `0x8081`
function 6 takes `r g b` plus up to 13 key ids (16 parameter bytes, 20 bytes total), and `0x8081` function 7 takes 5.
`HidppDevice::over_bluetooth` accepts answers on device index `0x00` as well as `0xFF`. So PeriHub drives the lights
in RAM on Windows as experimental; startup/shutdown effects and light timers are not offered or saved over Bluetooth
(`saves_light_memory` returns `false` when `is_over_bluetooth()`). Linux stays closed because typing shares the node.
No change has been tried over Bluetooth yet.

### What a G515 TKL answered on its cable (issues #574 and #575, 2026-12-27, Windows)

The G515 TKL on its USB cable (`046d:c358`, firmware BL2 32.00.0006, U1 67.01.0008, HID++ 4.2 at index `ff`, tested with
PeriHub 0.19.0 test build `test/g515-ls-tkl@7ecaa34`) reports `03 xx xx xx xx 00 0c 40 b4 c3 58 00 00 00 01 00` for
`0x0003` function 0 (receiver id `40b4`, USB id `c358`, no Bluetooth id). It lists the same lighting features (`8071 v4`,
`8081 v0`, `8040 v0`, `8101 v0`, `4523 v1`, `4540 v1`, `1b05 v1`, `1b10 v0`, `8051 v0`, with no `0x8010` G keys) and
answers identically to the G515 LS TKL of issue #253 for `8040 0` (`00 64 05 03`), every `8071 0` reply (1 zone, location
1, 6 effects, same capabilities and period units), all three pages of `8081 0` (95 keys: `1-79, 97-111, 254`; page 2
`00 02 00 00 00 40`), `8101 0`, `8101 6 (00)` (`01 00 01`), `1b10 0` (`80`), `1b05 0` and `8051 0` (`03 ff 03`). What
differs: its startup effect is on (`00 00 01 01 ff 00 81 80 aa ff`, shutdown also on with the same colours), its light
timers are both `0xffff` (`00 00 00 ff ff ff ff`, never dim or turn off), and `4540` answers `04` (German ISO, matching
the owner's Windows system layout `04070407`). In the Windows collection list, interface 2 holds only `ff00/0001` and
`ff00/0002` (no Linux descriptor report yet). PeriHub drives its lights in host mode as on the G515 LS TKL and saves
startup/shutdown effects and light timers behind the **No warranty** box.

With PeriHub 0.20.0 on Windows 10 (issue #575), the tester confirmed that all lighting effects, per-key colours (95 keys
in 6 colours), brightness, and saved startup and shutdown effects work, while reporting two issues with the light timers
(the keyboard starts with `8071 7 (00): 00 00 00 ff ff ff ff`, both timers `0xffff` = never):

- **Host mode (PeriHub driving the lights):** saving a dim timeout worked, while turning the lights off after the
  configured timeout did not. In PeriHub, `Host::take` cached `sleep_s` once when host mode started, so saving new
  timers while host mode was already active left `sleep_after` as `None` (from `0xffff`). `LogitechTask::apply_light_memory`
  now calls `Host::set_sleep_after` on saves and undos. Re-tested with `test/logitech-8071-timers-575@876a4fd` (Windows
  x86_64): saving `0.5` min and `0.5` min dimmed abruptly after ~30 s (`0x8071` function 1) and sent `0x8071` function 8
  (`01 03 00`) 30 s later (`21:55:00` to `21:55:30`, `idle notices 2`), turning the lights off with a slow fade-out.
  However, the timers did not survive unplug/replug, and the tester also reported both *Never* checkboxes coming back
  after restarting PeriHub or toggling lighting control off/on. Note that Report 1 still prints the connect-time
  `8071 7 (00): 00 00 00 ff ff ff ff` (and `receiverTest` did not print updated `live.light_memory` separately), and
  toggling host mode in the UI neither kills the worker nor re-reads `0x8071` function 7 in PeriHub.
- **Device mode (the keyboard driving its own lights):** in 0.20.0, setting only *Dim after* (`[T, 0xffff]`) turned the
  lights off immediately with no dimming, while setting only *Then turn off after* (`[0xffff, T]`) dimmed the keyboard
  first and then slowly faded the lights out. Re-tested with `test/logitech-8071-timers-575@876a4fd` with both timers set
  to `0.5` min (`[30, 30]`): the lights turned off directly after ~30 s without dimming. That worked while PeriHub was
  not running, and did not survive unplug/replug. PeriHub writes `0x8071` function 7 per the specification (bytes 3–4
  `rgbNoActTimeoutToPSave`, bytes 5–6 `rgbNoActTimeoutToOff`, `0xffff` = never), matching Solaar, `logirgb`,
  `logi-ghub-linux` and the issue #30 G HUB captures, and reads it back. Because `nvCapabilities` is `0x0063` (with
  `0x0020` ramp-down to off and without `0x0010` active dimming) and no G HUB USB capture exists for `046d:c358`,
  PeriHub does not swap or alter those bytes.

## What a PRO X RAPID answered on its cable (issue #146, 2026-12-29, Windows)

The PRO X RAPID (`046d:c35b`, firmware `BL2 41.02.0015, U1 70.04.0020`, HID++ `4.2` at index `ff`, tested read-only
with PeriHub `0.15.0` test build `codex/logitech-diagnostics@5baac1e` on Windows; 0 writes sent, 0 refused) reports
`8071 v4`, `8081 v0`, `8040 v0`, `8101 v0`, `4523 v1`, `4540 v1`, `1b05 v1`, `1b08 v0`, `1b10 v0` and `8051 v0`. It
does **not** advertise `0x8060`/`0x8061` (no polling rates reported over HID++), G-key features (`0x8010`/`0x8020`/`0x8030`),
or onboard profiles (`0x8100`). Note that the test ran through two USB hubs with the `lghub_updater` service still
running, and the owner confirmed the model name while marking firmware and brightness comparisons as unsure.

| Call | Reply (trailing zeros left out) | Reading |
|---|---|---|
| 8040 0 | `00 64 05 03` | maximum 100, 5 levels, no separate on/off |
| 8071 0 `ff ff 00` | `ff 00 01 00 22 00 06 04` | 1 zone; `nvCapabilities 0x0022` (no `0x0001` startup effect, no `0x0040` shutdown effect); `extCapabilities 0x0006`; 4 multi-zone effects |
| 8071 0 `00 ff 00` | `00 00 00 01 06` | zone 0: location 1 (keys), 6 effects |
| 8071 0 `00 01..05 00` | ids `0x01`, `0x0a`, `0x15`, `0x16`, `0x17` (plus `0x00` off) | fixed colour, breathing, cycle, wave, ripple |
| 8071 3 `00 00 01`, `00 00 40` | `invalid argument (0x02)` | consistent with `nvCapabilities 0x0022` (neither startup nor shutdown effect supported) |
| 8071 7 `00` | `00` | 1-byte reply (not the 7-byte light timers reply) |
| 8081 0 pages 0–2 | page 0 `00 00 ff ff ff ff ff ff ff ff ff ff 00 00 fe ff`; page 1 `00 01 00 00 00 00 40 0f`; page 2 `00 02 00 00 00 40` | 100 keys: `1-79,97-111,150,152-155,254` |
| 4540 0 | `02` | observed with Windows system layout `04090409` (US ANSI); physical layout not yet explicitly confirmed by the owner |
| 8101 0, 8101 6 `00` | `01 02 00 80 05 80 7f 7f 07 14 ff ff ff 20 03 07`; `01 00 01` | profile management info and mode |
| 1b10 0, 1b05 0, 8051 0 | `80`; `01 00 05 80 05 80 7f 01`; `03 ff 03` | control list size, full key customization info, modifiers |

The PRO X RAPID stays strictly read-only (`drive: false` in `crates/perihub-core/src/hidpp/direct.rs`) because its
`0x8071 v4` replies differ from the G515 TKL (`nvCapabilities 0x0022` and 1-byte `8071 7 (00)`). Actuation points,
rapid trigger and key priority still have no public documentation or G HUB capture.

## Saving what a keyboard keeps (experimental)

`crates/perihub-core/src/hidpp/light_memory.rs`, written from the specification's functions 3 and 7 (see Sources). It is
the only place PeriHub writes to a keyboard's own memory, and only when the user presses **Save to the keyboard**, behind the
No warranty box (asked once per model, with its own words) and with the 15-second keep-or-undo dialog:

- **Startup (capability 0x0001) and shutdown (0x0040) effect**: function 3 with `01`, the capability (two bytes, big-endian),
  `01` on or `02` off, and two colours (6 bytes), the layout of "Table 13" of the specification. Read back with function 3
  and `00`. A disabled effect is compared by its state only.
- **Light timers** (not offered when the keyboard answers 0, which is no timer and could not be written back):
  function 7 with `01`, the flags (`00 00`: none are defined, and PeriHub refuses to write timers whose
  flags are not zero), the seconds before dimming and the seconds from dimming to off, big-endian, `ffff` for never. The two
  timers are written together, so PeriHub reads them first and sends the one the user did not change as it was. Read back
  with function 7 and `00`.
- Before writing, what the keyboard keeps is read; if the read-back differs the old values are written again. Unless the user
  keeps the change within 15 seconds (20 s in the core), the old values are written again, also across two saves in a row.
- Not while G HUB, Logi Options+ or Solaar runs. Not in read-only mode. The keyboard's lights stay its own: this takes nothing over.
- `Access::HostKeep` lets exactly these calls through (`is_keep_call` in `hidpp/mod.rs`), for the time of a save: functions 3
  and 7 with `01` first, the two capabilities, on/off 1 or 2, flags zero. `is_memory_write` still refuses them for every other access.
- Never written: the demo mode (0x0002), ramp-down to off (0x20) and active dimming (0x10) capabilities, effects with persistence
  other than RAM, the zone effects ("persistency not supported" here), function 9 (shutdown).

**Unconfirmed**: that the other G515 and G915 X models keep what functions 3 and 7 write across a power cycle (the
specification says it does: "non-volatile capability"), and that function 7's flags stay `00 00` with a non-default value.
On the wired G515 TKL (`046d:c358`, firmware `U1 67.01.0008`, issue #575), `0x8071` function 7 passed immediate
read-back and took effect while PeriHub was closed, yet did **not** survive unplug/replug (reverting to `0xffff / 0xffff`);
function 3 (startup/shutdown) was observed with changed state across separate reports (`on` -> `off` -> `on`).

## 0x8101, 0x4523, 0x8051, 0x1b05, 0x1b10: only function 0

No public Logitech document describes them. 0x8101 (profile management, in place of 0x8100 on these keyboards):
function 6 with `00` reads the mode (reply byte 0: 1 the keyboard's own profiles, 0 host mode; 1–2 the profile
file in use), `05` sets host mode, `03` gives the keyboard its profiles back (G HUB also sends `0b` and `0f`).
Function 8 opens a profile file and function 12 reads 16 bytes of it (logi-ghub-linux, logirgb); PeriHub allows
them as reads but does not call them yet. 0x4523 is named "disable controls" (game mode), 0x1b05 "full key
customization", 0x1b10 "control list", 0x8051 "Logitech modifiers". PeriHub reads function 0 of 0x8101, 0x1b05,
0x1b10 and 0x8051, and 0x8101 function 6 with `00`, for the test report; it changes none of them. It no longer
calls 0x4523 function 0: that is the call G HUB writes the game mode's disabled keys with (below), so asking it
with no parameters may have sent "no key disabled" (the G915 X LS answered `00` to it in the reports of issue #30).

## Key assignments and game mode: what G HUB sends (issue #30 captures)

USB captures by the tester of issue #30 (2026-11-16, Windows, USBPcap, G HUB) on the G915 X LS behind its c547
receiver, one change each: F5 assigned to B, Insert assigned to B, and the A key disabled in game mode. Facts read
from the bytes only; **PeriHub sends none of this**. The requests go to device 1 on the receiver's interface 2
with software id 0x0b. The feature indexes are this keyboard's, from the order of its feature table in the test
report: 0x0c is 0x4523, 0x0f is 0x8101, 0x10 is 0x1b05.

**Key assignment: a 13-byte file written through 0x8101.** Each assignment is three calls, answered within
1 s, identical in both captures but for the key byte and the checksum:

| # | Call | Parameters | Reply |
|---|---|---|---|
| 1 | 0x8101 function 2 (short report) | `00 0d 00`: 0x000d, the length of what follows | zeros |
| 2 | 0x8101 function 3 | the 13 bytes `00 01 KK 01 00 80 00 00 00 80 02 00 05` | `00 01`, then zeros |
| 3 | 0x8101 function 9 | `1b 05 01 02 00 00 0d`, then a CRC-32 of the 13 bytes, big-endian | zeros |

- `KK` is the key being assigned: 0x0b for F5, 0x23 for Insert. It is neither the HID usage (0x3e, 0x49) nor
  the 0x8081 key id (59, 70); that it is the key's index in the 0x1b10 control list is **unconfirmed**.
- The last four bytes, `80 02 00 05`, are the target: 0x80 a HID action, 0x02 a keyboard key, 0x00 no modifier,
  0x05 the usage of B. This is the button layout libratbag documents for 0x8100 onboard profiles; that it is the
  same here is **unconfirmed**, as are `00 01` (one entry?), the `01` after the key and `00 80 00 00 00`.
- Function 9 names the feature the file belongs to (`1b 05`, full key customization) and repeats the length
  (`00 0d`); `01 02` is unknown. The checksum is the standard CRC-32 (the one of zlib, polynomial 0x04c11db7
  reflected, start and final xor 0xffffffff): `95 be f5 97` for F5, `a9 e1 9b 05` for Insert, both checked
  against the 13 bytes.
- So 0x8101 functions 2, 3 and 9 open, fill and close a file. Whether it is kept in the keyboard's memory is not
  known: PeriHub treats them as memory writes and refuses them (`is_memory_write` in
  `crates/perihub-core/src/hidpp/mod.rs`). The earlier captures of F1 → A and F2 → A came out the same, so
  they could not show the key.

**Game mode: one call to 0x4523 function 0.** Disabling A sent a single long report and nothing through 0x8101:
0x4523 function 0 with the 16 bytes `00 00 00 00 00 00 00 00 08 00 00 00 44 00 18 08`, answered with 16 zeros
1.2 s later. 16 bytes are 128 bits, as many as the 128 controls 0x1b10 function 0 reports on this keyboard
(`80`): a bitmap of the disabled controls by control index is the likely reading (**unconfirmed**). Six bits are
set (counting from the low bit of byte 0: 67, 98, 102, 115, 116 and 123), more than the one key changed, so the
game mode had other keys disabled before (which ones is not known); which bit is A cannot be told from one
capture. Whether the keyboard keeps the list after a power cycle is not known. Function 0 being a
write is why PeriHub stopped calling it for the test report (above).

What would settle the open points: the 0x1b10 control list (function 1, one entry per index, a read), and a game
mode capture with no key disabled, then with only one.

## G keys, M keys and MR (0x8010, 0x8020, 0x8030)

Older G-series keyboards such as the **G915** (issue #157, behind its LIGHTSPEED receiver `046d:c541`, slot 1,
HID++ 4.2, features `8071 v0`, `8081 v0`, `8040 v0`, `8010 v0`, `8020 v0`, `8030 v0`, `8100 v0`) expose their
programmable G keys, M bank keys and MR key through three HID++ 2.0 features (Solaar, GPL-2.0, facts only;
implemented in `crates/perihub-core/src/hidpp/gkeys.rs`):

| Feature | Function / event | Parameters / payload | Kind |
|---|---|---|---|
| `0x8010` GKEY | fn 2 divert | byte 0: `01` divert G/M/MR keys to host, `00` undivert | change (RAM) |
| `0x8010` GKEY | event 0 | bytes 0–3: little-endian 32-bit bitmap of held G keys (bit 0 = G1) | notice |
| `0x8020` MKEYS | fn 0 info | none → byte 0: number of M keys (3 on G915) | read |
| `0x8020` MKEYS | fn 1 set LEDs | byte 0: bitmask of lit M keys (M1 = 1, M2 = 2, M3 = 4) | change (RAM) |
| `0x8020` MKEYS | event 0 | byte 0: bitmap of held M keys | notice |
| `0x8030` MR | fn 0 set LED | byte 0: `00` off, `01` on | change (RAM) |
| `0x8030` MR | event 0 | byte 0: non-zero while MR is held | notice |

How many G keys the keyboard has is read from `0x8081` per-key lighting: key ids `180..=188` are G1–G9 (the G915
lists 180–184 = 5 G keys; the G915 X LS lists 180–188 = 9). Everything stays in RAM: closing PeriHub or turning
the option off sends `0x8010` function 2 `00` so the keys return to their previous behaviour.

**Onboard profiles (`0x8100`, read only on keyboards).** On keyboards that list `0x8100` (such as the G915: 3
profiles, 8 buttons, 16 sectors of 255 bytes, profile format 4), PeriHub reads the mode (fn 2), active profile
address (fn 4), profile list (sector `0x0000`, or factory list `0x0100` when sector 0 has no valid CRC), and the
active profile's raw button slots (from byte 32) and two 11-byte LED blocks (from byte 208) for the test report
only. Nothing is written to `0x8100` memory on keyboards: which slot is which G key and which LED block is which
zone is not confirmed yet.

## The G815 on its cable (issue #212)

The Logitech G815 (`046d:c33f`, USB cable only) is listed by libratbag (`data/devices/logitech-g815.device`, MIT: a
HID++ 2.0 keyboard, no device index of its own, so PeriHub asks at `ff`). The Linux report in #212 confirms the interfaces.
The commands below come from g810-led (GPL-3.0, facts only), which drives its `g815` model over
interface 1 of the keyboard. They are the same features as the
G915's, so PeriHub gives the G815 what it gives the G915, as experimental, with the same cautions:

| What g810-led sends (long report `11 ff`) | Feature | Meaning |
|---|---|---|
| `0a 2b 00` or `01` | `0x8010` function 2 (index 0x0a) | the G keys given back to the keyboard, or to the host |
| `0f 5c 01 03 03` | `0x8071` function 5 (index 0x0f) | the lights go to the host (PeriHub sends `01 03 06`: the same claim with both activity notices, as on the G915 X LS) |
| `0f 1c` zone, effect index, colour, period… | `0x8071` function 1 | one zone's effect: `00` the logo, `01` the keys; the byte after it is the **index** of the effect in the zone's list: for the keys 1 fixed colour, 2 breathing, 3 colour cycle, 4 wave, 5 ripple; for the logo 1 fixed colour, 2 colour cycle, 3 breathing |
| `10 1c`, `10 6c`, `10 7f` | `0x8081` functions 1, 6 and 7 (index 0x10) | colours per key in groups, the frame and its end, as on the G915 |
| `11 1a 01` or `02` | `0x8100` function 1 (index 0x11) | the keyboard's own onboard profiles (1), or host mode (2) |

The effect order is the G915's own list (see above), so the layouts and ids PeriHub keeps for the G915 (`0x03`, `0x04`
and `0x0b` for the cycle, the wave and the ripple) are the ones it expects. The feature indexes are those g810-led
addresses; PeriHub never assumes them and asks the keyboard for them (root function 0). The tests simulate a G815 at
exactly those indexes; what one real keyboard lists is below. Any zone or effect a keyboard does not list is simply not
offered, and an answer that does not look as documented leaves the keyboard read-only with the reason.

Open point, for a test report to settle: whether the claim `01 03 06` is accepted as `01 03 03` is (the versions, the M
keys and the brightness are answered below). The [Linux descriptor](logitech-usb-hidpp.md) confirms typing on interface 1. PeriHub keeps
that node closed on Linux, as for the PRO K/DA. On Windows the HID++ collection has its own path.

What a G815 listed to Solaar (issue pwr-Solaar/Solaar#2968, the user's `solaar config` output, facts only): onboard
profiles (3), two LED zones (logo and primary), brightness control, per-key lighting with G1–G5 and the logo, G key
diversion, M1–M3 LEDs and the MR LED. That is what PeriHub drives here.

### What a G815 answered (issue #212, 2026-12-22, Windows, on its cable)

PeriHub 0.17.0, firmware U1 31.02.0018 and BOT 84.00.0003, HID++ 4.2 at index `ff`. Reads only: no change was tried.

| Call | Reply or reading | Compared with the above |
|---|---|---|
| features | 0x8010, 0x8020, 0x8030, 0x8040, 0x8071 v0, 0x8081 v2, 0x8100 | the features of g810-led's table are there |
| 8040 0 | `00 64 05 03` | maximum 100, 5 levels |
| 8071 0 `00 ff 00`, `01 ff 00` | zone 0 location 2 (logo), 4 effects; zone 1 location 1 (keys), 7 effects | g810-led's zone order |
| 8071 effects | logo: off, 0x01, 0x03, 0x0a; keys: off, 0x01, 0x0a, 0x03, 0x04, 0x0b, 0x0c | g810-led's effect indexes; 0x0c is not offered |
| 8071 3 `00 00 01`, `00 00 40` | error 2 (invalid argument) | no startup or shutdown effect, as the G915 of issue #157 |
| 8071 7 `00` | all zeros | no light timers: PeriHub neither shows nor saves them, and uses its own 270 s from dimming to off |
| 8081 0 pages 0–2 | 122 keys: 1–111, 153, 155–158, 180–184 (G1–G5), 210 (logo) | |
| 8010 | 5 G keys, 3 M keys, MR | answers the open point above |
| 8100 | profile format 4, 16 sectors of 256 bytes, 3 profiles, mode 1 (its own) | |
| 4540 0 | `04` | the code of a German G915 X LS; the system layout on Linux was German. The owner was not asked the shape |

Still open: whether the claim `01 03 06`, host mode, the effects, the colours per key and the G keys work on it.

### What a G915 answered on its cable (`046d:c33e`, Linux)

Firmware BOT 77.03.0041 and MPK 09.04.0042, HID++ 4.2 at index `ff` (same unit, wireless id `407c`
and Bluetooth id `b354` as over LIGHTSPEED). Interface 2 holds only HID++ (`ff00/0001` report id `10` with 6 data bytes,
`ff00/0002` report id `11` with 19 data bytes), with no typing collection.

| Call | Reply or reading |
|---|---|
| features | 0x8010, 0x8020, 0x8030, 0x8040, 0x8060, 0x8071 v0, 0x8081 v2, 0x8100, 0x4540 |
| 8040 0 | `00 64 05 03` (maximum 100, 5 levels) |
| 8071 0 `00 ff 00`, `01 ff 00` | zone 0 location 2 (logo), 4 effects; zone 1 location 1 (keys), 7 effects |
| 8071 effects | logo: off, 0x01, 0x03, 0x0a; keys: off, 0x01, 0x0a, 0x03, 0x04, 0x0b, 0x0c |
| 8071 3 `00 00 01`, `00 00 40` | error 2 (invalid argument, same as issue #157) |
| 8071 7 `00` | `00 00 00 00 3c 01 2c` (60 s to dim, off 300 s later) |
| 8081 0 pages 0–2 | 122 keys: 1–111, 153, 155–158, 180–184 (G1–G5), 210 (logo) |
| 8010, 8020, 8030 | 5 G keys, 3 M keys, MR |
| 8100 | profile format 4, 16 sectors of 255 bytes, 3 profiles, mode 1 |
| 4540 0 | `01` (US ANSI) |

Verified over interface 2 on Linux:
- G key diversion (`0x8010` function 2 `01`), M1 LED (`0x8020` function 1 `01`), and G/M/MR notifications.
- Host-mode lighting protocol replies: `0x8100` mode switch (`02` / `01` with read-back), `0x8071` claim/release
  (`01 03 06` / `01 00 00` with read-back), `0x8071` function 8 `POWER_FULL`, `0x8071` function 1 fixed colour in RAM
  for zones 0 and 1, and `0x8081` per-key writes (functions 6 and 7).
- Running the patched PeriHub binary end-to-end on Linux connects to `046d:c33e` on interface 2, matches the existing
  G915 config, and logs `PeriHub gets the G keys`.
