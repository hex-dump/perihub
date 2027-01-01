<p align="center">
  <img src="app/src-tauri/icons/128x128.png" width="96" alt="">
</p>

<h1 align="center">PeriHub</h1>

<p align="center">
  <b>One app for your gaming mouse and keyboard, even across brands.</b><br>
  Free and open source for Windows and Linux. No account or telemetry.
</p>

<p align="center">
  <a href="https://github.com/hex-dump/perihub/releases/latest"><img src="https://img.shields.io/github/v/release/hex-dump/perihub?label=release" alt="Release"></a>
  <a href="https://github.com/hex-dump/perihub/releases"><img src="https://img.shields.io/github/downloads/hex-dump/perihub/latest/total?label=latest%20downloads" alt="Latest release downloads"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux-informational" alt="Windows and Linux">
  <a href="https://github.com/hex-dump/perihub/actions/workflows/ci.yml"><img src="https://github.com/hex-dump/perihub/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/hex-dump/perihub" alt="MIT license"></a>
</p>

<p align="center">
  <b><a href="https://github.com/hex-dump/perihub/releases/download/v0.21.0/PeriHub_0.21.0_x64-setup.exe">Windows installer</a></b> · <a href="https://apps.microsoft.com/detail/9PP9VPW4F327">Microsoft Store</a> · <a href="#linux">Linux packages</a><br>
  <a href="https://perihub.eu/#devices">Check your model</a> · <a href="#help-test-your-device">Request support or send a test</a>
</p>

![PeriHub: the lit keyboard of a SteelSeries Apex 3 TKL, and in front of it the profiles and DPI levels of a Logitech G502 HERO](https://raw.githubusercontent.com/hex-dump/perihub/assets/screenshots/hero.png)

PeriHub sets the lighting, DPI, polling rate, buttons, key remapping and macros of gaming mice and keyboards in one window, whatever the brand, and can switch profiles when a game comes into focus. It is for people who would rather not run a separate app from each maker, and for people who moved to Linux, where those apps do not exist.

- **Settings live in the device.** On Logitech G mice whose memory format is confirmed, profiles, DPI levels, buttons and macros are written into the mouse's memory and keep working with PeriHub closed, on any PC.
- **Several brands in one app.** <!-- generated: count mouse+keyboard -->415<!-- end generated --> mice and keyboards from <!-- generated: brands mouse+keyboard -->19<!-- end generated --> brands are recognized, plus <!-- generated: count receiver -->10<!-- end generated --> wireless receivers. <!-- generated: count supported -->24<!-- end generated --> are tested on real hardware, along with the Logitech G mice whose memory format was tested; the others are experimental or read-only until an owner sends a test report.
- **Works offline.** No account required, no ads, no telemetry, no background service. MIT license.

## Tested on real hardware

**Compatibility below follows the current development branch.** Some support and features listed here are not yet in the latest stable download; check the [Unreleased changes](CHANGELOG.md#unreleased) and your installed version's release notes.

| Device | Windows | Linux | What works |
|---|---|---|---|
| **SteelSeries Apex 3 TKL** keyboard | ✅ | ✅ | Everything: lighting, brightness, key remapping on both layers, software macros |
| **Logitech G502 HERO** mouse | ✅ | ✅ | Everything: profiles, DPI, polling rate, buttons, G-Shift, macros, lighting |
| **Logitech G502 X Wireless** mouse, with its cable | ✅ ([#15](https://github.com/hex-dump/perihub/issues/15)) | Not yet ¹ | Profiles, DPI, buttons and macros, confirmed by a user on a real mouse |
| **Logitech G300** mouse | ✅ ([#21](https://github.com/hex-dump/perihub/issues/21)) | Not yet | Its three profiles, read and edited, confirmed by a user on a real G300 |
| **SteelSeries Rival 700 / Rival 710** mouse | ✅ ([#97](https://github.com/hex-dump/perihub/issues/97)) | Not yet | Recognized and read without errors by a user; nobody has reported a DPI or polling rate change yet |
| **SteelSeries Apex Pro** keyboard | ✅ ([#111](https://github.com/hex-dump/perihub/issues/111)) | Not yet | Confirmed by a user on a real keyboard: one colour for the whole keyboard and for groups of keys, and a picture on the display. Firmware and brightness are read; nobody has reported a brightness change yet |
| **Razer Naga Trinity** mouse | ✅ ([#163](https://github.com/hex-dump/perihub/issues/163)) | Not yet | DPI and polling rate, confirmed by a user on a real mouse |
| **Logitech G213 Prodigy keyboard** | ✅ ([#232](https://github.com/hex-dump/perihub/issues/232)) | Not opened | Lighting changes sent to the keyboard; no onboard save |
| **Corsair SCIMITAR ELITE WIRELESS SE mouse (receiver)** | ✅ ([#239](https://github.com/hex-dump/perihub/issues/239)) | Not yet | Reads and session lighting; returning to hardware lighting confirmed |
| **EVision 320f:5000 keyboard** | ✅ ([#520](https://github.com/hex-dump/perihub/issues/520)) | Not opened | Reads and brightness save test (100 % to 75 %, read-back, restore and timed undo); model name not stated |
| **EVision 320f:5064 (Glorious GMMK TKL RGB) keyboard** | ✅ ([#218](https://github.com/hex-dump/perihub/issues/218)) | Not opened | Lighting and key remaps; verified ANSI LED map for this board, not every board sharing the ID |
| **Razer DeathAdder Chroma mouse** | ✅ ([#285](https://github.com/hex-dump/perihub/issues/285)) | Not yet | DPI write/read-back, restoration and timed undo; polling and brightness reads |
| **Razer DeathAdder V3 Pro (wired, 1532:00b6)** | ✅ ([#299](https://github.com/hex-dump/perihub/issues/299)) | Not yet | DPI write/read-back, restoration and timed undo; polling and battery reads |
| **Artery W669 keyboard (2e3c:c365)** | ✅ ([#301](https://github.com/hex-dump/perihub/issues/301)) | Not opened | Brightness write/read-back, restoration and timed undo |
| **Corsair SCIMITAR RGB mouse** | ✅ ([#320](https://github.com/hex-dump/perihub/issues/320)) | Not yet | Onboard DPI read/write, restoration and timed undo in a single session |
| **Razer DeathAdder Essential (2021) mouse** | ✅ ([#323](https://github.com/hex-dump/perihub/issues/323)) | Not yet | DPI write/read-back, restoration and timed undo |
| **Razer DeathAdder V3 Pro (wireless, 1532:00b7)** | ✅ ([#327](https://github.com/hex-dump/perihub/issues/327)) | Not yet | DPI write/read-back, restoration and timed undo through its own dongle |

¹ A G502 X Wireless was read on Linux ([#125](https://github.com/hex-dump/perihub/issues/125)), but its newer firmware reported profile format 10, which nobody has saved to on this model yet: experimental with the USB cable, read-only through the receiver. Support depends on the format the mouse reports.

**Additional Logitech hardware confirmations (support still depends on the memory format/connection):**

| Device | Test | What was verified |
|---|---|---|
| G502 X, USB cable | Windows ([#315](https://github.com/hex-dump/perihub/issues/315)) | Format 4, 255-byte sectors: DPI save, persistence after reconnect, restoration and timed undo |
| G502 X PLUS, USB cable | Linux ([#149](https://github.com/hex-dump/perihub/issues/149)) | Format 5, 255-byte sectors: saved DPI level persisted after switching back to receiver; receiver writes remain experimental |
| G604, Bluetooth | Windows ([#43](https://github.com/hex-dump/perihub/issues/43)) | Profile saves confirmed, wireless save safeguards remain; profile enable/disable untested |
| G203 LIGHTSYNC (046d:c092), USB cable | Linux ([#326](https://github.com/hex-dump/perihub/issues/326)) | DPI save persisted after reconnect, restoration passed; timed undo not tested |

The checks above are specific to the tested connection and features; a confirmed model is not a guarantee that every function or connection has been tested.

In all, PeriHub recognizes <!-- generated: count all -->425<!-- end generated --> mice, keyboards and receivers from <!-- generated: brands all -->19<!-- end generated --> brands. On <!-- generated: count experimental -->295<!-- end generated --> of them settings can already be changed as an experimental feature, and <!-- generated: count read-only -->73<!-- end generated --> more are read: **[all devices and their status](https://hex-dump.github.io/perihub/#devices)**. One test report moves a model up for everyone: see [below](#help-test-your-device).
In all, PeriHub recognizes <!-- generated: count all -->425<!-- end generated --> mice, keyboards and receivers from <!-- generated: brands all -->19<!-- end generated --> brands. On <!-- generated: count experimental -->295<!-- end generated --> of them settings can already be changed as an experimental feature, and <!-- generated: count read-only -->73<!-- end generated --> more are read: **[all devices and their status](https://hex-dump.github.io/perihub/#devices)**. One test report moves a model up for everyone: see [below](#help-test-your-device).
In all, PeriHub recognizes <!-- generated: count mouse+keyboard -->415<!-- end generated --> mice and keyboards from <!-- generated: brands mouse+keyboard -->19<!-- end generated --> brands, plus <!-- generated: count receiver -->10<!-- end generated --> wireless receivers. On <!-- generated: count mouse:experimental+keyboard:experimental -->286<!-- end generated --> of them settings can already be changed as an experimental feature, and <!-- generated: count read-only -->73<!-- end generated --> more are read: **[all devices and their status](https://hex-dump.github.io/perihub/#devices)**. One test report moves a model up for everyone: see [below](#help-test-your-device).
In all, PeriHub recognizes <!-- generated: count mouse+keyboard -->415<!-- end generated --> mice and keyboards from <!-- generated: brands mouse+keyboard -->19<!-- end generated --> brands, plus <!-- generated: count receiver -->10<!-- end generated --> wireless receivers. On <!-- generated: count mouse:experimental+keyboard:experimental -->286<!-- end generated --> of them settings can already be changed as an experimental feature, and <!-- generated: count read-only -->73<!-- end generated --> more are read: **[all devices and their status](https://hex-dump.github.io/perihub/#devices)**. One test report moves a model up for everyone: see [below](#help-test-your-device).
In all, PeriHub recognizes <!-- generated: count mouse+keyboard -->415<!-- end generated --> mice and keyboards from <!-- generated: brands mouse+keyboard -->19<!-- end generated --> brands, plus <!-- generated: count receiver -->10<!-- end generated --> wireless receivers. On <!-- generated: count mouse:experimental+keyboard:experimental -->286<!-- end generated --> of them settings can already be changed as an experimental feature, and <!-- generated: count read-only -->73<!-- end generated --> more are read: **[all devices and their status](https://hex-dump.github.io/perihub/#devices)**. One test report moves a model up for everyone: see [below](#help-test-your-device).
In all, PeriHub recognizes <!-- generated: count mouse+keyboard -->415<!-- end generated --> mice and keyboards from <!-- generated: brands mouse+keyboard -->19<!-- end generated --> brands, plus <!-- generated: count receiver -->10<!-- end generated --> wireless receivers. On <!-- generated: count mouse:experimental+keyboard:experimental -->286<!-- end generated --> of them settings can already be changed as an experimental feature, and <!-- generated: count read-only -->73<!-- end generated --> more are read: **[all devices and their status](https://hex-dump.github.io/perihub/#devices)**. One test report moves a model up for everyone: see [below](#help-test-your-device).
In all, PeriHub recognizes <!-- generated: count mouse+keyboard -->415<!-- end generated --> mice and keyboards from <!-- generated: brands mouse+keyboard -->19<!-- end generated --> brands, plus <!-- generated: count receiver -->10<!-- end generated --> wireless receivers. On <!-- generated: count mouse:experimental+keyboard:experimental -->286<!-- end generated --> of them settings can already be changed as an experimental feature, and <!-- generated: count read-only -->73<!-- end generated --> more are read: **[all devices and their status](https://perihub.eu/#devices)**. One test report moves a model up for everyone: see [below](#help-test-your-device).

### Measured

| PeriHub 0.17.0 on Windows | Memory (RAM) |
|---|---|
| In the tray | **3 MB** |
| Window open | **44 MB** |

Median of seven runs on clean Windows virtual machines with no devices connected, on 21 December 2026 ([how](#performance)). We do not publish numbers for the official apps: we have not measured them on the same machine.

## Help test your device

**Missing model?** Open **Test my device**, select the device and follow the steps. If you see **Send a report** instead, choose your device there. To identify it, unplug it, wait for it to disappear and reconnect it. If the USB name is generic, enter the brand and model from the label or box. Include the official software if you know it. A USB recording of one setting change can help us identify the command we need. [How to record it](docs/captures.md).

**Already listed?** Quit the vendor app, open **Test my device** and select the model. PeriHub reads the device automatically. You can go straight to **Review and send** or open the optional checks to compare readings with your settings. Choose **Not sure** or leave a question unanswered if you cannot verify it. The save test and USB recording are optional.

Review the report and choose **Send to GitHub**. Sign in with GitHub to post publicly. PeriHub checks [existing issues](https://github.com/hex-dump/perihub/issues) and adds a comment to the matching device issue, even when someone else opened it. It opens a new issue for a new model. For a software problem, [report a bug](https://github.com/hex-dump/perihub/issues/new?template=bug_report.yml).

The models that need a test, each with its own page, are on [Wanted: testers](https://perihub.eu/help-test.html). Reports document the features and connections that worked on real hardware. For a Logitech mouse, the confirmation counts for its memory format, so for every other mouse that uses it too.

Which device should come next? Vote for yours, or add it, in [this discussion](https://github.com/hex-dump/perihub/discussions/147).

## Highlights

- 🆓 **Free and open source**: no account, no ads, no telemetry.
- 🪶 **Small**: an installer of about 6 MB, about 4 MB of memory while it waits in the tray.
- 💾 **Settings stay in your devices**: key mapping, mouse profiles, DPI and macros keep working with PeriHub closed, on any PC.
- 🛡️ **Careful with your devices**: only known commands, backups and read-back for Logitech onboard profiles ([how](#safety)).
- 🧩 **Many brands in one app**: Logitech, SteelSeries, Corsair, Razer, ASUS and more ([devices](#devices)).
- 🎮 **App profiles**: the lighting and the mouse profile follow the game or app in focus.

## Contents

- 🚀 [Quick start](#quick-start)
- 🖱️ [Devices](#devices)
- ✨ [What PeriHub can do](#what-perihub-can-do)
- 🧪 [Experimental features](#experimental-features)
- ⬇️ [Download and install](#download-and-install)
- 🕹️ [Using PeriHub](#using-perihub)
- 🛡️ [Safety](#safety)
- ⚡ [Performance](#performance)
- ❓ [FAQ](#faq)
- ⚠️ [Known limitations](#known-limitations)
- 🤝 [Help and contributing](#help-and-contributing)
- [Support PeriHub](#support-the-project)
- 📜 [Credits and license](#credits-and-license)

## Quick start

1. **Download** the file for your system from the [latest release](https://github.com/hex-dump/perihub/releases/latest): the `setup.exe` on Windows, or PeriHub from the [Microsoft Store](https://apps.microsoft.com/detail/9PP9VPW4F327); the `.deb`, `.rpm`, Flatpak or AppImage on Linux ([which one](#download-and-install)).
2. **Quit the maker's app** (G HUB, GG, iCUE, Synapse…) and turn off its autostart: two programs talking to the same device get in each other's way.
3. **Open PeriHub**: your devices appear on the first screen. Not there? Its **Send a report** page helps you ask for them.

## Devices

✅ **Supported**: tested on real hardware · 🧪 **Experimental**: recognized, changes at your own risk · 👁 **Read-only**: recognized and read

The models tested on real hardware are in the [table at the top](#tested-on-real-hardware). A confirmation applies to the tested connection and features.

### Recognized, waiting for a test report

| Devices | Level and what PeriHub can do |
|---|---|
| <!-- generated: count logitech-onboard:by-memory-format -->32<!-- end generated --> more **Logitech G mice** (G Pro, G403, G703, G903, G305…) | Depends on the memory format each mouse reports: ✅ supported if that format was tested on another mouse, 🧪 experimental if PeriHub can write it but nobody has tried yet, 👁 read-only otherwise ([how it works](#logitech-mice-supported-by-memory-format)) |
| Logitech devices on a **Logi Bolt** or **Unifying** receiver (MX Master, MX Anywhere, MX Keys…) | 🧪 Recognized by the features they report; the DPI of those without onboard memory can be changed, everything else is read |
| **Logitech PRO K/DA** keyboard (Windows) | 🧪 Effects and colours of the keys and the logo, colours per key, polling rate, Fn inversion and startup effect, read back with an undo; the lighting can be saved in the keyboard at your own risk; the keys game mode turns off are only sent |
| **Logitech G600** | 🧪 Read; DPI, polling rate and lighting of the profile in use can be saved at your own risk |
| **Logitech G500s, G700s** with a cable, whose software Logitech no longer offers | 🧪 Read the profile in use; the DPI in use can be changed, not saved; their memory is never written |
| **Logitech G9, G9x, G500, G700** with a cable | 👁 Profile in use, DPI, polling rate and buttons |
| <!-- generated: count Corsair:mouse:experimental -->24<!-- end generated --> **Corsair mice** and <!-- generated: count Corsair:keyboard:experimental -->24<!-- end generated --> **Corsair keyboards** (KATAR, M65, M75, DARK CORE, K55, K70, K100…) | 🧪 Read, and one colour of lighting for the session, at your own risk; newer Bragi mice also offer experimental DPI (except models where sources disagree) and USB-cable polling rate changes. |
| <!-- generated: count razer:experimental -->97<!-- end generated --> **Razer mice** (DeathAdder, Viper, Basilisk, Naga, Orochi…) on their USB cable, and experimental receiver variants of the Viper V3 Pro and Pro SE, DeathAdder V3 Pro and DeathAdder V3 HyperSpeed | 🧪 Read, with the battery on the <!-- generated: count razer:battery -->51<!-- end generated --> that have one; DPI, polling rate (up to 8000 Hz on those that go that high) and the brightness of the lights can be saved at your own risk, and on <!-- generated: count colour -->38<!-- end generated --> of them one colour can be sent without saving it |
| <!-- generated: count razer-keyboard -->70<!-- end generated --> **Razer keyboards** (BlackWidow, Huntsman, Ornata, Cynosa, DeathStalker…) | 👁 Firmware, layout, backlight brightness, game mode and battery. 🧪 BlackWidow V3 and V4 families, Huntsman, Ornata V3, Cynosa V2 (<!-- generated: count razer-keyboard:experimental -->42<!-- end generated --> models, facts from OpenRazer): also change the brightness, the game mode, the macro light, the lighting effects and one colour. On Linux only the V4 Mini HyperSpeed for now, the others on Windows |
| <!-- generated: count steelseries-mice:experimental -->32<!-- end generated --> more **SteelSeries mice** (Rival, Sensei, Aerox, Prime, Kana, Kinzu) | 🧪 They cannot report their settings: DPI, polling rate, colours and effects are sent one at a time, never saved to the mouse |
| <!-- generated: count steelseries-apex:experimental -->4<!-- end generated --> **SteelSeries Apex 7, Apex 7 TKL and Apex 5** keyboards | 🧪 Firmware and brightness read, the brightness can be changed at your own risk; one colour for the whole keyboard or for a group of keys, back to the keyboard's own lighting, and the display, sent one at a time and not saved |
| <!-- generated: count asus -->33<!-- end generated --> **ASUS ROG and TUF mice** (Chakram, Gladius II, Keris, Spatha X, Strix Impact, TUF Gaming M3…) | 🧪 Read; DPI, polling rate, button response, angle snapping and lighting can be changed at your own risk |
| <!-- generated: count glorious -->3<!-- end generated --> **Glorious mice** (Model O/O-, Model D, Model O Eternal) with a cable | 🧪 Read; on Linux DPI and polling rate can be saved at your own risk, on Windows read-only for now |
| <!-- generated: count pulsar -->7<!-- end generated --> **Pulsar mice** (Xlite, X2, X2H, X2A, Xlite v4, X3, X3 LHD) on their USB cable | 🧪 Read; DPI, polling rate, debounce time, angle snapping, ripple control and motion sync can be saved at your own risk |
| **Pulsar X2 CrazyLight, X3 LHD CrazyLight** on their USB cable | 🧪 Read; DPI, polling rate, lift-off, debounce, motion sync, angle snapping and ripple control can be saved at your own risk |
| **Lamzu Atlantis** on its USB cable | 👁 Read-only |
| <!-- generated: count coolermaster -->4<!-- end generated --> **Cooler Master mice** (MM530, MM711, MM720, MM730) | 🧪 Lighting only: colour, brightness and mode can be saved at your own risk |
| **EVGA X12, X20** with a cable | 🧪 Lighting only: on the X12 colour, brightness and off can be saved at your own risk; the X20 is read-only |
| **EVision keyboards** (<!-- generated: count EVision -->19<!-- end generated --> ids on an EVision controller, such as the Surmen V400 `320f:505b`) | 🧪 On Windows: the lighting in use and the key table are read, and on `320f:505b` the lighting, colours per key and key assignments can be changed at your own risk; `320f:5000` and `320f:5064` are confirmed by testers, and the other ids are read-only. Not opened on Linux (the interface also carries what is typed) |
| **Redragon K708 Pro** (an EVision controller), on its cable or 2.4 GHz dongle | 👁 On Windows: the lighting in use (mode, brightness, speed, colour). Not opened on Linux |
| **Mice behind the SinoWealth receiver** `258a:002f`, which several brands share | 👁 On Windows: the identifier of the mouse, its connection and battery; on the Redragon M690 PRO and the Cosmic Byte Kilonova 3335IC also the DPI levels. Not opened on Linux (the interface also carries a keyboard) |
| **SinoWealth keyboards** (`258a:013b`, `258a:010c`, ids shared by the AJAZZ AK820, T-Dagger Bora Lite, NK68, AULA F75/F99/F87 Pro, Kreo Swarm, LEOBOG Hi75C Pro, Redragon K686 Eisa Pro and others) | 👁 On Windows: lighting effect number, speed and brightness (`013b`); model identification (`010c`). Not opened on Linux |
| **Roccat Kone Pure, Kone XTD, Kone EMP** | 👁 Profile in use, DPI levels and polling rate |
| **MCHOSE receiver** `3837:100b` (A7 V2 Ultra+) | 👁 On Windows: which mouse is behind it and the firmware versions; its settings are not shown yet |
| **Attack Shark X11**, on its cable and through its receiver | 🧪 On Windows: read; DPI, lighting, debounce, angle snapping and ripple control, and the polling rate through the receiver, can be saved at your own risk |
| **Keyboards with QMK firmware**: every Vial keyboard, and VIA keyboards you turn on | 🧪 Read; lighting can be changed at your own risk, keymaps are left to VIA and Vial |

How PeriHub changes the devices of each brand: [Mice and keyboards of other brands](#mice-and-keyboards-of-other-brands).

The full list, with USB IDs, is in **[docs/devices.md](docs/devices.md)**. A device becomes fully supported once someone with it sends a test report: see [Help test your device](#help-test-your-device).

Not on the list? [Request the device from PeriHub](#help-test-your-device). The app collects the technical details for you. With no supported device connected its first screen is **Send a report**, which lists your USB and Bluetooth devices with their USB ids (Settings → Devices links to it too). Its **Record the official software** button records what the device's own software sends it while you change one setting at a time (USBPcap installed only for the recording on Windows, usbmon on Linux; not in PeriHub from the Microsoft Store) and puts it in the request, without what you type or the serial number ([docs/captures.md](docs/captures.md)). What it reads and sends is in [docs/device-request.md](docs/device-request.md).

## What PeriHub can do

### SteelSeries Apex 3 TKL

| Feature | Details | Saved in |
|---|---|---|
| Lighting | 8 zones: static, gradient, breathing, color cycle, wave, reactive (the zone of each key you press lights up), built-in rainbow, off | PC: PeriHub reapplies it when the keyboard is connected |
| Brightness | 0–100% in 17 steps, in sync with SteelSeries + F11/F12 | PC |
| Key remapping | Any key, on the normal layer and on the "SteelSeries key held" layer, drawn in the layout PeriHub detects (ANSI, ISO, JIS or ABNT2; 12 sets of legends) | **Keyboard**: works without PeriHub |
| Software macros | A key, such as SteelSeries + 1, starts a macro run by PeriHub | The key in the keyboard, the macro on the PC |

### Logitech G502 HERO

| Feature | Details | Saved in |
|---|---|---|
| Profiles | 5 onboard profiles: activate, enable or disable, restore factory settings | **Mouse** |
| DPI | Up to 5 levels from 100 to 25600, default and sniper level, live preview | Mouse |
| Polling rate | 125, 250, 500, 1000 Hz | Mouse |
| Buttons | 11 buttons plus the G-Shift layer: clicks, keys with modifiers, media keys, DPI and profile functions | Mouse |
| Lighting | Logo and DPI indicator: off, fixed color, breathing, color cycle, with live preview | Mouse |
| Macros | Recorded from the keyboard or built step by step: keys, clicks, media keys, scrolling, pauses | **Mouse**: works without PeriHub, on any PC |
| Software macros | What the mouse cannot do alone: repeat, type text, open a website or a program. Up to 8 | PC: PeriHub must be running |

### Logitech G300

| Feature | Details | Saved in |
|---|---|---|
| Profiles | 3 profiles: light colour (8 colours), report rate, 4 DPI levels with the default one, DPI shift | **Mouse** |
| Buttons | The wheel button and G4 to G9: clicks, keys with Ctrl, Shift, Alt or Win, DPI functions, next profile. The left and right buttons stay as they are | Mouse |
| Safety net | A backup of the three profiles before every save, every save read back, and **Keep?** after each one: without an answer the backup goes back after 15 seconds | |

### Everything else

- **App profiles**: while a game or an app is in focus, PeriHub can switch the keyboard lighting and the mouse profile, and switch back afterwards. On Windows, and on Linux on Hyprland, KDE Plasma and GNOME (Wayland and X11; GNOME 45 or newer, through a small GNOME Shell extension that the App profiles page helps you install). PeriHub only reads the app's identifier (the executable name or window class), never window titles or contents. To list what you can choose, it reads the launchers' own files and, on Windows, the Start menu and the games Windows has recognized; the list stays on your computer, and only the apps you choose are saved.
- **Backups**: before saving a Logitech onboard profile, PeriHub backs it up, and **Backups…** puts it back.
- **Updates in one click** on Windows, signed, and only when you choose.

<table>
  <tr>
    <td width="50%"><img src="https://raw.githubusercontent.com/hex-dump/perihub/assets/screenshots/keyboard-keys.png" alt="Key remapping"><br><sub><b>Key remapping</b> on both layers of the Apex 3 TKL</sub></td>
    <td width="50%"><img src="https://raw.githubusercontent.com/hex-dump/perihub/assets/screenshots/mouse-dpi.png" alt="Mouse DPI and polling rate"><br><sub><b>DPI and polling rate</b>, previewed live on the mouse</sub></td>
  </tr>
  <tr>
    <td><img src="https://raw.githubusercontent.com/hex-dump/perihub/assets/screenshots/mouse-buttons.png" alt="Mouse buttons"><br><sub><b>Buttons and G-Shift</b>, saved in the mouse</sub></td>
    <td><img src="https://raw.githubusercontent.com/hex-dump/perihub/assets/screenshots/mouse-lighting.png" alt="Mouse lighting"><br><sub><b>Lighting</b> of each zone</sub></td>
  </tr>
</table>

## Experimental features

Some devices have not been tested yet. PeriHub reads them and changes nothing, unless you use an experimental feature on the device's page.

### Logitech mice: supported by memory format

What decides how PeriHub saves a Logitech mouse's profiles is the format of its onboard memory, not the model: many models share one format, and the same model can change format with a firmware update. So PeriHub reads the format from the mouse every time it connects:

- **A format tested on a real mouse** (format 2 in 256-byte sectors, from the G502 HERO; format 3 in 255-byte sectors, from the G502 X Wireless; format 4 in 255-byte sectors, from the wired G502 X; format 5 in 255-byte sectors, from the G502 X PLUS): the mouse is supported, whatever the model.
- **A format PeriHub can write but nobody has tried yet** (format 1 to 5 in other 255- or 256-byte sector sizes): the mouse page says so, and you can save at your own risk with the USB cable. Before your first save to that mouse PeriHub asks you to tick the **No warranty** box below. Each save is undone after 15 seconds unless you keep it.
- **Format 10 in 255-byte sectors** (a G502 X PLUS or G502 X Wireless with newer firmware): saved with the USB cable only, with the same **No warranty** box and undo. A tester saved DPI levels, the polling rate, buttons, G-Shift, single-sector macros and lighting to a G502 X PLUS and they stayed ([issue #490](https://github.com/hex-dump/perihub/issues/490)); multi-sector macros, the profile list and the G502 X Wireless have no report yet. Through a receiver it is read-only.
- **Any other format** (6, 7 and others): read-only.
- **Through a receiver**, as G HUB does: with a tested format PeriHub saves over the radio. It is supported on the models a tester saved to that way: the G502 LIGHTSPEED on a POWERPLAY mat ([issue #28](https://github.com/hex-dump/perihub/issues/28)), the G Pro X Superlight ([#350](https://github.com/hex-dump/perihub/issues/350)), the G502 X Wireless ([#385](https://github.com/hex-dump/perihub/issues/385)) and the G305 ([#363](https://github.com/hex-dump/perihub/issues/363)). On other models it is experimental. On all of them it asks for the **No warranty** box before the first save through the receiver, undoes each save after 15 seconds unless you keep it, and does not save below 15% battery. With any other format it only reads.
- **Over Bluetooth** (the G604 so far, [issue #43](https://github.com/hex-dump/perihub/issues/43)): with a tested format PeriHub switches profiles and DPI levels and saves as an experimental feature, as through a receiver, and a tester confirmed it on a G604: the **No warranty** box before the first save, a backup, every sector read back, each save undone after 15 seconds unless you keep it, no save below 15% battery. Bluetooth caps the mouse at about 133 Hz whatever polling rate the profile holds; the saved rate is used through the receiver. With any other format, and from the command line, it only reads.

Format 10 apart, one test report is enough to make a format tested for every mouse that uses it: see [Help test your device](#help-test-your-device).

> [!CAUTION]
> **No warranty.** Experimental features have never been tried on your device. PeriHub is provided "as is", without any warranty, as its [license](LICENSE) says. If you use one, you do so at your own risk: the author of PeriHub is not responsible for any damage, malfunction or loss. PeriHub asks you to confirm this before each one is turned on, and before the first save to a mouse whose memory format is untested.

| | Logitech mice with an untested memory format | Corsair Bragi devices (experimental) |
|---|---|---|
| What you can change | Profiles: DPI, polling rate, buttons, lighting, macros | One colour on every LED or key for this session; on Bragi mice, experimental DPI and USB-cable polling rate |
| When it is offered | USB cable, and a memory format PeriHub can write (profile format 1 to 5, 255- or 256-byte sectors, or 10, 255-byte sectors) | Always, except while iCUE, OpenRGB, ckb-next or OpenLinkHub runs (polling rate on the USB cable only, never through a wireless receiver) |
| What stays off | Enabling or disabling profiles, creating the profile list of a mouse nothing was saved to, saving an untested format through a receiver | Buttons, onboard profiles, polling rate through wireless receivers (and M75 AIR WIRELESS), DPI on models where sources disagree (KATAR PRO, M55 RGB PRO, HARPOON RGB WIRELESS), and non-Bragi SABRE V2 PRO settings |
| Safety net | Only values the mouse accepts; a backup before every save; every write read back | Only the commands each change needs; DPI and polling rate are backed up to disk and read back immediately without switching to software mode |
| If something looks wrong | Each save is undone after 15 seconds unless you keep it, also after PeriHub closed or the mouse was unplugged | Each change is undone after 15 seconds unless you keep it (lighting returns to hardware mode; DPI and polling rate restore the backup, including after quit or reconnect), and lighting stops on any error |
| Turn it off | Nothing to turn off: just don't save | Turn off lighting on the device page, or **Turn off experimental lighting** in the tray menu |

### Mice and keyboards of other brands

The other brands are supported from the published documentation of their protocols, not from a test on a real device. ASUS mice ([libratbag](https://github.com/libratbag/libratbag)) show how a change works; the others follow the same rules where they apply, and each one's differences are below. PeriHub reads them; their page can change the active profile's settings:

- **Apply** sends a change without saving it to the device's memory. It should last until the device is turned off, but that is not confirmed, so the page always shows a warning next to it.
- **Save to memory** also stores it in the device, after the **No warranty** box the first time.
- Either way PeriHub sends only the commands in its list for that device (never anything that touches firmware) and only values the device accepts. It saves a backup of the settings first and reads them back after, and the change is undone after 15 seconds unless you keep it, also after PeriHub closed or the device was unplugged. The undo of a **Save to memory** saves back the settings the device had when PeriHub connected.
- If anything the device answers does not look as documented, PeriHub changes nothing on it and the test report shows exactly what it answered.

What PeriHub reads and changes on each brand, and where its protocol comes from:

<details>
<summary><b>Razer mice</b></summary>

Razer mice are supported from facts found in [OpenRazer](https://github.com/openrazer/openrazer), with no code copied. They store every change by themselves, so their page offers only **Save to memory**, after the **No warranty** box, with the same backup, read-back and 15-second undo: DPI, polling rate and the brightness of each light. Their lighting effect cannot be read back, so PeriHub never stores one: on <!-- generated: count colour -->38<!-- end generated --> mice **Send** shows one colour, sent the way OpenRazer sends its custom frames, without saving it, with a warning that it cannot be checked or undone. Their receivers and docks are left out, since some can be shared with a keyboard: use the USB cable.

</details>

<details>
<summary><b>Glorious mice</b></summary>

Glorious mice are supported from the published documentation of their SinoWealth protocol ([libratbag](https://github.com/libratbag/libratbag)). Every change rewrites their settings in memory, so their page too offers only **Save to memory**, after the **No warranty** box, with the same backup, read-back and 15-second undo; PeriHub changes only the DPI of each slot and the polling rate, and writes everything else back as it read it, never on top of a reading that differs from the one taken when the mouse was connected. On Windows they are read-only for now: there the mouse does not say how long its settings are, and a write must. Only the ids that belong to Glorious are recognized: the generic SinoWealth ids are shared by other brands' mice, some with a different protocol.

</details>

<details>
<summary><b>Logitech G213 Prodigy</b></summary>

The lighting of the **Logitech G213 Prodigy** keyboard is supported from facts in [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB), [g810-led](https://github.com/MatMoul/g810-led), [G213Colors](https://github.com/SebiTimeWaster/G213Colors) and [gdevd](https://github.com/R1tschY/gdevd), with no code copied. The keyboard cannot report its lighting, so PeriHub sends one setting at a time (a colour for the whole keyboard or one of its five areas, off, breathing, a colour cycle, waves, and the time and brightness of the effects that move), shows a warning that it cannot check or undo it, and never stores anything in the keyboard: unplug it to go back to its own lighting. PeriHub first asks the keyboard where it lists its lighting, and keeps the page read-only if that is not where the sources send it. Its startup effect is left out, since the keyboard stores it and nobody can read it back. On Windows only: on Linux the keyboard's HID++ collection shares a device node with what is typed, so PeriHub does not open it there.

</details>

<details>
<summary><b>Logitech G600</b></summary>

The **Logitech G600** is supported from the documentation of its protocol in [libratbag](https://github.com/libratbag/libratbag). It keeps three profiles in vendor reports of its own, not HID++, and writing a profile stores it, so its page too offers only **Save to memory** on the profile in use, after the **No warranty** box, with the same backup, read-back and 15-second undo. PeriHub changes the DPI of the slots that are on, the polling rate and the lighting, writes the buttons and everything else back as it read it, and never writes on top of a profile that changed since the mouse was connected.

</details>

<details>
<summary><b>Older Logitech mice: G9, G9x, G500, G500s, G700, G700s</b></summary>

The **older Logitech G mice**, G9, G9x, G500, G500s, G700 and G700s, lost their software when Logitech removed Logitech Gaming Software from its site on 31 October 2026. PeriHub reads them from the documentation of their HID++ 1.0 protocol in [libratbag](https://github.com/libratbag/libratbag): the DPI in use, the polling rate, and what the profile in use stores (DPI levels, polling rate, buttons, its name). On the **G500s and G700s** it can change the DPI in use, with the same read-back and 15-second undo; according to libratbag the mouse forgets it when unplugged, which nobody has confirmed yet; the others are read-only, since the sources disagree on how their DPI is coded. PeriHub never writes their memory: their stored profiles and macros stay as they are. Only with the cable. The **G400s** is not supported: the only known way to configure it is a raw USB request PeriHub cannot send, and it reads nothing back.

</details>

<details>
<summary><b>Roccat Kone mice</b></summary>

The **Roccat Kone Pure, Kone XTD and Kone EMP** are read only, from [libratbag](https://github.com/libratbag/libratbag): PeriHub shows the profile in use, its DPI levels and polling rate, and changes nothing, since the sources disagree on what a write needs.

</details>

<details>
<summary><b>Pulsar mice</b></summary>

**Pulsar mice** on their USB cable (Xlite, X2, X2H, X2A, Xlite v4, X3 and X3 LHD) are supported from [pulsar-mouse-linux](https://github.com/packerlschupfer/pulsar-mouse-linux), a recent project built from USB captures. They store every change by themselves, so their page offers only **Save to memory**, after the **No warranty** box, with the same backup, read-back and 15-second undo. PeriHub changes the polling rate, debounce time, angle snapping, ripple control, motion sync and the DPI of each stage of the profile in use; it never switches or resets a profile, and leaves buttons, lighting and lift-off alone. Their wireless dongles are left out.

</details>

<details>
<summary><b>Pulsar CrazyLight and Lamzu Atlantis</b></summary>

The **Pulsar X2 CrazyLight and X3 LHD CrazyLight** on their cable speak another protocol, also from pulsar-mouse-linux, whose author confirmed reads and writes on both: the same **Save to memory** with backup, read-back and undo, and every value checked against the check byte the mouse stores beside it. The **Lamzu Atlantis** shares that protocol ([lamzu-cfg](https://github.com/LeadSun/lamzu-cfg)) and is read only for now.

</details>

<details>
<summary><b>Attack Shark X11</b></summary>

The **Attack Shark X11** has experimental support on Windows, on its cable and through its 2.4 GHz receiver, from the USB recordings and the tests on real mice of [attack-shark-x11-driver](https://github.com/HarukaYamamoto0/attack-shark-x11-driver) and [attack-shark-x11-windows](https://github.com/omarbhl/attack-shark-x11-windows). Nobody has tried it with PeriHub yet. Other Attack Shark mice share the receiver's USB id, so PeriHub sends nothing until the mouse says that it is an X11: turn it on and move it. The mouse stores every change by itself, so its page offers only **Save to memory**, after the **No warranty** box, with the same backup, read-back and 15-second undo. PeriHub changes the DPI and the colour of each level, the lighting, the debounce time, angle snapping, ripple control and, through the receiver, the polling rate. Buttons, sleep times and the profile are shown and not changed. It is not opened on Linux for now: the same interface has a command that restarts the mouse in its bootloader.

</details>

<details>
<summary><b>Cooler Master mice</b></summary>

The lighting of four **Cooler Master mice** (MM530, MM711, MM720, MM730) is supported from the USB captures of Cooler Master's own app that users attached to [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB)'s device requests, with no code copied. Every change goes through the app's save sequence, so their page offers only **Save to memory**, after the **No warranty** box, with the same backup, read-back and 15-second undo: colour and brightness of the mode in use, and steady, breathing, colour cycle or off.

</details>

<details>
<summary><b>EVGA mice</b></summary>

The lighting of two **EVGA mice** is supported from facts in [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB)'s EVGA drivers, with no code copied. On the **X12** PeriHub turns each zone off or steady and changes its colour and brightness with **Save to memory**, after the **No warranty** box, with the same backup, read-back and 15-second undo; the **X20** on its cable is read only. The Z15 and Z20 keyboards are left out.

</details>

<details>
<summary><b>EVision keyboards</b></summary>

Keyboards on an **EVision controller** (sold as Surmen, Ajazz, Redragon, Tecware and many other brands) are supported from facts found in [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB)'s EVision controllers and in [OpenEVision](https://github.com/iefedev/OpenEVision), a Windows app that tried them on a `320f:505b`, with no code copied. PeriHub reads the lighting in use and counts the key table; on `320f:505b`, `320f:5000` and `320f:5064` it changes, with **Save to memory**, after the **No warranty** box, with the same backup, read-back and 15-second undo (every change stays in the keyboard), the mode, brightness, colour, speed, direction and random colour, the **colours per key**, and the **key assignments** (a key, a modifier or a media key; never Fn). Macros, the macro keys, onboard profiles, the Fn layers and the polling rate wait for captures: no source documents them. **On Linux these keyboards are not opened**: their vendor collection shares an interface with the keyboard's own, and a udev rule would let any program read what is typed.

</details>

<details>
<summary><b>Keyboards with QMK firmware (Vial, VIA)</b></summary>

Keyboards with **QMK firmware** are supported from facts found in the [QMK](https://github.com/qmk/qmk_firmware) and [Vial](https://github.com/vial-kb/vial-qmk) sources, with no code copied. They have no USB ids of their own, so PeriHub finds them by the raw HID channel that VIA and Vial use, and lists them on the **QMK keyboards** page. **Vial** keyboards say so in their serial number and are read by themselves. Any other keyboard with that channel is read only after you turn it on as a VIA keyboard, since its firmware might give VIA's bytes another meaning. PeriHub shows the protocol versions, layers and macros, and the lighting: effect, speed, colour and brightness, with **Apply** and **Save to memory** as above. It changes the lighting only on Vial keyboards with VialRGB and on VIA firmware from 2023 on (protocol 12 or 13), where the protocol says exactly how; VIA effects have no names, so their page offers off and the effect in use. Keymaps, macros, the bootloader and the memory resets are never touched: use VIA or Vial for them, and close them while PeriHub reads the keyboard.

</details>

<details>
<summary><b>SteelSeries mice</b></summary>

SteelSeries mice are supported from [rivalcfg](https://github.com/flozz/rivalcfg), and PeriHub sends exactly the bytes rivalcfg's own tests expect. These mice **cannot report their settings**, so PeriHub cannot show, check or undo them: **Send** changes one setting until the mouse is unplugged or turned off, under a warning that is always on screen, and PeriHub never saves to their memory until someone has tested one. Unplugging the mouse brings back what it has saved.

</details>

<details>
<summary><b>SteelSeries Apex Pro, Apex 7, Apex 7 TKL and Apex 5</b></summary>

These keyboards (`1038:1610`, `1612`, `1618`, `161c`) are supported from facts found in [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB)'s Apex controller (GPL-2.0-or-later, no code copied) and [apex-tux](https://github.com/not-jan/apex-tux) (Unlicense) for the display, and only their vendor interface (1) is opened. PeriHub reads the firmware and the brightness, and changes the **brightness** with a backup, a read-back and the 15-second undo. **Colours**, one for the whole keyboard or for a group of keys, **back to the keyboard's own lighting** and a picture on the **display** cannot be read from the keyboard, so they are sent one at a time under a warning, and last until the keyboard is told to go back or is unplugged. Per-key actuation points (OmniPoint), key remapping, macros and onboard profiles have no public source: a recording of SteelSeries GG made by a tester would let PeriHub add them. See [docs/protocols/steelseries-apex.md](docs/protocols/steelseries-apex.md).

</details>

## Download and install

<a href="https://github.com/hex-dump/perihub/releases/download/v0.21.0/PeriHub_0.21.0_amd64.deb">.deb</a> · <a href="https://github.com/hex-dump/perihub/releases/download/v0.21.0/PeriHub-0.21.0-1.x86_64.rpm">.rpm</a> · <a href="https://github.com/hex-dump/perihub/releases/download/v0.21.0/PeriHub_0.21.0_x86_64.flatpak">Flatpak</a> · <a href="https://github.com/hex-dump/perihub/releases/download/v0.21.0/PeriHub_0.21.0_amd64.AppImage">AppImage</a> · <a href="#linux">Arch</a> · <a href="https://github.com/hex-dump/perihub/releases/latest">All release files</a>

Get the file for your system from the [releases page](https://github.com/hex-dump/perihub/releases/latest).

**Verify a download** (releases from the first one with build provenance on): `gh attestation verify FILE -R hex-dump/perihub` checks that GitHub Actions built the file from this repository. The release also has `SHA256SUMS.txt` (`sha256sum -c --ignore-missing SHA256SUMS.txt`), and `.sig` files that PeriHub's updater checks. See [code signing](CODE_SIGNING.md).

### Windows

**From the Microsoft Store**: get [PeriHub](https://apps.microsoft.com/detail/9PP9VPW4F327) there. Microsoft signs it, so SmartScreen does not warn, and the Store updates it. A new version reaches the Store a few days after its release here, once Microsoft has checked it. In this version **Record the official software** is turned off, because the Store does not allow the USBPcap driver it needs: use the installer to record.

**With winget**: `winget install hex-dump.PeriHub` installs the same installer as below.

**With the installer**:

1. Download `PeriHub_…_x64-setup.exe` and run it.
2. The installer is not code-signed yet ([code signing policy](CODE_SIGNING.md)). If SmartScreen blocks it, click **More info → Run anyway**.
3. **Quit SteelSeries GG, Logitech G HUB and Corsair iCUE**, and turn off their autostart: two programs talking to the same device get in each other's way.

No drivers are needed. PeriHub tells you when a new version is out, in the tray menu and in **Settings → Updates**.

**With Scoop**: [@Kissshot-2003](https://github.com/Kissshot-2003) maintains a [bucket for PeriHub](https://github.com/Kissshot-2003/perihub-scoop). Update it with `scoop update perihub`.

```pwsh
scoop bucket add perihub-scoop https://github.com/Kissshot-2003/perihub-scoop
scoop install perihub-scoop/perihub
```

### Linux

| Distribution | File |
|---|---|
| Debian, Ubuntu | `PeriHub_…_amd64.deb` |
| Fedora, openSUSE | `PeriHub-…-1.x86_64.rpm` |
| Arch, CachyOS | the `perihub-bin` package, built from this repository (below) |
| Any, with Flatpak | `PeriHub_…_x86_64.flatpak` (below) |
| Any other | `PeriHub_…_amd64.AppImage`: `chmod +x` it and run it ([listed on AppImageHub](https://appimage.github.io/PeriHub/)) |

On Arch-based distributions, until `perihub-bin` is on the AUR (the `aur` branch holds the PKGBUILD of the latest release):

```sh
git clone --branch aur --single-branch https://github.com/hex-dump/perihub.git perihub-aur
cd perihub-aur
makepkg -si
```

**Flatpak**: install the downloaded file for your user, with its name in place of `X.Y.Z`. PeriHub runs on the GNOME runtime, which Flatpak downloads from Flathub, offering to set Flathub up if it is not:

```sh
flatpak install --user PeriHub_X.Y.Z_x86_64.flatpak
```

PeriHub is not on Flathub, so the Flatpak does not update by itself: PeriHub tells you in its window when a new release is out (the same check as on Windows, which **Settings → Updates** turns off), and you install the new release's file the same way. Like the AppImage, it needs the udev rule below. On desktops without the Background portal, such as Hyprland, add `flatpak run io.github.hex_dump.perihub --hidden` to the desktop's own autostart (an `exec-once` line on Hyprland): PeriHub says so when you tick **Start PeriHub when I log in** in **Settings**. On GNOME, the Flatpak may not install the small extension app profiles need: the App profiles page shows the one command to run in a terminal instead, then log out and back in.

#### USB permissions

The `.deb`, `.rpm` and `perihub-bin` packages install a udev rule that lets PeriHub open the devices. With the **AppImage** or the **Flatpak**, if PeriHub shows "permission denied", install it by hand (this is the rule of release 0.21.0: if you have another version, change the version in the address), and again after an update that adds devices:

```sh
sudo curl -o /etc/udev/rules.d/70-perihub.rules \
  https://raw.githubusercontent.com/hex-dump/perihub/v0.21.0/packaging/linux/70-perihub.rules
sudo udevadm control --reload && sudo udevadm trigger
```

The rule covers only the devices PeriHub knows, and only for the user at the screen. On most of them it opens only the interface that carries settings, so the ones that report what you type and how you move the mouse stay closed. Some mice keep their settings on the same interface as their movements and clicks, so that interface is opened, or the whole mouse where no source says which one: the Logitech mice with onboard memory, some ASUS and SteelSeries mice. A program running under your account can then read that mouse's movements, clicks and the keys assigned to its buttons, not what you type on a keyboard. Which interfaces each device opens is in [docs/devices.md](docs/devices.md).

<details>
<summary><b>Optional rules</b>: reactive lighting and software macros</summary>

<a id="optional-reactive-lighting"></a>

#### Optional: reactive lighting, and keyboard keys that start software macros

Reactive lighting reads key presses, and so does a key of the Apex 3 TKL that starts a software macro. This needs a second rule, [`71-perihub-keys.rules`](packaging/linux/71-perihub-keys.rules). PeriHub offers to install it from **Lighting → Reactive** and from the **Keys** page, asking for your password, and can remove it from there.

> [!WARNING]
> Linux cannot give this permission to PeriHub alone. With the rule installed, **every program running under your user account can read everything you type on the Apex 3 TKL**, passwords included, even while PeriHub is closed. Install it only if you want these features and trust all the software you run.

PeriHub itself reads key presses only while reactive lighting is on or a keyboard key starts a macro, and never stores, logs or sends what you type.

#### Optional: Unifying receivers

Linux puts the Unifying receivers in a mode where what you type on the keyboards paired with them comes through the same interface PeriHub needs, so the default rule leaves them closed. When PeriHub finds a Unifying receiver it cannot open, the mouse page explains this and offers to install [`73-perihub-unifying.rules`](packaging/linux/73-perihub-unifying.rules), asking for your password, and can remove it from there. If Solaar is installed, its own rule already opens the receiver.

> [!WARNING]
> Linux cannot give this permission to PeriHub alone. With the rule installed, **every program running under your user account can read everything you type on the keyboards paired with a Unifying receiver**, passwords included, even while PeriHub is closed. Install it only if you want PeriHub to reach those devices and trust all the software you run.

PeriHub itself only reads the answers of the devices it asks, and drops everything else that arrives on that interface without storing, logging or sending it.

#### Optional: QMK keyboards

QMK keyboards have no USB ids PeriHub's rule could list, so each one needs a line of its own. When the system refuses PeriHub a QMK keyboard, the **QMK keyboards** page offers to add one to [`73-perihub-qmk.rules`](docs/protocols/qmk-via-vial.md#on-linux), asking for your password, and can remove it from there. PeriHub first reads, in `/sys`, the descriptor of each of the keyboard's interfaces, and the line opens only the one that holds the raw HID channel and nothing else: what you type arrives on another interface, which stays closed. If Vial's own rule is installed, PeriHub can already read Vial keyboards.

#### Optional: software macros

Software macros type and click through a virtual keyboard and mouse (`/dev/uinput`). Many gaming systems already allow it, and PeriHub tells you so on the **Buttons** and **Keys** pages. Otherwise it offers to install [`72-perihub-uinput.rules`](packaging/linux/72-perihub-uinput.rules) from there.

> [!WARNING]
> With this rule, **every program running under your user account can simulate a keyboard and a mouse**, and type or click anything as if it were you. Install it only if you want software macros and trust all the software you run.

</details>

## Using PeriHub

- **Keyboard → Lighting**: pick an effect. It applies at once and is remembered.
- **Keyboard → Keys**: click a key, choose its new function and press **Save to keyboard**. The layout under the keyboard's name is detected from the system; **Change** sets another one if it is wrong. **With SteelSeries key** changes what keys do while the SteelSeries key is held.
- **Mouse**: pick a profile at the top, then change DPI, buttons and lighting. Nothing is written until you press **Save to mouse**. DPI and lighting are previewed live; leaving the page brings the saved settings back.
- **G-Shift**: give "G-Shift" to a button. While you hold it, the other buttons do what the G-Shift tab says.

**Closing the window does not quit PeriHub.** It keeps running in the tray with much less memory, to animate the keyboard lighting and reapply it after a replug or a wake-up. To quit: **Quit** in the tray menu, or **Settings → Quit PeriHub**.

- **Windows 11** hides new tray icons behind the **^** arrow. To keep PeriHub visible: **Settings → Personalization → Taskbar → Other system tray icons → PeriHub**.
- **Autostart** can be turned on in Settings. On Hyprland it needs `xdg-desktop-autostart.target` (uwsm or systemd), or `exec-once = /path/to/perihub --hidden` in your configuration. For the tray icon you need a bar with a tray, such as Waybar or Noctalia.

## Safety

PeriHub never touches firmware. It uses the same settings commands as the official apps, with more safeguards:

- **Only known commands.** The code can send only commands that have been checked, and refuses the others before they reach the device. The command that restarts the Apex into its firmware updater cannot even be written. On Logitech mice only a short list of HID++ features is used, and a receiver's pairing commands are never sent. Corsair commands vary by model, including onboard DPI on the SCIMITAR RGB.
- **Untested devices are only read**, unless you use an [experimental feature](#experimental-features). A Logitech mouse whose memory format is untested is saved to only after the No warranty box, with the USB cable, and each save is undone unless you keep it.
- **Read-back depends on the device.** Some temporary lighting effects cannot be read back. Logitech onboard profiles are changed on top of their original bytes and read back byte by byte. The keyboard's key mapping is tried in RAM first and saved only if the read-back matches.
- **Logitech onboard profile backups** are kept in `~/.config/perihub/backups/` on Linux (`~/.var/app/io.github.hex_dump.perihub/config/perihub/backups/` in the Flatpak) and `%APPDATA%\perihub\backups\` on Windows. **Backups…** puts one back, writing only what differs.
- **Factory profiles are never written**: they are only read, to restore a profile.
- **Your key presses stay on your PC.** Reactive lighting and software macros read keys only while they need to, keep only which zone to light or which macro to start, and drop keys from other devices at once. Nothing you type is stored, logged or sent.
- **Offline configuration.** Reports and device requests can be posted to GitHub with your approval ([sign-in details](docs/github-app.md)). PeriHub also offers update checks. On Windows, and on Linux for the `.deb`, `.rpm`, AppImage and Flatpak, it asks GitHub for the latest version at start and once a day (you can turn this off). On Windows it installs an update only if you ask and its signature matches PeriHub's key; on Linux it only shows a notice with a link to the release page and installs nothing.

More: [how the release files are signed](CODE_SIGNING.md) · [reporting a security issue](SECURITY.md).

## Performance

| PeriHub 0.17.0 on Windows | |
|---|---|
| Download | **6.2 MB** installer |
| On disk | **24 MB** |
| In the tray | **3 MB** of memory |
| Window open | **44 MB** of memory |
| Background services, account, ads, telemetry | none |

These numbers are the median of seven runs on clean Windows virtual machines with no devices connected ([runs](https://github.com/hex-dump/perihub/actions/workflows/measure-windows.yml), 21 December 2026). Across the runs the open window used 40 to 49 MB, and the tray 2 to 3 MB. On a real Windows 11 PC with a keyboard and a mouse connected, PeriHub 0.8.2 used 4 MB of memory in the tray.

PeriHub is written in Rust and draws its window with WebView2, the web engine of Windows, instead of shipping its own browser. The engine runs only while the window is open. How these numbers were measured: [docs/development.md](docs/development.md#performance-measurements).

We do not publish numbers for G HUB or GG: we have not measured them on the same machine, and they support many more devices and features. To compare on your PC, run one app at a time and look at Task Manager → Processes. G HUB is a trademark of Logitech, SteelSeries GG of SteelSeries, iCUE of Corsair, Synapse of Razer; PeriHub is not affiliated with them.

## FAQ

<details>
<summary><b>Can I keep GG, G HUB or iCUE running?</b></summary>

No: quit them and turn off their autostart. G HUB, for example, takes control of the mouse when it starts and after every wake-up, so the mouse stops using its onboard profiles. PeriHub shows a warning while G HUB runs, and gives the mouse its profiles back when G HUB is closed.

</details>

<details>
<summary><b>Does this void my warranty?</b></summary>

PeriHub does not touch the firmware. It writes only settings (profiles, key mapping) that the official apps write too. Experimental features come with [no warranty](#experimental-features).

</details>

<details>
<summary><b>Why does the keyboard go back to the rainbow when PeriHub is closed?</b></summary>

The Apex 3 TKL does not store colors, with GG too. PeriHub reapplies them as soon as it sees the keyboard.

</details>

<details>
<summary><b>How do I undo a change?</b></summary>

**Backups…** on the mouse page or the keyboard's Keys page, then **Restore** on the newest backup. For factory settings: **Keys → Reset all to factory** on the keyboard, **Factory settings** on each mouse profile.

</details>

<details>
<summary><b>Something does not work: what should I attach to a bug report?</b></summary>

The log file: **Settings → Problems → Open log folder**. It records devices connecting, errors and updates, never your key presses or the apps you use.

</details>

<details>
<summary><b>Is PeriHub available in other languages?</b></summary>

The interface is in English. More languages are planned.

</details>

## Known limitations

- **Windows**: tested on a real Windows 11 PC (lighting, key remapping, mouse profiles and macros, app profiles, tray, autostart, updates, software macros). Creating software macros has been tried on Linux only.
- **Logitech G300**: reading and saving were confirmed by one user, on Windows ([issue #21](https://github.com/hex-dump/perihub/issues/21)). No G300 has been tried on Linux yet.
- **Logitech mice through a LIGHTSPEED receiver**: with a tested memory format PeriHub switches their profile and DPI level, and saves. Saving is supported on the models a tester confirmed (G502 LIGHTSPEED, G Pro X Superlight, G502 X Wireless and G305) and experimental on the others, with the 15-second undo on all of them. A G903 HERO was read through a receiver on Linux ([issue #22](https://github.com/hex-dump/perihub/issues/22)), and a G502 LIGHTSPEED on a POWERPLAY mat on Windows was read and saved to ([issues #4](https://github.com/hex-dump/perihub/issues/4) and [#28](https://github.com/hex-dump/perihub/issues/28)). Their buttons do not start software macros.
- **Devices on a Logi Bolt or Unifying receiver**, such as the MX Master 3S, are experimental: a tester set the DPI of an MX Master 3S For Business through a Logi Bolt receiver and put its own back ([issue #179](https://github.com/hex-dump/perihub/issues/179)). Each one gets a page with what it can do, its battery and DPI, and a test report. On devices without onboard memory the DPI can be changed, and on the MX mice also the wheel's ratchet (SmartShift), high-resolution scrolling and its direction, the thumb wheel's direction and what each button does (a tester confirmed a software action on the Gesture button, the thumb wheel set to volume and to zoom, going back to the mouse's own wheels and buttons, that closing PeriHub hands the controls back to the mouse, and that they were put back after the mouse was turned off and on or PeriHub was opened again): PeriHub sets them in the device's RAM, so the device forgets them when it is turned off or falls asleep, and PeriHub sets them again when it connects or wakes up (it checks every 10 seconds), while PeriHub is running. The Easy-Switch computer is shown, never switched. Other Logitech devices PeriHub does not know, also behind a LIGHTSPEED receiver, get a read-only page. Solaar and logiops may undo it: PeriHub says so when one of them runs. Bluetooth and the USB cable of these devices are not supported yet. On Linux the Unifying receivers need an [optional rule](#optional-unifying-receivers), because the typing of the keyboards paired with them goes through the same interface.
- **Corsair devices**: the SCIMITAR ELITE WIRELESS SE and SCIMITAR RGB have tester-confirmed support. Most other Corsair devices, including the K55 RGB lighting, remain experimental; the K70 RGB MK.2 is only read; the SCIMITAR RGB onboard DPI test did not check reconnect persistence. With more than one device on the same receiver, only the first one is shown, and the Slipstream V2 receiver is not recognized.
- **App profiles** work on Windows, and on Linux on Hyprland, KDE Plasma and GNOME only. They switch lighting and mouse profiles, not key mappings.
- **Software macros** on Linux skip characters the keyboard layout cannot type. On Windows many games ignore typed text, but not keys.
- **GameSense lighting** is experimental and off by default. Screen and vibration effects are unavailable. **Out of scope**: SteelSeries Sonar and Moments, G HUB Lua scripts.

## Help and contributing

<a href="https://perihub.eu/">Website</a> · <a href="docs/devices.md">Devices</a> · <a href="https://perihub.eu/tools.html">Browser tools</a> · <a href="https://github.com/hex-dump/perihub/discussions/categories/ideas">Ideas</a> · <a href="https://github.com/hex-dump/perihub/discussions">Discussions</a> · <a href="https://discord.gg/ZPCj57N6VP">Discord</a> · <a href="https://perihub.eu/press.html">Press kit</a>

- **Ideas and suggestions**: [Discussions → Ideas](https://github.com/hex-dump/perihub/discussions/categories/ideas), where others can vote for them and add to them.
- **Questions**: [Discussions → Q&A](https://github.com/hex-dump/perihub/discussions/categories/q-a).
- **Bugs**: a [bug report](https://github.com/hex-dump/perihub/issues/new?template=bug_report.yml) with your system, the device, what PeriHub showed and the log file.
- **Test reports and new devices** — [Send a report from PeriHub](#help-test-your-device) with your GitHub account.
- **Code**: the rules are in [CONTRIBUTING.md](CONTRIBUTING.md); how to build, test and find your way around the code is in [docs/development.md](docs/development.md).

### Support the project

If PeriHub helps you, you can [support my work](https://buymeacoffee.com/hexdump1) or [test a device you own](https://perihub.eu/help-test.html). Every feature stays free.

### Thank you

Most of the devices above work because their owners tried PeriHub on them. They have sent more than 90 [test reports](https://github.com/hex-dump/perihub/issues?q=is%3Aissue+label%3A%22test+report%22), and the tables link to the ones that confirmed a model. The code has its own [list of contributors](https://github.com/hex-dump/perihub/graphs/contributors).

## Credits and license

<details>
<summary><b>Where the protocols come from</b></summary>

- [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB): the Apex 8-zone lighting protocol. No code was copied.
- [libratbag](https://github.com/libratbag/libratbag) (MIT): Logitech HID++ 2.0, onboard profiles, the list of Logitech mice and the G300's format.
- [gorkemgun/apex-3-tkl](https://github.com/gorkemgun/apex-3-tkl) (MIT): the Apex 3 TKL key mapping.
- [ckb-next](https://github.com/ckb-next/ckb-next) and [OpenLinkHub](https://github.com/jurkovic-nikola/OpenLinkHub): Corsair's protocol, described in our own words in [docs/protocols/corsair-bragi.md](docs/protocols/corsair-bragi.md), and, with [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB), the older protocol of the K55 RGB and K70 RGB MK.2 in [docs/protocols/corsair-legacy.md](docs/protocols/corsair-legacy.md) and of the SCIMITAR RGB in [docs/protocols/corsair-legacy-mouse.md](docs/protocols/corsair-legacy-mouse.md). No code was copied.
- [libratbag](https://github.com/libratbag/libratbag) (MIT), and OpenRGB for each mouse's interface: the ASUS ROG and TUF mice and their protocol, in [docs/protocols/asus-rog.md](docs/protocols/asus-rog.md).
- [OpenRazer](https://github.com/openrazer/openrazer): the Razer mice and their protocol, described in our own words in [docs/protocols/razer-mice.md](docs/protocols/razer-mice.md). No code was copied.
- [libratbag](https://github.com/libratbag/libratbag) (MIT): the Glorious mice and their SinoWealth protocol, in [docs/protocols/sinowealth-glorious.md](docs/protocols/sinowealth-glorious.md), the Logitech G600, in [docs/protocols/logitech-g600.md](docs/protocols/logitech-g600.md), and the Roccat Kone mice, in [docs/protocols/roccat-kone.md](docs/protocols/roccat-kone.md).
- [pulsar-mouse-linux](https://github.com/packerlschupfer/pulsar-mouse-linux) (MIT): the Pulsar mice and their Sonix protocol, in [docs/protocols/pulsar-sonix.md](docs/protocols/pulsar-sonix.md), and with [lamzu-cfg](https://github.com/LeadSun/lamzu-cfg) (MIT) the CrazyLight and Lamzu mice, in [docs/protocols/nordic-mice.md](docs/protocols/nordic-mice.md), with what each USB interface carries from [Pulsar-X3-Web-Config](https://github.com/santoshpanna/Pulsar-X3-Web-Config) (MIT).
- [rivalcfg](https://github.com/flozz/rivalcfg) (WTFPL): the SteelSeries mice, their commands and the reports its tests expect, in [docs/protocols/steelseries-mice.md](docs/protocols/steelseries-mice.md).
- [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB)'s Apex controller (GPL-2.0-or-later) and [apex-tux](https://github.com/not-jan/apex-tux) (Unlicense): the SteelSeries Apex Pro, Apex 7, Apex 7 TKL and Apex 5, their commands, and the picture of their display, described in our own words in [docs/protocols/steelseries-apex.md](docs/protocols/steelseries-apex.md). No code was copied.
- The USB captures of Cooler Master's app attached to [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB)'s device requests: the Cooler Master mice's lighting, described in our own words in [docs/protocols/coolermaster-mm.md](docs/protocols/coolermaster-mm.md). No code was copied.
- [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB)'s EVGA drivers: the EVGA X12 and X20 lighting, described in our own words in [docs/protocols/evga-mice.md](docs/protocols/evga-mice.md). No code was copied.
- [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB)'s EVision controllers and [OpenEVision](https://github.com/iefedev/OpenEVision) (both GPL-2.0): the EVision keyboards' lighting, key table and ids, described in our own words in [docs/protocols/evision.md](docs/protocols/evision.md). No code was copied.
- [hideck](https://github.com/darel919/hideck) (MIT) and [T-Dagger Lighting Control Panel](https://github.com/OBSTar-debug/T-Dagger-Lighting-Control-Panel) (Unlicense), with [mk-star-61-rgb](https://github.com/JanGunar/mk-star-61-rgb) and [nk68_ctl](https://github.com/ehfz/nk68_ctl) (MIT): the lighting report of the SinoWealth keyboards, described in our own words in [docs/protocols/sinowealth-keyboards.md](docs/protocols/sinowealth-keyboards.md). No code was copied.
- [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) and [g810-led](https://github.com/MatMoul/g810-led) (facts only, no code), with [G213Colors](https://github.com/SebiTimeWaster/G213Colors) (MIT) and [gdevd](https://github.com/R1tschY/gdevd) (MIT): the Logitech G213 Prodigy's lighting, described in our own words in [docs/protocols/logitech-g213.md](docs/protocols/logitech-g213.md).
- The USB recordings of [OpenMouse](https://github.com/OpenMouse-Project/mouse-protocol) (AGPL-3.0): the mice behind the SinoWealth receiver, described in our own words in [docs/protocols/sinowealth-receiver.md](docs/protocols/sinowealth-receiver.md). No code was copied.
- [attack-shark-x11-driver](https://github.com/HarukaYamamoto0/attack-shark-x11-driver), [attack-shark-x11-windows](https://github.com/omarbhl/attack-shark-x11-windows), [OpenSharkX11](https://github.com/clevim/OpenSharkX11) and [mouse-battery-tray](https://github.com/incconutwo/mouse-battery-tray) (MIT): the Attack Shark X11, from their USB recordings and tests on the mouse, described in our own words in [docs/protocols/attack-shark-x11.md](docs/protocols/attack-shark-x11.md). No code was copied.
- [QMK](https://github.com/qmk/qmk_firmware) and [Vial](https://github.com/vial-kb/vial-qmk): the VIA and Vial protocols and how QMK keyboards present their raw HID channel, described in our own words in [docs/protocols/qmk-via-vial.md](docs/protocols/qmk-via-vial.md). No code was copied.

</details>

The notices of the projects PeriHub takes code or data from are in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md), which comes with every package.

PeriHub is released under the [MIT license](LICENSE). It is not affiliated with SteelSeries, Logitech, Corsair, ASUS, Razer, Glorious, Roccat, Pulsar, Lamzu, Cooler Master, EVGA, EVision, Wraith, Artery, YJX, SinoWealth, MCHOSE or Attack Shark; product names belong to their owners and are used only to describe compatibility.
