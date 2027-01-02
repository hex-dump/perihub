# Logitech G910 Orion Spectrum keyboard on its cable

How PeriHub reads and changes the Logitech G910 Orion Spectrum (`046d:c335`) on its USB cable. It speaks Logitech's
HID++ 2.0 on a vendor collection of its own and shares most of its driver with the PRO K/DA
(`crates/perihub-core/src/peripheral/logitech_pro_kda.rs`, parameterized by `Board`; see also
[logitech-pro-kda.md](logitech-pro-kda.md)). The keyboard ships as experimental: nobody has tried a change on a real
G910 with PeriHub yet.

The G910 Orion Spark (`046d:c32b`) stays read-only in `hidpp/direct.rs`: no test report has confirmed its feature table
order, its `0x8070` or `0x8080` versions, or whether `0x00c1` sits at index `0x0c` on that model.

## Sources

Facts only from GPL projects, described here in our own words; no code was copied and no decompiled official software
was used.

- **The keyboard itself** ([issue #374](https://github.com/hex-dump/perihub/issues/374), Windows, PeriHub 0.15.0
  request and 0.18.1 test report): its HID collections, HID++ 4.2 at device index `ff` on `ff43/0602`, firmware
  U1 06.02.0007 and BOT 14.00.0007, its feature table in order (indexes `01` to `11`), polling rates (1, 2, 4 and
  8 ms), two `0x8070` v3 zones with their effect lists, `0x8080` v0, and layout code `04` (German ISO). Marked
  **(G910)**.
- **Logitech's own specifications**, read from the copy kept in [logirgb](https://github.com/mevdschee/logirgb) (MIT,
  commit ac77dbb, `research/drive-download.zip`): "x8070 - Color LED Effects" version 7, "x8060 - Report Rate"
  version 0, "x4522 - Disable Keys By Usage" version 0, and the HID++ 2.0 draft of 2012-06-04.
- **g810-led** (GPL-3.0, commit `efa3c35`, `src/classes/Keyboard.cpp`, `Keyboard.h`, `src/helpers/help.h` and
  `help.cpp`, plus issues #45, #52, #63, #64 and #157): facts only. On the G910 it sends per-key writes and commit to
  index `0f`, zone effects and startup mode to index `10`, and indicators to index `0c` (which on `046d:c335` is
  `00c1` DFU control: PeriHub never touches it). Its help text flags `poweronfx` and `userstoredlighting` for the G910
  while noting that effects are only tested on G512, G810 and G Pro. Issues #45, #52, #63 and #64 document firmware
  crashes when commands overlap without waiting for reads or with less than about 1.1 ms between writes.
- **keyleds** (GPL-3.0, commit `1713616`, `libkeyleds/include/keyleds.h`, `CHANGELOG.rst`, issues #15 and #17): facts
  only. Its `0x8080` block ids (`0001` keys, `0002` media, `0004` G keys, `0010` logo and badge, `0040` modes). Issue
  #15 notes empty key blocks on the G910. Issue #17 includes `keyledsctl` output from a real G910 Orion Spectrum
  (`046d:c335`): the media keys are blue on/off only (not RGB), the logo and the badge are keys 1 and 2 of block
  `0010` and follow the logo zone during effects, and the Game and Light buttons are not RGB-capable.
- **OpenRGB** (GPL-2.0-or-later, master of 2026-11, `Controllers/LogitechController/LogitechHIDPP20Controller/`):
  facts only. The read functions of `0x8080` (functions 0, 1 and 2), very long reports on `ff43/0604`, waiting for
  each write's answer before the next, and that effect intensity is ignored on the G810 and G910.

## Collections and Linux safety

In the Windows report **(G910)**, interface 1 lists `000c/0001` (consumer keys, report id `02`, 2 bytes), `ff43/0602`
(HID++ long reports, id `11`, 20 bytes in and out) and `ff43/0604` (HID++ very long reports, id `12`, 64 bytes in and
out). Windows exposes each collection as its own path, so PeriHub opens `0602` for requests and `0604` for per-key
frames and replies.

In the Linux test report ([issue #679](https://github.com/hex-dump/perihub/issues/679), PeriHub 0.21.0, Linux x86_64),
the system report descriptors confirm that interface 1 carries keyboard typing alongside the HID++ collections (and
its interface 1 descriptor is byte-for-byte identical to the PRO K/DA `046d:c339`):

- `interface 0`: `0001/0006` (keyboard); hex
  `05010906a101050719e029e71500250175019508810295017508810195037501050819012903910295057501910195067508150026ff00050719002aff008100c0`
- `interface 1`: `0001/0006` (20-byte NKRO keyboard, report id `01`), `000c/0001` (consumer keys, id `02`), `ff43/0602`
  (HID++ long, id `11`), `ff43/0604` (HID++ very long, id `12`); hex
  `05010906a1010507190029e7150026e7007508951485018100c0050c0901a1018502150025017501950709b509b609b709cd09e909ea09e2810295018101c00643ff0a0206a101851175089513150026ff000902810009029100c00643ff0a0406a10185127508953f150026ff000904810009049100c0`

Because interface 1 shares one hidraw node with keyboard input, PeriHub refused to open `046d:c335` on Linux (0 writes),
keeps it in `CLOSED_ON_LINUX` in `hidpp/direct.rs` (`opened_on_linux` false), and leaves it out of the udev rule.

## Feature table

The keyboard lists these features from index 1 **(G910)**:

| Index | Feature | What it is | What PeriHub does |
|---|---|---|---|
| `01` | `0001` v1 | feature set | reads the table |
| `02` | `0003` v1 | device information | reads the firmware (function 1) |
| `03` | `4522` v0 | disable keys by usage (game mode) | function 0 read; functions 1 to 3 sent on request |
| `04` | `0005` v0 | device name and type | reads the name (`G910 Orion Spectrum`) |
| `05` | `1e00` v0 | enable hidden features, hidden | never called |
| `06` | `4540` v0 | keyboard layout | reads it (`04`: German ISO) |
| `07` | `1eb0` v0 | no public name, hidden | never called |
| `08` | `8010` v0 | G keys | never called by this driver |
| `09` | `8020` v0 | M keys | never called by this driver |
| `0a` | `8030` v0 | MR key | never called by this driver |
| `0b` | `8060` v0 | report rate | reads and changes it (1, 2, 4, 8 ms) |
| `0c` | `00c1` v0 | DFU control, unsigned (firmware updates) | **never called** |
| `0d` | `1801` v0 | no public name, hidden | never called |
| `0e` | `1802` v0 | device reset, hidden | never called |
| `0f` | `8080` v0 | per-key lighting | reads and changes `0001` and `0004` only |
| `10` | `8070` v3 | colour LED effects | reads and changes zones (and startup if reported) |
| `11` | `1821` v0 | no public name | never called |

The command list is fixed before reading (`G910_COMMANDS`). If a keyboard reports any feature in `used` at a different
index, the page becomes read-only with the reason. Unlike the PRO K/DA, the G910 has no `0x40a2` (Fn inversion).

**Index `0c` hazard:** g810-led sends indicator colours (`0040`) to index `0c` on its `g910` model. On the G910
Orion Spectrum of issue #374, index `0c` is `0x00c1` (unsigned DFU control). PeriHub never lists `0c` in
`G910_COMMANDS`, never sends anything to it, and leaves `0040` out of the G910's `key_types`.

## 0x8070 v3 colour LED effects and persistence

Issue #374 reports **(G910)**:

- Zone 0 at location 1 (keys): effect ids `0` (off), `1` (fixed colour), `10` (`0x0a` breathing), `3` (colour cycle),
  `4` (colour wave), `5` (starlight).
- Zone 1 at location 2 (logo): effect ids `0`, `1`, `10`, `3`.

The direct-device read in PeriHub 0.18.1 did not print `0x8070`'s `nv_caps` or `ext_caps`, so whether this G910
supports reading the active effect or saved effect via function 14 was unconfirmed until [issue #660](https://github.com/hex-dump/perihub/issues/660)
(Windows, PeriHub 0.21.0, same firmware U1 06.02.0007 / BOT 14.00.0007, layout `0x4540 = 01` US ANSI, 120 LEDs read,
`0x8060 = 01` / 1000 Hz confirmed by the tester). On that unit, `0x8070` function 0 answered `02 00 01`
(`nv_caps = 0001`, `ext_caps = 0000`) and function 4 `00 01` answered `01` (startup effect On), so zone effects are not
readable via function 14 and PeriHub falls back to `blind_lighting` and `startup_alone`
(`crates/perihub-core/tests/fixtures/transcripts/logitech-g910-orion-spectrum.json` replays it). Because `cannot_save`
refuses saving anything except the startup effect alone when `startup_alone` is active, `PeripheralInfo::save_partial`
marks this so **Test my device** tests polling rate in RAM (`save: false`) instead of trying to save it to memory.

The driver handles both possibilities:

- **If `ext_caps & 0x0001` is set and function 14 answers for persistence 0 (RAM) and 1 (saved)**: PeriHub shows the
  current zone effects, **Apply** sets them in RAM (persistence `0`), and **Save to memory** (behind No warranty,
  backup, read-back via function 14 persistence `1`, and 15-second undo) stores both zones (persistence `1`) and can
  change the startup effect (`0x10` function 5 `00 01 <1|2>`).
- **If function 14 persistence 1 fails (as on the PRO K/DA of issue #40) or `ext_caps & 0x0001` is clear**: zone
  effects are never saved because they cannot be read back.
  - If `nv_caps & 0x0001` is set and function 4 `00 01` reads cleanly, **Save to memory** offers the startup effect
    alone (`startup_alone`), normalizing `0` ("never changed") to `1` ("On") so undo always has a valid value to write
    back and verify. Saving anything alongside it is refused.
  - If function 14 persistence 0 is unavailable or fails, PeriHub keeps `blind_lighting` active for both zones: it
    exposes write-only controls for a fixed colour and the non-colour effects (off, colour cycle, waves) sent in RAM
    (persistence `0`), so the owner can still stop the default rainbow even without read-back.

As documented by g810-led (issues #45, #52, #63 and #64), the G910 firmware can hang when commands arrive too close
together without waiting for a read. PeriHub waits for each 20-byte reply and pauses 2 ms after every change sent to
the G910 (`Board::pause`).

## 0x8080 v0 per-key lighting

PeriHub uses feature index `0f` for all `0x8080` reads (functions 0, 1, 2) and writes (function 3 as a 64-byte very
long report on `0604`, function 5 commit as a 20-byte report on `0602`).

Only two block types are queried and written:

- `0001` (standard keys by HID usage);
- `0004` (G keys, starting at G1).

Left out on purpose:

- `0002` (media keys): blue on/off only, not RGB (keyleds issue #17).
- `0010` (logo and badge): controlled by zone 1 (location 2) in `0x8070` (keyleds issue #17).
- `0040` (indicators): g810-led sends them to index `0c` (DFU control on `046d:c335`), and keyleds reports that Game
  and Light are not RGB-capable on the G910.

Because g810-led sends per-key colours without stopping a zone effect first, `stops_effect` is `false` for the G910.
When the user selects "Colours per key", PeriHub remembers whatever zone 0 reported right after the frame
(`under_frame`) and keeps showing "Colours per key" while zone 0 continues to report that same state. Per-key colours
are never saved to the keyboard's memory. Whether the G910 lets a running zone effect paint over per-key colours (as
the PRO K/DA did) is **unconfirmed** until tested on hardware.

## Not verified on hardware yet

- `0x8070` `nv_caps` and `ext_caps` values, and whether function 14 works for persistence `0` and `1`.
- Whether **Apply** stops the default rainbow on both zones, whether **Save to memory** persists an effect across
  unplugging, and whether the startup effect (`0x10` fn 5 `00 01 <1|2>`) keeps it off at boot.
- Whether `0x8080` v0 per-key colours stay visible without stopping zone 0's effect first, and how many `0001` and
  `0004` LEDs this unit reports.
- Polling rate (`0x8060` at `0b`) and game mode key disabling (`0x4522` at `03`) changes.
- Whether the 2 ms pause after writes prevents firmware hangs during multi-packet per-key updates.
