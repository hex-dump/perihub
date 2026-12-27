# SinoWealth keyboards with the USB id 258a:013b

How PeriHub reads the lighting in use from the keyboards that answer to `258a:013b`. PeriHub reads one report and changes
nothing. A CYBERLYNX AG63 (issue #516) has been read with PeriHub 0.18.1 on Windows; the meaning of the values is not
yet confirmed on it.

`258a` is SinoWealth, who makes the controller. The id is not a model: an AJAZZ AK820 (the white-light version with a
cable), a T-Dagger Bora Lite, an AJAZZ / NACODEX NK68, a MageGee MK Star 61 and a CYBERLYNX AG63 all have it, and so do
others. None of them says which one it is (the USB strings of an AK820 and of the keyboard of issue #361 are the same,
"Sino Wealth" and "USB Keyboard"), so PeriHub names the keyboard by its id.

## Sources

No code was copied. Only what someone saw on a keyboard is used.

- **[hideck](https://github.com/darel919/hideck)** (MIT), commit `ded2484`, `docs/profiles/ajazz-ak820-monochrome.md`:
  live tests on a real AK820 with macOS's own HID calls. Seen on the keyboard: report `0a` can be read and written; byte
  1 changes the effect, byte 3 the speed (as 6 minus the speed), byte 4 the brightness; byte 2 was seen as `00`, `01`,
  `03` and `84` and changed nothing; byte 9 is `93` and byte 14 `0a`, and the keyboard keeps them; the values after a
  factory reset (effect 4, speed byte 3, brightness 4) and those of the keyboard as it was bought (effect 18, speed byte
  2, brightness 2). The same page also compares with AJAZZ's Windows program, an XML file of it and the names of another
  program: **none of that is used here**, so the effects have no names in PeriHub.
- **[T-Dagger Lighting Control Panel](https://github.com/OBSTar-debug/T-Dagger-Lighting-Control-Panel)** (Unlicense),
  commit `3597195`, `src/ControlPanel.cs` and `README.md`: tried on a real Bora Lite, on Windows. It reads report `0a`
  from the vendor collection whose feature report is 42 bytes long, before and after each change, and finds the same three
  bytes; how long each effect takes at each speed was measured on video, so speed 1 is the slow end. Every report its
  author saw had `93` in byte 9, `10` in byte 14 and zeros from byte 15 on. The keyboard sometimes refuses a request
  while it is busy: the program asks again after a short wait.
- **[mk-star-61-rgb](https://github.com/JanGunar/mk-star-61-rgb)** (no licence given: facts only), commit `fad8697`,
  `hid_controller.py` and `index.html`: a program for a MK Star 61 on Linux that reads report `0a` on interface 1 with the
  effect in byte 1, the speed in byte 3 (a smaller number is faster) and the brightness in byte 4.
- **[nk68_ctl](https://github.com/ehfz/nk68_ctl)** (MIT), commit `14a67dc`, `src/nk68.c`: a program for the NK68 on
  Linux that **does not agree**, see [below](#one-id-two-layouts). It does not say how its layout was found, so PeriHub
  uses it only as a reason to say less.
- **The device request of issue #361** (PeriHub 0.15.0 on Windows): the report descriptors, and the answers to the reads
  PeriHub makes for a request, also seen in the USB recording that came with it.
- **The test report of issue #516** (PeriHub 0.18.1 on Windows, CYBERLYNX AG63): the first report from PeriHub's driver.
  It confirms the report descriptor of collection `0a` (`06 00 ff 09 01 a1 01 85 0a 09 00 15 00 26 ff 00 75 08 95 29 b1
  02 c0`, 42 bytes) and the same shape of feature report `0a` (`93` at byte 9, `0a` at byte 14, zeros after it).

Left out on purpose, although they are about the same id: projects whose facts come from disassembling a keyboard's
firmware or a maker's program (the firmware analysis of a Machenike keyboard and the programs that cite it, and
sindri-led-red-dragon).

## Collections

From the descriptors of issue #361. Everything of interest is on USB interface 1, which holds, each as a top-level
collection of its own:

| Usage page, usage | Reports | What it is |
|---|---|---|
| `0001`/`0080`, `000c`/`0001` | `01`, `02` in | power keys, media keys |
| `0001`/`0006` | `06` in, 120 bits, one per key | **what is typed**, when more keys are down than interface 0 can say |
| `0001`/`0002` | `0d` in | a mouse |
| `ff00`/`0001` | `05` feature, 6 bytes | not used |
| `ff00`/`0001` | `09` feature, 505 bytes | the key table (hideck); reads back as zeros |
| `ff00`/`0001` | `0a` feature, **42 bytes** | the lighting |
| `ff00`/`0001` | `0b` feature, 127 bytes | keys lit by one effect (T-Dagger panel) |
| `ff00`/`0001` | `0c` feature, 1921 bytes | not known |

Lengths count the report number. **On Windows** each collection has a path of its own, and five of them have the same usage
page and usage: the right one is told by its report descriptor. **On Linux** interface 1 is one hidraw node, which also
carries report `06`. A rule that opened it would let any program running as the user read what is typed, so PeriHub has
no rule for it and does not open the keyboard there.

## The read

One HID GET_REPORT for feature report `0a`, 42 bytes. Nothing is sent before it: no request is written to the keyboard.

What came back in issue #361:

```
0a 01 01 03 04 00 00 00 00 93 00 00 00 00 0a 00 … 00   (42 bytes)
```

| Byte | What | Values seen or tried on a keyboard |
|---|---|---|
| 0 | report number | `0a` |
| 1 | effect, a number | 0 to 21 on an AK820, 0 to 12 on a Bora Lite; 0 is off on both |
| 2 | changes nothing on an AK820 | `00`, `01`, `03`, `84` |
| 3 | 6 minus the speed | 1 to 5: speed 5 (fast) to speed 1 (slow) |
| 4 | brightness | 0 to 5 |
| 9 | fixed | `93` |
| 14 | fixed | `0a` (AK820, issue #361), `10` (Bora Lite) |
| 15–41 | zeros | |

The answer of issue #361 has this shape: effect 1, speed 3, brightness 4. Nobody wrote down what the keyboard was doing at
that moment, so it confirms the shape of the report and not the meaning of the values.

What came back in issue #516 (CYBERLYNX AG63, PeriHub 0.18.1 on Windows):

```
0a 01 01 02 03 00 00 00 00 93 00 00 00 00 0a 00 … 00   (42 bytes)
```

It has the same shape (`93` in byte 9, `0a` in byte 14, zeros from byte 15 on). PeriHub reads it as effect 1, speed
`4 of 5, or 2 of 5 on an NK68`, brightness `3 of 5`. The tester did not report the active lighting values on the
keyboard or send a capture of the official software, so it stays read-only on Windows.

The reads of report `05` and `0b` got no answer in issue #361, and `09` came back empty: PeriHub asks for none of them.

### One id, two layouts

nk68_ctl reads and writes the effect in **byte 2** (0 to 12), always writes `08` in byte 1, and takes byte 3 as the speed
itself (1 to 5), not as 6 minus the speed. The brightness is in byte 4 as on the others. It writes the same `93` and `0a`
in bytes 9 and 14, so **the report does not say which of the two layouts it has**. Either the NK68 has a firmware of its
own, or that program is wrong about it: nothing public tells which.

So PeriHub shows a single value only where both layouts give the same one, as they do for every value in issue #361.
Otherwise it shows both and says whose the second is, for example "4, or 1 on an NK68". A byte 2 above 12 cannot be an
effect of the NK68's, so then there is only one reading.

## What PeriHub does

1. It opens, on Windows only, the `ff00` collection of interface 1 whose descriptor declares feature report `0a`.
2. It checks in that descriptor that the report is 42 bytes long. A keyboard with this id and other reports is asked for
   nothing.
3. It reads the report, and again after 120 and 240 ms if the keyboard refuses it or answers something else.
4. It shows effect (a number), speed and brightness if **all** of this holds: 42 bytes, report number `0a`, `93` in byte 9,
   `0a` or `10` in byte 14, zeros from byte 15 on, effect at most 21, speed byte 1 to 5, brightness at most 5. Otherwise it
   says "unexpected answer" and shows no value; the test report has the bytes.

The driver's list of commands is **empty**. Reading a feature report does not go through that list, and an entry for report
`0a` would allow writing it: with an empty list no report of any kind can be sent.

## Not done

Changing the lighting (the programs above do it by writing report `0a`, which stays in the keyboard): with two layouts
under one id, a write could set something else than what was asked. Names for the effects: they differ between keyboards or
come from the makers' programs. The key table, the keys lit by one effect, and report `0c`. A
[recording of the keyboard's own program](../captures.md), with the model's name, would help with all of them, above all from
an NK68.
