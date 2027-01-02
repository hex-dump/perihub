# Devices

What PeriHub recognizes, and how far each device is supported. PeriHub only talks to the
devices listed here, to unlisted Logitech (`046d:*`) HID++ 2.0 mice and keyboards in read-only
mode (below), and to the keyboards with QMK firmware described at the end: it never sends anything
to any other device it does not recognize.

**Support levels**

| Level | What PeriHub does |
|---|---|
| ✅ **Supported** | Tested on real hardware; see the report for the connection and features confirmed. |
| 🧪 **Experimental** | Recognized, not tested yet. PeriHub reads it, and you can make experimental changes at your own risk (see each section). |
| 👁 **Read-only** | Recognized, not tested yet. PeriHub reads it and changes nothing. |
| **Depends on the memory format** | PeriHub checks the format reported by the mouse to determine its support level. |
| **Recognized** | PeriHub identifies the device without sending commands. |

Use **Test my device** under **Tools** to review readings and submit a report to GitHub. You can skip the optional save test. For Logitech mice with onboard profiles the
level follows the memory format the mouse reports, so one report moves up every mouse that uses
the same format.

- [SteelSeries](#steelseries)
- [Logitech mice with onboard profiles](#logitech-mice-with-onboard-profiles)
- [Logitech G300](#logitech-g300)
- [Logitech devices on their own connection](#logitech-devices-on-their-own-connection)
- [Corsair](#corsair)
- [ASUS](#asus)
- [SteelSeries mice](#steelseries-mice)
- [SteelSeries Apex Pro, Apex 7, Apex 7 TKL, Apex 5 and Apex 9 TKL](#steelseries-apex-pro-apex-7-apex-7-tkl-apex-5-and-apex-9-tkl)
- [Razer mice](#razer-mice)
- [Razer keyboards](#razer-keyboards)
- [Glorious mice](#glorious-mice)
- [Logitech G213 Prodigy](#logitech-g213-prodigy)
- [Logitech PRO K/DA](#logitech-pro-kda)
- [Logitech G600](#logitech-g600)
- [Older Logitech mice: G9, G9x, G500, G500s, G700, G700s](#older-logitech-mice-g9-g9x-g500-g500s-g700-g700s)
- [Roccat mice](#roccat-mice)
- [Pulsar mice](#pulsar-mice)
- [Pulsar CrazyLight and Lamzu Atlantis](#pulsar-crazylight-and-lamzu-atlantis)
- [Cooler Master mice](#cooler-master-mice)
- [EVGA mice](#evga-mice)
- [YJX mice](#yjx-mice)
- [Mice behind the SinoWealth receiver 258a:002f](#mice-behind-the-sinowealth-receiver-258a002f)
- [MCHOSE receiver 3837:100b](#mchose-receiver-3837100b)
- [Attack Shark X11](#attack-shark-x11)
- [Wraith W60 and Artery W669 keyboards](#wraith-w60)
- [EVision keyboards](#evision-keyboards)
- [SinoWealth keyboards](#sinowealth-keyboards)
- [Keyboards with QMK firmware (Vial, VIA)](#keyboards-with-qmk-firmware-vial-via)

## SteelSeries

| Device | USB ID | Level |
|---|---|---|
| Apex 3 TKL | `1038:1622` (firmware 3.0.4) | ✅ Supported |
| Apex 3 | `1038:161a` | Recognized, PeriHub sends nothing to it yet ([issue #9](https://github.com/hex-dump/perihub/issues/9)) |

## Logitech mice with onboard profiles

These mice speak Logitech's HID++ 2.0 protocol. The list comes from
[libratbag](https://github.com/libratbag/libratbag).

- **Logitech G502 HERO** (`046d:c08b`): ✅ supported.
- **Logitech G502 X Wireless** (`046d:c098`): ✅ supported with the USB cable on its tested memory format
  (format 3 in 255-byte sectors, [issue #15](https://github.com/hex-dump/perihub/issues/15)). A firmware
  update can move it to an untested memory format, such as profile format 10 on newer 44K firmware
  ([issue #125](https://github.com/hex-dump/perihub/issues/125)): it is then 🧪 experimental with the cable and
  read-only through its receiver.
- **Every other mouse below**: the level depends on the format of the mouse's onboard memory,
  which PeriHub reads from the mouse every time it connects. Many models share a format, and the
  same model can change format with a firmware update, so the level is not fixed per model:
  - ✅ **a tested format**: profile format 2 in 256-byte sectors (the G502 HERO's), format 3 in
    255-byte sectors (the G502 X Wireless's), format 4 in 255-byte sectors (the G502 X's and the G903 HERO's), or format 5 in 255-byte sectors (the G502 X PLUS's). The mouse is supported, whatever the model.
  - 🧪 **a format PeriHub can write but nobody has tried yet** (format 1 to 5 in other 255- or 256-byte
    sectors; format 1 is the G502 Proteus Core's, with the layout of 2 and 3 where PeriHub writes, see
    [protocols/logitech-onboard-profiles.md](protocols/logitech-onboard-profiles.md)): you can save at your own risk with the USB cable. Before the first save to that
    mouse PeriHub asks you to tick a **No warranty** box, and each save is undone after 15 seconds
    unless you keep it. Enabling or disabling profiles stays off.
    Format 10 (a G502 X PLUS or G502 X Wireless with newer firmware,
    [issue #490](https://github.com/hex-dump/perihub/issues/490)) is one of these in 255-byte sectors only: its
    layout is that of format 5 with a few more fields. A tester saved DPI levels, the polling rate, buttons, G-Shift,
    single-sector macros and all seven lighting effects to a G502 X PLUS with its cable, and they stayed, so PeriHub calls
    that model confirmed with the cable. The box and the undo stay, because multi-sector macros, the profile list and the
    G502 X Wireless have no report yet, and through a receiver this format is only read.
  - 👁 **any other format**: read-only.

  The test report shows the format of your mouse, and one report makes a format tested for every
  mouse that uses it (except format 10, see above).
- **A mouse nothing was ever saved to** has no profile list of its own and uses its factory
  profiles: PeriHub shows those. With a tested format the first save creates the list, with a copy
  of the factory profiles. With an untested one PeriHub does not create it: save a profile once
  with Logitech G HUB or Onboard Memory Manager first.
- **Wireless models** are also recognized through their LIGHTSPEED receiver (`046d:c539`, `c53a`,
  `c53d`, `c53f`, `c541`, `c543`, `c545`, `c547` or `c54d`). With a tested memory format PeriHub
  switches the profile and DPI level, and saves over the radio as G HUB does (No warranty box,
  15-second undo, not below 15% battery); otherwise it only reads. Saving through a receiver is **confirmed** on the
  models a tester saved to that way: the G502 LIGHTSPEED ([issue #28](https://github.com/hex-dump/perihub/issues/28)),
  the G Pro X Superlight ([#350](https://github.com/hex-dump/perihub/issues/350)), the G502 X Wireless
  ([#385](https://github.com/hex-dump/perihub/issues/385)) and the G305
  ([#363](https://github.com/hex-dump/perihub/issues/363)). On other models it is experimental. A G903 HERO
  was reached and read through a `c539` receiver on Linux and Windows
  ([issues #22](https://github.com/hex-dump/perihub/issues/22) and [#115](https://github.com/hex-dump/perihub/issues/115)), and a G502 LIGHTSPEED through a
  POWERPLAY mat (`c53a`) on Windows was read and saved to ([issues #4](https://github.com/hex-dump/perihub/issues/4)
  and [#28](https://github.com/hex-dump/perihub/issues/28)).
- **The G604** (`4085` through its receiver) is also recognized over **Bluetooth** (`046d:b024`, issue
  [#43](https://github.com/hex-dump/perihub/issues/43)): PeriHub reads its profiles, buttons, DPI,
  polling rate and battery there, and on a tested memory format (the G604's is one) switches profiles and
  DPI levels and saves profiles over Bluetooth as an experimental feature, as through a receiver: the
  **No warranty** box first, a backup, every sector read back, the 15-second undo (and the backup put back
  by itself if the mouse drops in the middle of a save), no save below 15% battery, the profile list left
  alone. A tester saved to a G604 over Bluetooth on Windows (72 writes sent, none refused: 0.13.0, issue
  #43), so the G604 is **confirmed over Bluetooth**: the app and the test report say so, and the
  safeguards stay, as for every save over a radio. Any other memory format, and the command line, only read it. **The polling rate is the
  Bluetooth link's, not the profile's**: over Bluetooth Low Energy a report goes out at most once per connection
  interval (7.5 ms at best), so the mouse reports at about 133 Hz whatever the profile says. PeriHub still
  stores the 250, 500 or 1000 Hz you choose in the profile and says so beside the control over Bluetooth; the
  mouse uses it through its LIGHTSPEED receiver. On Linux a udev rule opens the mouse's Bluetooth node (`KERNELS=="0005:046D:B024.*"`). Through the
  receiver a G604 follows its memory format (format 3 in 255-byte sectors, as its own answers say, like
  the G502 X Wireless's): see [protocols/logitech-onboard-profiles.md](protocols/logitech-onboard-profiles.md).
- **PRO 2 LIGHTSPEED, PRO X 2 DEX and PRO X 2** (profile format 7) are recognized, with a cable (not the PRO X 2:
  its cable id is not known yet) and through their LIGHTSPEED receiver (`c543`, `c54d`), and only read. Format 7 is a layout PeriHub cannot
  write yet, and these mice have neither the usual adjustable DPI (`0x2201`) nor the usual polling
  rate (`0x8060`) feature: they use the extended ones (`0x2202`, `0x8061`), which PeriHub reads (DPI
  ranges of both axes and lift-off distance, DPI in use, polling rates up to 8000 Hz and the one in
  use) and shows in the test report, together with each profile as stored. PeriHub never switches
  their onboard mode: another project found that a PRO X 2 loses its button assignments when it
  does. Nothing is changed and nothing is saved until testers confirm the readings against G HUB
  ([issues #32](https://github.com/hex-dump/perihub/issues/32) and
  [#33](https://github.com/hex-dump/perihub/issues/33)). The PRO X 2 (wireless id `40a9`, behind a `c54d`
  receiver, [issue #207](https://github.com/hex-dump/perihub/issues/207)) was read on Windows with PeriHub 0.10.0:
  profile format 7 in 16 sectors of 255 bytes, DPI 100 to 44000, polling rates 125 to 8000 Hz, no `0x8070` lights.
- **PRO X2 SUPERSTRIKE** (profile format 8, [issue #616](https://github.com/hex-dump/perihub/issues/616)) is recognized through its LIGHTSPEED receiver (`c54d`; wireless id `40bd`) and with its USB cable (`046d:c0a8`, tested on Windows, not yet on Linux), and only read. Its reports showed `0x2202` DPI (100 to 44000, 957 values, both axes; active X/Y 800, lift-off 2), `0x8061` polling rates (125 to 1000 Hz cable, 125 to 8000 Hz receiver; in use 1000 Hz), battery (`0x1004`), no `0x8070` lights, and 16 sectors of 255 bytes in **profile format 8** (blank list and factory profile 1 in comment #3; saved list with CRC `40 37` and saved profile 1 matching factory profile 1 with CRC `2a 38` on USB in comment #6). Because no modified format 8 profile, BHOP Mode, or HITS protocol mapping is documented from USB captures yet, PeriHub sends only reads and does not parse or save format 8 profiles.
- **PRO X1 SUPERSTRIKE** (profile format 8, [issue #654](https://github.com/hex-dump/perihub/issues/654)) is recognized through its LIGHTSPEED receiver (`c547`; wireless id `40cd`) and by the cable id reported in `0x0003` (`046d:c0b7`, not yet tested on a cable or on Linux), and only read. Its receiver report showed `0x2202` DPI (100 to 25600, step 50), `0x8061` polling rates (125 to 1000 Hz through the receiver), battery (`0x1004`), no `0x8070` lights, and 16 sectors of 255 bytes (5 profiles, 1 factory, 5 buttons) in **profile format 8**. Because format 8 is not documented yet, PeriHub sends only reads and does not parse or save format 8 profiles.
- **G304 X LIGHTSPEED** (profile format 7, [issue #353](https://github.com/hex-dump/perihub/issues/353)) is recognized with a cable (`046d:c0a7`) and through its LIGHTSPEED receiver (`c547`; wireless id `40bc`), and only read like the PRO mice above: `0x2202` DPI (100 to 25600 in steps of 50 on both axes, no lift-off distance), `0x8061` polling rates (125 to 1000 Hz), the battery (`0x1004`), and five profiles of 6 buttons in 16 sectors of 255 bytes; no `0x8070` lights. Nothing is written (format 7 is read-only, and PeriHub never switches its onboard mode).
- **G309 LIGHTSPEED** (profile format 6, [issue #338](https://github.com/hex-dump/perihub/issues/338)) is recognized through its LIGHTSPEED
  receiver (`c53a`; wireless id `40b1`) and read like the PRO mice above: `0x2202` DPI (100 to 25600, 383 values, one axis, no lift-off
  distance), `0x8061` polling rates (125 to 1000 Hz), the battery (`0x1004`) and five profiles in 10 sectors of 255 bytes, read with the
  layout of format 7 without its bunny-hop byte (libratbag's issue #1572 says that is what format 6 is; not checked on a G309 yet, so the
  test report marks the profile lines). Nothing is written. Its device info also lists a Bluetooth id, `046d:b03c`, which PeriHub reads
  like the G604's; nobody has tried the G309 over Bluetooth yet.
- **Lights through `0x8071`** (the G903 HERO, the PRO 2 LIGHTSPEED): 👁 a mouse with `0x8071` and no `0x8070` gets
  its lighting zones read and shown (where each one is, the effects it offers, and what the profile's two LED blocks
  hold), and they are never changed: the sources disagree on which LED block of a profile drives which zone, and
  PeriHub sends `0x8071` reads only. A save leaves the profile's lighting as it is.
- **The Logi Bolt receiver** (`046d:c548`) and **the Unifying receivers** (`046d:c52b`, `c532`)
  are recognized. Every device paired with them that answers, mouse or keyboard, gets a page of
  its own under **Devices**, built from the HID++ features it reports: what kind of device it is, what
  it can do (battery, DPI, SmartShift wheel, programmable buttons…), its battery and DPI as they
  are now, the DPI and polling rates it accepts, and a test report.
  - 🧪 **DPI**, on a device that has adjustable DPI (HID++ 0x2201) and no onboard profiles (with
    them, the active profile sets the DPI): PeriHub sets it in the device's RAM, never in its
    memory, and only to values the device says it accepts. Such devices forget it when they are
    turned off or fall asleep, so PeriHub sets it again when the device connects or wakes up (it
    checks every 10 seconds; a very short nap can go unnoticed), while PeriHub is running. Before the first change PeriHub asks you to tick
    the **No warranty** box. Tried on an MX Master 3S For Business through a Logi Bolt receiver on Windows
    ([issue #179](https://github.com/hex-dump/perihub/issues/179)): the DPI it showed was right, setting it took
    effect and **Back to the device's own DPI** worked. Whether PeriHub set it again after the mouse slept, and
    whether the mouse keeps it without PeriHub, were not reported yet, so it stays experimental.
  - 🧪 **Wheels and buttons**, on a device with SmartShift (0x2110), the high-resolution wheel (0x2121), the thumb
    wheel (0x2150) or reprogrammable buttons (0x1b04) and no onboard profiles, such as the MX Master 3S: the wheel's
    ratchet (ratchet or free spin, and the SmartShift threshold), high-resolution scrolling and its direction, the
    thumb wheel's direction, and what each button does, among the buttons the device lets it take. As for the DPI,
    in the device's RAM, set again every time it connects, **Back to the device's own wheels and buttons** puts
    back what it had before PeriHub changed it, and the **No warranty** box comes first. The Easy-Switch computer it is on
    (0x1814) is shown, never changed: switching would take it away from this computer. Not tried on a
    real device yet, except that a tester tried some of it on an MX Master 3S For Business through a Logi Bolt receiver ([issue #179](https://github.com/hex-dump/perihub/issues/179)): a software action on the Gesture button (Ctrl-Shift-V) worked, the thumb wheel set to volume instead of sideways scroll worked, and PeriHub put the settings back after the mouse was turned off and on. The thumb wheel set to zoom also worked, **Back to the device's own wheels and buttons** removed the button assignments (the mouse's own behaviour came back), and closing PeriHub handed the controls back to the mouse, with opening it again setting them again. Everything else is still experimental. On the MX Master 3S For Business, the model with a test report, PeriHub can also handle Back,
    Forward, Gesture and the thumb wheel (sideways scroll, zoom or volume) while running; on the other MX models these
    software actions wait for a test report. Rules can be for every app or for given apps: a button with rules for
    given apps only is taken while one of them is in focus, and keeps its own action in the others. Not done: Flow
    (it needs a program on each computer), switching Easy-Switch, diverting the scroll wheel, and writing the MX Keys
    backlight (whether it is kept in the keyboard's memory is not known).
    On a keyboard with version 4 of the backlight feature (0x1982) that answers as documented, such as the **Alto Keys
    K98M** ([issue #583](https://github.com/hex-dump/perihub/issues/583)), the backlight can be turned on and off and its
    level set, behind the **No warranty** box: once, with the keyboard's own delays kept, and put back by the same button.
    See [protocols/logitech-keyboard-state.md](protocols/logitech-keyboard-state.md).
    See [protocols/logitech-mouse-controls.md](protocols/logitech-mouse-controls.md).
  - 👁 Everything else is only read.
  - 👁 **Lighting**, on a device with the HID++ lighting features of the newer keyboards (0x8040
    brightness, 0x8071 effects by zone, 0x8081 per-key colours, 0x4540 layout): the brightness now, who
    drives the lights (the device or a program such as G HUB), the effects each zone offers, how many
    keys have their own colour, the startup and shutdown effects and when the lights dim. The test report
    carries every reply. The first one is a G915 X LS through a `c547` receiver on Windows
    ([issue #30](https://github.com/hex-dump/perihub/issues/30)), see
    [protocols/logitech-keyboard-lighting.md](protocols/logitech-keyboard-lighting.md).
  - 🧪 **Lights driven by PeriHub (experimental)**, on a keyboard that also has 0x8101 profile management:
    an effect per zone, colours per group of keys and the brightness, in host mode as G HUB does with its
    on-board memory mode off. Everything but the brightness stays in the keyboard's RAM; PeriHub dims and
    turns the lights off when the keyboard is idle, and gives them back on request, from the tray, when
    G HUB or Solaar starts and when it quits. Once asked, it takes them again at every start and when
    G HUB or Solaar quit, until you give them back. Tried on a G915 X LS ([issue #30](https://github.com/hex-dump/perihub/issues/30)) and, for a fixed colour, breathing and the brightness, on a G915 X LS TKL ([issue #152](https://github.com/hex-dump/perihub/issues/152)), where the tester later (2026-11-28) tried every combination of effects on the keys and the logo, and the colours per key, without any problem;
    **No warranty** box first.
  - 🧪 **Saving what the keyboard keeps (experimental)**, on the same keyboards: the effect played when it is turned on and
    off, and the times before its lights dim and turn off, are written to its own memory with **Save to the keyboard**
    (0x8071 functions 3 and 7), read back, undone after 15 seconds unless kept; **No warranty** box first. Not while G HUB or
    Solaar runs. Zone effects have no memory to go to on these keyboards. First on a G515 LS TKL
    ([issue #253](https://github.com/hex-dump/perihub/issues/253)); nobody has tried the save yet.
  - **Solaar and logiops** set their own DPI and may undo PeriHub's: the device page says so when
    one of them runs.
  - Logitech devices PeriHub does not know behind a **LIGHTSPEED** receiver get the same page,
    read-only if they have onboard profiles (most gaming mice).
- 👁 **The Nano receiver** (`046d:c52f`), sold with office mice such as the **M325** (wireless id `400a`,
  [issue #428](https://github.com/hex-dump/perihub/issues/428)), is read only. A device paired with it gets the
  same page as behind the receivers above: name, firmware, features and battery, and on an older mouse the sensor
  resolution (0x2200) and the scroll wheel (0x2100). Nothing on it is changed, whatever it lists. The M325 has no
  adjustable DPI (0x2201) and no onboard memory. Read on Windows by the fork of the tester who sent the reports;
  not tried yet with an official build, and not on Linux, where PeriHub's udev rule opens the receiver's HID++
  interface (1).
- 👁 **The other Nano receiver** (`046d:c534`), sold with office mice such as the **M220** (wireless id `4091`,
  which names itself "Wireless Mouse"; [Ubuntu bug 2151217](https://bugs.launchpad.net/ubuntu/+bug/2151217)), is read
  only the same way. Not tried yet. On Linux PeriHub's udev rule leaves it closed: a keyboard paired with it types
  through its HID++ interface.
- **On Linux PeriHub's udev rule does not open the Unifying receivers.** Linux puts them in DJ mode,
  where what is typed on the keyboards paired with them arrives on the same interface as HID++:
  opening it would let any program running as the user read that typing. The mouse page explains
  this and offers an optional rule, `73-perihub-unifying.rules`, which PeriHub installs only if you
  ask, after the warning, and can remove. With Solaar installed its own rule already opens them.
  Windows is not affected.

<!-- generated: table logitech-onboard -->
| Mouse | USB ID | Opened on Linux | Level | Through a receiver |
|---|---|---|---|---|
| G502 HERO | `046d:c08b` | whole mouse | ✅ Supported |  |
| G502 Proteus Core | `046d:c07d` | whole mouse | depends on its memory format |  |
| G502 Proteus Spectrum | `046d:c332` | whole mouse | depends on its memory format |  |
| G502 LIGHTSPEED | `046d:c08d` | whole mouse | depends on its memory format | `407f` |
| G502 X | `046d:c099` | whole mouse | depends on its memory format |  |
| G502 X Wireless | `046d:c098` | whole mouse | ✅ Supported | `409f` |
| G502 X PLUS | `046d:c095` | whole mouse | depends on its memory format | `4099` |
| G Pro | `046d:c085`, `046d:c08c` | whole mouse | depends on its memory format |  |
| G Pro Wireless | `046d:c088` | whole mouse | depends on its memory format | `4079` |
| G Pro X Superlight | `046d:c094` | whole mouse | depends on its memory format | `4093` |
| G102/G103/G203 | `046d:c084`, `046d:c092`, `046d:c09d` | whole mouse | depends on its memory format |  |
| G302 | `046d:c07f` | whole mouse | depends on its memory format |  |
| G303 | `046d:c080` | whole mouse | depends on its memory format |  |
| G303 Shroud Edition | `046d:c097` | whole mouse | depends on its memory format | `409e` |
| G402 | `046d:c07e` | whole mouse | depends on its memory format |  |
| G403 | `046d:c083` | whole mouse | depends on its memory format |  |
| G403 HERO | `046d:c08f` | whole mouse | depends on its memory format |  |
| G403 Wireless | `046d:c082` | whole mouse | depends on its memory format | `405d` |
| G703 | `046d:c087` | whole mouse | depends on its memory format | `4070` |
| G703 HERO | `046d:c090` | whole mouse | depends on its memory format | `4086` |
| G705 | `046d:c096` | whole mouse | depends on its memory format | `409d` |
| G900 | `046d:c081` | whole mouse | depends on its memory format | `4053` |
| G903 | `046d:c086` | whole mouse | depends on its memory format | `4067` |
| G903 HERO | `046d:c091` | whole mouse | depends on its memory format | `4087` |
| MX518 | `046d:c08e` | whole mouse | depends on its memory format |  |
| PRO 2 LIGHTSPEED | `046d:c09a` | whole mouse | depends on its memory format | `40a8` |
| PRO X 2 DEX | `046d:c0a0` | whole mouse | depends on its memory format | `40b8` |
| PRO X 2 | `046d:c09b` | whole mouse | depends on its memory format | `40a9` |
| PRO X2 SUPERSTRIKE | `046d:c0a8` | whole mouse | depends on its memory format | `40bd` |
| PRO X1 SUPERSTRIKE | `046d:c0b7` | whole mouse | depends on its memory format | `40cd` |
| G304 X LIGHTSPEED | `046d:c0a7` | whole mouse | depends on its memory format | `40bc` |
| G309 LIGHTSPEED | wireless only, Bluetooth `046d:b03c` | through a receiver, or its Bluetooth node (whole mouse) | depends on its memory format | `40b1` |
| G305 | wireless only | through a receiver | depends on its memory format | `4074` |
| G603 | wireless only | through a receiver | depends on its memory format | `406c` |
| G604 | wireless only, Bluetooth `046d:b024` | through a receiver, or its Bluetooth node (whole mouse) | depends on its memory format | `4085` |
<!-- end generated -->

**Memory formats known so far.** What other projects found, for mice PeriHub has not seen yet:
the format a mouse reports in PeriHub's test report is what counts.

| Mouse | Profile format | Sector size | Source |
|---|---|---|---|
| G502 HERO | 2 | 256 bytes, 255 on newer firmware | PeriHub ([issue #20](https://github.com/hex-dump/perihub/issues/20)) |
| G502 X Wireless | 3 | 255 bytes | PeriHub ([issue #15](https://github.com/hex-dump/perihub/issues/15)) |
| G900 | 3 | | libratbag ([PR #1676](https://github.com/libratbag/libratbag/pull/1676)) |
| G203 | 4 | | libratbag ([PR #1676](https://github.com/libratbag/libratbag/pull/1676)) |
| G303 Shroud Edition | 3 | 255 bytes | PeriHub ([issue #34](https://github.com/hex-dump/perihub/issues/34)) |
| G903 HERO | 4 | 255 bytes | PeriHub ([issue #22](https://github.com/hex-dump/perihub/issues/22)) |
| G502 X PLUS | 5 | | libratbag ([issue #1344](https://github.com/libratbag/libratbag/issues/1344)) |
| PRO 2 LIGHTSPEED | 7 | 255 bytes | PeriHub ([issue #33](https://github.com/hex-dump/perihub/issues/33)) |
| PRO X 2 DEX | 7 | 255 bytes | PeriHub ([issue #32](https://github.com/hex-dump/perihub/issues/32)) |
| PRO X 2 | 7 | 255 bytes | PeriHub ([issue #207](https://github.com/hex-dump/perihub/issues/207)) |
| PRO X2 SUPERSTRIKE | 8 | 255 bytes | PeriHub ([issue #616](https://github.com/hex-dump/perihub/issues/616)) |
| PRO X1 SUPERSTRIKE | 8 | 255 bytes | PeriHub ([issue #654](https://github.com/hex-dump/perihub/issues/654)) |
| G304 X LIGHTSPEED | 7 | 255 bytes | PeriHub ([issue #353](https://github.com/hex-dump/perihub/issues/353)) |
| G309 LIGHTSPEED | 6 | 255 bytes | PeriHub ([issue #338](https://github.com/hex-dump/perihub/issues/338)) |
| G Pro X Superlight 2 (not recognized yet) | 6, then 7 after a firmware update | | libratbag ([issue #1572](https://github.com/libratbag/libratbag/issues/1572)) |

Own one? Send a [test report](https://github.com/hex-dump/perihub/issues/new?template=01_test_report.yml)
(**Open test form** on the mouse page fills it in).

## Logitech G300

| Device | USB ID | Level |
|---|---|---|
| G300 | `046d:c246` | ✅ Supported |

The G300 has a protocol of its own ([how it works](protocols/logitech-g300.md)). PeriHub shows its
three profiles: light colour, report rate, DPI levels and DPI shift, and what each button does (G4
to G9 as printed on the mouse), with the active profile and DPI level. The format was checked
against a real G300 and Logitech Gaming Software in
[issue #16](https://github.com/hex-dump/perihub/issues/16), and PeriHub 0.6.1 read it correctly on
Windows.

**Edit** on a profile changes it: light colour, report rate, DPI levels, default level and shift,
and the buttons except left and right, with only the values Logitech Gaming Software offers.
PeriHub backs up the three profiles before every save, reads the save back, and asks whether to
keep it: without an answer the backup goes back after 15 seconds. Until 0.6.3 this was an
experimental feature. It was confirmed on a real G300 in
[issue #21](https://github.com/hex-dump/perihub/issues/21), on Windows: the changes took effect,
they were still there after the mouse was unplugged and plugged back in, and a save that was not
kept was undone. No G300 has been tried on Linux yet. Something does not work on yours? Send a
[test report](https://github.com/hex-dump/perihub/issues/new?template=01_test_report.yml).

## Logitech devices on their own connection

👁 Read-only (🧪 experimental for the G815, the G515 LS TKL on its cable, the G915 on its cable and the G915 X, below): Logitech devices with HID++ 2.0 on a connection of their own, without a receiver (a USB cable, or
Bluetooth Low Energy), whose HID++ collections use the newer vendor usage page `ff43`
([how PeriHub finds them](protocols/logitech-usb-hidpp.md)). Owners have sent reports of what PeriHub reads on some of them; no change has been tried yet.
Each gets the page of a device PeriHub knows by its features: its name, firmware, the features it
lists, its battery if it has one, its backlight and the computers it can switch between (Easy-Switch) if it
reports them, and the lighting it reports (zones and effects, brightness, who drives the lights). Nothing is changed, not even in RAM (but for the G815, the G515 LS TKL on its cable, the G915 on its cable and the G915 X): the DPI and **Drive the lights** are not
offered, and the connection refuses anything but reads. The test report has every answer as it came.

- **PRO K/DA** keyboard ([issue #40](https://github.com/hex-dump/perihub/issues/40)): it was read this way until it got a page of its own, below ([Logitech PRO K/DA](#logitech-pro-kda)).
- **G815** keyboard ([issue #212](https://github.com/hex-dump/perihub/issues/212)): 🧪 experimental, on its USB cable
  (`046d:c33f`). It is read like the others; then, as on a G915 behind its receiver, PeriHub can drive its lights in
  host mode (an effect per zone, the logo and the keys, colours per key, brightness, dimming when idle) and use its
  G, M and MR keys to run software macros, all in the keyboard's RAM, behind the **No warranty** box, with the keys
  and the lights given back when PeriHub stops. Its onboard profiles are read, never written. The commands come from
  g810-led's notes of the G815 and the features of the G915. The full-size drawing includes the extra controls
  for reference. The owner's report from Windows reads all of this; no change has been tried yet. That G815 refuses
  the startup and shutdown effects and answers 0 for both light timers, so PeriHub does not offer to save them. On Linux the owner's report confirms that HID++ shares interface 1 with typing, as on the
  PRO K/DA. PeriHub reads only the descriptors from sysfs and leaves the node closed. Windows exposes separate
  paths for the collections. See [the interface reports](protocols/logitech-usb-hidpp.md) and
  [lighting protocol](protocols/logitech-keyboard-lighting.md).
- **G515 LS TKL** keyboard on its cable (`046d:c355`): 🧪 experimental, as the G815: the same keyboard already has its
  lights driven behind its LIGHTSPEED receiver ([issue #253](https://github.com/hex-dump/perihub/issues/253)), by the
  features it lists, and gets the same on its cable, behind the **No warranty** box. No report from its cable yet: kept
  closed on Linux until a descriptor shows what interface 1 carries.
- **G515 LS TKL** keyboard over Bluetooth (`046d:b390`, [issue #496](https://github.com/hex-dump/perihub/issues/496),
  [issue #504](https://github.com/hex-dump/perihub/issues/504)): 🧪 experimental, on Windows only, RAM-only lighting. Its
  HID++ collection (`ff43/0202`, 20-byte report `11` only) has a path of its own on Windows; on Linux one device node also
  holds the typing, so it is left closed. The clean test report in #504 shows the same lighting features, zone, effects and
  95 keys as behind the LIGHTSPEED receiver (#253), and lists `b390`, `40b4` and `c355` as its own ids (whereas #253 listed
  `b389` instead of `b390`). PeriHub drives its lights in RAM behind the **No warranty** box, and gives them back when it
  stops; the startup/shutdown effects and light timers are not saved over Bluetooth. No change has been tried over
  Bluetooth yet ([protocols/logitech-usb-hidpp.md](protocols/logitech-usb-hidpp.md),
  [protocols/logitech-keyboard-lighting.md](protocols/logitech-keyboard-lighting.md)).
- **G515 TKL** keyboard on its cable (`046d:c358`, [issue #574](https://github.com/hex-dump/perihub/issues/574),
  [issue #575](https://github.com/hex-dump/perihub/issues/575)): 🧪 experimental. A clean Windows report confirmed its
  name, firmware and brightness, and its `0x8040`, `0x8071` and `0x8081` replies (1 zone, 6 effects, 95 keys, no G keys)
  match the G515 LS TKL behind its receiver (#253). PeriHub drives its lights in host mode and offers saving the
  startup/shutdown effects and light timers behind the **No warranty** box. With PeriHub 0.20.0 on Windows 10 (#575),
  effects, per-key colours, brightness and saved startup/shutdown effects worked. With the host-mode timer fix
  (`test/logitech-8071-timers-575@876a4fd`), saving `0.5` min and `0.5` min dimmed after ~30 s and turned off with a
  fade-out via `0x8071` function 8 30 s later; however, the `0x8071` function 7 timers did not survive unplug/replug
  even in device mode with PeriHub closed, and setting both timers to `0.5` min in device mode turned the lights off
  directly after ~30 s without dimming. In the
  Windows collection list, interface 2 carries only HID++ (`ff00/0001`, `ff00/0002`), with no typing (no Linux
  descriptor report yet). See [protocols/logitech-usb-hidpp.md](protocols/logitech-usb-hidpp.md) and
  [protocols/logitech-keyboard-lighting.md](protocols/logitech-keyboard-lighting.md).
- **G915** keyboard on its cable (`046d:c33e`, [PR #609](https://github.com/hex-dump/perihub/pull/609)): 🧪 experimental.
  Linux report descriptors confirm that interface 2 carries only HID++ (`ff00/0001`, `ff00/0002`) with no typing
  collection, so PeriHub opens it on Linux too. It reads the same features as over LIGHTSPEED (`0x8010` G keys, `0x8020`
  M keys, `0x8030` MR, `0x8040`, `0x8071` v0, `0x8081` v2 and `0x8100`) and drives its lights in host mode (RAM) behind
  the **No warranty** box. Reads, G/M/MR key diversion and host-mode lighting protocol replies were verified on Linux;
  not yet tried on Windows hardware. See [protocols/logitech-usb-hidpp.md](protocols/logitech-usb-hidpp.md) and
  [protocols/logitech-keyboard-lighting.md](protocols/logitech-keyboard-lighting.md).
- **G915 X** keyboard on its cable (`046d:c359`, [issue #377](https://github.com/hex-dump/perihub/issues/377),
  [issue #476](https://github.com/hex-dump/perihub/issues/476)): 🧪 experimental. An owner's report from Windows confirmed
  its name, firmware and brightness, and its lighting answers are those of the G915 X LS, so PeriHub can drive its lights
  the same way (an effect per zone, colours per key, brightness, dimming when idle), behind the **No warranty** box. No
  change has been tried on one yet. It lists no G key feature, so its G keys run no software macros. Interface 2 carries only
  HID++, so it is opened on Linux too.
- **G512, G512 RGB, G610 Orion, G810 Orion Spectrum, the first G910 id, and the G915 TKL on its cable**:
  👁 read-only, from the lists of OpenRGB and g810-led (ids only, facts; see
  [protocols/logitech-usb-hidpp.md](protocols/logitech-usb-hidpp.md)). Nobody has sent a report for one yet; they are
  kept closed on Linux until a descriptor shows what their HID++ interface carries.
- **MX Keys Mini** keyboard ([issue #181](https://github.com/hex-dump/perihub/issues/181)): over Bluetooth, which gives
  the id `046d:b369` (not a USB one), on Windows only. Its HID++ collection (`ff43/0202`) has a path of its own there,
  next to the keyboard and consumer-key collections, which PeriHub never opens. On Linux one device node holds the
  three, so it is left closed. PeriHub reads its name, firmware, features, battery, layout, backlight and
  Easy-Switch hosts; changing the backlight, switching the computer and assigning the Fn keys are not offered until a
  test report shows what the keyboard answers ([docs/protocols/logitech-keyboard-state.md](protocols/logitech-keyboard-state.md)).
- **Signature M650 L** mouse (`Logi_M650_L`, [issue #360](https://github.com/hex-dump/perihub/issues/360)): 👁 read-only
  over Bluetooth (`046d:b02a`). Its HID++ collection (`ff43/0202`, 20-byte report `11`) has a path of its own on
  Windows, next to the mouse collection (`0001/0002`); on Linux one hidraw node holds both, with no keyboard typing,
  so the udev rule opens it (`KERNELS=="0005:046D:B02A.*"`). PeriHub reads its name, firmware, features, battery and
  DPI range without changing anything until a test report shows what it answers.
- **Unlisted Logitech HID++ 2.0 mice and keyboards (dynamic discovery, 👁 read-only):** any other Logitech (`046d:*`)
  mouse or keyboard on USB (with a `ff00/0001`, `ff00/0002` or `ff43` HID++ collection) or Bluetooth Low Energy
  (`ff43/0202`) is discovered automatically and read with read-only HID++ 2.0 commands only, without needing its USB or
  Bluetooth id in the table below. Standard Logitech mice and keyboards without a HID++ collection, headsets, webcams
  and unknown receivers are ignored. On Linux, PeriHub checks the sysfs report descriptor without opening the device and
  never opens a node that shares keyboard or keypad typing or whose descriptor cannot be read. Test reports include the
  real product id, connection, collections, descriptors and HID++ features.

<!-- generated: table logitech-direct -->
| Device | USB ID | Opened on Linux | Level |
|---|---|---|---|
| PRO X RAPID | `046d:c35b` | interface 2 | 👁 Read-only |
| G316 X 75 | `046d:c36a` | interface 2 | 👁 Read-only |
| MX Keys Mini | `046d:b369` | — | 👁 Read-only |
| G815 | `046d:c33f` | — | 🧪 Experimental |
| G515 LS TKL | `046d:c355`, `046d:b390` | — | 🧪 Experimental |
| G515 TKL | `046d:c358` | interface 2 | 🧪 Experimental |
| G915 X | `046d:c359` | interface 2 | 🧪 Experimental |
| G512 | `046d:c342` | — | 👁 Read-only |
| G512 RGB | `046d:c33c` | — | 👁 Read-only |
| G610 Orion | `046d:c333`, `046d:c338` | — | 👁 Read-only |
| G810 Orion Spectrum | `046d:c331`, `046d:c337` | — | 👁 Read-only |
| G910 Orion Spark | `046d:c32b` | — | 👁 Read-only |
| G915 | `046d:c33e` | interface 2 | 🧪 Experimental |
| G915 TKL | `046d:c343` | — | 👁 Read-only |
| Signature M650 L | Bluetooth `046d:b02a` | its Bluetooth node (whole mouse) | 👁 Read-only |
<!-- end generated -->

## Corsair

<!-- generated: count corsair-mouse -->26<!-- end generated --> mice and <!-- generated: count corsair-keyboard -->24<!-- end generated --> keyboards of Corsair's newer generation, on their USB cable, and
the wireless ones also through their receiver (Slipstream `1ba6`, `1bdc`, `2b00`, and the older
HARPOON, DARK CORE RGB PRO and IRONCLAW receivers; not yet the Slipstream V2). The SCIMITAR ELITE WIRELESS SE is supported (issue #239); the other newer models remain experimental.

- PeriHub reads the firmware, polling rate and DPI.
- **Experimental DPI and polling rate on mice**: behind the No warranty box, backed up, verified by
  read-back and undone after 15 seconds unless kept, and refused while iCUE, OpenRGB, ckb-next or
  OpenLinkHub runs. DPI is written in the mouse's current mode (never switching to software mode),
  refusing mice with separate X and Y DPI so axes are never overwritten. Where OpenLinkHub and
  ckb-next disagree on the DPI property (`KATAR PRO` `1b93`, `M55 RGB PRO` `1b70`, `HARPOON RGB
  WIRELESS` `1b5e`), DPI stays read-only until real hardware reports confirm which property they
  use. Polling rate (`0x01`) is USB-cable only (never behind a wireless receiver, and left
  read-only on the M75 AIR WIRELESS), capped at 1000 Hz except on the four wired 8000 Hz AXON
  models (M65 RGB ULTRA, M75, SABRE RGB PRO, SABRE PRO CS). The SABRE V2 PRO family uses a
  non-Bragi protocol and stays read-only for DPI and polling rate. Not tried on real hardware with
  PeriHub yet.
- **Experimental lighting**, for the session only: one colour on every LED or key, at your own risk.
  The device goes back to its own settings when you turn it off, when PeriHub quits and as soon as
  anything fails. Nothing is written to its memory.
- **K70 MAX** (`1b1c:1bc0`): the experimental lighting uses the resource and data format this keyboard has
  (it refused the one the other models use, issues #449 and #450). Not tried on a real one with PeriHub yet.
- **K70 PRO TKL** (`1b1c:2b14`): the same, for the same reason (issue #508). PeriHub lights the keys and the iCUE
  button, and leaves the game mode button dark: the longer data that lights it hung a keyboard in another project's test.
  In the first test on a real unit (Linux, `test/k70-pro-tkl-508@4843e33`), the colour change and restore worked and the
  game mode knob stayed dark, **but the volume knob and the two buttons beside it did not respond while software lighting
  was active**; in a follow-up comment (2026-12-26), the tester confirmed that normal typing continued to work and the
  lighting stayed on for more than a minute after confirmation, and it stays experimental because of the volume knob and
  the two buttons beside it.
- **K60 RGB PRO TKL** (`1b1c:1bc7`, and the white one `1bed`): 👁 read-only, from the lists of OpenRGB and ckb-next. Its
  lighting stays closed until a tester confirms a keyboard of this generation.
- With more than one device on the same receiver, PeriHub shows the first one only, for now.
- Through a receiver PeriHub also reads the battery level.
- **KATAR PRO WIRELESS** (receiver `1b1c:1b94`): through its own receiver (it has no USB data
  cable); reads firmware, polling rate, DPI and battery, offers experimental DPI changes, and leaves
  polling rate and lighting off until someone tests it.

**Mice:**
<!-- generated: names corsair-mouse -->
KATAR PRO, KATAR PRO XT, M55 RGB PRO, M65 RGB ULTRA, M75, SABRE RGB PRO, SABRE PRO CS,
IRONCLAW RGB WIRELESS, IRONCLAW WIRELESS SE, DARK CORE RGB PRO, DARK CORE RGB PRO SE,
HARPOON RGB WIRELESS, HARPOON V2, M65 RGB ULTRA WIRELESS, M75 WIRELESS, M75 AIR WIRELESS,
NIGHTSABRE WIRELESS, SCIMITAR RGB ELITE WIRELESS, SCIMITAR ELITE WIRELESS SE,
SABRE RGB PRO WIRELESS, DARKSTAR RGB WIRELESS, SABRE V2 PRO, SABRE V2 PRO MG, SABRE V2 PRO CF,
SCIMITAR RGB ELITE, M55.
<!-- end generated -->

**Keyboards:**
<!-- generated: names corsair-keyboard -->
K55 PRO RGB, K55 RGB PRO XT, K55 CORE RGB, K55 CORE TKL RGB, K57 RGB WIRELESS, K60 RGB PRO,
K60 RGB PRO LP, K60 RGB PRO TKL, K65 PLUS WIRELESS, K65 PRO MINI, K65 RGB MINI, K70 CORE RGB,
K70 CORE TKL, K70 CORE TKL WIRELESS, K70 MAX, K70 PRO, K70 PRO MINI WIRELESS, K70 PRO TKL,
K70 RGB TKL, K70 RGB TKL CS, K95 RGB PLATINUM XT, K100 RGB, K100 AIR WIRELESS, MAKR 75.
<!-- end generated -->

USB IDs, packet sizes and LED counts are in [protocols/corsair-bragi.md](protocols/corsair-bragi.md).
Older Corsair devices (K95 RGB PLATINUM, K70 LUX RGB, M65 RGB ELITE and others) speak an older protocol and are not
recognized, except the K55 RGB, the K70 RGB MK.2, the SCIMITAR RGB and the HARPOON RGB below.

### Corsair K55 RGB (older protocol)

🧪 Experimental: nobody has tried PeriHub on one yet ([issue #255](https://github.com/hex-dump/perihub/issues/255)).
The K55 RGB (`1b1c:1b3d`) speaks Corsair's older protocol, described in
[protocols/corsair-legacy.md](protocols/corsair-legacy.md) from facts in
[ckb-next](https://github.com/ckb-next/ckb-next) and [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB)
(GPL: no code was copied).

- PeriHub reads the identification: firmware, bootloader and polling interval, and keeps the page read-only, with the
  reason, if it does not describe a K55 RGB.
- **The lighting, one setting at a time, never stored**: a colour for each of its three zones (left, middle, right) or
  for the whole keyboard, and who controls the lighting (PeriHub, or the keyboard itself). The keyboard cannot report
  its lighting, so PeriHub cannot show it, check a change or undo one: the page says so. Nothing is stored in the
  keyboard (it has no hardware profile): to go back to its own lighting choose "The keyboard itself", or unplug it.
- **Left out**: the G keys and macros, key remapping, the Windows-lock light, brightness and the polling rate. The
  sources give no command for them that works from the control interface, and the G keys send their events on the
  interface that also carries typing, which PeriHub does not open. They wait for a capture of iCUE by a tester
  ([how](captures.md)); the reasons are in the protocol page.
- PeriHub opens only interface 1 (usage page `ffc2`), which holds nothing that is typed; the udev rule lists it.

<!-- generated: table k55-rgb -->
| Keyboard | USB ID | Opened on Linux |
|---|---|---|
| K55 RGB | `1b1c:1b3d` | interface 1 |
<!-- end generated -->

### Corsair K70 RGB MK.2 and K95 RGB (older protocol)

- **K70 RGB MK.2 (`1b1c:1b49`)**, ✅ Supported (read-only): confirmed on real hardware ([issue #599](https://github.com/hex-dump/perihub/issues/599), requested in [issue #491](https://github.com/hex-dump/perihub/issues/491)).
- **K95 RGB (`1b1c:1b11`)**, 👁 Read-only: identification read verified on Linux (`bcdDevice 0x0308`, PeriHub 0.21.0, [issue #645](https://github.com/hex-dump/perihub/issues/645)): answered via feature report with firmware `3.08`, bootloader `0.11`, `1000 Hz`, layout `1` (ISO) and little-endian product ID bytes `11 1b`; stays read-only (no write command is confirmed on this protocol, the report's `answers` and `checks` were empty, and the generic 100% drawing does not yet show its 18 G-keys, M1-M3/MR, media, brightness or Windows-lock keys). Distinct from the K95 non-RGB (`1b08`), K95 PLATINUM (`1b2d`) and K95 PLATINUM XT (`1b89`).

Both speak the same older protocol as the K55 RGB, described in
[protocols/corsair-legacy.md](protocols/corsair-legacy.md) from facts in
[ckb-next](https://github.com/ckb-next/ckb-next) and [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB)
(GPL: no code was copied) and from the HID descriptors of the requests.

- PeriHub reads the identification: firmware, bootloader, polling rate and physical layout. That is the only command it
  sends. Just after the keyboard is plugged in it may not answer for some seconds: the page says so and fills in by itself.
- **Left out**: the lighting (per key), the polling rate, the profiles stored in the keyboard, key remapping and macros.
  Nobody has confirmed a write command on a keyboard of this protocol yet, and the sources give no way to read any of
  them back; the reasons are in the protocol page.
- PeriHub opens only interface 1 (usage page `ffc2`), which holds nothing that is typed. For the K95 RGB, the Linux
  udev rule matches only `bcdDevice 0x0308` (firmware `3.08`, verified in #645): earlier firmware revisions (`1.30` and
  `2.05`) put a keyboard collection or an unverified 112-byte descriptor on interface 1 and stay closed on Linux.

<!-- generated: table k70-rgb-mk2 -->
| Keyboard | USB ID | Opened on Linux | Level |
|---|---|---|---|
| K95 RGB | `1b1c:1b11` | interface 1 | 👁 Read-only |
| K70 RGB MK.2 | `1b1c:1b49` | interface 1 | ✅ Supported |
<!-- end generated -->

### Corsair SCIMITAR RGB, HARPOON RGB and SCIMITAR PRO RGB (older protocol)

- **SCIMITAR RGB (`1b1c:1b1e`)**, ✅ Supported: onboard DPI write/read-back, restoration and timed undo confirmed on Windows ([issue #320](https://github.com/hex-dump/perihub/issues/320)). Reconnect persistence and lighting writes were not covered by this test.
- **HARPOON RGB (`1b1c:1b3c`)**, 👁 Read-only: added from the HID descriptor in [issue #412](https://github.com/hex-dump/perihub/issues/412) and facts in [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) and [ckb-next](https://github.com/ckb-next/ckb-next) (GPL: no code was copied). Because no USB capture of iCUE exists for it yet, PeriHub sends only `0e` read commands and never writes DPI or lighting settings.
- **SCIMITAR PRO RGB (`1b1c:1b3e`)**, 👁 Read-only (identification only): added from the HID descriptors and truncated USBPcap capture in [issue #601](https://github.com/hex-dump/perihub/issues/601) and facts in [ckb-next](https://github.com/ckb-next/ckb-next) and [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL: no code was copied). Because interface 0 carries a keyboard collection (`0001/0006`, report `10`), PeriHub opens only interface 1 (usage page `ffc2`), reads only `0e 01` (feature report first, falling back to an output report on interface 1) for firmware, bootloader and polling rate, and never sends DPI reads or `07` writes.

These mice speak the same older protocol as the K55 RGB, with their own requests, described in
[protocols/corsair-legacy-mouse.md](protocols/corsair-legacy-mouse.md) from USB recordings of iCUE (complete for SCIMITAR RGB, truncated after `0e 17 04` for SCIMITAR PRO RGB),
the HID descriptors of #412 and #601, and facts in [ckb-next](https://github.com/ckb-next/ckb-next) and
[OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL: no code was copied).

- **SCIMITAR RGB and HARPOON RGB**: PeriHub reads the identification (firmware, bootloader, polling interval), the six DPI settings of the mouse's own
  profile (X and Y, the colour of the DPI light, which are on) and the stage in use, and keeps the page read-only,
  with the reason, if any of it does not look as documented.
- **SCIMITAR PRO RGB**: PeriHub reads only the identification (`0e 01`: firmware, bootloader, polling interval).
- **SCIMITAR RGB only: the DPI of stages 1 to 5** can be changed with a read-back and the 15-second undo. The mouse keeps them in its own profile. The polling rate is shown, not changed.
- **SCIMITAR RGB only: the lighting, one setting at a time, never stored**: a colour for each of its five zones (numbered as iCUE sends
  them; which light is which is not documented) or for the whole mouse, and who controls the lighting (PeriHub, or the
  mouse itself). The mouse cannot report its lighting, so PeriHub cannot show it, check a change or undo one.
- **Left out**: the choice of the stage in use and of the stages that are on, the DPI setting 0 (the sniper button's, by
  Corsair's usual use), the lift-off distance, button remapping, the polling rate and the hardware lighting
  colours (and all writes on the HARPOON RGB and SCIMITAR PRO RGB until complete iCUE captures are available). The sources give no change for them
  that a recording confirms; the reasons are in the protocol page.
- **SCIMITAR RGB and HARPOON RGB**: PeriHub asks on interface 1 (usage page `ffc2`) and listens on interface 0 (report `0e`), where this firmware
  answers. That interface carries the mouse's movements and clicks, never what is typed; on Linux the udev rule opens
  the whole mouse.
- **SCIMITAR PRO RGB**: interface 0 carries a keyboard collection (`0001/0006`, report `10`), so PeriHub opens only interface 1 on Linux and Windows.

<!-- generated: table scimitar-rgb -->
| Mouse | USB ID | Opened on Linux | Level |
|---|---|---|---|
| SCIMITAR RGB | `1b1c:1b1e` | whole mouse | ✅ Supported |
| HARPOON RGB | `1b1c:1b3c` | whole mouse | ✅ Supported |
| SCIMITAR PRO RGB | `1b1c:1b3e` | interface 1 | 👁 Read-only |
<!-- end generated -->

Own one? Send a [test report](https://github.com/hex-dump/perihub/issues/new?template=01_test_report.yml)
(**Open test form** on the device page fills it in).

## ASUS

🧪 Experimental: <!-- generated: count asus -->33<!-- end generated --> ASUS ROG and TUF mice, on their USB cable and through their own wireless
receiver. The first tried with PeriHub on real hardware is the TUF Gaming Mini WL Mouse Miku (`0b05:1c57`, Linux, issue #509: reading and LED colour saving worked; it stays experimental until a full clean report confirms it). Their protocol comes from
[libratbag](https://github.com/libratbag/libratbag) (MIT), and is described in
[protocols/asus-rog.md](protocols/asus-rog.md). The mice libratbag does not have come from OpenRGB's list, with
the figures of G-Helper (facts only, see the same page).

- PeriHub reads the active profile, firmware, DPI levels, polling rate, button response, angle
  snapping, lighting, battery (on wireless models except Strix Carry) and what each button does.
- **Apply** changes the DPI levels, polling rate, button response, angle snapping and lighting of
  the active profile without saving them to the mouse's memory, under a warning. **Save to
  memory** also stores them, after the No warranty box the first time. Every change is backed up
  first, read back after, and undone after 15 seconds unless you keep it.
- Not offered yet: switching profiles, button bindings.
- The ROG Omni receiver (`0b05:1ace`) and the Strix Impact III Wireless, which uses it, are left
  out: that receiver is shared with other devices and may carry a keyboard's typing.
- On Linux the udev rule opens, where a source says which, only the interface of the configuration
  collection; elsewhere the whole mouse, as for the Logitech mice.

<!-- generated: table asus -->
| Mouse | USB ID | Opened on Linux | Notes |
|---|---|---|---|
| ROG GX860 Buzzard | `0b05:1816` | whole mouse | no lighting |
| ROG Chakram Core | `0b05:1958` | interface 0 | — |
| ROG Chakram | `0b05:18e3`, `0b05:18e5` | interface 0 | — |
| ROG Chakram X | `0b05:1a18`, `0b05:1a1a` | interface 0 | DPI shown, not changed (per-level colour); LED brightness kept as it is |
| ROG Gladius II | `0b05:1845` | interface 2 | — |
| ROG Gladius II Origin | `0b05:1877` | interface 2 | — |
| ROG Gladius II Origin PNK LTD | `0b05:18cd` | interface 2 | — |
| ROG Harpe Wireless | `0b05:1a92` | whole mouse | — |
| ROG Gladius III Wireless AimPoint | `0b05:1a70`, `0b05:1a72` | interface 0 | DPI shown, not changed (per-level colour); LED brightness kept as it is |
| ROG Harpe Ace Mini | `0b05:1b63` | interface 0 | no lighting; DPI shown, not changed (per-level colour) |
| ROG Keris | `0b05:195c` | interface 0 | — |
| ROG Keris Wireless AimPoint | `0b05:1a66`, `0b05:1a68` | interface 0 | — |
| ROG Keris Wireless | `0b05:195e`, `0b05:1960` | interface 0 | — |
| ROG Pugio | `0b05:1846` | interface 2 | — |
| ROG Spatha X | `0b05:1979`, `0b05:1977` | interface 0 | — |
| ROG Strix Carry | `0b05:18b4` | whole mouse | no lighting |
| ROG Strix Impact II | `0b05:18e1` | interface 0 | — |
| ROG Strix Impact II Wireless | `0b05:1947`, `0b05:1949` | interface 0 | — |
| ROG Strix Impact III | `0b05:1a88` | interface 0 | — |
| ROG Strix Impact | `0b05:1847` | interface 2 | — |
| ROG Gladius II Origin COD | `0b05:18b1` | interface 2 | — |
| ROG Strix Impact II Electro Punk | `0b05:1956` | interface 0 | DPI shown, not changed (the sources disagree) |
| ROG Strix Impact II Moonlight White | `0b05:19d2` | interface 0 | DPI shown, not changed (the sources disagree) |
| ROG Gladius II Core | `0b05:18dd` | interface 0 | read-only (the sources disagree on its settings) |
| ROG Gladius III | `0b05:197b` | interface 0 | LED brightness kept as it is |
| ROG Gladius III Wireless | `0b05:197d`, `0b05:197f` | interface 0 | LED brightness kept as it is |
| ROG Gladius II Wireless | `0b05:18a0` | interface 2 | DPI shown, not changed (the sources disagree) |
| ROG Pugio II | `0b05:1906`, `0b05:1908` | interface 0 | DPI shown, not changed (the sources disagree) |
| TUF Gaming M3 | `0b05:1910` | interface 1 | DPI shown, not changed (the sources disagree) |
| TUF Gaming M5 | `0b05:1898` | interface 2 | DPI shown, not changed (the sources disagree) |
| TUF Gaming M3 Gen II | `0b05:1a9b` | interface 2 | — |
| TUF Gaming M4 Air | `0b05:1a03` | whole mouse | no lighting |
| TUF Gaming Mini WL Mouse Miku | `0b05:1c56`, `0b05:1c57` | interface 0 | — |
<!-- end generated -->

## SteelSeries mice

🧪 Experimental: <!-- generated: count steelseries-mice:experimental -->31<!-- end generated --> SteelSeries mice (Rival, Sensei, Aerox, Prime, Kana, Kinzu), on their cable and
through their own 2.4 GHz receiver. ✅ The Rival 700 / Rival 710 is supported: a user's report found and read it without errors (cable, Windows, issue #97); nobody has reported a DPI or polling rate change on it yet. One Rival 5 (cable, Windows, issue #71) was tried: its name, finding it again after unplugging, DPI, polling rate, lighting, and changes taking effect and still there after unplugging all worked; nothing else has been tried, so they stay experimental. Their commands come from
[rivalcfg](https://github.com/flozz/rivalcfg) (WTFPL), described in
[protocols/steelseries-mice.md](protocols/steelseries-mice.md); PeriHub sends the same bytes as
rivalcfg's own tests expect (616 reports compared).

- These mice **cannot report their settings**: PeriHub shows the firmware and, on wireless mice,
  the battery, and for each setting what it last sent.
- **Send** changes one setting (DPI presets, polling rate, colours, lighting effects, brightness,
  timers…) until the mouse is unplugged or turned off, under a warning that is always on screen.
  PeriHub **never saves to their memory** until someone has tested it: it could not back up or
  undo a save. Unplugging the mouse brings back the settings saved in it.
- Not offered yet: button mapping, colour gradients, reactive colours, separate X and Y DPI.

<!-- generated: table steelseries-mice -->
| Mouse | USB ID | Opened on Linux | Level | Settings PeriHub sends |
|---|---|---|---|---|
| Aerox 3 | `1038:1836` | interface 3 | 🧪 Experimental | 8 |
| Aerox 3 Wireless | `1038:183a`, `1038:187a` | interface 3 | 🧪 Experimental | 8, battery |
| Aerox 5 | `1038:1850` | interface 3 | 🧪 Experimental | 8 |
| Aerox 5 Wireless | `1038:1854`, `1038:185e`, `1038:1862` | interface 3 | 🧪 Experimental | 8, battery |
| Aerox 9 Wireless | `1038:185a`, `1038:1876` | interface 3 | 🧪 Experimental | 8, battery |
| Kana v2 | `1038:137a` | interface 0 | 🧪 Experimental | 5 |
| Kinzu v2 | `1038:1366`, `1038:1378` | interface 0 | 🧪 Experimental | 3 |
| Prime | `1038:182e`, `1038:182a`, `1038:1856` | interface 0 | 🧪 Experimental | 4 |
| Prime Mini | `1038:184d` | interface 3 | 🧪 Experimental | 4 |
| Prime+ | `1038:182c` | interface 0 | 🧪 Experimental | 4 |
| Prime Wireless | `1038:1842`, `1038:184a` | interface 3 | 🧪 Experimental | 6, battery |
| Rival 100 / Rival 105 | `1038:1702`, `1038:170a`, `1038:170b`, `1038:170c`, `1038:1814` | interface 0 | 🧪 Experimental | 6 |
| Rival 110 / Rival 106 | `1038:1729`, `1038:1816` | interface 0 | 🧪 Experimental | 6 |
| Rival 3 | `1038:1824`, `1038:184c` | interface 3 | 🧪 Experimental | 7 |
| Rival 300 / Rival | `1038:1384`, `1038:1392`, `1038:1710`, `1038:1712`, `1038:171c`, `1038:1394`, `1038:171a`, `1038:1716`, `1038:1714`, `1038:1718` | interface 0 | 🧪 Experimental | 7 |
| Rival 300S | `1038:1810` | interface 0 | 🧪 Experimental | 6 |
| Rival 310 | `1038:1720`, `1038:171e`, `1038:1736` | interface 0 | 🧪 Experimental | 3 |
| Rival 3 Gen 2 | `1038:1870` | interface 3 | 🧪 Experimental | 7 |
| Rival 3 Wireless | `1038:1830` | interface 3 | 🧪 Experimental | 2, battery |
| Rival 3 Wireless Gen 2 | `1038:1872` | interface 3 | ✅ Supported | 1, battery |
| Rival 5 | `1038:183c`, `1038:183e` | interface 0 | 🧪 Experimental | 14 |
| Rival 500 | `1038:170e` | interface 0 | 🧪 Experimental | 3 |
| Rival 600 | `1038:1724`, `1038:172e` | interface 0 | 🧪 Experimental | 3 |
| Rival 650 Wireless | `1038:172b`, `1038:1726` | interface 0 | 🧪 Experimental | 5, battery |
| Rival 700 / Rival 710 | `1038:1700`, `1038:1730` | interface 0 | ✅ Supported | 3 |
| Rival 95 / Rival 100 PC Bang | `1038:1706`, `1038:1707`, `1038:1704`, `1038:1708` | interface 0 | 🧪 Experimental | 4 |
| Sensei 310 | `1038:1722` | interface 0 | 🧪 Experimental | 3 |
| Sensei [RAW] | `1038:1369`, `1038:1362`, `1038:136d`, `1038:136f`, `1038:1380`, `1038:1390` | interface 0 | 🧪 Experimental | 5 |
| Sensei TEN | `1038:1832`, `1038:1834` | interface 0 | 🧪 Experimental | 2 |
| Aerox 3 Wireless (through its receiver) | `1038:1838`, `1038:1878` | interface 3 | 🧪 Experimental | 8, battery |
| Aerox 5 Wireless (through its receiver) | `1038:1852`, `1038:185c`, `1038:1860` | interface 3 | 🧪 Experimental | 8, battery |
| Aerox 9 Wireless (through its receiver) | `1038:1858`, `1038:1874` | interface 3 | 🧪 Experimental | 8, battery |
| Prime Wireless (through its receiver) | `1038:1840`, `1038:1848` | interface 3 | 🧪 Experimental | 6, battery |
<!-- end generated -->

## SteelSeries Apex Pro, Apex 7, Apex 7 TKL, Apex 5 and Apex 9 TKL

The Apex Pro (`1038:1610`) is ✅ supported since 0.9.9, confirmed on Windows in [issue #111](https://github.com/hex-dump/perihub/issues/111);
the Apex 7, Apex 7 TKL, Apex 5 and Apex 9 TKL (`1038:1634`, [issue #376](https://github.com/hex-dump/perihub/issues/376)) stay 🧪 experimental. On Windows the Apex 7 TKL returned firmware 4.16.6
for both controllers but did not answer the brightness query ([issue #364](https://github.com/hex-dump/perihub/issues/364)). The protocol is described in [protocols/steelseries-apex.md](protocols/steelseries-apex.md) from
facts found in [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL-2.0-or-later; no code was copied) and, for the OLED display of the first-generation models,
[apex-tux](https://github.com/not-jan/apex-tux) (Unlicense). All five keyboards use the vendor collection of USB
interface 1 (usage page `ffc0`), the only interface PeriHub opens: the others carry what is typed.

- PeriHub reads the keyboard's firmware (and, on the first-generation models, the LED controller's firmware) and the **brightness**. An answer that does not look as documented
  leaves the keyboard read-only, with the reason.
- **Brightness** (tens of percent) can be changed as an experimental feature (when brightness read-back succeeded), with a backup, a read-back and the 15-second undo.
  Nothing is saved to the keyboard.
- **Colours**: one colour for the whole keyboard, or one for each group of keys (letters, number row, F1 to F12, navigation keys and
  arrows, number pad, modifiers, the other keys), sent as one frame of the 112 keys OpenRGB lists (`3a` in 642 bytes on the first-generation models; `40` in 512 bytes on the Apex 9 TKL, preceded by `4b` on firmware `1.19.7` and newer), and **back to the keyboard's own
  lighting** (`3b`, or `41` on Apex 9 TKL firmware `1.19.7` and newer). The keyboard cannot report what it shows, so these are sent one at a time under a warning, cannot be read back or
  undone, and last until the keyboard is told to go back or is unplugged.
- **The display** (OLED, first-generation models only; the Apex 9 TKL has no display): clear it, light every pixel, or a test pattern.
- Left out, waiting for a recording of SteelSeries GG made by a tester (docs/captures.md): per-key actuation points (OmniPoint / OptiPoint),
  key remapping, macros, onboard profiles and the lighting effects of the keyboard's own profiles, which no public source documents,
  and a picture of your own on the display.
- The Apex Pro TKL (`1614`), the Apex Pro 3 (`1640`), the Apex 9 Mini and the 2023 and Gen 3 models are not added: OpenRGB gives them
  other commands, or commands that depend on the firmware (see the protocol page).

<!-- generated: table steelseries-apex -->
| Keyboard | USB ID | Opened on Linux | Level |
|---|---|---|---|
| Apex Pro | `1038:1610` | interface 1 | ✅ Supported |
| Apex 7 | `1038:1612` | interface 1 | 🧪 Experimental |
| Apex 7 TKL | `1038:1618` | interface 1 | 🧪 Experimental |
| Apex 5 | `1038:161c` | interface 1 | 🧪 Experimental |
| Apex 9 TKL | `1038:1634` | interface 1 | 🧪 Experimental |
<!-- end generated -->

## Razer mice

<!-- generated: count razer -->103<!-- end generated --> Razer mice, on their USB cable (the Viper V3 Pro and Pro SE, the DeathAdder V3 Pro and the DeathAdder V3 HyperSpeed also behind their own wireless dongle). <!-- generated: count razer:supported -->8<!-- end generated --> model entries are supported; the others remain experimental. Their protocol
is described in [protocols/razer-mice.md](protocols/razer-mice.md), from facts found in
[OpenRazer](https://github.com/openrazer/openrazer) (GPL-2.0): no code was copied.

- PeriHub reads the firmware, DPI and polling rate, and on 47 of them the brightness of each light
  (logo, scroll wheel, sides, backlight).
- **Save to memory** changes the DPI, polling rate and brightness, after the No warranty box the
  first time. These mice store every change by themselves, the way OpenRazer sends it, so there is
  no change that lasts only until they are unplugged: PeriHub saves the settings first, reads them
  back, and puts them back after 15 seconds unless you keep the change.
- **One colour, not saved** (<!-- generated: count colour -->38<!-- end generated --> mice): **Send** shows one colour on every column of the mouse's custom
  frame, sent the way OpenRazer sends it, without saving it to the mouse's memory. Which lights the frame
  covers has not been checked: on some mice OpenRazer gives it fewer columns than they have lights. The lighting effect of
  these mice cannot be read back, so PeriHub cannot show it, check the colour or put the effect from
  before back, and the warning stays on screen. Nobody has checked yet how long the colour lasts or
  what comes back after the mouse is unplugged. PeriHub never stores a lighting effect on them.
- Other wireless receivers and docks are left out, since some can be shared with a keyboard. Use
  a listed connection. Not offered yet: DPI stages, lighting effects and buttons; battery is shown where reported.

<!-- generated: table razer -->
| Mouse | USB ID | Opened on Linux | Level | What PeriHub changes |
|---|---|---|---|---|
| Orochi 2011 | `1532:0013` | interface 0 | 🧪 Experimental | polling rate shown |
| Naga | `1532:0015` | interface 0 | 🧪 Experimental | polling rate |
| Naga Epic | `1532:001f` | interface 0 | 🧪 Experimental | polling rate; brightness of scroll wheel; battery shown |
| Abyssus 1800 | `1532:0020` | interface 0 | 🧪 Experimental | polling rate |
| Mamba 2012 (Wired) | `1532:0024` | interface 0 | 🧪 Experimental | DPI up to 6400, polling rate; brightness of scroll wheel; battery shown |
| Mamba 2012 (Wireless) | `1532:0025` | interface 0 | 🧪 Experimental | DPI up to 6400, polling rate; brightness of scroll wheel; battery shown |
| Naga 2012 | `1532:002e` | interface 0 | 🧪 Experimental | polling rate |
| Imperator 2012 | `1532:002f` | interface 0 | 🧪 Experimental | DPI up to 6400, polling rate |
| Ouroboros | `1532:0032` | interface 0 | 🧪 Experimental | DPI up to 8200, polling rate; brightness of scroll wheel; battery shown |
| Taipan | `1532:0034` | interface 0 | 🧪 Experimental | DPI up to 8200, polling rate |
| Naga Hex (Red) | `1532:0036` | interface 0 | 🧪 Experimental | polling rate |
| DeathAdder 2013 | `1532:0037` | interface 0 | 🧪 Experimental | polling rate |
| DeathAdder 1800 | `1532:0038` | interface 0 | 🧪 Experimental | polling rate |
| Orochi 2013 | `1532:0039` | interface 0 | 🧪 Experimental | DPI up to 6400, polling rate |
| Naga Epic Chroma (Wired) | `1532:003e` | interface 0 | 🧪 Experimental | DPI up to 8200, polling rate; brightness of scroll wheel and backlight; battery shown |
| Naga Epic Chroma (Wireless) | `1532:003f` | interface 0 | 🧪 Experimental | DPI up to 8200, polling rate; brightness of scroll wheel and backlight; battery shown |
| Naga 2014 | `1532:0040` | interface 0 | 🧪 Experimental | DPI up to 8200, polling rate |
| Naga Hex | `1532:0041` | interface 0 | 🧪 Experimental | polling rate |
| Abyssus | `1532:0042` | interface 0 | 🧪 Experimental | polling rate |
| DeathAdder Chroma | `1532:0043` | interface 0 | ✅ Supported | DPI up to 10000, polling rate; brightness of logo and scroll wheel |
| Mamba Chroma (Wired) | `1532:0044` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate shown; battery shown |
| Mamba Chroma (Wireless) | `1532:0045` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate shown; battery shown |
| Mamba Tournament Edition | `1532:0046` | interface 0 | 🧪 Experimental | DPI up to 16000; brightness of backlight |
| Orochi (Wired) | `1532:0048` | interface 0 | 🧪 Experimental | DPI up to 8200, polling rate; brightness of scroll wheel |
| Diamondback Chroma | `1532:004c` | interface 0 | 🧪 Experimental | DPI up to 16000; brightness of backlight |
| DeathAdder 2000 | `1532:004f` | interface 0 | 🧪 Experimental | DPI up to 2000, polling rate; brightness of logo and scroll wheel |
| Naga Hex V2 | `1532:0050` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate; brightness of logo, scroll wheel and backlight |
| Naga Chroma | `1532:0053` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate; brightness of logo, scroll wheel and backlight; one colour, not saved |
| DeathAdder 3500 | `1532:0054` | interface 0 | 🧪 Experimental | DPI up to 3500, polling rate; brightness of logo and scroll wheel |
| Lancehead (Wired) | `1532:0059` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate; brightness of logo, scroll wheel, left side and right side; one colour, not saved; battery shown |
| Lancehead (Wireless) | `1532:005a` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate; brightness of logo, scroll wheel, left side and right side; one colour, not saved; battery shown |
| Abyssus V2 | `1532:005b` | interface 0 | 🧪 Experimental | DPI up to 5000, polling rate; brightness of logo and scroll wheel |
| DeathAdder Elite | `1532:005c` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate; brightness of logo and scroll wheel; one colour, not saved |
| Abyssus 2000 | `1532:005e` | interface 0 | 🧪 Experimental | DPI up to 2000, polling rate |
| Lancehead Tournament Edition | `1532:0060` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate; brightness of logo, scroll wheel, left side and right side; one colour, not saved |
| Basilisk | `1532:0064` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate; brightness of logo and scroll wheel; one colour, not saved |
| Basilisk Essential | `1532:0065` | interface 0 | 🧪 Experimental | DPI up to 6400, polling rate; brightness of logo; one colour, not saved |
| Naga Trinity | `1532:0067` | interface 0 | ✅ Supported | DPI up to 16000, polling rate |
| Abyssus Elite (D.Va Edition) | `1532:006a` | interface 0 | 🧪 Experimental | DPI up to 7200, polling rate; brightness of logo |
| Abyssus Essential | `1532:006b` | interface 0 | 🧪 Experimental | DPI up to 7200, polling rate; brightness of logo |
| Mamba Elite | `1532:006c` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate; brightness of logo, scroll wheel, left side and right side; one colour, not saved |
| DeathAdder Essential | `1532:006e` | interface 0 | 🧪 Experimental | DPI up to 6400, polling rate; brightness of logo and scroll wheel |
| Lancehead Wireless (Wireless) | `1532:006f` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate; brightness of logo, scroll wheel, left side and right side; one colour, not saved; battery shown |
| Lancehead Wireless (Wired) | `1532:0070` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate; brightness of logo, scroll wheel, left side and right side; one colour, not saved; battery shown |
| DeathAdder Essential (White Edition) | `1532:0071` | interface 0 | 🧪 Experimental | DPI up to 6400, polling rate; brightness of logo and scroll wheel |
| Mamba Wireless (Wireless) | `1532:0072` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate; brightness of logo and scroll wheel; one colour, not saved; battery shown |
| Mamba Wireless (Wired) | `1532:0073` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate; brightness of logo and scroll wheel; one colour, not saved; battery shown |
| Viper | `1532:0078` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate; brightness of logo; one colour, not saved |
| Viper Ultimate (Wired) | `1532:007a` | interface 0 | 🧪 Experimental | DPI up to 20000, polling rate; brightness of logo; one colour, not saved; battery shown |
| Viper Ultimate (Wireless) | `1532:007b` | interface 0 | 🧪 Experimental | DPI up to 20000, polling rate; brightness of logo; one colour, not saved; battery shown |
| DeathAdder V2 Pro (Wired) | `1532:007c` | interface 0 | 🧪 Experimental | DPI up to 20000, polling rate; brightness of logo; one colour, not saved; battery shown |
| DeathAdder V2 Pro (Wireless) | `1532:007d` | interface 0 | 🧪 Experimental | DPI up to 20000, polling rate; brightness of logo; one colour, not saved; battery shown |
| Pro Click (Wired) | `1532:0080` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate; battery shown |
| Basilisk X HyperSpeed | `1532:0083` | interface 0 | 🧪 Experimental | DPI up to 16000, polling rate |
| DeathAdder V2 | `1532:0084` | interface 0 | ✅ Supported | DPI up to 20000, polling rate; brightness of logo and scroll wheel; one colour, not saved |
| Basilisk V2 | `1532:0085` | interface 0 | 🧪 Experimental | DPI up to 20000, polling rate; brightness of logo and scroll wheel; one colour, not saved |
| Basilisk Ultimate | `1532:0086` | interface 0 | 🧪 Experimental | DPI up to 20000, polling rate shown; brightness of logo, scroll wheel, left side and right side; one colour, not saved; battery shown |
| Basilisk Ultimate (Wireless) | `1532:0088` | interface 0 | 🧪 Experimental | DPI up to 20000, polling rate shown; brightness of logo, scroll wheel, left side and right side; one colour, not saved; battery shown |
| Viper Mini | `1532:008a` | interface 0 | 🧪 Experimental | DPI up to 8500, polling rate; brightness of logo; one colour, not saved |
| DeathAdder V2 Mini | `1532:008c` | interface 0 | 🧪 Experimental | DPI up to 8500, polling rate; brightness of logo; one colour, not saved |
| Naga Left Handed Edition 2020 | `1532:008d` | interface 0 | 🧪 Experimental | DPI up to 20000, polling rate; brightness of logo, scroll wheel and right side; one colour, not saved |
| Naga Pro (Wired) | `1532:008f` | interface 0 | 🧪 Experimental | DPI up to 20000, polling rate; brightness of logo and scroll wheel; one colour, not saved; battery shown |
| Naga Pro (Wireless) | `1532:0090` | interface 0 | 🧪 Experimental | DPI up to 20000, polling rate; brightness of logo and scroll wheel; one colour, not saved; battery shown |
| Viper 8KHz | `1532:0091` | interface 0 | 🧪 Experimental | DPI up to 20000, polling rate; brightness of logo |
| Naga X | `1532:0096` | interface 3 | 🧪 Experimental | DPI up to 18000, polling rate; brightness of scroll wheel and left side; one colour, not saved |
| DeathAdder Essential (2021) | `1532:0098` | interface 0 | ✅ Supported | DPI up to 6400, polling rate; brightness of logo |
| Basilisk V3 | `1532:0099` | interface 3 | ✅ Supported | DPI up to 26000, polling rate; brightness of logo and scroll wheel; one colour, not saved |
| DeathAdder V2 X HyperSpeed | `1532:009c` | interface 0 | 🧪 Experimental | DPI up to 14000, polling rate |
| Viper Mini SE (Wired) | `1532:009e` | interface 0 | 🧪 Experimental | DPI up to 30000, polling rate; battery shown |
| DeathAdder V2 Lite | `1532:00a1` | interface 0 | 🧪 Experimental | DPI up to 8500, polling rate; brightness of logo; one colour, not saved |
| Cobra | `1532:00a3` | interface 0 | 🧪 Experimental | DPI up to 8500, polling rate; brightness of logo |
| Viper V2 Pro (Wired) | `1532:00a5` | interface 0 | 🧪 Experimental | DPI up to 30000, polling rate; battery shown |
| Viper V2 Pro (Wireless) | `1532:00a6` | interface 0 | 🧪 Experimental | DPI up to 30000, polling rate; battery shown |
| Naga V2 Pro (Wired) | `1532:00a7` | interface 0 | 🧪 Experimental | DPI up to 30000, polling rate; brightness of logo; one colour, not saved; battery shown |
| Naga V2 Pro (Wireless) | `1532:00a8` | interface 0 | 🧪 Experimental | DPI up to 30000, polling rate; brightness of logo; one colour, not saved; battery shown |
| Basilisk V3 Pro (Wired) | `1532:00aa` | interface 0 | 🧪 Experimental | DPI up to 30000, polling rate; brightness of logo and scroll wheel; one colour, not saved; battery shown |
| Basilisk V3 Pro (Wireless) | `1532:00ab` | interface 0 | 🧪 Experimental | DPI up to 30000, polling rate; brightness of logo and scroll wheel; one colour, not saved; battery shown |
| Cobra Pro (Wired) | `1532:00af` | interface 0 | 🧪 Experimental | DPI up to 30000, polling rate; brightness of logo and scroll wheel; battery shown |
| Cobra Pro (Wireless) | `1532:00b0` | interface 0 | 🧪 Experimental | DPI up to 30000, polling rate; brightness of logo and scroll wheel; battery shown |
| DeathAdder V3 | `1532:00b2` | interface 0 | 🧪 Experimental | DPI up to 30000, polling rate |
| DeathAdder V3 Pro (Wired) | `1532:00b6` | interface 0 | ✅ Supported | DPI up to 35000, polling rate; battery shown |
| DeathAdder V3 Pro (Wireless) | `1532:00b7` | interface 0 | ✅ Supported | DPI up to 35000, polling rate; battery shown |
| Viper V3 HyperSpeed | `1532:00b8` | interface 0 | 🧪 Experimental | DPI up to 30000, polling rate |
| Basilisk V3 X HyperSpeed | `1532:00b9` | interface 0 | 🧪 Experimental | DPI up to 18000, polling rate; brightness of scroll wheel |
| DeathAdder V4 Pro (Wired) | `1532:00be` | interface 0 | 🧪 Experimental | DPI up to 45000, polling rate; battery shown |
| DeathAdder V4 Pro (Wireless) | `1532:00bf` | interface 0 | 🧪 Experimental | DPI up to 45000, polling rate; battery shown |
| Viper V3 Pro (Wired) | `1532:00c0` | interface 0 | 🧪 Experimental | DPI up to 35000, polling rate; battery shown |
| Viper V3 Pro (Wireless) | `1532:00c1` | interface 0 | 🧪 Experimental | DPI up to 35000, polling rate; what the dongle light shows; battery shown |
| DeathAdder V3 Pro (Wired) | `1532:00c2` | interface 0 | 🧪 Experimental | DPI up to 35000, polling rate; battery shown |
| DeathAdder V3 Pro (Wireless) | `1532:00c3` | interface 0 | 🧪 Experimental | DPI up to 35000, polling rate; battery shown |
| DeathAdder V3 HyperSpeed (Wired) | `1532:00c4` | interface 0 | 🧪 Experimental | DPI up to 26000, polling rate; battery shown |
| DeathAdder V3 HyperSpeed (Wireless) | `1532:00c5` | interface 0 | 🧪 Experimental | DPI up to 26000, polling rate; battery shown |
| Pro Click V2 Vertical Edition (Wired) | `1532:00c7` | interface 0 | 🧪 Experimental | DPI up to 30000, polling rate; battery shown |
| Pro Click V2 Vertical Edition (Wireless) | `1532:00c8` | interface 0 | 🧪 Experimental | DPI up to 30000, polling rate; battery shown |
| Basilisk V3 35K | `1532:00cb` | interface 3 | ✅ Supported | DPI up to 35000, polling rate; brightness of logo and scroll wheel; one colour, not saved |
| Basilisk V3 Pro 35K (Wired) | `1532:00cc` | interface 0 | 🧪 Experimental | DPI up to 35000, polling rate; brightness of logo and scroll wheel; one colour, not saved; battery shown |
| Basilisk V3 Pro 35K (Wireless) | `1532:00cd` | interface 0 | 🧪 Experimental | DPI up to 35000, polling rate; brightness of logo and scroll wheel; one colour, not saved; battery shown |
| Pro Click V2 (Wired) | `1532:00d0` | interface 0 | 🧪 Experimental | DPI up to 30000, polling rate; battery shown |
| Pro Click V2 (Wireless) | `1532:00d1` | interface 0 | 🧪 Experimental | DPI up to 30000, polling rate; battery shown |
| Basilisk Mobile (Wired) | `1532:00d3` | interface 0 | 🧪 Experimental | DPI up to 18000, polling rate |
| Basilisk V3 Pro 35K Phantom Green Edition (Wired) | `1532:00d6` | interface 0 | 🧪 Experimental | DPI up to 35000, polling rate; brightness of scroll wheel; one colour, not saved; battery shown |
| Basilisk V3 Pro 35K Phantom Green Edition (Wireless) | `1532:00d7` | interface 0 | 🧪 Experimental | DPI up to 35000, polling rate; brightness of scroll wheel; one colour, not saved; battery shown |
| Cobra HyperSpeed | `1532:00da` | interface 0 | 🧪 Experimental | DPI up to 26000, polling rate; brightness of logo; battery shown |
| Viper V3 Pro SE (Wired) | `1532:00de` | interface 0 | 🧪 Experimental | DPI up to 35000, polling rate; battery shown |
| Viper V3 Pro SE (Wireless) | `1532:00df` | interface 0 | 🧪 Experimental | DPI up to 35000, polling rate; battery shown |
<!-- end generated -->

## Razer keyboards

🧪 Experimental: <!-- generated: count razer-keyboard:experimental -->43<!-- end generated --> Razer keyboards: the BlackWidow V4 Mini HyperSpeed (the one a user asked for), and, from OpenRazer's facts alone, the BlackWidow V3 and V4 families, the Huntsman, the Ornata V3 and the Cynosa V2, and the BlackWidow 2019 and Elite, the Cynosa Chroma, the DeathStalker V2 family and the Ornata Chroma and V2, each on its cable and, where it has one, through its HyperSpeed receiver.
👁 Read-only: the other <!-- generated: count razer-keyboard:read-only -->25<!-- end generated --> Razer keyboards. Only one keyboard of the list has been read with PeriHub: a BlackWidow V4 X on its cable (Windows, [issues #169](https://github.com/hex-dump/perihub/issues/169) and [#170](https://github.com/hex-dump/perihub/issues/170)), whose firmware (v1.3), backlight brightness, game mode and layout came out as the tester saw them; nothing was changed on it, and nobody has tried to change any of the others. The protocol is the one of the Razer
mice, from facts found in [OpenRazer](https://github.com/openrazer/openrazer) (GPL-2.0), described in
[protocols/razer-keyboards.md](protocols/razer-keyboards.md): no code was copied. The list below is written from
OpenRazer's tables by `tools/openrazer_facts.py`; Razer laptops and keypads (Tartarus, Orbweaver, Nostromo) are left out.

- PeriHub reads the firmware and the layout, and where OpenRazer reads them on that keyboard, the backlight
  brightness, the game mode, and on the wireless ones the battery and whether it is charging.
- **The experimental keyboards** (the BlackWidow V4 Mini HyperSpeed is the one a user asked for in [issue #24](https://github.com/hex-dump/perihub/issues/24); the others follow OpenRazer's facts for each model, see
  [protocols/razer-keyboards.md](protocols/razer-keyboards.md)): **Save to memory** changes the backlight brightness, the game mode and the macro light, after the No warranty box the
  first time. OpenRazer sends them with "variable storage", so PeriHub treats every change as one that stays: it saves
  the settings first, reads them back, and puts them back after 15 seconds unless you keep the change.
  **Lighting effects**: **Send** puts one of the keyboard's own effects (off, static, breathing, spectrum, wave,
  reactive, starlight, with their colours, directions and speeds) into its memory, the way OpenRazer does. The keyboard
  cannot report which effect it shows, so PeriHub cannot check it: it remembers what it sent itself, and **Put back**
  sends the effect before the last one again. The effect the keyboard had before the first change (set by Razer
  Synapse) cannot be read, so PeriHub cannot put it back; the page says so first, and suggests noting it in Synapse.
  **One colour, not saved**: **Send** draws one colour on every key of the keyboard's custom frame (5 rows of 14
  columns on the V4 Mini, the matrix OpenRazer gives each other keyboard), the way OpenRazer draws its custom frames, without saving it to the keyboard's memory. The frame cannot
  be read back, so PeriHub cannot show it, check the colour or put back what was there, and the warning stays on
  screen. Nobody has checked yet how long the colour lasts, or what comes back after the keyboard is turned off or
  unplugged.
- Wireless keyboards are recognized on their cable and through their own HyperSpeed receiver, where OpenRazer gives
  that receiver to the keyboard alone.
- Each keyboard gets what OpenRazer sends to it, nothing more: the effects it has (some have no starlight, reactive or
  wave), its transaction ids, the macro light only where OpenRazer gives it one (and its effect only where OpenRazer
  sends one, saved or not), the brightness only where OpenRazer can read it back, and the Huntsman V2's game mode
  unsaved, as OpenRazer keeps it. The Huntsman V3 Pro 8KHz and V3 HE stay read-only: OpenRazer picks their storage
  while it runs, so no fixed command is known for them.
- Left out: **the ripple effect** (OpenRazer draws it from the key presses it reads, and PeriHub never reads what is
  typed), colours for single keys, macros, key remapping, the Hypershift layer and profiles.
- **On Linux only the BlackWidow V4 Mini HyperSpeed for now; the other keyboards are changed on Windows.** On most Razer keyboards the interface OpenRazer sends
  to also carries what is typed, and the udev rule would let any program read it, so the rule opens only interface 3
  of the V4 Mini, which a tester showed holds only the media keys. The others are read on Windows, where the system
  keeps typed keys from programs. On Linux, **Send a report** lists such a keyboard with its interfaces, which is what
  is needed to open it there safely. PeriHub also reads the report descriptor of a keyboard's node first: a node that
  declares typed keys is never opened, whatever rule gave access to it.

<!-- generated: table razer-keyboard -->
| Keyboard | USB ID | Opened on Linux | Level | What PeriHub changes |
|---|---|---|---|---|
| BlackWidow Ultimate 2012 | `1532:010d` | — | 👁 Read-only | — |
| BlackWidow Stealth Edition | `1532:010e` | — | 👁 Read-only | — |
| Anansi | `1532:010f` | — | 👁 Read-only | — |
| DeathStalker/DeathStalker Essential | `1532:0118` | — | 👁 Read-only | — |
| BlackWidow Ultimate 2013 | `1532:011a` | — | 👁 Read-only | — |
| BlackWidow (Classic) | `1532:011b` | — | 👁 Read-only | — |
| BlackWidow Tournament Edition 2014 | `1532:011c` | — | 👁 Read-only | — |
| DeathStalker Expert | `1532:0202` | — | 👁 Read-only | — |
| BlackWidow Chroma | `1532:0203` | — | 👁 Read-only | — |
| DeathStalker Chroma | `1532:0204` | — | 👁 Read-only | — |
| BlackWidow Tournament Edition Chroma | `1532:0209` | — | 👁 Read-only | — |
| BlackWidow Chroma (Overwatch) | `1532:0211` | — | 👁 Read-only | — |
| BlackWidow Ultimate 2016 | `1532:0214` | — | 👁 Read-only | — |
| BlackWidow X Chroma | `1532:0216` | — | 👁 Read-only | — |
| BlackWidow X Ultimate | `1532:0217` | — | 👁 Read-only | — |
| BlackWidow X Tournament Edition Chroma | `1532:021a` | — | 👁 Read-only | — |
| Ornata Chroma | `1532:021e` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Ornata | `1532:021f` | — | 👁 Read-only | — |
| BlackWidow Chroma V2 | `1532:0221` | — | 👁 Read-only | — |
| Huntsman Elite | `1532:0226` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Huntsman | `1532:0227` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| BlackWidow Elite | `1532:0228` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Cynosa Chroma | `1532:022a` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Cynosa Chroma Pro | `1532:022c` | — | 👁 Read-only | — |
| BlackWidow Lite | `1532:0235` | — | 👁 Read-only | — |
| BlackWidow Essential | `1532:0237` | — | 👁 Read-only | — |
| Cynosa Lite | `1532:023f` | — | 👁 Read-only | — |
| BlackWidow 2019 | `1532:0241` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Huntsman Tournament Edition | `1532:0243` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| BlackWidow V3 | `1532:024e` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Huntsman Mini | `1532:0257` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| BlackWidow V3 Mini HyperSpeed (Wired) | `1532:0258` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| BlackWidow V3 Pro Wired | `1532:025a` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| BlackWidow V3 Pro 2.4 Ghz Wireless | `1532:025c` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Ornata V2 | `1532:025d` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Cynosa V2 | `1532:025e` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Huntsman V2 Analog | `1532:0266` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Huntsman Mini JP | `1532:0269` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Huntsman V2 Tenkeyless | `1532:026b` | — | ✅ Supported | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Huntsman V2 | `1532:026c` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| BlackWidow V3 Mini HyperSpeed (Wireless) | `1532:0271` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Huntsman Mini Analog | `1532:0282` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| BlackWidow V4 | `1532:0287` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| BlackWidow V4 Pro | `1532:028d` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Ornata V3 (Alternate) | `1532:028f` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| DeathStalker V2 Pro (Wireless) | `1532:0290` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| DeathStalker V2 Pro (Wired) | `1532:0292` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| BlackWidow V4 X | `1532:0293` | — | ✅ Supported | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Ornata V3 X | `1532:0294` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| DeathStalker V2 | `1532:0295` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| DeathStalker V2 Pro TKL (Wireless) | `1532:0296` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| DeathStalker V2 Pro TKL (Wired) | `1532:0298` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Ornata V3 | `1532:02a1` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Ornata V3 X (Alternate) | `1532:02a2` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Ornata V3 Tenkeyless | `1532:02a3` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| BlackWidow V4 75% | `1532:02a5` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Huntsman V3 Pro | `1532:02a6` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Huntsman V3 Pro TKL | `1532:02a7` | — | 🧪 Experimental | game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Huntsman V3 Pro Mini | `1532:02b0` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| BlackWidow V4 Mini HyperSpeed | `1532:02b9` | interface 3 | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| BlackWidow V4 Mini HyperSpeed (wireless) | `1532:02ba` | interface 3 | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Joro | `1532:02cd` | — | 👁 Read-only | — |
| Huntsman V3 Pro 8KHz | `1532:02cf` | — | 👁 Read-only | — |
| BlackWidow V4 Low-profile Tenkeyless HyperSpeed (Wireless) | `1532:02d2` | — | 🧪 Experimental | backlight brightness, game mode, lighting effects (saved in the keyboard) and one colour, not saved |
| BlackWidow V4 Low-profile Tenkeyless HyperSpeed (Wired) | `1532:02d4` | — | 🧪 Experimental | backlight brightness, game mode, lighting effects (saved in the keyboard) and one colour, not saved |
| BlackWidow V4 Tenkeyless HyperSpeed (Wireless) | `1532:02d5` | — | 🧪 Experimental | backlight brightness, game mode, lighting effects (saved in the keyboard) and one colour, not saved |
| BlackWidow V4 Tenkeyless HyperSpeed (Wired) | `1532:02d7` | — | 🧪 Experimental | backlight brightness, game mode, lighting effects (saved in the keyboard) and one colour, not saved |
| Huntsman V3 HE Magnetic Tenkeyless 8KHz | `1532:02ea` | — | 👁 Read-only | — |
| BlackWidow V3 TK | `1532:0a24` | — | 🧪 Experimental | backlight brightness, game mode, macro light, lighting effects (saved in the keyboard) and one colour, not saved |
| Tartarus V2 | `1532:022b` | interface 2 | ✅ Supported | backlight brightness, game mode, macro light and one colour, not saved |
| Tartarus Pro | `1532:0244` | interface 2 | 🧪 Experimental | backlight brightness and one colour, not saved |
<!-- end generated -->

## Glorious mice

🧪 Experimental: <!-- generated: count glorious -->3<!-- end generated --> Glorious mice with a cable, built on a SinoWealth controller. Nobody has tried PeriHub
on one yet. Their protocol comes from [libratbag](https://github.com/libratbag/libratbag) (MIT), and is
described in [protocols/sinowealth-glorious.md](protocols/sinowealth-glorious.md).

- PeriHub reads the firmware, the DPI of each slot that is on, the slot in use and the polling rate.
- **Save to memory** changes the DPI of those slots and the polling rate, after the No warranty box the
  first time. These mice have no change that lasts only until they are unplugged: every change rewrites
  their settings in memory. PeriHub reads them again just before, changes only those values, reads them
  back after, and puts them back after 15 seconds unless you keep the change. It never writes on top of a
  reading that differs from the one taken when the mouse was connected anywhere but in those values and the
  slot in use.
- **On Windows they are read-only for now**: there the mouse's settings may arrive padded to 520 bytes,
  and then PeriHub cannot tell how long they are, which a write must say.
- PeriHub reads only the firmware of a mouse whose firmware is not the one below, as libratbag does.
- The generic SinoWealth ids libratbag also lists (`258a:0027`, `0029`, `0051`, `1007`) are left out: mice
  of other brands share them, some with another protocol. So are the wireless Model O and
  Model D, which speak another protocol. Not offered yet: lighting, buttons, debounce time.
- On Linux the udev rule opens the whole mouse: no source names the interface of the configuration.

<!-- generated: table glorious -->
| Mouse | USB ID | Opened on Linux | Firmware |
|---|---|---|---|
| Model O/O- | `258a:0036` | whole mouse | `V103` |
| Model D | `258a:0033` | whole mouse | `V102` |
| Model O Eternal | `3794:a000` | whole mouse | `1009` |
<!-- end generated -->

## Logitech G213 Prodigy

✅ Supported, on Windows only for now: a tester sent a clean report with changes that took effect on a real keyboard ([issue #232](https://github.com/hex-dump/perihub/issues/232); first requested in [issue #96](https://github.com/hex-dump/perihub/issues/96)).
It is a keyboard that speaks Logitech's HID++ 2.0 on a vendor collection of its own. Its protocol comes from facts in
[OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) and [g810-led](https://github.com/MatMoul/g810-led) (GPL: no code was copied)
and in [G213Colors](https://github.com/SebiTimeWaster/G213Colors) and [gdevd](https://github.com/R1tschY/gdevd) (MIT), and is
described in [protocols/logitech-g213.md](protocols/logitech-g213.md).

- PeriHub asks the keyboard for its HID++ version and for where it lists its lighting (the colour LED effects, feature `8070`)
  and a few other features, for the test report. If the lighting is not where every source sends it, the page stays read-only,
  and says why.
- **The lighting, one setting at a time, never stored**: one colour for the whole keyboard or for each of its five areas (left,
  middle, right, arrows and home keys, numpad), off, breathing in a colour, a colour cycle and waves in five directions, with the
  time of one cycle and a brightness for the effects that move. The keyboard cannot report its lighting, so PeriHub cannot show
  it, check a change or undo one: the page says so, and the sources say the keyboard forgets what was sent when it is unplugged
  (**to go back to its own lighting, unplug it and plug it in again**). Nothing asks for the No warranty box, because nothing is saved.
- Left out: the **startup effect** (whether the keyboard starts with its colour cycle). The keyboard stores it, no source reads
  it, and the two that send it disagree on the command, so PeriHub could neither check nor undo it. It will come after a test
  report shows which feature the lighting is, and someone has tried the command on a real G213.
- The G213 has no per-key colours, and PeriHub changes nothing else on it.
- Its HID++ collection (usage page `ff43`) is on interface 1 with two keyboard collections. Windows gives each collection a path of
  its own, and PeriHub opens only the vendor one. On Linux they share one node that also carries what is typed, so PeriHub does not
  open the keyboard there, and the udev rule does not list it. It is still listed under **Devices**, as **Not opened (typing)**.

<!-- generated: table g213 -->
| Keyboard | USB ID | Opened on Linux |
|---|---|---|
| G213 Prodigy | `046d:c336` | — |
<!-- end generated -->

## Logitech PRO K/DA

🧪 Experimental, on Windows only for now ([issue #40](https://github.com/hex-dump/perihub/issues/40)): a keyboard with HID++
2.0 on its cable (`046d:c339`, the id g810-led and OpenRGB give the G PRO). What PeriHub sends comes from the keyboard's own
answers in the test reports of issue #40, Logitech's published HID++ specifications (`8070`, `8060`, `4522`, `40a2`), and facts
from [g810-led](https://github.com/MatMoul/g810-led), [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) and
[Solaar](https://github.com/pwr-Solaar/Solaar) (GPL: no code was copied), described in
[protocols/logitech-pro-kda.md](protocols/logitech-pro-kda.md). Its tester tried the changes of a test build: the polling
rate, the Fn inversion, game mode and every effect but starlight worked; starlight and the colours per key were then
changed, and wait for the next test.

- **Read**: the name, firmware and feature table (with the names public sources give), the effect and colour of its two
  lighting zones (keys and logo) as they play and as they are saved, the colours per key, the polling rate, the Fn inversion,
  the startup effect, how many keys game mode can turn off, and the layout code.
- **Changed, experimental**, with a backup, a read-back and the 15-second undo: the effect of each zone (off, fixed colour,
  breathing, colour cycle, waves in the directions the keyboard lists, starlight with the stars' and the sky's colour) with its
  colour and the time of one cycle, the colours per key (sent as very long reports after the keys' effect is stopped for the
  session, shown until another effect is set on the keys), the polling rate and the Fn
  inversion. **Apply** sends the effects for the session; **Save to memory** (No warranty box) also stores the zones' effects
  and reads them back from the keyboard's memory, and is the only way the startup effect is changed, since the keyboard stores
  it at once. The colours per key are never saved: no source has a command for that.
- **Game mode**: the keyboard cannot report which keys game mode turns off, so PeriHub only sends a key to turn off or back
  on, or turns every key back on, under the warning of a setting it cannot check. Logitech's specification reads as the list
  not being kept after an unplug, which nobody has checked yet.
- **Never called**: firmware update (`00c2`), reset (`1802`), the hidden and internal features (`1e00`, `1eb0`, `1801`,
  `1806`), `1bc0` and `1821` (no public source says what they do), demo modes and the factory LED calibration of `8070`.
- The layout code gives the shape and region only for a code a test report has named: 1 is US ANSI (issue #40), and
  `0x37` is Slovenian / Croatian with a two-row Enter and a wide left Shift
  ([issue #393](https://github.com/hex-dump/perihub/issues/393)). Any other code is shown as a number.
- Other keyboards share the id. One that names itself `PRO Gaming Keyboard`
  ([issue #365](https://github.com/hex-dump/perihub/issues/365)) or `PRO League of Legends` (#393) is shown by that name.
- Its HID++ collections (usage page `ff43`) are on interface 1 with two keyboard collections. Windows gives each collection a
  path of its own, and PeriHub opens only the two vendor ones. On Linux they share one node that also carries what is typed,
  so PeriHub does not open the keyboard there, and the udev rule does not list it. It is still listed under **Devices**, as
  **Not opened (typing)**, with a page that says why and a test report with its collections and report descriptors.

- **G910 Orion Spectrum** (`046d:c335`, [issue #374](https://github.com/hex-dump/perihub/issues/374)): 🧪 experimental, on
  Windows only, using the same driver parameterized by `Board` ([protocols/logitech-g910.md](protocols/logitech-g910.md)).
  PeriHub reads its name, firmware, feature table, polling rate, layout code, `0x8070 v3` zones (keys and logo), and
  `0x8080 v0` keys and G keys (never `0x0002` media keys, `0x0010` logo/badge, or `0x0040` indicators, because index `0x0c`
  is `0x00c1` DFU control on this model). It changes zone effects (or fixed colours and non-colour effects if `0x8070`
  cannot read back what plays), per-key colours, polling rate and game mode keys, pausing 2 ms after each write. If
  `0x8070` reads back saved effects, **Save to memory** stores both zones; otherwise it saves only the startup effect if
  readable. The G910 Orion Spark (`046d:c32b`) stays read-only until a report confirms its feature table. No change has
  been tried on a real G910 yet; Linux stays closed because its interface 1 report descriptor
  ([issue #679](https://github.com/hex-dump/perihub/issues/679)) confirms that it carries keyboard typing alongside
  HID++, identical to the PRO K/DA.

<!-- generated: table logitech-pro-kda -->
| Keyboard | USB ID | Opened on Linux |
|---|---|---|
| PRO K/DA | `046d:c339` | — |
| G910 | `046d:c335` | — |
<!-- end generated -->

## Logitech G600

🧪 Experimental: nobody has tried PeriHub on one yet. Its protocol comes from
[libratbag](https://github.com/libratbag/libratbag) (MIT), and is described in
[protocols/logitech-g600.md](protocols/logitech-g600.md). It is not a HID++ mouse.

- PeriHub reads the profile in use: the DPI of each slot that is on, the slot in use, the polling rate,
  the lighting (steady, breathing or colour cycle, colour, duration) and what each of the 20 buttons does.
- **Save to memory** changes the DPI of the slots that are on, the polling rate and the lighting, after the
  No warranty box the first time. Writing a profile stores it: there is no change that lasts only until
  the mouse is unplugged. PeriHub reads the profile again just before, writes nothing if it changed since
  the mouse was connected, writes every other byte back as read, reads it back after, puts back the DPI
  slot that was in use, and puts the profile back after 15 seconds unless you keep the change.
- Not offered yet: buttons, G-Shift, the other two profiles, switching profile.

<!-- generated: table g600 -->
| Mouse | USB ID | Opened on Linux |
|---|---|---|
| G600 | `046d:c24a` | interface 1 |
<!-- end generated -->

## Older Logitech mice: G9, G9x, G500, G500s, G700, G700s

Logitech removed their software, Logitech Gaming Software, from its site on 31 October 2026. They speak HID++ 1.0, an older protocol than the one of the mice above. Their protocol comes from
[libratbag](https://github.com/libratbag/libratbag) (MIT), and is described in
[protocols/logitech-hidpp10.md](protocols/logitech-hidpp10.md). Nobody has tried PeriHub on one yet.

- PeriHub reads the DPI in use, the polling rate, which profile is in use and, from the mouse's memory, what
  that profile stores: its name, its DPI levels, its polling rate, its colour (G9, G9x) and what each button
  does. It shows the stored profile as it is.
- 🧪 **G500s and G700s**: **Apply** changes the DPI in use, from 50 to 8200 in steps of 50. That is a setting in
  the mouse's RAM according to libratbag: it should last until the mouse is unplugged or its own DPI buttons are
  pressed, but nobody has confirmed that yet. PeriHub reads it back and puts it back after 15 seconds unless you keep
  the change.
- 👁 **G9, G9x, G500, G700**: read-only. The sources disagree on how their DPI is coded, or code it in steps of
  23.53 DPI that nobody has checked.
- PeriHub **never writes their memory**: the stored profiles, the buttons and the macros stay as Logitech
  Gaming Software left them. It never switches profile, not even away from the factory one.
- With the cable only: the G700 and G700s through their receiver are not supported.
- Not supported: the **G400s** (`046d:c24c`). The only tool known to configure it sends a raw USB request
  that PeriHub cannot send, and nothing can be read back from it.

<!-- generated: table logitech-hidpp10 -->
| Mouse | USB ID | Opened on Linux | Level |
|---|---|---|---|
| G9 | `046d:c048` | interface 1 | 👁 Read-only |
| G9x | `046d:c066` | interface 1 | 👁 Read-only |
| G9x (Call of Duty MW3 Edition) | `046d:c249` | interface 1 | 👁 Read-only |
| G500 | `046d:c068` | interface 1 | 👁 Read-only |
| G500s | `046d:c24e` | interface 1 | 🧪 Experimental |
| G700 | `046d:c06b` | interface 1 | 👁 Read-only |
| G700s | `046d:c07c` | interface 1 | 🧪 Experimental |
<!-- end generated -->

## Roccat mice

👁 Read-only: nobody has tried PeriHub on one yet. Their protocol comes from
[libratbag](https://github.com/libratbag/libratbag) (MIT), and is described in
[protocols/roccat-kone.md](protocols/roccat-kone.md). PeriHub reads the profile in use, the DPI of each slot that is
on, the slot in use and the polling rate, and changes nothing: the sources disagree on what a write needs. The only
report it sends chooses which profile the next read returns.

<!-- generated: table roccat -->
| Mouse | USB ID | Opened on Linux |
|---|---|---|
| Kone Pure | `1e7d:2dbe`, `1e7d:2dc2` | interface 0 |
| Kone XTD | `1e7d:2e22` | interface 0 |
| Kone EMP | `1e7d:2e24` | interface 0 |
<!-- end generated -->

`1e7d:2dcb`, which libratbag also lists as a Kone Pure, is left out: its interfaces are laid out differently and no
source says where its configuration is.

## Pulsar mice

🧪 Experimental: <!-- generated: count pulsar -->7<!-- end generated --> Pulsar mice on their USB cable, built on a Sonix controller. Nobody has tried PeriHub on one yet.
Their protocol comes from [pulsar-mouse-linux](https://github.com/packerlschupfer/pulsar-mouse-linux) (MIT), a
recent project built from USB captures of Pulsar's own app, and is described in
[protocols/pulsar-sonix.md](protocols/pulsar-sonix.md). That project's author tried the X2A, the X3 and the X3 LHD;
the Xlite Wired and X2 Wired are said to speak the X2A's protocol, and the Xlite v4 was only partly read.

- PeriHub reads the firmware, the profile in use, its DPI stages and the stage in use, and the global settings:
  polling rate, debounce time, angle snapping, ripple control and motion sync.
- **Save to memory** changes those global settings and the DPI of each stage of the profile in use, after the No
  warranty box the first time. These mice store every change by themselves. PeriHub reads them again just before,
  writes nothing if the profile in use changed, writes the stage in use and how many stages there are back as
  read, reads everything back after, and puts it back after 15 seconds unless you keep the change.
- A stage whose X and Y DPI differ is shown and not changed. A mouse that does not answer which profile is in use
  shows its global settings without the DPI stages: PeriHub never guesses a profile.
- Not offered yet: lift-off distance, lighting, buttons, the other profiles, polling rates above 1000 Hz. Never
  sent: switching profile, and the profile reset, which also resets every global setting.
- The CrazyLight mice speak another protocol: see [Pulsar CrazyLight and Lamzu Atlantis](#pulsar-crazylight-and-lamzu-atlantis).
  The wireless dongles, the Feinmann mice, the first X2H (`3554`) and the X2 Wireless (`25a7`) are left out.

<!-- generated: table pulsar -->
| Mouse | USB ID | Opened on Linux |
|---|---|---|
| Xlite Wired | `3710:1401` | interface 3 |
| X2 Wired | `3710:1402` | interface 3 |
| X2H Wired Medium | `3710:1403` | interface 3 |
| X2A Medium Wired | `3710:1404` | interface 3 |
| Xlite v4 | `3710:3401` | interface 3 |
| X3 | `3710:3409` | interface 3 |
| X3 LHD | `3710:3410` | interface 3 |
<!-- end generated -->

Interface 1, which carries the keys a button bound to a key or a macro types, is never opened.

## Pulsar CrazyLight and Lamzu Atlantis

🧪 Experimental: nobody has tried PeriHub on one yet. Three wired mice whose firmware shares one protocol (17-byte
reports, report id 8), from [pulsar-mouse-linux](https://github.com/packerlschupfer/pulsar-mouse-linux), whose author
confirmed reads and writes on both CrazyLight mice, and [lamzu-cfg](https://github.com/LeadSun/lamzu-cfg) (both MIT).
Described in [protocols/nordic-mice.md](protocols/nordic-mice.md).

- PeriHub reads the firmware, the profile in use, its DPI stages and the stage in use, polling rate, lift-off
  distance, debounce time, motion sync, angle snapping and ripple control. Every value is checked against the
  check byte the mouse stores beside it: one that does not add up leaves the mouse read-only.
- **Save to memory** (CrazyLight only) changes those settings and the DPI of each stage, after the No warranty box the
  first time, with backup, read-back and the 15-second undo. Each address PeriHub may write is a command of its own,
  so nothing else can be written. Above 10240 DPI the mouse takes steps of 50, above 25600 steps of 100.
- On the cable the mouse runs at 1000 Hz at most, but a profile may hold a faster rate for the dongle: then the
  polling rate is shown and not changed.
- The **Lamzu Atlantis** is read only: its vendor id is shared by other brands' mice, and only one small project has
  tried writing to it.
- Never sent: the factory reset, profile switches, buttons, macros. The wireless dongles and the Feinmann mice are
  left out.

<!-- generated: table nordic -->
| Mouse | USB ID | Opened on Linux | Level |
|---|---|---|---|
| Pulsar X2 CrazyLight | `3710:3414` | interface 1 | 🧪 Experimental |
| Pulsar X3 LHD CrazyLight | `3710:3527` | interface 1 | 🧪 Experimental |
| Lamzu Atlantis | `3554:f50f` | interface 1 | 👁 Read-only |
<!-- end generated -->

## Cooler Master mice

🧪 Experimental, lighting only: nobody has tried PeriHub on one yet. Their protocol comes from the USB captures of
Cooler Master's own app that users attached to OpenRGB's device requests (facts only, no code), and is described in
[protocols/coolermaster-mm.md](protocols/coolermaster-mm.md).

- PeriHub reads the lighting mode in use and the colour and brightness each mode keeps.
- **Save to memory** changes the colour and brightness of the mode in use, or switches between steady, breathing,
  colour cycle and off, after the No warranty box the first time. Every change goes through the save sequence of
  Cooler Master's app, with backup, read-back and the 15-second undo. A new mode keeps its own colour and brightness:
  change them after switching.
- In stars, indicator, custom or multilayer mode the lighting is shown and not changed.
- Not offered: effect speed, colours per zone, buttons, DPI. The MM531 and MM712 are left out.

<!-- generated: table coolermaster -->
| Mouse | USB ID | Opened on Linux |
|---|---|---|
| MM530 | `2516:0065` | interface 1 |
| MM711 | `2516:0101` | interface 1 |
| MM720 | `2516:0141` | interface 1 |
| MM730 | `2516:0165` | interface 1 |
<!-- end generated -->

Interface 2, which carries the keys a button bound to a key types, is never opened.

## EVGA mice

🧪 Experimental, lighting only: nobody has tried PeriHub on one yet. The protocol comes from facts in OpenRGB's EVGA
drivers (no code copied), described in [protocols/evga-mice.md](protocols/evga-mice.md).

- **X12**: PeriHub reads the mode, colour and brightness of its front, wheel and logo zones. **Save to memory** turns
  a zone off or steady and changes its colour and brightness, after the No warranty box the first time, with backup,
  read-back and the 15-second undo. Whether the mouse keeps a change after it is unplugged is not known yet. A zone in
  one of the other modes of EVGA's software is shown and not changed.
- **X20** on its cable: read only (mode, brightness and colour of each zone). Its writes are not checked by anything
  the mouse answers, so they wait for a tester. Its wireless receiver is left out.
- The **Z15 and Z20 keyboards** are left out: their lighting shares an interface that may carry what is typed.

<!-- generated: table evga -->
| Mouse | USB ID | Opened on Linux | Level |
|---|---|---|---|
| X12 | `3842:2422` | interface 1 | 🧪 Experimental |
| X20 | `3842:2420` | interface 2 | 👁 Read-only |
<!-- end generated -->

## YJX mice

👁 Read-only: nobody has tried PeriHub on one yet. Many wireless mice (MAMBASNAKE M4, Rajin Blaze Claws, K-Snake X11,
EWEADN GS02 Pro…) use a receiver with the id `a8a5:2255` (`a8a4:2255` on the cable), and the same id stands for
mice that wrap their reports in different ways. The protocol is described in [protocols/yjx-mice.md](protocols/yjx-mice.md),
from [claws-mouse-linux](https://github.com/naevui/claws-mouse-linux) and
[EWEADN-GS02-Pro-Control](https://github.com/mimuruu/EWEADN-GS02-Pro-Control) (both MIT) and facts from
[OpenMouse](https://github.com/OpenMouse-Project/mouse-protocol) (AGPL-3.0): no code was copied.

- PeriHub first reads the report descriptor of the configuration collection, which asks the system and sends nothing to
  the mouse, and sends its reads in the format it declares: no report numbers (the format claws-mouse-linux tried on
  a real mouse) or report number `f0` alone (EWEADN-GS02-Pro-Control, [issue #325](https://github.com/hex-dump/perihub/issues/325)
  has a mouse with that descriptor). Any other mouse is left alone and shown read-only, with the descriptor in its test report.
- It reads the model name, the DPI levels and the one in use, the polling rate, the lighting mode and lift-off
  distance (as numbers) and the battery. A mouse that is off or away from its receiver does not answer: PeriHub asks
  again later.
- Left out: changing any setting (a malformed settings write can stop the sensor until the mouse is turned off),
  buttons, lighting and macros.
- On Linux only interface 2, the vendor collection, is opened. The receiver's other interfaces carry the mouse and a
  keyboard.

<!-- generated: table yjx -->
| Mouse | USB ID | Opened on Linux |
|---|---|---|
| mouse (YJX receiver) | `a8a5:2255` | interface 2 |
| mouse (YJX, on its cable) | `a8a4:2255` | interface 2 |
<!-- end generated -->

## Mice behind the SinoWealth receiver 258a:002f

👁 Read-only, **on Windows only for now**: nobody has tried PeriHub on one yet. Wireless mice of several brands come with
this 2.4 GHz receiver ([issue #332](https://github.com/hex-dump/perihub/issues/332)), and its USB id does not say which
mouse is behind it. The protocol is described in [protocols/sinowealth-receiver.md](protocols/sinowealth-receiver.md) from
the USB recordings [OpenMouse](https://github.com/OpenMouse-Project/mouse-protocol) (AGPL-3.0) publishes of two of them,
a Redragon M690 PRO and a Cosmic Byte Kilonova 3335IC: facts only, no code was copied.

- PeriHub asks the mouse for its identifier, which tells the mice apart, whether it is connected to the receiver, and
  its battery (shown only while the mouse is on: otherwise the receiver repeats the last level it knew).
- On a **Redragon M690 PRO** (identifier `2945`) it also reads the DPI levels and the one in use, the polling rate, the
  colour of each level and the lighting effect. A DPI level whose number the recordings do not explain is shown as a number.
- On a **Cosmic Byte Kilonova 3335IC** (identifier `2315`) it also reads the DPI levels and the one in use, and the polling
  rate as the number the mouse stores: nobody measured it.
- On **any other mouse** the settings are not read. The identifier is in the test report: please send it, with a
  recording of the official software if you can ([captures.md](captures.md)).
- An answer that does not look as recorded is not shown, and the page says so.
- Left out: every change, the buttons, macros, and the same mice on their cable (`258a:002e`).
- **Not opened on Linux.** The vendor collections are on interface 1 together with a keyboard collection, and Linux has one
  hidraw node per interface: a udev rule would give any program running as you what a keyboard behind that id types.

<!-- generated: table sinowealth -->
| Mouse | USB ID | Opened on Linux |
|---|---|---|
| wireless mouse 258a 002f | `258a:002f` | — |
<!-- end generated -->
## MCHOSE receiver 3837:100b

👁 Read-only, **on Windows only for now**: nobody has tried PeriHub on one yet. The receiver was asked for in
[issue #175](https://github.com/hex-dump/perihub/issues/175), where it calls itself "MCHOSE A7 V2 Ultra+". The protocol is
described in [protocols/mchose-mice.md](protocols/mchose-mice.md), from recordings of another MCHOSE mouse, the L7 Pro+,
published by [OpenMouse](https://github.com/OpenMouse-Project/mouse-protocol) (AGPL-3.0, facts only): no code was copied.

- PeriHub first asks the receiver for its own USB id. If the answer is not `3837:100b`, it does not speak the recorded
  protocol: the page says "unexpected answer" and nothing else is sent.
- It shows the id of the mouse behind the receiver and the firmware versions of both. A mouse that is off or away from its
  receiver does not answer: PeriHub asks again later.
- The settings (DPI, polling rate, lift-off distance…) and the battery are not shown: the recordings cover another mouse,
  and nothing shows that this one keeps them in the same place. PeriHub reads the settings only to put the answer in the
  test report, which is what can settle it.
- Left out: changing any setting, the profile names, buttons, lighting and macros.
- On Linux it is not opened: its interface 2 also holds what looks like the firmware updater, and a rule would let any
  program running as you reach it.

<!-- generated: table mchose -->
| Mouse | USB ID | Opened on Linux |
|---|---|---|
| mouse (receiver 100b) | `3837:100b` | — |
<!-- end generated -->

## Attack Shark X11

🧪 Experimental, **on Windows only for now**: nobody has tried PeriHub on one yet. Asked for in
[issue #335](https://github.com/hex-dump/perihub/issues/335). The protocol is described in
[protocols/attack-shark-x11.md](protocols/attack-shark-x11.md), from the USB recordings and the tests on real mice of
[attack-shark-x11-driver](https://github.com/HarukaYamamoto0/attack-shark-x11-driver),
[attack-shark-x11-windows](https://github.com/omarbhl/attack-shark-x11-windows) and
[OpenSharkX11](https://github.com/clevim/OpenSharkX11) (all MIT). No code was copied.

- The receiver's USB id is shared with other Attack Shark mice, such as the R1. PeriHub waits until the mouse says by itself
  which model it is, and sends nothing before that: turn the mouse on and move it. Another model is not asked anything, and its
  page shows the number it gave.
- It reads the profile in use, the DPI levels that are on, their colours and the one in use, the polling rate, the lighting (mode,
  colour, brightness, speed), what the light does when the DPI level changes, the debounce time, angle snapping, ripple control,
  the sleep times, the buttons and the battery. Every report is checked before anything of it is shown.
- **Save to memory** changes the DPI (50 to 22000), the colours, the lighting, the debounce time, angle snapping and ripple
  control, after the No warranty box the first time, with backup, read-back and the 15-second undo. The polling rate is changed
  only through the receiver. The mouse stores every change by itself. Above 10000 DPI it takes steps of 100, above 20000 steps
  of 200: PeriHub rounds down.
- To let the mouse sleep, its settings are read again only before and after a change and when the mouse says that its DPI level or
  profile changed. What another program changes in the meantime is not shown until then.
- Shown and not changed: the buttons, the sleep times, the profile, which DPI levels are on. The tests of those projects had
  trouble putting them back, or did not try.
- **Not opened on Linux.** The collection with the settings also has a report that restarts the mouse in its bootloader, even when
  it is only read, and Linux has one hidraw node per interface: a udev rule would let any program running as you do it.

<!-- generated: table attack-shark -->
| Mouse | USB ID | Opened on Linux |
|---|---|---|
| X11 | `1d57:fa60`, `1d57:fa55` | — |
<!-- end generated -->

## Wraith W60

On Windows only for now: W60 remains experimental and W669 is supported (brightness write, restore and timed undo confirmed in [issue #301](https://github.com/hex-dump/perihub/issues/301)). Read on a real W60 (`2e3c:c368`, firmware V3.22.19, [issue #35](https://github.com/hex-dump/perihub/issues/35)) and on a W669 keyboard (`2e3c:c365`, model `YC75WproHEARGB`, firmware V3.22.02, [issue #254](https://github.com/hex-dump/perihub/issues/254)). `2e3c:c365` is the shared USB ID of other keyboards on the same Artery/W669 platform (such as the AULA WIN60 HE and the X68HE of [issue #123](https://github.com/hex-dump/perihub/issues/123)), whose configuration collection matches byte-for-byte. Described in [protocols/wraith-he.md](protocols/wraith-he.md)
from [AulaControl](https://github.com/sgtflixy/AulaControl) (Apache-2.0): no code was copied. PeriHub reads the model,
the firmware version, the firmware date and the key and side lighting, and changes the lighting of both zones: the effect
(14 of AulaControl's list), speed, brightness, both colours, direction and full colour. The W669 brightness was tested; other lighting changes need further confirmation. Changes are read back and undone after 15 seconds unless you keep them. Whether the lighting survives
unplugging is not known (the vendor's page has no save), so it is treated as kept by the keyboard.

- Left out: per-key colours and the Custom effect, actuation and rapid trigger, SOCD, key remapping and the polling rate.
  The documentation that exists for them came from reading the source of the vendor's page, which PeriHub takes no facts
  from: they wait for captures of the keyboard's own software ([captures.md](captures.md)).
- Its configuration collection can also send how far each key is pressed (while the vendor's travel test runs). PeriHub
  never asks for it and skips such reports, but on Linux any program that could open the collection could read it, so
  PeriHub does not open this keyboard there yet: it will take a rule you turn on.

<!-- generated: table wraith -->
| Keyboard | USB ID | Opened on Linux | Level |
|---|---|---|---|
| Wraith W60 | `2e3c:c368` | — | 🧪 Experimental |
| Artery W669 keyboard 2e3c c365 | `2e3c:c365` | — | ✅ Supported |
<!-- end generated -->

## EVision keyboards

✅ Supported on `320f:5000` ([issue #520](https://github.com/hex-dump/perihub/issues/520)) and `320f:5064` ([issue #218](https://github.com/hex-dump/perihub/issues/218)), 🧪 experimental on `320f:505b`, 👁 read-only on the other ids, **on Windows only for now**. A Redragon K580 (`320f:5000`, [issue #117](https://github.com/hex-dump/perihub/issues/117)) was read with PeriHub (and tried with brightness 5 and per-key/key-remap writes); on #520 a clean brightness save test (100 % to 75 %, read-back, restore and undo) passed on `320f:5000`, and on #218 lighting, per-key colours and key remaps were confirmed on a Glorious GMMK TKL (`320f:5064`).
These are keyboards on an EVision controller, which many brands use (the Surmen V400 of
[issue #80](https://github.com/hex-dump/perihub/issues/80) is a `320f:505b`). The protocol is described in
[protocols/evision.md](protocols/evision.md) from facts found in [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB)'s EVision
controllers and in [OpenEVision](https://github.com/iefedev/OpenEVision) (both GPL-2.0), a Windows app that tried it on
a `320f:505b`: no code was copied. The ids are the ones OpenRGB lists, and `320f:511b` and `320f:511c`, a Redragon K708 Pro
on its cable ([issue #456](https://github.com/hex-dump/perihub/issues/456)) and its 2.4 GHz dongle ([issue #429](https://github.com/hex-dump/perihub/issues/429)).
Only `320f:505b`, `320f:5000` and `320f:5064` may be changed; `320f:511b` and `320f:511c` have answered the reads, but
nothing has been written to them. On the K708 Pro, PeriHub uses its own app's mode names and brightness steps of 20 %,
from USB captures ([protocols/redragon-k708.md](protocols/redragon-k708.md)): a mode whose number was not captured is
shown as a number. Through the dongle, with the keyboard on its cable, the page says that the receiver answered and the
keyboard did not.

- PeriHub reads the lighting in use (mode, brightness, speed, direction, random colour, colour) and, on the older layout,
  counts the key table for the test report. On `320f:5041`, `320f:511b` and `320f:511c`, which store three profiles, it reads the profile in use and
  its lighting. A value outside what OpenRGB documents leaves the keyboard read-only, with the reason. PeriHub reads
  the keyboard again every 5 seconds and the page asks for the latest reading every 5 seconds (the keyboard does not
  say when its Fn shortcuts change something), so such a change shows on the page after a few seconds, at most about 10.
- On `320f:505b`, `320f:5000` and `320f:5064` only, **Save to memory** changes, after the **No warranty** box, with the same backup,
  read-back and 15-second undo, everything the sources document:
  - the lighting: mode (Custom per key included; Starlight slow and Surmount on `320f:505b`), brightness, colour,
    speed, direction and random colour (on the GMMK TKL these read 255 after its own shortcuts: that value is
    offered back as "as the keyboard set it");
  - the **colours per key**, LED by LED or all at once, in a grid of rows and columns named with OpenRGB's and
    OpenEVision's maps (not checked on every keyboard: a key may sit elsewhere, and macro keys have no name). Because
    one id is shared by boards with other LED orders, you can **pick the LED map** that matches your keyboard (saved
    per USB id) or **edit it**: light one LED alone, click its key on the drawing, then copy or export the map to send
    it in the issue; see [led-maps.md](led-maps.md);
  - the **key table**: a key, a modifier or a media key can be set to another key, a modifier, a media key, or
    nothing. Each key is named by what it sent the first time PeriHub read the keyboard, which PeriHub keeps. The Fn
    key and the entries no source describes (the K580's macro keys among them) are never changed.

  Every change stays in the keyboard's flash, as the sources say.
- Left out, waiting for captures from a tester (`docs/captures.md`): macros and the macro keys, onboard profiles, the Fn
  layers, the polling rate and Surmount's colour: no source documents them (see
  [protocols/evision.md](protocols/evision.md#left-out-waiting-for-captures)).
- **Not opened on Linux.** The vendor collection is on interface 1 together with a keyboard, a mouse and two more
  collections (on the K708 Pro on its cable it is on interface 2, and what else that interface carries has not been
  looked at), and Linux has one hidraw node per interface: opening it also gives access to what is typed, and a udev
  rule would give that to any program running as you. **Send a report** lists the keyboard with its interfaces. Opening it
  safely would take a rule you turn on yourself, with that warning, which PeriHub does not have yet.

<!-- generated: table evision -->
| Keyboard | USB ID | Opened on Linux | Level |
|---|---|---|---|
| EVision RGB keyboard 320f 505b | `320f:505b` | — | 🧪 Experimental |
| EVision RGB keyboard 320f 5000 | `320f:5000` | — | ✅ Supported |
| EVision RGB keyboard 320f 502a | `320f:502a` | — | 👁 Read-only |
| EVision RGB keyboard 320f 5064 | `320f:5064` | — | ✅ Supported |
| EVision RGB keyboard 320f 5078 | `320f:5078` | — | 👁 Read-only |
| EVision RGB keyboard 320f 5084 | `320f:5084` | — | 👁 Read-only |
| EVision MageGee MK-AXE | `320f:50c4` | — | 👁 Read-only |
| EVision RGB keyboard 320f 5041 | `320f:5041` | — | 👁 Read-only |
| EVision RGB keyboard 320f 5055 | `320f:5055` | — | 👁 Read-only |
| EVision RGB keyboard 320f 50f6 | `320f:50f6` | — | 👁 Read-only |
| EVision RGB keyboard 3299 0012 | `3299:0012` | — | 👁 Read-only |
| Redragon K708 Pro (on its cable) | `320f:511b` | — | 👁 Read-only |
| Redragon K708 Pro (through its receiver) | `320f:511c` | — | 👁 Read-only |
| EVision RGB keyboard 0c45 5004 | `0c45:5004` | — | 👁 Read-only |
| EVision RGB keyboard 0c45 5104 | `0c45:5104` | — | 👁 Read-only |
| EVision RGB keyboard 0c45 5204 | `0c45:5204` | — | 👁 Read-only |
| EVision RGB keyboard 0c45 652f | `0c45:652f` | — | 👁 Read-only |
| EVision RGB keyboard 0c45 7672 | `0c45:7672` | — | 👁 Read-only |
| EVision RGB keyboard 0c45 7698 | `0c45:7698` | — | 👁 Read-only |
| EVision RGB keyboard 0c45 8513 | `0c45:8513` | — | 👁 Read-only |
| EVision RGB keyboard 0c45 8520 | `0c45:8520` | — | 👁 Read-only |
<!-- end generated -->

## SinoWealth keyboards

👁 Read-only, **on Windows only for now**, and nobody has tried them with PeriHub yet. Both ids belong to SinoWealth
controllers that several brands share, so PeriHub names each keyboard by its id:

- `258a:013b` (AJAZZ AK820, T-Dagger Bora Lite, MK Star 61, NK68 and others): described in
  [protocols/sinowealth-keyboards.md](protocols/sinowealth-keyboards.md) from facts that [hideck](https://github.com/darel919/hideck) (MIT) and
  [T-Dagger Lighting Control Panel](https://github.com/OBSTar-debug/T-Dagger-Lighting-Control-Panel) (Unlicense) found on real keyboards: no code was copied. The keyboard of
  [issue #361](https://github.com/hex-dump/perihub/issues/361) gave a report of the same shape. PeriHub reads the lighting (effect number, speed and brightness) every 5 seconds, with no commands sent. Where the NK68 layout differs, both values are shown ("4, or 1 on an NK68").
- `258a:010c` (Kreo Swarm, AULA F75/F99/F87 Pro, LEOBOG Hi75C Pro, Redragon K686 Eisa Pro, the BY Tech Gaming Keyboard of
  [issue #558](https://github.com/hex-dump/perihub/issues/558) and others): described in
  [protocols/sinowealth-keyboard-10c.md](protocols/sinowealth-keyboard-10c.md) from facts in [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL-2.0-or-later, commit `be4e3c0`, no code copied) and the descriptors of issue #558. PeriHub sends only the read-only identification command on feature report `0x06` (520 bytes) and shows the model ID byte in hex plus the matching model name when known. Direct lighting writes have no read-back and are not implemented.

- An answer of any other shape is shown as "unexpected answer", without values. A keyboard with either id that does not declare
  the expected vendor report is asked for nothing.
- Nothing can be changed on either keyboard.
- **Not opened on Linux.** Their vendor reports are on interface 1 together with a keyboard collection, and Linux has one
  hidraw node per interface: a udev rule would let any program running as you read what is typed.

<!-- generated: table sinowealth-keyboard -->
| Keyboard | USB ID | Opened on Linux |
|---|---|---|
| keyboard 258a 013b | `258a:013b` | — |
| keyboard 258a 010c | `258a:010c` | — |
<!-- end generated -->

## Keyboards with QMK firmware (Vial, VIA)

🧪 Experimental: nobody has tried PeriHub on one yet. The protocols come from facts found in the QMK
and Vial sources, described in [protocols/qmk-via-vial.md](protocols/qmk-via-vial.md); no code was
copied.

These keyboards have no USB ids of their own: every keyboard has its own. PeriHub finds them by the
raw HID channel QMK gives them for VIA and Vial (usage page `0xFF60`, usage `0x61`), and lists them
on the **QMK keyboards** page.

| Keyboard | How PeriHub knows it | What PeriHub does |
|---|---|---|
| Vial firmware | its USB serial number holds `vial:f64c2b3c` | reads it by itself: Vial and VIA protocol, layers, macros; with VialRGB, lighting (effect by name, speed, colour, brightness in steps of 5 %) |
| Any other keyboard with the raw HID channel | nothing: it may be VIA, or firmware that answers that channel its own way | nothing until you turn it on as a VIA keyboard; then VIA protocol, layers, macros; with VIA protocol 12 or 13, lighting (per-key RGB, RGB light, per-key light: off or the effect in use, speed, colour, brightness in steps of 10 %) |
| Vial's bootloader (serial `vibl:d4f8159c`) | | never opened |

- **Apply** changes the lighting without storing it; **Save to memory** stores it, after the No warranty
  box the first time. Both are read back and undone after 15 seconds unless kept.
- Never sent: keymaps, macros, encoders, layout options, the keymap, macro and memory resets, the
  bootloader jump, the state of the key matrix, Vial's unlock, the keyboard's own custom values, and the
  backlight (its breathing setting writes the memory at once).
- On Linux a keyboard needs a line in the optional rule `73-perihub-qmk.rules`, which PeriHub writes
  from the **QMK keyboards** page: it opens only the interface whose descriptor holds the raw HID
  collection and nothing else, checked in `/sys` first.

## Something else?

Open a [device request](https://github.com/hex-dump/perihub/issues/new?template=device_request.yml)
with the model and USB ID. Any brand can be requested. PeriHub's **Send a report** page fills it in, and
its **Record the official software** button adds a USB recording of what the device's own software sends
it ([captures.md](captures.md)).
