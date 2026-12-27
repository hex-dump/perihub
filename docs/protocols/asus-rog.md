# ASUS ROG and TUF mice

How PeriHub talks to ASUS ROG and TUF gaming mice. The first mouse tried with PeriHub on real hardware is an **ASUS
TUF Gaming Mini WL Mouse Miku** (`0b05:1c57`, 2.4 GHz receiver, Linux, issue #509): the tester confirmed firmware
`1.00.04`, receiver firmware `1.00.02`, profile 1 of 5, DPI levels `400 / 800 / 1600 / 3200` (800 active), polling rate
`1000 Hz`, button response `12 ms`, angle snapping `Off`, battery `72 %`, buttons, LED colour changes (`#2ed9c3` →
`#f10084` → `#ff00d4`), and saving LED settings to memory (`50 03`). Every other model still comes only from the
sources below, and every change PeriHub makes stays experimental until a full clean report confirms it.

Sources:

- Real hardware report: issue #509 (`0b05:1c57`, ASUS TUF Gaming Mini WL Mouse Miku on its 2.4 GHz receiver, Linux).
- [libratbag](https://github.com/libratbag/libratbag) (MIT): `src/asus.c`, `src/asus.h` and `src/driver-asus.c`,
  © 2021 Kyoken, the `data/devices/asus-*.device` files, real-device debug logs in issues #1524 (Chakram X), #1674
  (Chakram Core) and #1683 (Keris Wireless AimPoint wired), and pull requests #1880 and #1938 (which verified on real
  hardware that `51 31` sets both X and Y on `SEPARATE_XY_DPI` mice and that `DPI_COLORS` mice carry 3 RGB indicator
  bytes in bytes 6–8). The device table in `crates/perihub-core/src/peripheral/asus.rs` is taken from those files (see
  `THIRD-PARTY-NOTICES.md`).
- [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL-2.0-or-later), `AsusAuraMouseControllerDetect.cpp`,
  `AsusAuraMouseController.cpp` and `AsusAuraMouseDevices.h` (master of 2026-12): only facts were taken, no code.
  These are the interface number and usage page of each mouse's configuration collection, the 65-byte write (a report
  number 0, then 64 bytes), the firmware version byte offsets across wired and wireless generations (`12 00`), and the
  ids of the mice in "Mice libratbag does not have" below.
- [G-Helper](https://github.com/seerge/g-helper) (GPL-3.0), `app/Peripherals/Mouse/AsusMouse.cs`,
  `app/Peripherals/Mouse/Models/*.cs` (master of 2026-12), and the USB descriptor and hardware test of `0b05:1c57` in
  issue #5723: only facts were taken, no code. For the mice libratbag has no file for: how many DPI levels, profiles
  and lighting zones each has, its DPI range and step, the top of its brightness, the interface it opens (`mi_0N`),
  which mice are editions of another one, which read DPI from the X and Y block (`12 04 02`) and whether they carry a
  per-level indicator colour, and the battery query (`12 07`, percentage vs 25% steps, charging byte).
- [OpenMouse mouse-protocol](https://github.com/OpenMouse-Project/mouse-protocol) (AGPL-3.0), commit 7f0c253 and
  master: only facts, no code, for the points named below about the Gladius II Core, the AimPoint, the Harpe Ace Mini
  (including `12 00` BCD firmware at bytes 14–16 and `12 07` battery/charging bytes), and the Gladius II ASCII firmware
  at bytes 4–7.

## Transport

- The mouse's configuration collection has the vendor usage page `0xFF01`. It is on USB interface 0 on most mice
  (including the TUF Gaming Mini WL Mouse Miku `1c56`/`1c57`, confirmed by the `1c57` USB descriptor in G-Helper
  issue #5723, where interface 0 holds only `0xFF01`, interface 1 is the mouse, and interface 2 holds the keyboard and
  consumer collections), on interface 2 on the Gladius II (also the Origin, its editions and the Gladius II Wireless),
  Pugio, Strix Impact, TUF Gaming M5 and TUF Gaming M3 Gen II, and on interface 1 on the TUF Gaming M3 (OpenRGB;
  G-Helper agrees for the mice it has).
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
| `12 07` | Battery and power | — | byte 4: level (`0`–`100` % or `0`–`4` × 25 %), byte 9: charging (`> 0`) |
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
- Firmware layout differs by generation and connection (confirmed across issue #509, libratbag issues #1524/#1674/#1683,
  OpenRGB `AsusAuraMouseController.cpp`, and OpenMouse captures):
  - **Newer wireless firmware** (bytes 12–13 are `ff ff`, as on `1c57` in #509, Chakram X `1a1a`, Keris Wireless
    AimPoint `1a68`, Gladius III Wireless AimPoint `1a72`, and Harpe Ace Mini `1b65`): bytes 16.15.14 hold the mouse's
    BCD version (`major.minor.build`, e.g. `04 00 01` → `1.00.04` in #509) and bytes 6.5.4 hold the receiver's BCD
    version (with byte 7 = `00`, e.g. `02 00 01` → `1.00.02` in #509, matching `REV_0102` in the `1c57` USB
    descriptor). When the same newer mouse is plugged in by cable (e.g. Keris Wireless AimPoint `1a66`), bytes 12–13
    are still `ff ff`, bytes 14–16 are `00 00 00`, and bytes 6.5.4 hold the mouse's own version (`09 00 03` → `3.00.09`).
  - **Older wireless firmware** (bytes 12–13 are not `ff ff`): bytes 15.14.13 hold the mouse's BCD version and bytes
    6.5.4 hold the receiver's BCD version.
  - **Wired mice whose upper slot is all zero**: bytes 6.5.4 hold the mouse's BCD version when byte 7 is `00` (e.g.
    Chakram Core `07 00 01 00` → `1.00.07`), or bytes 4–7 hold four ASCII digits on the oldest wired generation such as
    the Gladius II (`30 31 39 35` → `"0195"`).
  - Reading bytes 15.14.13 unconditionally on newer wireless mice produced `"0.04.ff"` on #509 (`1c57`) and
    `"12.11.ff"` on Chakram X because byte 13 is `ff`. PeriHub checks bytes 12–13 for `ff ff` to pick bytes 14–16 vs
    13–15, validates BCD digits, falls back to bytes 4–6 (or ASCII 4–7) when the upper slot is empty, and reports the
    receiver version separately in `details` when both slots carry valid versions.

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
  same way (confirmed on `0b05:1c57` in issue #509: `07 00 07 00`, `0f 00 0f 00`, `1f 00 1f 00`, `3f 00 3f 00` =
  400, 800, 1600, 3200 DPI).
  - On mice **without** per-level DPI indicator colours (such as the TUF Gaming Mini WL Mouse Miku `1c56`/`1c57`: both
    libratbag and G-Helper issue #5723 agree `51 31 <level> 00 <lo> <hi>` sets both X and Y with `(dpi - 50) / 50`),
    PeriHub writes DPI with `51 31`, checks via `12 04 02` that both X and Y updated together (refusing and undoing
    before saving if only X moved), and leaves DPI read-only whenever any level on the mouse already has X != Y so it
    never flattens a custom X/Y split.
  - On mice with per-level DPI indicator colours (`DPI_COLORS`: Chakram X, Gladius III Wireless AimPoint, Harpe Ace
    Mini; libratbag PR #1938, G-Helper and OpenMouse), bytes 6–8 of `51 31` write the level's RGB colour and sending
    zeros blanks it. PeriHub does not write DPI on `DPI_COLORS` mice yet.

### LEDs (`12 03`)

- Most mice: one answer holds every LED, 5 bytes each from byte 4: mode, brightness, red, green, blue.
- `SEPARATE_LEDS`: asked one LED at a time (byte 2 = LED). Its 5 bytes are at byte 4.
- `LED_V2`: asked one LED at a time. Mode at byte 4, brightness at 5 (`0`–`100` %, step 1), colour at 6–8 (used by the
  ROG Strix Impact III `1a88`).
- `BRIGHTNESS_255`: brightness in byte 5 of `12 03` and `51 28` uses a `0`–`255` scale (as libratbag's
  `ASUS_QUIRK_RAW_BRIGHTNESS` documents for `1c56`/`1c57`, MIT). On the TUF Gaming Mini WL Mouse Miku (`0b05:1c57`,
  1 zone), issue #509 observed byte 5 = `0x32` (50/255 ≈ 20 %) in the first report and `0xff` (255/255 = 100 %) in the
  follow-up report (comment #3), confirming the `0`–`255` scale rather than `LED_V2`'s `0`–`100` %. PeriHub scales
  `0`–`255` ↔ `0`–`100` % with symmetric rounding (`(raw * 100 + 127) / 255` on read, `(pct * 255 + 50) / 100` on
  write), so every `0`–`100` % value round-trips identically on read-back.
- Brightness: 0–4 on most mice. On the remaining `RAW_BRIGHTNESS` mice (Chakram X, Gladius III, Gladius III Wireless,
  Gladius III Wireless AimPoint), libratbag and G-Helper disagree on `0`–`255` vs `0`–`100` and none has been tried
  with PeriHub yet, so **PeriHub keeps their brightness as it is**.
- Modes, by number: 0 static, 1 breathing, 2 colour cycle, 3 rainbow wave, 4 reactive, 5 custom, 6 battery. The
  Pugio numbers them differently: 3 is its colour cycle. PeriHub offers only static, breathing and colour cycle.

### Battery (`12 07`)

From G-Helper (`AsusMouse.cs` and per-model overrides, including the `0b05:1c57` test in issue #5723) and OpenMouse
(verified on real Harpe Ace Mini hardware); facts only, no code:

- Request: `12 07` (64-byte output report, all remaining bytes zero).
- Answer: bytes 0–1 echo `12 07`; byte 4 holds the battery level; byte 9 is non-zero while charging.
  - Newer wireless models (`BATTERY_PCT`: Chakram X, Gladius III Wireless, Gladius III Wireless AimPoint, Harpe
    Wireless, Harpe Ace Mini, Keris Wireless AimPoint, Spatha X, TUF Gaming Mini WL Mouse Miku): byte 4 is a direct
    percentage `0`–`100` (confirmed on `0b05:1c57` in issue #509 comment #3: `12 07 00 00 48 02 14 97 0f 00 00 01` →
    `0x48` = 72 %, not charging).
  - Older wireless models (`BATTERY_STEPS`: Chakram, Gladius II Wireless, Keris Wireless, Pugio II, Strix Impact II
    Wireless): byte 4 is `0`–`4`, multiplied by 25 for the percentage.
  - ROG Strix Carry (`18b4`) uses byte 6 instead of byte 4 and is left without battery reading.
- Wireless mice answer `0` when asleep or unavailable (OpenMouse, G-Helper), so PeriHub treats `0` while not charging
  (or any out-of-range value, timeout, or `ff aa` refusal) as `None` without marking the mouse read-only. Wired-only
  models are never sent `12 07`.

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
- Switching profiles (`50 02`), button bindings (`51 21`), power settings (`51 37`), separate X/Y DPI editing, DPI on
  `DPI_COLORS` mice or mice whose sources disagree, brightness on `RAW_BRIGHTNESS` mice, and battery on ROG Strix Carry.
