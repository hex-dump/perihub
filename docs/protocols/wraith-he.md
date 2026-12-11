# Wraith W60 and Artery W669 keyboards (WIN60 HE / X68HE platform)

The Wraith W60 (`2e3c:c368`) and `2e3c:c365` keyboards on the same W669 platform (such as the AULA WIN60 HE and the
X68HE of [issue #123](https://github.com/hex-dump/perihub/issues/123)) are magnetic (Hall effect) keyboards. `2e3c` is
the vendor id of Artery, the maker of their microcontroller. Both share USB interface 2, usage page `ff1b`, usage
`0091` with identical 64-byte input/output reports on report id `01` (confirmed by #123's report descriptor). PeriHub reads the
model and the lighting and changes the lighting (experimental); nothing else is written.

Source, in PeriHub's own words: [AulaControl](https://github.com/sgtflixy/AulaControl) (Apache-2.0, commit
9a526ee), which documents the WIN60 HE and confirms the lighting and per-key actuation on a real keyboard.

**Confirmed on a W60** (firmware V3.22.19, Windows, PeriHub 0.8.4, report in issue #35): the report descriptor
(`06 1b ff 09 91 a1 01 85 01` and an input and an output report of 63 bytes, number `01`), the device-info reads
and the two lighting reads below answer as documented for the WIN60 HE. Writing has not been tried.

**Confirmed on a W669 keyboard** (model `W669,33,KB,YC,YC75WproHEARGB,V3.22.02`, firmware V3.22.02, Windows, PeriHub
0.11.1, report in [issue #254](https://github.com/hex-dump/perihub/issues/254)): the same descriptor and the same
reads. The key lighting read `00 03 02 ff ff ff ff ff ff` (Static, speed 3, brightness 2, white, second colour white)
and the side lighting `02 03 02 ff 00 …` (Wave, speed 3, brightness 2, red). Writing has not been tried. The model
field holds the platform, the number `33`, `KB`, a two-letter code (`YC`) and a product code (`YC75WproHEARGB`):
no commercial name, so PeriHub shows the field as it is and does not name the keyboard from it.

## Transport

- Output report number `01` with 63 bytes; the answer is input report `01` with 63 bytes.
- A request: command, second byte, `00`, an index, then its values. The answer repeats the command and has `00 00`
  after it, then the index, a length and the values (checked on the W60: the lighting request's `01` is not repeated).

## Reads

| Request | Answer |
|---|---|
| `0d 00 00 00` | two answers: the model and the build date. Byte 4 of the answer is the index: `00` is the model, `01` the build date. The text follows a length byte (always `32` on the W60, even when the text is shorter: the rest is zeros) |
| `07 01` | the key lighting, 12 values (below) |
| `08 01` | the same for the side lighting |

On the W60 (firmware V3.22.19): the model is `W669,34,KB,ML,AP61HEARGB,V3.22.19` and the date `Aug  6 2026,13:31:21`.
`W669` is the platform's name, the same as on the WIN60 HE (`W669,34,KB,SI,SI2825KZHEARGB,V3.17.07`). The version is
the last field of the model. Which of the two answers comes first depends on the keyboard's last session: PeriHub
tells them apart by the index, not by the text.

A lighting answer is `<command> 00 00 00 0c` and then 12 values (the answer's second byte is `00`, not the `01` of the
request; the length is `0c`, where AulaControl's write frame has `0e`):

| Value | Meaning |
|---|---|
| 0 | mode (a number, see below) |
| 1 | speed, 0 to 4 |
| 2 | brightness, 0 to 4 |
| 3–5 | colour, R G B |
| 6–8 | second colour, R G B |
| 9 | direction (a number; what it means per effect is not known) |
| 10 | full colour: 0 fixed colour, 1 the effect cycles through all colours (AulaControl, on a WIN60 HE) |
| 11 | not documented: PeriHub shows it as a number |

As read on the W60: the key lighting `10 04 04 ff ff ff 00 ff ff 00 00 00` is mode 16, speed 4, brightness 4, colour
white, second colour cyan, direction 0, full colour off, last value 0. The side lighting
`05 04 03 ff 00 00 00 ff 00 00 01 01` is mode 5, speed 4, brightness 3, colour red, second colour green, direction 0,
full colour on, last value 1. (On a WIN60 HE, AulaControl's capture of the side lighting has the last value 0 with
full colour on.)

Modes: AulaControl lists the WIN60 HE's effect numbers (Static 0, Breath 1, Wave 2, Neon 3, Radar 4, Reactive 6,
Aurora 7, Ripple 8, Twinkle 9, Custom 10, Cross 11, SpeedRespond 12, AutoRipple 14, Striation 15, Fireworks 16) and
says 5 and 13 have no button. The W60 reports 5 for its side lighting, a number AulaControl says no button sends, so the
W60's list may differ. PeriHub shows the number until a tester says what the W60's page calls modes 16 and 5.

## Key travel

While the vendor's travel test runs, the collection sends one report per key movement with how far the key is
pressed (`21 00 00 00 05 01 03 02 <travel>`, in AulaControl's captures). PeriHub never asks for it and skips
such reports. But any program that can open the collection could, so **on Linux PeriHub does not open this
keyboard yet**: it will take a rule the user turns on, as for QMK keyboards. On Windows, programs can open the
collection without any rule.

## Changing the lighting (experimental)

A write is the read's request with the second byte `00` instead of `01`, a length of `0e` and the 12 values of the
answer in the same order, then zeros (report number `01` first, 64 bytes):

```
01 <07 key | 08 side> 00 00 00 0e <mode> <speed> <brightness> <R G B> <R G B second> <direction> <full colour> <last> 00 00 …
```

What it rests on, and nothing more:

- AulaControl's captures of what the vendor's page sends: Static, red, speed 4, brightness 3 is
  `07 00 00 00 0e 00 04 03 ff 00 00 …`, and the Custom effect's closing frame, with mode 10, speed 4, brightness 4 and
  green, is `07 00 00 00 0e 0a 04 04 00 ff 00 …`. The values come in the order of the answers read on the W60 and on the
  W669 (#35, #254), and AulaControl wrote and read back a lighting on a WIN60 HE to check that order (speed and
  brightness had first been swapped, and the round trip showed it).
- The side lighting (`08`) is the same frame with the other command: AulaControl never wrote it on hardware, and PeriHub
  has not either.
- The last value is sent as it was read: AulaControl always sends 0, and the W60's side lighting reads 1, so a write
  of 0 might change it. The two bytes after it (the length says 14, the answer 12) are 0.
- The keyboard may or may not answer a write (AulaControl saw it succeed without an answer). PeriHub waits 300 ms for
  one, drops what arrives in the next 50 ms so that none is taken for the answer to the next read, and then reads the
  lighting back: that read decides whether the change took effect, and a change that does not read back is undone.

The page offers, for each of the two zones: the effect (the numbers of the list above, except 10 Custom, whose per-key
colours PeriHub does not write, and 100, the microphone effect), the speed and the brightness (0 to 4, brightness in
steps of 25 %), the colour and the second colour, the direction (0 or 1, plus the number the keyboard had if it is
another: what a direction does depends on the effect and is not documented) and full colour (off or on). The second
colour has a row of its own on the page. An effect the keyboard is in that is not in the list (the W60's side lighting
reads 5) is shown as a number and is kept unless it is changed. Which effects the side lighting has is not known: the
numbers are the ones listed for the key lighting.

The vendor's page has no save button, so PeriHub takes the lighting as kept by the keyboard (no separate Save to
memory); whether it survives unplugging has not been checked on any keyboard.

## Left out for now

Everything else AulaControl documents is left out, on purpose: it says it recovered per-key colours (`09`), actuation
and rapid trigger (`21`), SOCD (`24`) and the key map of the WIN60 HE by reading the source of the vendor's page,
and PeriHub takes no facts from the source of a vendor's software or web driver. What its captures of the page's
traffic show on their own (a single key's trigger travel written for the key A, `21 00 00 00 18 0c 00 …`) is not
enough to write or read any key without the key matrix of each keyboard, which differs between the WIN60 HE, the W60
and the W669 and which no capture of traffic gives. They wait for captures from a tester's own keyboard with
`docs/captures.md` (the guide for them is on issue #35): per-key colours, the Custom effect, actuation and rapid trigger,
SOCD, key remapping, profiles and the polling rate.
