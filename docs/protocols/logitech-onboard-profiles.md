# Logitech onboard profiles: the profile list and the factory profiles

This page describes, in our own words, how a Logitech HID++ mouse with onboard profiles (feature
`0x8100`) decides which profiles it uses, and what PeriHub does with a mouse nothing was ever saved
to. PeriHub's code for this is written from this page. No code from other projects was copied or
translated.

Sources studied (read only, for the protocol facts):

- [libratbag](https://github.com/libratbag/libratbag) (MIT), `hidpp20.c`: the profile list
  ("dictionary"), its checksum, the fallback to the factory profiles, how a commit writes the
  profiles and then the list, the G305 that refuses to read a list that was never written;
  `driver-hidpp20.c` and `libratbag.c`: a disabled profile is never selected.
- [Solaar](https://github.com/pwr-Solaar/Solaar) (GPL-2.0), `hidpp20.py` and
  `settings_templates.py`: the factory list in sector `0x0100`, and profiles selected by their
  two-byte address, `0x01nn` for a factory profile.
- A real G502 HERO (`046d:c08b`, firmware U1 27.03), which has a profile list of its own:
  everything marked **(G502)**.
- libratbag pull requests [#1676](https://github.com/libratbag/libratbag/pull/1676) (support for the
  PRO X Superlight 2, by Nathan Rossi) and [#1806](https://github.com/libratbag/libratbag/pull/1806)
  (a probe failure on the same mouse, by nt-slug), both still open and both MIT like the project:
  the extended DPI and polling rate features and profile format 7, tried on a real PRO X 2.
- Issues [#15](https://github.com/hex-dump/perihub/issues/15) and
  [#20](https://github.com/hex-dump/perihub/issues/20): the memory formats of a G502 X Wireless and
  of a G502 HERO with newer firmware.
- libratbag's `data/devices/logitech-g604.device` (MIT) and its issue
  [#1477](https://github.com/libratbag/libratbag/issues/1477), which holds the debug log of a G604
  behind a LIGHTSPEED receiver (every request and answer): everything marked **(G604)**.
- [Solaar](https://github.com/pwr-Solaar/Solaar) (GPL-2.0), `base.py`: how a Bluetooth Low Energy
  device is addressed and how it answers, and how long it waits for an answer; `device.py` (long reports
  over Bluetooth), `hidpp20.py` (`OnboardProfiles`) and `settings_templates.py` (`OnboardProfiles`): the
  same memory writes and profile switches on every connection.
- libratbag's `src/hidpp20.c` (`hidpp20_request_command`, `hidpp20_onboard_profiles_write_sector`,
  `hidpp20_onboard_profiles_commit`) and `src/hidpp-generic.c` (MIT), and the Linux kernel's
  `drivers/hid/hid-logitech-hidpp.c` (GPL-2.0): long reports where a device has no short one, and how long
  each waits for an answer.
- For profile format 4 and the lights of the G903 HERO (issues [#22](https://github.com/hex-dump/perihub/issues/22)
  and [#115](https://github.com/hex-dump/perihub/issues/115)): libratbag's issue
  [#774](https://github.com/libratbag/libratbag/issues/774) (a G903 HERO refused as "profile layout not supported:
  0x04", with its debug log), its pull requests [#777](https://github.com/libratbag/libratbag/pull/777) (format 4
  accepted) and [#778](https://github.com/libratbag/libratbag/pull/778) (0x8071), both merged in July 2019, and its
  `src/driver-hidpp20.c` and `data/devices/logitech-g502-x-plus.device`, `logitech-g705.device` (MIT);
  Solaar's `hidpp20.py` (`OnboardProfile`, `OnboardProfiles`); [libhidpp](https://github.com/cvuchener/hidpp)
  (GPL-3.0), `src/libhidpp/hidpp20/ProfileFormat.cpp` and `profile_format.md`; the research notes of
  [logirgb](https://github.com/mevdschee/logirgb) (MIT), `research/8100-onboard-profiles.md`, with its tests on a
  G502 SE HERO. Logitech has not published a `0x8100` specification: its public HID++ folder (the copy in logirgb's
  `research/drive-download.zip`) has `0x8070` and `0x8071` but no `0x8100`. See
  [Profile format 4](#profile-format-4-the-g903-hero) and [Lights through 0x8071](#lights-through-0x8071-on-a-mouse).

- For profile format 1 and the lights without colour of the G502 Proteus Core (issue [#159](https://github.com/hex-dump/perihub/issues/159),
  and the second report [#193](https://github.com/hex-dump/perihub/issues/193) for the lights):
  libratbag's `src/hidpp20.c` and `src/hidpp20.h` (MIT: the name "G402" for memory model 1 and profile format 1, the
  layout of a profile, the functions of `0x1300`), its issues [#280](https://github.com/libratbag/libratbag/issues/280)
  (a G502 Proteus Core written to with libratbag, and what went wrong with a profile list that disabled every
  profile) and [#975](https://github.com/libratbag/libratbag/issues/975) (the debug log of a G502 Proteus Core, every
  request and answer, `0x1300` included); libhidpp's `profile_format.md`. Logitech's public HID++ folder has no
  `0x1300` document. See [Profile format 1](#profile-format-1-the-g502-proteus-core) and
  [Lights without colour through 0x1300](#lights-without-colour-through-0x1300).

What is not marked **(G502)** comes from the two projects above and has not been seen by PeriHub
on a real mouse. In particular, PeriHub has never met a mouse without a profile list.

## Sectors

- The mouse's own memory is a row of sectors of the same size, numbered from `0x0000`. Sector 0 is
  the **profile list**; sector *n* holds profile *n*; the rest is for macros **(G502)**.
- The factory profiles are in read-only sectors: `0x0100` is the **factory list**, `0x0100 + n`
  factory profile *n* **(G502)**. A mouse can have fewer factory profiles than profiles (2 and 5 on the
  G502 X Wireless of #15); the profiles past them start as copies of factory profile 1.
- A sector ends with a CRC-CCITT (initial value `0xFFFF`) of everything before it, big-endian
  **(G502)**. With 256-byte sectors it sits in bytes 254–255, with 255-byte sectors in 253–254.
- Sector sizes seen: 256 (G502 HERO, U1 27.03), 255 (G502 HERO, U1 74.00, #20; G502 X Wireless,
  #15). A 255-byte sector is written as 16 blocks, the last one carrying 15 bytes.
- Profile formats seen: 1 (G502 Proteus Core, issue #159), 2 (G502 HERO), 3 (G502 X Wireless), 4 (G903 HERO, issues
  #22 and #115), 5 (G502 X PLUS, issue #149), 6 and 7 (see below), 8 (PRO X2 SUPERSTRIKE, issue #616, layout not
  documented yet), 10 (G502 X PLUS and G502 X Wireless with newer firmware, issues #490 and #125). libratbag and Solaar
  read and write formats 1 to 5 with one layout.

## The profile list

Four bytes for each profile, then an end marker **(G502)**:

| Bytes | Meaning |
|---|---|
| 0–1 | Sector of the profile, big-endian: `00 01` for profile 1 (`01 01` in the factory list) |
| 2 | 1 if the profile is enabled, 0 if the profile switch skips it |
| 3 | `00` |

The end marker is `FF FF 00 00`; the rest of the sector is `FF`, with the CRC at the end.

The factory list of the G502 HERO reads `01 01 01 FF`, `01 02 01 FF` … `01 05 01 FF`, then `FF FF`
and the name of the firmware in ASCII (`U127.03_B0010`): the same entries with a last byte of
`FF`, all five profiles enabled, and no CRC to check **(G502)**.

## A mouse nothing was saved to

- Its sector 0 holds no list: the sector is blank, so the CRC does not match. The mouse then uses
  the **factory list and the factory profiles**. Whatever its own profile sectors hold is not in
  use. libratbag tells by the CRC, Solaar by the first four bytes being all `FF` or all `00`.
- The G305 answers a read of that sector with an "invalid argument" error instead.
- A profile is selected by a two-byte address: `00 nn` in the mouse's own memory **(G502)**,
  `01 nn` among the factory profiles. The active profile is reported in the same form; PeriHub
  reads its second byte **(G502)**.
- Writing a profile sector alone changes nothing the mouse uses: it needs a list that points to
  it. Both projects write the list whenever they save.

## What PeriHub does

- **Telling a blank list from a damaged one.** PeriHub takes the mouse for one nothing was saved
  to only if both signs are there: the CRC does not match and the first four bytes are blank (or
  the mouse refuses the read, like the G305). A sector with something in it and a CRC that does
  not match is a *damaged* list: PeriHub reads the mouse as before (the profiles in its own
  memory, all enabled) and refuses to save, so that it never replaces profiles the mouse may be
  using. Restoring a backup still works.
- **Reading.** Without a list PeriHub shows the factory profiles, with the enabled flags of the
  factory list (every profile enabled if that list cannot be read or makes no sense), and selects
  profiles by their factory address.
- **The first save** (tested memory formats only). PeriHub writes, in this order: the macros of the saved
  profile, the factory copy of every other profile, the saved profile, and last the list, with the
  flags of the factory list. Until the list is there the mouse keeps using its factory profiles,
  so a save that stops halfway changes nothing. Then it selects, in the mouse's own memory, the
  profile that was active. Every sector is read back after it is written.
- **Enabling a profile** whose sector was never written: its factory copy is written first, so
  the list never points to an empty sector.
- **Untested memory formats** (experimental saves): PeriHub does not create the list, because the
  backup taken before the save would hold no list to put back. The save is refused with an
  explanation; a profile saved once with Logitech G HUB or Onboard Memory Manager creates it.
- A backup taken while the mouse had no list cannot be restored: there is nothing in it the mouse
  would use. **Factory settings** on a profile gives the same result.

## Selecting a profile

- libratbag never selects a profile that the list disables: asked to, its HID++ driver first
  enables it and writes the profiles and the list again, and only then selects it; the library
  above it refuses to make a disabled profile active at all.
- After a save PeriHub loads the saved settings by selecting another profile and then the saved
  one again, since selecting the same profile keeps a preview **(G502)**. It used to fall back on a
  disabled profile when no other one was enabled. A save to a G303 Shroud Edition behind its
  receiver ([issue #34](https://github.com/hex-dump/perihub/issues/34)) failed with "invalid
  argument" (`0x02`), and so did its undo. That fits the switch being refused, after the profile
  had been written and read back (the undo writes only sectors that changed, so a refused write
  would have left it nothing to do): the write commands are the ones a G502 HERO Wireless with the
  same memory (format 3, 16 sectors of 255 bytes, one factory profile) took through its receiver in
  [issue #28](https://github.com/hex-dump/perihub/issues/28). The report does not say which
  profiles the list enables, so a disabled profile is the likely reason, not a proven one.
- PeriHub now goes only through an enabled profile, and with none sends nothing: a written profile
  takes effect by itself **(G502)**. A switch the mouse refuses once every sector is written and read
  back is only logged: the save stands, and on an experimental save the 15-second undo is still
  offered.

## Profile format 4 (the G903 HERO)

The G903 HERO (`046d:c091`, `4087` through its receiver) reports memory model 1, profile format 4, macro format
1, 5 profiles of which 1 is a factory profile, 12 buttons and 16 sectors of 255 bytes, in issue #115 (PeriHub
0.9.7, Windows) as in issue #22 (0.8.2, Linux) and in libratbag's issue #774 (2019, the same `01 04 01 05 01 0c 10
00 ff 0a 04` answer).

### What the sources say

- **libratbag** refused format 4 until its pull request #777. In issue #774 a libratbag maintainer wrote that, like
  the profile layouts before it, the new one is backwards compatible and only adds more. Since then libratbag reads
  and writes formats 1 to 5 with one layout, the same 256-byte structure for all of them (format 4 is named after
  the G915), and nothing in its code depends on the format number once it is accepted.
- **Solaar** reads and writes every format up to 5 with one layout, and refuses the formats above 5.
- **libratbag's pull request #1676** (open) was tried on a G203 that reports format 4: profile names read and
  written with the shared layout.
- **libhidpp** documents formats 1 to 3 only (2 and 3 with the same 230 bytes): it says nothing of format 4.
- What PeriHub reads and writes is at the same place in every one of these: polling interval (byte 0), default
  and shift DPI level (1, 2), five DPI levels (3 to 12, little-endian), 16 button slots of 4 bytes (32 to 95), the
  16 G-shift slots (96 to 159), two LED blocks of 11 bytes (208 to 229), the CRC in the last two bytes. What the
  sources place after that (the alternate LED blocks from 230, a custom animation byte at 252 for format 5) PeriHub
  never writes: a save starts from the sector's own bytes and changes only its fields.

No source shows a format 4 field where PeriHub writes something else, so format 4 is written like 2 and 3.

### What PeriHub does with it

- Format 4 in 255-byte sectors was confirmed by a tester with a G502 X and its USB cable (issue
  [#315](https://github.com/hex-dump/perihub/issues/315), a save test that passed). So **with the USB cable** a mouse with it is
  supported, and **through a receiver** saving is an experimental feature, as for format 3. In 256-byte sectors format 4 is
  still **experimental** with the cable (the **No warranty** box before the first save, a backup, every write read back,
  and the 15-second undo) and read-only through a receiver.
- The G903 HERO has 12 buttons: PeriHub writes the 12 slots the mouse reports in each layer and leaves the other
  four as they are. Its profile list (sector 0) in issue #115 enables profile 1 only, with `FF` as the last byte of
  each entry, and its CRC (`40 37`) matches: PeriHub reads it like any other list
  (`crates/perihub-core/tests/fixtures/transcripts/logitech-g903-hero-receiver.json`).

## Special functions (the 0x90 bindings)

A button binding of 4 bytes that starts with `0x90` is a function of the mouse itself; the second byte says which.
The codes are the ones libratbag (`HIDPP20_BUTTON_SPECIAL_*` in `hidpp20.h`) and Solaar (`ButtonFunctions` in
`hidpp20.py`) list, and both agree:

| Code | Function | Code | Function |
|---|---|---|---|
| `00` | no function | `0A` | cycle profiles |
| `01` | tilt left (scroll left) | `0B` | G-Shift |
| `02` | tilt right (scroll right) | `0C` | battery status |
| `03` | DPI up | `0D` | enable profile (the last byte is the profile) |
| `04` | DPI down | `0E` | performance mode switch |
| `05` | cycle DPI | `0F` | host switch |
| `06` | default DPI | `10` | scroll down |
| `07` | DPI shift | `11` | scroll up |
| `08` | next profile | | |
| `09` | previous profile | | |

- The last two bytes do not matter for these functions, except for `0D`: the G502 HERO has `FF FF` there, the
  G604 `FF 00`, and Solaar writes `FF 00`. PeriHub keeps them when the function is not changed, and writes `FF FF`
  when it is.
- PeriHub names every code above but `0D`, which stays a raw binding kept byte for byte (it needs a profile number
  PeriHub has no way to ask for yet).
- **Scroll up and scroll down** (`11` and `10`) are the G604's wheel controls: Logitech's setup guide lists 15
  programmable controls, among them "scroll up", "scroll right", "scroll down" and "scroll left", and in the
  profile of issue #43 the slots 14 and 15 hold `90 10 FF 00` and `90 11 FF 00`. Issue #167 (a G604 behind a
  receiver) reported that PeriHub showed those two buttons as a custom value. The profile of its tester is not in
  the report's transcript (the profiles are read when the page opens), so what its mouse holds is the same
  bindings as in the profile of #43, not something read from that mouse.
- **The G604's slots**, from libratbag's device description (the SVG of Piper, which numbers the buttons by slot)
  and the names in Logitech's guide: 1 left click, 2 right click, 3 wheel click, 4 to 9 G4 to G9 (G5 and G6 are
  back and forward by default), 10 DPI down, 11 DPI up, 12 scroll left, 13 scroll right, 14 scroll down, 15 scroll
  up, 16 no control. The guide numbers the controls in another order; PeriHub uses the slots.

## Profile format 5 (the G502 X PLUS)

The G502 X PLUS of issue [#149](https://github.com/hex-dump/perihub/issues/149) (`046d:c095`, `4099` through its
receiver, firmware MPM 27.00.0016, PeriHub 0.9.8 on Linux) reports memory model 1, profile format 5, macro format 1,
5 profiles of which 2 are factory profiles, 11 buttons and 16 sectors of 255 bytes. Its report holds the profile
list, profile 1 and factory profile 1 byte for byte, and the tester wrote what profile 1 holds
(`crates/perihub-core/tests/g502x_plus_format5.rs`, from
`crates/perihub-core/tests/fixtures/transcripts/logitech-g502-x-plus-receiver.json`):

- Every field PeriHub reads is where formats 2 to 4 have it, and matches the tester's values: polling interval 1 ms
  (byte 0), default level 3 and shift level 1 (bytes 1, 2), 800, 1200, 1600, 2400 and 3200 DPI (3 to 12), the 11
  buttons (left, right, middle, back, DPI shift, forward, tilt left and right, profile cycle, DPI up and down, from
  32), the G-shift slots all disabled (96 to 159).
- The CRC is in the last two bytes, 253 and 254 (`94 FB` for profile 1, `82 32` for the list); factory profile 1
  is profile 1 without it. The list enables profiles 1 and 2, with `FF` as the last byte of each entry.
- Past what PeriHub reads: power save and power off timeouts of 60 and 300 seconds (28 to 31, little-endian), a blank
  name (160 to 207), effect `0x0F` in both LED blocks (208, 219) and `0x10` in both alternate blocks (230, 241),
  each with `0x64` at its byte 8, and `03` in byte 252, the custom animation byte the sources place there for
  format 5. No source names effects `0x0F` and `0x10`: PeriHub shows those blocks as raw bytes. The mouse's one
  lighting zone (location 1) comes through `0x8071`, so no block is tied to it (see below).

- **A save leaves the rest alone.** Reading profile 1 and writing it back unchanged gives the same 255 bytes (the
  `0x0F` blocks are kept as raw bytes, the five blank button slots, the alternate blocks and byte 252 are not touched),
  and changing one DPI level changes its two bytes and the CRC, nothing else; so do a polling rate and one button
  (tests of the file above).

**Confirmed on real hardware (issue #149):** a tester saved an added DPI level to profile 1 of a G502 X PLUS
(`046d:c095`) over its USB cable (32 writes sent, 0 refused) and confirmed it took effect and stayed after
unplugging and switching back to the LIGHTSPEED receiver. Profile format 5 in 255-byte sectors is now in
`confirmed::MEMORY` (**supported** with the USB cable, **experimental** through a LIGHTSPEED receiver). The two
`0x0F` LED blocks of this mouse are not tied to its one `0x8071` zone, so a save leaves them as they are.

## Profile format 10 (newer firmware of the G502 X PLUS and G502 X Wireless)

Written in 255-byte sectors only, with the safeguards of an untested format: with the USB cable, and on the G502 X PLUS
through its receiver too, where PeriHub's own saves have not been tried yet. On other models it is read-only through a receiver.
It has the layout of format 5, with a Y axis for the DPI levels and a polling rate for each connection in bytes that
format 5 leaves blank. Both are blank in the factory profiles too, so only a saved profile shows them. A tester saved DPI
levels, the polling rate, buttons, a G-Shift layer, macros and the lighting to a G502 X PLUS with PeriHub
([below](#saved-with-perihub-issue-490)).

### What was observed

- The G502 X PLUS of issue [#490](https://github.com/hex-dump/perihub/issues/490) (`046d:c095`, `4099` through its
  receiver, firmware MPM 27.01.0022, PeriHub 0.18.0 on Windows) reports memory model 1, **profile format 10**, macro
  format 1, 5 profiles of which 2 are factory profiles, 11 buttons and 16 sectors of 255 bytes. The G502 X PLUS of
  issue [#358](https://github.com/hex-dump/perihub/issues/358), with the same firmware, reports the same.
- Factory profile 1 (sector `0x0101`) is the same on both, and all its 255 bytes are those of the format 5 mouse of
  issue #149 (`crates/perihub-core/tests/g502x_plus_format10.rs`): on that mouse, profile 1 was the factory one with
  its CRC.
- Both profile lists (sector 0) are all `FF` in these reports: nothing was saved to these mice, which used their factory
  profiles.
- The owner of the mouse of issue #490 then saved profile 1 with Logitech's Onboard Memory Manager 2.7.4428 and sent a
  second report, with the cable (`logitech-g502-x-plus-format10.json`). Set there: DPI 400, 850, 1250, 2600 and 4800 with
  X and Y linked, 250 Hz wired, 500 Hz wireless, button 7 as a middle click. Next to factory profile 1, the saved one has:

  | Bytes | Saved | Factory | What it is |
  |---|---|---|---|
  | 0 | `01` | `01` | the polling interval of formats 1 to 5: not changed by the tool |
  | 3–12 | `90 01 52 03 E2 04 28 0A C0 12` | 800 to 3200 | the X axis of the five DPI levels, little-endian |
  | 20 | `02` | `FF` | the polling rate through the receiver, as a `0x8061` index (500 Hz) |
  | 21 | `01` | `FF` | the polling rate with the cable, as a `0x8061` index (250 Hz) |
  | 56–59 | `80 01 00 04` | `90 01 00 00` | button 7 |
  | 86–95 | `90 01 52 03 E2 04 28 0A C0 12` | `FF` | the Y axis of the five DPI levels, little-endian |
  | 253–254 | `7A 9A` | `FF FF` | the CRC of the other formats |

  The last two bytes of the special functions (`90 xx`) went from `00 00` to `FF FF`. Nothing else changed. The Y axis is
  in the last button slots, which leaves 13 of the 16 to buttons.
- With that profile the mouse says it runs at 250 Hz on its cable (`0x8061` function 2, index 1) while byte 0 is still 1,
  and gives 1250 as the default DPI of both axes. With its factory profile the default of the Y axis was 65535 (`FF FF`).
- The profile list the tool wrote has one entry, `00 01 01 00`, then `FF`, and a valid CRC (`99 1B`).
- The tool calls the lighting effect `0x0F` "Pulsar Point".
- The G502 X Wireless of issue [#125](https://github.com/hex-dump/perihub/issues/125) (`046d:c098` with its cable,
  firmware MPM 30.01.0019, format 10, 255 bytes) has a list of its own:
  `00 01 01 FF`, `00 02 00 FF` … `00 05 00 FF`, then `FF`, with the CRC of the other formats in bytes 253 and
  254 (`40 37`). Its report does not hold the profiles.
- The DPI goes from 100 to 44000, with the same values on both axes (`0x2202`; 957 of them, not evenly spaced), and
  the mouse has neither `0x2201` nor `0x8060`: its rates come from `0x8061` (125 to 1000 Hz on both connections).

### Saved with PeriHub (issue #490)

The same owner ran the save test and two saves of their own with the USB cable (test build `1f60378` on Windows), and sent
three more reports:

- **The save test passed all five checks** with the receiver unplugged from the PC: 1260 DPI written and read back, found
  again and still there after a replug, 1250 put back, and the 15-second undo. PeriHub's backups showed all 16 sectors as
  they were before the test.
- **DPI level 3 from 1250 to 1600** was kept after a replug, and the pointer was faster on both axes. **The polling rate
  to 1000 Hz** was kept too and took effect without a restart: the highest rate in the Mouse tester page went from 250 to
  963 Hz with the cable, and was 936 Hz through the receiver.
- The two saves changed only bytes 7–8 and 90–91 (`E2 04` to `40 06`, level 3 on X and Y), 20–21 (`02 01` to `03 03`)
  and the CRC (`86 0B`). The cable and the receiver report made afterwards hold the same profile, and PeriHub's code
  gives those same 255 bytes (`logitech-g502-x-plus-format10-by-perihub.json`, `g502x_plus_format10.rs`).
- **Byte 20 is the receiver's rate and byte 21 the cable's.** With `02 01` saved, the mouse restarted on its receiver said
  it ran at 500 Hz (`logitech-g502-x-plus-format10-receiver-500.json`), and with its cable, in the earlier report, at 250 Hz.
- **The mouse does not change rate when the connection changes.** With 250 Hz for the cable and 500 Hz for the receiver,
  in this order:

  | What was done | Connection | Rate |
  |---|---|---|
  | the mouse restarted on its receiver | receiver | 500 Hz (its answer) |
  | the cable plugged in | cable | 500 Hz (its answer) |
  | a profile saved with PeriHub | cable | 250 Hz (highest in Mouse tester) |
  | the cable unplugged, the mouse left on | receiver | 250 Hz (highest in Mouse tester) |

  So it seems to take the rate of the connection it is on when it starts or when a profile is saved, and to keep it. PeriHub saves
  the same rate for both, so this only shows when other software set two different ones: the rate on the mouse page is then
  the saved one, which may not be the one in use.
- **The mouse loads a written profile by itself**: PeriHub sent no reload after these saves (`Reload::Stay`, with one
  profile enabled).
- **Byte 0 of profile 1 went from `01` to `FF`** before PeriHub had saved anything. G HUB had been open in between, so it was probably
  that. The mouse worked the same, and PeriHub left the byte as it was.
- Three answers in the cable report (`11 FF 0A …`, software id `F`) belong to another program that was using the per-key
  lighting (`0x8081`). PeriHub passes over them. It was most likely the Logitech LampArray Service, which G HUB had left
  behind, with a filter driver under the mouse for Windows' Dynamic Lighting: a cable report made after both were removed
  has no such answers.
- **Buttons and the G-Shift layer work**, tried a day later with the same build and the cable. With button 5 as G-Shift,
  button 9 as the key A and button 9 in the G-Shift layer as volume up, the save changed bytes 49 (`07` to `0B`), 64–67
  (`80 02 00 04`), 128–131 (`80 03 00 E9`) and the CRC, and the buttons did what was set. So the G-Shift slots start at
  byte 96, as in format 5.
- **Macros work**, in macro format 1. A second save put one of each kind PeriHub writes on buttons 9 to 11, all in sector 6:

  | Button | Slot | Kind | Commands in sector 6 | What it typed |
  |---|---|---|---|---|
  | 9 | `00 06 00 00` | once | five keys, each `43`, `40 00 32`, `44`, with `40 00 32` between them, then `FF` | `hello` once |
  | 10 | `00 06 00 3A` | while held | `43 00 05 40 00 32 44 00 05 02 FF` | `b` until the button was released |
  | 11 | `00 06 00 45` | press and release | `43 00 06 40 00 32 44 00 06 01 43 00 07 40 00 32 44 00 07 FF` | `c` when pressed, `d` when released |

  They also ran through the receiver with PeriHub closed. Restoring the backup made before both saves took the
  functions away again.
- **The slots of the G502 X PLUS** are 1 left click, 2 right click, 3 wheel click, 4 back (G4), 5 DPI Shift (G6),
  6 forward (G5), 7 tilt left, 8 tilt right, 9 profile cycling (G9), 10 DPI up (G8), 11 DPI down (G7): the order is that
  of its factory profile, the names are those of Logitech's setup guide, and the tester pressed 5, 9, 10 and 11. The G502
  HERO has forward in 5, DPI Shift in 6, DPI down and up in 7 and 8, and tilt right and left in 10 and 11.
- **The lights show the DPI level** for a couple of seconds after DPI up or down, then go back to the profile's effect.
  The setup guide gives levels 1 to 5 as white, orange, teal, yellow and magenta; the tester saw teal on level 3.

### Its lighting (issue #490)

The same owner saved each effect of Logitech's Onboard Memory Manager 2.7.4428 to profile 1, one after the other, and read
the profile back from the mouse after each save. Only bytes 208 to 252 and the CRC changed. The tool writes the same in
both LED blocks (208, 219), the same effect at half brightness in both alternate ones (230, 241), and byte 252:

| Effect in the tool | LED blocks | Alternate blocks | 252 | What the tester saw on the strip at the back |
|---|---|---|---|---|
| Off | `00` | `00` | `00` | no light |
| Fixed, full red | `01 FF 00 00 02` | `01 7F 00 00 02` | `00` | red |
| Breathing, a sky blue | `0A 00 AA FF 13 88 00 64` | `0A 00 55 7F 13 88 00 32` | `00` | bright to dark and back |
| Cycling | `03 00 00 00 00 00 13 88 64` | `03 00 00 00 00 00 13 88 32` | `00` | one colour after another |
| Color Wave | `04 00 00 00 00 00 00 88 01 64 13` | `04 00 00 00 00 00 00 88 01 32 13` | `03` | several colours at once, moving from left to right |
| Pulsar Point | `0F 00 00 00 00 00 00 00 64` | `0F 00 00 00 00 00 00 00 32` | `03` | purple mostly on the left and blue mostly on the right, each pushing into the other |
| Neutron Null | `10 00 00 00 00 00 00 00 64` | `10 00 00 00 00 00 00 00 32` | `03` | blue and purple, then purple, with a dimmer purple moving from right to left |

(The rest of each block is `00`.)

- **The parameters are those of Logitech's table for `0x8070`** (see [logitech-pro-kda.md](logitech-pro-kda.md)): a colour
  as red, green and blue; 2 after a fixed one, which shows it at once; the period in milliseconds, 5000 in all three, high
  byte first but split for the wave (low byte at 7, high byte at 10); the wave's direction, 1, horizontal; and the
  brightness as a percentage. The tool offers a colour for Fixed and Breathing, and no other setting.
- **The alternate blocks are the lighting of a mouse that is not in use.** The factory profile has Pulsar Point in the LED
  blocks and Neutron Null, at 100, in the alternate ones. With that profile the tester left the mouse alone on its receiver,
  and within 90 seconds the strip went from the one to the other. The timeouts at 28 to 31 are 60 and 300 seconds.
- The small light on top did not change with the fixed colour. Logitech's setup guide shows it with the colour of the DPI
  level.
- Byte 252 is `03` with the three effects that move by themselves in several colours, and in the factory profile.
- Solaar calls `0x0F` and `0x10` "signature 1" and "signature 2". Which of the two LED blocks the mouse shows is not
  known from this: libratbag takes the second (its `G502X_PLUS` quirk).

The owner then saved the lighting with PeriHub and the cable (test build `4386f16` on Windows). PeriHub backs up all 16
sectors before each save, so the backups hold what every save before them left in the mouse:

- **All seven effects work**: the strip at the back showed each one. After Off, Color cycle at 5 seconds and 100 %, Color
  wave, Pulsar Point and Neutron Null, bytes 208 to 252 are the same as after Logitech's tool. After Fixed (`FF 52 00`)
  and Breathing (`00 00 FF`, 5 seconds, 100 %) only the colour differs. Nothing else changed but the CRC.
- **Other periods and brightnesses work.** Breathing at 2 seconds and 30 % (`0A 00 00 FF 07 D0 00 1E`, and `0A 00 00 7F 07
  D0 00 0F` in the alternate blocks) was faster and dimmer, and Color cycle at 15 seconds and 30 % (`03 00 00 00 00 00 3A
  98 1E`, and `0F` for the brightness in the alternate blocks) slower and dimmer.
- **The idle lighting follows**: with the fixed orange and `7F 29 00` in the alternate blocks, the strip dimmed when the
  mouse was left alone on its receiver, and was bright again when it was moved. That profile is kept in
  `logitech-g502-x-plus-format10-by-perihub-lighting.json` and checked byte for byte in `g502x_plus_format10.rs`.
- A save of DPI level 5 alone left the lighting bytes as they were. An Off that was not kept was undone after 15 seconds,
  and a backup restored afterwards: both times all 16 sectors were as before.

### Saved through the receiver with Logitech's tool (issue #490)

With the USB cable unplugged and the mouse on its LIGHTSPEED receiver (`046d:c547`), the same owner changed only DPI level
5, from 4800 to 5000, in Onboard Memory Manager 2.7.4428 and saved. PeriHub then read the mouse, still through the receiver
(`logitech-g502-x-plus-format10-receiver-by-logitech.json`):

- **The mouse takes a save over the radio.** Bytes 11–12 and 94–95 went from `C0 12` to `88 13` (level 5 on X and Y) and
  the CRC to `4A 89`. Nothing else in the profile changed, nor did the profile list.
- **The profile is the same as with the cable**: all 255 bytes are those PeriHub had written over the cable for the same
  change, and those its code gives for the receiver (`g502x_plus_format10.rs`).

### What the sources say

- **libratbag** refuses format 10 (it takes 1 to 5) and says nothing about it.
- **Solaar** refuses every format above 5. Its issue [#3394](https://github.com/pwr-Solaar/Solaar/issues/3394) and the
  open pull request [#3395](https://github.com/pwr-Solaar/Solaar/pull/3395), about a G502 X Wireless with the firmware
  of issue #125, say that format 10 has the 255-byte layout of formats 1 to 5. The author read both **factory** profiles
  of a real mouse with it; no save is reported. Factory profile 2 there has two slots in use after the 11 buttons the
  mouse counts, and two more in the G-shift layer.

### What was not observed

Periods and brightnesses of the lighting other than those above, a wave with other values than Logitech's, a macro that goes
on in a second sector, a save by PeriHub through the receiver, any save to a G502 X Wireless or another model, the order of the
G502 X Wireless's slots, a profile list written by PeriHub, 256-byte sectors, and a profile with fewer than five DPI
levels (so what goes in the Y axis of a level that is not used). Byte 0 is 1 in the profiles the factory and Onboard
Memory Manager wrote, which fits the milliseconds of the other formats, and nothing seen depends on it.

### What PeriHub does with it

- **The confirmation of issue #490 changes what is said, not what is allowed.** The format is in `confirmed::MEMORY`,
  but `support` in `mouse.rs` does not count it as tested, since the reports cover one model with its cable: a tested
  format would also open the profile list, the command line, and every model through its receiver, and drop the undo with
  the cable. The models of `confirmed::FORMAT_10_CABLE` (the G502 X PLUS) are called confirmed with the cable; the No
  warranty box, the read-back and the undo stay.
- **Through a receiver only those models are saved to** (`tried_format_10` in `mouse.rs`), as an experimental feature: the
  layout is known to be right on them, so the radio is the only thing left to try, as on a tested format. The safeguards
  are those of every save over the radio: the No warranty box, a backup, every write read back, the 15-second undo, no save
  below 15 % battery, and a mouse that goes away during a save gets its backup back when it is back, through the receiver or
  with the cable. On other models, and from the command line, the format is only read there.
- **Through a receiver a new macro stays in one sector** (`place_macros`): one that goes on in a second sector has no report
  in this format on any connection. A short macro that does not fit in the rest of a sector starts the next one instead of
  being split, and one longer than the 253 bytes of a sector is refused before anything is written, with the cable as the
  way to save it.
- The format decides, not the model: any other mouse that reports format 10 in 255-byte sectors is experimental with its
  cable. That includes the G502 X Wireless, which was tested as a whole with format 3 (`support` in `mouse.rs`): it
  gets the undo and the lighting block check too, and is not taken back from software control by itself. Format 10 in
  256-byte sectors is only read (`writable_memory`).
- **A mouse nothing was saved to is not written at all**, as with every untested format: PeriHub could not put the
  blank list back, so the save is refused and says to save a profile once with Logitech G HUB or Onboard Memory
  Manager. The mouse of issue #358 was in this state, and that of issue #490 before its owner did so.
- A save writes the fields of format 5 and the CRC. The slots past the mouse's buttons keep their bytes, and so do the
  lighting blocks, the alternate ones and byte 252, unless the lighting is what was changed.
- **The lighting of the G502 X PLUS** can be changed: the seven effects of the table, as Logitech's tool writes them, in all
  four blocks and byte 252. The page shows the second LED block. The period and the brightness of Breathing and Cycling can
  be set as on other mice; the three effects with `03` in byte 252 have no settings. There is no preview, since nothing is
  sent to `0x8071` but reads. The lighting of another model, or of a G502 X PLUS with format 5, is only shown.
- A DPI level must be one of the values of `0x2202`, or one the profile already holds; 44000 (`E0 AB`) fits the two
  bytes of a level. There is no DPI preview without `0x2201`.
- The page shows the X axis. A level that is changed is saved on both axes, and one left alone keeps its Y, also when it is
  not the same. A change of any level also gives a Y to the levels that have none, so a blank Y axis is written whole, as
  Logitech's tool does.
- The number of DPI levels cannot be changed: the save is refused before anything is written.
- The page shows the polling rate of the connection the mouse is on, or byte 0 if that one is blank. A new rate is saved
  for both connections, since the page has one choice; otherwise both stay as they are. Byte 0 is never changed. The rates
  offered are those of `0x8061` that both connections have, in milliseconds.
- When it opens such a mouse PeriHub also reads profile 1 (if the mouse has a list) and factory profile 1, so that a
  test report shows them.

## Profile format 1 (the G502 Proteus Core)

The G502 Proteus Core of issue [#159](https://github.com/hex-dump/perihub/issues/159) (`046d:c07d` with its USB cable,
firmware U 88.02.0017, PeriHub 0.9.8 on Linux) reports memory model 1, profile format 1, macro format 1, 3 profiles
of which 3 are factory profiles, 11 buttons and 16 sectors of 256 bytes, and the same answer (`01 01 01 03 03 0b 10 01 00 0a`) as the debug log of libratbag's
issue #975 holds for a G502 Proteus Core. PeriHub 0.9.8 did not write format 1, so it read the profile list, profile 1 and
factory profile 1 for the report, byte for byte
(`crates/perihub-core/tests/g502_proteus_core_format1.rs`, from
`crates/perihub-core/tests/fixtures/transcripts/logitech-g502-proteus-core.json`). The tester ticked the DPI levels,
the default level, the profiles and the buttons as right and sent no values, so what follows is what the bytes say.

- **What the sources say.** libratbag names memory model 1, profile format 1 and macro format 1 after the G402, and
  reads and writes every format from 1 to 5 with one 256-byte structure; libhidpp describes formats 1, 2 and 3
  together. In libratbag's issue #280 a G502 without colour whose profiles had been set with Logitech's
  software could be changed with libratbag (a button remapped); another one got "invalid argument" from every
  commit, and a libratbag maintainer traced the same error on his own G502 to a profile list that disables every
  profile, which the mouse refuses. That is a fact about the list, not about the format.
- **Every field PeriHub reads is where formats 2 to 4 have it.** Polling interval 1 ms (byte 0), default level 1 and
  shift level 0 (bytes 1, 2), four DPI levels 1200, 2400, 3200 and 6400 (3 to 10) and a 0 in the fifth slot, then the
  eleven buttons from byte 32: left, right, middle, back, forward, DPI shift, DPI down, DPI up, profile cycle, tilt
  right and tilt left, and five blank slots (`FF FF FF FF`). The G-shift slots (96 to 159) and the name (160 to 207)
  are blank. The CRC is in bytes 254 and 255 (`28 9D` for profile 1, `DA 84` for the list), and factory profile 1
  is profile 1 without it. The list enables the three profiles, with `00` as the last byte of each entry.
- **Blank where the other formats hold lights.** Both LED blocks (208 to 229) and the alternate ones (230 to 251) are
  `FF`, as are the colour and power mode of the sources (13 to 16) and the timeouts (28 to 31); only byte 17, which
  libratbag calls the angle snapping, is 0. libratbag's own comment says the LED blocks are for the G303, G502 and
  G900. The lights of this mouse are not in the profile: see the next section.
- **A save leaves the blank parts alone.** Reading profile 1 and writing it back unchanged gives the same 256 bytes,
  and changing one DPI level changes its two bytes and the CRC, nothing else (both are tests of the file above).

So format 1 is written like 2 to 4: **experimental** with the USB cable (the **No warranty** box, a backup, every
write read back, the 15-second undo), and **read-only** through a receiver until a tester confirms it with the cable
(`cargo xtask confirm --memory-format 1:256`). The G502 Proteus Core has no receiver. No source shows a format 1 field
where PeriHub writes something else, but nobody has saved to this mouse with PeriHub: the first save is the test.

## Lights without colour through 0x1300

The G502 Proteus Core has no `0x8070` and no `0x8071`: its lights have one colour (blue), and the mouse lists
`0x1300` (LED software control, index 5 in its feature table). Logitech's public HID++ folder has no document on it.
libratbag's header and `hidpp20.c` give the functions, and its issue #975 holds the answers of a real G502 Proteus
Core to them (the same function list, index 5 there as well). PeriHub's own reading of a second one is in issue
[#193](https://github.com/hex-dump/perihub/issues/193) (PeriHub 0.9.9 on Windows, the USB cable), replayed byte for byte
by `crates/perihub-core/tests/fixtures/transcripts/logitech-g502-proteus-core-193.json`: it is what PeriHub's reading
and its test use.

| Function | Parameters | Answer | PeriHub |
|---|---|---|---|
| 0 | none | byte 0 the number of lights | reads |
| 1 | the light | the light, its type, how many LEDs, the modes it can show (big-endian mask, 2 bytes), 1 byte of what it can keep | reads |
| 2 | none | who drives the lights: libratbag says 0 means a program, its own code treats 0 as the firmware; the answer was 0 on a mouse nothing drove | never sent |
| 3 | 0 or 1 | gives the lights to a program or back to the firmware | never sent |
| 4 | the light | the light, its mode (1 byte, the same bits as the mask), a byte that was 0, then for a breathing light a number that changed between reads (0x20 and 0x1E in libratbag's log, 0x61 in #193; every byte after it was 0) | reads |
| 5 | the light, mode, 3 numbers | sets a light (in libratbag a mode and its times) | never sent |
| 6 | | named in libratbag's header, never used there | never sent |

The modes are bits, as libratbag names them: 0x01 off, 0x02 on, 0x04 blink, 0x08 travel, 0x10 ramp up, 0x20 ramp
down, 0x40 heartbeat, 0x80 breathing; the types: 1 battery, 2 DPI, 3 profile, 4 logo, 5 cosmetic.

What libratbag's log of a G502 Proteus Core (#975) answers: 3 lights. Light 0, type 2 (DPI indicators), 3 LEDs, modes
`0003` (off, on), state 2 (on). Light 1, type 3 (profile indicators), 3 LEDs, modes `0003`, state 1 (off, by libratbag's names). Light 2,
type 4 (the logo), 1 LED, modes `0080` (breathing), state `80` with a changing number after it, which fits a logo that
breathes. The user of that issue says the logo pulses and does not obey libratbag's attempts to set it.

What PeriHub 0.9.9 read from a G502 Proteus Core with its USB cable (issue #193, on Windows, firmware U 88.02.0017, the
same firmware as in #159): the root feature gave 0x1300 index `05` and PeriHub sent functions 0, 1 and 4 and nothing
else. Function 0 answered 3. Function 1 answered `00 02 03 00 03 07` for light 0, `01 03 03 00 03`
for light 1 and `02 04 01 00 80` for light 2, the rest of each answer being 0. Function 4 answered `00 01`,
`01 01` and `02 80 00 61`. In words: light 0, type 2 (DPI indicators), 3 LEDs, modes `0003`, state 1 (off); light 1,
type 3 (profile indicators), 3 LEDs, modes `0003`, state 1 (off); light 2, type 4 (logo), 1 LED, modes `0080`, state
`80` (breathing) with 0x61 after the zero byte. The profile list, the DPI range and the polling rates it read are those
of the first report of this mouse (#159).

- **What matches libratbag's log.** Every answer of function 1 byte for byte (3 lights, their types, LED counts and
  mode masks, the `07` after light 0's mask), and the logo's state as a breathing light with a number after its zero
  byte.
- **What differs.** The state of light 0: `00 02` (on) in #975, `00 01` (off) in #193. The number after the logo's
  zero byte: 0x20 and then 0x1E in #975, 0x61 in #193. Each is the state when that mouse was asked, and the two logs
  come from two mice, so nothing says that either is wrong. The report of #193 does not say what the lights showed, so
  it is not known whether the state of function 4 follows what the LEDs display. PeriHub reads only the mode byte (the
  second one), and its tests (`mouse.rs`) hold the answers of #193 and, for a light that is on, those of #975.

- **Reading.** A mouse whose feature table lists `0x1300` and that has no `0x8070` or `0x8071` zone is asked functions
  0, 1 and 4, once when it connects; the other mice are asked nothing new. A light whose state cannot be read is kept
  without one, and an answer PeriHub cannot use leaves the list empty instead of the mouse unopened. The mouse page's
  Lighting tab lists the lights (what each is, how many LEDs, what it shows, what it can show), and the test report
  has a line "Lights without colour (0x1300)".
- **What is not known.** Where the official software keeps a Proteus Core's logo settings (breathing or not, how
  bright) is in none of the sources: the profile sectors of the report hold nothing there, and function 5 of libratbag
  does not make the mouse keep a light. PeriHub therefore changes nothing, not even in RAM, and the test report asks
  for a recording of Logitech's software changing one light setting at a time.

## Lights through 0x8071 on a mouse

The G903 HERO lists `0x8071` (RGB effects) and not `0x8070` (colour LED effects), so PeriHub 0.9.7 reported
"LEDs: none reported" (issue #115).

- **Reading.** A mouse that has no `0x8070` and whose feature table lists `0x8071` is asked `0x8071` function 0
  only, which reads: the zone count, each zone's location and number of effects, and each effect's id (the layout
  of the answers is in [logitech-keyboard-lighting.md](logitech-keyboard-lighting.md)). In libratbag's pull request
  #778 a G903 HERO answered 2 zones: zone 0 at location 1 (primary) and zone 1 at location 2 (logo), each with 4
  effects. A zone that cannot be read leaves the list empty; the mouse still opens. Nothing else of `0x8071` is
  sent, not even a preview in RAM.
- **Which LED block of a profile holds which zone: the sources disagree.**
  - libratbag puts zone *n* in LED block *n*, for `0x8070` and `0x8071` alike, except on the G502 X PLUS and the
    G705 (its `G502X_PLUS` quirk): their one zone is in the second block. The tester of pull request #778 said he
    could control the G903 HERO's lights with Piper, not which light took which setting.
  - libhidpp names the block at 208 the logo effect and the block at 219 the side effect.
  - logirgb wrote green to block 0 and red to block 1 of a G502 SE HERO: its `0x8070` then reported zone 1 (logo)
    green, and the logo was green. Block 0 drives the logo (zone 1) and block 1 the DPI indicator (zone 0), the
    reverse of libratbag.
  - In PeriHub's issue [#28](https://github.com/hex-dump/perihub/issues/28) a G502 HERO Wireless showed the effect
    PeriHub saved for zone 0 on its logo, which fits logirgb's finding.
  - **Checked on a wired G502 HERO (046d:c08b, firmware U1 27.03.0010) on 2026-11-21**, with PeriHub's command line:
    a profile saved with red fixed in block 0 and green fixed in block 1 lit the G logo red and the DPI indicator
    green; a preview in RAM of `0x8070` zone 0 (location 1) in blue then turned the DPI indicator blue, the logo
    staying red. So on that mouse block 0 is the logo (zone 1, location 2) and block 1 the DPI indicator (zone 0,
    location 1), as logirgb found. The profile was saved back as it was afterwards.

  So PeriHub does not tie a `0x8071` zone to a profile LED block, except on the G502 X PLUS in format 10, whose
  lighting was read back after each effect ([above](#its-lighting-issue-490)). Of the others, the mouse page lists the zones, where they are and
  the effects each one offers, and what the two LED blocks of the profile hold, and changes neither: a save keeps the
  LED blocks of a `0x8071` mouse byte for byte. The test report lists the zones with "(8071)" and "no profile
  slot". A tester who says which light shows what, compared with the profile's blocks, can settle it.
- **0x8070 mice:** on the wired G502 HERO (`c08b`) PeriHub now puts the logo (location 2) in block 0 and the DPI
  indicator (location 1) in block 1, from the check above; before 0.9.8 it put zone *n* in block *n*, which swapped
  the two lights in saves and in what the Lighting tab showed of a profile. Every other `0x8070` mouse keeps zone *n*
  in block *n*: right on the G502 HERO Wireless (#28), not checked on the others (`profile_led_slot` in
  crates/perihub-core/src/hidpp/mod.rs).

## Format 7 (and 6) and the extended DPI and polling rate features

The PRO 2 LIGHTSPEED (`046d:c09a`, through a receiver `40a8`) and the PRO X 2 DEX (`c0a0`, `40b8`)
of issues [#33](https://github.com/hex-dump/perihub/issues/33) and
[#32](https://github.com/hex-dump/perihub/issues/32) report memory model 1, profile format 7, macro
format 1 and 16 sectors of 255 bytes, and have no `0x2201` and no `0x8060`: they use `0x2202` and
`0x8061` instead. Their firmware (MPM 31.04.0012 and 37.03.0007) is among those libratbag's pull
request lists for format 7; the older firmware of the PRO X Superlight 2 reports format 6, which has
the same layout without the bunny-hop byte. What follows is what the pull requests describe, in our
words, and what the test reports confirm: **nothing here has been written by PeriHub, only read.**

### 0x2202, extended adjustable DPI (functions as the number of the call)

All answers start with the sensor number, as 0x2201's do.

- **0** sensor count.
- **1** (sensor) axes: the third byte of the answer has bit 0 when the sensor has its own Y axis and
  bit 1 when it has an adjustable lift-off distance.
- **2** (sensor, axis, page) one page of the DPI list of that axis (0 = X, 1 = Y): the answer repeats
  the three bytes and then carries 13 bytes of the list. The list is a row of big-endian 16-bit
  values that goes on from page to page (a value may be cut between two pages) and ends with a 0.
  A value whose top three bits are set (`0xE000 | step`) is followed by an end value: it stands for
  every DPI after the previous one, `step` apart, up to the end value. A list of 100, `E032`, 25600 is
  100 to 25600 DPI in steps of 50.
- **5** (sensor) the DPI now: X, the default X, Y, the default Y (big-endian 16-bit, in this order,
  after the sensor byte) and the lift-off distance (1 low, 2 medium, 3 high).
- **6** sets the DPI and lift-off distance. PeriHub does not send it.

### 0x8061, extended adjustable polling rate

The connection is a parameter: 0 with the cable, 1 through the LIGHTSPEED receiver. Rates are
numbered 0 to 6: 125, 250, 500, 1000, 2000, 4000 and 8000 Hz.

- **0** (connection) the rates the mouse offers on it, a big-endian 16-bit mask with bit *n* for rate
  *n*. libratbag reads it from the first two bytes of the answer; PeriHub shows those two bytes in
  its test report, to check.
- **2** (connection) the rate in use: its number, first byte of the answer.
- **3** sets it. PeriHub does not send it.

### Format 7 profile (255-byte sector, little-endian numbers)

| Offset | Length | What |
|---|---|---|
| 0 | 1 | polling rate number through the receiver |
| 1 | 1 | polling rate number with the cable |
| 2 | 1 | default DPI level (0-based) |
| 3 | 1 | DPI shift level |
| 4 | 5 × 5 | five DPI levels: X (2), Y (2), lift-off distance (1); an X of 0 or 0xFFFF ends the list |
| 29 | 8 | not known |
| 37 | 1 | bunny-hop ("BHOP"): 0 off; libratbag reads 10 to 100 as 100 ms to 1000 ms. Only in format 7 |
| 38 | 6 | not known |
| 44 | 2 | power-save timeout (unit not known) |
| 46 | 2 | power-off timeout (unit not known) |
| 48 | 16 × 4 | button bindings, in the usual 4-byte form |
| 112 | 12 × 4 | the bindings of the second layer |
| 160 | 48 | profile name, UTF-16LE, ending at a 0 or 0xFFFF |
| 208 | 2 × 11 | lights: two zones of 11 bytes, in the usual form |
| 230 | 2 × 11 | the lights of the second layer |
| 253 | 2 | CRC-CCITT of the sector, as in the other formats |

### Format 6

The G309 LIGHTSPEED (wireless id `40b1`, [#338](https://github.com/hex-dump/perihub/issues/338)) reports memory
model 1, **profile format 6**, macro format 1, 5 profiles (1 factory), 6 buttons and 10 sectors of 255 bytes, with
`0x2202` (DPI list 100 to 12800 in steps of 50, then to 25600 in steps of 100; its axes answer is `00 05 08`: no Y
axis, no lift-off distance) and `0x8061` (125 to 1000 Hz). The report was a receiver probe and holds no profile
sector. PeriHub reads format 6 with the layout of format 7, minus the bunny-hop byte (libratbag's issue #1572 says
the Superlight 2's older firmware has that layout), and does not write it. The report's lines for format 6 profiles
say that the layout is not checked: a tester compares them with the official software.

### What PeriHub does with it

- It reads all of this when the mouse connects and puts it in the test report: the DPI ranges, the
  DPI in use, the rates on both connections and the one in use, the two raw answers behind them, and
  one line for each profile, so that a tester can compare them with G HUB. The mouse page shows the
  profiles too (X levels, the polling rate of the connection in use, buttons).
- **Nothing is written and the onboard mode is never switched**: libratbag's second pull request
  found that putting a PRO X 2 into onboard mode left its buttons without assignments until it was
  unplugged. The same pull request found that the profile list (sector 0) of such a mouse can
  answer "invalid argument", which PeriHub already reads as "never saved to" (the G305 does the
  same): the factory profiles are then shown.
- Saves wait until a tester confirms the readings, and then follow the memory format, not the
  model, like the others.

### Format 8

The PRO X2 SUPERSTRIKE (wireless id `40bd`, cable id `c0a8` in `0x0003`, behind a `c54d` receiver,
firmware `BL2 73.00.0011` / `MPM 42.00.0011`, [#616](https://github.com/hex-dump/perihub/issues/616))
reports `01 08 01 05 01 05 10 00 ff 0a 04` from `0x8100`: memory model 1, **profile format 8**, macro
format 1, 5 profiles (1 factory), 5 buttons and 16 sectors of 255 bytes. Compared with the PRO X 2
([#207](https://github.com/hex-dump/perihub/issues/207)), its feature table also lists `0x1b0c v0`,
`0x9403 v0` (flags `70`) and `0x1e30 v0` (flags `70`), and `0x1877 v0` (flags `70`) instead of `0x1875 v0`.

A follow-up test report on `test/logitech-pro-x2-superstrike-616@bfa80e9` (issue #616, comment #3,
Windows, `crates/perihub-core/tests/fixtures/transcripts/logitech-pro-x2-superstrike.json`) read:

- `0x2202`: DPI 100 to 44000 (957 values) on X and Y (axes answer `00 05 0f`), and active DPI
  `00 03 20 03 20 03 20 03 20 02` (X 800, default X 800, Y 800, default Y 800, lift-off distance 2).
- `0x8061`: cable rates `00 0f` (125 to 1000 Hz), receiver rates `00 7f` (125 to 8000 Hz), rate in
  use index `3` (1000 Hz).
- `0x8100`: onboard mode `01` (function 2), active profile `01 01` (function 4, factory profile 1),
  sector `0x0000` (profile list) all `FF` (255 bytes, blank list so factory profiles are in use),
  and **factory profile 1** (sector `0x0101`, 255 bytes):

  | Offset | Length | Observed bytes | Notes |
  |---|---|---|---|
  | 0–1 | 2 | `03 03` | same position as format 7's wireless/wired rate indexes (`3` = 1000 Hz) |
  | 2–3 | 2 | `00 00` | same position as format 7's default/shift DPI indexes |
  | 4–28 | 5 × 5 | `20 03 20 03 02`, `b0 04 b0 04 02`, `40 06 40 06 02`, `60 09 60 09 02`, `80 0c 80 0c 02` | five X/Y/LOD entries little-endian: 800, 1200, 1600, 2400, 3200 DPI, lift-off `2` (matches `0x2202` active DPI) |
  | 29–37 | 9 | `00 00 00 00 ff 00 ff ff ff` | unknown (offset 37 is `ff`, as in the PRO X 2 DEX's format 7 profiles) |
  | 38–43 | 6 | `14 08 0c 14 08 0c` | unknown: two identical 3-byte sequences (20, 8, 12) |
  | 44–47 | 4 | `3c 00 2c 01` | 60 and 300 little-endian (same position as format 7 timeouts) |
  | 48–67 | 5 × 4 | `80 01 00 01` … `80 01 00 10` | five standard mouse buttons (buttons 1 to 5) |
  | 68–207 | 140 | all `ff` | blank button, second-layer, and name areas |
  | 208–229 | 2 × 11 | `03 00 00 00 00 00 1f 40 00 00 00` (twice) | two `0x03` cycling blocks, period 8000 ms, brightness `0` (100 %) |
  | 230–251 | 2 × 11 | `03 00 00 00 00 00 1f 40 32 00 00` (twice) | two `0x03` cycling blocks, period 8000 ms, brightness `0x32` (50 %) |
  | 252 | 1 | `03` | same position as format 5/10 animation byte |
  | 253–254 | 2 | `ff ff` | blank CRC area (factory profile) |

No saved format 8 profile with modified settings has been captured yet, and offsets 29–43
(including `14 08 0c 14 08 0c`) are undocumented.

A USB cable test report on `test/logitech-pro-x2-superstrike-616@bfa80e9` (issue #616, comment #6,
Windows 11, `046d:c0a8` directly on USB,
`crates/perihub-core/tests/fixtures/transcripts/logitech-pro-x2-superstrike-usb.json`) confirmed
cable communication and read a saved profile list and saved profile 1:

- **Firmware:** `BL2 73.00.0011` / `MPM 42.01.0014` (newer than `MPM 42.00.0011` in comment #3).
- **Feature table:** still 35 features (excluding root), with two differences compared with
  comment #3: index `0x0c` reports `0x1b0c v1` (was `v0`), and index `0x10` reports `0x00c3 v1`
  (was `0x1500 v0`).
- `0x2202` and `0x8061`: same DPI range (100 to 44000, 957 values, both axes), active DPI
  (800/800, lift-off distance `2`), polling rate masks (`00 0f` cable, `00 7f` receiver), and
  active rate index `3` (1000 Hz) as in comment #3.
- `0x8100`: onboard mode `01` (function 2), active profile `00 01` (function 4, saved profile 1),
  and three 255-byte sectors:
  - **Sector `0x0000` (profile list):** `00 01 01 ff 00 02 00 ff 00 03 00 ff 00 04 00 ff 00 05 00 ff`,
    rest `ff`, CRC-CCITT (initial `0xFFFF`, bytes 0..253) `40 37` (matches stored `40 37`; same
    entry format and CRC as the G903 HERO of #115 and the G502 X Wireless of #125).
  - **Sector `0x0001` (saved profile 1):** identical byte-for-byte to factory profile 1 (`0x0101`,
    in both this USB report and comment #3) except bytes 253–254: `2a 38` (valid CRC-CCITT over
    bytes 0..253) in `0x0001` versus `ff ff` in `0x0101`.
  - **Sector `0x0101` (factory profile 1):** identical byte-for-byte to comment #3 (0 diffs).

Four G HUB screenshots attached in issue #616, comment #5 (Windows 11) document the settings G HUB
exposes for this mouse (UI observations only, not yet mapped to USB commands or profile offsets):

- **Sensitivity:** 5 DPI slots (default 800, 1200, 1600, 2400, 3200, individually enabled, plus an
  "Advanced" checkbox for X/Y split and lift-off distance), Wireless Report Rate (1000 Hz shown, up
  to 8000 Hz), Wired Report Rate (1000 Hz), and Hero Sensor Calibration (dropdown, default None).
- **Assignments:** 5 buttons (Primary Click, Secondary Click, Middle Click, Forward, Back), with
  DEFAULT and G-SHIFT layers (Commands, Keys, Actions, Macros, System).
- **Scroll Wheel:** **BHOP Mode** toggle (ignores the first scroll event unless a second arrives
  within the configured window) and **BHOP Sensitivity** slider (100 ms to 1000 ms).
- **HITS Configuration** (Haptic Inductive Trigger System): selectable for All (L+R) or per button
  (Left / Right), with **Actuation Point** (slider 1–10, Short Click to Long Click, default 5 on L
  and R), **Rapid Trigger** (default Off on L and R), **Click Haptics** (default 3 on L and R), and
  Pro Presets / HITS Code / Test HITS.

Because `0x0001` still holds factory default values, **no mapping is confirmed yet** for modified
format 8 fields, BHOP Mode / Sensitivity, HITS settings, or Hero Sensor Calibration. In
particular, it is not known which of those live in profile offsets 29–43 (where both `0x0001` and
`0x0101` hold `00 00 00 00 ff 00 ff ff ff 14 08 0c 14 08 0c`) and which use dedicated HID++
features (such as `0x1b0c`, `0x9403`, `0x1e30`, or `0x1877`). Targeted USB captures
(`docs/captures.md`) changing one setting at a time are needed before enabling writes. **PeriHub
does not assume a layout for format 8**: it keeps the mouse strictly read-only, does not parse or
save format 8 profiles, and reads `0x2202`, `0x8061`, and profile 1 / factory profile 1 read-only.

## The G604, and a mouse over Bluetooth Low Energy

Issue [#43](https://github.com/hex-dump/perihub/issues/43) asks for a G604, with the id it has over
Bluetooth.

### Its ids

libratbag's device file names the G604 (driver `hidpp20`) with `usb:046d:4085;bluetooth:046d:b024`.
`4085` is the id the mouse reports through a LIGHTSPEED receiver (PeriHub's *wireless id*, as for the
other wireless mice); `b024` is the id of its Bluetooth HID device. The G604 has no data cable, so it
has no USB id of its own. A mouse that PeriHub names with a Bluetooth id is found by it, and by nothing
else.

### What a G604 answers **(G604)**

From the debug log of libratbag's issue #1477 (Linux, a G604 behind a `c539` receiver, which PeriHub
reads the same way as the receiver of any other mouse):

- HID++ 4.2, with 33 features in its table, the root included. The log lists them all, the hidden ones
  too (`0x0020` reset and `0x00C2` firmware update among them, which PeriHub never calls).
- `0x1000` battery: `5A 32 00` is 90 %, the next level 50 %, state 0 (discharging).
- `0x8060` polling rate: the list byte `8B` is 1, 2, 4 and 8 ms; 1 ms (1000 Hz) in use.
- `0x2201` DPI: 100 to 25600 in steps of 50 (list `0064 E032 6400 0000`); 4750 now, 800 the default.
- `0x8070` colour LEDs: one zone, the logo, with four effects.
- `0x8100` onboard profiles: `01 03 01 05 01 10 10 00FF 0A 04` is memory model 1, profile format 3, macro
  format 1, 5 profiles of which 1 is a factory profile, 16 buttons, 16 sectors of 255 bytes. That is the
  memory format a G502 X Wireless confirmed in issue #15 (format 3, 255 bytes), so a G604 is read and
  written like the other mice that use it, by its memory format and not by its name.
- The profile list (sector 0) enables profiles 1 to 3 and not 4 and 5; profile 3 is the active one
  (`0x8100` function 4 answers 3). The first profile (sector 1) has 4000 DPI, 1 ms and the name
  "Firefox", and its 16 buttons are left, right and middle click, a G-shift button, the two side
  buttons, seven macros (all in sector 6) and three slots with a function (`90 10 FF 00`, `90 11 FF 00`,
  `90 00 FF 00`). PeriHub 0.10.0 had no name for these and showed them as a custom value that could not be put
  back (issue #167); see [Special functions](#special-functions-the-0x90-bindings).
- `crates/perihub-core/tests/fixtures/g604/` holds the first eight sectors of that log, as the mouse
  answered them, and the tests build the simulated mouse from them. The log has no unit id; the one the
  tests give the mouse is made up and stays out of the transcript like the others.

Nothing from this list is a PeriHub finding: nobody has run PeriHub on a G604 yet.

### Over Bluetooth

The request of issue #43 (PeriHub 0.9.0 on Windows) lists the Bluetooth G604 as `046d:b024` with four
HID collections: the mouse (`0001/0002`), a keyboard (`0001/0006`, for the keys the mouse's own buttons
send), consumer keys (`000C/0001`) and a vendor one, usage page `FF43` usage `0202`. That last one is
the HID++ collection: Logitech devices that speak HID++ over Bluetooth Low Energy have it.

- **Which node.** Windows gives every collection a path of its own: PeriHub opens `FF43/0202` and not
  the mouse or keyboard ones. Linux has one hidraw node for the whole device, whose parent HID device is
  named `0005:046D:B024.NNNN` (the kernel's number for the Bluetooth bus is 5): PeriHub's udev rule
  opens that node to the user (`KERNELS=="0005:046D:B024.*"`), not by a USB attribute, which a Bluetooth
  device does not have.
- **Addressing.** A device that is connected directly is asked on device index `0xFF`, as with its
  cable. Solaar accepts an answer whose device number is the request's or its complement (`0xFF`
  asked, `0x00` answered; its comment says "BT device returning 0x00"): PeriHub accepts those too, over
  Bluetooth only. PeriHub sends only long reports (`0x11`) on every connection.
- **Asleep, away or silent.** A Bluetooth mouse that stops answering, or that the system can no longer
  write to, is asleep or out of range, as a mouse behind a receiver that does not answer is: PeriHub asks
  again when it is back. If its node is there and nothing answers when PeriHub opens it, the mouse's page
  says that it is connected but does not answer, so that it does not simply stay out of sight.
- **What is read.** Everything that is read through a receiver: the memory model and its sectors, the
  profile list, the active profile, DPI, polling rate, LEDs, battery and the feature table. The
  extended polling rate (`0x8061`) numbers two connections only, the cable and the receiver, so it is
  not asked over Bluetooth (the G604 has `0x8060`, which has no connection parameter).
- **What other programs send over Bluetooth.** Neither Solaar nor libratbag treats a Bluetooth device
  differently when it writes onboard profiles: Solaar's `OnboardProfiles.write_sector` (`hidpp20.py`)
  sends `0x8100` function 6 (sector, offset 0, length), function 7 for each 16-byte block and function 8,
  and libratbag's `hidpp20_onboard_profiles_write_sector` (`src/hidpp20.c`) the same three calls, with
  no check of the bus in either (libratbag only checks that the device has `0x8100`). Solaar switches
  the active profile (function 3) and the onboard mode (function 1) the same way on every connection.
  Solaar sends long reports to a Bluetooth device (`device.py`: "Bluetooth needs long messages"), and
  libratbag and the kernel's `hid-logitech-hidpp` turn short requests into long ones on a device whose
  descriptor has no short report, as the G604's HID++ collection does.
- **How long an answer may take.** Solaar waits 4 seconds for the answer to any request to a device
  (`DEFAULT_TIMEOUT` in `base.py`; 0.9 s only for the receiver's own requests), the kernel's driver 5
  seconds (`wait_event_timeout(..., 5*HZ)`), libratbag 1 second, with one more try. PeriHub keeps 1
  second for reads, so that a mouse that fell asleep is noticed quickly, and waits 4 seconds for the
  answer to a change sent over Bluetooth: a memory write answered late is not taken for a mouse that went
  away. A write is never sent twice (function 7 adds its block to the sector being written, so a second
  try would shift the rest), and a read is not either: `0x8100` function 5 answers with the bytes only,
  so a late answer to an earlier read could not be told apart from the answer to the next one.
- **Saving, experimental (issue #43).** Nobody had saved to a mouse over Bluetooth with PeriHub before
  the tester of #43, who uses the G604 mostly that way. Over Bluetooth PeriHub now does what it does through a
  receiver, on a tested memory format only (the G604's format 3 in 255-byte sectors is one; any other
  stays read-only, as `support` decides for every connection): the active profile and DPI level are
  switched, and profiles saved, behind the **No warranty** box (asked apart from the one for the
  receiver), with a backup of every sector first, every sector read back right after it is written
  (macros first, the profile after them), no save below 15% battery, the profile list (sector 0) never
  written, and the save undone after 15 seconds unless the user keeps it. The command line, which cannot
  offer the undo, sends nothing over Bluetooth, not even a profile switch.
- **A mouse that stops answering in the middle of a save.** Over Bluetooth a mouse that does not answer
  in time, or that the system can no longer write to, is asleep or away. If that happens during a save,
  the save stops, and PeriHub tries to put the backup back at once; when the mouse cannot be reached for
  that either, the mark of the save that was not kept stays on disk with the backup's name, the error
  says so, and the backup goes back by itself the next time the mouse is opened, within a day (as after a
  save interrupted through a receiver). The profile list is never written over Bluetooth, so an
  interrupted save leaves at most the macro sectors and the one profile it was writing different from
  the backup until then. What a G604 does with a sector whose write was never ended (function 8) is not
  known: nobody has seen it.
- **What the test report shows.** Over Bluetooth the write log keeps, for each change sent, the mouse's
  answer and how long it took ("ok, answer empty, 35 ms"), and the test report lists the last writes of
  the session with them, and says `Support: experimental (saves over Bluetooth)`. The replay test
  `logitech-g604-bluetooth.json` is the transcript of the 0.9.7 report of #43 (only reads), opened as
  the interface opens it now.

## The G305 and 0x8060 polling rate (issue #363)

The test report of a G305 (`046d:c53f`, slot 1, wireless id `4074`, firmware BOT 69.01.0014 / RQM 68.01.0014,
PeriHub 0.15.0 on Windows, [issue #363](https://github.com/hex-dump/perihub/issues/363)) showed:

- Memory model 1, profile format 3, macro format 1, 1 profile (and 1 factory profile), 6 buttons, 6 sectors
  of 255 bytes, with a valid profile list in sector 0 (`00 01 01 00 ff ff 00 00`, CRC `58 7c`).
- `0x8060` function 0 answered `80` (bit 7 only: 8 ms / 125 Hz), whereas onboard profile 1 held `1` (1 ms /
  1000 Hz) in byte 0. These are the advertised choices and the stored value. The active rate was not measured.
- PeriHub 0.15.0 rejected an unrelated DPI change during local validation. Only on this receiver model,
  when 8 ms is the only advertised choice, PeriHub can keep 1 ms if the destination profile still has
  a valid checksum and already contains 1 ms. The editor offers that stored value alongside 8 ms.
- The follow-up on build `fed7901` showed HID++ error `0x02`, zero logged writes and 800 DPI still in place.
  Build `c42a27f` identified the failing read: `backing up sector 2: invalid argument (0x02)`.
  Sectors 0 (profile list) and 1 (profile 1) read normally, while unwritten macro sector 2 answered
  `invalid argument (0x02)` just as an unwritten profile list does on the G305.
- During backup and restore, if every valid-CRC profile parses cleanly and an unreferenced macro sector
  (not the directory, not a profile sector, and not referenced by any profile's macros) answers `0x02`,
  PeriHub records it as blank (`0xFF`), which `restore_order` already skips instead of writing back.
  Directory sectors, profile sectors, referenced macro sectors, and any other error code still abort
  before anything is written.

The read-only transcript is in `crates/perihub-core/tests/fixtures/transcripts/logitech-g305-receiver.json`.

A later test report of a G305 reporting as "G304 Lightspeed Wireless Gaming Mouse" (`046d:c53f`, slot 1,
wireless id `4074`, firmware BOT `69.02.0021` / RQM `68.02.0021`, PeriHub 0.19.0 on Windows x86_64,
[issue #582](https://github.com/hex-dump/perihub/issues/582)) reported the same memory layout
(memory model 1, profile format 3, macro format 1, 6 sectors of 255 bytes, 1 profile, 1 factory profile,
6 buttons, valid profile list in sector 0 with CRC `58 7c`), while `0x8060` function 0 answered `8b`
(1, 2, 4 and 8 ms, all four advertised polling rates), so the `#363` fallback was not needed on that
firmware.

Another G305 test report (`046d:c53f`, slot 1, wireless id `4074`, firmware `BL2 66.00.0004`,
`RQM 78.00.0004`, PeriHub 0.19.0 on Windows x86_64,
[issue #593](https://github.com/hex-dump/perihub/issues/593)) reported the same memory layout
(memory model 1, profile format 3, macro format 1, 6 sectors of 255 bytes, 1 profile, 1 factory profile,
6 buttons, valid profile list in sector 0 with CRC `58 7c`), and `0x8060` function 0 likewise answered
`8b` (1, 2, 4 and 8 ms). The tester also ran the save test (1600 to 1650 DPI and back), and all five
checks passed (`write_roundtrip`, `found_again`, `kept_after_replug`, `restored`, `undo_restored`).
