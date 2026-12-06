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
- 0x1982 function 1 **sets** the backlight (enabled, options, level, delays; a "no change" byte for the effects).
  Whether it is kept in the keyboard's memory is not documented. Not offered until a tester's report shows what the
  keyboard answers and whether the setting survives a power cycle.
- A keyboard advertising 0x1B04 can report its controls. Fn assignments and software diversion are unavailable on MX Keys (#173) and MX Keys Mini (#181).
