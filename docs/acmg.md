# ACMG

ACMG, "advanced character imagery", ACMS's own text format, has a repository of its own:
**<https://github.com/OttoApocalypse69/ACMG>**. It holds the specification (`SPEC.md`), samples,
and the `acmg` Rust crate that ACMS reads and writes the format with.

## What ACMS reads

The format has no limits of its own; ACMS reads within those of a sprite:

| | |
|---|---|
| Canvas, cel, slice | up to 16 384 pixels on a side |
| Frames | 100 000 |
| Layers and groups | 16 384, groups up to 64 deep |
| Tags, slices | 16 384 each |
| Palette | 4096 colours, 1024 ramps |
| Pixels of all cels together | 2³⁰ (four gigabytes) |
| File | 2 GB |

A file beyond any of them is refused, and the message says which.

## What ACMS writes

The whole sprite but its reference layers; tilemap layers become ordinary layers holding the
picture their tiles make. Layers with the same name are numbered. The export says so when any
of this happens, and when so many colours are used that some are wide (CJK) characters.
