# Redragon K708 Pro (EVision, `320f:511b` on the cable, `320f:511c` dongle)

What the Redragon K708 Pro's own Windows app sends to the keyboard, written from USB captures of that app made by a
PeriHub contributor on their own keyboard (see "Sources"). Nothing here comes from reading or decompiling the app,
or from another project. PeriHub has **no driver** for this keyboard from this page: it is a description only.

The frame turned out to be the one in [evision.md](evision.md); this page was written from the captures alone and
does not rely on that page. Where the captures disagree with it (interface, mode names), both are noted below.

## Devices

| Id | What | Seen in the captures |
|---|---|---|
| `320f:511b` | the keyboard on its USB cable ("Gaming KB") | every command of the app went to it |
| `320f:511c` | the 2.4 GHz receiver ("2.4G Wireless Receiver") | plugged in on the same hub; only polled (see "Receiver") |

## Transport

- Interrupt transfers on **interface 2**: requests on **OUT endpoint `0x05`**, answers on **IN endpoint `0x82`**.
  No HID SET_REPORT control transfer (bmRequestType `0x21`) was sent to either device in any capture.
- Every request and answer is **64 bytes, report number `04`** (byte 0), the report number included.
- Each request is answered on `0x82` with the same 8-byte header; a read's answer carries the data, a write's
  answer echoes the data written. In all 4,400 answers of the keyboard, byte 7 was `00`.

| Byte | Request |
|---|---|
| 0 | `04` |
| 1–2 | checksum: sum of bytes 3 to 63, 16 bits, low byte first (true for every one of the 4,403 requests captured) |
| 3 | command |
| 4 | number of data bytes, at most `0x38` (56) |
| 5–6 | offset into the command's table, low byte first |
| 7 | `00` |
| 8– | data (byte 4 of them), then zeros to 64 bytes |

The answer to a write carries the request's own checksum in bytes 1–2.

**Begin / end.** Every change the app makes is wrapped in `04 01 00 01` (command `01`, begin) and `04 02 00 02`
(command `02`, end), rest zeros: with no data the checksum is the command itself. The app's start-up reads (`07`,
`1b`) were wrapped the same way.

A table larger than 56 bytes goes in chunks of `0x38` at offsets moving on by `0x38`; the 384-byte tables (`07`,
`09`, `0b`) are 6 × `0x38` at `0x000`…`0x118` plus 1 × `0x30` at `0x150`.

## Commands seen

| Cmd | Dir | Data / offsets | Meaning (from what the app did around it) |
|---|---|---|---|
| `01` | W | none | begin |
| `02` | W | none | end |
| `03` | R | 7 bytes at 0 (polled about every 5 s); 37 bytes at 0 once at start-up | status / device info |
| `05` | R | 1 byte at 0; 8 bytes at 1 (polled about every 5 s); `0x31` bytes at 0 at start-up | read the lighting/settings table |
| `06` | W | `0x31` (49) bytes at 0, one packet | write the lighting/settings table |
| `07` | R | 384 bytes in 7 chunks | read the key table |
| `09` | W | 384 bytes in 7 chunks | write the key table |
| `0b` | W | 384 bytes in 7 chunks | write the colours per key |
| `15` | W | `0x26` bytes at 0 | write a macro |
| `1a` | R | 6 bytes at 0 (polled about every 5 s) | battery |
| `1b` | R | `0x38` at 0, `0x38` at `0x38`, `0x10` at `0x70` | key-slot → LED table |
| `23` | W | none | start a screen image upload |
| `21` | W | 65,536 bytes in `0x38`-byte chunks | screen image data |

### `03` status / info

- 7 bytes: `aa 55 00 00 03 80 18`, the same in every poll. `0x80` = 128, the number of entries in the key and
  colour tables below; the other bytes are not decoded.
- 37 bytes (start-up): `aa 55 00 00 03 80 18 00 02` then zeros to byte 20, then `0f 32 1b 51` (bytes 21–24: VID
  `320f` and PID `511b`, low byte first), `00 01 00 06 02 06 f0 87 03 12 55 00`. Bytes 25–36 are not decoded.

### `05` / `06` lighting and settings table (49 bytes)

`06` always writes the whole 49 bytes at offset 0 in one packet; the app re-sends it after every change, and also
right before a screen upload. `05` reads the same table: 49 bytes at 0 at start-up, and bytes 1–8 (offset 1,
8 bytes) in its 5-second poll. `p[n]` below is data byte n (frame byte 8 + n).

| p[n] | Meaning |
|---|---|
| 0 | `00` (the 1-byte read at offset 0 answered `00` in every capture, also after the app switched to its second profile) |
| 1 | mode, see below |
| 2 | brightness: `05` with the slider at its maximum, `02` with it at about 40 %. The app's slider looks like a 0–5 scale; the minimum was not captured |
| 3 | speed, **lower = faster**: `03` as found; moving the slider right gave `02`, moving it left gave `04` |
| 4 | `00` in every capture (the app's direction choice was never changed; probably direction, unverified) |
| 5 | multicolour: `01` with the app's rainbow swatch picked, `00` after picking a solid colour |
| 6–8 | colour R, G, B (`ff 00 00` red swatch; `31 53 ff` blue swatch; `00 d7 0f` green swatch; typed values such as `ff 19 19` came through as typed) |
| 9–12 | `00` |
| 13–20 | `b4 00 ff 00 ff 00 00 ff`; on the app's newly made second profile p[20] was `01` |
| 21–30 | `00` |
| 31 | `ff` |
| 32 | `00` |
| 33 | `00`; `01` in the writes sent right before a screen upload |
| 34 | `01` |
| 35–41 | **clock, BCD**: seconds, minutes, hours, weekday, day, month, year (e.g. `50 06 23 03 23 12 26` = 23:06:50, Wednesday (`03`), 23-12-26). Every `06` write sets the keyboard's clock |
| 42 | `00` |
| 43 | `64` |
| 44–46 | `00` |
| 47 | `01` |
| 48 | `00` |

Modes written by the app (p[1]) are the 1-based position of the mode in the app's list:

| Code | App name | How it is known |
|---|---|---|
| `01` | Normal (static) | written (`06`) |
| `02` | Breath | written |
| `03` | Spectrum | **read only**: the selection was made outside a capture, the keyboard's polled `05` answered `03` |
| `05` | Rain | written |
| `0a` | Corrugated | written; the mode the keyboard was in when found |
| `13` | Custom (colours per key) | written |

The app's list, in order: 1 Normal, 2 Breath, 3 Spectrum, 4 Traverse, 5 Rain, 6 Ripples, 7 Stars, 8 Reaction,
9 Stream, 10 Corrugated, 11 Cartoon, 12 Wave, 13 Serpentine, 14 Roll, 15 Flowers, 16 Scan, 17 Surmount, 18 Speed,
19 Custom, 20 Off, 21 Audio wave, 22 Light And Shadow. Codes for the entries not in the table above were not
captured: that they follow the list position is a guess. (The names differ from the mode names in
[evision.md](evision.md) for the same numbers; these are the K708 app's own.)

The table as found (and as left at the end): `00 0a 05 03 00 01 ff ff ff 00 00 00 00 b4 00 ff 00 ff 00 00 ff`, zeros,
`ff 00 00 01` + clock + `00 64 00 00 00 01 00`: Corrugated, brightness 5, speed 3, multicolour, white.

### `0b` colours per key

384 bytes = 128 slots × R, G, B, in key-table slot order (Esc first). Slots without an LED are `00 00 00`. When the
app switched to Custom it sent the table once filled with `83 6b 83`, then filled with the colour in use; painting
Esc green changed only the first three bytes (`00 d7 0f`). While the Custom page is open, the app re-sends the
whole table, then a `06` write, about every 0.4 s, each in its own begin/end. 84 slots carry an LED, exactly the
slots that `1b` does not mark `ff`.

### `07` / `09` key table

384 bytes = 128 entries of 3 bytes, in physical order starting with Esc; the slots go 16 to a row (Esc, F1–F12, then
three empty slots; then the number row from slot 16).

- A key: `20 00 <HID usage>` (Esc `20 00 29`, F1 `20 00 3a`, A `20 00 04`, CapsLock `20 00 39`).
- An empty slot: `20 00 00` (41 entries).
- Seven entries have the form `20 <b> 00`, with `b` = `01`, `02`, `04`, `08`, `10`, `20`, `40` in the slots of the
  bottom-row and shift keys; that `b` is the bit of the HID modifier byte (`01` left Ctrl … `40` right Alt) fits
  their positions but was not tested.
- Four entries are `a0 <x> 00` (`a0 2a`, `a0 01`, `a0 17`, `a0 16`): not decoded.
- A macro: `70 00 <macro number>`; CapsLock became `70 00 00` (macro 0) when the app assigned it a macro.

Writing (`09`) sends all seven chunks inside one begin/end. See "Unknowns" for what the app actually sent.

### `15` macro

One write of `0x26` (38) bytes at 0, sent before the key-table write that assigns it. Captured for a macro of
A down, 79 ms, A up, 484 ms, B down, 62 ms, B up:

```
aa 55 26 00 01 00 5c 00 43 00 3a 00 5c 00 55 00 12 00 04 00 72 00 | 4f 00 8a 04 | e4 01 0a 04 | 3e 00 8a 05 | 00 00 0a 05
```

- The tail is 4 events of 4 bytes: delay (16 bits, low byte first, ms), then the event: `8a <usage>` key down,
  `0a <usage>` key up (`04` A, `05` B).
- `04 00` before the events is the number of events. `26 00` is the length (38).
- `5c 00 43 00 3a 00 5c 00 55 00` is UTF-16 text `\C:\U`, most likely leftover memory of the app. `01 00`,
  `12 00` and `72 00` are not decoded. Only one macro was captured, so where a second macro would go is not known.

### `1a` battery

6 bytes: `64 01 00 00 00 00` in every poll: `0x64` = 100 %. The `01` did not change (the keyboard was on its cable
throughout); it may be charging / cable, unverified.

### `1b` key-slot → LED table

Read once at start-up: 112 bytes, one per key-table slot (slots 0–111), holding the slot's own number or `ff`
where the slot has no LED (`00 01 … 0c ff ff ff 10 11 …`); no slot maps to another number. Then 16 bytes not
decoded: `00 0c 00 6b 00 24 00 7c 18 e4 18 e4 18 e4 18 e4`.

### `23` + `21` screen image upload

The keyboard has a 240 × 135 colour screen. One upload, as sent by the app:

1. begin, `06` write with p[33] = `01`, end;
2. `04 23 00 23` (command `23`, no data);
3. 1,171 × command `21`: 1,170 chunks of `0x38` at offsets `0x0000`, `0x0038` … `0xffb8`, then one of `0x10` at
   `0xfff0`: **65,536 bytes**, about 1 packet per ms, without waiting for the answer to `23`;
4. end.

The image is **RGB565, big-endian**: a solid red frame is 64,800 bytes (240 × 135 × 2) of `f8 00`, followed by 736
bytes of padding (mostly zeros, with some leftover app memory). About 10 ms after `23` the keyboard sent a 3-byte IN
report `03 01 04` (report number `03`); the echo of `23` came about 230 ms later. Neither is decoded. The app sent the
whole upload three times for one click (about 2 s each).

## Receiver (`320f:511c`)

With the keyboard on its cable, the app polled the receiver too, with the 7-byte `03` read (`04 0a 00 03 07`), and
every answer was `04 0a 00 ff 07`: `ff` where the command should be. Nothing else was sent to it. What it answers
when the keyboard is connected over the air was not captured.

## Interface

The captures show interface 2, endpoints `0x05`/`0x82`, on `320f:511b`. [evision.md](evision.md) names interface 1
for the vendor collection of other EVision ids; the HID usage page of this interface was not looked at here.

## Unknowns

- **Spectrum's code was never captured as a write**: the selection was made outside a capture; only the read-back
  (`03`) is known. The codes of 16 other modes were not captured at all.
- **The app sent garbage in some key-table writes.** In four of six `09` writes (remap CapsLock to Esc, restore
  it, delete the macro, switch back to profile 1) the chunks held uninitialised memory of the app (ASCII
  fragments such as "Speed", "click", "value", "visible", "Red", "Blue", pointers), not a key table. The two
  well-formed writes (assign the macro; switch to profile 2) still differ from the table read back in two slots:
  slot 13 (empty in the read) was `dc fe 51`, and slot 76 (`20 00 87` in the read) was `20 00 00`. A later fresh
  start of the app read back the same table as at the first start, so the keyboard did not keep a garbage table
  (how it rejected or replaced it is not known). There is therefore **no clean capture of a remap to another
  key**, and nothing should be written to the key table from this page.
- **Macro header**: `01 00`, `12 00`, `72 00` and the text fragment are not understood; one macro only.
- **Receiver**: answers `ff` to the status read; whether it relays any command was not captured.
- p[4] (probably direction), p[13–20], p[31], p[34], p[43], p[47], the 37-byte info, the `1b` tail and the
  `03 01 04` report after `23` are not decoded.
- Profiles: making a second profile sent nothing; switching to it re-wrote the `06` table and the key table, and
  p[0] read `00` throughout. Whether the keyboard keeps several profiles itself is not known.
- Everything was captured on the cable (`511b`) with the keyboard at 100 % battery.

## Sources

- **USB captures of the Redragon K708-RGB-PRO app** (Windows) talking to the contributor's own K708 Pro on its
  cable, made on **2026-12-23** between 22:07 and 23:08 EST with **USBPcap** (root hub capture) and read in
  **Wireshark** and a small parser of the contributor's own. 37 captures, each of one action in the app (change mode,
  brightness, speed, colour, Custom colours, paint one key, upload a picture to the screen, remap CapsLock, record and
  assign a macro, add and switch profiles), plus start-up and a final read-back; every setting was put back as found
  at the end. The bytes above are copied from those captures. The capture files are not attached: some write payloads
  hold fragments of the app's process memory.
- **Clean room**: only what went over USB was used. The app was not decompiled, disassembled or otherwise read, and
  no other project, plugin or document (SignalRGB, OpenRGB or the [evision.md](evision.md) sources) was used for any
  fact on this page.
