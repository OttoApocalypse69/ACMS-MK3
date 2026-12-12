# ACMS mk3 — Progress

See `PLAN.md` for the full plan. This file tracks what is done, what is next and known bugs.

## Current state

**Phases 0 to 8 are done**: every phase of `PLAN.md`. The findings of the security audit
are fixed (see below). What is left is the plan's "Later /
optional" list, the items under "Deferred from the plan's description" below, and the things
marked "not checked by me" in each phase.

Resolved versions: Rust 1.97.1, egui / eframe 0.36.2 (wgpu backend, eframe's default),
egui_dock 0.21.1, rfd 0.17, zip 9 (deflate only), png 0.18, gif 0.14, directories 6, serde 1,
serde_json 1, thiserror 2, anyhow 1, arboard 3.6, mlua 0.12 (vendored Lua 5.4),
aseprite-loader 0.4.

## Larger limits, and ACMG in a repository of its own (2026-12-12, asked for)

### Limits

| | before | now |
|---|---|---|
| Sprite | 4096 × 4096 | 16 384 × 16 384 |
| Frames | 10 000 | 100 000 |
| Layers, tags, slices | 4096 | 16 384 |
| Palette colours / ramps | 256 / 256 | 4096 / 1024 |
| Pictures of one file, one change, a script's pictures | 1 GB / 1 GB / 512 MB | 4 GB each |
| Files read | 256 MB | 2 GB |

- [x] The limits above, in `acms-core` and everything that reads files; the protections of the
  security fixes stay as they were, with the new numbers.
- [x] **Large sprites are drawn in tiles**: the canvas, the onion skin, reference pictures and
  the Preview are textures of at most 4096 pixels on a side, or less if the graphics card takes
  less (`tiled_texture.rs`). Before, a sprite larger than the card's largest texture would have
  ended the app; egui's own default is 2048, so this was already a risk on small cards.
- [x] Zoom goes down to 1/16, so a sprite of 16 384 fits on a screen.
- [x] Adding frames, tags, slices and tilesets counts toward what one change may hold (each
  keeps a copy of the list before it).
- [x] Found on the way: an Aseprite file whose palette count is larger than its palette made
  the import panic once 4096 colours were allowed; the count is now never more than the
  palette has.

### ACMG's own repository

- [x] <https://github.com/OttoApocalypse69/ACMG>, public: `SPEC.md` (the format, now without
  limits: a reader sets its own, and says which a file went past), a sample, and the `acmg`
  crate: `read(bytes, &Limits)` and `write(&Document)`, no dependencies, no `unsafe`, Rust 1.88
  or later, its own CI on Windows and Linux with the actions pinned. Tagged `v0.1.0`.
- [x] ACMS uses the crate, pinned to the commit of `v0.1.0`; `acms-io::acmg` only turns its
  documents into sprites and back, within ACMS's limits. `docs/acmg.md` points to the
  repository and lists what ACMS reads.

### How it was checked

- A 12 000 × 9000 sprite opened in the release build: 9 tiles, marks drawn where they belong,
  one across the corner where four tiles meet, whole.
- Tests: tiles cut and updated across a seam; egui's 2048 default honoured; zoom levels; the
  frame limit; tests of the old limits moved to the new ones (and to budgets they can set
  small, where a real 4 GB file would be too heavy for CI).
- The crate: 14 tests (round trip of a document with everything, the specification's example,
  the sample, CMG under a header, any character as a colour, many colours, errors with their
  line, limits, every byte of the sample changed or cut, the writer's refusals) and CI green
  on both systems, Rust 1.88 included. ACMS: all tests on top of it.
- **Not checked by me**: how a sprite of 16 384 × 16 384 feels to draw on (each change to it
  is redrawn and uploaded; a stroke on the whole canvas holds two gigabytes in the history).

## ACMG, advanced character imagery (2026-12-12, asked for)

ACMS's own text format, on CMG's principles (one character is one pixel, one line is one row,
any text editor can read and draw it) but holding a whole sprite. Specification: now in
<https://github.com/OttoApocalypse69/ACMG> (see above).

- [x] `acms-io::acmg`: read and write. Directives for the canvas, colours (`color` in the
  palette, with names; `ink` for colours only pixels use), ramps, symmetry, layers and nested
  groups with their properties, frames with durations, cels with a place and a size, linked
  cels (`same N`), tags and slices
- [x] **Any Unicode character is a colour** (asked for while it was being made): one character
  per pixel always, over 200 000 colours. Characters that would not show as one character in
  their place are refused as keys: white space and control characters, invisible ones,
  combining marks, right-to-left letters, and `"`. Writing gives out ASCII letters, digits
  and signs first, then block elements (`█▓▒░`), accented Latin, Greek, Cyrillic and Armenian,
  and wide CJK characters only beyond those (the export says so)
- [x] A file without colours of its own has CMG's 94, so a CMG picture under a few header lines
  is an ACMG file; a sprite in CMG's colours is written with `palette cmg`
- [x] File → Import ACMG Image…, Export ACMG Image…; `.acmg` opens with File → Open, drag and
  drop and the command line; scripts may use both commands (with a path in a picked folder)
- [x] Installers: `.acmg` opens in ACMS on Windows (a text editor stays under "Open with") and
  has its own MIME type on Linux, a kind of text with `ACMG ` as its magic

### Decisions

- **Version 1, refused when newer**: a reader does not guess at a version it does not know.
- **Layers are named, and names are unique**: cels say which layer they belong to by name, so
  a file can be written and read by hand. Layers with the same name are numbered on export.
- **Cels keep their own place and size**: only the part of a cel that has pixels is written,
  and trailing transparent pixels of a row are left off.
- **Left out on export**: reference layers (not part of the picture); tilemap layers are
  written as ordinary layers with the picture their tiles make. The export says so.
- **The same limits as `.acms`**: 4096 × 4096, 10 000 frames, 4096 layers, tags and slices,
  256 palette colours, 1 GB of pixels, 64 groups deep (counted as they are read, no
  recursion), and errors name the line.

### How it was checked

- Round trips of the layered, animated (links, tags) and drawn test sprites give the same
  sprite; the tiled one gives the same picture and slices.
- The example in the specification is read by a test, and gives the face it describes.
- A CMG picture under a header reads as `import_cmg` reads it, palette included.
- Any character a colour: blocks, a CJK ideograph and an emoji as keys; combining, invisible,
  right-to-left, tab, two characters and `"` refused. 200 colours stay narrow; 1024 colours
  use wide characters and the export says so.
- Mistakes with their line: wrong header, sizes, rows too long, rows missing, unknown colours,
  layers and frames, unclosed groups and texts, unknown directives; a newer version is
  refused; garbage is an error, not a panic; 10 000 nested groups and cels larger than the
  budget are refused.
- In the app: Import asks for a file, Export needs a sprite, `.acmg` opens with File → Open,
  exports and reads back the same, and a broken file names its line.
- **Not checked by me**: how the files look in particular text editors and fonts (wide
  characters line up differently from editor to editor).

## Security fixes from the second audit (2026-11-20, asked for)

A second audit (`pass2_audit_report.md`, against `b0491ce`) found ten more problems, P2-01 to
P2-10. All are fixed:

- [x] **P2-01, Aseprite user data**: the parser reads the properties of user data chunks by
  calling itself with no limit, so a small file overflowed the stack (checked: a file with
  200 000 nested vectors ends the unprotected parser with `STATUS_STACK_OVERFLOW`). ACMS
  does not use user data: the look-over now gives those chunks a type the parser skips.
  Worth reporting to `aseprite-loader` as well.
- [x] **P2-02, script command ids**: scripts are told the ids of the app's own commands
  before they load; `register_command` / `register_filter` refuse them, `app.command` with
  such an id always reaches the app, and a command the app turned down is taken back from
  the script side. A script that tries fails to load as a whole.
- [x] **P2-03, doubling layers**: at most 4096 layers (`MAX_LAYERS`), checked in
  `Sprite::from_parts` and before a layer is added or copied (the whole copy is counted
  first); the history counts every layer a change brings in, with its name.
- [x] **P2-04, GIF and timelapse size**: held to the same export limits as PNG.
- [x] **P2-05, every frame at once**: a spritesheet checks its size before drawing the
  frames when untrimmed, and counts the trimmed pictures as it goes (at most 64 M pixels);
  scaling the sprite crops each cel as soon as it is scaled; scaling, merging down and
  flattening stop at 1 GB for one change (`MAX_TRANSACTION_BYTES`).
- [x] **P2-06, Aseprite counts**: frames (10 000), layers (4096), tags and slices (4096
  each) are capped on their own; a file without layers counts as one layer.
- [x] **P2-07, CMG rows**: counted as they are found; more than 4096 is refused at once.
- [x] **P2-08, tiles**: at most 65 536 tiles in a file altogether, and each tile's own
  picture and bookkeeping is charged to the file's budget.
- [x] **P2-09, palettes**: reading stops at the 257th colour; a JASC header promising more
  is refused; palette text files are read up to 1 MB.
- [x] **P2-10**: the history counts slice and colour names and ramps; frames, tags, slices,
  tilesets, tiles (auto mode leaves a cell empty when its set is full) and palette colours
  have limits while editing too; a tileset's picture is sized without making it
  (`Tileset::atlas_size`), Tiled maps no longer draw it just to know its size, and saving or
  exporting a tileset whose picture would be too large is refused.

### Follow-up, after a review of these fixes

- [x] **P2-05**: resizing the canvas and scaling the sprite no longer copy every cel's
  picture first: they work on the pictures cels share, cut or scale each shared picture
  once, and the cels still share the result (linked and copied frames stay as cheap as they
  were). Resizing counts toward the 1 GB of one change too, and so does every pixel write,
  so replacing or reducing colours over many frames stops there. The history counts a
  picture shared by many cels once.
- [x] **P2-10**: a ramp cannot take the palette past 256 colours, and a palette has at most
  256 ramps (`MAX_RAMPS`, also the limit for files); `with_ramp` says which limit it hit.
- [x] Moving a layer no longer counts as adding one, so a sprite with all 4096 layers can
  still have them rearranged.

### How it was checked

- New tests: 51 frames sharing one picture still share it after a resize and a scale, and
  the change holds it once; a sprite of 4096 layers can move one but not add one; ramps stop
  at full palettes and at 256 ramps. All 615 tests pass.
- New tests: user data nested 200 000 deep imports as if it were not there; scripts cannot
  take a built-in id and calls reach the app; doubling a group stops at the layer limit;
  frames and tilesets stop at theirs; copies count all their layers; GIF and timelapse at
  scale 15 of 4096 × 4096 are refused; an untrimmed sheet of 11 such frames is refused
  without drawing; Aseprite files without layers and with 1000 × 2000 cels are refused;
  a CMG file of a million newlines is refused, 4096 rows are not; palettes of 257 colours,
  a JASC header of 100 000, and a 2 MB palette file are refused.
- `cargo fmt`, `cargo clippy -D warnings` and all 612 tests pass on Windows.
- **Not checked by me**: how the 1 GB limit for one change feels on very large animated
  sprites (scaling a 4096 × 4096 sprite of more than about 16 full frames is now refused).

## Security fixes from the audit report (2026-11-20, asked for)

An outside audit of 0.3.0 listed 19 findings (VULN-01 to VULN-19). All of them are fixed:

- [x] **VULN-01, script paths**: a path must be a file *inside* a picked folder, never the
  folder itself; the deepest existing part of it is resolved (links followed) and must still
  be inside the folder, which is remembered resolved too. Exporters that write files next to
  the one named therefore stay inside it, and every write goes through a new temporary file
  that is renamed into place, so a link at the target is replaced, not written through.
- [x] **VULN-02, commands from scripts**: an allowlist (`scripting::script_may_run`).
  Refused: `file.save`, `file.close`, `file.recover`, `file.clear_recent`, `app.*`,
  `edit.copy` / `cut` / `paste` (the system clipboard), `keymap.*`, `prefs.set`, `script.*`,
  layouts, theme, the command palette, the log, and the scripts' own commands through the
  app. A test lists exactly what is refused, so a new command has to be decided on.
- [x] **VULN-03, isolation**: every script (and the console) gets its own globals with copies
  of the libraries; the API's metatables, the string metatable and the per-script
  environments are locked; `rawset` is gone; `__gc` is refused; `prelude.lua` keeps its own
  copies of the functions it calls.
- [x] **VULN-04, stale folders**: the folders a run was given are forgotten when the run ends
  (kept only while it waits for a dialog), and before every tool event.
- [x] **VULN-05, the time limit**: once the time is up it stays up: the hook raises again at
  every check, `pcall` / `xpcall` / `coroutine.resume` pass the error on, and the host refuses
  every request. Command time is no longer refunded; asking for a folder needs a command the
  user ran and is allowed 4 times a run; `pump` does at most 16 requests a frame. Pattern
  functions estimate the work a pattern can take on its text and refuse the hopeless ones.
- [x] **VULN-06, memory outside Lua**: pictures scripts hold are counted (512 MB, collected
  first when short); printing is cut off at 1 MB a run; `selection.scale`, `sprite.size` and
  `sprite.canvas_size` check the size before making anything; every undo step costs its
  bookkeeping, names, slices and reference pictures; a script's open undo group may not grow
  past the history limit.
- [x] **VULN-07, PNG**: the size in the header is checked (16 384 a side, 64 M pixels) before
  room is made, and the decoder's own buffers are limited.
- [x] **VULN-08, `.acms`**: entries are read through a limit (manifest 16 MB, pictures 64 MB),
  all pictures of a file share a 1 GB budget (so one picture named a million times is counted
  a million times), frames, cels, tilesets and tiles are capped, reference pictures are at
  most `MAX_SPRITE_SIZE`.
- [x] **VULN-09, deep groups**: at most 64 groups deep (`MAX_GROUP_DEPTH`), checked without
  recursion in `Sprite::from_parts`, in the Aseprite reader (which also stops the
  `child_level` 65535 trick) and when layers are added or moved.
- [x] **VULN-10, importers**: files are read through `acms_io::read_file` (ordinary files of
  at most 256 MB); Aseprite files are looked over before parsing (frames × layers at most
  1 M) and their cels share a 1 GB budget; Netpbm never makes room for more values than the
  file has bytes, and reads at most 4096 pictures and 1 GB.
- [x] **VULN-11, tileset count**: at most 65 536 tiles, the size check in 64 bits.
- [x] **VULN-12, durations**: clamped to 1 ms – `MAX_FRAME_MS` in `Sprite::from_parts`;
  playback sums in 64 bits.
- [x] **VULN-13, ids**: layer ids from files must be 1 – 2³⁰ (`MAX_LAYER_ID`); new ids
  saturate; tile numbers a set does not have are refused on load and in the Tiled export,
  whose numbering is checked.
- [x] **VULN-14, coordinates**: `Rect` saturates, `Cel::pixel` works in 64 bits, sheet
  padding is at most 16 384 and its sums saturate, slice pivots saturate.
- [x] **VULN-15, export size**: PNG and PNG-sequence exports refuse an output above the PNG
  limits; `Image` sizes cannot wrap.
- [x] **VULN-16, temporary files**: `write_atomically` (now used for settings too) makes a new
  file `.<name>.<pid>-<n>.tmp` with `create_new`.
- [x] **VULN-17, recovery**: each app holds a lock file in the recovery folder, and copies of an
  app that holds its lock are not offered (nor discarded) by another; one thread writes a
  whole autosave round; a recovered sprite is only given back its file if the note names an
  absolute `.acms` path, and the dialog shows that path.
- [x] **VULN-18, dialogs**: read with raw access only, at most 64 fields, 256 options and 4096
  bytes of text each.
- [x] **VULN-19, CI**: `permissions: contents: read` at the top (write only for publishing),
  actions pinned to commit SHAs, Inno Setup 6.7.1 and cargo-deb 3.8.0 pinned.

### Second round, after the verification report

A review of the fixes (`verification_report1.md`) found five gaps, now closed:

- [x] **VULN-10**: the Aseprite look-over counted the frames the header claims; the parser
  reads every frame in the file. Now the frames are counted to the end of the file. Netpbm
  pictures of another size count toward the picture and memory limits too.
- [x] **VULN-08**: tilemap cels become canvas-sized pictures when a file is loaded; each is
  now charged to the file's 1 GB budget first. `load_acms` takes ordinary files of at most
  256 MB; archives of more than 2 M entries, more than 4096 layers, colours, ramps, tags or
  slices are refused; tileset ids must be 1 – 2³⁰ and different. The Tileset panel does not
  make a texture over 8192 on a side and draws only the tiles in view.
- [x] **VULN-05**: every pattern call is estimated, plain searches and patterns without
  repeats included; `%b` counts as a repeat; the limit is 10⁸ steps, about a tenth of a
  second.
- [x] **VULN-06**: a script cannot open a sprite while 16 are open; the undo history counts
  reference pictures inside groups, and frames, links, tags, tiles and tile grids.
- [x] **VULN-01**: a path is only walked past where nothing is there at all; a link that leads
  nowhere, or anything that cannot be looked at, is refused.

### How it was checked

- New tests for each: paths (the folder itself, links out on Unix, stale folders, tools),
  the allowlist, timeouts caught by `pcall` / `xpcall` / `coroutine.resume`, patterns,
  isolation between scripts, dialog limits, print and picture limits; PNG headers claiming
  huge pictures, oversized exports and sheets, ZIP entries over their limit, manifests with
  overflowing counts, ids and durations, Aseprite files claiming 65 535 × 20 cels and 5000
  nested groups (both ways), Netpbm headers without data and files of 5000 pictures, deep
  group trees, extreme coordinates, recovery with a running and a crashed app, many sprites
  in one autosave round.
- `cargo fmt`, `cargo clippy -D warnings` and all tests pass on Windows.
- **Not checked by me**: the Unix-only test (links out of a folder) and file locking on Linux
  run in CI only, since WSL here has no Rust; how the limits feel with very large real files.

## Flappy Pencil, a hidden minigame (2026-11-20, asked for)

The Konami code (↑ ↑ ↓ ↓ ← → ← → B A), typed anywhere outside a text field, opens a
Flappy Bird-like game. Space, ↑ or a click flaps; Escape closes it. It is deliberately left out
of the README, the menus and the command palette.

- [x] `flappy.rs`: the game as plain arithmetic on a 144 × 256 world, stepped 120 times a
  second whatever the frame rate, so it plays the same everywhere; drawn enlarged by a whole
  number so it stays crisp
- [x] If a sprite of at most 64 × 64 is open, the bird is that sprite (the frame on screen);
  otherwise a built-in pixel bird, whose wing flaps
- [x] The best score is kept while the app runs
- [x] Hidden commands: `Command::hidden()` keeps a command out of the command palette and the
  keyboard shortcut editor; `fun.flappy` is one, so opening the game is still a command

### How it was checked

- The game: nothing moves before the first flap; a flap lifts, falling ends on the ground,
  the ceiling stops the bird without ending the game, a pipe ends it, the best score is kept,
  the same seed makes the same pipes, a long pause is not a long fall.
- It can be played: an autopilot that flaps near the bottom of each opening flies 30 seconds
  through more than 15 pipes without crashing.
- In the app: the code opens it (with the keys as egui reports them, held keys included);
  nine of the ten keys do not; while it is open, shortcuts and the palette do nothing; Escape
  closes it and the best score is there next time; the palette does not find it; a small
  sprite becomes the bird, and playing changes nothing in the sprite or its history.
- In the real window: the code typed into the running app opened the game, Space started it,
  and the pipes and the game over screen were drawn.
- **Not checked by me**: how it feels to play with a real keyboard; scores are not saved
  between runs.

## Netpbm images (2026-11-20, asked for)

- [x] `acms-io::netpbm`: read PBM, PGM and PPM in their plain (text, `P1`–`P3`) and raw
  (binary, `P4`–`P6`) forms, any maximum value up to 65535 (16-bit samples too), and PAM
  (`P7`) of every standard kind; comments anywhere in a header; several pictures in one file
  become frames
- [x] Write raw PBM, PGM, PPM and PAM with a maximum of 255; the kind is chosen by the file's
  extension (`.pnm` is written as PPM)
- [x] File → Import / Export PBM / PGM / PPM / PAM Image…; the files open with File → Open,
  drag and drop and the command line; the Windows installer lists ACMS under "Open with"

### Decisions

- **Only PAM keeps transparency.** For the others the picture is put on white first, PGM then
  takes how light each colour looks (the BT.601 weights Netpbm uses), and PBM makes darker than
  middle grey black. The export says how many pixels that changed, and that PAM would keep
  them.
- **PBM's 1 is black and PAM's is white**, as the two specifications say.
- **Pictures of a different size from the first** in a many-picture file are left out, and so
  is anything after the last good picture; the import says so.
- **The palette of an imported image** is the colours of its first picture (up to 256), or
  the default palette if it has more.

### How it was checked

- Pillow, an implementation independent of ACMS, wrote PPM, PGM (8- and 16-bit) and PBM
  samples (`tests/samples/netpbm/make_samples.py`) with a PNG of each picture: ACMS reads each
  as exactly that picture, and writes PBM, PGM and PPM byte for byte as Pillow does.
- Pillow read back the PBM, PGM and PPM files ACMS writes from a picture with colour and
  transparency: each is exactly the picture expected. Pillow cannot read PAM, so PAM is
  checked only against the specification and ACMS's own reader.
- Plain formats with comments and digits with and without spaces, a maximum below 255,
  16-bit samples, PBM rows that end mid-byte, every PAM kind and an unknown one, several
  pictures and mixed kinds in one file, and seventeen kinds of broken file; every sample cut
  short at every byte and with every byte changed gives an error or a picture, never a crash.

## CMG character images (2026-11-20, asked for)

[CMG_raylib](https://www.cem.pp.ua/Akumarin/CMG_raylib) (MIT) turns a text file into a picture:
each character is one pixel, each of the 94 printable ASCII characters other than space has a
fixed colour, and a newline ends a row. It has no specification and no file extension, so the
format here is what its `main.c` does.

- [x] `acms-io::cmg`: read and write; the colour table was taken out of `main.c` by a script,
  not typed, and is the same in every version of `main.c` so far
- [x] File → Import CMG Image… and Export CMG Image… (the frame being shown, flattened); `.cmg`
  files open with File → Open, drag and drop and the command line
- [x] The Windows installer lists ACMS under "Open with" for `.cmg` files

### Decisions

- **`.cmg` is the extension ACMS uses**; CMG_raylib takes any file name. The import dialog
  also offers `.txt` and all files.
- **Where ACMS reads a file differently from CMG_raylib**, it is on purpose:
  - a character without a colour (space, tab, anything outside ASCII) is transparent, where
    CMG_raylib paints its light grey background;
  - the last line counts even without a newline after it (CMG_raylib cuts it off);
  - `\r\n` ends a row (CMG_raylib draws the `\r` as one more empty pixel);
  - the whole file is read, where CMG_raylib stops after 10 239 bytes; the import says so.
- **Writing** makes a file CMG_raylib shows exactly: every row ends with a newline and has the
  full width (transparent pixels are spaces), mostly transparent pixels are spaces, and a
  colour CMG does not have becomes the nearest of its 94 (by the same measure as "reduce to
  palette"). The export says how many pixels changed, and when the file is longer than
  CMG_raylib reads.
- **An imported image gets CMG's 94 colours as its palette**, so what is drawn can be written
  back exactly.

### How it was checked

- `tests/samples/cmg` holds CMG_raylib's own `main.c` (commit `bf1dc260d2`) and the picture
  CMG_raylib made of its first 10 239 bytes (`main.c.png`, from its repository). ACMS reads the
  same bytes and the picture is compared pixel for pixel, at 5 pixels a character, with
  CMG_raylib's background where ACMS has nothing. They are identical.
- The table: every printable character but space, each once, no two the same colour.
- Rows, ragged rows, empty rows, `\r\n`, a last line without a newline, characters without a
  colour (each byte one pixel, as CMG_raylib reads them), files too large or empty, files
  longer than CMG_raylib reads.
- Writing: an image read from a file is written back byte for byte; nearest colours,
  partly transparent pixels and too-long files are counted and reported.
- In the app: open, import, export, the export's message; and in the real window, the sample
  opened from the command line.

## Icon and installers (2026-10-15, asked for after Phase 8)

- [x] An icon: pixel art drawn at 16 × 16 by `assets/icon/make_icon.py`, enlarged to every size;
  the window's and the task bar's, embedded in the Windows executable with version
  information (`winresource`, a build dependency), and the desktop entry's on Linux
- [x] Windows installer (Inno Setup, `installer/windows/acms-mk3.iss`): per user without
  administrator rights or for everyone, Start menu entry, optional desktop shortcut, `.acms`
  file type (optional), "Open with" for Aseprite files, uninstaller
- [x] Debian package (cargo-deb): menu entry, icons, the `.acms` MIME type
- [x] Files named on the command line are opened
- [x] CI builds the installer, the package and both archives; a tag `vX.Y.Z` publishes the
  release, with `docs/releases/vX.Y.Z.md` as notes, after checking the tag is the version
- [x] Version 0.2.0

### How it was checked

- The installer CI built was run silently for this user into a temporary folder: the files,
  the Start menu entry, the uninstall entry with its icon and version, and the `.acms` file
  type were there; double-clicking a sample `.acms` file opened it in the installed app. The
  silent uninstall removed the folder, the shortcut, the uninstall entry and the file type,
  but left three empty registry keys (`.acms`, `.aseprite`, `.ase`); the script now removes
  keys it leaves empty. The empty keys and a session file the test run wrote were cleaned up
  by hand.
- The executable's icon and version information were read back from the built file.
- The `.deb` and the archive CI built were unpacked in WSL: the same executable in both, the
  files in the right places, no library missing for the executable itself. Run under WSL's
  Wayland desktop with an Aseprite file named on the command line, the app opened it and
  showed the import message. On X11 it stopped because `libxkbcommon-x11` was missing: the
  package now depends on it and the libraries it loads while running.
- Tests: the window icon decodes, and files named on the command line are opened (and a
  missing one is reported).
- **Not checked**: the installer's wizard clicked through by hand, installing for all users,
  SmartScreen's warning, installing the `.deb` with apt (it needs root), the menu entry and
  the file type on a Linux desktop.

### Known limits

- Nothing is code-signed: Windows SmartScreen warns on the first run.
- No macOS build, no Flatpak, AppImage, Snap or RPM.
- The installer does not offer to start with the user's own file, and is English only.

## Phase 8 task list (done)

`PLAN.md` gives Phase 8 no "Done when"; it is done when every item below is.

Performance (new target, 2026-10-14):

- [x] Measure a frame of the whole app while drawing on a 512 × 512 sprite with 20 layers; get it under 8.3 ms (120 fps) and keep a test that measures it

Settings:

- [x] Preferences file and dialog (theme, interface size, undo memory, autosave interval)
- [x] Keymap editor: see every command and its keys, rebind, clear, reset; saved to the keymap file
- [x] Layout presets, and the layout kept between runs

Files:

- [x] Recent files (File → Open Recent)
- [x] Autosave to a recovery folder; offer recovery after a crash
- [x] Drag and drop a file onto the window to open it
- [x] Import `.aseprite` / `.ase` (evaluated existing crates first)
- [x] Timelapse export: the undo history replayed as a GIF

Finish:

- [x] Hi-DPI check, light theme check, empty states, tooltips everywhere
- [x] Release profile, CI workflow building Windows and Linux, README with screenshots, scripting docs linked
- [x] `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` pass (532 tests, 2 measurements); commits along the way

### The 120 fps target

Measured on this machine (12 logical cores) with the release build, on a 512 × 512 sprite
with 20 layers that all cover the whole canvas: an opaque background and 19 translucent layers
above it. One frame here is the whole app short of the GPU: UI, compositor, tessellation.

| | Before | Now | Budget |
|---|---|---|---|
| A frame while drawing (mean / 99th percentile) | 0.8 / 1.7 ms | 0.8 / 1.3 ms | 8.3 ms |
| An idle frame | 0.7 ms | 0.6 ms | 8.3 ms |
| A frame that flattens the whole canvas again | 40 ms | 5.7 ms | 8.3 ms |
| Showing a frame of the animation again | 40 ms | 2.1 ms | 8.3 ms |

Drawing was already inside the budget, because only the changed rectangle is flattened and
uploaded. What was not: anything that redraws the whole canvas (a frame change, hiding a layer,
an undo of a large step) took 40 ms, five frames at 120 fps. Three changes:

- **Flattening runs on up to 8 threads**, in bands of rows, when there is enough to do
  (more than 200 000 pixel-layers; a stroke's damage is far below that and stays on one).
- **Blending onto an opaque pixel needs no division** and works out red and blue together.
  It gives exactly the same values: a test compares it with the general rule for every
  alpha, source and (every third) backdrop value.
- **The pictures of frames already shown are kept** while the sprite does not change, so
  playing an animation flattens each frame once, not once per loop.

The picture is identical bit for bit: the golden images pass unchanged, and a test compares 1,
2, 3, 8, 64 and 1000 threads with each other and with a plain pixel-by-pixel reference.

`frame_time_while_drawing_on_a_large_sprite` (ignored by default; the README says how to run
it) enforces the budget in a release build. Not covered: the GPU side (texture upload and
drawing), which a headless test cannot see; a sprite where nothing is opaque flattens in about
8 ms rather than 4; and other machines.

### How Phase 8 was checked

- **Preferences**: set, clamped into range, written, read by the next start; a broken file and
  a file from another version; the undo memory reaching open and new sprites; the interface
  size reaching the window, with drawing still landing on the right pixel at 150 %.
- **Keymap editor**: binding, clearing and resetting work at once and are in the keymap file
  for the next start; the file holds only what differs from the defaults and reads back to the
  same keymap (also bindings with arguments); the dialog takes the next key press, says which
  command lost the key, and Escape cancels the waiting without closing the dialog.
- **Layouts**: the two presets and the default, each saved and restored by a fresh start; a
  panel the user closed stays closed; a saved layout without a canvas, or unreadable, is not
  used and does not take the recent files with it.
- **Recent files**: newest first, ten at most, no duplicates, remembered, cleared; a file
  that failed to open is not listed.
- **Autosave and recovery**: copies are written only for sprites with unsaved changes, follow
  further changes, and go away on save, close and normal exit; the interval follows the
  preferences and "off" is off; after a simulated crash the next start asks, Recover brings
  both sprites back as unsaved with their own file names and leaves the files on disk alone,
  Discard deletes the copies, Later keeps them; a damaged copy is reported and kept.
- **Drag and drop**: a dropped `.acms` and a dropped `.aseprite` open; something else says so.
- **Aseprite import**: seven files saved by Aseprite itself are imported and each frame is
  compared pixel by pixel with the parser's own rendering; a hand-built file covers what those
  lack (nested groups, hidden and locked layers, linked cels and a link to a link, cel opacity,
  a cel reaching outside the canvas, tag directions, slices with 9-slice centre and pivot, a
  tilemap layer). Every real file cut short at every 7th byte and with every 3rd byte flipped
  gives an error or a sprite, never a crash. An imported sprite survives save and load.
- **Timelapse**: the pictures in the GIF are the sprite after each undo step, with the right
  delays; an undone step is left out; a long history is thinned evenly; a canvas that changed
  size fits; the document, its history and its redo steps are exactly as before.
- **In the real window**: the empty state, the light theme, the Preferences, Keyboard
  Shortcuts and Recover dialogs, the interface at 150 %, the Animation and Drawing layouts, and
  a layout written to a file and read back. The release build shows its window in under half a
  second.
- **Not checked by me**:
  - **Linux on real hardware.** CI builds and tests on Linux. The CI-built package was run on
    Ubuntu 24.04 under WSL's Wayland desktop (2026-10-17): it starts, opens a file given on
    the command line and draws normally. Not tried: a native Linux machine, an X11 session
    with all its libraries installed, a desktop menu entry used by hand.
  - A real high-DPI display (only the interface size setting at 150 % in a normal window).
  - Dropping a file with a real mouse, the native file dialogs of Import and Timelapse, the
    keymap editor and the Preferences dialog clicked by hand, the Open Recent submenu.
  - A real crash: recovery was tested by dropping the app without closing it.
  - An exported timelapse opened in a browser; an Aseprite file from a current Aseprite with
    tilemaps or newer features.
  - 120 fps on screen: the measurement stops before the GPU.

### Known limits of Phase 8

- **Autosave copies are found by any running copy of the app.** A second window started while
  the first has unsaved work will offer to recover the first one's sprites.
- **A recovered sprite has no undo history**, and neither has an imported one.
- **Aseprite import** leaves out tilemap layers, user data and cel z-order; blend modes ACMS
  does not have become Normal; a slice keeps only its first frame; tag colours from newer
  files come out black. Each of these that applies is said in a message after importing. There
  is no export to Aseprite.
- **A timelapse covers the undo history**, which starts when the sprite was opened and is cut
  by the undo memory limit. It shows one frame of an animation (the one on screen), at most
  400 pictures, and has the limits of a GIF.
- **The keymap editor** changes keys of commands that run without arguments. Bindings with
  arguments (from the keymap file) are kept but not shown. It does not warn before a key is
  taken from another command; it says so afterwards.
- **The layout is saved when the app closes** and when a preset is chosen, not continuously.
  There is no way to name and save a layout of one's own.
- **The interface size applies from the next frame** and the canvas is not re-fitted.
- **Opening a PNG as a sprite is still not possible** (only as a reference or a palette).
- (Icon and installers: added afterwards, see "Icon and installers" above.)

## Phase 7 task list (done)

Core:

- [x] Undo groups: several transactions (and commands) folded into one undo step, or rolled back together
- [x] Commands and tools can be added and removed while the app runs (for scripts and reload)

Script host (`acms-script`):

- [x] Sandboxed Lua 5.4: no `os`, `io`, `debug`, `package`, no file loading, a time limit and a memory limit
- [x] API: `app.command`, `app.active_sprite`, `app.fg_color` / `bg_color`, `app.transaction`; sprite, layers, frames, palette, selection, tags; cels and images with `get_pixel` / `set_pixel`
- [x] `register_command`, `register_filter`, `register_tool`
- [x] Dialog builder (number, colour, text, checkbox, dropdown)
- [x] File access only inside a folder the user picked
- [x] Errors carry file and line; nothing a script does can panic the host

App:

- [x] Scripts folder in the config directory, bundled examples, Reload Scripts
- [x] Script commands in the registry (palette, shortcuts, menu), script tools in the Tools panel
- [x] Script Console panel: output and a line to run Lua
- [x] Script dialogs
- [x] Bundled examples: outline filter, palette swap, mirror sprite, export every tag as a GIF, spray tool
- [x] The scripting API written down in `scripts/API.md`
- [x] Tests: every bundled script run headless; each is one undo step
- [x] `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` pass (493 tests); commits along the way

### How Phase 7 was checked

- **The "done when"**, for each of the five examples, through the app's real command registry:
  - *It is in the command palette*: each is a command in the registry that runs without
    arguments, which is what the palette lists; a headless test opens the palette, types
    "mirror sprite", presses Enter and sees the sprite mirrored.
  - *It works*: Outline draws exactly the one-pixel line around a stroke and stays inside a
    selection; Palette Swap shows its dialog, then recolours every layer and frame (also
    linked cels, and "this frame only"); Mirror Sprite flips every layer and frame and leaves a
    locked layer alone; Export Every Tag writes one GIF per tag into the chosen folder, and
    the files are decoded again and their frames counted; Spray paints dots only near the
    pointer, in the colour of the button used.
  - *It undoes as a single step*: after each, the history is one step longer, one undo
    restores the sprite exactly and redo brings the result back. Export changes nothing.
- **Undo groups** (core): several steps fold into one, an aborted group leaves no trace and
  the same revision number, undo waits while a group is open, the history limit waits too, a
  group never merges into the step before it.
- **Sandbox**: `os`, `io`, `debug`, `package`, `require`, `load`, `loadfile`, `dofile` are
  absent; bytecode is refused; an endless loop is stopped (also inside a coroutine the script
  made); a script hoarding memory is stopped; the engine works afterwards in each case.
- **Files**: no file can be named before a folder is picked, none outside the picked folder
  (also not with `..`), and the permission ends with the run. Checked with a fake command and
  with the app's real `file.save_as` and `file.export_gif`.
- **Errors**: a syntax error, a runtime error, a request the app refuses and a wrong argument
  to an image all name the script file and line. A failing command shows its message in a
  dialog and the console; a failing tool takes its stroke back; a failing transaction changes
  nothing. A transaction left open by a script is rolled back.
- **Dialogs**: every kind of field arrives with its values, the answer comes back with the
  right types, Cancel and Escape give the script `nil`; a dialog is refused while loading,
  inside a transaction and from a tool.
- **Reload**: a changed file takes effect, a removed file takes its command and tool away, a
  broken file is reported and the others still load, a file named like an example replaces
  it, ids of built-in commands and tools cannot be taken, reloading in the middle of a script
  tool's stroke takes the stroke back.
- **The API description**: every Lua example in `scripts/API.md` is run by a test, so the
  document cannot drift from the code unnoticed.
- **Headless UI tests**: the Scripts menu opens and its items run; a key bound to a script
  command in the keymap file runs it and is not reported as unknown; the Spray tool draws
  from real pointer events on the canvas and Escape takes a stroke back; a script dialog is
  shown, keeps shortcuts away and closes on Escape; the console is drawn with output in it.
- **In the real window**: captures of the Script Console with output and errors, the Palette
  Swap dialog, the result of Outline, and Spray in the Tools panel with what it painted.
- **Not checked by me**: typing into the console with a real keyboard, clicking OK in a script
  dialog with a real mouse, the Scripts menu opened by hand, the native folder dialog of
  "Export Every Tag as a GIF…", how the spray feels under a real pointer, and scripts placed
  in the real scripts folder (the tests use temporary folders).

### Known limits of Phase 7

- **Outside `app.transaction` every change is its own undo step.** The examples all use a
  transaction; a script that forgets leaves one step per pixel.
- **Scripts work on the active sprite.** There is no way to reach another open sprite except
  by switching to it with a command.
- **What a script reads is a copy** (layers, frames, palette, tags, selection). They are
  changed with commands, not by assigning to the copy.
- **Filters take no parameters of their own.** A filter that needs to ask something is
  written as a command with a dialog and a transaction (Palette Swap is the example).
- **Script commands take no arguments**, so a key binding cannot pass any to them.
- **Script tools have no options and no preview**: what they draw is drawn at once, inside an
  undo group, and shown on the next frame.
- **The time limit only watches Lua code.** One very long call into a library function
  (a huge `string.rep`, a pathological pattern) is not interrupted; the memory limit catches
  the first kind. A script can catch the "took too long" error with `pcall`, but it is raised
  again as soon as it goes on.
- **File access is checked on the `path` argument of commands.** `file.save` has no path: a
  script can save the sprite to the file it already has.
- **A command that opens a dialog or a file dialog does so after the script has finished**;
  the script does not get the answer.
- Linked cels share a picture, and writing to a tilemap edits tiles: a script that walks over
  all cels has to read first and write afterwards. The API description says so.
- The scripts folder is only named in the console; there is no button that opens it.

## Phase 6 task list (done)

Core:

- [x] Tilesets and tilemap layers: a grid of tile numbers per cel, drawn from the tileset
- [x] Auto mode: pixel tools on a tilemap edit the tile (every instance updates), make new tiles when needed and merge duplicates
- [x] Stamp mode: the tile stamp tool places existing tiles; pixel tools leave tilemaps alone
- [x] Slices: name, rectangle, optional 9-slice centre and pivot; a slice tool; all undoable

IO:

- [x] `.acms` format version 5 (tilesets, tilemap layers, slices) with a migration from version 4; a Phase 5 file kept in `tests/samples/`
- [x] Export: tileset PNG, tilemap as Tiled `.tmj` and CSV; slices in the spritesheet JSON

App:

- [x] Commands, shortcuts and menus for tilemaps, tiles, slices and the exports
- [x] Tileset panel (tile picker), tile grid and slices on the canvas, slice dialog
- [x] `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` pass (431 tests); commits along the way

### How Phase 6 was checked

- **Editing one tile updates all its instances** (the first half of the "done when"): a test
  places one tile in three cells, draws one pixel in one of them, and checks that all three show
  it, that it is still one tile, that the flattened picture shows it, and that one undo takes it
  out of all three. The same is checked across two layers and two frames sharing a tileset,
  after saving and loading, through the app's tools, and in a golden image.
- **Auto mode**: a new tile for an empty cell, an existing tile reused when the picture is the
  same, a stroke crossing two instances of a tile adding up, tiles merged when they become
  alike, tiles dropped when erased; every case undoes exactly.
- **Stamp mode and the Tile Stamp**: placing and clearing, a fast drag filling every cell on the
  way, the preview before release, one undo step per drag, pixel tools refused in stamp mode.
- **Slices**: add, change, remove, each undone exactly; the Slice tool making and selecting.
- **Format**: version 5 round-trips; a real file saved by the Phase 5 build loads; damaged
  tilesets, grids and slices are errors, not panics.
- **Exports**: the `.tmj` is checked field by field against what Tiled's JSON map format
  requires (map, layer and tileset fields, global tile numbers across two tilesets), the tileset
  pictures against the tilesets, the CSV against Tiled's own CSV convention, the slices in the
  spritesheet JSON against Aseprite's layout.
- **In the real window**: a tilemap with stamped tiles and one edit showing on every instance,
  the tile grid, a slice with its 9-slice lines and pivot, the Tileset panel and the Tile Stamp's
  options. A `.tmj`, a CSV and a sheet JSON written by the real app were read back.
- **Not checked by me**: **the exported `.tmj` has not been opened in Tiled** (the second half of
  the "done when") — Tiled is not installed here, so that needs doing by hand. Also not checked:
  the Tileset panel and the slice dialog being clicked, and stamping with a real mouse.

### Known limits of Phase 6

- **The canvas cannot be resized, cropped or scaled while the sprite has tilemap layers.**
- **A tileset's tile size is fixed** when it is made, and the canvas is not forced to be a whole
  number of tiles: tiles on the right and bottom edge can be cut off.
- **Every pixel write on a tilemap edits tiles** in auto mode — paste, flip, replace colour and
  so on as well as drawing. There is no mode that gives an edited cell a tile of its own.
- **Tiles are only removed when they become empty or equal to another**; a tile no cell uses
  stays in the set. Tiles cannot be reordered, and renumber when one is removed.
- **Cels of tilemap layers cannot be moved, copied or linked** in the Timeline, and nothing can
  be merged down onto a tilemap.
- **A Tiled map has one tile size**: the export refuses tilemap layers with different ones. It
  writes the frame being shown, tilemap layers only, with the tilesets as separate pictures.
- **Slices are the same in every frame**, are edited by numbers in a dialog (no handles on the
  canvas), and there is no list of them: click one with the Slice tool to select it.
- A new tilemap layer always gets a new tileset from the dialog; sharing one is possible through
  the command (`tileset` argument) but has no button.

## Phase 5 task list (done)

Core:

- [x] Frames: add, duplicate, delete, move, per-frame duration; the active frame; all undoable
- [x] Cels: move and copy between frames and layers; linked cels (drawing on one changes all of them)
- [x] Tags: name, range, direction (forward / reverse / ping-pong), colour; they follow frame changes
- [x] Playback: which frame is shown after a given time, for the whole sprite or one tag
- [x] Onion skin: previous / next frames as a tinted, faded picture

IO:

- [x] `.acms` format version 4 (tags, linked cels) with a migration from version 3; a Phase 4 file kept in `tests/samples/`
- [x] Export: GIF; spritesheet (rows / columns / packed, padding, trim) with Aseprite-style JSON; PNG sequence
- [x] Round-trip tests: export → decode for GIF and spritesheets

App:

- [x] Commands, shortcuts and menus for frames, cels, tags, playback, onion skin and the exports
- [x] Timeline panel: layers × frames grid, select several cels, drag to move / copy cels and frames, tags, playback controls
- [x] Preview panel: the sprite at a chosen scale, playing, with an optional 3 × 3 tiled mode
- [x] Canvas shows the active frame, with onion skin
- [x] `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` pass (403 tests); commits along the way

### How Phase 5 was checked

- **The "done when"**: a test sprite with two layers, four frames of different durations, three
  linked cels and two tags (one ping-pong) is saved and loaded and compared exactly; exported as a
  GIF, which is decoded again and compared frame by frame, with its delays; and exported as a
  spritesheet with JSON, where every rectangle named in the JSON is cut out of the sheet and
  compared with the frame it stands for. The JSON's fields are checked against the layout Aseprite
  writes.
- **Frames, cels, links and tags**: every operation is run through a helper that checks it is
  exactly one undo step and that undo and redo restore the sprite exactly. Linked cels are checked
  to change together, to empty together, to come back together on undo, and to follow their
  frames when frames are added, moved or removed. Layer operations (merge down, flatten, delete,
  duplicate) are checked on every frame.
- **Playback**: forward, reverse and ping-pong, per-frame durations, a tag of one frame, starting
  outside the tag, one long step, and a pause of a week (it must not loop a billion times).
- **Format**: version 4 round-trips; a hand-built version 3 manifest and a real file saved by the
  Phase 4 build both load; a file is still linked after loading; damaged tags are errors and stray
  links are ignored.
- **Exports**: sheets in rows, columns, with padding, trimmed and packed are checked for overlap,
  for stray pixels and for each frame's content; a GIF of a ping-pong tag at 3×; translucent
  pixels and very short frames in a GIF; PNG sequence names and content; every refusal.
- **Commands**: every one, including the dialog → file dialog → file chain of the exports and an
  animation surviving Save and Open.
- **Headless UI tests**: clicking a cel in the Timeline selects it, dragging one moves it, dragging
  a frame number moves the frame; comma / period / Home step; Enter plays and the frames follow
  the clock; the canvas shows each frame's own pixels, with the onion skin on.
- **In the real window**: captures of the Timeline with tags, linked cels and the selection, the
  onion skin (earlier frame red, later frame blue), the tag and spritesheet dialogs, and the app
  playing by itself. A GIF, a strip sheet and a packed sheet written by the real app were opened
  and their sizes, frame rectangles, durations and tags read back.
- **Not checked by me**: dragging in the Timeline with a real mouse, Shift+click and Ctrl+drag
  there, the Preview panel on screen (it is a tab behind Tool Options), the exported files opened
  in a browser, Aseprite or a game engine's importer, and how smooth playback looks.

### Known limits of Phase 5

- **A GIF has no half-transparent pixels**: they come out solid. Frame times are rounded to
  hundredths of a second, and a frame with more than 256 colours is reduced to 256.
- **Tags name places on the time axis.** Adding or deleting frames shifts and resizes them, but
  moving a frame does not carry a tag along.
- **Linked cels**: duplicating a layer or a frame makes plain copies, not links. Links are per
  layer; cels of different layers cannot be linked.
- **Moving or copying a cel replaces what the target cel held.**
- **The timeline selection is one run of frames on one layer.** Frames are moved one at a time.
- **Two tags over the same frames** are drawn on top of each other in the Timeline; the one made
  last is the one a click opens.
- **The onion skin does not wrap around** from the first frame to the last, and is hidden while
  playing.
- **The spritesheet JSON only lists tags when the sheet holds every frame once, in order**;
  exporting a single tag gives a sheet without `frameTags`.
- **Reference layers are the same in every frame**, and the selection is not per frame.
- The Timeline's controls take two lines at the default window size.

## Phase 4 task list (done)

Core:

- [x] Stroke pipeline stages: pixel-perfect filter, symmetry (horizontal, vertical, both, radial N-way), tiled (wrap-around) plotting
- [x] Custom brushes (an image as the brush; made from the selection)
- [x] Dither ink (Bayer 2×2 / 4×4 / 8×8, checker, custom pattern) and shade ink (one step along a palette ramp)
- [x] Palette: undoable changes, ramps, sort, generate a ramp between two colours, replace a colour across the sprite, reduce the sprite to the palette
- [x] Reference image layer (shown at screen resolution, never composited or exported)

IO:

- [x] Palette import / export: `.gpl`, `.hex`, `.pal`; palette from an image
- [x] `.acms` format version 3 (ramps, symmetry, reference layers) with a migration from version 2; a Phase 3 file kept in `tests/samples/`
- [x] Golden images: pixel-perfect, each symmetry mode, custom brush, dither ink, shade ink, tiled, and all of symmetry + pixel-perfect + dither in one stroke

App:

- [x] Commands, shortcuts and menus for all of the above
- [x] Tool Options: ink, pattern picker, density, pixel-perfect; symmetry and tiled mode
- [x] Canvas: symmetry axes, 3 × 3 tiled preview, reference layers
- [x] Palette panel: selecting colours, ramps, palette commands
- [x] `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` pass (355 tests); commits along the way

### How Phase 4 was checked

- **Symmetry + pixel-perfect + dither in one stroke** (the "done when"): one test draws a
  stepped freehand line with the pencil with all three on. It checks that every pixel has its
  mirror images, that the line is unbroken but no pixel is the corner of an L, that each pixel
  has the colour the pattern gives its own position, that the stroke is exactly one undo step,
  and that undo and redo restore the sprite exactly. The same is checked again through the
  commands, and there is a golden image of it.
- **Each stage on its own**: the pixel-perfect filter (stairs become a diagonal, the newest pixel
  is shown until it turns out to be a corner, straight lines are untouched); every symmetry mode
  on even and odd canvases; radial symmetry at 3, 5, 6 and 7 copies leaves no gaps; tiled strokes
  wrap; custom brushes; every dither pattern and density; shade ink forwards, back, at the ends
  of a ramp and once per stroke.
- **Palette**: every change undoes exactly; sorting, ramps, generated ramps, replacing a colour
  on several layers (locked ones are left alone), reducing to the palette.
- **Reference layers**: fitted, never part of the flattened picture or an exported PNG, cannot
  be drawn on or merged, follow canvas resize and sprite scale, survive flatten, undo exactly.
- **Format**: version 3 round-trips; a hand-built version 2 manifest and a real file saved by
  the Phase 3 build both load; damaged version 3 parts are errors, not panics.
- **Palette files**: all three formats round-trip, match what other programs write, read files
  written by other programs (as text in the tests), and report broken lines by number.
- **Golden images** (11 new), looked at enlarged before being committed. The ones from earlier
  phases are unchanged, so nothing that existed draws differently.
- **Headless UI tests**: drawing on the canvas with symmetry, tiled mode and reference layers
  shown; Tool Options drawn for every tool and ink; Ctrl+B.
- **In the real window**: captures of symmetry "both" and radial 6 with their axes, a dithered
  pixel-perfect stroke, a reference picture under the drawing, the tiled preview with a stroke
  wrapping around, the top of Tool Options, the Palette panel with selected
  swatches, and a reference row in the Layers panel.
- **Not checked by me**: drawing with a real mouse; the file dialogs for palettes and reference
  pictures; Ctrl / Shift clicking swatches; the pattern picker and the ramps list being clicked
  (they are below the fold of their panels in the captures); palette files actually exported by
  GIMP, Lospec or Paint Shop Pro.

### Known limits of Phase 4

- **Symmetry is always about the middle of the canvas.** The mirror lines cannot be moved.
- **Radial symmetry with a count other than 2 or 4 has to round.** Lines are joined up so they
  have no gaps, but filled shapes and thick brushes can show single-pixel holes in the copies.
- **Pixel-perfect only applies to freehand lines** (pencil and eraser), and it cuts the corner
  of a sharp turn, as the filter does in other editors.
- **A custom brush or pattern is at most 64 × 64**, lives for the session, and is not saved.
  Picking Round or Square drops the custom brush (Ctrl+B makes it again).
- **Tiled mode wraps what is drawn**, not what is filled or moved: the bucket's area and the
  move tool stop at the canvas edge. The selection outline is only drawn on the middle tile.
- **Reference layers**: PNG only, at most 4096 pixels on a side; placed as large as fits, in the
  middle, and cannot be moved or scaled yet. A reference below every image layer is drawn under
  the sprite, any other one over it — it is never mixed in between two layers.
- **Palette files hold neither transparency nor ramps.** Importing replaces the palette.
- **Reduce to Palette** goes by red, green and blue distance and keeps each pixel's alpha.
- **Shade ink needs an exact match**: a pixel whose colour is in no ramp is left alone.
- At the default window size, Tool Options scrolls to reach the pattern picker and symmetry.

## Phase 3 task list (done)

Core:

- [x] Selection as a mask on the sprite: rectangle, lasso (polygon), magic wand; replace / add / subtract / intersect; invert, select all, deselect; undoable
- [x] Selection is a mask stage of the stroke pipeline, so every tool respects it
- [x] Shape tools: line, rectangle, ellipse (outline and filled)
- [x] Bucket fill (contiguous / global, tolerance), gradient (dithered or smooth)
- [x] Move tool; cut / copy / paste / delete; flip, rotate 90°, nearest-neighbour scale of the selection
- [x] Canvas resize, crop to selection, sprite scale
- [x] Several open documents in the editor

IO:

- [x] Golden images for line, rectangle, ellipse, bucket, gradient, and for drawing inside a selection

App:

- [x] Commands, shortcuts and menus for all of the above; system clipboard as an image
- [x] Canvas: selection outline (marching ants), tool previews, modifier keys for selection modes
- [x] Tool Options per tool; dialogs for canvas size, sprite size, scale selection
- [x] Tabs for several open sprites (moved here from section 5, agreed 2026-10-11)
- [x] `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` pass (283 tests); commits along the way

### How Phase 3 was checked

- **Every painting tool respects the selection and is one undo step**: one test runs pencil,
  eraser, line, rectangle, ellipse, bucket and gradient across a selection, checks that no pixel
  outside it changed, that exactly one history entry appeared, and that undo and redo restore
  the sprite exactly. The move tool has its own tests (with and without a selection, overlapping
  its own old position, cancelled).
- **Edits**: copy, cut, paste, delete, flip, rotate and scale each undo exactly; canvas resize,
  crop and sprite scale too, including getting cut-off pixels and the selection back.
- **Golden images** (`shapes`, `bucket`, `gradient`, `selection`), looked at enlarged.
- **Commands**: clipboard, select all / none / invert, transforms, canvas size with anchors,
  crop, sprite size, tool settings, several sprites each keeping file, view and unsaved state,
  reopening an already open file.
- **Headless UI tests**: dragging with the rectangle-select tool selects and the pencil then
  stays inside; Ctrl+D / Ctrl+A; clipboard shortcuts in the form the window really sends them;
  switching and closing sprite tabs.
- **In the real window**: a capture with two tabs, a dithered gradient, an ellipse, a lasso
  selection with its outline, the full tool list and the bucket's options.
- **Not checked by me**: the system clipboard with another program, the three size dialogs and
  the new menus being clicked, selection modifier keys with a real keyboard.

### Known limits of Phase 3

- **Ctrl+V depends on how the keys are released.** The windowing layer swallows the Ctrl+V key
  press when the clipboard holds no text (as after copying pixels), so paste is triggered by the
  *release* of V while Ctrl is still down. Releasing Ctrl first does nothing. Edit → Paste and
  the command palette always work. A proper fix needs a change in egui-winit or a clipboard crate
  that can put text and image on the clipboard together.
- The selection is not saved in the `.acms` file.
- Moving pixels off the canvas loses them (undo brings them back).
- Paste lands where the pixels were copied from, or centred if that does not fit; it is not
  attached to the mouse.
- The gradient fills the selection, or the whole canvas without one.
- Magic wand and bucket look at the selected layer only, not at all layers together.
- Sprite tabs are a strip above the canvas, not dockable tabs; sprites cannot be shown side by side.

## Phase 2 task list (done)
Core:

- [x] Layer tree: image layers (opacity, blend mode, visible, locked, alpha lock) and groups (children, visible, collapsed)
- [x] Undoable layer operations in transactions: add, delete, duplicate, rename, move / reorder, merge down, flatten, and every property change
- [x] Slider drags (opacity) collapse into one undo step
- [x] Blend modes: normal, multiply, screen, overlay, add; layer opacity; hidden layers and groups
- [x] Compositor keeps the flattened frame and only recomposites the damaged rectangle
- [x] Tools respect lock, alpha lock and hidden layers

IO:

- [x] `.acms` format version 2 (layer tree and properties) with a migration from version 1; a Phase 1 file kept in `tests/samples/`
- [x] Golden images for compositing (each blend mode, opacity, groups, hidden layers)

App:

- [x] Layer commands and shortcuts
- [x] Layers panel: select, visibility / lock / alpha-lock toggles, rename, drag to reorder, groups, opacity, blend mode
- [x] Menu bar and status bar (moved here from the open questions, agreed 2026-10-11)
- [x] `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` pass (234 tests); commits along the way

### How Phase 2 was checked

- **Every layer operation undoes exactly**: a test helper runs each one as a transaction and
  compares the whole sprite before, after undo and after redo. Covered: add layer, add group,
  delete (also a whole group), duplicate (also a whole group), move within a list / into a group /
  out of it, rename, visibility, opacity, blend mode, lock, alpha lock, merge down, flatten.
- **Compositing matches golden images**: one per blend mode (`blend_*.png`) and one for opacity,
  groups and hidden layers (`layers_opacity_groups.png`), all looked at enlarged before being
  committed. Blend maths is also checked against hand-computed values and identities.
  Merging down and flattening are checked to leave the picture pixel-identical.
- **The cached compositor equals a full recomposition** after every kind of change, undo and redo.
- **Format**: layered sprites round-trip; a hand-built version 1 manifest and a real file saved by
  the Phase 1 build both load.
- **Headless UI tests**: clicking a row selects it, the eye hides a layer (and the pencil then does
  nothing on it), dragging a row reorders or moves it into a group, F2 renames in place, a folded
  group hides its rows, the status bar reports the pixel and colour under the pointer.
- **In the real window**: launched with a layered sprite and inspected in captures, dark and light:
  multiply stripe, a 63 % layer inside a group, a hidden layer, the Layers panel, menu bar and
  status bar.
- **Performance** (target: 60 fps while drawing on 512 × 512 with 20 layers): with 20 full-canvas,
  translucent layers in mixed blend modes, one stroke update with a 16 px brush takes about
  0.5 ms on average and 3.3 ms at worst. Recomposing the whole canvas (opening, or changing a
  full-canvas layer's opacity) takes about 73 ms in that worst case.
- **Not checked by me**: the menus being opened and clicked, the opacity slider and blend-mode
  dropdown being used by hand, and drag-reordering with a real mouse.

### Known limits of Phase 2

- Groups have visibility only, as in `PLAN.md` 4.1: no opacity or blend mode of their own.
- Dragging the opacity of a full-canvas layer on a large, many-layered sprite recomposes the
  whole canvas each step (about 73 ms for 512 × 512 with 20 layers), so it is not smooth there.
- At the default 1280 × 800 window the Layers panel shows about four rows before it scrolls.
- Layer rows show icons drawn in code (eye, padlock, checkerboard); there is no icon set yet.
## Phase 1 task list (done)

Core (`acms-core`, no egui, no file IO):

- [x] `Rgba8`, `Point` / `Rect`, `Image` (RGBA8, straight alpha)
- [x] Document model: `Sprite` (size, palette, layers, frames, cels by `(LayerId, frame)`), stable `LayerId`, cels cropped to their content with an origin
- [x] Transactions: every pixel change goes through one, stores only the changed region (before / after)
- [x] History: list with a cursor, undo / redo / jump, memory limit, revision number for "unsaved changes"
- [x] Stroke pipeline: interpolate (Bresenham) → brush stamp (square / round, size N) → ink (simple, erase) → canvas mask → preview buffer → commit as one transaction
- [x] Compositor: flatten a frame (or a rectangle of it), with the stroke preview on top
- [x] `Tool` trait + tools: pencil, eraser, eyedropper
- [x] `Editor`: document, primary / secondary colour, brush, tool registry and active tool
- [x] Typed command parameters (deferred from Phase 0)

IO (`acms-io`):

- [x] `.acms` save / load (zip: `manifest.json` with `format_version`, `cels/<id>.png`, `thumb.png`)
- [x] PNG export with integer scale
- [x] Round-trip tests; golden image tests for pencil, eraser and eyedropper in `tests/golden/`

App (`acms-app`):

- [x] Commands: new, open, save, save as, export PNG, undo, redo, history jump, tool selection, colours, brush, zoom, pan, grid
- [x] Keymap: default shortcuts for the above; optional `args` per binding
- [x] Viewport: sprite texture (nearest), checkerboard, pixel grid, zoom at cursor in integer steps, pan with middle mouse or space + drag
- [x] Pointer input → active tool, no gaps on fast strokes
- [x] Panels: Tools, Tool Options (brush), Colour (primary / secondary, picker, hex), Palette (basic grid), History
- [x] Dialogs: new sprite, export PNG, native file dialogs (`rfd`), unsaved-changes confirmation
- [x] `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` pass (160 tests); commits along the way

### How Phase 1 was checked

- **Core unit tests** (70): colour maths, images, the sprite model, transactions
  (do → undo → redo gives identical data, failed transactions roll back, only the changed area
  is stored, history limit), every stage of the stroke pipeline, compositor, tools, editor,
  command parameters.
- **IO tests** (15): `.acms` save → load → compare, damaged and too-new files, atomic saves,
  PNG encode / decode / export. A saved file was also opened with an independent zip reader.
- **Golden images** (5, `tests/golden/`): scripted strokes through pencil, eraser and eyedropper.
  The images were looked at enlarged before being committed. Regenerate with
  `ACMS_UPDATE_GOLDEN=1 cargo test -p acms-io --test golden`.
- **Command tests**: new / open / save / save as / export through real files, failures,
  unsaved-changes prompts, undo / redo / jump, tools, colours, brush, zoom, pan.
- **Headless UI tests** (`app.rs`): real pointer, wheel and key events through full egui frames —
  dragging draws one undoable stroke, a fast drag leaves no gaps, right button uses the secondary
  colour, tool shortcuts, Escape cancels a stroke, the wheel zooms around the pointer, middle-drag
  pans, a dialog blocks the canvas and shortcuts, closing the window asks about unsaved changes.
- **In the real window**: launched with a drawn sprite and inspected in captures — canvas,
  checkerboard, pixel grid, translucent pixels, all panels, History after undo, the export dialog,
  the command palette, dark and light theme.
- **Start-up time** (target: under 1 second): the release build shows its window in about
  0.35 s; the very first start after building took 1.2 s.
- **Not checked by me**: drawing with a real mouse in the real window, the native file dialogs,
  and frame rate while drawing. These need a person at the machine.

### Known limits of Phase 1

- One sprite is open at a time (see "Open questions").
- The colour picker's R / G / B readout can be off by one for translucent colours (egui converts
  through HSV). The colour itself stays exact until it is edited with the picker.
- The eyedropper ignores fully transparent pixels instead of picking "nothing".
- `thumb.png` in an `.acms` is the flattened first frame at 1×, not a scaled thumbnail.

## Decisions

- **Command context** (agreed 2026-10-11, in `PLAN.md` 4.2). `CommandRegistry<C>` stays in
  `acms-core`, generic over its context. The app's context is `AppState`; its document-related
  part is `acms_core::editor::Editor` (document, colours, brush, tools).
- **Command parameters.** A command declares named parameters with a type (bool, whole number,
  number, text, colour) and whether they are required. The registry checks and converts arguments
  before the command runs. A command that needs something it was not given asks for it: a dialog
  (`file.new`, `file.export_png`) or a native file dialog (`file.open`, `file.save_as`), which then
  runs the same command again with the arguments.
- **Config folder crate** (agreed 2026-10-11): `directories`.
- **Keymap file holds overrides, not the whole keymap**, so shortcuts added in later versions
  reach users who already have a file.
- **Cels are always cropped to their content**: no fully transparent border, an empty cel is
  simply absent, and every fully transparent pixel is stored as `(0, 0, 0, 0)`. This is what
  makes undo return byte-identical data.
- **Tools are not commands.** Pointer input goes canvas → `Editor` → active tool → transaction,
  as in `PLAN.md` 4.4 / 4.5. Everything else the UI does is a command.
- **Sprite size limit: 4096 × 4096** (`MAX_SPRITE_SIZE`). The canvas is one texture and this
  size is safe on every GPU. To be revisited if larger canvases are wanted.
- **Unsaved changes are never dropped silently**: New, Open, Quit and closing the window ask
  first. This is not spelled out in the plan; it was added because Phase 1 introduces saving.
- **Layers are a nested tree** (`Sprite::layers()` are the top-level layers; a group owns its
  children). A position is a `Slot { parent, index }`, index counted from the bottom.
- **Layer ids are never reused**, not even after undoing the layer's creation, so an id in a
  script or a keymap always means the same layer.
- **Folding a group is view state**: it is saved with the file but is not an undo step and does
  not mark the sprite as changed. Selecting a layer is not an undo step either. Everything else
  about layers is.
- **Visibility, lock and alpha lock are undoable**, like every other property change.
- **Blending follows the usual compositing rule**: a blend mode only shows where there is
  something below. On transparent pixels every mode looks like Normal.
- **Flatten keeps what you see**: hidden layers are dropped. **Merge down** applies the upper
  layer's opacity and blend mode and keeps the lower layer's own properties.
- **Tools do not draw on a locked or hidden layer, or with a group selected.** The cursor turns
  into "not allowed" and the status bar says why. A locked layer also refuses pixel changes from
  any other source; merging onto it is refused.
- **Alpha lock** recolours existing pixels and keeps their alpha; the eraser does nothing.
- **`.acms` format version 2.** Version 1 files are upgraded when loaded; saving writes version 2.
- **The selection lives on the sprite and is undoable**, but is not written to the file.
- **Selecting with a plain click deselects.** Shift adds, Alt subtracts, Shift+Alt intersects.
- **Opening or creating a sprite never replaces another**: it gets a tab. Only Close and Quit ask
  about unsaved changes.
- **System clipboard crate**: `arboard` (already a dependency of egui-winit), added to the tech
  table. Copy puts the image on both the app's own clipboard and the system one.
- **Dev builds optimise `acms-core`** (`[profile.dev.package.acms-core]`), so `cargo run` stays
  responsive on large sprites.
- **Symmetry is saved with the sprite but is not an undo step** and does not mark the sprite as
  changed, like folding a group: it is how the sprite is worked on, not what is in it.
  Pixel-perfect, tiled mode, the ink and the pattern belong to the editor, not to a sprite.
- **Which strokes are mirrored**: freehand lines and shapes. Bucket, gradient and move are not.
- **Tiled mode is one switch** for both wrap-around strokes and the 3 × 3 preview.
- **A custom brush stamps its own colours** with the Simple ink; the eraser, the dither ink and
  the shade ink only use its shape.
- **Dither**: the primary button puts the primary colour where the pattern says "first", the
  secondary button swaps the two. A transparent colour in the pattern erases.
- **Shade**: the primary button moves a pixel one step towards the end of the first ramp that
  contains its colour, the secondary button one step back. Ramps hold colours, not palette
  positions, so sorting the palette does not disturb them.
- **A reference picture is not pixels of the sprite.** It keeps its own resolution, is stretched
  over a rectangle of the canvas and is drawn by the view, so a photo stays readable on a 32 × 32
  sprite. In the model it is a layer kind holding the picture and that rectangle (`PLAN.md` 4.1
  lists only `visible` and `opacity`). A new one goes at the bottom of the layer list.
- **Palette changes are undo steps**; replacing a colour and reducing to the palette skip locked
  layers rather than fail.
- **`.acms` format version 3.** Version 1 and 2 files are upgraded when loaded.
- **Linked cels are a fact about the sprite, kept apart from the cels**: a table says which
  cels of a layer are one and the same, and every write to one is copied to the others. That is
  what lets an empty cel be linked, and undo bring all of them back.
- **Frame changes are recorded as one snapshot** of frames, cels, links and tags. The pictures
  are shared, so a snapshot is cheap.
- **Playing shows the frames on the canvas** (it moves the active frame, which is not an undo
  step). Stopping returns to the frame playing began on; picking a frame by hand stops there.
  A stroke in progress holds the frame. The Preview panel plays on its own clock, always.
- **One "play tag" setting** decides what Play, the Preview panel and the export dialogs start
  with: every frame, or one tag.
- **Exports write one pass through the frames**: a ping-pong tag goes there and back without
  repeating its end frames, so the GIF loops cleanly.
- **Spritesheet JSON is Aseprite's "hash" form**, with the frames written in order and named
  `<file name> <number>.acms`. Padding is put around every frame and along the sheet's edge.
- **`.acms` format version 4.** Versions 1 to 3 are upgraded when loaded.
- **New dependency: `gif`** (0.14, with `color_quant` and `weezl`), for the GIF export; kept
  (agreed 2026-10-12). It also decodes, which the tests use.
- **A tilemap layer is an image layer whose pixels are derived.** Its cels are kept as ordinary
  pictures, redrawn from the tile grids whenever tiles change, so compositing, exports, the onion
  skin and reading pixels need no special case. Only writing differs: a pixel write on a
  tilemap is turned into tile edits, recorded with the same snapshot as frame changes.
- **"Auto" is one mode** as the plan describes it: drawing changes the tile under the pointer
  (and so every copy of it), makes a tile for an empty cell, and merges tiles that end up alike.
- **Tile 0 is "no tile"**, tiles count from 1, and Tiled's global tile numbers follow directly.
- **Slices are not per frame** and are stored in the sprite, undoable, saved in the file.
- **`.acms` format version 5.** Versions 1 to 4 are upgraded when loaded.
- **The compositor may use threads.** `acms-core` still has no UI and no file access; threads
  are plain `std::thread::scope`, no new dependency.
- **Aseprite files are read with `aseprite-loader`** (0.4, MIT OR Apache-2.0, updated in 2026,
  no heavy dependencies). `asefile` was the alternative: older, and it pulls in the `image`
  crate. Only its parser is used; turning chunks into a sprite is ours, because its own
  loader refuses files with tilemap layers. The parser is called inside `catch_unwind`: it is
  third-party code reading untrusted files.
- **Settings are three small JSON files** next to the keymap (`preferences.json`,
  `session.json`) rather than eframe's own persistence, so they can be read and edited, and
  a broken one costs only itself.
- **Commands cannot reach the keymap** (it is not part of the state they act on), so
  `keymap.*` commands leave a request that the app carries out at the start of the next frame.
  Reload Scripts works the same way.
- **Autosave writes on a background thread**, from a clone of the sprite (which shares its
  pictures), so that saving a large sprite never costs a frame.
- **Recovery copies live in the local data folder**, not in the configuration folder: they
  are large and belong to one machine.
- **Scripts reach the app through one trait** (`acms_script::Host`): the editor, "run this
  command", "ask for a folder". The script crate never sees app types; the app wraps each
  script command as an ordinary registry command that asks for the script to be run.
- **`app.transaction` is an undo group in the document**, not one `Transaction`: steps made
  while it is open (pixel writes, whole commands) are folded into one step when it closes, or
  undone if it fails. That is what lets a script mix its own drawing with commands.
- **Half of the API is written in Lua** (`prelude.lua`): the objects scripts see. The Rust half
  answers plain requests. The host function is swapped in for the duration of each call, so
  nothing in Lua can hold on to the app.
- **A dialog pauses the script as a coroutine.** `Dialog:show` yields; the app shows the dialog
  and resumes the script with the answer. No frame is ever blocked.
- **Scripts draw the way tools do**: inside the selection only, and never on a locked layer.
  Alpha lock is not applied, since filters must be able to change transparency.
- **Frames, layers and palette entries count from 1 in scripts** (they are Lua lists); pixel
  positions count from 0. Command arguments are passed on unchanged and count from 0.
- **Additions to the plan's API list**, each needed by one of the plan's own examples:
  `cel:set_image`, `app.active_layer` / `active_frame` / `active_cel`, `sprite.tags`,
  `app.choose_folder` / `app.join_path`.
- **A user script with the file name of a bundled example replaces it**, so an example can be
  changed without two commands of the same id fighting.
- **Limits: 10 seconds, 256 MB** per Lua state. Not in the plan; added so that "a script can
  never crash the app" also covers freezing it.
- **Adding, removing and dragging palette colours** are part of Phase 4 (agreed 2026-10-12).
  Dragging a swatch onto another moves it there; the selection is cleared, since it is made of
  positions.

## Open questions

The four section 5 items without a phase were placed on 2026-10-11 and written into
`PLAN.md`: menu bar and status bar → Phase 2, tabs for several sprites → Phase 3, Preview
panel → Phase 5.

The three questions left by Phase 4 were settled on 2026-10-12 ("go with your suggestions") and
written into `PLAN.md`: adding and removing palette colours stays; dragging a swatch to reorder
the palette was added to Phase 4 and built (`palette.move_color`); section 4.1 now describes the
reference layer as built.

The three questions left by Phase 7 were settled on 2026-10-14 ("you can keep your
changes/decisions") and written into `PLAN.md`: the five additions to the scripting API, the
10 second / 256 MB limits, and a user script replacing the example of the same name.

On the same day the performance target in `PLAN.md` 4.6 was changed from 60 to 120 fps.

None open.

## The keymap file

Read once at startup from `%APPDATA%\acms-mk3\config\keymap.json` (Windows) or
`~/.config/acms-mk3/keymap.json` (Linux). The app never writes it; that comes with the keymap
editor in Phase 8. The Log panel says at startup which file was used and what was skipped.

```json
{
  "bindings": [
    { "keys": "Ctrl+J", "command": "view.toggle_grid" },
    { "keys": "Ctrl+1", "command": "brush.set_size", "args": { "size": 1 } },
    { "keys": "Ctrl+G", "command": null }
  ]
}
```

- Each entry binds a chord to a command id, replacing what that chord did. `null` unbinds it.
- `args` are passed to the command. Numbers, text and true / false are allowed; a colour is
  written as text (`"#FF8800"`).
- Only changes go in the file; everything not mentioned keeps its default.
- A file that is not valid is ignored as a whole (defaults are used). An entry with an
  unparseable chord or unusable arguments is skipped. A binding to an unknown command id is kept
  and reported.

### Default shortcuts

| Keys | Command |
|---|---|
| Ctrl+N / Ctrl+O | New sprite / Open |
| Ctrl+S / Ctrl+Shift+S | Save / Save As |
| Ctrl+E | Export PNG |
| Ctrl+Z / Ctrl+Shift+Z or Ctrl+Y | Undo / Redo |
| B / E / I | Pencil / Eraser / Eyedropper |
| L / U / Shift+U | Line / Rectangle / Ellipse |
| G / Shift+G | Bucket fill / Gradient |
| V / M / Q / W | Move / Rectangle select / Lasso / Magic wand |
| Ctrl+X / C / V, Delete | Cut / Copy / Paste, delete the selected pixels |
| Ctrl+A / Ctrl+D / Ctrl+Shift+I | Select all / Deselect / Invert selection |
| Ctrl+W, Ctrl+Tab / Ctrl+Shift+Tab | Close sprite, next / previous sprite |
| Ctrl+B | Brush from the selection |
| Alt+N / Alt+D | New frame / Duplicate frame |
| . / , and Home / End | Next / previous frame, first / last frame |
| Enter | Play / Stop |
| F3 | Toggle onion skin |
| T / C | Tile Stamp / Slice tool |
| Ctrl+Shift+N | New layer |
| F2 | Rename the selected layer |
| X | Swap primary and secondary colour |
| Ctrl+Plus / Ctrl+Minus / Ctrl+0 | Zoom in / Zoom out / Zoom to fit |
| Ctrl+G | Toggle pixel grid |
| Ctrl+Shift+P or Ctrl+K | Command palette |
| Ctrl+Shift+T / Ctrl+Shift+R | Toggle theme / Reset panel layout |
| Ctrl+Q | Quit |

Mouse: wheel zooms at the pointer, middle-drag or Space + drag pans, left button draws with the
primary colour, right button with the secondary colour, Escape abandons the stroke in progress.

Layers panel: click a name to select, double-click (or F2) to rename, drag a row to reorder it
or drop it on a group to move it inside. The icons on each row toggle visibility, lock and alpha
lock. The other layer commands (merge down, flatten, move up / down, …) are in the Layer menu
and the command palette.

Timeline: click a cel to select it and show its frame; Shift+click another cel of the same
layer to select the run between them. Drag a cel to move it, with Ctrl held to copy it. Drag a
frame's number to move the frame. Click a tag's bar to change or delete it. The exports are in
the File menu.

Scripts: the Scripts menu lists the commands scripts added, and Reload Scripts. Script tools
are in the Tools panel. The Script Console (a tab at the bottom) shows what scripts print and
runs a line of Lua on Enter. Your own scripts go in the folder the console names when the app
starts; `scripts/API.md` describes what a script can do.

Settings: Edit → Preferences… (theme, interface size, undo memory, autosave) and Edit →
Keyboard Shortcuts… (find a command, Change… and press the new keys). View has the three
layouts. File → Open Recent lists the last ten files; a file dropped on the window is opened;
File → Export Timelapse… replays the undo history as a GIF.

Palette panel: click a swatch for the primary colour, right click for the secondary one. Ctrl
click adds a swatch to the selection, Shift click selects a run; "Ramp" makes a ramp from the
selected swatches in the order they were picked. Everything else about the palette is in the
Palette menu. Inks, patterns, pixel-perfect, symmetry and tiled mode are in Tool Options and,
like everything, in the command palette (try "ink", "symmetry", "tiled").

## Phase 0 task list (done)

- [x] `git init`, Rust `.gitignore`
- [x] Cargo workspace with `acms-core`, `acms-io`, `acms-script`, `acms-app` (dependency direction app → script → io → core)
- [x] Dependencies added with `cargo add`; egui / eframe / egui_dock sources read for the resolved versions
- [x] `acms-core`: command registry, no egui, unit tests
- [x] `acms-app`: eframe window (wgpu backend), `theme.rs` tokens (dark + light), docking with a default layout
- [x] `acms-app`: keymap, command palette with fuzzy search and shortcuts
- [x] Keymap file: user bindings loaded from the config folder on top of the defaults

## Deferred from the plan's description

Described in `PLAN.md` but not part of the "Done when" of a finished phase:

- **Custom fonts and icon set** (5). Text sizes, spacing and colours are set explicitly, but the
  typeface is still egui's bundled one and tools are text buttons; `assets/` does not exist yet.
- **`log` crate wiring** (2). The Log panel shows lines written by commands; the `log` facade is
  not hooked up to it yet.
- The `assets/` folder is created when it first has content.
- **Autosave "every N minutes"** (4.7) is done; **"layouts are saved and restorable"** (5) is
  done as "kept between runs, plus three presets", without user-named layouts.

## Notes for later phases

- egui 0.36: `eframe::App::ui(&mut self, ui, frame)` receives a `Ui`, not a `Context`;
  panels use `.show(ui, ..)`; styles are set per theme with `Context::set_style_of`.
- egui matches shortcuts ignoring extra Shift/Alt, so the keymap checks chords with more
  modifiers first. Its own Ctrl+Plus / Minus / 0 interface zoom is switched off in `theme::install`
  so those keys can zoom the canvas.
- egui_dock 0.21: the fraction passed to `split_left` / `split_above` is the share of the *new*
  (left / top) node, despite what the method docs say. `split_right` / `split_below` give the
  share of the existing node.
- While the dock is shown it is taken out of `AppState`, so panels can be handed the whole state.
  A command that replaces the layout bumps `layout_generation` so the old one is not put back.
- eframe does not run the UI while its window is covered, so the window cannot be driven with
  posted messages from a script; to look at a specific state, start the app in that state.
- Right after a new egui release, `cargo add` can fail to resolve sibling crates until the
  registry index catches up; retrying fixed it.
- egui_dock keeps every panel at least `style.separator.extra` points large (default 175) and
  applies that to the default layout too; `theme::dock_style` lowers it to 64.
- A panel whose content changes height with the selection makes its rows jump under the pointer
  (this broke drag-reordering once). Keep such controls in place and disable them instead.
- Headless UI tests click at positions recorded by the panels; a widget that is laid out outside
  the visible part of its panel cannot be clicked, which is how the Layers panel being too
  cramped was found.
- Phase 3 will need: selections as a mask stage in `stroke.rs` (next to `lock_alpha`), more ops
  in `document.rs` for canvas resize, and `AppState` holding several documents for sprite tabs.
- A stroke's settings are fixed when it begins (`StrokeSettings`); tools ask for a
  `StrokeKind` (freehand, shape, plain) and the pipeline decides what applies. A new ink is a
  variant of `Ink` plus a case in `tool::ink_for`.
- The preview buffer can take pixels back (`StrokeBuffer::take_back`), which is how the
  pixel-perfect filter removes a corner it has already shown. Its `bounds` may therefore be
  larger than what is touched; `get` is what counts.
- Phase 5 will meet reference layers again: they have no cels, so they are the same in every
  frame, and the compositor already skips them.
- PowerShell 5.1 reads scripts without a BOM as ANSI: keep non-ASCII text out of helper scripts
  (it silently broke a search-and-replace on "…").
- Time in tests: `RawInput.time` drives playback in the headless harness. Use times that are
  exact in binary (multiples of 1/8 s): `10.1 - 10.05` is a hair under 50 ms.
- Phase 6 will add tilemap layers: `Sprite::check_cel` is the gate for "has pixels", and the
  Timeline shows cels only for layers that pass `as_image()`.
- A JSON file cannot hold an infinite number: `DockState` has some (the rectangles of panels
  never shown), they are written as `null`, and `settings::mend` puts numbers back on load.
- `ctx.set_zoom_factor` takes effect a frame later; tests have to run a frame or two.
- Timing tests are `#[ignore]`d and only assert in release builds; run them with `--release`.
- A commit chained after clippy with `;` goes through even when clippy fails; chain with `&&`.
- The Rust version is pinned in `rust-toolchain.toml` (1.97.1): CI's newer stable brought a
  new clippy lint and failed. Moving to a newer Rust is a change of its own: bump the file, fix
  the new lints.
- Releases: tag `vX.Y.Z` on a green commit; the CI release job uploads both executables as
  artifacts; `gh release create` with the zip / tar.gz made from them.
- `Editor::document_mut` abandons the stroke in progress; `document_mut_by_id` does not. Code
  that changes the document from inside a tool's own stroke must use the second.
- Bash heredocs in this environment break on apostrophes; write scripts to files instead.
- Python is on this machine and edits source files more safely than PowerShell 5.1 (UTF-8, exact
  one-match replaces); `\\u{...}` in a Python string must be written with a doubled backslash.
- If full-canvas recomposition becomes a problem, the place to optimise is the per-pixel loop in
  `compositor::compose_rect` (row slices instead of `get` / `set`, a fast path for opaque Normal).

## Known bugs

None known.

## Ideas

(Things that are not in the plan go here instead of into the code.)

- Commands to show a single closed panel again (today only "Reset Panel Layout" brings panels back).
- A command that opens the keymap file (creating it if missing) in the system editor.
- Open a file given on the command line (needed for double-click in the file manager).
- Shortcuts to grow / shrink the brush (`[` and `]`).
- Opacity and blend mode for groups.
- A "solo" click on the eye (hide every other layer).
- Show the file name and unsaved mark in the window title, not only on the canvas tab.
- Linked duplicate of a frame; link cels across a whole frame at once.
- Tags that move with their frames, and tag rows that do not overlap.
- Timeline: select several whole frames and drag them together; a right-click menu.
- Onion skin that wraps around inside the playing tag.
- APNG or WebP export for animations with half-transparent pixels.
- Resize the canvas with tilemaps (re-cut or keep the grid); change a tileset's tile size.
- A "manual" tile mode where an edited cell gets its own new tile; remove unused tiles.
- Convert an image layer to a tilemap; share a tileset from the dialog; reorder tiles.
- Slice handles on the canvas, a slice list, per-frame slices.
- Import a tileset picture or a Tiled map.
- Open a PNG as a new sprite; export to Aseprite; import Aseprite tilemaps.
- Named layouts of the user's own; a warning before a key is taken from another command.
- A timelapse of all frames, or as a video; keep the undo history in the file so a timelapse
  can span sessions.
- Code signing; a macOS build; Flatpak or AppImage; the `log` crate wired to the Log panel; an icon set for the tools.
- Autosave copies tied to the running process, so two windows do not see each other's.
- Scripts: a button that opens the scripts folder; a history for the console line; filters
  with a parameter dialog and a live preview; script commands with arguments; tool options
  and a brush preview for script tools; `sprite` objects for sprites other than the active
  one; reading files (a palette, an image) from a picked folder; a faster way to read many
  pixels than one call per pixel.
- Movable symmetry axes (drag the mirror lines, or centre them on the selection).
- Move and scale a reference picture with the move tool; reference pictures from JPEG files.
- Tiled mode for the bucket and the move tool (fill and move across the edge).
- Keep custom brushes and patterns in a list, and save them.
- A two-column or icon Tools panel, so Tool Options gets more room.
