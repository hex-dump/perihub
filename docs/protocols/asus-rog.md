# ASUS ROG and TUF mice

How PeriHub talks to ASUS ROG and TUF gaming mice. **No mouse has been tried with PeriHub yet**: everything here
comes from the sources below, and every change PeriHub makes is experimental until someone confirms it.

Sources:

- [libratbag](https://github.com/libratbag/libratbag) (MIT): `src/asus.c`, `src/asus.h` and `src/driver-asus.c`,
  © 2021 Kyoken, and the `data/devices/asus-*.device` files. The device table in
  `crates/perihub-core/src/peripheral/asus.rs` is taken from those files (see `THIRD-PARTY-NOTICES.md`).
- [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL-2.0-or-later), `AsusAuraMouseControllerDetect.cpp`
  and `AsusAuraMouseController.cpp`: only facts were taken, no code. These are the interface number and usage page
  of each mouse's configuration collection, and the 65-byte write (a report number 0, then 64 bytes). Its list of ASUS
  mice (`AsusAuraMouseDevices.h`, master of 2026-12) also gives the ids of the mice in "Mice libratbag does not have"
  below.
- [G-Helper](https://github.com/seerge/g-helper) (GPL-3.0), `app/Peripherals/Mouse/Models/*.cs`, master of 2026-12:
  only facts were taken, no code. For the mice libratbag has no file for: how many DPI levels, profiles and lighting
  zones each has, its DPI range and step, the top of its brightness, the interface it opens (its `mi_0N` path),
  which mice are editions of another one, and which read DPI from the X and Y block and give each level a colour.
- [OpenMouse mouse-protocol](https://github.com/OpenMouse-Project/mouse-protocol) (AGPL-3.0), commit 7f0c253: only
  facts, for the points named below about the Gladius II Core, the AimPoint and the Harpe Ace Mini.

## Transport

- The mouse's configuration collection has the vendor usage page `0xFF01`. It is on USB interface 0 on most mice,
  on interface 2 on the Gladius II (also the Origin, its editions and the Gladius II Wireless), Pugio, Strix Impact,
  TUF Gaming M5 and TUF Gaming M3 Gen II, and on interface 1 on the TUF Gaming M3 (OpenRGB; G-Helper agrees for the
  mice it has).
- PeriHub sends an **output report** of 64 bytes with no report number (through hidapi: `00` followed by the 64
  bytes) and reads the answer, a 64-byte **input report**. OpenRGB drops any answer left waiting before it sends.
  PeriHub does the same.
- Bytes 0–1 of a request are the command. Byte 0 is `12` for the commands that read, and `50` or `51` for the ones
  that change something.
- An answer that starts `ff aa` means the mouse is asleep, disconnected from its receiver, or in a state where it
  refuses the request (libratbag `ASUS_STATUS_ERROR`).
- Integers are little-endian.

## Commands

| Bytes 0–1 | What | Request | Answer |
|---|---|---|---|
| `12 00` | Profile and firmware | — | see below |
| `12 03` | LEDs | byte 2: `00`, or the LED number on mice with separate LEDs | see below |
| `12 04` | Settings | byte 2: `00`, or `02` for separate X and Y DPI | see below |
| `12 05` | Button bindings | byte 2: group (`00`, or `01` for the second group) | see below |
| `51 31` | Set one setting | byte 2: field, bytes 4–5: value | |
| `51 28` | Set one LED | byte 2: LED, 4: mode, 5: brightness, 6–8: red, green, blue | |
| `51 21` | Set one button | bytes 4–5: button code, `01`; 6–7: action code, action type | |
| `50 02` | Switch to profile | byte 2: profile (from 0) | |
| `50 03` | Save to the mouse's memory | — | |
| `12 12` | Identify a mouse behind the ROG Omni receiver | byte 2: `02` | |

`12 12` and `50 02` are not used: PeriHub does not open the Omni receiver, and never switches profiles. libratbag
switches to each profile in turn to read all of them, which is a change. PeriHub only reads the active one.
`51 21` is not used yet either.

### Profile and firmware (`12 00`)

- Byte 10: active profile, from 0. On mice with the `STRIX_PROFILE` quirk, byte 9.
- Byte 11: active DPI level, from 1 (0: none).
- Firmware: bytes 15.14.13 (primary), and 6.5.4 (secondary, the receiver of wireless mice).

### Settings (`12 04`, byte 2 = `00`)

The fields are numbered in order: the DPI levels first (two or four), then polling rate, button response and angle
snapping. `51 31` takes the field's number in byte 2. The polling rate is therefore field 2 on a mouse with two DPI
levels and field 4 on one with four.

| | 2 DPI levels | 4 DPI levels | 4 levels, `SETTINGS_V2` |
|---|---|---|---|
| DPI levels | bytes 4–7, 2 bytes each | bytes 4–11 | bytes 4–11 |
| Polling rate | bytes 8–9 | bytes 12–13 | byte 12, low 3 bits |
| Button response | bytes 10–11 | bytes 14–15 | byte 14 |
| Angle snapping | bytes 12–13 | bytes 16–17 | byte 16 |

- A DPI level is stored as `(dpi − 50) / 50`, so 0 is 50 DPI. Mice with the `DOUBLE_DPI` quirk store half the DPI:
  the value is doubled after that.
- Polling rate: index into 125, 250, 500, 1000 Hz.
- Button response (debounce): index into 4, 8, 12 … 32 ms.
- Angle snapping: 0 off, 1 on.
- With byte 2 = `02` (mice with `SEPARATE_XY_DPI`), bytes 4–19 hold four pairs of X and Y, 2 bytes each, stored the
  same way. libratbag sets only one value per level on these mice, and it is not known whether that sets X, Y or
  both, so **PeriHub does not change their DPI**.

### LEDs (`12 03`)

- Most mice: one answer holds every LED, 5 bytes each from byte 4: mode, brightness, red, green, blue.
- `SEPARATE_LEDS`: asked one LED at a time (byte 2 = LED). Its 5 bytes are at byte 4.
- `LED_V2`: asked one LED at a time. Mode at byte 4, brightness at 5 (0–100 %), colour at 6–8.
- Brightness: 0–4 on most mice. libratbag sends it unscaled on `RAW_BRIGHTNESS` mice, whose range is not known, so
  **PeriHub keeps their brightness as it is**.
- Modes, by number: 0 static, 1 breathing, 2 colour cycle, 3 rainbow wave, 4 reactive, 5 custom, 6 battery. The
  Pugio numbers them differently: 3 is its colour cycle. PeriHub offers only static, breathing and colour cycle.

### Button bindings (`12 05`)

Seventeen pairs from byte 4: action code and action type (0 key, 1 mouse button; code `ff` is disabled). Which
physical button each pair belongs to is the mouse's button mapping. By default it is left, right, middle, back,
forward, DPI, wheel up, wheel down; some mice list their own.

Button and action codes: `f0` left, `f1` right, `f2` middle, `e4`/`e1` back, `e5`/`e2` forward, `e6` DPI cycle,
`e7` DPI target, `e8` wheel up, `e9` wheel down, `ea`–`ef` side buttons A–F, `d0`–`d3` joystick, `d7`/`d8`/`da`/`db`
joystick axes. Key codes follow the USB HID keyboard usages for letters, digits and F-keys.

## Saving

libratbag sends the `51` commands, then `50 03` to store them. That suggests the `51` commands alone last only until
the mouse is turned off, but nobody has confirmed it. PeriHub therefore treats **every** change as one that may stay:
it saves a backup first, reads the settings back after the change, and puts the backup back after 15 seconds unless
the user keeps the change. **Save to the mouse's memory** (`50 03`) comes only after the No warranty box.

## Mice libratbag does not have

OpenRGB lists more ASUS mice than libratbag. PeriHub adds those for which G-Helper gives the figures above, each with
the interface OpenRGB and G-Helper give. **None has been tried.** Where the sources disagree, or only one of them
speaks about something that would be written, PeriHub does not write it until a test report tells.

- **Editions of a mouse PeriHub has**, with that mouse's figures: the ROG Gladius II Origin COD (`18b1`, as the Gladius
  II Origin), and the ROG Strix Impact II Electro Punk (`1956`) and Moonlight White (`19d2`, as the Strix Impact II).
  libratbag and G-Helper agree on how the Gladius II Origin stores its DPI, so the COD's is changed. They disagree for
  the Strix Impact II, so the DPI of its two editions is shown, not changed. G-Helper gives the COD one profile where
  libratbag gives the Origin three: PeriHub never switches profiles, so only the number shown depends on it.
- **The ROG Gladius III** (`197b`) and **Gladius III Wireless** (`197d` on its cable, `197f` through its receiver):
  4 DPI levels from 100 to 26000 in steps of 50, 5 profiles, 3 lighting zones. Their brightness goes to 100, so
  PeriHub treats them as `RAW_BRIGHTNESS` mice and keeps it as it is. G-Helper asks them for one zone at a time, as
  `SEPARATE_LEDS` does.
- **The ROG Gladius II Wireless** (`18a0`; 2 levels up to 16000, 1 profile, 2 zones), **ROG Pugio II** (`1906` on its
  cable, `1908` through its receiver; 4 levels up to 16000, 3 profiles, 3 zones), **TUF Gaming M3** (`1910`; 4 levels
  up to 7000, 1 profile, 1 zone) and **TUF Gaming M5** (`1898`; 2 levels up to 6200, 3 profiles, 1 zone). G-Helper
  steps their DPI by 100 and codes a level as `(DPI − 100) / 100`, which is what libratbag calls `DOUBLE_DPI`. On
  some mice that both describe (the Gladius II, Strix Impact II and TUF Gaming M4 Air), libratbag and G-Helper disagree
  on it, and a wrong choice would store half or twice the DPI asked for, with a read-back that still matches. **Their
  DPI is shown, not changed.** The number shown may itself be twice or half the real one.
- **The ROG Gladius II Core** (`18dd`) is **only read**. G-Helper treats it as a Strix Impact II with two lighting
  zones and four DPI levels; OpenMouse gives it two levels and says it borrowed that from another mouse. The number of
  levels decides where every other setting is written.
- **The ROG Gladius III Wireless AimPoint** (`1a70` on its cable, `1a72` through its receiver; 4 levels from 100 to
  36000 in steps of 50, 5 profiles) and **ROG Harpe Ace Mini** (`1b63`, on its cable; up to 42000). G-Helper reads
  their DPI from the X and Y block (`12 04 02`) and writes a colour with each level. PeriHub writes no colour, so
  **their DPI is shown, not changed**. Their brightness goes to 100 and is kept as it is. The AimPoint has one lighting
  zone for OpenRGB and OpenMouse (G-Helper lists three): PeriHub offers the one. The Harpe Ace Mini has one zone for
  everyone, but libratbag numbers the only zone of its sibling Harpe Wireless 0, while OpenMouse, which tried the Mini,
  uses 1: **PeriHub leaves its lighting alone**.
- No source used here counts their buttons: PeriHub shows the first bindings of the default map.

Left out: `189e`, which OpenRGB gives both to a Gladius II Wireless (interface 1, usage page `ff13`) and to a Strix
Impact II Gundam; the Gladius III Core (`1c8d`), for which no source gives the figures; the Bluetooth ids of the
Gladius III Wireless (`1981`) and Keris Wireless (`1962`), since PeriHub does not reach ASUS mice over Bluetooth; and
the Harpe Ace Mini behind the ROG Omni receiver.

## What PeriHub leaves out

- The ROG Omni receiver (`0b05:1ace`) and the mice that use it (Strix Impact III Wireless): it is shared by several
  devices, uses report number 3, and may carry a keyboard's typing.
- Switching profiles, button bindings, DPI on mice with separate X and Y DPI or whose sources disagree, and
  brightness on `RAW_BRIGHTNESS` mice.
- Battery: libratbag does not read it.
