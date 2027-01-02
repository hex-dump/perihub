# Corsair "Bragi" protocol: what PeriHub relies on

This page describes, in our own words, the facts about the protocol that recent Corsair mice
and keyboards speak, called Bragi by the projects that documented it. PeriHub's code is written
from this page only. No code from other projects was copied or translated.

Sources studied (read only, for the protocol facts):

- [ckb-next](https://github.com/ckb-next/ckb-next) (GPL-2.0, commit e22eaf2): the Bragi constants, how replies
  are checked, how lighting, DPI (`0x21`/`0x22`) and polling rate (`0x01`, values `1`–`7`) are written,
  maximum DPI of the mice it supports, LED counts of the devices it supports, and issue 745 (K70 RGB TKL `1b73`
  planar lighting on resource `0x01` requiring 193 LEDs, with the logo at LED index 1).
- [OpenLinkHub](https://github.com/jurkovic-nikola/OpenLinkHub) (GPL-3.0, commit 4bf0a06): the HID interface the
  mice use, the keep-alive, LED counts of newer mice, per-model DPI properties (`0x20` vs `0x21`/`0x22`),
  DPI min/max ranges, polling rate codes (`1`–`7`) and USB disconnect behaviour, Slipstream and dedicated
  receiver polling rate limits, and that the SABRE V2 PRO family uses a separate non-Bragi protocol.
- [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL-2.0-or-later): the name and USB id of the white
  K70 PRO MINI WIRELESS, from its device list (issue 37), and which lighting resource its Corsair V2
  controller opens and the order of the colours it sends (issues 449 and 450); the status code labels of its Corsair V2
  controller (`0x01` invalid value, `0x03` failed, `0x05` unsupported; issue 618); and the ids of the K60 RGB PRO TKL
  (black and white, `CorsairPeripheralV2Devices.h`, master of 2026-12), with which other keyboard's lighting zone it
  lists them. Nothing else was read for this page. Two more ids of that list are left out on purpose: `1b4b`, which
  OpenRGB lists as a DARK CORE RGB SE of this protocol while ckb-next and OpenLinkHub drive it with Corsair's older
  one, and `1bba`, which OpenRGB calls a KATAR PRO V2 while the Linux hardware database and a ckb-next request report
  a KATAR ELITE WIRELESS with it.
- [OpenRGB-K70-PRO-TKL](https://github.com/Xauno/OpenRGB-K70-PRO-TKL) (GPL-2.0, commit 3d4c503 of October 2026): an
  unofficial change to OpenRGB for the K70 PRO TKL, not part of OpenRGB. Used for what its author saw on one keyboard (US ANSI,
  firmware 1.12.54, on its cable): which lengths of lighting data it takes, and which key each LED is.
- [SPM](https://github.com/kytos22/SPM) (AGPL-3.0, commit 47a0b4f): only what its notes show from USB captures of iCUE driving an
  ISO K70 PRO TKL with firmware 1.12.54: the lighting resource, the start of the data and its length. Other parts of those
  notes come from reading Corsair's software and firmware: nothing of them is used here.

Facts confirmed by testers' reports to PeriHub name the issue; the rest was not verified on real
hardware by PeriHub. Facts that both ckb-next and OpenLinkHub agree on are marked **(both)**; facts
from one source only are marked with it.

## Transport

- Vendor id `1b1c`.
- Mice talk on **HID interface 1** (OpenLinkHub: the first field of its device table is the
  interface number). On Windows an interface can have several collections: which one takes the
  requests is not documented; PeriHub prefers a vendor-defined one (usage page `0xFF00` or above).
- One request, one reply. A request is an output report with report id 0 followed by the packet;
  the reply is read from the same interface.
- Packets are **64 bytes** on most mice. A few use 128 bytes (Scimitar RGB Elite `1be3`, M55
  `2b03`) and some keyboards 1024 bytes **(both)**.
- Unused bytes of a packet are zero.

## Packet layout

Request:

| Byte | Meaning |
|---|---|
| 0 | `0x08`, marks a Bragi packet **(both)** |
| 1 | command |
| 2… | arguments |

Reply:

| Byte | Meaning |
|---|---|
| 1 | the command again: a reply to another command is not ours |
| 2 | status: `0x00` success, `0x05` not supported; `0x01` labelled invalid value and `0x03` labelled failed by OpenRGB; `0x03` when opening a handle that is already open (ckb-next) or writing without an open handle (ckb-next); `0x03` with `0x01` in byte 3 also answered `GET` of firmware (`0x13`), polling rate (`0x01`) and physical layout (`0x41`) on a K70 RGB TKL while its physical Tournament Switch was on (mode `7`, issue 618); `0x01` or `0x06` when opening a lighting resource the device does not have (ckb-next, seen on some K100 and "probably" meaning that; `0x06` on the K70 MAX, issues 449 and 450, and on the K70 PRO TKL, issue 508). Both also answer `0x06` to closing a handle that is not open (same issues) |
| 3… | value |

## Commands

| Command | Name | Arguments | Notes |
|---|---|---|---|
| `0x01` | set property | property, `0x00`, value as 16-bit little endian | **(both)** |
| `0x02` | get property | property | value in reply bytes 3–5, little endian **(both)** |
| `0x05` | close handle | `0x01`, handle | ckb-next |
| `0x06` | write data | handle, data length as 32-bit little endian, then the data from byte 7 | **(both)** |
| `0x07` | continue writing | handle, then more data from byte 3 | for data that does not fit one packet (ckb-next) |
| `0x0d` | open handle | handle, resource as 16-bit little endian | **(both)** |
| `0x12` | keep-alive | none | sent about every 20 seconds while the host controls the device **(both)** |

Other commands exist (reading data, probing a handle). PeriHub does not use them.

## Properties

| Property | Meaning | Values |
|---|---|---|
| `0x01` | polling rate | 1 = 125 Hz, 2 = 250 Hz, 3 = 500 Hz, 4 = 1000 Hz, 5 = 2000 Hz, 6 = 4000 Hz, 7 = 8000 Hz **(both)**; PeriHub only writes this property on wired Bragi mice (never on keyboards or wireless receivers) |
| `0x02` | brightness | 0–1000 (ckb-next) |
| `0x03` | mode | 1 = hardware (the device follows its own settings), 2 = software (the host drives it) **(both)**, 7 = physical Tournament Switch active (observed on a real K70 RGB TKL `1b73`, issue 618: `GET` of `0x13`, `0x01` and `0x41` all returned status `0x03` with `0x01` in byte 3 while the switch was on, and succeeded once it was turned off; neither ckb-next `e22eaf2`, OpenLinkHub `4bf0a06`, nor OpenRGB defines mode `7`). PeriHub never writes mode `7` and keeps a connection reporting mode `7` read-only |
| `0x0f` | battery level | 0–1000, tenths of a percent: both divide it by 10 **(both)** |
| `0x10` | battery status | read by both; what its values mean is not known, PeriHub does not read it |
| `0x11` | USB vendor id | read only (ckb-next) |
| `0x12` | USB product id | read only (ckb-next) |
| `0x13` | firmware version | major = byte 3, minor = byte 4, build = bytes 5–6 little endian **(both)** |
| `0x14` | bootloader version | (ckb-next) |
| `0x1e` | active DPI stage | (ckb-next) |
| `0x20` | DPI on both axes | 16-bit little endian. OpenLinkHub writes DPI here (instead of `0x21`/`0x22`) on the KATAR PRO, M55 RGB PRO, HARPOON RGB WIRELESS, HARPOON V2, NIGHTSABRE WIRELESS, SCIMITAR RGB ELITE WIRELESS, SCIMITAR ELITE WIRELESS SE, SABRE RGB PRO WIRELESS, DARKSTAR RGB WIRELESS, M55, and KATAR PRO WIRELESS |
| `0x21`, `0x22` | DPI on X and Y | 16-bit little endian each **(both)**: ckb-next always writes `0x21` then `0x22`; OpenLinkHub writes `0x21` then `0x22` on KATAR PRO XT, M65 RGB ULTRA (wired and wireless), M75 (wired, wireless, air), SABRE RGB PRO, SABRE PRO CS, IRONCLAW RGB WIRELESS, IRONCLAW WIRELESS SE, DARK CORE RGB PRO (and SE), and SCIMITAR RGB ELITE. On a real SCIMITAR RGB ELITE (issue 375), `0x21` returned 9000 DPI in hardware mode |
| `0x41` | a keyboard's physical layout | 1 ANSI, 2 ISO, 3 ABNT (ckb-next and OpenRGB), 4 JIS (OpenRGB); see `keyboard-layouts.md` |

## Resources

A handle is opened on a resource, then data is written to the handle.

| Resource | Meaning |
|---|---|
| `0x01` | lighting: all red values, then all green, then all blue, one byte per LED **(both)** |
| `0x22` | lighting for many keyboards: `12 00`, then red, green and blue of each LED **(both)**; see "Keyboards on resource `0x22`" |
| `0x2e` | a second lighting resource next to `0x22` on some keyboards. OpenLinkHub drives the K70 MAX's indicator lights with it; ckb-next opens it and writes nothing. PeriHub does not open it |
| `0x05`, `0x06` | wireless pairing id and encryption key (ckb-next). **PeriHub never opens these.** |

## Modes and lighting

- Lighting written by the host shows only in **software mode** (property `0x03` = 2) **(both)**.
- Both projects switch to software mode when they start, send the keep-alive about every 20
  seconds, and put the device back in **hardware mode** (`0x03` = 1) when they stop.
- Writing lighting: open handle 0 on resource `0x01` (if the reply says it is already open, close
  it and open it again), then write `3 × LEDs` bytes to handle 0 with command `0x06`.
- That is for the models on resource `0x01`; those on `0x22` are described under "Keyboards on resource `0x22`".
- Our reading, not stated by either source: software-mode lighting is not saved to the device's
  memory, since both projects write it again after every connection and neither has a "save"
  step for it. A report on OpenRGB's tracker (issue 4843, Katar
  Pro XT) shows a mouse that kept misbehaving after a replug while the software was still running
  and took it back: the way out is to stop the software, then replug.
- ckb-next switches to software mode even to read properties, and back to hardware mode after.
  Whether reads work in hardware mode is **not known** in general, though a real SCIMITAR RGB ELITE
  (issue 375) answered firmware, mode, polling rate and `0x21` DPI reads in hardware mode: PeriHub
  tries to read without changing the mode, and reports what fails.

## DPI and polling rate on mice

- **Packet layout (`SET`, command `0x01`)**: byte 0 is `0x08 | channel` (`0x08` on a USB cable,
  `0x08 | n` on channel `n` behind a receiver), byte 1 is `0x01`, byte 2 is the property (`0x01`,
  `0x20`, `0x21`, or `0x22`), byte 3 is `0x00`, and bytes 4–5 hold the unsigned 16-bit little-endian
  value (for polling rate, byte 4 is `1`–`7` and byte 5 is `0x00`), with the remaining bytes zero
  **(both)**.
- **DPI properties (`0x20` vs `0x21`/`0x22`)**:
  - `ckb-next` always writes DPI to `0x21` (X) and `0x22` (Y). `OpenLinkHub` writes `0x21`/`0x22` on
    some models and `0x20` (both axes combined) on others (see the table below). The two sources
    disagree on three models: KATAR PRO (`1b93`), M55 RGB PRO (`1b70`) and HARPOON RGB WIRELESS
    (`1b5e`), where ckb-next writes `0x21`/`0x22` and OpenLinkHub writes `0x20`. Because the two
    sources disagree, PeriHub leaves DPI **read-only** on those three models (neither `0x20` nor
    `0x21`/`0x22` is written) until real hardware reports confirm which property they use.
  - When PeriHub opens a mouse, it reads `0x21` first and falls back to `0x20` if `0x21` fails.
    On models whose DPI is writable, PeriHub writes only the property the mouse answered on open:
    if it answered `0x21`, PeriHub first reads both `0x21` and `0x22` (refusing if `0x22` cannot be
    read or if `X != Y`, so separate axis settings are never silently overwritten), then writes both
    `0x21` and `0x22` and reads both back. If it answered `0x20`, PeriHub reads, writes and reads
    back `0x20`.
- **Hardware mode, software mode, and persistence**:
  - Both ckb-next and OpenLinkHub write DPI while the mouse is in software mode (`0x03` = 2) and keep
    the chosen DPI in their own configuration rather than saving an onboard profile (re-sending it on
    reconnection). Neither source confirms whether writing `0x20` or `0x21`/`0x22` is accepted in
    hardware mode (`0x03` = 1), nor whether a write persists across replug or stays in RAM until
    unplugged or changed with the DPI button.
  - Because switching a Bragi mouse into software mode without handling its interface-2 input packets
    can stop mouse buttons or the scroll wheel from working, PeriHub does **not** switch to software
    mode to change DPI. It sends the DPI write in the mouse's current mode, immediately reads the
    value back, and undoes the write on any error or read-back mismatch. Because persistence in
    hardware mode is unverified, PeriHub still backs up the previous value to disk and arms the
    15-second (20-second core) undo (including pending-undo recovery on next open) as if the change
    could persist.
- **DPI ranges and step**:
  - Per-model minimums and maximums come from OpenLinkHub (and match ckb-next's per-model maximum
    DPI table on every model both cover). OpenLinkHub's slider uses a step of 100 DPI; PeriHub
    validates new DPI values in steps of 100 within each model's documented range so sensors with
    100-DPI steps do not round and trigger read-back mismatches. Undoing restores the exact
    backed-up DPI read before the change, even if it was not a multiple of 100.
- **Polling rate (`0x01`), USB reconnect behaviour, and exclusions**:
  - Values `1`–`4` correspond to 125, 250, 500 and 1000 Hz, and `5`–`7` to 2000, 4000 and 8000 Hz
    **(both)**. ckb-next also documents a maximum polling rate property `0x96`, noting it is
    untested and came only from iCUE logs: PeriHub never reads or uses `0x96`.
  - **USB disconnect / re-enumeration**: changing a USB HID mouse's polling rate changes its USB
    interrupt endpoint `bInterval`, which requires USB re-enumeration on many mice. In OpenLinkHub,
    every wired Bragi mouse's polling-rate change stops its device worker loops, pauses briefly, and
    sends `SET 0x01` (on several models without even reading a reply), expecting the mouse to drop off
    USB and reconnect; ckb-next's UI likewise disables the polling-rate box on change. PeriHub backs
    up the previous rate and writes a `pending-undo` mark before sending `SET 0x01`. If the mouse
    stays connected, PeriHub reads `0x01` back immediately and starts the 15-second confirmation
    countdown. If the write or read-back loses the HID connection (`Hid`/`Timeout`) because the mouse
    rebooted to re-enumerate, PeriHub leaves the mark on disk with the requested rate; when the mouse
    reconnects within 15 seconds reporting the requested rate, PeriHub resumes the 15-second
    confirmation dialog so the user can keep it or let PeriHub revert to the previous rate. If the
    mouse reconnects later or with another rate, PeriHub immediately restores the previous rate.
  - **Wireless receivers are excluded from polling rate changes**: OpenLinkHub does not send
    `SET 0x01` to mouse channels behind Slipstream receivers (it only sends `SET 0x01` to the receiver
    itself on `1bdc` and `2b00`), and for the KATAR PRO WIRELESS dongle (`1b94`) explicitly warns that
    changing polling rate on only the mouse or only the dongle breaks the connection. PeriHub
    therefore refuses polling rate writes whenever a mouse is behind any wireless receiver (both in
    `CorsairTask` and in the packet allowlist, which requires channel 0 for property `0x01`).
  - **Model exclusions and rate caps**:
    - **SABRE V2 PRO, SABRE V2 PRO MG, SABRE V2 PRO CF** (`2b28`, `2b29`, `2b25`): OpenLinkHub drives
      these with a separate non-Bragi protocol (`0x07` write / `0x04` read, no `0x03` mode, polling
      values `1`–`4` for 1000–8000 Hz). PeriHub does not offer Bragi DPI or polling rate writes on
      them.
    - **M75 AIR WIRELESS** (`1bf2`): OpenLinkHub sends an undocumented `0x01 0xc9` write before
      `SET 0x01` on this model. PeriHub leaves its polling rate read-only and only offers DPI.
    - **M75 WIRELESS** (`1bf1`, `2b08`): OpenLinkHub lists up to 8000 Hz, whereas Corsair's published
      specification lists 1000 Hz maximum. Where sources disagree, PeriHub caps the model at 1000 Hz
      (`1`–`4`).
    - **8000 Hz models**: only the four wired AXON models where both OpenLinkHub and Corsair's
      published specifications agree on 8000 Hz (`M65 RGB ULTRA` `1b9e`, `M75` `1bf0`,
      `SABRE RGB PRO` `1b79`, `SABRE PRO CS` `1b7a`) allow codes `5`–`7` (2000, 4000, 8000 Hz). All
      other writable cable mice are capped at `1`–`4` (125–1000 Hz).

| Mouse | Product id | DPI range (step 100) | DPI property (OpenLinkHub / ckb-next) | Max polling (cable) |
|---|---|---|---|---|
| KATAR PRO | `1b93` | read-only (sources disagree) | `0x20` / `0x21`+`0x22` | 1000 Hz |
| KATAR PRO XT | `1bac` | 100–18000 | `0x21`+`0x22` (both) | 1000 Hz |
| M55 RGB PRO | `1b70` | read-only (sources disagree) | `0x20` / `0x21`+`0x22` | 1000 Hz |
| M65 RGB ULTRA | `1b9e` | 100–26000 | `0x21`+`0x22` | 8000 Hz |
| M75 | `1bf0` | 100–26000 | `0x21`+`0x22` | 8000 Hz |
| SABRE RGB PRO | `1b79` | 100–18000 | `0x21`+`0x22` | 8000 Hz |
| SABRE PRO CS | `1b7a` | 100–18000 | `0x21`+`0x22` | 8000 Hz |
| IRONCLAW RGB WIRELESS | `1b4c` | 200–18000 | `0x21`+`0x22` (both) | 1000 Hz |
| IRONCLAW WIRELESS SE | `2b32` | 100–26000 | `0x21`+`0x22` | 1000 Hz |
| DARK CORE RGB PRO | `1b80` | 100–18000 | `0x21`+`0x22` (both) | 1000 Hz |
| DARK CORE RGB PRO SE | `1b7e` | 100–18000 | `0x21`+`0x22` (both) | 1000 Hz |
| HARPOON RGB WIRELESS | `1b5e` | read-only (sources disagree) | `0x20` / `0x21`+`0x22` | 1000 Hz |
| HARPOON V2 | `2b2e` | 100–26000 | `0x20` | 1000 Hz |
| M65 RGB ULTRA WIRELESS | `1bb5`, `1bd6` | 100–26000 | `0x21`+`0x22` | 1000 Hz |
| M75 WIRELESS | `1bf1`, `2b08` | 100–26000 | `0x21`+`0x22` | 1000 Hz (capped) |
| M75 AIR WIRELESS | `1bf2` | 100–26000 | `0x21`+`0x22` | read-only (`0x01 0xc9` unknown) |
| NIGHTSABRE WIRELESS | `1bb8` | 100–26000 | `0x20` | 1000 Hz |
| SCIMITAR RGB ELITE WIRELESS | `1bdb` | 100–26000 | `0x20` | 1000 Hz |
| SCIMITAR ELITE WIRELESS SE | `2b22` | 100–33000 | `0x20` | 1000 Hz |
| SABRE RGB PRO WIRELESS | `1b98` | 100–26000 | `0x20` | 1000 Hz |
| DARKSTAR RGB WIRELESS | `1bb2` | 100–26000 | `0x20` | 1000 Hz |
| SABRE V2 PRO / MG / CF | `2b28`, `2b29`, `2b25` | excluded (non-Bragi) | none | excluded (non-Bragi) |
| SCIMITAR RGB ELITE | `1be3` | 100–18000 | `0x21`+`0x22` (both) | 1000 Hz |
| M55 | `2b03` | 100–16000 | `0x20` | 1000 Hz |
| KATAR PRO WIRELESS (dongle) | `1b94` | 200–10000 | `0x20` | receiver: read-only |

## Mice PeriHub recognizes

All of them on their USB cable, on HID interface 1 (OpenLinkHub). Wireless models are also
recognized behind the receivers listed under "Slipstream wireless receivers" below, where they
report the same product id through property `0x12`.

| Mouse | Product id | Packet | LEDs | Source of the LED count |
|---|---|---|---|---|
| KATAR PRO | `1b93` | 64 | 1 | both |
| KATAR PRO XT | `1bac` | 64 | 1 | both |
| M55 RGB PRO | `1b70` | 64 | 2 | both |
| M65 RGB ULTRA | `1b9e` | 64 | 3 | OpenLinkHub |
| M75 | `1bf0` | 64 | 2 | OpenLinkHub |
| SABRE RGB PRO | `1b79` | 64 | 5 | OpenLinkHub |
| SABRE PRO CS | `1b7a` | 64 | 1 | OpenLinkHub |
| IRONCLAW RGB WIRELESS | `1b4c` | 64 | 6 | both |
| IRONCLAW WIRELESS SE | `2b32` | 64 | 6 | OpenLinkHub |
| DARK CORE RGB PRO | `1b80` | 64 | 12 | both |
| DARK CORE RGB PRO SE | `1b7e` | 64 | 12 | both |
| HARPOON RGB WIRELESS | `1b5e` | 64 | 2 | both |
| HARPOON V2 | `2b2e` | 64 | 2 | OpenLinkHub |
| M65 RGB ULTRA WIRELESS | `1bb5` | 64 | 2 | OpenLinkHub |
| M65 RGB ULTRA WIRELESS | `1bd6` | 64 | 2 | OpenLinkHub |
| M75 WIRELESS | `1bf1` | 64 | 2 | OpenLinkHub |
| M75 WIRELESS | `2b08` | 64 | 2 | OpenLinkHub |
| M75 AIR WIRELESS | `1bf2` | 64 | 1 | OpenLinkHub |
| NIGHTSABRE WIRELESS | `1bb8` | 64 | 15 | OpenLinkHub |
| SCIMITAR RGB ELITE WIRELESS | `1bdb` | 64 | 4 | OpenLinkHub |
| SCIMITAR ELITE WIRELESS SE | `2b22` | 64 | 4 | OpenLinkHub |
| SABRE RGB PRO WIRELESS | `1b98` | 64 | 4 | OpenLinkHub |
| DARKSTAR RGB WIRELESS | `1bb2` | 64 | 13 | OpenLinkHub |
| SABRE V2 PRO | `2b28` | 64 | 0 | OpenLinkHub (no lighting) |
| SABRE V2 PRO MG | `2b29` | 64 | 0 | OpenLinkHub (no lighting) |
| SABRE V2 PRO CF | `2b25` | 64 | 0 | OpenLinkHub (no lighting) |
| SCIMITAR RGB ELITE | `1be3` | 128 | 5 | both (ckb-next also gives the 128-byte packets) |
| M55 | `2b03` | 128 | 1 | OpenLinkHub |

With 128-byte packets the layout is the same: only the packet is longer, so more data fits in
each write.

Confirmed read-only and session-lighting observations on wired mice:

- **KATAR PRO XT (`1bac`)** (issue 539, PeriHub 0.18.1 on Windows): firmware `1.7.30`, mode `1`,
  polling rate `1000 Hz` (`0x01` = 4), DPI `1500` (`0x21` = `0x05dc`), 1 LED, no read errors. The
  tester confirmed the firmware, polling rate and DPI (model name answered "not sure"). Session
  lighting on resource `0x01` turned the mouse blue and restored cleanly (`write_roundtrip` and
  `restored` passed); the write log shows the 20-second auto-undo closing lighting and restoring
  hardware mode at `12:28:24` and `12:28:52`, while `undo_restored` falsely reported a timeout
  because of the cached-status bug fixed in PR #525 (issue 519).

## Keyboards PeriHub recognizes

On their USB cable, HID interface 1 (OpenLinkHub). Packets are larger on many keyboards: 128,
256, 512 or 1024 bytes (OpenLinkHub; ckb-next agrees on 1024 for the K100, K65 RGB MINI, K70 PRO
and K70 RGB TKL). Where the two sources give different LED counts PeriHub uses OpenLinkHub's,
the more recent one, except where a page section below says otherwise. PeriHub only shows one colour
on every key, so on interleaved `0x22` a count that is a little too small leaves a few keys unlit (on
planar `0x01`, a count that is too small shifts the red, green and blue planes: see K70 RGB TKL below). A count that is too large
is not harmless: it can make the keyboard refuse the write, which turns the lighting off, or stop the
whole keyboard (reported for a K70 MAX and a K70 PRO TKL, see "Keyboards on resource `0x22`").

Key presses arrive on interface 0, and in software mode also on interface 2 (OpenLinkHub listens
there): PeriHub opens neither, only interface 1.

Not known: whether every key still types normally while a keyboard is in software mode.
OpenLinkHub handles some keys itself in software mode (the volume dial and FN layer on the
K70 CORE). On a K70 PRO TKL (`2b14`, issue 508), the volume knob and the two buttons beside it
stopped responding while software mode (`0x03` = 2) was active. The 15-second confirmation gives
the keyboard back without any key or click.

| Keyboard | Product id | Packet | LEDs | Source of the LED count |
|---|---|---|---|---|
| K55 PRO RGB | `1ba4` | 64 | 5 | OpenLinkHub (ckb-next: 6) |
| K55 RGB PRO XT | `1ba1` | 64 | 137 | both |
| K55 CORE RGB | `1bfe` | 64 | 10 | OpenLinkHub |
| K55 CORE RGB | `2b05` | 64 | 10 | OpenLinkHub |
| K55 CORE TKL RGB | `2b20` | 64 | 8 | OpenLinkHub |
| K57 RGB WIRELESS | `1b6e` | 64 | 137 | both |
| K60 RGB PRO | `1ba0` | 64 | 123 | both |
| K60 RGB PRO LP | `1bad` | 64 | 123 | both |
| K60 RGB PRO TKL | `1bc7` | 64 | 123 | as the K60 RGB PRO: ckb-next counts this id among its K60 RGB PRO keyboards, OpenRGB gives it the K60 RGB PRO LP's lighting zone; not checked |
| K60 RGB PRO TKL | `1bed` | 64 | 123 | the white one: OpenRGB (name and id), a user's `lsusb` (askubuntu question 1502387); packet and LEDs as `1bc7`, not checked |
| K65 PLUS WIRELESS | `2b10` | 64 | 123 | OpenLinkHub |
| K65 PLUS WIRELESS | `2b11` | 64 | 123 | OpenLinkHub |
| K65 PLUS WIRELESS | `2b23` | 64 | 123 | OpenLinkHub |
| K65 PRO MINI | `1bd7` | 128 | 130 | OpenLinkHub |
| K65 RGB MINI | `1baf` | 1024 | 124 | OpenLinkHub (ckb-next: 123) |
| K65 RGB MINI | `1bc3` | 1024 | 124 | OpenLinkHub |
| K65 RGB MINI | `1bcf` | 1024 | 124 | OpenLinkHub |
| K70 CORE RGB | `1bfd` | 64 | 123 | both |
| K70 CORE RGB | `1bff` | 64 | 123 | both |
| K70 CORE RGB | `2b0a` | 64 | 123 | both |
| K70 CORE TKL | `2b01` | 64 | 125 | OpenLinkHub |
| K70 CORE TKL WIRELESS | `2b02` | 64 | 123 | OpenLinkHub |
| K70 MAX | `1bc0` | 128 | 142 | OpenLinkHub |
| K70 PRO | `1bb3` | 1024 | 142 | OpenLinkHub (ckb-next: 193) |
| K70 PRO | `1bc4` | 1024 | 142 | OpenLinkHub |
| K70 PRO | `1bc6` | 1024 | 142 | OpenLinkHub |
| K70 PRO | `1bd4` | 1024 | 142 | OpenLinkHub (ckb-next: 193) |
| K70 PRO MINI WIRELESS | `1bb6` | 1024 | 130 | OpenLinkHub |
| K70 PRO MINI WIRELESS | `1bd3` | 1024 | 130 | OpenRGB (name and id only); the white one, packet and LEDs as `1bb6`, not checked |
| K70 PRO TKL | `2b14` | 256 | 125 | OpenRGB-K70-PRO-TKL (OpenLinkHub: 139, and 131 in its data length); see below |
| K70 RGB TKL | `1b73` | 1024 | 193 | ckb-next (`0x01` planar stride, issue 745; OpenLinkHub: 130 channels / 389 bytes on `0x22`) |
| K70 RGB TKL CS | `1bb9` | 1024 | 130 | OpenLinkHub (ckb-next: 193) |
| K95 RGB PLATINUM XT | `1b89` | 64 | 156 | both |
| K100 RGB | `1b7c` | 1024 | 194 | OpenLinkHub (ckb-next: 193) |
| K100 RGB | `1b7d` | 1024 | 194 | OpenLinkHub (ckb-next: 193) |
| K100 RGB | `1bc5` | 1024 | 194 | OpenLinkHub (ckb-next: 193) |
| K100 AIR WIRELESS | `1bab` | 1024 | 137 | OpenLinkHub |
| MAKR 75 | `2b04` | 512 | 137 | OpenLinkHub |

Older Corsair keyboards (K95 RGB PLATINUM, K65 RGB, K68 and others) speak an older protocol, not this one, and are not recognized, except the K55 RGB and the K70 RGB MK.2 ([corsair-legacy.md](corsair-legacy.md)).

Confirmed read-only observations on keyboards:

- **K70 RGB TKL (`1b73`)** (issue 618, USB cable, 1024-byte packets, Windows):
  - With the physical **Tournament Switch on** (PeriHub 0.20.0, confirmed by the owner on 2027-01-02 with no other
    RGB/monitoring program running): `GET` mode (`0x03`) succeeded with value `7` (`0x07`), while `GET` firmware
    (`0x13`), polling rate (`0x01`) and physical layout (`0x41`) each answered status `0x03` with `0x01` in byte 3.
    PeriHub keeps connections reporting mode `7` read-only and never tries to switch out of it.
  - With the physical **Tournament Switch off** (PeriHub 0.21.0, 2027-01-02, no other RGB/monitoring program running):
    all reads succeeded without switching mode: firmware `1.8.25` (`01 08 19` LE), mode `1` (hardware), polling rate
    `2000 Hz` (`0x05`), physical layout `1` (ANSI), no read errors. The session write log recorded 34 writes (0
    refused), ending with 20-second `keep-alive` writes (`09:55:17` to `09:58:17`), `close lighting` (`09:58:19`),
    and `set mode` (`09:58:20`), all 1024 bytes `ok`; these writes are sent only while experimental lighting is turned
    on (the cumulative log persists after turning it off). With experimental lighting on resource `0x01` and 130 planar
    LEDs (390 bytes), the owner reported that the Corsair logo showed the proper colour while all other keys were
    distorted: white became yellow, purple became some red and some yellow, and blue became some green; iCUE showed all
    colours properly. Normal typing, the volume wheel and media buttons kept working while experimental lighting was
    on, and turning lighting off restored the original colours. That report left the confirmation checkboxes empty.
  - With the **193-LED planar fix** on resource `0x01` (test build `test/corsair-k70-tkl-618-lighting@a7976f3`,
    2027-01-02, Tournament Switch off): all reads matched again (`1.8.25`, mode `1`, `2000 Hz`, ANSI, `193` LEDs,
    no read errors) and the owner confirmed the model, firmware and polling rate. All colours now behaved as expected;
    typing, the volume wheel, the media buttons and restoring the previous colours all kept working. The session
    lighting save test passed (`write_roundtrip`, `restored`, and `undo_restored`). This confirms `1b73` on Windows
    (issue 618).

### Keyboards on resource `0x22`

Many of these keyboards do not take their lighting on resource `0x01`. Read on 23 December 2026 from
OpenLinkHub (commit b0c181e), ckb-next (e22eaf2) and OpenRGB (a4d6ce2), and again on 25 December
(OpenLinkHub 4bf0a06, OpenRGB 68d357c):

- **OpenLinkHub** opens `0x22` on every keyboard of the table above except the K55 PRO RGB, K55 RGB
  PRO XT, K57 RGB WIRELESS, K60 RGB PRO, K60 RGB PRO LP and K95 RGB PLATINUM XT, which use `0x01`
  like the mice (it does not know the `1bd3`; OpenRGB opens `0x22` on it).
- **ckb-next** opens `0x01` on every device first and, when the answer is `0x01` or `0x06`, opens
  `0x22` on the same handle and changes the data format.
- The data is `12 00`, then three bytes per LED: red, green, blue **(both)**. The length in the first
  packet counts the two header bytes too: 2 + 3 × LEDs. Packets, continuation and handle rules
  are the same as for `0x01`. The handle number is the program's choice: ckb-next uses handle 0,
  OpenLinkHub handle 0 on some models and 1 on others.
- **OpenRGB** sends the same: `12 00`, then red, green and blue of each LED. (This page said until 25 December that it sends
  the order of `0x01` without `12 00`. That is its other controller, which it does not use for these keyboards.)

**K70 MAX (`1bc0`).** On firmware 1.10.77 it answers `0x06` to opening `0x01` (issues 449 and 450),
which is ckb-next's sign to use `0x22`. OpenLinkHub drives this exact model on `0x22`, with 142 LEDs,
128-byte packets and a length of 428 = 2 + 3 × 142. In ckb-next the model is only in pull request 1236
(open, not merged), which keeps the way above, on handle 0: three owners report there that the keys
light up, one that a count of 193 made the whole keyboard stop working, and a maintainer gives 142
LEDs. In ckb-next's issue 1090 an owner of a patched copy reports every key and the logo lit, and
normal typing. OpenRGB does not know this model. So PeriHub opens `0x22` on handle 0
and writes 428 bytes: four packets.

**K70 PRO TKL (`2b14`).** On firmware 1.12.54 it answers `0x06` to opening `0x01`, twice in a row (issue 508), like the
K70 MAX. That it takes `0x22`, in 256-byte packets and with the usual `12 00` and red, green and blue of each LED, is said by
OpenLinkHub, by OpenRGB-K70-PRO-TKL and by the captures of iCUE in SPM, the last two on the firmware of issue 508. ckb-next and
OpenRGB itself do not know this model. The sources differ on the length:

| Source | LEDs | Data length |
|---|---|---|
| OpenLinkHub, the size of its animations | 139 | not sent |
| OpenLinkHub, what it sends | 131 | 395 |
| iCUE (SPM's captures) | 131 | 395, the last two bytes seen as zero |
| OpenRGB-K70-PRO-TKL, what the keyboard took | up to 130 | up to 392 |
| OpenRGB-K70-PRO-TKL, what it sends | 125 | 377 |

- The 139 is not a number of lights: in OpenLinkHub the last light of this keyboard is the game mode button, LED 130 counting
  from 0, which gives 131. The next one below it is LED 124, the iCUE button (play in OpenLinkHub).
- Its author reports that 395 bytes are answered with success and light the game mode button, but **hang the keyboard until the
  writes stop**; so did 200 LEDs. OpenLinkHub and iCUE send 395 all the same. Why that keyboard hangs is not known.
- The keys are LEDs below 124. The volume wheel has no light, and nothing is known to be lit by LEDs 125 to 129.

So PeriHub opens `0x22` on handle 0 and writes 125 LEDs: 377 bytes, two packets. That covers every key and the iCUE button,
is shorter than anything a source reports trouble with, and leaves the game mode button dark on purpose. Its author used
handles 0 and 1 with the same result. Tested on a real UK English ISO K70 PRO TKL (`0x41` = 2, firmware 1.12.54, 1000 Hz)
with test build `test/k70-pro-tkl-508@4843e33` on Linux (issue 508, 2026-12-26): opening `0x22` and writing 125 LEDs
succeeded (6 writes ok, 0 refused), the keys changed colour, the game mode knob stayed dark as intended, and turning
custom lighting off restored the keyboard's original lighting (`00:32:38` to `00:32:46`). However, the tester reported that
the volume knob and the two buttons beside it did not work while software mode (`0x03` = 2) was active. In a follow-up
comment (issue 508, 2026-12-26), the tester confirmed that normal typing continued to work while custom lighting was
active and that the lighting stayed on for more than a minute after confirmation. It remains experimental because the
volume knob and the two buttons beside it stop responding in software mode (`0x03` = 2).

**K70 RGB TKL (`1b73`) on resource `0x01`.** In issue 618 (firmware 1.8.25, ANSI, USB cable, 1024-byte packets,
Tournament Switch off), PeriHub 0.21.0 opened resource `0x01` and sent 130 planar LEDs (`3 × 130 = 390` bytes,
zero-padded in one 1024-byte packet). The Corsair logo showed the right colour while every other key shifted: white
became yellow, purple became some red and some yellow, and blue became some green.

The three public sources explain this directly:

- **ckb-next** (`e22eaf2`, `src/daemon/led_bragi.c`, `src/daemon/keymap_patch.c`, issue 745): drives `1b73` (and
  `1bb9`) on resource `0x01` with **193** planar LEDs (`3 × 193 = 579` bytes: red `0..192`, green `193..385`, blue
  `386..578`). In ckb-next issue 745, a wrong (too small) LED count produced the same yellow/red/black distortion on
  white, and raising it to 193 fixed all keys and the logo (which ckb-next maps to LED index 1).
- **OpenLinkHub** (`4bf0a06`, `src/devices/k70rgbtklcs/k70rgbtklcs.go`, `database/keyboard/k70rgbtklcs.json`): opens
  resource `0x22` (not `0x01`) with interleaved `12 00` data (`colorPacketLength = 389`, `LEDChannels = 130`). Its
  layout places `LOGO` at byte offsets `3` and `9` (LEDs `1` and `3`), key `A` at offset `12` (LED `4`), and the
  highest mapped key at offset `384` (LED `128`).
- **OpenRGB** (`68d357c`, `CorsairPeripheralV2Devices.cpp`, `CorsairPeripheralV2Controller.cpp`): probes resource
  `0x22` first (with 65-byte reports) and falls back to `0x01` if refused; its `corsair_K70_TKL_cs_layout` also maps
  Logo L to LED `1`, Logo R to LED `3`, `A` to LED `4`, and the highest mapped key (`Profile`) to LED `128`.

Sending 390 bytes (`130` planar LEDs) to a keyboard whose `0x01` planar stride is **193** leaves bytes `390..578`
zeroed. That matches every symptom in issue 618:

- LEDs `1` and `3` (Logo L and Logo R) read blue from bytes `387` and `389`, so the logo gets all three channels and
  shows the exact colour.
- LEDs `4..66` read green from `197..259` (the sent green plane) and blue from `390..452` (zeros): white `(FF,FF,FF)`
  becomes yellow `(FF,FF,00)`, purple `(FF,00,FF)` becomes red `(FF,00,00)`, and blue `(00,00,FF)` is off.
- LEDs `67..128` read green from `260..321` (the sent blue plane) and blue from `453..514` (zeros): white becomes
  yellow `(FF,FF,00)`, purple becomes yellow `(FF,FF,00)`, and blue becomes green `(00,FF,00)`.

PeriHub keeps `1b73` on resource `0x01` with **193** planar LEDs (`579` bytes in one 1024-byte packet), confirmed on
real hardware on Windows in issue 618 (test build `test/corsair-k70-tkl-618-lighting@a7976f3`: all colours matched,
typing, volume wheel, media buttons, restore and save-test undo passed). `1bb9` (K70 RGB TKL CS) stays at `130` for
now.

PeriHub writes resource `0x22` on: `1bc0`, `2b14`.

PeriHub only reads: `1bc7`, `1bed`. The K60 RGB PRO TKL was added from other projects' lists (issue 451) while no
keyboard of this protocol is confirmed by a tester: its lighting stays closed until one is.

The other keyboards that OpenLinkHub puts on `0x22` probably refuse `0x01` in the same way (except the K70 RGB TKL
`1b73`, which accepted `0x01` in issue 618): K55 CORE
RGB, K55 CORE TKL RGB, K65 PLUS WIRELESS, K65 PRO MINI, K65 RGB MINI, K70 CORE RGB, K70 CORE TKL,
K70 CORE TKL WIRELESS, K70 PRO, K70 PRO MINI WIRELESS, K70 RGB TKL CS,
K100 RGB (OpenRGB: it accepts both resources, and shows only what is written to `0x22`), K100 AIR
WIRELESS and MAKR 75. PeriHub still opens `0x01` on them, and gives the keyboard back when it is
refused. They are not changed yet, for two reasons. No keyboard on `0x22` is confirmed with PeriHub so far, and the K70 PRO
TKL shows that even the length OpenLinkHub sends can hang a keyboard. And the sources disagree on many of them. OpenLinkHub's
own data length does not match the LED count of the table above on these:

| Keyboard | LEDs in the table | LEDs in OpenLinkHub's data length |
|---|---|---|
| K55 CORE RGB | 10 | 11 |
| K55 CORE TKL RGB | 8 | 9 |
| K65 RGB MINI | 124 | 123 (ckb-next: 123) |
| K70 PRO MINI WIRELESS | 130 | 123 |
| K70 RGB TKL CS | 130 | 129 (ckb-next: 193 on `0x01`) |
| K100 RGB | 194 | 193 (ckb-next: 193) |
| MAKR 75 | 137 | 146 |

The packet size is not agreed on either: OpenRGB uses 65-byte reports (64 bytes and the report number) for the K70 RGB TKL and
its CS version, the K100 RGB `1b7d` and `1bc5`, and 129-byte reports for the K70 PRO `1bc4`, where the table above has 1024.
ckb-next counts 193 LEDs on the K70 PRO, OpenLinkHub and OpenRGB 142.

Once an owner confirms a keyboard on `0x22`, the first candidates are those where OpenLinkHub and ckb-next give the same
length and nothing contradicts the packet size: K65 RGB MINI `1baf` (123 LEDs, not the 124 of the table), K70 CORE RGB
`1bfd`, `1bff` and `2b0a` (123) and K100 RGB `1b7c` (193, not 194).

Not known: whether the K70 MAX answers the keep-alive (`0x12`) with success. ckb-next sends it to every
device and checks only the command byte of the answer; OpenLinkHub sends none to this model. If it
answers an error, PeriHub gives the keyboard back after 20 seconds.

## Slipstream wireless receivers

| Receiver | Product id | Source |
|---|---|---|
| SLIPSTREAM WIRELESS USB Receiver | `1ba6` | both (ckb-next calls it the generic Bragi dongle) |
| SLIPSTREAM WIRELESS USB Receiver | `1bdc` | OpenLinkHub |
| SLIPSTREAM WIRELESS USB Receiver | `2b00` | OpenLinkHub |
| HARPOON RGB WIRELESS receiver | `1b65` | both |
| DARK CORE RGB PRO SE receiver | `1b7f` | both |
| DARK CORE RGB PRO receiver | `1b81` | both |
| IRONCLAW RGB WIRELESS receiver | `1b66` | ckb-next |
| KATAR PRO WIRELESS Gaming Dongle | `1b94` | OpenLinkHub |

The newer "Slipstream V2" receiver (`2b1b`) is handled by a separate driver in OpenLinkHub, with
differences PeriHub does not know: it is left out. So is the K57 receiver (`1b62`), which ckb-next talks to on other
endpoints.

- The receiver takes requests on **HID interface 1**, with 64-byte packets (OpenLinkHub).
- Property `0x36` of the receiver (marker `0x08`) is a bit field: bit *n*, from 1 to 7, is set
  while the device on channel *n* is connected (ckb-next).
- A request to the device on channel *n* is the same packet with the marker byte `0x08 | n`
  (ckb-next: "or" of the channel into byte 0; OpenLinkHub: base `0x08` plus the channel).
- Behind the receiver a device reports the same product id as on its cable (property `0x12`,
  ckb-next; OpenLinkHub matches the receiver's devices with the cable ids). `0xffff` means no
  device (ckb-next).
- PeriHub opens the first connected device of a receiver, with the packet size of the receiver,
  and checks every few seconds that it is still connected. A receiver with more than one device
  connected shows the first one only, for now.

### Mice with a receiver of their own

The KATAR PRO WIRELESS has no USB data cable (it runs on a battery): it is only reached through
its own receiver, `1b94` (issue 57). OpenLinkHub handles that receiver like the others: HID
interface 1, 64-byte packets, requests to the receiver with marker `0x08` and to the mouse with
`0x09` (channel 1). It also reads the mouse's battery (property `0x0f`) and writes its DPI to
property `0x20`. On interface 2 the receiver sends a report with property `0x36` and value 2
(channel 1, bit 1) when the mouse connects, and 0 when it turns off or sleeps, which matches the
bit field above.

Not known: the product id the mouse reports behind its receiver (property `0x12`). PeriHub logs
it and names the mouse after the receiver, whatever id it reports.

| Mouse | Receiver | Packet | LEDs |
|---|---|---|---|
| KATAR PRO WIRELESS | `1b94` | 64 | 0 (one LED per OpenLinkHub; PeriHub leaves its lighting out until tested) |

PeriHub does not offer lighting on it: OpenLinkHub also puts the receiver itself in software mode
and sends the keep-alive to both, which PeriHub's lighting does not do.

## What PeriHub does with it

- **Always (read-only):** get the firmware version, the mode, the polling rate and the DPI
  (`0x21`, or `0x20` when the mouse does not support `0x21`), on keyboards the physical layout
  (`0x41`), and behind a receiver the battery level (`0x0f`). Nothing is set.
- **Experimental DPI and polling rate on mice, behind the No warranty box:** only on `Kind::Mouse`
  models whose initial read succeeded (never on keyboards, never on `SABRE V2 PRO`, never DPI on
  `KATAR PRO`, `M55 RGB PRO` or `HARPOON RGB WIRELESS` where sources disagree on the DPI property,
  never polling rate on `M75 AIR WIRELESS` or behind any wireless receiver), and refused while iCUE, OpenRGB,
  ckb-next or OpenLinkHub runs or in read-only mode. Each write temporarily allowlists only that
  property (`0x20`, or `0x21`+`0x22` within the model's DPI range, or `0x01` on channel 0 up to the
  model's maximum polling code), backs up the previous setting and arms a `pending-undo` mark on
  disk first, reads the setting back immediately (undoing on mismatch), and reverts automatically
  after 15 seconds in the interface (20 seconds in the core, or on quit/reopen if unconfirmed)
  unless the user keeps the change.
- **Experimental lighting, off by default and only for the current session:** switch to software
  mode, open the lighting handle, write one colour to every LED, send the keep-alive every 20
  seconds; switch back to hardware mode when it is turned off, when PeriHub quits, or when any
  command fails. Outside a scoped DPI or polling rate write above, only commands `0x01` (property
  `0x03` only, values 1 and 2), `0x02`, `0x05`, `0x06` and `0x07` on handle 0, `0x0d` (handle 0,
  and only the lighting resource of the model: `0x22` on the models named above, `0x01` on the
  others) and `0x12` can be sent: everything else is refused by the code before it reaches the mouse.
- Lighting, DPI and polling rate writes are refused while another program that drives Corsair
  devices runs (iCUE, OpenRGB, ckb-next, OpenLinkHub), and lighting is given back if one starts.
  After turning lighting on, the user has 15 seconds to confirm that the device still works, or it
  is given back (20 seconds in the core, if the window is gone).
