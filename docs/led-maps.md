# LED maps

Many keyboards share one controller id. A `320f:5064` may be a Glorious GMMK TKL, a full-size Redragon or an Ajazz
board: they answer the same reads, but their LEDs are not in the same order, so PeriHub cannot know from the id which
key is under LED 37. An **LED map** says it. PeriHub uses maps today for the **EVision** keyboards (`evision.rs`); other
families keep the names their own protocol gives.

A map only **names** the LEDs on the keyboard's page and in its drawing. It never changes what is sent to a keyboard:
the colours per key are still written by LED position, exactly as before.

## What the user sees

On an EVision keyboard page, under the drawing:

- **Keyboard model (LED map)**: the map in use. The default is the full-size map PeriHub always had (OpenRGB's and
  OpenEVision's, ANSI and ISO keys together). Pick another shipped map, or one of your own. The choice is saved in
  PeriHub's settings (`led_map_choices`) under the keyboard's USB id (`vvvv:pppp`).
  PeriHub does not tell two keyboards with the same id apart (it does not read a serial number from these keyboards), so
  the choice is per id, not per physical keyboard. A map you pick also sets the size the keyboard is drawn in.
- **Edit LED map…**: opens the editor on the map in use.

## The editor

1. Click an LED in the grid (it is the LED matrix, row by row).
2. **Light this LED alone** turns every LED off except that one, so you can see where it is. This is the same
   colours-per-key change as any other on the page: it goes through the **No warranty** box, is read back, and is undone
   after 15 seconds unless you keep it (the keyboard keeps these changes in its flash, as for every EVision change; the
   undo puts your colours back). It needs the keyboard to be changeable and not in read-only mode. You can also edit
   the map without ever lighting an LED, from what you know of your keyboard.
3. Click the key it is under **on the drawing**. The key goes under that LED (a key is under one LED only, so it leaves
   the LED that held it) and the editor moves to the next LED with no key. **No key on this LED** marks an unused
   position; **This LED is the Fn key** marks Fn.
4. Name the map, optionally say in the notes which exact model you checked, and **Save as my map**. It is kept in the
   settings (`user_led_maps`) and picked for the keyboard.

To share it: **Copy to send in the issue** puts the map as text in a code block on the clipboard, ready to paste into the
GitHub issue about your keyboard. **Export to a file…** saves it as a `.json` file. **Import from a file…** and **Paste a
map…** read one back (a pasted issue comment may have text around the code block). A map you load is shown in the editor
and kept only when you save it, under a new id of your own.

## The file format

A map is one JSON object (format 1). Shipped maps are the files in `crates/perihub-core/data/led-maps/`.

```json
{
  "format": 1,
  "family": "evision",
  "id": "evision-tkl-ansi",
  "name": "TKL ANSI (a guess)",
  "size": "tkl",
  "layout": "ansi",
  "controllers": ["320f:505b", "320f:5000", "320f:5064"],
  "verified": false,
  "notes": "Where it comes from and what it is worth.",
  "columns": 21,
  "keys": [
    [41, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 0, 70, 71, 72, 0, 0, 0, 0],
    "… 5 more rows of 21 …"
  ]
}
```

| Field | Meaning |
|---|---|
| `format` | `1`. A map with another number is refused. |
| `family` | `"evision"`. |
| `id` | 1 to 48 lower-case letters, digits and hyphens. What the choice is saved under. |
| `name` | What the list shows, at most 80 characters, one line. |
| `size` | `"60"`, `"65"`, `"75"`, `"tkl"`, `"96"` or `"100"`. |
| `layout` | `"ansi"`, `"iso"`, `"jis"`, `"abnt"` or `"mixed"` (keys of both ANSI and ISO). |
| `controllers` | USB ids (`"320f:5064"`, lower case) it is meant for, at most 16; empty: any keyboard of the family. A map made for another id is still listed, marked. |
| `verified` | A tester checked it on a keyboard of this kind. Only maintainers set it: a map of the user's own is always saved as `false`. |
| `notes` | Optional text, at most 600 characters. |
| `columns` | LEDs in a row of the matrix: `21` for EVision. |
| `keys` | The rows of the matrix, top to bottom: LED `row * columns + column`. An EVision matrix has 6 rows of 21 (126 LEDs). Each entry is the HID usage of the key under the LED on the keyboard page (decimal: `4` to `164`, and `224` to `231` for the modifiers: left Ctrl, Shift, Alt, Win, then the right ones), `0` for no key, or `"fn"` for the Fn key, which has no usage. |

A map is refused, with the reason, if a field is out of range, the matrix is not 6 rows of 21, an entry is not a key
usage, or a key (or `fn`) is under two LEDs. A map file is at most 64 KB.

## The shipped maps

| Id | For |
|---|---|
| `evision-default` | The map PeriHub had before maps were files: OpenRGB's full-size ANSI map and OpenEVision's full-size ISO map of a `320f:505b` together (they agree but for three positions). Used until you pick another. |
| `evision-full-ansi`, `evision-full-iso` | The same without the keys the other layout has. |
| `evision-tkl-ansi`, `evision-tkl-iso` | **A guess**: the full-size map without the keypad columns. Nobody has checked the LED order of a TKL board; the editor is how to correct it. |
| `evision-gmmk-tkl-rgb` | The Glorious GMMK TKL RGB (ANSI, `320f:5064`), mapped on a real keyboard by the tester of issue #218 with the editor. Its LEDs run down the columns of the keyboard, not along its rows. `verified`. |
| `evision-blank` | No key named: to map a keyboard from scratch. |

Only `evision-gmmk-tkl-rgb` is `verified`. Shipped maps are listed for the keyboard but never picked on their own:
a `320f:5064` is also a full-size board, so the default stays until the user picks a map.

## Contributing a map

1. In PeriHub, open your keyboard's page, **Edit LED map…**, and map the LEDs as above. Put the exact model of your
   keyboard in the name or the notes.
2. **Copy to send in the issue** and paste it in the issue about your keyboard (or a new device issue), or attach the
   exported file.
3. A maintainer checks it (that it loads, that it names the keys of your layout) and adds it to
   `crates/perihub-core/data/led-maps/` as `<id>.json`, listed in `SHIPPED_FILES` in `crates/perihub-core/src/ledmap.rs`.
   The file must be in the form PeriHub exports (a test compares it); run `cargo test -p perihub-core ledmap`.

Only observations are used: what you saw light up on your own keyboard. Do not copy a map from the keyboard maker's
software.
