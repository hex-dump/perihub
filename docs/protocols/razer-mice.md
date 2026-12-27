# Razer mice

How PeriHub talks to Razer mice. **No mouse has been tried with PeriHub yet.** This is written in PeriHub's own words
from facts found in [OpenRazer](https://github.com/openrazer/openrazer) (GPL-2.0, commit 477f4d6): the report layout,
the commands, and per mouse its USB interface, transaction ids, maximum DPI, its lights and the width of its custom
colour frame. No code was copied.
`tools/openrazer_facts.py` reads OpenRazer's driver and daemon as text and writes the facts into
`crates/perihub-core/src/peripheral/razer_models.rs`.

## Transport

- One **feature report** of 90 bytes, report number 0, sent to the mouse's USB interface (0, or 3 on some newer mice),
  then read back after a short wait (0.6 ms on most mice, up to 60 ms on some wireless mice on their cable).
- Bytes: status, transaction id, remaining packets (2 bytes, big-endian), protocol (0), data size, command class,
  command id, 80 bytes of arguments, a checksum (the XOR of bytes 2 to 87), and a reserved byte.
- In the answer, the status is `02` when the command was carried out, `01` while the mouse is busy (PeriHub reads
  again, five times at most), `03` failed, `04` timed out, `05` not supported.
- The answer must carry the same remaining packets, class and command as the request. PeriHub refuses one that
  does not, as OpenRazer does.
- Each mouse expects a given **transaction id**, `1f`, `3f` or `ff`, sometimes a different one per command. PeriHub
  uses the one OpenRazer uses for that mouse and command, and does not send a command where OpenRazer does not.

## Commands

| Class, command | What | Arguments |
|---|---|---|
| `00 81` | Read the firmware version | answer: major, minor |
| `04 85` | Read the DPI | `00` (current), or `01` (stored) on two old mice; answer: storage, X and Y, 2 bytes each, big-endian |
| `04 05` | Set the DPI | `01` (stored), X, Y, `00 00` |
| `00 85` | Read the polling rate | answer: `01` 1000 Hz, `02` 500 Hz, `08` 125 Hz |
| `00 05` | Set the polling rate | the same codes |
| `00 c0` | Read the polling rate, on the mice that go up to 8000 Hz (Viper V3 Pro over its dongle, Viper 8K, DeathAdder V3 and V4 Pro, Viper Mini SE) | answer: the rate in the second byte, `40` 125 Hz, `10` 500, `08` 1000, `04` 2000, `02` 4000, `01` 8000 |
| `00 40` | Set the polling rate on those mice | first argument `00`, then the code; OpenRazer sends it a second time with `01` first (on the Viper 8K with another transaction id) |
| `07 80`, `07 84` | Read the battery level and the charging state, on the mice with a battery | answer: level 0–255 and charging `00` or `01`, in the second byte; both with the same transaction id |
| `07 90`, `07 10` | Read and set the indicator light of the mouse's own wireless dongle (Viper V3 Pro) | mode `01` connection status, `02` battery status, `03` battery warning only; transaction id `ff` |
| `0f 84` | Read the brightness of one light | `01` (stored), LED; answer: storage, LED, brightness 0–255 |
| `0f 04` | Set the brightness of one light | `01` (stored), LED, brightness 0–255 |
| `03 83`, `03 03` | The same two on older mice | the same arguments |
| `0f 03` | One row of the custom colour frame | two unused bytes, row (`00` on a mouse), first and last column, then red, green and blue for each column |
| `0f 02` | Show the custom frame | `00` (not stored), LED `00`, effect `08` |

Everything else (the other lighting effects, DPI stages, the idle time and low-battery threshold, device mode, macros, firmware) is not in the list of
commands PeriHub may send. For the lights the list also holds the storage byte: a brightness only with `01`,
the effect only as `00 00 08`, so a stored effect never leaves PeriHub.

## Lights

The LEDs, by the id OpenRazer sends: `01` scroll wheel, `04` logo, `05` backlight, `10` right side, `11` left side.
Per mouse, `tools/openrazer_facts.py` keeps:

- **Brightness**: the lights OpenRazer's daemon offers a brightness for, where its driver reads and writes it
  with the same pair of commands and the same transaction id. PeriHub shows it in percent, writes it with
  storage `01` as OpenRazer does, reads it back, and on an undo writes back the exact value first read. A mouse
  that answers "not supported" is shown without its lights.
- **Custom frame**: where the daemon draws custom frames on a single row, with the class 0f frame command and
  the custom effect, both with the same transaction id. The number of columns is the daemon's matrix width.
  Most mice take the row in a packet of size `47`; the Mamba Elite and the newer Nagas take its own size, five
  bytes plus three per column. OpenRazer draws by sending the row first, then the effect.

OpenRazer has no command that reads the effect in use on these mice, and sends every effect other than the
custom frame with storage `01`. So PeriHub stores no effect: it offers only one colour, sent as a custom frame
with storage `00`, as a setting it cannot read back. What the mouse shows after it is unplugged has not been
checked.

## Observed on real hardware

- **Viper V3 Pro (Wireless, `1532:00c1`, firmware `v1.14`, issue #538)**: `04 85` returned `00 03 68 03 68 00 00`
  (`872` DPI on both axes, confirmed by the tester), `00 c0` returned `08` at argument byte 1 (`1000` Hz), `07 80`
  returned `9a` (`60 %`), `07 84` returned `00` (not charging) and `07 90` returned `03` (battery warning only). Because
  Razer's specifications document 1-DPI step adjustments for the Focus Pro 35K Gen-2 sensor (Viper V3 Pro `00c0`/`00c1`,
  Viper V3 Pro SE `00de`/`00df`, Basilisk V3 35K `00cb`, Basilisk V3 Pro 35K `00cc`/`00cd`/`00d6`/`00d7`) and the
  DeathAdder V4 Pro (`00be`/`00bf`), PeriHub uses a DPI step of 1 for those product ids and keeps 50 for all other Razer
  mice.
- **Naga Pro (Wired, `1532:008f`, firmware `v2.3`, issue #527)**: `00 81` returned `02 03` (`v2.3`), `04 85` returned
  `1600` DPI on both axes, `00 85` returned `01` (`1000` Hz), `07 80`/`07 84` returned `ff`/`01` (`100 %`, charging),
  and `0f 84` returned `01 04 54` (logo) and `01 01 54` (scroll wheel). Raw byte `0x54` (84 of 255) is `32.94 %`, shown
  as `33 %`, matching the 0-255 scale seen on other Razer devices (`0xff` = 100 %, `0xe0` = 88 %, `0xa8` = 66 %). The
  tester reported `[no]` for brightness at `33 %`; what Synapse displays on that unit is still open. The DPI save test
  (`1600 -> 1650 -> 1600`, including automatic undo) passed.

## Saving

OpenRazer's function that builds the DPI command takes a storage argument but always writes `01`, "variable storage":
the DPI goes to the mouse's memory. PeriHub sends it the same way, so it treats every change as one that stays: the
No warranty box the first time, a backup of the settings, a read-back, and the settings put back after 15 seconds
unless the user keeps the change.

## What PeriHub leaves out

- Receivers, docks and the wireless ids of wireless mice: some receivers can be shared with a keyboard. Wireless mice
  are reached on their USB cable. The exception is a mouse that is the only thing behind its own dongle, which
  OpenRazer documents as the mouse's class with the dongle's product id: the Viper V3 Pro and Pro SE
  (`1532:00c1`, `00df`), the DeathAdder V3 Pro (`00b7`, `00c3`) and the DeathAdder V3 HyperSpeed (`00c5`). They
  use the commands of the mouse on its cable, and the wait OpenRazer gives them (59.9 ms for the Viper V3 Pro, 31 ms
  for the others). The HyperPolling Wireless Dongle (`1532:00b3`) is left out: it pairs with different mice, so
  the DPI limit of what is behind it is not known.
  More ids of this kind, which OpenRazer documents as the mouse's own, are on the allow list `tools/auto-add.json`,
  with OpenRazer's facts for them at the same commit (the list is in that file, and the models are in
  `razer_models.rs`). They include the receivers of the Lancehead Wireless (`1532:006f`), Mamba Wireless (`0072`) and
  Basilisk Ultimate (`0088`), the dongles of the HyperSpeed mice, and the Cobra HyperSpeed on its cable (`00da`). Not
  tried with PeriHub.
- **A shared dongle is possible** for some of them: Razer says one keyboard and one mouse can be paired with each of
  its HyperSpeed Multi-Device dongles
  (https://mysupport.razer.com/app/answers/detail/a_id/4714). Which of the ids above can do it is not established
  here. PeriHub opens only the interface OpenRazer sends to and sends only mouse commands, but if another mouse was
  moved to such a dongle, the name and the DPI limit shown would be those of the dongle's own mouse.
  Razer ids that OpenRGB lists but OpenRazer does not (the BlackWidow V4 Pro 75% `02b3`/`02b4`, the Mamba Hyperflux
  `0069`, the Naga Classic `0093`) are left out: PeriHub's Razer tables are made from OpenRazer's facts only.
- Mice whose DPI or polling rate OpenRazer reads with another command (a one-byte DPI, the 8000 Hz polling of newer
  mice): shown where PeriHub can read them, not changed.
- DPI stages, lighting effects other than one colour, buttons and battery.
