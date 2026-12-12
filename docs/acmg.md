# ACMG — Advanced Character iMaGery, version 1

ACMG is a picture written as text, like [CMG](https://www.cem.pp.ua/Akumarin/CMG_raylib): one
character is one pixel, one line is one row, and the picture can be read and drawn in any text
editor. ACMG keeps that, and adds what CMG cannot say:

| | CMG | ACMG |
|---|---|---|
| Colours | 94, fixed, one ASCII character each | any, with transparency, named; any Unicode character can be one (█, é, λ, 龍, 😀…), so over 200 000 at one character a pixel |
| Transparent pixels | none (a space shows the background) | a space |
| Layers | one | layers and groups, with opacity, blend mode, hidden, locked |
| Frames | one | any number, each with its duration; linked cels |
| Animation | none | tags with direction and colour |
| Other | none | palette ramps, slices (9-slice and pivot), symmetry, comments |
| Size | as long as the longest line | stated, so rows can be short and cels small |
| Specification | none | this page |

A CMG picture becomes an ACMG file by putting a few lines above it:

```text
ACMG 1
size 16 8
layer "Layer 1"
frame 100
cel "Layer 1"
<the CMG picture, as it is>
```

Without colours of its own, a file has CMG's 94, with CMG's characters.

## The file

- Text, UTF-8, lines ending in `\n` (`\r\n` is read too). The extension is `.acmg`.
- The first line is `ACMG 1`: the name and the version of the format.
- After it come **directives**, one per line: a word, then values separated by spaces. Blank lines
  and lines starting with `#` are ignored, and so is space at the start of a line, so the layer
  tree can be indented.
- **Pixel rows** follow a `cel` directive: exactly as many lines as the cel is tall, read as they
  are. In them, nothing is a comment and spaces count.
- Text values are in double quotes: `"Walk cycle"`. Inside, `\"` is a quote, `\\` a backslash and
  `\n` a newline.
- Numbers are whole decimal numbers. Frames are counted from 1, pixels from 0, `x` to the right
  and `y` down.
- Colours are `#RRGGBB`, or `#RRGGBBAA` with transparency.

## Directives

### The canvas

| Directive | Meaning |
|---|---|
| `size W H` | The canvas, 1 to 4096 pixels on a side. Required, before any cel. |
| `symmetry MODE [COUNT]` | How strokes are mirrored while drawing: `off`, `horizontal`, `vertical`, `both`, or `radial` with 2 to 16 copies. |

### Colours

A **key** is the one character that stands for a colour in the pixel rows. Any Unicode character
can be a key, except those that would not show as one character in its place in a text editor:

- space, which is the key for no colour, and other white space and control characters;
- invisible characters (zero-width spaces and joiners, direction marks, variation selectors,
  the soft hyphen and the like);
- combining marks, which join the character before them (U+0300–U+036F and the other
  combining blocks);
- right-to-left letters (Hebrew, Arabic and the like), which turn a row around;
- `"`, which starts a name. (`palette cmg` gives `"` a colour, as CMG does; it just cannot be
  named in a `color` line.)

Rows are read as characters, not bytes: `龍` is one pixel, however many bytes it takes.

Characters such as CJK ideographs take two places in most text editors, so a row with them
looks wider there than it is; the picture is the same. ACMS writes plain letters first, then
block elements (`█▓▒░`), then letters with accents, Greek, Cyrillic and Armenian, and wide
characters only when a sprite has more colours than those.

| Directive | Meaning |
|---|---|
| `color KEY #RRGGBB[AA] ["name"]` | A colour of the palette, at most 256 of them, in order. |
| `ink KEY #RRGGBB[AA]` | A colour pixels use that is not in the palette. |
| `palette cmg` | CMG's 94 colours, each with its CMG character, as the palette. Before any other colour. |
| `ramp KEY KEY …` | A ramp of the palette: two or more colours, darkest first. |

A file that names no colour at all uses `palette cmg`.

### Layers

Layers are listed bottom to top. `group … end` holds layers (and groups) inside it, at most 64
deep. Every layer and group has a name of its own: cels refer to layers by name.

| Directive | Meaning |
|---|---|
| `layer "name" [OPTIONS]` | An image layer. Options: `opacity N` (0–255), `blend MODE` (`normal`, `multiply`, `screen`, `overlay`, `add`), `hidden`, `locked`, `alphalock`. |
| `group "name" [hidden] [collapsed]` | Starts a group. |
| `end` | Ends the innermost group. |

All layers come before the first frame.

### Frames and cels

| Directive | Meaning |
|---|---|
| `frame MS` | Starts the next frame, shown for MS milliseconds (1 to 655 350). |
| `cel "layer" [at X Y] [size W H]` | A cel of the current frame, followed by its H pixel rows. `at` is where its top left pixel is (default `0 0`); `size` defaults to the canvas. |
| `cel "layer" same N` | The cel is linked to the cel of that layer in frame N, an earlier frame: they are one and the same picture. No rows follow. |

A row has at most W pixels; a shorter row is transparent past its end. A layer has at most one
cel in a frame; a layer without a cel in a frame is empty there.

### Animation and slices

| Directive | Meaning |
|---|---|
| `tag "name" FROM TO [forward\|reverse\|pingpong] [#COLOR]` | Frames FROM to TO, played in that direction. |
| `slice "name" X Y W H [center X Y W H] [pivot X Y] [#COLOR]` | A named part of the canvas; `center` (relative to the slice) makes it a 9-slice, `pivot` (relative too) is its anchor. |

Tags and slices may come anywhere after `size`.

## An example

```text
ACMG 1
# A two-frame blinking face, 8 × 6.
size 8 6
color K #1A1C2C "Outline"
color Y #FFCD75 "Skin"
color w #F4F4F480 "Shine"
ramp K Y
layer "Face"
group "Details"
  layer "Eyes" opacity 230
end
tag "Blink" 1 2 pingpong #FF0000
frame 400
cel "Face" at 1 0 size 6 6
 KKKK
KYYYYK
KYwYYK
KYYYYK
KYYYYK
 KKKK
cel "Eyes" at 2 2 size 4 1
K  K
frame 120
cel "Face" same 1
```

The second frame shows the same face with its eyes shut: its `Eyes` layer has no cel.

## Limits

What ACMS reads: at most 4096 × 4096 pixels, 10 000 frames, 4096 layers, 4096 tags and slices,
256 palette colours, and 1 GB of pixels for all cels together. Files larger than 256 MB are not
read. A reader must not follow anything in a file outside it: ACMG names no other files.

## Versions

A reader that meets a version it does not know refuses the file rather than guess. A later
version adds directives; a version 1 file means the same in every later version.
