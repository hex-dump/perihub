# Logitech MX mice: wheels, buttons and Easy-Switch

The MX mice (and other Logitech office mice and keyboards) on a Logi Bolt or Unifying receiver list HID++ 2.0
features for their scroll wheel, thumb wheel, buttons and the computers they switch between. The MX Master 3S For
Business of [issue #179](https://github.com/hex-dump/perihub/issues/179) lists all of them (its test report's
feature table, `crates/perihub-core/tests/fixtures/transcripts/logitech-mx-master-3s-receiver.json`):

| Feature | Index on that mouse | What it is |
|---|---|---|
| `0x1b04` v5 | 9 | Special keys and mouse buttons: the controls and their remapping |
| `0x1814` v1 | 10 | Change host (Easy-Switch) |
| `0x1815` v2 | 11 | Hosts info (the names of the paired computers) |
| `0x2110` v0 | 14 | SmartShift: the wheel's ratchet |
| `0x2111` | (not on that mouse) | SmartShift, newer version: the same settings at other function numbers |
| `0x2121` v1 | 15 | High-resolution wheel |
| `0x2150` v0 | 16 | Thumb wheel |

This page says what PeriHub sends to each, in its own words. The code is `crates/perihub-core/src/hidpp/controls.rs`.

## Sources

- **Solaar** (GPL-2.0, <https://github.com/pwr-Solaar/Solaar>), facts only, no code copied: which function of each
  feature reads and which writes, and the bytes and bits of their answers (`lib/logitech_receiver/hidpp20.py`:
  `ReprogrammableKeyV4`, `KeysArrayV4`, `KeyFlag`, `MappingFlag`, `get_hires_wheel`;
  `settings_templates.py`: `ScrollRatchet`, `SmartShift`, `HiresSmoothInvert`, `HiresSmoothResolution`,
  `HiresMode`, `ThumbMode`, `ThumbInvert`, `ChangeHost`, `ReprogrammableKeys`), and the names of the controls
  (`special_keys.py`, `CONTROL`). Solaar's comments point to Logitech's own feature documents for `0x1b04`.
  Also from Solaar (`settings_templates.py`, `HiResScroll`, `FnSwap`, `NewFnSwap`, `K375sFnSwap`): `0x2120` and the Fn
  key swap features `0x40a0`, `0x40a2` and `0x40a3` are read with function 0 and set with function 1, as one byte
  whose value 1 means high resolution on, or F1–F12 doing their special function; `0x40a3` puts the host byte first
  both ways. The answers of a real MX Keys S are in
  [Solaar issue 2280](https://github.com/pwr-Solaar/Solaar/issues/2280). Also from Solaar: `SmartShiftEnhanced` and `ScrollRatchetEnhanced` (`0x2111` reads with function 1 and writes with
  function 2, the bytes of `0x2110`), `_setCidReporting` and `MappingFlag` (each reporting flag comes with a
  "valid" bit just above it, and a remap of 0 keeps the current one), and `RawXYProcessing` and the rule engine
  (`settings.py`, `diversion.py`): the two notifications of a diverted control, described below.
- **libratbag** (MIT, <https://github.com/libratbag/libratbag>): `hidpp20.h` lists `0x1b04` with the same reads
  (the controls, their information and reporting) and a function that sets a control's reporting.
- OpenLogi and Mouser were not used: nothing here comes from them.
- The test report of issue #179: the feature table and the indexes above.
- The test report of [issue #236](https://github.com/hex-dump/perihub/issues/236) (`crates/perihub-core/tests/fixtures/transcripts/logitech-mx-master-4-receiver.json`): an MX Master 4 on a Logi Bolt receiver (`046d:c548`, wireless id `b042`), which uses `0x2111` (SmartShift enhanced) and exposes control `0x01a0` (flags `0x0531`, reprogrammable, divertable, raw XY) for its thumb Action Ring button.

Nothing here comes from Logi Options+ or any other official software.

## What PeriHub reads

All of these are in `READ_ONLY_CALLS` (`crates/perihub-core/src/hidpp/mod.rs`) and change nothing.

- **`0x2110` function 0**: byte 0 the wheel mode, 1 free spin, 2 ratchet; byte 1 the SmartShift threshold, the
  speed past which a ratcheted wheel lets go and spins freely (1 to 254; 255 keeps it ratcheted at any speed);
  byte 2 the device's default threshold. Any other mode is read as an error, not as a value.
- **`0x2121` function 0**: byte 0 how many steps a notch gives in high-resolution mode; byte 1 bits: `0x08` the
  wheel can be inverted, `0x04` it has a ratchet switch. **Function 1**: the mode, bits `0x01` the wheel's
  movement goes to software as HID++ notifications instead of scrolling ("diverted"), `0x02` high resolution,
  `0x04` inverted. **Function 3**, asked only when it has a ratchet switch: bit `0x01` ratcheted.
- **`0x2150` function 1**: byte 0 bit `0x01` the thumb wheel is diverted to software; byte 1 bit `0x01` inverted.
- **`0x1b04` function 0**: byte 0 how many controls. **Function 1** with a control's index (0 to count - 1):
  bytes 0-1 its control id, 2-3 its task id, 4 its flags (low byte), 5 its position (1 to 16 for an F key),
  6 its group (1 to 8, 0 none), 7 its group mask (one bit per group it can be remapped to), 8 its flags (high
  byte). Flags: `0x10` reprogrammable, `0x20` divertable, `0x40` persistently divertable, `0x80` virtual, `0x100`
  raw XY. **Function 2** with a control id: bytes 0-1 the id again, 2 its reporting flags (low byte), 3-4 the
  control whose action it does now (0: its own), 5 its reporting flags (high byte). Reporting flags: `0x01`
  diverted, `0x04` persistently diverted, `0x10` raw XY diverted, all set by a program, such as Options+.
  PeriHub reads up to 64 controls; a device that says it has more gets an error and none is read, since a part of
  the list would give wrong remapping targets. The most in Solaar's device files is 41, on the MX Mechanical.
- **`0x1814` function 0**: byte 0 how many computers the device can be paired with, byte 1 the one it is on
  (from 0). A count of 0, or a current one past the count, is read as an error.
- **`0x2111` function 1**: the same three bytes as `0x2110` function 0. Function 0 says what the wheel can do
  (bit `0x01` of byte 0: its torque can be tuned); PeriHub does not ask it and leaves the torque alone.
- `0x1815` is not asked: it holds the names of the paired computers, which a public test report must not carry.
- **`0x2120` function 0** (older high-resolution scrolling, office mice; asked only when the device has no
  `0x2121`): bit `0x01` of byte 0, high resolution on.
- **Fn key swap of office keyboards**, function 0: `0x40a0` and `0x40a2` answer the state in byte 0. `0x40a3` keeps
  one state for each computer of the Easy-Switch: it is asked with the computer's number (from 0), and answers that
  number, the state, the default state and whether a key combination of the keyboard changes it too. The number is
  the current computer of `0x1814` function 0; the number `ff` means the current one, but the MX Keys S of Solaar's
  issue 2280 always answered state 0 to it, whatever the real states were, so PeriHub sends `ff` only to a keyboard
  without `0x1814`. Bit `0x01` set: F1–F12 do their
  media (special) actions and Fn gives the standard F keys; clear: the other way round. When a device lists more
  than one, PeriHub uses `0x40a3`, then `0x40a2`, then `0x40a0`.

A control can be remapped to the control ids of every group its mask has (a control of group *g* is in mask bit
*g* - 1), and to its own id, which gives its own action back; PeriHub offers nothing for a control without the
reprogrammable flag or with an empty mask, and never for the left button (`0x0050`), whatever the device says.

## What PeriHub changes (experimental)

Only on a mouse behind a receiver that PeriHub does not only read, that has no onboard profiles, and whose
lights PeriHub does not drive (`controls_changeable` in `logitech.rs`), after the **No warranty** box:

- **`0x2110` function 1**, `[mode, threshold, 0]`: mode 1 free spin or 2 ratchet, the threshold 1 to 255. A 0
  leaves that value as it is, so the third byte, the default threshold, is never changed.
- **`0x2111` function 2**, the same bytes as `0x2110` function 1, on a device that lists `0x2111`: PeriHub
  uses it instead of `0x2110` when a device lists both.
- **`0x2121` function 2**, `[mode]`: the high-resolution and inverted bits as chosen, the diverted bit sent back
  as it was read (PeriHub never takes the wheel's movement).
- **`0x2150` function 2**, `[diverted, inverted]`: the diverted byte sent back as it was read.
- **`0x1b04` function 3**, `[control id, 0, target id]`: the reporting flags byte is always 0, which changes no
  flag; only the remapping is sent, and only to a target of the control's own list.
- **`0x2120` function 1**, `[on]` (1 or 0), then function 0 again to check it.
- **Fn key swap**, function 1 of the feature it was read from (the only setting of this page PeriHub changes on a
  keyboard, whatever else it lists): `[state]` on `0x40a0` and `0x40a2`,
  `[computer, state]` on `0x40a3`, with the same number as for reading (the MX Keys S answers a change sent to `ff`
  and ignores it), then function 0 again to check it. Offered on a mouse as above, and on a keyboard
  (kind 0) behind such a receiver that lists one of the three features and that PeriHub does not only read.

Solaar calls a remapping temporary, and sets its settings again every time a device connects. PeriHub does the
same: what the user chose is kept in PeriHub's settings by the device's
settings key and set again every time the device connects or wakes up. The Fn key swap of `0x40a3` is the exception:
the MX Keys S of Solaar's issue 2280 kept a state for each of its computers, also those it was not on, so the keyboard
holds it itself. PeriHub sets it once and never again, or it would undo each press of the keyboard's Fn Lock key at the
next connection (as in [Solaar issue 2918](https://github.com/pwr-Solaar/Solaar/issues/2918)). Whether the keyboard
also keeps it while turned off has not been tried. `0x40a2` is set again: a K400 Plus went back to its own state after a
while ([Solaar issue 430](https://github.com/pwr-Solaar/Solaar/issues/430)). `0x40a0` is treated the same way, without
a report. For all three PeriHub keeps in its settings what the state was before its first change, because at a later
connection the keyboard may answer with PeriHub's.

PeriHub keeps the same for the wheels and the remappings (`originals`), because a mouse that stayed on while PeriHub
started again still has PeriHub's values. They are in the mouse's RAM, so one that was turned off and on has its own
again, and nothing it answers tells the two cases apart. At each connection PeriHub therefore judges each setting by
itself (`own_before` in `controls.rs`): one that still has the value PeriHub set keeps its original; any other value is
the mouse's own now, also when another program set it, and becomes the original. SmartShift goes by its threshold,
since the button under the wheel changes the mode at any time. One case stays open: a mouse turned off and on whose own
value has become exactly the one PeriHub set gets the older original. Settings saved by PeriHub 0.17 and earlier have
no original: until the mouse is turned off and on, what it has when it connects is taken for its own, as before.

**Back to the device's own** sends the original of what PeriHub changed, and stops setting them.
Nobody has tried any of this on a real device yet; whether the device keeps them while asleep is what the test
report asks.

## Buttons done by PeriHub (experimental)

On the MX Master 3S For Business, Back, Forward and Gesture (`0x00c3`) are eligible; on the MX Master 4, its thumb Action Ring button (`0x01a0`, which reports the same divertable and raw XY flags) is eligible too. A control the device says is divertable (control flag `0x20`) can send its presses to PeriHub instead of doing
its own action: PeriHub then does what the user chose (a key or shortcut, a media key, a mouse button, a DPI
change), as Logi Options+ does. It only works while PeriHub runs.

- **Diverting**: `0x1b04` function 3, `[control id, flags, 0, 0]`. In the flags byte each flag has a "valid" bit
  just above it, which says the flag is being set: `0x03` diverts the control (`0x01` diverted, `0x02` valid),
  `0x02` gives it back. A gesture button, a control with the raw XY flag (`0x100`), is diverted with `0x33`:
  also `0x10` (raw XY, the mouse's movement while the control is held goes to PeriHub, and the pointer stays
  still) and its valid bit `0x20`; `0x22` gives both back. The last two bytes are the remapping, `0` keeps it as
  it is. The persistent divert (`0x04`, valid `0x08`) is never sent: it would outlive PeriHub.
- **Presses**: the device sends `0x1b04` event 0 (byte 3 of the report `0x00`, software id 0): four 16-bit
  control ids, big-endian, the diverted controls held down now, `0` for none. A control that appears is pressed,
  one that goes away is released; all four `0` means nothing is held.
- **Movement**: while a control diverted with raw XY is held, `0x1b04` event 1 (byte 3 `0x10`): bytes 0-1 the
  horizontal movement, 2-3 the vertical one, signed 16-bit big-endian, in the sensor's counts (down and right
  positive).

PeriHub keeps what each button does in its settings with the rest (`actions` of the device's settings), and
diverts those buttons every time the device connects or wakes up: the device forgets a divert, like the other
settings, when it sleeps or is turned off. A button can have one action for every app and other actions for
given apps (the app's name as App profiles show it: the window class on Linux, the program's file name on
Windows); the app in focus when the button is pressed decides. A button that only has actions for given apps is
diverted only while one of them is in focus: PeriHub looks at the focus five times a second, gives the button back
(its own action again) as soon as another app is in focus, and takes it again when one of them comes back. A button
held while the focus moves is given back once it is released. When PeriHub cannot tell the app in focus, only the
actions for every app count, so such a button keeps its own action. A gesture button gets one action for a tap and
one for each direction: when it is released, a movement shorter than a tenth of an inch (from the DPI the
mouse uses, 100 counts when it has no DPI feature) is a tap, otherwise the longer of the two axes gives the
direction.

When the user takes the actions off, presses **Back to the device's own wheels and buttons**, or PeriHub
quits, PeriHub gives the buttons back (`0x02` or `0x22`) and releases any key it still holds. If PeriHub cannot
do it (it was killed or crashed, or read-only mode is on), the button stays diverted and does nothing until the
device sleeps or is turned off and on, or PeriHub starts again: while it holds buttons, PeriHub writes their ids
down (`taken-buttons/` in its settings folder), and at the next connection it takes back those still diverted,
then gives back any that no longer has an action. It does so only when no other Logitech program runs, and never
for a control it did not write down.

## The thumb wheel done by PeriHub (experimental)

Only where the button actions are allowed (the MX Master 3S For Business, see below), the thumb wheel can be given
actions like a button, for every app or per app: **scroll sideways**, **zoom** (Ctrl held around one notch of the
scroll wheel) or **volume** (the media keys volume up `0xE9` and down `0xEA`), or nothing. In the rules and in the
list of what PeriHub took, the id `0x2150` stands for it (no 0x1B04 control has such an id).

- **Diverting** (Solaar's `ThumbMode`): `0x2150` function 2, `[mode, direction]`: bit `0x01` of the first byte
  sends the rotation to software instead of scrolling; the second byte (bit `0x01` inverted) is sent back as
  function 1 read it, so the direction does not change. Giving it back clears the bit the same way. Each write is
  read back with function 1. A thumb wheel another program diverted (the bit already set when PeriHub looks) is
  left alone.
- **Rotation** (Solaar's rule engine): `0x2150` event 0: bytes 0-1 the rotation since the last notification,
  signed 16-bit big-endian; byte 4 is `0` or `1` when the wheel starts turning, and PeriHub then drops what was
  left over from the turn before. PeriHub adds the rotation up and does one notch of the action every *step* units
  (5 unless the rule says, 1 to 1000). Negative rotation is "up" in Solaar's rules: PeriHub zooms in and turns the
  volume up with it, and scrolls left; which way the wheel turns for each has not been checked on a real mouse.

It is taken, given back, written down for a crash and taken back at the next start exactly as the buttons are
(`taken-buttons/`, the same file). The **scroll wheel is never diverted** (`0x2121`'s diverted bit is always sent
back as read): if PeriHub stopped without giving it back, the mouse could not scroll until it reset.

## Older office mice behind a Nano receiver

A Wireless Mouse M325 (wireless id `400a`, HID++ 2.0, firmware RQM 40.02.0020) behind a Nano receiver
(`046d:c52f`), from the reports of issues [#425](https://github.com/hex-dump/perihub/issues/425),
[#426](https://github.com/hex-dump/perihub/issues/426) and [#428](https://github.com/hex-dump/perihub/issues/428)
(`logitech-m325-nano-receiver.json` in the replay transcripts).

**The receiver.** Its HID++ collections (`ff00`, usages 1 and 2) are on **interface 1**, beside the consumer keys;
interface 0 is the mouse (the reports' HID collections; Solaar lists `c52f` as a Nano receiver on interface 1).
The Linux kernel's `hid-logitech-dj` drives it as a receiver for a mouse only, so no keyboard's typing is on that
node. Slot 1 holds the mouse; slots 2 to 6 answer HID++ 1.0 error `0x08` (nothing there). Slot 1 answered `0x09`
in the report of #425, sent by the same build that read the mouse in #426: the receiver's answer for a device that
is off or asleep, as for the other receivers. PeriHub never sends the receiver's own registers.

**The other Nano receiver, `046d:c534`** (sold with office mice such as the M220 and with keyboard and mouse sets):
no PeriHub report yet. Solaar lists it as a Nano receiver with its HID++ collections on interface 1 and two slots
(`base_usb.py`, `NANO_RECEIVER_C534`); the Linux kernel's `hid-logitech-dj` (`hid-ids.h`,
`USB_DEVICE_ID_LOGITECH_NANO_RECEIVER_2`) drives it as a HID++ receiver that is not only for a mouse. The kernel log
attached to [Ubuntu bug 2151217](https://bugs.launchpad.net/ubuntu/+bug/2151217) (`CurrentDmesg.txt`, a `c534`
with a keyboard and an M220) shows it: interface 0 is a keyboard, interface 1 the mouse, consumer and system
controls with the paired devices behind it, and the keyboard in slot 1 (wireless id `4023`) types through
interface 1, the node of HID++. PeriHub treats it like `c52f`, only reading what is paired with it, where the system
lets it open the receiver, such as on Windows; on Linux its udev rule leaves it closed.

**The Wireless Mouse M220** behind it, from the same bug (facts only, no PeriHub report yet): wireless id **`4091`**
("Logitech Wireless Mouse PID:4091 (M220), HID++ 4.5" in the bug's description; in slot 2 of the `c534` in its
kernel log, where `hid-logitech-hidpp` reports "HID++ 4.5 device connected"). It names itself "Wireless Mouse":
the kernel shows "Logitech Wireless Mouse", and `hid-logitech-hidpp` puts "Logitech " in front of the name a device
gives (`hidpp_prefix_name`). With no model in its name, PeriHub's test report and log call it "Wireless Mouse (4091)":
`4091` is the M220. PeriHub knows it by its features, as the M325, and only reads it; its features are not known yet.

**The mouse.** It lists no `0x2201` (adjustable DPI), no `0x8100` (onboard profiles) and `0x1b00`, an older version of
the reprogrammable controls that PeriHub does not use. Battery: `0x1000`. Two more features are read, function 0
only, and never written (bytes as Solaar reads them, `get_mouse_pointer_info` and `get_vertical_scrolling_info`;
facts only):

| Feature | Answer to function 0 |
|---|---|
| `0x2200` mouse pointer | bytes 0–1: the sensor's resolution in DPI, big-endian; byte 2: flags (acceleration and suggestions to the computer), shown as they came. The M325 answered `03 20 01`: 800 DPI |
| `0x2100` vertical scrolling | byte 0: the kind of wheel (kept as it came); byte 1: ratchets per turn; byte 2: lines per step. No report has shown the M325's answer yet |

## Not done, and why

- **Logitech Flow** (moving the pointer and the clipboard between computers) needs a program on each computer
  talking over the network; PeriHub only talks to the devices of this computer.
- **Easy-Switch**: read and shown (`0x1814` function 0), never switched (function 1 takes the device away).
- **MX Keys backlight (`0x1982`)**: read and shown; writing it is not offered, because no public source says
  whether function 1 is kept in the keyboard's memory, and no report shows a write and a power cycle
  ([logitech-keyboard-state.md](logitech-keyboard-state.md)).
- **Fn keys of the MX Keys**: no public source documents how the MX Keys swaps them, and the reports of #173 and
  #181 show no feature for it.

## Coverage and limits of #179

The capture supplies the feature indexes and DPI range. The tester verified setting and restoring DPI. The same tester, on an MX Master 3S For Business through a Logi Bolt receiver, also confirmed a software action on the Gesture button (Ctrl-Shift-V), the thumb wheel set to volume instead of sideways scroll, and that PeriHub put these settings back after the mouse was turned off and on. The tester also confirmed the thumb wheel set to zoom, that Back to the device's own wheels and buttons removed the assignments (device behaviour restored), and that closing PeriHub removed them and opening it again set them again.
Wheel settings, control flags, diversion notifications and restore failures are exercised with synthetic replies.
The Easy-Switch reply added to the replay is synthetic. Wheel speed scaling, Flow and switching hosts have no implementation here; thumb-wheel actions are synthetic too. MX Keys (#173) and MX Keys Mini (#181) keep their read-only
keyboard capabilities; neither report demonstrates Fn assignments or writable backlight settings.

PeriHub reads the wheel and remap values before changing them and compares each write with a fresh read.
A failed restore keeps the session backup for retry. Before taking a button, PeriHub checks its reporting
flags again and leaves an existing diversion alone. Primary, secondary, middle click and the mode switch
are outside the software-action allowlist. While diverted there is no native pass-through: a button with an action for
every app never does its own action while PeriHub runs. A button with actions for given apps only is diverted
only while one of them is in focus (see above). Removing its rules releases it. App detection uses the existing
focus backend; if it cannot identify an app, only the actions for every app count.

## What PeriHub never sends

`HidppDevice` refuses these whatever the access, before anything reaches the device:

- `0x1814` function 1 and up: switching to another computer would take the device away from this one.
- `0x1b04` function 3 with a flags byte other than `0x00` (remap only), `0x02`/`0x03` (give back or divert) and
  `0x22`/`0x33` (the same with raw XY), or with anything after the remapping: a persistent divert, the "force raw
  XY" flag and the analytics flags are never sent.
- Diverting any control other than Back, Forward and Gesture.

Button and thumb wheel actions are offered only on the MX Master 3S For Business, the model of #179's test report
(`actions_changeable` in `logitech.rs`); on other MX models the page says they need a test report first.
