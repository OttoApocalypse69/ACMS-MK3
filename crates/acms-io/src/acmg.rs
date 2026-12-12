//! ACMG, "advanced character imagery": a whole sprite written as text, one character per
//! pixel, like CMG; but the character can be any of Unicode's, so there are as many colours
//! as a sprite needs. The format is described in `docs/acmg.md`; this module is
//! what ACMS reads and writes.
//!
//! Reading is strict and says where a file goes wrong, by line. Nothing in a file can make the
//! reader go deeper than the group limit or allocate more than the limits of a sprite allow.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

use acms_core::color::Rgba8;
use acms_core::geom::{Point, Rect};
use acms_core::image::Image;
use acms_core::palette::{MAX_PALETTE_COLORS, MAX_RAMPS};
use acms_core::sprite::{
    BlendMode, CelSource, Direction, Frame, GroupLayer, ImageLayer, Layer, LayerId, LayerKind,
    MAX_FRAME_MS, MAX_FRAMES, MAX_GROUP_DEPTH, MAX_LAYERS, MAX_SLICES, MAX_SPRITE_SIZE, MAX_TAGS,
    Palette, PaletteEntry, Sprite, Symmetry, Tag,
};
use acms_core::tiles::Slice;

use crate::IoError;
use crate::aseprite::Imported;
use crate::cmg;

/// The version of the format this module reads and writes.
pub const VERSION: u32 = 1;

/// Most bytes all cels of a file may unpack to together.
const MAX_DECODED_BYTES: usize = 1 << 30;

/// Whether a character can stand for a colour. Any character can, except those that would
/// not show as one character in its place in a text editor: space (no colour), control
/// characters and other white space, invisible characters, combining marks (they join the
/// character before them), and right-to-left letters (they turn the row around). And `"`,
/// which starts a name.
pub fn key_character(c: char) -> bool {
    let code = c as u32;
    let invisible = matches!(
        code,
        0x00AD
            | 0x034F
            | 0x061C
            | 0x115F
            | 0x1160
            | 0x17B4
            | 0x17B5
            | 0x180B..=0x180F
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0x3164
            | 0xFE00..=0xFE0F
            | 0xFEFF
            | 0xFFA0
            | 0xFFF0..=0xFFFB
            | 0xE0000..=0xE0FFF
    );
    let combining = matches!(
        code,
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F
    );
    let right_to_left = matches!(
        code,
        0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFE | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF
    );
    !c.is_control() && !c.is_whitespace() && c != '"' && !invisible && !combining && !right_to_left
}

/// The characters given to colours when writing, range by range, in order: those that read
/// best first. ASCII letters, digits and signs come before all of these.
const KEY_RANGES: [(u32, u32); 14] = [
    (0x2580, 0x259F), // block elements: █ ▓ ▒ ░ and parts of blocks
    (0x00C0, 0x024F), // Latin letters with accents
    (0x0391, 0x03A1), // Greek
    (0x03A3, 0x03A9),
    (0x03B1, 0x03C9),
    (0x0400, 0x045F), // Cyrillic
    (0x0531, 0x0556), // Armenian
    (0x3400, 0x4DBF), // CJK: two places wide in a text editor, from here on
    (0x4E00, 0x9FFF),
    (0xAC00, 0xD7A3),   // Hangul
    (0x20000, 0x2A6DF), // CJK, rarer
    (0x2A700, 0x2B73F),
    (0xF0000, 0xFFFFD), // private use: shown as boxes, but a colour all the same
    (0x100000, 0x10FFFD),
];

/// Where the characters that take two places in a text editor start.
const FIRST_WIDE: u32 = 0x3400;

/// Every character given to colours when writing, in order.
fn key_characters() -> impl Iterator<Item = char> {
    let ascii = ('A'..='Z')
        .chain('a'..='z')
        .chain('0'..='9')
        .chain(('!'..='~').filter(|c| !c.is_ascii_alphanumeric() && *c != '"'));
    let more = KEY_RANGES
        .into_iter()
        .flat_map(|(from, to)| (from..=to).filter_map(char::from_u32));
    ascii.chain(more).filter(|c| key_character(*c))
}

/// How many colours an ACMG file can hold: one for each character [`key_characters`] gives.
pub fn max_colors() -> usize {
    key_characters().count()
}

/// Whether a file name looks like an ACMG file.
pub fn is_acmg_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("acmg"))
}

// Reading -----------------------------------------------------------------------------------

/// A mistake at a line of the file.
fn at_line(line: usize, why: impl std::fmt::Display) -> IoError {
    IoError::Invalid(format!("line {line}: {why}"))
}

/// One value of a directive.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Word(String),
    Text(String),
}

/// Splits a directive into its values: words, and texts in double quotes.
fn tokens(line: &str, number: usize) -> Result<Vec<Token>, IoError> {
    let mut tokens = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        if c == '"' {
            chars.next();
            let mut text = String::new();
            loop {
                match chars.next() {
                    Some('"') => break,
                    Some('\\') => match chars.next() {
                        Some('"') => text.push('"'),
                        Some('\\') => text.push('\\'),
                        Some('n') => text.push('\n'),
                        _ => return Err(at_line(number, "only \\\", \\\\ and \\n can follow \\")),
                    },
                    Some(c) => text.push(c),
                    None => return Err(at_line(number, "a text is not closed with \"")),
                }
            }
            tokens.push(Token::Text(text));
        } else {
            let mut word = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() || c == '"' {
                    break;
                }
                word.push(c);
                chars.next();
            }
            tokens.push(Token::Word(word));
        }
    }
    Ok(tokens)
}

/// The values of one directive, taken in order.
struct Args {
    values: std::vec::IntoIter<Token>,
    line: usize,
}

impl Args {
    fn word(&mut self, what: &str) -> Result<String, IoError> {
        match self.values.next() {
            Some(Token::Word(word)) => Ok(word),
            _ => Err(at_line(self.line, format!("expected {what}"))),
        }
    }

    fn text(&mut self, what: &str) -> Result<String, IoError> {
        match self.values.next() {
            Some(Token::Text(text)) => Ok(text),
            _ => Err(at_line(
                self.line,
                format!("expected {what} in double quotes"),
            )),
        }
    }

    fn number<T: std::str::FromStr>(&mut self, what: &str) -> Result<T, IoError> {
        let word = self.word(what)?;
        word.parse()
            .map_err(|_| at_line(self.line, format!("`{word}` is not a valid {what}")))
    }

    fn color(&mut self) -> Result<Rgba8, IoError> {
        let word = self.word("a colour")?;
        parse_color(&word, self.line)
    }

    fn next(&mut self) -> Option<Token> {
        self.values.next()
    }

    fn done(&mut self) -> Result<(), IoError> {
        match self.values.next() {
            None => Ok(()),
            Some(Token::Word(word)) => {
                Err(at_line(self.line, format!("`{word}` is not expected here")))
            }
            Some(Token::Text(text)) => Err(at_line(
                self.line,
                format!("\"{text}\" is not expected here"),
            )),
        }
    }
}

fn parse_color(word: &str, line: usize) -> Result<Rgba8, IoError> {
    if !word.starts_with('#') {
        return Err(at_line(
            line,
            format!("`{word}` is not a colour like #RRGGBB"),
        ));
    }
    Rgba8::from_hex(word)
        .map(Rgba8::normalized)
        .ok_or_else(|| at_line(line, format!("`{word}` is not a colour like #RRGGBB")))
}

/// A layer or group being read, until its group is closed.
struct Open {
    layer: Layer,
    children: Vec<Layer>,
}

/// The lines of a file, numbered from 1, without their line endings.
struct Lines<'a> {
    parts: std::slice::Split<'a, u8, fn(&u8) -> bool>,
    number: usize,
}

impl<'a> Lines<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        fn newline(byte: &u8) -> bool {
            *byte == b'\n'
        }
        Self {
            parts: bytes.split(newline as fn(&u8) -> bool),
            number: 0,
        }
    }
}

impl<'a> Iterator for Lines<'a> {
    type Item = (usize, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let line = self.parts.next()?;
        self.number += 1;
        Some((self.number, line.strip_suffix(b"\r").unwrap_or(line)))
    }
}

/// Everything read so far.
struct Reader {
    size: Option<(u32, u32)>,
    keys: HashMap<char, Rgba8>,
    palette: Vec<PaletteEntry>,
    ramps: Vec<Vec<Rgba8>>,
    /// Whether the palette is CMG's.
    cmg: bool,
    open: Vec<Open>,
    layers: Vec<Layer>,
    names: HashMap<String, (LayerId, bool)>,
    layer_count: usize,
    frames: Vec<Frame>,
    cels: Vec<CelSource>,
    /// For each cel there is, where its picture comes from: its own frame, or the first frame
    /// of the cels it is linked with.
    sources: HashMap<(LayerId, usize), usize>,
    decoded: usize,
    tags: Vec<Tag>,
    slices: Vec<Slice>,
    symmetry: Symmetry,
    notes: Vec<String>,
}

impl Reader {
    fn new() -> Self {
        Self {
            size: None,
            keys: HashMap::new(),
            palette: Vec::new(),
            ramps: Vec::new(),
            cmg: false,
            open: Vec::new(),
            layers: Vec::new(),
            names: HashMap::new(),
            layer_count: 0,
            frames: Vec::new(),
            cels: Vec::new(),
            sources: HashMap::new(),
            decoded: 0,
            tags: Vec::new(),
            slices: Vec::new(),
            symmetry: Symmetry::Off,
            notes: Vec::new(),
        }
    }

    fn key(&self, word: &str, line: usize) -> Result<char, IoError> {
        let mut chars = word.chars();
        let key = match (chars.next(), chars.next()) {
            (Some(c), None) if key_character(c) => c,
            _ => {
                return Err(at_line(
                    line,
                    format!(
                        "`{word}` is not a key: a key is one character that shows, other than \""
                    ),
                ));
            }
        };
        if self.keys.contains_key(&key) {
            return Err(at_line(line, format!("the key `{word}` is used twice")));
        }
        Ok(key)
    }

    fn known(&self, word: &str, line: usize) -> Result<Rgba8, IoError> {
        let mut chars = word.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => self.keys.get(&c).copied(),
            _ => None,
        }
        .ok_or_else(|| at_line(line, format!("there is no colour `{word}`")))
    }

    fn use_cmg(&mut self) {
        for (character, color) in cmg::PALETTE {
            self.keys.insert(char::from(character), color);
            self.palette.push(PaletteEntry { color, name: None });
        }
        self.cmg = true;
    }

    fn add_layer(&mut self, layer: Layer, line: usize) -> Result<(), IoError> {
        if !self.frames.is_empty() {
            return Err(at_line(line, "layers come before the first frame"));
        }
        if self.names.contains_key(&layer.name) {
            return Err(at_line(
                line,
                format!("there are two layers called \"{}\"", layer.name),
            ));
        }
        self.layer_count += 1;
        if self.layer_count > MAX_LAYERS {
            return Err(at_line(
                line,
                format!("there are more than {MAX_LAYERS} layers"),
            ));
        }
        let is_image = matches!(layer.kind, LayerKind::Image(_));
        self.names.insert(layer.name.clone(), (layer.id, is_image));
        match &layer.kind {
            LayerKind::Group(_) => {
                if self.open.len() >= MAX_GROUP_DEPTH {
                    return Err(at_line(
                        line,
                        format!("groups are more than {MAX_GROUP_DEPTH} deep"),
                    ));
                }
                self.open.push(Open {
                    layer,
                    children: Vec::new(),
                });
            }
            _ => match self.open.last_mut() {
                Some(group) => group.children.push(layer),
                None => self.layers.push(layer),
            },
        }
        Ok(())
    }

    fn close_group(&mut self, line: usize) -> Result<(), IoError> {
        let Some(Open {
            mut layer,
            children,
        }) = self.open.pop()
        else {
            return Err(at_line(line, "`end` without a group to end"));
        };
        if let LayerKind::Group(group) = &mut layer.kind {
            group.children = children;
        }
        match self.open.last_mut() {
            Some(outer) => outer.children.push(layer),
            None => self.layers.push(layer),
        }
        Ok(())
    }

    fn directive(&mut self, line: usize, text: &str, rows: &mut Lines<'_>) -> Result<(), IoError> {
        let mut values = tokens(text, line)?.into_iter();
        let Some(Token::Word(name)) = values.next() else {
            return Err(at_line(
                line,
                "a line starts with a directive, like `size` or `frame`",
            ));
        };
        let mut args = Args { values, line };
        match name.as_str() {
            "size" => {
                if self.size.is_some() {
                    return Err(at_line(line, "the size is given twice"));
                }
                let (w, h): (u32, u32) = (args.number("width")?, args.number("height")?);
                let valid = 1..=MAX_SPRITE_SIZE;
                if !valid.contains(&w) || !valid.contains(&h) {
                    return Err(at_line(
                        line,
                        format!("a sprite is 1 to {MAX_SPRITE_SIZE} pixels on a side"),
                    ));
                }
                self.size = Some((w, h));
            }
            "symmetry" => {
                let mode = args.word("a symmetry")?;
                let count = if mode == "radial" {
                    args.number("count")?
                } else {
                    0
                };
                self.symmetry = Symmetry::from_id(&mode, count)
                    .ok_or_else(|| at_line(line, format!("`{mode}` is not a symmetry")))?;
            }
            "palette" => {
                let which = args.word("a palette")?;
                if which != "cmg" {
                    return Err(at_line(
                        line,
                        format!("there is no palette `{which}`; only `cmg`"),
                    ));
                }
                if !self.keys.is_empty() {
                    return Err(at_line(line, "`palette cmg` comes before any other colour"));
                }
                self.use_cmg();
            }
            "color" | "ink" => {
                if self.cmg {
                    return Err(at_line(line, "`palette cmg` already gives every colour"));
                }
                let key = self.key(&args.word("a key")?, line)?;
                let color = args.color()?;
                if name == "color" {
                    let label = match args.next() {
                        None => None,
                        Some(Token::Text(text)) => Some(text),
                        Some(Token::Word(word)) => {
                            return Err(at_line(
                                line,
                                format!("`{word}`: a name is in double quotes"),
                            ));
                        }
                    };
                    if self.palette.len() >= MAX_PALETTE_COLORS {
                        return Err(at_line(
                            line,
                            format!(
                                "a palette has at most {MAX_PALETTE_COLORS} colours; use `ink`"
                            ),
                        ));
                    }
                    self.palette.push(PaletteEntry { color, name: label });
                }
                self.keys.insert(key, color);
            }
            "ramp" => {
                let mut ramp = Vec::new();
                while let Some(token) = args.next() {
                    let Token::Word(key) = token else {
                        return Err(at_line(line, "a ramp is a list of keys"));
                    };
                    ramp.push(self.known(&key, line)?);
                }
                if ramp.len() < 2 {
                    return Err(at_line(line, "a ramp has at least two colours"));
                }
                if self.ramps.len() >= MAX_RAMPS {
                    return Err(at_line(
                        line,
                        format!("there are more than {MAX_RAMPS} ramps"),
                    ));
                }
                self.ramps.push(ramp);
            }
            "layer" => {
                let mut layer =
                    Layer::image(LayerId(self.layer_count as u32 + 1), args.text("a name")?);
                let mut style = ImageLayer::default();
                while let Some(token) = args.next() {
                    match token {
                        Token::Word(word) if word == "opacity" => {
                            style.opacity = args.number("opacity from 0 to 255")?;
                        }
                        Token::Word(word) if word == "blend" => {
                            let mode = args.word("a blend mode")?;
                            style.blend = BlendMode::from_id(&mode).ok_or_else(|| {
                                at_line(line, format!("`{mode}` is not a blend mode"))
                            })?;
                        }
                        Token::Word(word) if word == "hidden" => layer.visible = false,
                        Token::Word(word) if word == "locked" => style.locked = true,
                        Token::Word(word) if word == "alphalock" => style.alpha_lock = true,
                        Token::Word(word) => {
                            return Err(at_line(line, format!("`{word}` is not a layer option")));
                        }
                        Token::Text(text) => {
                            return Err(at_line(line, format!("\"{text}\" is not a layer option")));
                        }
                    }
                }
                layer.kind = LayerKind::Image(style);
                self.add_layer(layer, line)?;
            }
            "group" => {
                let id = LayerId(self.layer_count as u32 + 1);
                let mut group = Layer::group(id, args.text("a name")?, Vec::new());
                let mut collapsed = false;
                while let Some(token) = args.next() {
                    match token {
                        Token::Word(word) if word == "hidden" => group.visible = false,
                        Token::Word(word) if word == "collapsed" => collapsed = true,
                        _ => {
                            return Err(at_line(
                                line,
                                "a group takes only `hidden` and `collapsed`",
                            ));
                        }
                    }
                }
                group.kind = LayerKind::Group(GroupLayer {
                    children: Vec::new(),
                    collapsed,
                });
                self.add_layer(group, line)?;
            }
            "end" => {
                args.done()?;
                self.close_group(line)?;
            }
            "frame" => {
                if !self.open.is_empty() {
                    return Err(at_line(
                        line,
                        "a group is not ended before the frames start",
                    ));
                }
                if self.keys.is_empty() {
                    // A file without colours of its own has CMG's.
                    self.use_cmg();
                }
                let duration: u32 = args.number("duration in milliseconds")?;
                if self.frames.len() >= MAX_FRAMES {
                    return Err(at_line(
                        line,
                        format!("there are more than {MAX_FRAMES} frames"),
                    ));
                }
                self.frames.push(Frame {
                    duration_ms: duration.clamp(1, MAX_FRAME_MS),
                });
            }
            "cel" => self.cel(&mut args, rows)?,
            "tag" => {
                let name = args.text("a name")?;
                let (from, to): (usize, usize) =
                    (args.number("first frame")?, args.number("last frame")?);
                let mut tag = Tag {
                    name,
                    from: from.saturating_sub(1),
                    to: to.saturating_sub(1),
                    direction: Direction::Forward,
                    color: Rgba8::rgb(0, 0, 0),
                };
                if from == 0 || to < from {
                    return Err(at_line(
                        line,
                        "a tag runs from a frame to the same or a later one, counted from 1",
                    ));
                }
                while let Some(token) = args.next() {
                    match token {
                        Token::Word(word) if word.starts_with('#') => {
                            tag.color = parse_color(&word, line)?
                        }
                        Token::Word(word) => {
                            tag.direction = Direction::from_id(&word).ok_or_else(|| {
                                at_line(line, format!("`{word}` is not a direction"))
                            })?;
                        }
                        Token::Text(_) => return Err(at_line(line, "a tag has one name")),
                    }
                }
                if self.tags.len() >= MAX_TAGS {
                    return Err(at_line(
                        line,
                        format!("there are more than {MAX_TAGS} tags"),
                    ));
                }
                self.tags.push(tag);
            }
            "slice" => {
                let name = args.text("a name")?;
                let rect = self.rect(&mut args)?;
                let mut slice = Slice {
                    name,
                    rect,
                    center: None,
                    pivot: None,
                    color: Rgba8::rgb(0, 0, 255),
                };
                while let Some(token) = args.next() {
                    match token {
                        Token::Word(word) if word == "center" => {
                            slice.center = Some(self.rect(&mut args)?)
                        }
                        Token::Word(word) if word == "pivot" => {
                            slice.pivot = Some(Point::new(args.number("x")?, args.number("y")?));
                        }
                        Token::Word(word) if word.starts_with('#') => {
                            slice.color = parse_color(&word, line)?
                        }
                        _ => {
                            return Err(at_line(
                                line,
                                "a slice takes `center`, `pivot` and a colour",
                            ));
                        }
                    }
                }
                if slice.name.is_empty() || slice.rect.is_empty() {
                    return Err(at_line(line, "a slice needs a name and a size"));
                }
                if self.slices.len() >= MAX_SLICES {
                    return Err(at_line(
                        line,
                        format!("there are more than {MAX_SLICES} slices"),
                    ));
                }
                self.slices.push(slice);
            }
            other => return Err(at_line(line, format!("`{other}` is not a directive"))),
        }
        args.done()
    }

    fn rect(&self, args: &mut Args) -> Result<Rect, IoError> {
        let (x, y): (i32, i32) = (args.number("x")?, args.number("y")?);
        let (w, h): (u32, u32) = (args.number("width")?, args.number("height")?);
        if w > MAX_SPRITE_SIZE || h > MAX_SPRITE_SIZE {
            return Err(at_line(args.line, "that is larger than a sprite can be"));
        }
        Ok(Rect::new(x, y, w, h))
    }

    fn cel(&mut self, args: &mut Args, rows: &mut Lines<'_>) -> Result<(), IoError> {
        let line = args.line;
        let Some((width, height)) = self.size else {
            return Err(at_line(line, "the size comes before any cel"));
        };
        if self.frames.is_empty() {
            return Err(at_line(line, "a cel belongs to a frame: put `frame` first"));
        }
        let frame = self.frames.len() - 1;
        let name = args.text("the name of a layer")?;
        let &(layer, is_image) = self
            .names
            .get(&name)
            .ok_or_else(|| at_line(line, format!("there is no layer \"{name}\"")))?;
        if !is_image {
            return Err(at_line(
                line,
                format!("\"{name}\" is a group, which has no cels"),
            ));
        }
        if self.sources.contains_key(&(layer, frame)) {
            return Err(at_line(
                line,
                format!("\"{name}\" has two cels in this frame"),
            ));
        }

        let mut origin = Point::new(0, 0);
        let (mut w, mut h) = (width, height);
        while let Some(token) = args.next() {
            match token {
                Token::Word(word) if word == "at" => {
                    origin = Point::new(args.number("x")?, args.number("y")?);
                }
                Token::Word(word) if word == "size" => {
                    (w, h) = (args.number("width")?, args.number("height")?);
                    let valid = 1..=MAX_SPRITE_SIZE;
                    if !valid.contains(&w) || !valid.contains(&h) {
                        return Err(at_line(
                            line,
                            format!("a cel is 1 to {MAX_SPRITE_SIZE} pixels on a side"),
                        ));
                    }
                }
                Token::Word(word) if word == "same" => {
                    let number: usize = args.number("frame")?;
                    if number == 0 || number > frame {
                        return Err(at_line(
                            line,
                            "a cel can only be the same as one in an earlier frame",
                        ));
                    }
                    let source =
                        self.sources
                            .get(&(layer, number - 1))
                            .copied()
                            .ok_or_else(|| {
                                at_line(line, format!("\"{name}\" has no cel in frame {number}"))
                            })?;
                    args.done()?;
                    self.sources.insert((layer, frame), source);
                    return Ok(());
                }
                _ => return Err(at_line(line, "a cel takes `at`, `size` or `same`")),
            }
        }
        args.done()?;

        self.decoded = self.decoded.saturating_add(w as usize * h as usize * 4);
        if self.decoded > MAX_DECODED_BYTES {
            return Err(IoError::Unsupported(
                "the cels in the file take more memory than ACMS can give them".to_owned(),
            ));
        }
        let mut image = Image::new(w, h);
        for y in 0..h {
            let Some((number, row)) = rows.next() else {
                return Err(at_line(
                    line,
                    format!("the cel needs {h} rows; the file ends first"),
                ));
            };
            let row = std::str::from_utf8(row)
                .map_err(|_| at_line(number, "the row is not UTF-8 text"))?;
            // One character, one pixel.
            for (x, key) in row.chars().enumerate() {
                if x >= w as usize {
                    return Err(at_line(
                        number,
                        format!("the row is longer than the cel's {w} pixels"),
                    ));
                }
                if key == ' ' {
                    continue;
                }
                let color = self.keys.get(&key).copied().ok_or_else(|| {
                    at_line(
                        number,
                        format!("there is no colour `{}`", key.escape_debug()),
                    )
                })?;
                image.set(x as i32, y as i32, color);
            }
        }
        self.sources.insert((layer, frame), frame);
        self.cels.push(CelSource {
            layer,
            frame,
            origin,
            image,
        });
        Ok(())
    }

    fn finish(self) -> Result<Imported, IoError> {
        if let Some(open) = self.open.last() {
            return Err(IoError::Invalid(format!(
                "the group \"{}\" is not ended",
                open.layer.name
            )));
        }
        let (width, height) = self
            .size
            .ok_or_else(|| IoError::Invalid("the file has no `size`".to_owned()))?;
        if self.layers.is_empty() {
            return Err(IoError::Invalid("the file has no layers".to_owned()));
        }
        if self.frames.is_empty() {
            return Err(IoError::Invalid("the file has no frames".to_owned()));
        }
        for tag in &self.tags {
            if tag.to >= self.frames.len() {
                return Err(IoError::Invalid(format!(
                    "the tag \"{}\" names frames that are not there",
                    tag.name
                )));
            }
        }
        let mut groups: HashMap<(LayerId, usize), Vec<usize>> = HashMap::new();
        for (&(layer, frame), &source) in &self.sources {
            if frame != source {
                groups
                    .entry((layer, source))
                    .or_insert_with(|| vec![source])
                    .push(frame);
            }
        }
        let mut links: Vec<(LayerId, Vec<usize>)> = groups
            .into_iter()
            .map(|((layer, _), mut frames)| {
                frames.sort_unstable();
                (layer, frames)
            })
            .collect();
        links.sort();

        let palette = Palette::new(self.palette).with_ramps(self.ramps);
        let sprite =
            Sprite::from_parts(width, height, palette, self.layers, self.frames, self.cels)?
                .with_symmetry(self.symmetry)
                .with_links(links)
                .with_tags(self.tags)
                .with_slices(self.slices);
        Ok(Imported {
            sprite,
            notes: self.notes,
        })
    }
}

/// Reads an ACMG file.
pub fn import_acmg(bytes: &[u8]) -> Result<Imported, IoError> {
    // The newline after the last line ends it; it does not start another.
    let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    let mut lines = Lines::new(bytes);
    let first = lines.next().map(|(_, line)| line).unwrap_or_default();
    let first = std::str::from_utf8(first).unwrap_or_default().trim();
    let version = first.strip_prefix("ACMG ").ok_or_else(|| {
        IoError::Invalid("not an ACMG file: it does not start with `ACMG 1`".to_owned())
    })?;
    match version.trim().parse::<u32>() {
        Ok(VERSION) => {}
        Ok(found) if found > VERSION => {
            return Err(IoError::TooNew {
                found: u64::from(found),
                supported: VERSION,
            });
        }
        _ => {
            return Err(IoError::Invalid(format!(
                "`{version}` is not an ACMG version"
            )));
        }
    }

    let mut reader = Reader::new();
    while let Some((number, line)) = lines.next() {
        let text = std::str::from_utf8(line)
            .map_err(|_| at_line(number, "the line is not UTF-8 text"))?
            .trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        reader.directive(number, text, &mut lines)?;
    }
    reader.finish()
}

/// [`import_acmg`] from a file.
pub fn import_acmg_from_path(path: &Path) -> Result<Imported, IoError> {
    import_acmg(&crate::read_file(path)?)
}

// Writing -----------------------------------------------------------------------------------

/// What became of a sprite on its way into an ACMG file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AcmgExport {
    /// Whether some colours are written as characters that take two places in a text
    /// editor (there were too many colours for the narrow ones).
    pub wide: bool,
    /// What ACMG cannot hold and was left out or changed, one sentence each.
    pub notes: Vec<String>,
}

fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Writes a whole sprite as ACMG text.
pub fn export_acmg(sprite: &Sprite) -> Result<(String, AcmgExport), IoError> {
    let mut report = AcmgExport::default();
    let walk = sprite.walk();

    // Names must be different: cels refer to layers by name.
    let mut names: HashMap<LayerId, String> = HashMap::new();
    let mut taken: HashMap<String, usize> = HashMap::new();
    let mut renamed = 0;
    for entry in &walk {
        let base = entry.layer.name.clone();
        let mut name = base.clone();
        let mut number = 1;
        while taken.contains_key(&name) {
            number += 1;
            name = format!("{base} {number}");
        }
        if name != base {
            renamed += 1;
        }
        taken.insert(name.clone(), 1);
        names.insert(entry.layer.id, name);
    }
    if renamed > 0 {
        report.notes.push(format!(
            "{renamed} layers had the name of another and were given a number after it."
        ));
    }

    // The cels written, bottom layer first, frame by frame.
    let written = |layer: &Layer| !layer.is_reference() && layer.as_image().is_some();
    let mut cels: Vec<(usize, LayerId, &acms_core::sprite::Cel)> = Vec::new();
    for frame in 0..sprite.frames().len() {
        for entry in &walk {
            if written(entry.layer)
                && let Some(cel) = sprite.cel(entry.layer.id, frame)
            {
                cels.push((frame, entry.layer.id, cel));
            }
        }
    }

    // Colours: the palette first, in order, then what the pixels use besides.
    let palette_colors: Vec<Rgba8> = sprite.palette().colors().map(Rgba8::normalized).collect();
    let mut inks: Vec<Rgba8> = Vec::new();
    let mut seen: std::collections::HashSet<Rgba8> = palette_colors.iter().copied().collect();
    for (_, _, cel) in &cels {
        for &pixel in cel.image().pixels() {
            let pixel = pixel.normalized();
            if pixel.a != 0 && seen.insert(pixel) {
                inks.push(pixel);
            }
        }
    }
    let cmg_palette = cmg::palette();
    let is_cmg = sprite
        .palette()
        .entries()
        .iter()
        .all(|entry| entry.name.is_none())
        && palette_colors == cmg_palette.colors().collect::<Vec<_>>()
        && inks.is_empty();

    let mut keys: HashMap<Rgba8, char> = HashMap::new();
    let mut header = String::new();
    let _ = writeln!(header, "ACMG {VERSION}");
    let _ = writeln!(
        header,
        "# Written by ACMS mk3 {}",
        env!("CARGO_PKG_VERSION")
    );
    let _ = writeln!(header, "size {} {}", sprite.width(), sprite.height());
    if is_cmg {
        header.push_str("palette cmg\n");
        for (character, color) in cmg::PALETTE {
            keys.insert(color, char::from(character));
        }
    } else {
        let mut distinct: Vec<Rgba8> = Vec::new();
        let mut counted = std::collections::HashSet::new();
        for &color in palette_colors.iter().chain(&inks) {
            if color.a != 0 && counted.insert(color) {
                distinct.push(color);
            }
        }
        let mut characters = key_characters();
        for color in &distinct {
            let key = characters.next().ok_or_else(|| {
                IoError::Unsupported(format!(
                    "the sprite has {} colours; ACMG holds at most {}: reduce the colours first",
                    distinct.len(),
                    max_colors()
                ))
            })?;
            report.wide |= key as u32 >= FIRST_WIDE;
            keys.insert(*color, key);
        }
        if report.wide {
            report.notes.push(
                "The sprite has so many colours that some are written as characters that take \
                 two places in a text editor, so rows with them look stretched there."
                    .to_owned(),
            );
        }
        let key_text = |color: &Rgba8| keys[color].to_string();
        // A palette entry that is fully transparent has no key: there is nothing to draw with.
        let mut skipped = 0;
        for entry in sprite.palette().entries() {
            let color = entry.color.normalized();
            if color.a == 0 {
                skipped += 1;
                continue;
            }
            let _ = write!(header, "color {} {}", key_text(&color), color.to_hex());
            if let Some(name) = &entry.name {
                let _ = write!(header, " {}", quoted(name));
            }
            header.push('\n');
        }
        if skipped > 0 {
            report.notes.push(format!(
                "{skipped} fully transparent palette colours were left out: a space is transparent."
            ));
        }
        for color in &inks {
            let _ = writeln!(header, "ink {} {}", key_text(color), color.to_hex());
        }
    }
    for ramp in sprite.palette().ramps() {
        let ramp_keys: Vec<String> = ramp
            .iter()
            .filter_map(|color| keys.get(&color.normalized()))
            .map(char::to_string)
            .collect();
        if ramp_keys.len() >= 2 {
            let _ = writeln!(header, "ramp {}", ramp_keys.join(" "));
        }
    }
    match sprite.symmetry() {
        Symmetry::Off => {}
        Symmetry::Radial(count) => {
            let _ = writeln!(header, "symmetry radial {count}");
        }
        other => {
            let _ = writeln!(header, "symmetry {}", other.id());
        }
    }

    // The layer tree, bottom to top, groups indented.
    let mut left_out = 0;
    let mut tilemaps = 0;
    let mut depth_open: Vec<usize> = Vec::new();
    for entry in &walk {
        while depth_open.last().is_some_and(|&depth| depth >= entry.depth) {
            depth_open.pop();
            let _ = writeln!(header, "{}end", "  ".repeat(depth_open.len()));
        }
        let indent = "  ".repeat(entry.depth);
        let layer = entry.layer;
        let name = quoted(&names[&layer.id]);
        match &layer.kind {
            LayerKind::Group(group) => {
                let _ = write!(header, "{indent}group {name}");
                if !layer.visible {
                    header.push_str(" hidden");
                }
                if group.collapsed {
                    header.push_str(" collapsed");
                }
                header.push('\n');
                depth_open.push(entry.depth);
            }
            LayerKind::Reference(_) => left_out += 1,
            _ => {
                if layer.is_tilemap() {
                    tilemaps += 1;
                }
                let Some(style) = layer.as_image() else {
                    continue;
                };
                let _ = write!(header, "{indent}layer {name}");
                if style.opacity != 255 {
                    let _ = write!(header, " opacity {}", style.opacity);
                }
                if style.blend != BlendMode::Normal {
                    let _ = write!(header, " blend {}", style.blend.id());
                }
                if !layer.visible {
                    header.push_str(" hidden");
                }
                if style.locked {
                    header.push_str(" locked");
                }
                if style.alpha_lock {
                    header.push_str(" alphalock");
                }
                header.push('\n');
            }
        }
    }
    while depth_open.pop().is_some() {
        let _ = writeln!(header, "{}end", "  ".repeat(depth_open.len()));
    }
    if left_out > 0 {
        report.notes.push(format!(
            "{left_out} reference layers were left out: ACMG holds only what is drawn."
        ));
    }
    if tilemaps > 0 {
        report.notes.push(format!(
            "{tilemaps} tilemap layers became ordinary layers, with the pictures their tiles make."
        ));
    }

    for tag in sprite.tags() {
        let _ = writeln!(
            header,
            "tag {} {} {} {} {}",
            quoted(&tag.name),
            tag.from + 1,
            tag.to + 1,
            tag.direction.id(),
            tag.color.to_hex()
        );
    }
    for slice in sprite.slices() {
        let r = slice.rect;
        let _ = write!(
            header,
            "slice {} {} {} {} {}",
            quoted(&slice.name),
            r.x,
            r.y,
            r.w,
            r.h
        );
        if let Some(c) = slice.center {
            let _ = write!(header, " center {} {} {} {}", c.x, c.y, c.w, c.h);
        }
        if let Some(p) = slice.pivot {
            let _ = write!(header, " pivot {} {}", p.x, p.y);
        }
        let _ = writeln!(header, " {}", slice.color.to_hex());
    }

    // The frames and their cels.
    let mut text = header;
    let mut cels = cels.into_iter().peekable();
    for (index, frame) in sprite.frames().iter().enumerate() {
        let _ = writeln!(text, "frame {}", frame.duration_ms);
        while let Some((_, layer, cel)) = cels.next_if(|(at, _, _)| *at == index) {
            let name = quoted(&names[&layer]);
            let first = sprite.linked_frames(layer, index).first().copied();
            if let Some(first) = first.filter(|first| *first < index) {
                let _ = writeln!(text, "cel {name} same {}", first + 1);
                continue;
            }
            let image = cel.image();
            let origin = cel.origin();
            let _ = writeln!(
                text,
                "cel {name} at {} {} size {} {}",
                origin.x,
                origin.y,
                image.width(),
                image.height()
            );
            let mut row = String::with_capacity(image.width() as usize);
            for y in 0..image.height() as i32 {
                row.clear();
                for x in 0..image.width() as i32 {
                    let pixel = image.get(x, y).normalized();
                    match keys.get(&pixel) {
                        Some(key) if pixel.a != 0 => row.push(*key),
                        _ => row.push(' '),
                    }
                }
                // Trailing transparent pixels are left off: a short row is transparent there.
                text.push_str(row.trim_end_matches(' '));
                text.push('\n');
            }
        }
    }
    Ok((text, report))
}

/// [`export_acmg`] into a file.
pub fn export_acmg_to_path(sprite: &Sprite, path: &Path) -> Result<AcmgExport, IoError> {
    let (text, report) = export_acmg(sprite)?;
    crate::write_atomically(path, |file| {
        use std::io::Write;
        file.write_all(text.as_bytes())?;
        Ok(())
    })?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use acms_core::compositor;
    use acms_core::document::Document;
    use acms_core::sprite::Slot;

    use super::*;
    use crate::test_util::{TempPath, animated_sprite, drawn_sprite, layered_sprite, tiled_sprite};

    fn round_trip(sprite: &Sprite) -> (Sprite, AcmgExport, String) {
        let (text, report) = export_acmg(sprite).unwrap();
        let read = import_acmg(text.as_bytes()).unwrap_or_else(|err| panic!("{err}\n{text}"));
        (read.sprite, report, text)
    }

    /// The same sprite, layer ids aside: ACMG numbers layers in the order it lists them.
    fn assert_same(a: &Sprite, b: &Sprite) {
        assert_eq!((a.width(), a.height()), (b.width(), b.height()));
        assert_eq!(a.palette(), b.palette());
        assert_eq!(a.frames(), b.frames());
        assert_eq!(a.tags(), b.tags());
        assert_eq!(a.slices(), b.slices());
        assert_eq!(a.symmetry(), b.symmetry());
        let (wa, wb) = (a.walk(), b.walk());
        assert_eq!(wa.len(), wb.len());
        for (ea, eb) in wa.iter().zip(&wb) {
            let (la, lb) = (ea.layer, eb.layer);
            assert_eq!(
                (&la.name, la.visible, ea.depth),
                (&lb.name, lb.visible, eb.depth)
            );
            assert_eq!(la.as_image(), lb.as_image(), "{}", la.name);
            for frame in 0..a.frames().len() {
                let cel =
                    |s: &Sprite, id| s.cel(id, frame).map(|c| (c.origin(), c.image().clone()));
                assert_eq!(cel(a, la.id), cel(b, lb.id), "{} in frame {frame}", la.name);
                assert_eq!(a.linked_frames(la.id, frame), b.linked_frames(lb.id, frame));
            }
        }
    }

    #[test]
    fn whole_sprites_come_back_as_they_were() {
        for sprite in [layered_sprite(), animated_sprite(), drawn_sprite()] {
            let (read, report, _) = round_trip(&sprite);
            assert_same(&sprite, &read);
            assert_eq!(report.notes, [] as [&str; 0]);
        }
    }

    #[test]
    fn tilemaps_become_layers_that_look_the_same() {
        let sprite = tiled_sprite();
        let (read, report, _) = round_trip(&sprite);
        assert_eq!(
            compositor::compose(&read, 0),
            compositor::compose(&sprite, 0)
        );
        assert_eq!(read.slices(), sprite.slices());
        assert!(report.notes.iter().any(|note| note.contains("tilemap")));
    }

    #[test]
    fn the_example_in_the_specification_reads() {
        let spec = include_str!("../../../docs/acmg.md");
        let start = spec.find("```text\nACMG 1\n# A two-frame").unwrap() + "```text\n".len();
        let example = &spec[start..start + spec[start..].find("```").unwrap()];
        let sprite = import_acmg(example.as_bytes()).unwrap().sprite;
        assert_eq!((sprite.width(), sprite.height()), (8, 6));
        assert_eq!(sprite.palette().len(), 3);
        assert_eq!(
            sprite.palette().entries()[2].color,
            Rgba8::new(0xF4, 0xF4, 0xF4, 0x80)
        );
        assert_eq!(sprite.palette().ramps().len(), 1);
        assert_eq!(sprite.frames().len(), 2);
        assert_eq!(sprite.tags()[0].direction, Direction::PingPong);
        let walk = sprite.walk();
        let names: Vec<&str> = walk.iter().map(|e| e.layer.name.as_str()).collect();
        assert_eq!(names, ["Face", "Details", "Eyes"]);
        let face = walk[0].layer.id;
        // The face is linked into frame 2; the eyes are only in frame 1.
        assert_eq!(sprite.linked_frames(face, 1), [0, 1]);
        assert!(sprite.cel(walk[2].layer.id, 1).is_none());
        // The face's cel starts at x = 1: its rows are one pixel to the right.
        assert_eq!(sprite.pixel(face, 0, 1, 1), Rgba8::rgb(0x1A, 0x1C, 0x2C));
        assert_eq!(sprite.pixel(face, 0, 2, 0), Rgba8::rgb(0x1A, 0x1C, 0x2C));
        assert_eq!(sprite.pixel(face, 0, 1, 0), Rgba8::TRANSPARENT);
        // It writes back to the same sprite.
        assert_same(&sprite, &round_trip(&sprite).0);
    }

    #[test]
    fn a_cmg_picture_under_a_header_is_the_cmg_picture() {
        let body = "  RR  \n R``R \nRRRRRR\n";
        let cmg = crate::cmg::import_cmg(body.as_bytes()).unwrap().sprite;
        let text =
            format!("ACMG 1\nsize 6 3\nlayer \"Layer 1\"\nframe 100\ncel \"Layer 1\"\n{body}");
        let acmg = import_acmg(text.as_bytes()).unwrap().sprite;
        assert_eq!(compositor::compose(&acmg, 0), compositor::compose(&cmg, 0));
        assert_eq!(acmg.palette(), cmg.palette());
        // And a sprite in CMG's colours is written that way again.
        let (written, report) = export_acmg(&cmg).unwrap();
        assert!(written.contains("palette cmg\n"), "{written}");
        assert!(!report.wide);
    }

    #[test]
    fn any_character_can_be_a_colour() {
        let text = "ACMG 1\nsize 4 1\ncolor █ #000000\ncolor ░ #808080\nink 龍 #FF0000\n\
                    ink 😀 #FFFF00\nlayer \"A\"\nframe 100\ncel \"A\"\n█░龍😀\n";
        let sprite = import_acmg(text.as_bytes()).unwrap().sprite;
        let colors: Vec<Rgba8> = (0..4).map(|x| sprite.pixel(LayerId(1), 0, x, 0)).collect();
        assert_eq!(
            colors,
            [
                Rgba8::rgb(0, 0, 0),
                Rgba8::rgb(128, 128, 128),
                Rgba8::rgb(255, 0, 0),
                Rgba8::rgb(255, 255, 0)
            ]
        );
        // What would not show as one character in its place cannot be a colour.
        for bad in ["\u{0301}", "\u{200B}", "\u{05D0}", "\t", "ab", "\""] {
            let text = format!("ACMG 1\nsize 1 1\nink {bad} #FF0000\n");
            assert!(import_acmg(text.as_bytes()).is_err(), "{bad:?}");
        }
        assert!(max_colors() > 200_000);
    }

    #[test]
    fn many_colours_are_still_one_character_a_pixel() {
        let mut document = Document::new(Sprite::new(200, 1).unwrap());
        let mut row = Image::new(200, 1);
        for x in 0..200 {
            row.set(x, 0, Rgba8::new(x as u8, 255 - x as u8, 7, 200));
        }
        document
            .transact("Row", |tx| {
                tx.set_pixels(LayerId(1), 0, Rect::new(0, 0, 200, 1), &row)
            })
            .unwrap();
        let (read, report, text) = round_trip(document.sprite());
        assert!(!report.wide);
        // 200 pixels, 200 characters.
        let last = text.lines().last().unwrap();
        assert_eq!(last.chars().count(), 200);
        assert_same(document.sprite(), &read);

        // Past the narrow characters, the wide ones are used, and the export says so.
        let mut document = Document::new(Sprite::new(1024, 1).unwrap());
        let mut row = Image::new(1024, 1);
        for x in 0..1024 {
            row.set(x, 0, Rgba8::rgb((x % 256) as u8, (x / 256) as u8, 1));
        }
        document
            .transact("Row", |tx| {
                tx.set_pixels(LayerId(1), 0, Rect::new(0, 0, 1024, 1), &row)
            })
            .unwrap();
        let (read, report, _) = round_trip(document.sprite());
        assert!(report.wide);
        assert_same(document.sprite(), &read);
    }

    #[test]
    fn mistakes_are_named_with_their_line() {
        let head = "ACMG 1\nsize 4 2\ncolor R #FF0000\nlayer \"A\"\nframe 100\n";
        let cases = [
            ("", "not an ACMG file"),
            ("ACMG 1\nsize 0 4\n", "line 2"),
            (&format!("{head}cel \"A\"\nRR\n"), "file ends first"),
            (
                &format!("{head}cel \"A\"\nRRRRR\nR\n"),
                "longer than the cel",
            ),
            (
                &format!("{head}cel \"A\"\nRX\n\n"),
                "line 7: there is no colour `X`",
            ),
            (&format!("{head}cel \"B\"\n"), "there is no layer \"B\""),
            (&format!("{head}cel \"A\" same 1\n"), "earlier frame"),
            (
                &format!("{head}tag \"T\" 1 5\n"),
                "frames that are not there",
            ),
            ("ACMG 1\nsize 4 4\ngroup \"G\"\nframe 1\n", "not ended"),
            (
                "ACMG 1\nsize 4 4\ncolor R #FF0000\ncolor R #00FF00\n",
                "used twice",
            ),
            ("ACMG 1\nsize 4 4\nlayer \"A\nframe 1\n", "not closed"),
            ("ACMG 1\nwhat 4\n", "`what` is not a directive"),
        ];
        for (text, expected) in cases {
            match import_acmg(text.as_bytes()) {
                Err(err) => assert!(err.to_string().contains(expected), "{text:?}: {err}"),
                Ok(_) => panic!("{text:?} was read"),
            }
        }
        assert!(matches!(
            import_acmg(b"ACMG 9\n"),
            Err(IoError::TooNew {
                found: 9,
                supported: 1
            })
        ));
    }

    #[test]
    fn files_cannot_go_past_the_limits() {
        // Groups inside groups, deeper than a sprite may have them, are refused as they come.
        let mut deep = String::from("ACMG 1\nsize 1 1\n");
        for index in 0..10_000 {
            deep.push_str(&format!("group \"g{index}\"\n"));
        }
        assert!(
            import_acmg(deep.as_bytes())
                .unwrap_err()
                .to_string()
                .contains("deep")
        );
        // Cels claiming far more pixels than they have rows are refused when the rows run out,
        // and together they may not take more than the budget.
        let mut big = String::from("ACMG 1\nsize 4096 4096\nlayer \"A\"\n");
        for _ in 0..100 {
            big.push_str("frame 1\ncel \"A\" size 4096 4096\n");
        }
        assert!(import_acmg(big.as_bytes()).is_err());
        let mut many = String::from("ACMG 1\nsize 1 1\nlayer \"A\"\n");
        for _ in 0..=MAX_FRAMES {
            many.push_str("frame 1\n");
        }
        assert!(
            import_acmg(many.as_bytes())
                .unwrap_err()
                .to_string()
                .contains("frames")
        );
    }

    #[test]
    fn garbage_is_an_error_not_a_crash() {
        let samples: [&[u8]; 6] = [
            b"ACMG 1\n\xff\xfe\n",
            b"ACMG 1\nsize 2 2\nlayer \"A\"\nframe 1\ncel \"A\" at 99999999999 0\n",
            b"ACMG 1\nsize 2 2\ncell 2\n",
            b"ACMG 1\nsize 2 2\nslice \"s\" 0 0 0 0\n",
            b"ACMG 1\nsize 2 2\nsymmetry radial\n",
            b"ACMG\n",
        ];
        for sample in samples {
            assert!(
                import_acmg(sample).is_err(),
                "{:?}",
                String::from_utf8_lossy(sample)
            );
        }
    }

    #[test]
    fn names_with_quotes_and_twins_survive() {
        let mut document = Document::new(Sprite::new(2, 2).unwrap());
        document
            .transact("Layers", |tx| {
                tx.update_layer(LayerId(1), |props| {
                    props.name = "say \"hi\" \\ there".to_owned()
                })?;
                let twin = tx.add_layer(Slot::new(None, 1), "say \"hi\" \\ there", false)?;
                tx.set_pixels(
                    twin,
                    0,
                    Rect::new(0, 0, 1, 1),
                    &Image::from_pixels(1, 1, vec![Rgba8::WHITE]).unwrap(),
                )
            })
            .unwrap();
        let (read, report, _) = round_trip(document.sprite());
        let names: Vec<String> = read.walk().iter().map(|e| e.layer.name.clone()).collect();
        assert_eq!(names, ["say \"hi\" \\ there", "say \"hi\" \\ there 2"]);
        assert!(
            report
                .notes
                .iter()
                .any(|note| note.contains("name of another"))
        );
    }

    #[test]
    fn writing_to_a_file_and_reading_it_back() {
        let target = TempPath::new("sprite.acmg");
        let sprite = animated_sprite();
        export_acmg_to_path(&sprite, target.path()).unwrap();
        assert!(is_acmg_path(target.path()));
        assert_same(
            &sprite,
            &import_acmg_from_path(target.path()).unwrap().sprite,
        );
    }
}

#[cfg(test)]
mod sample_tests {
    use super::*;

    #[test]
    fn the_sample_in_the_repository_opens() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/samples/acmg/heart.acmg");
        let sprite = import_acmg_from_path(&path).unwrap().sprite;
        assert_eq!((sprite.width(), sprite.height()), (9, 8));
        assert_eq!(sprite.frames().len(), 2);
        assert_eq!(sprite.palette().len(), 4);
        assert_eq!(sprite.tags()[0].name, "Beat");
        // The outline at the top of the first frame, a block character in the file.
        let heart = sprite.walk()[0].layer.id;
        assert_eq!(sprite.pixel(heart, 0, 1, 0), Rgba8::rgb(0x1A, 0x1C, 0x2C));
    }
}
