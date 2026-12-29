# SteelSeries Apex 3 (full size, `1038:161a`)

The full-size **SteelSeries Apex 3** (`1038:161a`, issue #577) is a 10-zone RGB keyboard. Its documented lighting protocol is **different** from both:

- the **Apex 3 TKL** (`1038:1622`, `crates/perihub-core/src/apex`): interface 1 (`ffc0/0001`), 65-byte output reports (`21`, `22`, `23`), 257-byte feature reports (`90`, `a3`, `aa`, `2a`, `11`), 8 zones, brightness `0..=16`.
- the **Apex Pro / 7 / 7 TKL / 5 / 9 TKL** (`docs/protocols/steelseries-apex.md`): interface 1 (`ffc0/0001`), 64-byte output and 642- or 512-byte feature reports (`90`, `a3`, `23`, `3a`/`40`, `3b`/`41`, `4b`, `61`).

PeriHub does **not** open or write to `1038:161a` yet. This page records the facts found in public sources and what is still missing before a driver can be added safely.

## Sources, in PeriHub's own words

- [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL-2.0-or-later, commit `be4e3c0f`, 26 December 2026; last change to the ten-zone source in `c71cc4f1`), its SteelSeries ten-zone keyboard support (`Controllers/SteelSeriesController/SteelSeriesApexTZoneController` and `SteelSeriesControllerDetect.cpp`, `SteelSeriesDevices.h`). GPL, so only facts were taken (USB id, interface number, packet size, report number, command bytes, brightness range, zone count, lack of effects). No code was copied.
- [OpenRGB issue #1644](https://gitlab.com/CalcProgrammer1/OpenRGB/-/issues/1644): lists only Windows interface 0 (`USB\VID_1038&PID_161A&MI_00`) and includes no HID report descriptor or USB capture.
- [Shank404/Apex3_RGBController](https://github.com/Shank404/Apex3_RGBController) (no license, facts only, no code copied): independently notes interface 3, report number `00`, a 32-byte payload (33 bytes with report number), command `0b` with second byte `00`, and 10 RGB triplets. It does not send brightness (`0a`) or save (`06`/`09`), and sends no read command.

Checked and not listing `1038:161a`:

- Linux kernel `drivers/hid/hid-steelseries.c` and `drivers/hid/hid-ids.h`.
- `flozz/rivalcfg` (mice only).
- `not-jan/apex-tux` (OLED Apex models).

Nothing here comes from SteelSeries GG / Engine or from decompiling any official software.

## Facts documented so far

| Property | Value | Source |
|---|---|---|
| USB id | `1038:161a` | OpenRGB, issue #577 |
| USB interface | `3` (no usage page or usage recorded) | OpenRGB, Shank404 |
| Report number | `00` | OpenRGB, Shank404 |
| Output report length | 33 bytes (report number `00` + 32 payload bytes) | OpenRGB, Shank404 |
| Lighting zones | 10 | OpenRGB, Shank404 |
| Brightness range | `00` to `64` (0 to 100) | OpenRGB |
| Built-in rainbow effect | Not supported | OpenRGB |
| Read commands | None documented | OpenRGB, Shank404 |

### Output reports (33 bytes, report number `00` first)

| Payload bytes (after report number `00`) | Meaning | Source |
|---|---|---|
| `0a 00 BB 00 ...` | Set brightness, `BB` from `00` to `64` (0 to 100) | OpenRGB |
| `0b 00 R0 G0 B0 ... R9 G9 B9` | Set 10 zones' RGB colors (bytes 3..33 with report number included) | OpenRGB, Shank404 |
| `06 00 08 00 ...` followed by `09 00 00 00 ...` | Two-packet save sequence | OpenRGB |

## What is missing (why PeriHub does not open `1038:161a` yet)

1. **No HID report descriptor for interface 3 (or the other interfaces).**
   - Neither OpenRGB (which selects interface 3 without a usage page or usage) nor any other public source we checked includes the report descriptors of `1038:161a`.
   - Under PeriHub's policy (`CONTRIBUTING.md`), on Linux an interface stays closed until a descriptor from the real device shows that it does not carry keyboard typing.
   - Note: `crates/perihub-core/src/report_devices.rs` currently lists `0x161A` among known SteelSeries keyboard IDs, so PeriHub 0.19.0 hides `1038:161a` from **Send a report**. Descriptors must be collected with `lsusb` / sysfs until that is changed or a descriptor is posted on issue #577.
2. **No read commands or read-back.**
   - No firmware version read, no brightness read, no color read-back, and no key-map read are documented.
   - PeriHub never sends a save command (`06`/`09`) to a device that cannot read its settings back.
3. **Volatility and save semantics need confirmation.**
   - OpenRGB implements both `0a`/`0b` and the two-packet save (`06`/`09`).
   - Shank404 sends only `0b` (no `0a`, no save).
   - It is not documented whether `0b` alone is lost on unplug/reboot, whether `0a` affects direct colors or onboard brightness keys, or whether the two-packet save stores colors, brightness, or both.
4. **New protocol family with no confirmed keyboard yet.**
   - Because `1038:161a` does not share commands with the Apex 3 TKL (`1038:1622`) or the per-key Apex models (`1038:1610`/`1612`/`1618`/`161c`/`1634`), it counts as a separate protocol family.
   - Other features from SteelSeries GG (key remapping, macros, onboard effects, firmware version) have no public documentation and would need USB captures (`docs/captures.md`).

## Next step

Once an owner supplies the USB interface list and HID report descriptors of `1038:161a` (especially interface 3) on issue #577, confirm whether interface 3 is vendor-only (no keyboard typing collection) and whether its output report length is 32 bytes (33 with report number `00`). If confirmed, a RAM-only (`0a`/`0b` only, never `06`/`09`) experimental lighting driver can be evaluated behind PeriHub's usual safeguards (explicit warning that it cannot read back or undo), with USB captures requested for any remaining SteelSeries GG features.
