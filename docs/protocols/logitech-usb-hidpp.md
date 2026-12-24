# Logitech HID++ devices on their own connection

How PeriHub finds and reads a Logitech HID++ 2.0 device that is not behind a receiver: a keyboard on its
USB cable, or one connected over Bluetooth Low Energy (issues #181, #360 and #496). PeriHub is for mice and keyboards only; headsets are out of scope. The code is
`crates/perihub-core/src/hidpp/direct.rs` (the table and the probe) and `direct_devices` / `poll_direct` in
`crates/perihub-core/src/manager.rs`. What is read once the device answers is the same as for a device
behind a receiver that PeriHub knows only by its features (`UnsupportedDevice` in
`crates/perihub-core/src/hidpp/receiver.rs`; lighting: [logitech-keyboard-lighting.md](logitech-keyboard-lighting.md)).

**Sources.** Facts only, no code copied. The HID collections each device reports, from its owner's device
request on PeriHub's GitHub ([issue #40](https://github.com/hex-dump/perihub/issues/40)). The Linux kernel's
`drivers/hid/hid-logitech-hidpp.c` (GPL-2.0, master of 2026-11): which device index it sends, and how it picks the
report length. Solaar (GPL-2.0, master of 2026-11, `lib/logitech_receiver/base.py` and `device.py`,
`lib/hidapi/hidapi_impl.py`): the device index it uses for devices without a receiver, the USB id range it
treats as receiverless HID++ 2.0 keyboards, and how it tells a HID++ collection on Windows. No decompiled
Logitech software was used.

The PRO K/DA (issue #40) was read this way until it got a driver of its own, which also changes it: see
[logitech-pro-kda.md](logitech-pro-kda.md). What it answered here is kept below.

## The HID collections

Older Logitech devices and the receivers have their HID++ reports in collections of the vendor usage page
`ff00`: usage `0001` holds the short report (id `10`, 7 bytes) and usage `0002` the long one (id `11`,
20 bytes). The newer devices use the vendor usage page **`ff43`** instead. What PeriHub saw so far:

| Device | USB ID | Interface | Collections |
|---|---|---|---|
| PRO K/DA keyboard, on its cable | `046d:c339` | 0 | `0001/0006` (keyboard) |
| | | 1 | `0001/0006` (keyboard), `000c/0001` (consumer keys), `ff43/0602`, `ff43/0604` |
| PRO X RAPID keyboard, on its cable | `046d:c35b` | 0 | `0001/0006` (keyboard) |
| | | 1 | `0001/0002`, `0001/0080`, `000c/0001` |
| | | 2 | `ff00/0001`, `ff00/0002` (HID++, short and long report, no typing) |
| G316 X 75 keyboard, on its cable (issue #355) | `046d:c36a` | 0 | `0001/0006` (keyboard) |
| | | 1 | `0001/0002` (mouse), `000c/0001` (consumer keys) |
| | | 2 | `ff00/0001`, `ff00/0002` (HID++, short and long report, no typing) |
| G815 keyboard, on its cable (#212) | `046d:c33f` | 0 | `0001/0006` (keyboard) |
| | | 1 | `0001/0006` (keyboard), `0001/0002` (mouse), `000c/0001`, `ff43/0602`, `ff43/0604` |
| G915 X keyboard, on its cable (#377, Linux; #476, Windows) | `046d:c359` | 0 | `0001/0006` (keyboard) |
| | | 1 | `0001/0002`, `0001/0080`, `000c/0001` |
| | | 2 | `ff00/0001` (id 10, 7B), `ff00/0002` (id 11, 20B) (HID++ only, no typing) |
| G910 keyboard, on its cable (#374, Windows) | `046d:c335` | 1 | `000c/0001`, `ff43/0602` (id 11, 20B), `ff43/0604` (id 12, 64B); Linux typing status unconfirmed, so kept closed on Linux |
| MX Keys Mini keyboard, over Bluetooth (Windows) | `046d:b369`, release 0x0007 | none | `0001/0006` (keyboard, report id 1), `000c/0001` (consumer keys, id 3), `ff43/0202` (HID++, report id 11: 20 bytes in and out) |
| G515 LS TKL keyboard, over Bluetooth (Windows, [#496](https://github.com/hex-dump/perihub/issues/496)) | `046d:b390`, release 0x0011 | none | `0001/0002` (mouse, id 15), `0001/0006` (keyboard, id 18), `000c/0001` (consumer keys, id 03), `ff43/0202` (HID++, id 11, 20 bytes in and out), `ff47/0001` (feature report id f0, 5 bytes; unknown, PeriHub does not use it) |
| Signature M650 L mouse, over Bluetooth (Windows, [#360](https://github.com/hex-dump/perihub/issues/360)) | `046d:b02a`, release 0x0014 | none | `0001/0002` (mouse, id 02), `ff43/0202` (HID++, id 11, 20 bytes in and out) |

Known only from other projects' lists, not yet from a report (so PeriHub only reads them, and keeps them closed on
Linux until a descriptor shows whether typing shares their interface):

- The G512 (`046d:c342`), G512 RGB (`c33c`, which g810-led calls the G513), G610 Orion (`c333`, `c338`), G810 Orion
  Spectrum (`c331`, `c337`) and the G910 Orion Spark's first id (`c32b`): interface 1, usage page `ff43`, where
  OpenRGB's G810 and G910 controllers opened them (release 0.9) and as on the G910 above; g810-led sends the same
  lighting commands to each of them, and Solaar gives the G512 RGB interface 1 too.
- The G915 (`046d:c33e`) and G915 TKL (`c343`) on their cable: interface 2, usage page `ff00`, usage `0002` in
  OpenRGB, the layout of the G915 X above. usb.ids names `c33e` the G915; Solaar gives `c343` to the G915 TKL.

OpenRGB also gives `046d:c232` to a G813; usb.ids and other projects know that id as the "Gaming Virtual Keyboard" that
Logitech's software creates, so PeriHub leaves it out.

On Windows each collection has a path of its own, and a write to a collection whose descriptor has no
report with that id fails at once (hidapi gives an error), before anything reaches the device. On the
PRO K/DA (issue #40, Windows) `ff43/0604` refused the long report with "WriteFile: Incorrect function" and
`ff43/0602` answered "HID++ 4.2": as on the G213, whose descriptor gives `0602` the long report (id `11`,
20 bytes) and `0604` the 64-byte one (id `12`, see logitech-g213.md). PeriHub tries the HID++ collections
of the interface in turn, those known to carry the long report first (`ff43/0602`, `ff00/0002`), then
`ff43` before `ff00`, the higher usage first, and keeps the first where the device answers. Solaar does something similar on Windows: it asks each collection for an input report `10` of
7 bytes and `11` of 20 bytes, and takes those that have them as short and long HID++ collections.

The Linux reports for the [G815](https://github.com/hex-dump/perihub/issues/212#issuecomment-7854805901)
and [PRO K/DA](https://github.com/hex-dump/perihub/issues/40#issuecomment-7852145371) confirm that
interface 1 carries keyboard input alongside HID++. PeriHub can read descriptors from sysfs without opening
the device. Linux [hidraw reads](https://docs.kernel.org/hid/hidraw.html) deliver input reports for the node.
Changing udev permissions or discarding keyboard reports after reading would still expose typing to the app.
A safe control path would need to isolate HID++ before delivery to userspace. PeriHub skips known mixed
interfaces even when hidapi omits the keyboard collection, and always rejects a shared keyboard path.
The G815 drawing uses the [Logitech guide](https://www.logitech.com/assets/65841/g815-lightsync-rgb-mechanical-gaming-keyboard.pdf) and the owner's list of controls.
These landmarks do not imply any report IDs, live state or ability to remap the keys.

Over Bluetooth Low Energy there is no USB interface number: the system lists each collection with a path of its own
on Windows, and the HID++ one (`ff43/0202`, only the long report) is opened like a Bluetooth mouse's
(`HidppDevice::over_bluetooth`: the device may answer on index `00` to a request sent to `ff`). On Linux one
hidraw node holds the three collections, so the keyboard's typing is on it: PeriHub does not open it, as for the
PRO K/DA. The device sleeps when idle and does not answer; PeriHub asks again every 30 seconds.

The same holds for the G515 LS TKL, with five collections. Its id over Bluetooth is not settled: the keyboard of the
request names itself `G515_LS_TKL` there and has `b390`, while the G515 LS TKL of issue #253 and the one in Solaar's
device dump both list `b389` in their device info (`0x0003`). No other source used here gives `b390`, and no G515 has
answered PeriHub over Bluetooth yet, so this connection is only read, though the lights are driven on the cable and
behind the receiver. A test report shows which ids and features the keyboard lists itself. `b389` is not in PeriHub's
table: nobody has reported a keyboard connected with it.

The Signature M650 L reports only mouse and HID++ collections. Its Bluetooth node on Linux can therefore be opened without exposing typing. PeriHub uses the long HID++ report and keeps the connection read-only. The Windows request provides descriptors only. Battery and DPI readings still need a device test.

## The device index

A request is `11`, the device index, the feature index, `function << 4 | software id`, then up to 16
bytes of parameters (the long report, as PeriHub sends to every HID++ 2.0 device). Behind a receiver
the index is the receiver's slot. Without a receiver:

- Linux's `hid-logitech-hidpp` sets the index to `ff` in every request it sends; for a device behind a
  receiver `hid-logitech-dj` rewrites it on the way.
- Solaar uses `ff` for a device on its own connection whose description says HID++ 2.0 or newer.

PeriHub asks at `ff`, with the root's "get protocol version" (feature index 0, function 1, a read
that changes nothing, with `5a` as the ping byte the device sends back). A device that answers with
version 2 or newer is read; anything else (an error, a HID++ 1.0 answer, no answer within a second) goes
into the test report as it came, as "usage page ff43, usage 0602, index ff: HID++ 4.2", and the next
collection is tried. A device that has not answered is asked again every 30 seconds.

## What is sent

Only reads, as on any device PeriHub has not tested (`READ_ONLY_CALLS` and `READ_ONLY_GETS` in
`crates/perihub-core/src/hidpp/mod.rs`, enforced by `Access::ReadOnly` for the whole connection):

| Feature | Functions | What PeriHub reads |
|---|---|---|
| `0000` root | 0 get feature, 1 get protocol version | the feature indexes; the HID++ version |
| `0001` feature set | 0 count, 1 get feature id | every feature the device lists, with its flags and version |
| `0003` device info | 0 info, 1 firmware entity | entity count, transports and product ids (the unit id stays out of the report), firmware names and versions |
| `0005` device name | 0 length, 1 name chunk, 2 type | the name and the kind |
| `1004`, `1000`, `1001` | 1, 0, 0 | the battery, whichever the device has, with its reply as it came |
| `8070` colour LED effects | 0 zone count, 1 zone info, 2 effect info | the zones, their location and the effects each offers |
| `8040`, `8071`, `8081`, `4540` | the reads of [logitech-keyboard-lighting.md](logitech-keyboard-lighting.md) | brightness, zones and effects, startup effect, light timers, who drives the lights, per-key bitmap, layout |
| `8061` extended report rate | 0 | rates for this connection, selector 0 on USB and 1 on wireless, only if advertised |
| `2201`, `8060`, `8100` | 1; 0; 0 | DPI range, polling rates, onboard memory description, if listed |
| `1814`, `1982` | 0; 0 and 2 | the hosts and the backlight, see [logitech-keyboard-state.md](logitech-keyboard-state.md) |

The device page never offers a DPI change or **Drive the lights** on such a device (`read_only` in
`UnsupportedDevice`), and the connection would refuse them anyway.

**The G815, the G515 LS TKL and the G915 X are the exceptions** (`DirectModel::drive`, issues #212, #451 and #476; the
G515 LS TKL gets on its cable what it already gets behind its receiver, issue #253, and the G915 X what the G915 X LS gets): each is read first with these reads, and then
gets what a G915 behind its receiver gets, as experimental: the lights in host mode and the G, M and MR keys (see
[logitech-keyboard-lighting.md](logitech-keyboard-lighting.md), "The G815 on its cable"). The connection opens
read-only, and only the Host access of a keyboard whose features allow it lifts that, after the No warranty box.
