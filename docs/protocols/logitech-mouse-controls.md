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
- The test report of issue #179: the feature table and the indexes above.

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
  PeriHub reads at most 32 controls.
- **`0x1814` function 0**: byte 0 how many computers the device can be paired with, byte 1 the one it is on
  (from 0). A count of 0, or a current one past the count, is read as an error.
- `0x1815` is not asked: it holds the names of the paired computers, which a public test report must not carry.

A control can be remapped to the control ids of every group its mask has (a control of group *g* is in mask bit
*g* - 1), and to its own id, which gives its own action back; PeriHub offers nothing for a control without the
reprogrammable flag or with an empty mask, and never for the left button (`0x0050`), whatever the device says.

## What PeriHub changes (experimental)

Only on a device behind a receiver that PeriHub does not only read, that has no onboard profiles, and whose
lights PeriHub does not drive (`controls_changeable` in `logitech.rs`), after the **No warranty** box:

- **`0x2110` function 1**, `[mode, threshold, 0]`: mode 1 free spin or 2 ratchet, the threshold 1 to 255. A 0
  leaves that value as it is, so the third byte, the default threshold, is never changed.
- **`0x2121` function 2**, `[mode]`: the high-resolution and inverted bits as chosen, the diverted bit sent back
  as it was read (PeriHub never takes the wheel's movement).
- **`0x2150` function 2**, `[diverted, inverted]`: the diverted byte sent back as it was read.
- **`0x1b04` function 3**, `[control id, 0, target id]`: the reporting flags byte is always 0, which changes no
  flag; only the remapping is sent, and only to a target of the control's own list.

Solaar calls a remapping temporary, and sets its settings again every time a device connects. PeriHub does the
same: what the user chose is kept in PeriHub's settings by the device's
settings key and set again every time the device connects or wakes up. **Back to the device's own** sends what the
device had when it connected, before PeriHub set anything, for what PeriHub changed, and stops setting them.
Nobody has tried any of this on a real device yet; whether the device keeps them while asleep is what the test
report asks.

## What PeriHub never sends

`HidppDevice` refuses these whatever the access, before anything reaches the device:

- `0x1814` function 1 and up: switching to another computer would take the device away from this one.
- `0x1b04` function 3 with a flags byte other than 0: diverting a control's presses to software (PeriHub does not
  act on them, so the button would do nothing).
