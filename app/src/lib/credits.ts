// Who PeriHub takes code, data or facts from. THIRD-PARTY-NOTICES.md is the full text that goes with
// every package, with the license texts; this is what the Credits dialog in Settings shows, so
// every project listed there is listed here too (credits.test.ts checks it).

import { t } from "./i18n/index.svelte";

export interface Credit {
  name: string;
  /** Where the project lives. Shown as text: the app has no way to open a website. */
  link: string;
  /** The license's name, as the project gives it, with how PeriHub uses it when that matters. */
  license: string;
  /** Copyright lines the license asks to keep with every copy. */
  copyright?: string[];
  /** What PeriHub takes from it, one line each. */
  notes: string[];
}

export interface CreditGroup {
  id: string;
  title: string;
  intro?: string;
  credits: Credit[];
}

/** Said under the group of tools downloaded at run time, as in THIRD-PARTY-NOTICES.md. */
export const RUNTIME_ONLY = () => t("dialogs.credits.runtimeOnly");

/** Said under the facts-only group, as in THIRD-PARTY-NOTICES.md. */
export const FACTS_ONLY = () => t("dialogs.credits.factsOnly");

export const NOT_AFFILIATED = () => t("dialogs.credits.notAffiliated");

export const OWN_LICENSE = () => t("dialogs.credits.ownLicense");

export const NOTICES_FILE = () => t("dialogs.credits.noticesFile");

const NO_CODE = "No code was copied.";

export const creditGroups: CreditGroup[] = [
  {
    id: "taken",
    get title() {
      return t("dialogs.credits.taken.title");
    },
    get intro() {
      return t("dialogs.credits.taken.intro");
    },
    credits: [
      {
        name: "libratbag",
        link: "https://github.com/libratbag/libratbag",
        license: "MIT license",
        copyright: [
          "Copyright © 2015-2017 Red Hat, Inc.",
          "Copyright © 2015 David Herrmann <dh.herrmann@gmail.com>",
          "Copyright (C) 2021 Kyoken, kyoken@kyoken.ninja",
          "Copyright © 2020 Marian Beermann",
          "Copyright © 2018 Thomas Hindoe Paaboel Andersen",
          "Copyright © 2021 Alexandre Laurent",
        ],
        notes: [
          "The list of Logitech mice and their HID++ details, and the Logitech G300's profile format.",
          "The Logitech G604's ids (data/devices/logitech-g604.device) and the answers of a real G604 that its issue #1477 holds (docs/protocols/logitech-onboard-profiles.md).",
          "The ASUS ROG and TUF mouse table and the ASUS protocol (Copyright (C) 2021 Kyoken, plus firmware logs in issues #1524, #1674 and #1683 and SEPARATE_XY_DPI/DPI_COLORS notes in pull requests #1880 and #1938), rewritten in Rust (docs/protocols/asus-rog.md).",
          "The Glorious mouse table and the SinoWealth protocol (Copyright © 2020 Marian Beermann), rewritten in Rust (docs/protocols/sinowealth-glorious.md).",
          "The Logitech G600's profile format (Copyright © 2018 Thomas Hindoe Paaboel Andersen), rewritten in Rust (docs/protocols/logitech-g600.md).",
          "The Roccat Kone Pure, Kone XTD and Kone EMP settings (Copyright © 2015 Red Hat, Inc., and Copyright © 2021 Alexandre Laurent), read in Rust (docs/protocols/roccat-kone.md).",
          "The HID++ 1.0 registers, memory pages and profile layouts of the Logitech G9, G9x, G500, G500s, G700 and G700s (Copyright © 2015-2017 Red Hat, Inc.), rewritten in Rust (docs/protocols/logitech-hidpp10.md).",
          "That the Logitech G815 (046d:c33f, data/devices/logitech-g815.device) is a HID++ 2.0 keyboard with no device index of its own (docs/protocols/logitech-keyboard-lighting.md).",
          "The extended DPI (0x2202) and polling rate (0x8061) features and the layout of Logitech profile format 7, from libratbag's open pull requests #1676 (Nathan Rossi) and #1806 (nt-slug), contributed under the project's MIT license (docs/protocols/logitech-onboard-profiles.md).",
          "The time the Attack Shark X11 needs between two writes and its debounce range, from the notes of the tester of the open pull request #1822 (docs/protocols/attack-shark-x11.md).",
          "The functions of the HID++ 2.0 RGB effects feature 0x8071 and the layout of its zone and effect information (docs/protocols/logitech-keyboard-lighting.md); that Logitech profile format 4 has the layout of formats 2 and 3 (issue #774, pull request #777), the 0x8071 zones of a G903 HERO (pull request #778), and how it ties a profile's LED blocks to the lighting zones (docs/protocols/logitech-onboard-profiles.md).",
        ],
      },
      {
        name: "claws-mouse-linux",
        link: "https://github.com/naevui/claws-mouse-linux",
        license: "MIT license",
        copyright: ["Copyright (c) 2026 tuxdevv"],
        notes: ["(commit ed9e0e9) How the mice on the YJX receiver take their reports, the version and settings commands and the layout of the settings (docs/protocols/yjx-mice.md)."],
      },
      {
        name: "Phosphor Icons",
        link: "https://github.com/phosphor-icons/core",
        license: "MIT license",
        copyright: ["Copyright (c) 2023 Phosphor Icons"],
        notes: ["The \"Flask\" icon (regular weight, @phosphor-icons/core 2.1.1), unaltered, for the experimental state."],
      },
      {
        name: "EWEADN-GS02-Pro-Control",
        link: "https://github.com/mimuruu/EWEADN-GS02-Pro-Control",
        license: "MIT license",
        copyright: ["Copyright (c) 2026 yudhis"],
        notes: ["(commit f31692d) That some mice of the YJX platform number their reports (f0), the bytes of the reads sent with it, and the battery command (docs/protocols/yjx-mice.md)."],
      },
      {
        name: "attack-shark-x11-driver",
        link: "https://github.com/HarukaYamamoto0/attack-shark-x11-driver",
        license: "MIT license",
        copyright: ["Copyright (c) 2026 HarukaYamamoto0"],
        notes: ["(commit 247eda6) The report descriptors of the Attack Shark X11, how its reports are asked for and answered, and what its recordings of the official software and its author's tests show of the DPI, lighting, polling rate, profile and button reports (docs/protocols/attack-shark-x11.md)."],
      },
      {
        name: "attack-shark-x11-windows",
        link: "https://github.com/omarbhl/attack-shark-x11-windows",
        license: "MIT license",
        copyright: ["Copyright (c) 2026 omarbhl"],
        notes: ["(commit 2ce5a58) Its author's tests on an Attack Shark X11: that its settings can be read back, which changes hold, how a lost answer is settled, and the bytes the mouse answered (docs/protocols/attack-shark-x11.md)."],
      },
      {
        name: "OpenSharkX11",
        link: "https://github.com/clevim/OpenSharkX11",
        license: "MIT license",
        copyright: ["Copyright (c) 2026 Clevs"],
        notes: ["(commit 7a4c5d3) Its tests of the Attack Shark X11's lighting modes and speed, of the colours of the DPI levels, and of a report that must not be sent (docs/protocols/attack-shark-x11.md)."],
      },
      {
        name: "mouse-battery-tray",
        link: "https://github.com/incconutwo/mouse-battery-tray",
        license: "MIT license",
        copyright: ["Copyright (c) 2026 incconu_two"],
        notes: ["(commit c1c6059) Which USB ids belong to which Attack Shark mice, and that several of them share the receiver's id (docs/protocols/attack-shark-x11.md)."],
      },
      {
        name: "AulaControl",
        link: "https://github.com/sgtflixy/AulaControl",
        license: "Apache License 2.0",
        copyright: [],
        notes: ["(commit 9a526ee) The configuration collection, report and commands of the AULA WIN60 HE, which the Wraith W60 shares, and how its model and lighting are read, and the frame that sets the lighting, from its captures of the vendor's page (docs/protocols/wraith-he.md). No code was copied."],
      },
      {
        name: "G213Colors",
        link: "https://github.com/SebiTimeWaster/G213Colors",
        license: "MIT license",
        copyright: ["Copyright (c) 2016, 2017 TimeWaster"],
        notes: [
          "(commit 369daa2) The byte layouts of the Logitech G213's fixed colour, breathing and colour cycle commands, which its author captured from the official software, that the keyboard's answer is read after each command, that the keyboard does not keep what is sent, and the range of the times (docs/protocols/logitech-g213.md).",
        ],
      },
      {
        name: "gdevd",
        link: "https://github.com/R1tschY/gdevd",
        license: "MIT or Apache-2.0, taken under MIT",
        copyright: ["Copyright (c) 2016-2019 Sergio Benitez"],
        notes: [
          "(commit 60fcfc3) The Logitech G213's brightness byte, the layout of its wave command and the wave directions, and the command that switches its startup effect (docs/protocols/logitech-g213.md).",
        ],
      },
      {
        name: "apex-3-tkl (gorkemgun)",
        link: "https://github.com/gorkemgun/apex-3-tkl",
        license: "MIT license",
        copyright: ["Copyright (c) 2026 gorkemgun"],
        notes: ["The SteelSeries Apex 3 TKL key mapping."],
      },
      {
        name: "pulsar-mouse-linux",
        link: "https://github.com/packerlschupfer/pulsar-mouse-linux",
        license: "MIT license",
        copyright: ["Copyright (c) 2026 Packerlschupfer"],
        notes: [
          "Commit 037cefe: the Pulsar mice on their cable, their USB ids, profiles and DPI ranges, and the Sonix protocol, rewritten in Rust (docs/protocols/pulsar-sonix.md).",
          "The CrazyLight mice's protocol, rewritten in Rust (docs/protocols/nordic-mice.md).",
        ],
      },
      {
        name: "Pulsar-X3-Web-Config",
        link: "https://github.com/santoshpanna/Pulsar-X3-Web-Config",
        license: "MIT license",
        copyright: ["Copyright (c) 2026 Santosh Panna"],
        notes: ["What each USB interface of the Pulsar mice carries, from its protocol notes. Nothing else was taken from it."],
      },
      {
        name: "lamzu-cfg",
        link: "https://github.com/LeadSun/lamzu-cfg",
        license: "MIT or Apache-2.0, taken under MIT",
        copyright: ["Copyright (c) 2024 Contributors of Project lamzu-cfg"],
        notes: [
          "Commit 51c0879: the Lamzu Atlantis's USB ids, frames, checksum and addresses, read in Rust (docs/protocols/nordic-mice.md).",
        ],
      },
      {
        name: "rivalcfg",
        link: "https://github.com/flozz/rivalcfg",
        license: "WTFPL, which asks for nothing: credited out of courtesy",
        copyright: ["Copyright (C) 2004 Sam Hocevar <sam@hocevar.net>"],
        notes: [
          "Commit 779ea52: the SteelSeries mouse table and commands, and the reports its tests expect.",
        ],
      },
    ],
  },
  {
    id: "facts",
    get title() {
      return t("dialogs.credits.facts.title");
    },
    get intro() {
      return FACTS_ONLY();
    },
    credits: [
      {
        name: "Logitech G815 guide",
        link: "https://www.logitech.com/assets/65841/g815-lightsync-rgb-mechanical-gaming-keyboard.pdf",
        license: "proprietary",
        notes: ["Physical controls on the keyboard preview. No artwork was copied. " + NO_CODE],
      },
      {
        name: "OpenRGB",
        link: "https://gitlab.com/CalcProgrammer1/OpenRGB",
        license: "GPL-2.0-or-later",
        notes: [
          "The Apex 8-zone lighting protocol, the interface and usage page of each ASUS mouse's configuration collection, the 12 00 firmware version byte offsets across wired and wireless ASUS generations, and for the Glorious mice the usage page of theirs, how their reports are split over collections on Windows, and that a reading right after a write is incomplete, and the interface and usage page of the Logitech G600's, and the name and USB id of a white Corsair K70 PRO MINI WIRELESS and of the black and white K60 RGB PRO TKL and open merge request 3216 (f7021c65) for the wired K65 PLUS WIRELESS lighting resource 0x22 and interleaved format (docs/protocols/corsair-bragi.md), and the values of the Corsair keyboards' physical layout property and how it reads a Logitech keyboard's layout code (docs/protocols/keyboard-layouts.md), and the Logitech G213's USB id, the collection that takes its lighting commands, its five lighting areas, the bytes of its lighting commands and that its answer is read after each (docs/protocols/logitech-g213.md), and that the Logitech G815's HID++ collections are on interface 1, usage page ff43, usages 0602 (20-byte reports) and 0604 (64-byte reports) (docs/protocols/logitech-usb-hidpp.md), and the Corsair K55 RGB's interface and usage page, its zone lighting packet and the feature report fallback of its identification, and the K70 RGB MK.2's interface, usage page, layout values and late first answer (docs/protocols/corsair-legacy.md), and the Corsair SCIMITAR RGB's, HARPOON RGB's and SCIMITAR PRO RGB's interface, usage page and legacy controller detection, the SCIMITAR RGB's lighting switch and the SCIMITAR PRO RGB's side-button lockup note in issue #580 (docs/protocols/corsair-legacy-mouse.md), and the ids and interfaces of the ASUS mice libratbag does not have (docs/protocols/asus-rog.md), and (commit be4e3c0) the SinoWealth 258a:010c 520-byte feature report 0x06, identification command and model ID byte table (docs/protocols/sinowealth-keyboard-10c.md). " + NO_CODE,
        ],
      },
      {
        name: "aula-rgb-controller",
        link: "https://github.com/veysiemrah/aula-rgb-controller",
        license: "GPL-3.0",
        notes: [
          "(commit 3d73b1b, tools/protocol_notes.md) Its USB capture of an AULA F87 TK (258a:010c): the GET_REPORT answer to 06 82 01 00 01 00 06 is 14 bytes long with bytes 0-6 echoing the query (docs/protocols/sinowealth-keyboard-10c.md). " + NO_CODE,
        ],
      },
      {
        name: "g810-led",
        link: "https://github.com/MatMoul/g810-led",
        license: "GPL-3.0",
        notes: [
          "(commit efa3c35) The same lighting commands as sent to the Logitech G213: the numbers of the effect groups and of the wave variants, that the keyboard needs no \"commit\", and the byte of an effect that stores it (docs/protocols/logitech-g213.md). " + NO_CODE,
          "For the G PRO (046d:c339, the PRO K/DA's id): the feature indexes it sends to, the per-key packet and its \"commit\", the effect packet with its storage byte, and the startup effect (docs/protocols/logitech-pro-kda.md). " + NO_CODE,
          "For the G910 Orion Spectrum (046d:c335): the 0x0f and 0x10 feature indexes, the commit and startup mode packets, that it addresses indicators at 0x0c (left out because 0x0c is DFU control on c335), and issues #45, #52, #63 and #64 documenting firmware hangs on back-to-back writes without waiting (docs/protocols/logitech-g910.md). " + NO_CODE,
          "For the Logitech G815: that it is driven on its USB interface 1, the zones it lights and the order of their effects, that its lights go to the host through the mode of its onboard profiles and the claim of 0x8071, and that its G keys are diverted with 0x8010 (docs/protocols/logitech-keyboard-lighting.md). " + NO_CODE,
          "Its list of keyboard ids: the G512, G513, G610, G810 and both G910 ids (docs/protocols/logitech-usb-hidpp.md). " + NO_CODE,
        ],
      },
      {
        name: "keyleds",
        link: "https://github.com/keyleds/keyleds",
        license: "GPL-3.0",
        notes: [
          "(commit 1713616) For the G910 Orion Spectrum (046d:c335): the 0x8080 block types, issue #15 (empty key blocks), and issue #17 (media keys are on/off only, logo and badge follow the logo zone, and Game and Light are not RGB-capable) (docs/protocols/logitech-g910.md). " + NO_CODE,
        ],
      },
      {
        name: "OpenRGB, Logitech HID++ 2.0 controller (Controllers/LogitechController/LogitechHIDPP20Controller)",
        link: "https://gitlab.com/CalcProgrammer1/OpenRGB",
        license: "GPL-2.0-or-later",
        notes: [
          "Master of 2026-11 and its merge requests 3360, 3485, 3547 and 3761: the read functions of HID++ 0x8080 and its key types, that its colours go out as very long reports on a collection of their own, that each write is answered, the keys of the G PRO, that these keyboards ignore the intensity of an effect, and that 0x8070's effect info gives the effect's default period (docs/protocols/logitech-pro-kda.md, docs/protocols/logitech-g910.md). " + NO_CODE,
        ],
      },
      {
        name: "OpenRGB, issues 1782 and 2305",
        link: "https://gitlab.com/CalcProgrammer1/OpenRGB",
        license: "GPL-2.0-or-later",
        notes: [
          "The USB captures of Cooler Master's app that users attached there, read as data, and which product ids form the Cooler Master mouse family (docs/protocols/coolermaster-mm.md). " + NO_CODE,
        ],
      },
      {
        name: "OpenRGB, EVGA drivers (Controllers/EVGAUSBController)",
        link: "https://gitlab.com/CalcProgrammer1/OpenRGB",
        license: "GPL-2.0-or-later",
        notes: [
          "The EVGA X12 and X20 USB ids, interfaces and lighting reports (docs/protocols/evga-mice.md). " + NO_CODE,
        ],
      },
      {
        name: "OpenRGB, SteelSeries Apex controller (Controllers/SteelSeriesController)",
        link: "https://gitlab.com/CalcProgrammer1/OpenRGB",
        license: "GPL-2.0-or-later",
        notes: [
          "Commits 6b681e3c and e4ed1f93: the USB ids and interface of the Apex Pro, Apex 7, Apex 7 TKL, Apex 5 and Apex 9 TKL, the report sizes, the firmware, brightness, colour, Gen 3 initialisation and back-to-the-keyboard's-own-lighting commands, the firmware threshold, their answers, and the keys of the colour frame (docs/protocols/steelseries-apex.md). " + NO_CODE,
          "Commit be4e3c0f (SteelSeriesApexTZoneController): the full-size Apex 3 (1038:161a) USB id, interface number, 33-byte output report size, 10 zones, brightness range, and colour/brightness/save command bytes (docs/protocols/steelseries-apex-3.md). " + NO_CODE,
        ],
      },
      {
        name: "apex-tux",
        link: "https://github.com/not-jan/apex-tux",
        license: "Unlicense",
        notes: [
          "Commit d0911fe: the picture the display of the Apex Pro, Apex 7 and Apex 5 takes (128 x 40 pixels, one bit each) and the feature report it is sent in (docs/protocols/steelseries-apex.md). Public domain, credited although nothing requires it. " + NO_CODE,
        ],
      },
      {
        name: "OpenRGB, EVision keyboard controllers (Controllers/EVisionKeyboardController)",
        link: "https://gitlab.com/CalcProgrammer1/OpenRGB",
        license: "GPL-2.0-or-later",
        notes: [
          "Commit 91714d1: the EVision keyboards' USB ids, interface and usage page, report format and checksum, the configuration read and write commands, the lighting header and its modes, and the layout of the newer controller's profiles; commit 6b681e3: the older controller's colours per key (126 LEDs, their map, 54 bytes per request) (docs/protocols/evision.md). " + NO_CODE,
        ],
      },
      {
        name: "OpenEVision",
        link: "https://github.com/iefedev/OpenEVision",
        license: "GPL-2.0",
        notes: [
          "Commit 1cca304: what it checked on a 320f:505b: the reads and writes of the configuration memory, the layout of the lighting header and of the key table, the regions it never writes, and that every program with the collection open receives every answer; in app/Device, how it reads and writes the colours per key and the key table, what a key may be set to, and which key each LED is on its keyboard (docs/protocols/evision.md). " + NO_CODE,
        ],
      },
      {
        name: "Linux kernel",
        link: "https://github.com/torvalds/linux",
        license: "GPL-2.0",
        notes: [
          "That the Roccat Kone mice are configured through their boot mouse interface (drivers/hid/hid-roccat-konepure.c, hid-roccat-koneplus.c), and the product ids of the Logitech receivers (drivers/hid/hid-logitech-dj.c), and how a HID++ 2.0 request and an error answer are laid out (drivers/hid/hid-logitech-hidpp.c, docs/protocols/logitech-g213.md). " + NO_CODE,
        ],
      },
      {
        name: "Solaar",
        link: "https://github.com/pwr-Solaar/Solaar",
        license: "GPL-2.0",
        notes: [
          "The Logitech receiver ids, and how it reads and writes onboard profile lists and button entries and every profile format up to 5 with one layout, compared with libratbag's (docs/protocols/logitech-onboard-profiles.md); that a Logitech device on Bluetooth Low Energy is asked on device index 0xFF and may answer on 0x00 (same page); that the Logitech G9, G9x, G500, G500s, G700 and G700s speak HID++ 1.0 on USB interface 1, and how it codes the DPI of the G9 and G9x (docs/protocols/logitech-hidpp10.md); how it reads a Logitech keyboard's layout code, HID++ 0x4540 (docs/protocols/keyboard-layouts.md); what the HID++ 2.0 root feature answers (docs/protocols/logitech-g213.md); the names of the HID++ 2.0 features of the PRO K/DA, and how it reads and sets 0x40a2, 0x8060 and the effect of a 0x8070 zone (docs/protocols/logitech-pro-kda.md); the bytes of the HID++ 2.0 backlight (0x1982) and Easy-Switch (0x1814) reads; the version 4 backlight change in its issue 3248 and pull request 3399 (docs/protocols/logitech-keyboard-state.md); the functions and replies of the HID++ 2.0 lighting features 0x8040, 0x8071, 0x8081 and 0x4540, how a program takes a keyboard's lights over and gives them back, and the G HUB captures and hardware tests in its pull request 3149 (docs/protocols/logitech-keyboard-lighting.md); the functions and replies of the HID++ 2.0 features of the MX mice' wheels, buttons and Easy-Switch, 0x2110/0x2111, 0x2121, 0x2150, 0x1b04 and 0x1814, including control names, diversion flags and the notifications of a gesture button and of the thumb wheel (docs/protocols/logitech-mouse-controls.md). " + NO_CODE,
        ],
      },
      {
        name: "logi-ghub-linux",
        link: "https://github.com/theo-antonescu/logi-ghub-linux",
        license: "GPL-2.0",
        notes: [
          "Its notes of a USB capture of Logitech G HUB on a G915 X and of its tests on a G915 X LS TKL: host mode through 0x8101, the 0x8071 claim with both activity notices, and the light timers G HUB writes (docs/protocols/logitech-keyboard-lighting.md). " + NO_CODE,
        ],
      },
      {
        name: "logirgb",
        link: "https://github.com/mevdschee/logirgb",
        license: "MIT",
        notes: [
          "Its copy of Logitech's public HID++ 2.0 feature specifications \"x8071 – RGB Effects\", \"x8081 – Per-Key Lighting\" and \"x8040 – Brightness Control\": the byte layouts of the effects, power modes, activity notices and per-key colours (docs/protocols/logitech-keyboard-lighting.md). " + NO_CODE,
          "From the same copy, \"x8070 - Color LED Effects\" version 7, \"x8060 - Report Rate\", \"x4522 - Disable Keys By Usage\" and \"x40A2 Fn Inversion\": the functions, parameters and persistence bytes PeriHub sends to the PRO K/DA and G910 Orion Spectrum (docs/protocols/logitech-pro-kda.md, docs/protocols/logitech-g910.md). " + NO_CODE,
          "Its research notes on 0x8100: which LED block of a profile drove which zone in its tests on a G502 SE HERO (docs/protocols/logitech-onboard-profiles.md). " + NO_CODE,
        ],
      },
      {
        name: "libhidpp",
        link: "https://github.com/cvuchener/hidpp",
        license: "GPL-3.0",
        notes: [
          "The Logitech profile formats it documents (1 to 3) and the names it gives the two LED blocks of a profile, logo and side (docs/protocols/logitech-onboard-profiles.md). " + NO_CODE,
        ],
      },
      {
        name: "linuxhw/LsUSB",
        link: "https://github.com/linuxhw/LsUSB",
        license: "Dumps read as data",
        notes: ["Which interfaces the Logitech G600 and the Roccat Kone mice have, from its lsusb -v dumps. " + NO_CODE],
      },
      {
        name: "OpenRazer",
        link: "https://github.com/openrazer/openrazer",
        license: "GPL-2.0",
        notes: [
          "The Razer report layout and commands, and per mouse its USB interface, transaction ids, maximum DPI, lights with a brightness and custom frame width, read as text by tools/openrazer_facts.py (docs/protocols/razer-mice.md); per keyboard its USB interface, waits and transaction ids, and the battery, charging, brightness and game mode reads, read as text by the same tool, and for the keyboards PeriHub changes (the BlackWidow V4 Mini HyperSpeed, the BlackWidow V3 and V4 families, the Huntsman, the Ornata V3, the Cynosa V2, the BlackWidow 2019 and Elite, the Cynosa Chroma, the DeathStalker V2 family, the Ornata Chroma and V2, and the Tartarus V2 keypad) also the commands that change the brightness, the game mode and the macro light, those that set its lighting effects (with their values, speeds, storage, transaction ids and the effects each keyboard has) and draw a custom frame, and the size of its matrix (docs/protocols/razer-keyboards.md); the keyboard layout read and its region codes (docs/protocols/keyboard-layouts.md). " + NO_CODE,
        ],
      },
      {
        name: "OpenMouse mouse-protocol",
        link: "https://github.com/OpenMouse-Project/mouse-protocol",
        license: "AGPL-3.0",
        notes: [
          "The battery request of the YJX mice and where their settings hold the lift-off distance (docs/protocols/yjx-mice.md). From its recordings of a Redragon M690 PRO and a Cosmic Byte Kilonova 3335IC: the reads of the SinoWealth receiver 258a:002f and the layout of the settings of those two mice (docs/protocols/sinowealth-receiver.md). From its recordings of an MCHOSE L7 Pro+ (captures/mchose-l7-pro-plus): how the requests and answers of the MCHOSE receiver are laid out and the reads of the ids, firmware versions and settings (docs/protocols/mchose-mice.md). Its device tables, to find ids PeriHub was missing, what it says about the lighting zone of the ROG Harpe Ace Mini and the DPI levels of the ROG Gladius II Core, and its real-hardware confirmations of ASUS 12 00 firmware bytes and 12 07 battery/charging bytes (docs/protocols/asus-rog.md). " + NO_CODE,
        ],
      },
      {
        name: "hideck",
        link: "https://github.com/darel919/hideck",
        license: "MIT",
        notes: [
          "The lighting report of the SinoWealth keyboards 258a:013b, its effect, speed and brightness bytes and its fixed bytes, as seen on an AJAZZ AK820 (docs/protocols/sinowealth-keyboards.md). " + NO_CODE,
        ],
      },
      {
        name: "T-Dagger Lighting Control Panel",
        link: "https://github.com/OBSTar-debug/T-Dagger-Lighting-Control-Panel",
        license: "Unlicense",
        notes: [
          "The same lighting report, read before and after each change on a T-Dagger Bora Lite (docs/protocols/sinowealth-keyboards.md). " + NO_CODE,
        ],
      },
      {
        name: "mk-star-61-rgb",
        link: "https://github.com/JanGunar/mk-star-61-rgb",
        license: "no license given",
        notes: [
          "The effect, speed and brightness bytes of the same report on an MK Star 61 (docs/protocols/sinowealth-keyboards.md). " + NO_CODE,
        ],
      },
      {
        name: "nk68_ctl",
        link: "https://github.com/ehfz/nk68_ctl",
        license: "MIT",
        notes: [
          "That the NK68, with the same USB id, has the effect and speed in another order (docs/protocols/sinowealth-keyboards.md). " + NO_CODE,
        ],
      },
      {
        name: "G-Helper",
        link: "https://github.com/seerge/g-helper",
        license: "GPL-3.0",
        notes: [
          "For ASUS mice: how many DPI levels, profiles and lighting zones each has, its DPI range and step, the top of its brightness, its interface (including interface 0 on 0b05:1c56/1c57 and the hardware test in issue #5723), which are editions of another mouse, which keep separate X and Y DPI with a colour per level, and the 12 07 battery and charging query format (docs/protocols/asus-rog.md). " + NO_CODE,
        ],
      },
      {
        name: "ckb-next",
        link: "https://github.com/ckb-next/ckb-next",
        license: "GPL-2.0-only",
        notes: [
          "Corsair's Bragi protocol (lighting, mouse DPI properties 0x21/0x22 and limits, polling rate codes 1–7; docs/protocols/corsair-bragi.md), and the keyboards' physical layout property (docs/protocols/keyboard-layouts.md). With its corsair-protocol notes (CC BY-SA 4.0, facts only): the older protocol of the Corsair K55 RGB, its identification, switches and zone colours, and of the K70 RGB MK.2, its identification with the physical layout (docs/protocols/corsair-legacy.md), and of the Corsair SCIMITAR RGB, HARPOON RGB and SCIMITAR PRO RGB (including USES_FILE_HWSAVE), their legacy mouse classification, DPI settings and colour packet (docs/protocols/corsair-legacy-mouse.md). " + NO_CODE,
        ],
      },
      {
        name: "OpenLinkHub",
        link: "https://github.com/jurkovic-nikola/OpenLinkHub",
        license: "GPL-3.0",
        notes: [
          "Corsair's Bragi protocol: HID interfaces, keep-alive, LED counts, keyboard lighting resources (such as 0x22 on the K65 PLUS WIRELESS), mouse DPI properties (0x20 vs 0x21/0x22) and per-model DPI ranges, polling rate codes (1–7), USB reconnect and receiver limits, and non-Bragi SABRE V2 PRO distinction (docs/protocols/corsair-bragi.md). " + NO_CODE,
        ],
      },
      {
        name: "Xauno/OpenRGB-K70-PRO-TKL",
        link: "https://github.com/Xauno/OpenRGB-K70-PRO-TKL",
        license: "GPL-2.0",
        notes: [
          "An unofficial change to OpenRGB: how much lighting data a Corsair K70 PRO TKL took, and which key each LED is (docs/protocols/corsair-bragi.md). " + NO_CODE,
        ],
      },
      {
        name: "kytos22/SPM",
        link: "https://github.com/kytos22/SPM",
        license: "AGPL-3.0",
        notes: [
          "What its USB captures of iCUE show of the Corsair K70 PRO TKL's lighting: the resource, the start of the data and its length (docs/protocols/corsair-bragi.md). " + NO_CODE,
        ],
      },
      {
        name: "QMK",
        link: "https://github.com/qmk/qmk_firmware",
        license: "GPL-2.0-or-later",
        notes: [
          "The VIA and Vial commands, the lighting values and VialRGB's effect ids, the raw HID collection and interface of QMK keyboards, and the serial numbers Vial uses to find its keyboards (docs/protocols/qmk-via-vial.md). " + NO_CODE,
        ],
      },
      {
        name: "vial-qmk",
        link: "https://github.com/vial-kb/vial-qmk",
        license: "GPL-2.0",
        notes: [
          "The VIA and Vial commands, the lighting values and VialRGB's effect ids, the raw HID collection and interface of QMK keyboards, and the serial numbers Vial uses to find its keyboards (docs/protocols/qmk-via-vial.md). " + NO_CODE,
        ],
      },
      {
        name: "vial-gui",
        link: "https://github.com/vial-kb/vial-gui",
        license: "GPL-2.0",
        notes: [
          "The VIA and Vial commands, the lighting values and VialRGB's effect ids, the raw HID collection and interface of QMK keyboards, and the serial numbers Vial uses to find its keyboards (docs/protocols/qmk-via-vial.md). " + NO_CODE,
        ],
      },
    ],
  },
  {
    id: "runtime",
    get title() {
      return t("dialogs.credits.runtime.title");
    },
    get intro() {
      return RUNTIME_ONLY();
    },
    credits: [
      {
        name: "USBPcap",
        link: "https://github.com/desowin/usbpcap",
        license: "GPL-2.0 driver, BSD-2-Clause USBPcapCMD",
        notes: [
          "Version 1.5.4.0, by Tomasz Moń: on Windows, Send a report → Record the official software downloads its installer from the project's GitHub release, installs it for the recording only and removes it completely after it. PeriHub runs USBPcapCMD and reads what it captures. " + NO_CODE,
        ],
      },
    ],
  },
];
