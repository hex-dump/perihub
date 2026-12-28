# Logitech keyboards: backlight (0x1982) and Easy-Switch (0x1814)

What PeriHub reads from a Logitech HID++ 2.0 keyboard that lists these two features, on its own connection or
behind a receiver. The code is `crates/perihub-core/src/hidpp/keyboard_state.rs`; it is read once, with the rest of
`UnsupportedDevice` (`hidpp/receiver.rs`), and shown on the device page and in the test report (issue #181, the
MX Keys Mini over Bluetooth).

**Sources.** Facts only, in our own words, no code copied: Solaar (GPL-2.0, master of 2026-12:
`lib/logitech_receiver/hidpp20.py`, class `Backlight`, and `settings_templates.py`, the `Backlight2*` and
`ChangeHost` settings, which also say that 0x1814 function 1 is sent without waiting for a reply). Logitech's own
public HID++ 2.0 repository (`Logitech/cpg-docs`) lists both features by name and documents only the root feature
(0x0000) in full. No decompiled Logitech software was used. Feature ids as in the keyboards' own feature tables
(the MX Keys through a Unifying receiver lists 0x1814 and 0x1982, issue #173).

## What is sent

Only reads (`READ_ONLY_CALLS` in `hidpp/mod.rs`, enforced by `Access::ReadOnly`):

| Feature | Function | Answer |
|---|---|---|
| 0x1814 Easy-Switch | 0 | byte 0: number of hosts; byte 1: the current host, counted from 0 |
| 0x1982 backlight | 0 | byte 0: enabled; byte 1: options, the mode in bits 3 and 4; byte 2: modes offered (bit 3 automatic, bit 4 after a key press, bit 5 fixed level); bytes 3-4: effects; byte 5: level; bytes 6-7, 8-9 and 10-11: how long it stays lit with the hands away, with them near and on external power (little endian, units of 5 seconds) |
| 0x1982 backlight | 2 | byte 0: how many levels there are; only asked from version 3 of the feature on, where Solaar uses it |

## What is not sent, and why

- 0x1814 function 1 **switches the keyboard to another computer**: it leaves this one, and PeriHub cannot bring it
  back. Not offered.
- 0x1982 function 1 **sets** the backlight. On versions 1 to 3 of the feature it is not offered: whether it is kept in
  the keyboard's memory is not documented, and no tester's report shows what the keyboard answers. Version 4 is below.
- A keyboard advertising 0x1B04 can report its controls. Fn assignments and software diversion are unavailable on MX Keys (#173) and MX Keys Mini (#181).

## Version 4: the backlight of the Alto Keys, on, off and level (experimental)

**Sources.** The Alto Keys K98M of [issue #583](https://github.com/hex-dump/perihub/issues/583) (PeriHub's own reads,
through a Logi Bolt receiver); Solaar's [issue 3248](https://github.com/pwr-Solaar/Solaar/issues/3248) (an Alto Keys
K75M refuses the shorter message of version 3 with HID++ error 2, invalid argument) and Solaar's open
[pull request 3399](https://github.com/pwr-Solaar/Solaar/pull/3399) (GPL-2.0, facts only, no code copied), whose author
turned a K98M's backlight on at level 2 through a Bolt receiver. That pull request is neither merged nor reviewed.

What differs from version 3 when it is read (function 0):

- none of the three mode bits of byte 2 is set (the K98M answers `45`, the K75M `00`), and the mode in byte 1 is 0;
- byte 1 has other bits set (`25` on the K98M: bit 5 too), whose meaning is not known;
- bytes 12-13 hold a fourth delay, in the same units. Which one it is, is not known.

The K98M answers `01 25 45 03 00 03 03 00 06 00 3c 00 06 00 00 00`: on, level 3, delays 15, 30, 300 and 30 s. Function 2
answers 8 levels, so the level goes from 0 to 7. While the backlight is off, the level may read 0 (pull request 3399).

**Function 1, 16 bytes**: enabled (0 or 1), the options byte, `ff` (the effects stay as they are), the level, the four
delays (little endian), then four zeros.

PeriHub reads function 0 just before, sends the options and the four delays back as they were, and changes only the
first byte and the level. It then reads function 0 again: on or off, the level (while it is on), the options and the
delays must be what was asked, or the page says so. Pull request 3399 sends one value in all four delays instead, which
would lose the keyboard's own; the K98M of issue #583 accepts them kept apart (see below). A keyboard that does not accept it is
expected to answer with an error and change nothing, and PeriHub then sends nothing else.

It is offered only on a keyboard (kind 0) whose Fn keys PeriHub can change, on version 4 exactly, and only when the
answer looks as above: enabled 0 or 1, no mode bit, mode 0, more than one level and a level within them. Any other
answer leaves the backlight read only. Not offered: changing the delays.

It is set once, when the user asks, never again at a connection, because the keyboard has backlight keys of its own.
Whether it keeps the setting while turned off is not known. PeriHub keeps in its settings whether the backlight was on,
and its level, before the first change, for **Back to the device's own wheels and buttons**.

**Tried** by the owner of issue #583 on a K98M through a Bolt receiver on Linux (2026-12-28):

- off, on, and levels 0, 1, 4, 5 and 7 were accepted and work, with the options and the four different delays unchanged;
- turned on again after off with level 7, it took level 4 both times, and still read 4 after 1.5 seconds; a level sent
  while it is on is taken. So when a keyboard just turned on is at another level, PeriHub sends the same change once
  more, then checks it;
- the first delay set to 5 s, then the second to 50 s (the others as they were), were accepted and read back, but the
  owner saw no difference in how long the light stayed on. What the delays do on version 4 is not known, so PeriHub does
  not offer them.

Not reported yet: putting its own back, and whether the setting is kept while the keyboard is turned off.
