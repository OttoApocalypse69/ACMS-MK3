//! The document model (see `PLAN.md`, section 4.1).
//!
//! A [`Sprite`] can be read freely, but it can only be changed through a transaction on the
//! [`Document`](crate::document::Document) that owns it: the mutating methods here are private
//! to this crate.

use std::collections::HashMap;
use std::sync::Arc;

use thiserror::Error;

use crate::color::Rgba8;
use crate::geom::{Point, Rect};
use crate::image::Image;
use crate::selection::Mask;
use crate::tiles::{MAX_TILES, Slice, TileGrid, Tileset, TilesetId};

/// Largest width or height of a sprite. The canvas is shown as a single texture, and this is
/// a size every GPU the app targets can hold.
pub const MAX_SPRITE_SIZE: u32 = 16_384;

/// How long a new frame is shown.
pub const DEFAULT_FRAME_MS: u32 = 100;

/// Most groups a layer can be inside of, one in another.
pub const MAX_GROUP_DEPTH: usize = 64;

/// Most layers (groups included), frames, tags, slices and tilesets a sprite can have. Files
/// are refused beyond these, and edits that would go past them too.
pub const MAX_LAYERS: usize = 16_384;
pub const MAX_FRAMES: usize = 100_000;
pub const MAX_TAGS: usize = 16_384;
pub const MAX_SLICES: usize = 16_384;
pub const MAX_TILESETS: usize = 1024;

/// Largest layer id a sprite read from a file may use. Ids above it are kept free, so that
/// new layers always get one.
pub const MAX_LAYER_ID: u32 = 1 << 30;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SpriteError {
    #[error("a sprite must be between 1 and {MAX_SPRITE_SIZE} pixels on each side, not {0}×{1}")]
    InvalidSize(u32, u32),
    #[error("a sprite needs at least one layer")]
    NoLayers,
    #[error("a sprite needs at least one frame")]
    NoFrames,
    #[error("layer id {0} is used twice")]
    DuplicateLayer(u32),
    #[error("there is no layer with id {0}")]
    UnknownLayer(u32),
    #[error("there is no frame {0}")]
    UnknownFrame(usize),
    #[error("layer {0} is not an image layer and has no pixels to edit")]
    NotAnImageLayer(u32),
    #[error("layer {0} is not a reference layer")]
    NotAReference(u32),
    #[error("the image has nothing in it")]
    EmptyImage,
    #[error("that is larger than a brush can be")]
    TooLargeForBrush,
    #[error("the palette has no colours")]
    EmptyPalette,
    #[error("layer {0} is not a tilemap layer")]
    NotATilemap(u32),
    #[error("there is no tileset {0}")]
    UnknownTileset(u32),
    #[error("tilemaps are in stamp mode: switch to auto mode to draw on tiles")]
    StampMode,
    #[error("the canvas cannot change size while the sprite has tilemap layers")]
    HasTilemaps,
    #[error("the cels of a tilemap layer cannot be moved, copied or linked")]
    TilemapCel,
    #[error("there is no slice {0}")]
    UnknownSlice(usize),
    #[error("a slice needs a name and a size")]
    InvalidSlice,
    #[error("the last frame cannot be deleted")]
    LastFrame,
    #[error("there is no tag {0}")]
    UnknownTag(usize),
    #[error("a tag must run from a frame to the same or a later frame that exists")]
    InvalidTag,
    #[error("layer {0} is not a group")]
    NotAGroup(u32),
    #[error("the layer is locked")]
    LayerLocked(u32),
    #[error("the layer is hidden")]
    LayerHidden(u32),
    #[error("the last layer cannot be deleted")]
    LastLayer,
    #[error("there is no position {index} among those layers")]
    InvalidSlot { index: usize },
    #[error("a group cannot be moved into itself")]
    IntoItself,
    #[error("groups can be inside one another at most {MAX_GROUP_DEPTH} deep")]
    TooDeep,
    #[error("layer id {0} is not allowed")]
    InvalidLayerId(u32),
    #[error("a sprite can have at most {limit} {what}")]
    TooMany { what: &'static str, limit: usize },
    #[error(
        "that would take more memory than one change may use; try it on fewer frames or a smaller sprite"
    )]
    TooLarge,
    #[error("there is no image layer directly below to merge into")]
    NothingBelow,
    #[error("pixel data is {got_w}×{got_h} but the area to fill is {want_w}×{want_h}")]
    SizeMismatch {
        want_w: u32,
        want_h: u32,
        got_w: u32,
        got_h: u32,
    },
}

/// Identifies a layer for as long as the sprite exists, however layers are reordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerId(pub u32);

/// How a layer's pixels combine with what is below them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Add,
}

impl BlendMode {
    pub const ALL: [Self; 5] = [
        Self::Normal,
        Self::Multiply,
        Self::Screen,
        Self::Overlay,
        Self::Add,
    ];

    /// Stable lower-case name, used in files and command arguments.
    pub fn id(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Multiply => "multiply",
            Self::Screen => "screen",
            Self::Overlay => "overlay",
            Self::Add => "add",
        }
    }

    /// Name shown in the UI.
    pub fn name(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Multiply => "Multiply",
            Self::Screen => "Screen",
            Self::Overlay => "Overlay",
            Self::Add => "Add",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.id() == id)
    }
}

/// What only image layers have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageLayer {
    /// 0 is invisible, 255 fully opaque.
    pub opacity: u8,
    pub blend: BlendMode,
    /// A locked layer cannot be drawn on.
    pub locked: bool,
    /// Drawing only recolours pixels that already exist; transparency stays as it is.
    pub alpha_lock: bool,
}

impl Default for ImageLayer {
    fn default() -> Self {
        Self {
            opacity: 255,
            blend: BlendMode::Normal,
            locked: false,
            alpha_lock: false,
        }
    }
}

/// What only groups have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupLayer {
    /// Bottom to top.
    pub children: Vec<Layer>,
    /// Whether the Layers panel hides the children. Not part of undo.
    pub collapsed: bool,
}

/// A picture to draw from. It is shown at the screen's resolution rather than the sprite's,
/// is not part of the flattened sprite and is never exported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReferenceLayer {
    /// 0 is invisible, 255 fully opaque.
    pub opacity: u8,
    pub image: Arc<Image>,
    /// The canvas area the picture is stretched over.
    pub rect: Rect,
}

/// A layer whose cels are grids of tiles from a tileset. It is shown, blended and locked
/// like an image layer, and what it shows can be read as pixels; only writing differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TilemapLayer {
    pub tileset: TilesetId,
    pub image: ImageLayer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayerKind {
    Image(ImageLayer),
    Group(GroupLayer),
    Reference(ReferenceLayer),
    Tilemap(TilemapLayer),
}

/// How strokes are mirrored. The mirror lines and the centre of rotation are in the middle of
/// the canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Symmetry {
    #[default]
    Off,
    /// Left and right mirror each other.
    Horizontal,
    /// Top and bottom mirror each other.
    Vertical,
    Both,
    /// The stroke is repeated this many times around the centre.
    Radial(u8),
}

/// Most copies a radial symmetry can make.
pub const MAX_RADIAL: u8 = 16;

impl Symmetry {
    /// Stable lower-case name, used in files and command arguments. A radial symmetry also
    /// has its count.
    pub fn id(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
            Self::Both => "both",
            Self::Radial(_) => "radial",
        }
    }

    /// Name shown in the UI.
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Horizontal => "Horizontal",
            Self::Vertical => "Vertical",
            Self::Both => "Both",
            Self::Radial(_) => "Radial",
        }
    }

    /// `count` only matters for `"radial"`, where it is clamped to `2..=MAX_RADIAL`.
    pub fn from_id(id: &str, count: u8) -> Option<Self> {
        Some(match id {
            "off" => Self::Off,
            "horizontal" => Self::Horizontal,
            "vertical" => Self::Vertical,
            "both" => Self::Both,
            "radial" => Self::Radial(count.clamp(2, MAX_RADIAL)),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub id: LayerId,
    pub name: String,
    /// A hidden group hides everything inside it.
    pub visible: bool,
    pub kind: LayerKind,
}

impl Layer {
    /// A visible image layer with default properties.
    pub fn image(id: LayerId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            visible: true,
            kind: LayerKind::Image(ImageLayer::default()),
        }
    }

    /// A visible, expanded group holding `children` (bottom to top).
    pub fn group(id: LayerId, name: impl Into<String>, children: Vec<Layer>) -> Self {
        let group = GroupLayer {
            children,
            collapsed: false,
        };
        Self {
            id,
            name: name.into(),
            visible: true,
            kind: LayerKind::Group(group),
        }
    }

    /// A visible reference layer showing `image` over `rect`, half transparent.
    pub fn reference(id: LayerId, name: impl Into<String>, image: Arc<Image>, rect: Rect) -> Self {
        let reference = ReferenceLayer {
            opacity: 128,
            image,
            rect,
        };
        Self {
            id,
            name: name.into(),
            visible: true,
            kind: LayerKind::Reference(reference),
        }
    }

    /// A visible tilemap layer with default properties.
    pub fn tilemap(id: LayerId, name: impl Into<String>, tileset: TilesetId) -> Self {
        let tilemap = TilemapLayer {
            tileset,
            image: ImageLayer::default(),
        };
        Self {
            id,
            name: name.into(),
            visible: true,
            kind: LayerKind::Tilemap(tilemap),
        }
    }

    /// The properties of a layer that has pixels to show: an image layer or a tilemap.
    pub fn as_image(&self) -> Option<&ImageLayer> {
        match &self.kind {
            LayerKind::Image(image) => Some(image),
            LayerKind::Tilemap(tilemap) => Some(&tilemap.image),
            _ => None,
        }
    }

    pub fn as_tilemap(&self) -> Option<&TilemapLayer> {
        match &self.kind {
            LayerKind::Tilemap(tilemap) => Some(tilemap),
            _ => None,
        }
    }

    pub fn is_tilemap(&self) -> bool {
        self.as_tilemap().is_some()
    }

    pub fn as_group(&self) -> Option<&GroupLayer> {
        match &self.kind {
            LayerKind::Group(group) => Some(group),
            _ => None,
        }
    }

    pub fn as_reference(&self) -> Option<&ReferenceLayer> {
        match &self.kind {
            LayerKind::Reference(reference) => Some(reference),
            _ => None,
        }
    }

    pub fn is_reference(&self) -> bool {
        self.as_reference().is_some()
    }

    pub fn is_group(&self) -> bool {
        self.as_group().is_some()
    }

    /// The layers inside a group, bottom to top; empty for an image layer.
    pub fn children(&self) -> &[Layer] {
        self.as_group()
            .map_or(&[][..], |group| group.children.as_slice())
    }

    /// The properties that can change without the layer tree changing shape.
    pub fn props(&self) -> LayerProps {
        LayerProps {
            name: self.name.clone(),
            visible: self.visible,
            image: self.as_image().copied(),
            reference: self.as_reference().map(|reference| ReferenceProps {
                opacity: reference.opacity,
                rect: reference.rect,
            }),
        }
    }

    /// The ids of this layer and everything inside it.
    fn subtree_ids(&self, ids: &mut Vec<LayerId>) {
        ids.push(self.id);
        for child in self.children() {
            child.subtree_ids(ids);
        }
    }
}

/// What can change about a reference layer besides its name and visibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReferenceProps {
    pub opacity: u8,
    pub rect: Rect,
}

/// A snapshot of a layer's changeable properties. `image` is only there for an image layer,
/// `reference` only for a reference layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerProps {
    pub name: String,
    pub visible: bool,
    pub image: Option<ImageLayer>,
    pub reference: Option<ReferenceProps>,
}

/// A position in the layer tree: `index` counts from the bottom among the children of
/// `parent`, or among the top-level layers when `parent` is `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub parent: Option<LayerId>,
    pub index: usize,
}

impl Slot {
    pub const fn new(parent: Option<LayerId>, index: usize) -> Self {
        Self { parent, index }
    }
}

/// One layer met while walking the tree.
#[derive(Clone, Copy, Debug)]
pub struct LayerEntry<'a> {
    pub layer: &'a Layer,
    /// 0 for top-level layers, 1 inside a group, and so on.
    pub depth: usize,
    pub slot: Slot,
    /// Whether the layer is drawn: it and every group around it are visible.
    pub shown: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub duration_ms: u32,
}

/// Longest a frame can be shown, in milliseconds (what a GIF can hold).
pub const MAX_FRAME_MS: u32 = 655_350;

/// How the frames of a tag are played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Forward,
    Reverse,
    /// Forwards, then back again, without showing the end frames twice.
    PingPong,
}

impl Direction {
    pub const ALL: [Self; 3] = [Self::Forward, Self::Reverse, Self::PingPong];

    /// Stable lower-case name, used in files, exports and command arguments.
    pub fn id(self) -> &'static str {
        match self {
            Self::Forward => "forward",
            Self::Reverse => "reverse",
            Self::PingPong => "pingpong",
        }
    }

    /// Name shown in the UI.
    pub fn name(self) -> &'static str {
        match self {
            Self::Forward => "Forward",
            Self::Reverse => "Reverse",
            Self::PingPong => "Ping-pong",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|direction| direction.id() == id)
    }
}

/// A named run of frames: one animation among several in a sprite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    /// The first and the last frame, both part of the tag.
    pub from: usize,
    pub to: usize,
    pub direction: Direction,
    pub color: Rgba8,
}

/// Everything that is laid out along the time axis, and so changes together when frames are
/// added, removed or reordered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrameState {
    pub frames: Vec<Frame>,
    pub cels: HashMap<(LayerId, usize), Cel>,
    pub links: HashMap<(LayerId, usize), u32>,
    pub tags: Vec<Tag>,
    pub tilesets: Vec<Tileset>,
    /// The tiles of each tilemap cel. The cel itself is the picture they make.
    pub grids: HashMap<(LayerId, usize), Arc<TileGrid>>,
}

/// What a tile edit needs to know about the sprite around it.
pub(crate) struct TileContext {
    pub canvas: Rect,
    /// Every tilemap layer and the tileset it uses.
    pub layers: Vec<(LayerId, TilesetId)>,
}

impl TileContext {
    fn tileset_of(&self, layer: LayerId) -> Option<TilesetId> {
        let found = self.layers.iter().find(|(id, _)| *id == layer);
        found.map(|(_, tileset)| *tileset)
    }
}

impl FrameState {
    /// Gives every frame a new position: `place(old)` is where the frame at `old` goes, or
    /// `None` if it is removed. Cels and links move with their frames.
    pub fn remap(&mut self, place: impl Fn(usize) -> Option<usize>) {
        let cels = std::mem::take(&mut self.cels);
        self.cels = cels
            .into_iter()
            .filter_map(|((layer, frame), cel)| Some(((layer, place(frame)?), cel)))
            .collect();
        let links = std::mem::take(&mut self.links);
        self.links = links
            .into_iter()
            .filter_map(|((layer, frame), link)| Some(((layer, place(frame)?), link)))
            .collect();
        let grids = std::mem::take(&mut self.grids);
        self.grids = grids
            .into_iter()
            .filter_map(|((layer, frame), grid)| Some(((layer, place(frame)?), grid)))
            .collect();
        self.drop_single_links();
    }

    /// How many tiles of this set cover the canvas, across and down.
    fn grid_size(canvas: Rect, tileset: &Tileset) -> (u32, u32) {
        (
            canvas.w.div_ceil(tileset.tile_width()),
            canvas.h.div_ceil(tileset.tile_height()),
        )
    }

    /// Redraws the cels of every tilemap layer that uses `tileset` from their grids.
    fn redraw(&mut self, context: &TileContext, tileset: TilesetId) {
        let Some(set) = self.tilesets.iter().find(|set| set.id == tileset) else {
            return;
        };
        // A cel without tiles is no cel.
        self.grids.retain(|_, grid| !grid.is_empty());
        let grids = &self.grids;
        self.cels
            .retain(|key, _| context.tileset_of(key.0) != Some(tileset) || grids.contains_key(key));
        for ((layer, frame), grid) in &self.grids {
            if context.tileset_of(*layer) != Some(tileset) {
                continue;
            }
            let picture = grid.render(set).crop(context.canvas);
            match Cel::cropped(&picture, Point::new(0, 0)) {
                Some(cel) => self.cels.insert((*layer, *frame), cel),
                None => self.cels.remove(&(*layer, *frame)),
            };
        }
    }

    /// Puts tiles into cells of one tilemap cel: `(column, row, tile number)` each.
    pub fn set_tiles(
        &mut self,
        context: &TileContext,
        layer: LayerId,
        frame: usize,
        cells: &[(u32, u32, u32)],
    ) {
        let Some(id) = context.tileset_of(layer) else {
            return;
        };
        let Some(set) = self.tilesets.iter().find(|set| set.id == id) else {
            return;
        };
        let (width, height) = Self::grid_size(context.canvas, set);
        let count = set.len() as u32;
        let grid = self
            .grids
            .entry((layer, frame))
            .or_insert_with(|| Arc::new(TileGrid::new(width, height)));
        let grid = Arc::make_mut(grid);
        for &(x, y, tile) in cells {
            grid.set(x, y, if tile <= count { tile } else { 0 });
        }
        self.redraw(context, id);
    }

    /// Writes pixels onto a tilemap cel by changing its tiles: a cell that holds a tile
    /// changes that tile, and with it every other cell holding it; an empty cell gets a new
    /// tile, or an existing one that looks the same. Afterwards tiles that have become
    /// alike are merged and tiles with nothing left in them are dropped.
    pub fn edit_tile_pixels(
        &mut self,
        context: &TileContext,
        layer: LayerId,
        frame: usize,
        rect: Rect,
        pixels: &Image,
    ) {
        let Some(id) = context.tileset_of(layer) else {
            return;
        };
        let Some(at) = self.tilesets.iter().position(|set| set.id == id) else {
            return;
        };
        // What the tiles looked like before this write: the incoming pixels were worked out
        // against that, however many cells share a tile.
        let before = self.tilesets[at].clone();
        let set = &mut self.tilesets[at];
        let (tw, th) = (set.tile_width() as i32, set.tile_height() as i32);
        let (width, height) = Self::grid_size(context.canvas, set);
        let mut grid = match self.grids.get(&(layer, frame)) {
            Some(grid) if (grid.width(), grid.height()) == (width, height) => (**grid).clone(),
            _ => TileGrid::new(width, height),
        };

        let target = rect.intersect(context.canvas);
        if target.is_empty() {
            return;
        }
        for cy in target.y / th..=(target.bottom() - 1) / th {
            for cx in target.x / tw..=(target.right() - 1) / tw {
                let number = grid.get(cx as u32, cy as u32);
                let cell = Rect::new(cx * tw, cy * th, tw as u32, th as u32).intersect(target);
                // The pixels this write changes in the cell, as places in the tile.
                let mut changes = Vec::new();
                for y in cell.y..cell.bottom() {
                    for x in cell.x..cell.right() {
                        let new = pixels.get(x - rect.x, y - rect.y).normalized();
                        let (lx, ly) = (x - cx * tw, y - cy * th);
                        let old = before
                            .tile(number)
                            .map_or(Rgba8::TRANSPARENT, |t| t.get(lx, ly));
                        if new != old {
                            changes.push((lx, ly, new));
                        }
                    }
                }
                if changes.is_empty() {
                    continue;
                }
                if let Some(tile) = set.tile_mut(number) {
                    for (x, y, color) in changes {
                        tile.set(x, y, color);
                    }
                } else {
                    let mut picture = Image::new(tw as u32, th as u32);
                    for (x, y, color) in changes {
                        picture.set(x, y, color);
                    }
                    // A full set takes no new tiles: the cell stays empty.
                    let tile = match set.find(&picture) {
                        Some(tile) => tile,
                        None if set.len() < MAX_TILES => set.push(picture),
                        None => continue,
                    };
                    grid.set(cx as u32, cy as u32, tile);
                }
            }
        }
        self.grids.insert((layer, frame), Arc::new(grid));

        let renumber = self.tilesets[at].tidy();
        for ((other, _), grid) in &mut self.grids {
            if context.tileset_of(*other) == Some(id) {
                Arc::make_mut(grid).renumber(&renumber);
            }
        }
        self.redraw(context, id);
    }

    /// A link that only one cel is left in is no link.
    pub fn drop_single_links(&mut self) {
        let mut members: HashMap<(LayerId, u32), usize> = HashMap::new();
        for ((layer, _), link) in &self.links {
            *members.entry((*layer, *link)).or_default() += 1;
        }
        self.links
            .retain(|(layer, _), link| members[&(*layer, *link)] > 1);
    }

    /// A link number no cel of this layer uses yet.
    pub fn new_link(&self, layer: LayerId) -> u32 {
        let used = self.links.iter().filter(|((l, _), _)| *l == layer);
        used.map(|(_, link)| *link + 1).max().unwrap_or(1)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteEntry {
    pub color: Rgba8,
    pub name: Option<String>,
}

/// Colours in an order the shade ink steps through, by convention from dark to light.
pub type Ramp = Vec<Rgba8>;

/// An ordered list of colours, and the ramps made from them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Palette {
    entries: Vec<PaletteEntry>,
    ramps: Vec<Ramp>,
}

impl Palette {
    pub fn new(entries: Vec<PaletteEntry>) -> Self {
        Self {
            entries,
            ramps: Vec::new(),
        }
    }

    pub fn from_colors(colors: impl IntoIterator<Item = Rgba8>) -> Self {
        let entries = colors
            .into_iter()
            .map(|color| PaletteEntry { color, name: None })
            .collect();
        Self::new(entries)
    }

    /// The same colours with these ramps. Ramps with fewer than two colours are dropped.
    pub fn with_ramps(mut self, ramps: Vec<Ramp>) -> Self {
        self.ramps = ramps.into_iter().filter(|ramp| ramp.len() >= 2).collect();
        self
    }

    pub fn ramps(&self) -> &[Ramp] {
        &self.ramps
    }

    pub fn colors(&self) -> impl Iterator<Item = Rgba8> + '_ {
        self.entries.iter().map(|entry| entry.color)
    }

    pub fn contains(&self, color: Rgba8) -> bool {
        self.colors().any(|entry| entry == color)
    }

    /// The palette new sprites start with: seven neutrals, then three shades each of eight
    /// hues, then a brown.
    pub fn default_palette() -> Self {
        const COLORS: [u32; 32] = [
            0x000000, 0x1D1F27, 0x3B3F4C, 0x666C7A, 0x9AA1AE, 0xCDD2DA, 0xFFFFFF, //
            0x6E1A2B, 0xC2293A, 0xF0605D, // red
            0x9C4A1A, 0xE8852B, 0xF7B76B, // orange
            0xB58A12, 0xF2CE3B, 0xFAE89A, // yellow
            0x1F6B3A, 0x3FA34D, 0x9BD86B, // green
            0x14596B, 0x2A9D9C, 0x7FD8C4, // teal
            0x1E3A8A, 0x3B6FE0, 0x7FB2F5, // blue
            0x4A2A7A, 0x8A4FD0, 0xC49BF0, // purple
            0x8A2A6B, 0xD9529E, 0xF5A3CC, // pink
            0x4A2E1F, // brown
        ];
        Self::from_colors(
            COLORS
                .into_iter()
                .map(|rgb| Rgba8::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)),
        )
    }

    pub fn entries(&self) -> &[PaletteEntry] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// The pixels of one image layer in one frame.
///
/// A cel only stores the rectangle that has something in it, so a small drawing on a large
/// canvas stays small. A stored cel is never empty, has no fully transparent border, and its
/// fully transparent pixels are all [`Rgba8::TRANSPARENT`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cel {
    origin: Point,
    /// Shared so that linked cels can point at the same pixels.
    image: Arc<Image>,
}

impl Cel {
    /// Makes a cel from an image whose top-left pixel sits at `origin` on the canvas, cropped
    /// to its content. `None` if the image has nothing visible in it.
    pub(crate) fn cropped(image: &Image, origin: Point) -> Option<Self> {
        let content = image.content_bounds();
        if content.is_empty() {
            return None;
        }
        let pixels = image
            .crop(content)
            .pixels()
            .iter()
            .map(|px| px.normalized())
            .collect();
        let image = Image::from_pixels(content.w, content.h, pixels)?;
        Some(Self {
            origin: Point::new(origin.x + content.x, origin.y + content.y),
            image: Arc::new(image),
        })
    }

    /// Where the top-left pixel of [`Cel::image`] sits on the canvas.
    pub fn origin(&self) -> Point {
        self.origin
    }

    pub fn image(&self) -> &Image {
        &self.image
    }

    /// The canvas rectangle this cel covers.
    pub fn rect(&self) -> Rect {
        Rect::new(
            self.origin.x,
            self.origin.y,
            self.image.width(),
            self.image.height(),
        )
    }

    /// The pixel at a canvas position; transparent outside the cel.
    pub fn pixel(&self, x: i32, y: i32) -> Rgba8 {
        let local = |at: i32, origin: i32| i32::try_from(i64::from(at) - i64::from(origin));
        match (local(x, self.origin.x), local(y, self.origin.y)) {
            (Ok(x), Ok(y)) => self.image.get(x, y),
            _ => Rgba8::TRANSPARENT,
        }
    }
}

/// One cel as handed to [`Sprite::from_parts`]. It may be any size and sit anywhere; the sprite
/// clips and crops it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CelSource {
    pub layer: LayerId,
    pub frame: usize,
    pub origin: Point,
    pub image: Image,
}

/// A cel together with the layer and frame it belongs to.
pub(crate) type PlacedCel = (LayerId, usize, Cel);

/// A cel's picture where it is placed, the picture shared with whatever else uses it.
#[derive(Clone, Debug)]
pub(crate) struct SharedCel {
    pub layer: LayerId,
    pub frame: usize,
    pub origin: Point,
    pub image: Arc<Image>,
}

/// How many layers there are in `layers`, those inside groups included. Works without
/// recursion.
pub(crate) fn tree_count(layers: &[Layer]) -> usize {
    let mut count = 0;
    let mut stack: Vec<&[Layer]> = vec![layers];
    while let Some(list) = stack.pop() {
        count += list.len();
        for layer in list {
            let children = layer.children();
            if !children.is_empty() {
                stack.push(children);
            }
        }
    }
    count
}

/// How deep the deepest layer in `layers` is, the layers themselves being at depth 0.
/// Works without recursion, so that any tree can be measured.
pub(crate) fn tree_depth(layers: &[Layer]) -> usize {
    let mut deepest = 0;
    let mut stack: Vec<(&[Layer], usize)> = vec![(layers, 0)];
    while let Some((list, depth)) = stack.pop() {
        for layer in list {
            deepest = deepest.max(depth);
            let children = layer.children();
            if !children.is_empty() {
                stack.push((children, depth + 1));
            }
        }
    }
    deepest
}

fn find(layers: &[Layer], id: LayerId) -> Option<&Layer> {
    layers.iter().find_map(|layer| {
        if layer.id == id {
            Some(layer)
        } else {
            find(layer.children(), id)
        }
    })
}

fn find_mut(layers: &mut [Layer], id: LayerId) -> Option<&mut Layer> {
    for layer in layers {
        if layer.id == id {
            return Some(layer);
        }
        if let LayerKind::Group(group) = &mut layer.kind
            && let Some(found) = find_mut(&mut group.children, id)
        {
            return Some(found);
        }
    }
    None
}

fn find_slot(layers: &[Layer], parent: Option<LayerId>, id: LayerId) -> Option<Slot> {
    layers.iter().enumerate().find_map(|(index, layer)| {
        if layer.id == id {
            Some(Slot::new(parent, index))
        } else {
            find_slot(layer.children(), Some(layer.id), id)
        }
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    width: u32,
    height: u32,
    palette: Palette,
    /// The top-level layers, bottom to top. Groups hold their own children.
    layers: Vec<Layer>,
    frames: Vec<Frame>,
    /// A missing entry is an empty cel.
    cels: HashMap<(LayerId, usize), Cel>,
    /// The pixels tools may change; `None` means all of them. Never an empty mask.
    selection: Option<Arc<Mask>>,
    /// How strokes are mirrored. Saved with the sprite, but a way of working rather than
    /// part of the picture: changing it is not an undo step.
    symmetry: Symmetry,
    tags: Vec<Tag>,
    /// Which cels are one and the same: cels of a layer with the same number here always
    /// hold the same pixels. Kept apart from the cels, so that an empty cel can be linked.
    links: HashMap<(LayerId, usize), u32>,
    tilesets: Vec<Tileset>,
    /// The tiles of each tilemap cel; `cels` holds the picture they make.
    grids: HashMap<(LayerId, usize), Arc<TileGrid>>,
    slices: Vec<Slice>,
}

/// The size of the canvas and everything whose coordinates depend on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CanvasState {
    pub width: u32,
    pub height: u32,
    pub cels: HashMap<(LayerId, usize), Cel>,
    pub selection: Option<Arc<Mask>>,
    /// Where each reference layer's picture is shown.
    pub references: Vec<(LayerId, Rect)>,
}

impl Sprite {
    /// A blank sprite with one layer, one frame and the default palette.
    pub fn new(width: u32, height: u32) -> Result<Self, SpriteError> {
        let frame = Frame {
            duration_ms: DEFAULT_FRAME_MS,
        };
        Self::from_parts(
            width,
            height,
            Palette::default_palette(),
            vec![Layer::image(LayerId(1), "Layer 1")],
            vec![frame],
            Vec::new(),
        )
    }

    /// Assembles a sprite, for example from a file. Checks that the pieces fit together.
    /// `layers` are the top-level layers, bottom to top.
    pub fn from_parts(
        width: u32,
        height: u32,
        palette: Palette,
        layers: Vec<Layer>,
        frames: Vec<Frame>,
        cels: Vec<CelSource>,
    ) -> Result<Self, SpriteError> {
        let valid = 1..=MAX_SPRITE_SIZE;
        if !valid.contains(&width) || !valid.contains(&height) {
            return Err(SpriteError::InvalidSize(width, height));
        }
        if layers.is_empty() {
            return Err(SpriteError::NoLayers);
        }
        if frames.is_empty() {
            return Err(SpriteError::NoFrames);
        }
        // Checked before anything walks the tree, which recurses.
        if tree_depth(&layers) > MAX_GROUP_DEPTH {
            return Err(SpriteError::TooDeep);
        }
        if tree_count(&layers) > MAX_LAYERS {
            return Err(SpriteError::TooMany {
                what: "layers",
                limit: MAX_LAYERS,
            });
        }
        if frames.len() > MAX_FRAMES {
            return Err(SpriteError::TooMany {
                what: "frames",
                limit: MAX_FRAMES,
            });
        }
        let frames = frames
            .into_iter()
            .map(|frame| Frame {
                duration_ms: frame.duration_ms.clamp(1, MAX_FRAME_MS),
            })
            .collect();

        let mut sprite = Self {
            width,
            height,
            palette,
            layers,
            frames,
            cels: HashMap::new(),
            selection: None,
            symmetry: Symmetry::Off,
            tags: Vec::new(),
            links: HashMap::new(),
            tilesets: Vec::new(),
            grids: HashMap::new(),
            slices: Vec::new(),
        };
        let mut ids: Vec<LayerId> = sprite.walk().iter().map(|entry| entry.layer.id).collect();
        ids.sort();
        if let Some(pair) = ids.windows(2).find(|pair| pair[0] == pair[1]) {
            return Err(SpriteError::DuplicateLayer(pair[0].0));
        }
        if let Some(id) = ids.iter().find(|id| !(1..=MAX_LAYER_ID).contains(&id.0)) {
            return Err(SpriteError::InvalidLayerId(id.0));
        }

        for cel in cels {
            sprite.check_cel(cel.layer, cel.frame)?;
            let rect = cel.image.bounds().translated(cel.origin.x, cel.origin.y);
            sprite.write_region(cel.layer, cel.frame, rect, &cel.image);
        }
        Ok(sprite)
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// The canvas rectangle.
    pub fn bounds(&self) -> Rect {
        Rect::from_size(self.width, self.height)
    }

    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    pub(crate) fn set_palette(&mut self, palette: Palette) {
        self.palette = palette;
    }

    pub fn symmetry(&self) -> Symmetry {
        self.symmetry
    }

    /// The same sprite with a symmetry setting, for building one from a file.
    pub fn with_symmetry(mut self, symmetry: Symmetry) -> Self {
        self.symmetry = symmetry;
        self
    }

    pub(crate) fn set_symmetry(&mut self, symmetry: Symmetry) {
        self.symmetry = symmetry;
    }

    /// The rectangle a picture of the given size covers when it is made as large as fits on
    /// the canvas, in the middle of it.
    pub fn fitted(&self, width: u32, height: u32) -> Rect {
        let (cw, ch) = (u64::from(self.width), u64::from(self.height));
        let (iw, ih) = (u64::from(width.max(1)), u64::from(height.max(1)));
        // Whichever side hits the edge of the canvas first decides the scale.
        let (w, h) = if cw * ih <= ch * iw {
            (cw, (ih * cw / iw).max(1))
        } else {
            ((iw * ch / ih).max(1), ch)
        };
        Rect::new(
            ((cw - w) / 2) as i32,
            ((ch - h) / 2) as i32,
            w as u32,
            h as u32,
        )
    }

    /// The top-level layers, bottom to top.
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// Any layer in the tree.
    pub fn layer(&self, id: LayerId) -> Option<&Layer> {
        find(&self.layers, id)
    }

    /// Where a layer sits in the tree.
    pub fn slot_of(&self, id: LayerId) -> Option<Slot> {
        find_slot(&self.layers, None, id)
    }

    /// The layers in the given slot's list: the children of a group, or the top level.
    pub fn siblings(&self, parent: Option<LayerId>) -> Result<&[Layer], SpriteError> {
        match parent {
            None => Ok(&self.layers),
            Some(id) => {
                let layer = self.layer(id).ok_or(SpriteError::UnknownLayer(id.0))?;
                let group = layer.as_group().ok_or(SpriteError::NotAGroup(id.0))?;
                Ok(&group.children)
            }
        }
    }

    /// Every layer in the order they are painted: bottom to top, a group just before what
    /// it contains.
    pub fn walk(&self) -> Vec<LayerEntry<'_>> {
        let mut entries = Vec::new();
        collect(&self.layers, None, 0, true, false, &mut entries);
        entries
    }

    /// Every layer in the order a layer list shows them: top to bottom, a group just above
    /// what it contains.
    pub fn walk_top_down(&self) -> Vec<LayerEntry<'_>> {
        let mut entries = Vec::new();
        collect(&self.layers, None, 0, true, true, &mut entries);
        entries
    }

    /// How many layers there are, groups and their contents included.
    pub fn layer_count(&self) -> usize {
        self.walk().len()
    }

    /// Whether `id` is `ancestor` itself or somewhere inside it.
    pub fn is_within(&self, id: LayerId, ancestor: LayerId) -> bool {
        self.layer(ancestor)
            .is_some_and(|layer| layer.id == id || find(layer.children(), id).is_some())
    }

    /// Whether a layer is drawn: it and every group around it are visible.
    pub fn is_shown(&self, id: LayerId) -> bool {
        self.walk()
            .iter()
            .any(|entry| entry.layer.id == id && entry.shown)
    }

    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }

    /// The selection, or `None` when nothing is selected and every pixel may be changed.
    pub fn selection(&self) -> Option<&Arc<Mask>> {
        self.selection.as_ref()
    }

    /// Whether tools may change this pixel as far as the selection is concerned.
    pub fn is_selected(&self, x: i32, y: i32) -> bool {
        self.selection
            .as_ref()
            .is_none_or(|mask| mask.contains(x, y))
    }

    pub(crate) fn set_selection(&mut self, selection: Option<Arc<Mask>>) {
        self.selection = selection.filter(|mask| !mask.is_empty());
    }

    pub(crate) fn canvas_state(&self) -> CanvasState {
        CanvasState {
            width: self.width,
            height: self.height,
            cels: self.cels.clone(),
            selection: self.selection.clone(),
            references: self
                .walk()
                .iter()
                .filter_map(|entry| Some((entry.layer.id, entry.layer.as_reference()?.rect)))
                .collect(),
        }
    }

    pub(crate) fn set_canvas_state(&mut self, state: CanvasState) {
        self.width = state.width;
        self.height = state.height;
        self.cels = state.cels;
        self.selection = state.selection;
        for (id, rect) in state.references {
            if let Some(LayerKind::Reference(reference)) =
                find_mut(&mut self.layers, id).map(|layer| &mut layer.kind)
            {
                reference.rect = rect;
            }
        }
    }

    /// Every cel as a full image positioned on the canvas, to rebuild them for another size.
    /// Every cel as layer, frame, origin and picture, in order. The pictures are the ones the
    /// cels share, not copies: linked and copied frames cost nothing more here.
    pub(crate) fn shared_cels(&self) -> Vec<SharedCel> {
        let mut cels: Vec<SharedCel> = self
            .cels
            .iter()
            .map(|(&(layer, frame), cel)| SharedCel {
                layer,
                frame,
                origin: cel.origin,
                image: cel.image.clone(),
            })
            .collect();
        cels.sort_by_key(|cel| (cel.layer, cel.frame));
        cels
    }

    /// Replaces the canvas size and every cel. The cels are clipped and cropped as usual;
    /// `place` says where a reference picture goes that was shown over a given rectangle.
    pub(crate) fn rebuild_canvas(
        &mut self,
        width: u32,
        height: u32,
        cels: Vec<SharedCel>,
        place: impl Fn(Rect) -> Rect,
    ) {
        let mut state = self.canvas_state();
        for (_, rect) in &mut state.references {
            *rect = place(*rect);
        }
        state.width = width;
        state.height = height;
        state.cels.clear();
        state.selection = None;
        self.set_canvas_state(state);
        // Cels that shared a picture at the same place still share one afterwards: it is
        // clipped and cropped once. That keeps linked cels linked as well, since every cel of
        // a link is in the list with the same picture.
        let mut made: HashMap<(*const Image, Point), Option<Cel>> = HashMap::new();
        for cel in cels {
            let key = (Arc::as_ptr(&cel.image), cel.origin);
            if let Some(result) = made.get(&key) {
                match result {
                    Some(done) => self.cels.insert((cel.layer, cel.frame), done.clone()),
                    None => self.cels.remove(&(cel.layer, cel.frame)),
                };
                continue;
            }
            let rect = cel.image.bounds().translated(cel.origin.x, cel.origin.y);
            self.write_cel(cel.layer, cel.frame, rect, &cel.image);
            made.insert(key, self.cels.get(&(cel.layer, cel.frame)).cloned());
        }
    }

    /// The cel of a layer in a frame, or `None` if nothing is drawn there.
    pub fn cel(&self, layer: LayerId, frame: usize) -> Option<&Cel> {
        self.cels.get(&(layer, frame))
    }

    /// Every non-empty cel, in no particular order.
    pub fn cels(&self) -> impl Iterator<Item = (LayerId, usize, &Cel)> {
        self.cels
            .iter()
            .map(|(&(layer, frame), cel)| (layer, frame, cel))
    }

    /// `Ok` if `layer` is an image layer and the frame exists, so a cel can live there.
    pub fn check_cel(&self, layer: LayerId, frame: usize) -> Result<ImageLayer, SpriteError> {
        let found = self
            .layer(layer)
            .ok_or(SpriteError::UnknownLayer(layer.0))?;
        let image = found
            .as_image()
            .ok_or(SpriteError::NotAnImageLayer(layer.0))?;
        if frame >= self.frames.len() {
            return Err(SpriteError::UnknownFrame(frame));
        }
        Ok(*image)
    }

    /// Like [`Sprite::check_cel`], and also that a tool may draw there: the layer is neither
    /// locked nor hidden.
    pub fn check_drawable(&self, layer: LayerId, frame: usize) -> Result<ImageLayer, SpriteError> {
        let image = self.check_cel(layer, frame)?;
        if image.locked {
            return Err(SpriteError::LayerLocked(layer.0));
        }
        if !self.is_shown(layer) {
            return Err(SpriteError::LayerHidden(layer.0));
        }
        Ok(image)
    }

    /// The pixel of one layer at a canvas position; transparent where nothing is drawn.
    pub fn pixel(&self, layer: LayerId, frame: usize, x: i32, y: i32) -> Rgba8 {
        self.cel(layer, frame)
            .map_or(Rgba8::TRANSPARENT, |cel| cel.pixel(x, y))
    }

    /// A copy of a canvas rectangle of one layer.
    pub fn read_region(&self, layer: LayerId, frame: usize, rect: Rect) -> Image {
        match self.cel(layer, frame) {
            Some(cel) => cel
                .image
                .crop(rect.translated(-cel.origin.x, -cel.origin.y)),
            None => Image::new(rect.w, rect.h),
        }
    }

    /// The canvas area covered by a layer (and everything inside it, for a group) in any
    /// frame.
    pub fn layer_bounds(&self, id: LayerId) -> Rect {
        let mut ids = Vec::new();
        if let Some(layer) = self.layer(id) {
            layer.subtree_ids(&mut ids);
        }
        self.cels
            .iter()
            .filter(|((layer, _), _)| ids.contains(layer))
            .fold(Rect::EMPTY, |bounds, (_, cel)| bounds.union(cel.rect()))
    }

    /// The tags, in the order they were made.
    pub fn tags(&self) -> &[Tag] {
        &self.tags
    }

    /// The same sprite with these tags, for building one from a file. Tags that do not fit
    /// the frames are dropped.
    pub fn with_tags(mut self, tags: Vec<Tag>) -> Self {
        let count = self.frames.len();
        self.tags = tags
            .into_iter()
            .filter(|tag| tag.from <= tag.to && tag.to < count)
            .collect();
        self
    }

    /// The same sprite with cels linked, for building one from a file: each entry is a layer
    /// and the frames whose cels are one and the same. The first frame's cel is the one kept.
    pub fn with_links(mut self, groups: Vec<(LayerId, Vec<usize>)>) -> Self {
        let mut state = self.frame_state();
        for (layer, frames) in groups {
            let valid = self.check_cel(layer, 0).is_ok()
                && frames.len() > 1
                && frames.iter().all(|frame| *frame < self.frames.len());
            if !valid {
                continue;
            }
            let link = state.new_link(layer);
            let cel = state.cels.get(&(layer, frames[0])).cloned();
            for frame in frames {
                state.links.insert((layer, frame), link);
                match &cel {
                    Some(cel) => state.cels.insert((layer, frame), cel.clone()),
                    None => state.cels.remove(&(layer, frame)),
                };
            }
        }
        self.set_frame_state(state);
        self
    }

    /// The frames whose cels on this layer are linked with the one in `frame`, that frame
    /// included, in order. Empty if the cel is not linked.
    pub fn linked_frames(&self, layer: LayerId, frame: usize) -> Vec<usize> {
        let Some(link) = self.links.get(&(layer, frame)) else {
            return Vec::new();
        };
        let mut frames: Vec<usize> = self
            .links
            .iter()
            .filter(|((l, _), other)| *l == layer && *other == link)
            .map(|((_, frame), _)| *frame)
            .collect();
        frames.sort_unstable();
        frames
    }

    /// Every group of linked cels, as a layer and its frames, in a fixed order.
    pub fn link_groups(&self) -> Vec<(LayerId, Vec<usize>)> {
        let mut groups: Vec<(LayerId, Vec<usize>)> = Vec::new();
        let mut keys: Vec<(LayerId, usize)> = self.links.keys().copied().collect();
        keys.sort();
        for (layer, frame) in keys {
            if groups
                .iter()
                .any(|(l, frames)| *l == layer && frames.contains(&frame))
            {
                continue;
            }
            groups.push((layer, self.linked_frames(layer, frame)));
        }
        groups
    }

    pub(crate) fn frame_state(&self) -> FrameState {
        FrameState {
            frames: self.frames.clone(),
            cels: self.cels.clone(),
            links: self.links.clone(),
            tags: self.tags.clone(),
            tilesets: self.tilesets.clone(),
            grids: self.grids.clone(),
        }
    }

    pub fn tilesets(&self) -> &[Tileset] {
        &self.tilesets
    }

    pub fn tileset(&self, id: TilesetId) -> Option<&Tileset> {
        self.tilesets.iter().find(|set| set.id == id)
    }

    /// The tileset a layer draws from, if it is a tilemap layer.
    pub fn tileset_of(&self, layer: LayerId) -> Option<&Tileset> {
        self.tileset(self.layer(layer)?.as_tilemap()?.tileset)
    }

    /// The tiles of a tilemap cel; `None` if it has none.
    pub fn grid(&self, layer: LayerId, frame: usize) -> Option<&TileGrid> {
        self.grids.get(&(layer, frame)).map(|grid| &**grid)
    }

    /// How many tiles of a set cover the canvas, across and down.
    pub fn grid_size(&self, tileset: &Tileset) -> (u32, u32) {
        FrameState::grid_size(self.bounds(), tileset)
    }

    /// Every tilemap cel that has tiles, in a fixed order.
    pub fn grids(&self) -> Vec<(LayerId, usize, &TileGrid)> {
        let mut grids: Vec<(LayerId, usize, &TileGrid)> = self
            .grids
            .iter()
            .map(|((layer, frame), grid)| (*layer, *frame, &**grid))
            .collect();
        grids.sort_by_key(|(layer, frame, _)| (*layer, *frame));
        grids
    }

    pub(crate) fn tile_context(&self) -> TileContext {
        TileContext {
            canvas: self.bounds(),
            layers: self
                .walk()
                .iter()
                .filter_map(|entry| Some((entry.layer.id, entry.layer.as_tilemap()?.tileset)))
                .collect(),
        }
    }

    /// The same sprite with tilesets and the tiles of its tilemap cels, for building one from
    /// a file. Grids for layers that are not tilemaps, or of the wrong size, are dropped.
    pub fn with_tiles(
        mut self,
        tilesets: Vec<Tileset>,
        grids: Vec<(LayerId, usize, TileGrid)>,
    ) -> Self {
        let mut state = self.frame_state();
        state.tilesets = tilesets;
        self.set_frame_state(state);
        let context = self.tile_context();
        let mut state = self.frame_state();
        for (layer, frame, grid) in grids {
            // Every cell has to name a tile the set has (or none).
            let fits = self.tileset_of(layer).is_some_and(|set| {
                self.grid_size(set) == (grid.width(), grid.height())
                    && frame < self.frames.len()
                    && grid.cells().iter().all(|&tile| tile as usize <= set.len())
            });
            if fits && !grid.is_empty() {
                state.grids.insert((layer, frame), Arc::new(grid));
            }
        }
        for set in state.tilesets.clone() {
            state.redraw(&context, set.id);
        }
        self.set_frame_state(state);
        self
    }

    pub fn slices(&self) -> &[Slice] {
        &self.slices
    }

    /// The same sprite with these slices, for building one from a file.
    pub fn with_slices(mut self, slices: Vec<Slice>) -> Self {
        self.slices = slices;
        self
    }

    pub(crate) fn set_slices(&mut self, slices: Vec<Slice>) {
        self.slices = slices;
    }

    pub(crate) fn set_frame_state(&mut self, state: FrameState) {
        self.frames = state.frames;
        self.cels = state.cels;
        self.links = state.links;
        self.tags = state.tags;
        self.tilesets = state.tilesets;
        self.grids = state.grids;
    }

    /// Replaces the pixels of `rect` with `pixels` (which must be `rect`-sized), then re-crops
    /// the cel to its content. Anything outside the canvas is dropped. Cels linked with this
    /// one change with it.
    ///
    /// The caller has checked that the layer and frame exist.
    pub(crate) fn write_region(
        &mut self,
        layer: LayerId,
        frame: usize,
        rect: Rect,
        pixels: &Image,
    ) {
        self.write_cel(layer, frame, rect, pixels);
        let Some(&link) = self.links.get(&(layer, frame)) else {
            return;
        };
        let cel = self.cels.get(&(layer, frame)).cloned();
        let others: Vec<(LayerId, usize)> = self
            .links
            .iter()
            .filter(|(key, other)| key.0 == layer && key.1 != frame && **other == link)
            .map(|(key, _)| *key)
            .collect();
        for key in others {
            match &cel {
                Some(cel) => self.cels.insert(key, cel.clone()),
                None => self.cels.remove(&key),
            };
        }
    }

    /// Writes one cel, leaving any cels linked with it alone.
    fn write_cel(&mut self, layer: LayerId, frame: usize, rect: Rect, pixels: &Image) {
        debug_assert_eq!((rect.w, rect.h), (pixels.width(), pixels.height()));
        let target = rect.intersect(self.bounds());
        if target.is_empty() {
            return;
        }

        let old = self.cels.remove(&(layer, frame));
        let old_rect = old.as_ref().map_or(Rect::EMPTY, Cel::rect);
        let grown = old_rect.union(target);

        let mut image = match old {
            Some(cel) if grown == old_rect => Arc::unwrap_or_clone(cel.image),
            Some(cel) => {
                let mut image = Image::new(grown.w, grown.h);
                let at = Point::new(old_rect.x - grown.x, old_rect.y - grown.y);
                image.blit(&cel.image, at);
                image
            }
            None => Image::new(grown.w, grown.h),
        };

        // Only erasing can leave the cel with an empty border to crop away.
        let mut erased = false;
        for y in target.y..target.bottom() {
            for x in target.x..target.right() {
                let color = pixels.get(x - rect.x, y - rect.y).normalized();
                erased |= color.a == 0;
                image.set(x - grown.x, y - grown.y, color);
            }
        }

        let mut cel_rect = grown;
        if erased {
            let content = image.content_bounds();
            if content.is_empty() {
                return;
            }
            if content != image.bounds() {
                image = image.crop(content);
                cel_rect = content.translated(grown.x, grown.y);
            }
        }
        self.cels.insert(
            (layer, frame),
            Cel {
                origin: cel_rect.origin(),
                image: Arc::new(image),
            },
        );
    }

    fn children_mut(&mut self, parent: Option<LayerId>) -> Option<&mut Vec<Layer>> {
        match parent {
            None => Some(&mut self.layers),
            Some(id) => match &mut find_mut(&mut self.layers, id)?.kind {
                LayerKind::Group(group) => Some(&mut group.children),
                _ => None,
            },
        }
    }

    /// Puts a layer (with everything inside it) and its cels into the tree. Does nothing if
    /// the slot's parent is not a group; an index past the end appends.
    pub(crate) fn insert_layer(&mut self, slot: Slot, layer: Layer, cels: Vec<PlacedCel>) {
        let Some(siblings) = self.children_mut(slot.parent) else {
            return;
        };
        siblings.insert(slot.index.min(siblings.len()), layer);
        for (layer, frame, cel) in cels {
            self.cels.insert((layer, frame), cel);
        }
    }

    /// Takes a layer (with everything inside it) and its cels out of the tree.
    pub(crate) fn remove_layer(&mut self, id: LayerId) -> Option<(Slot, Layer, Vec<PlacedCel>)> {
        let slot = self.slot_of(id)?;
        let layer = self.children_mut(slot.parent)?.remove(slot.index);

        let mut ids = Vec::new();
        layer.subtree_ids(&mut ids);
        let mut keys: Vec<(LayerId, usize)> = self
            .cels
            .keys()
            .filter(|(layer, _)| ids.contains(layer))
            .copied()
            .collect();
        keys.sort();
        let cels = keys
            .into_iter()
            .filter_map(|key| self.cels.remove(&key).map(|cel| (key.0, key.1, cel)))
            .collect();
        Some((slot, layer, cels))
    }

    /// Moves a layer to `to`, where `to.index` is its position once it has left its old
    /// place.
    pub(crate) fn move_layer(&mut self, id: LayerId, to: Slot) {
        if let Some((_, layer, cels)) = self.remove_layer(id) {
            self.insert_layer(to, layer, cels);
        }
    }

    pub(crate) fn set_layer_props(&mut self, id: LayerId, props: &LayerProps) {
        let Some(layer) = find_mut(&mut self.layers, id) else {
            return;
        };
        layer.name.clone_from(&props.name);
        layer.visible = props.visible;
        match (&mut layer.kind, props.image, props.reference) {
            (LayerKind::Image(image), Some(new), _) => *image = new,
            (LayerKind::Tilemap(tilemap), Some(new), _) => tilemap.image = new,
            (LayerKind::Reference(reference), _, Some(new)) => {
                reference.opacity = new.opacity;
                reference.rect = new.rect;
            }
            _ => {}
        }
    }

    /// Returns `false` if `id` is not a group.
    pub(crate) fn set_collapsed(&mut self, id: LayerId, collapsed: bool) -> bool {
        match find_mut(&mut self.layers, id).map(|layer| &mut layer.kind) {
            Some(LayerKind::Group(group)) => {
                group.collapsed = collapsed;
                true
            }
            _ => false,
        }
    }
}

fn collect<'a>(
    layers: &'a [Layer],
    parent: Option<LayerId>,
    depth: usize,
    parent_shown: bool,
    top_down: bool,
    entries: &mut Vec<LayerEntry<'a>>,
) {
    let mut visit = |(index, layer): (usize, &'a Layer)| {
        let shown = parent_shown && layer.visible;
        entries.push(LayerEntry {
            layer,
            depth,
            slot: Slot::new(parent, index),
            shown,
        });
        let children = layer.children();
        collect(
            children,
            Some(layer.id),
            depth + 1,
            shown,
            top_down,
            entries,
        );
    };
    if top_down {
        layers.iter().enumerate().rev().for_each(&mut visit);
    } else {
        layers.iter().enumerate().for_each(&mut visit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgba8 = Rgba8::rgb(255, 0, 0);
    const L1: LayerId = LayerId(1);

    fn filled(w: u32, h: u32, color: Rgba8) -> Image {
        Image::from_pixels(w, h, vec![color; (w * h) as usize]).unwrap()
    }

    fn frame() -> Frame {
        Frame { duration_ms: 100 }
    }

    /// ```text
    /// 5 Top
    /// 4 Group
    ///     3 Inner top
    ///     2 Inner bottom
    /// 1 Bottom
    /// ```
    fn tree() -> Sprite {
        let layers = vec![
            Layer::image(LayerId(1), "Bottom"),
            Layer::group(
                LayerId(4),
                "Group",
                vec![
                    Layer::image(LayerId(2), "Inner bottom"),
                    Layer::image(LayerId(3), "Inner top"),
                ],
            ),
            Layer::image(LayerId(5), "Top"),
        ];
        let cel = |layer| CelSource {
            layer: LayerId(layer),
            frame: 0,
            origin: Point::new(layer as i32, 0),
            image: filled(1, 1, RED),
        };
        let cels = vec![cel(1), cel(2), cel(3), cel(5)];
        Sprite::from_parts(8, 8, Palette::default(), layers, vec![frame()], cels).unwrap()
    }

    fn ids(entries: &[LayerEntry<'_>]) -> Vec<u32> {
        entries.iter().map(|entry| entry.layer.id.0).collect()
    }

    #[test]
    fn new_sprite_has_one_layer_one_frame_and_no_pixels() {
        let sprite = Sprite::new(16, 8).unwrap();
        assert_eq!((sprite.width(), sprite.height()), (16, 8));
        assert_eq!(sprite.layers().len(), 1);
        assert_eq!(sprite.layers()[0].as_image(), Some(&ImageLayer::default()));
        assert!(sprite.layers()[0].visible);
        assert_eq!(sprite.frames().len(), 1);
        assert_eq!(sprite.cels().count(), 0);
        assert_eq!(sprite.palette().len(), 32);
        assert_eq!(sprite.pixel(L1, 0, 3, 3), Rgba8::TRANSPARENT);
    }

    #[test]
    fn sizes_outside_the_limits_are_rejected() {
        assert_eq!(Sprite::new(0, 8), Err(SpriteError::InvalidSize(0, 8)));
        assert_eq!(
            Sprite::new(8, MAX_SPRITE_SIZE + 1),
            Err(SpriteError::InvalidSize(8, MAX_SPRITE_SIZE + 1))
        );
        assert!(Sprite::new(MAX_SPRITE_SIZE, 1).is_ok());
    }

    #[test]
    fn writing_grows_the_cel_just_enough() {
        let mut sprite = Sprite::new(32, 32).unwrap();
        sprite.write_region(L1, 0, Rect::new(10, 10, 2, 2), &filled(2, 2, RED));
        assert_eq!(sprite.cel(L1, 0).unwrap().rect(), Rect::new(10, 10, 2, 2));

        sprite.write_region(L1, 0, Rect::new(20, 5, 1, 1), &filled(1, 1, RED));
        assert_eq!(sprite.cel(L1, 0).unwrap().rect(), Rect::new(10, 5, 11, 7));
        assert_eq!(sprite.pixel(L1, 0, 20, 5), RED);
        assert_eq!(sprite.pixel(L1, 0, 11, 11), RED);
        assert_eq!(sprite.pixel(L1, 0, 15, 8), Rgba8::TRANSPARENT);
    }

    #[test]
    fn erasing_crops_the_cel_and_removes_it_when_nothing_is_left() {
        let mut sprite = Sprite::new(32, 32).unwrap();
        sprite.write_region(L1, 0, Rect::new(4, 4, 6, 1), &filled(6, 1, RED));
        sprite.write_region(L1, 0, Rect::new(7, 4, 3, 1), &Image::new(3, 1));
        assert_eq!(sprite.cel(L1, 0).unwrap().rect(), Rect::new(4, 4, 3, 1));

        sprite.write_region(L1, 0, Rect::new(0, 0, 32, 32), &Image::new(32, 32));
        assert!(sprite.cel(L1, 0).is_none());
    }

    #[test]
    fn writes_are_clipped_to_the_canvas() {
        let mut sprite = Sprite::new(4, 4).unwrap();
        sprite.write_region(L1, 0, Rect::new(-2, -2, 4, 4), &filled(4, 4, RED));
        assert_eq!(sprite.cel(L1, 0).unwrap().rect(), Rect::new(0, 0, 2, 2));

        sprite.write_region(L1, 0, Rect::new(10, 10, 4, 4), &filled(4, 4, RED));
        assert_eq!(sprite.cel(L1, 0).unwrap().rect(), Rect::new(0, 0, 2, 2));
    }

    #[test]
    fn invisible_colour_is_stored_as_plain_transparency() {
        let mut sprite = Sprite::new(4, 4).unwrap();
        let ghost = Rgba8::new(200, 100, 50, 0);
        sprite.write_region(L1, 0, Rect::new(0, 0, 2, 1), &filled(2, 1, RED));
        sprite.write_region(L1, 0, Rect::new(1, 0, 1, 1), &filled(1, 1, ghost));
        assert_eq!(sprite.cel(L1, 0).unwrap().rect(), Rect::new(0, 0, 1, 1));
        assert_eq!(sprite.pixel(L1, 0, 1, 0), Rgba8::TRANSPARENT);
    }

    #[test]
    fn read_region_pads_with_transparency() {
        let mut sprite = Sprite::new(8, 8).unwrap();
        sprite.write_region(L1, 0, Rect::new(2, 2, 1, 1), &filled(1, 1, RED));
        let region = sprite.read_region(L1, 0, Rect::new(1, 1, 3, 3));
        assert_eq!(region.get(1, 1), RED);
        assert_eq!(region.content_bounds(), Rect::new(1, 1, 1, 1));
        assert!(
            sprite
                .read_region(L1, 0, Rect::new(5, 5, 2, 2))
                .content_bounds()
                .is_empty()
        );
    }

    #[test]
    fn from_parts_checks_its_pieces() {
        let layer = |id| Layer::image(LayerId(id), format!("Layer {id}"));
        let build = |layers, frames, cels| {
            Sprite::from_parts(8, 8, Palette::default(), layers, frames, cels)
        };

        assert_eq!(
            build(vec![], vec![frame()], vec![]),
            Err(SpriteError::NoLayers)
        );
        assert_eq!(
            build(vec![layer(1)], vec![], vec![]),
            Err(SpriteError::NoFrames)
        );
        assert_eq!(
            build(vec![layer(1), layer(1)], vec![frame()], vec![]),
            Err(SpriteError::DuplicateLayer(1))
        );
        // The same id deep inside a group is caught too.
        let nested = Layer::group(LayerId(2), "Group", vec![layer(1)]);
        assert_eq!(
            build(vec![layer(1), nested], vec![frame()], vec![]),
            Err(SpriteError::DuplicateLayer(1))
        );

        let cel = |layer, frame| CelSource {
            layer: LayerId(layer),
            frame,
            origin: Point::new(6, 6),
            image: filled(4, 4, RED),
        };
        assert_eq!(
            build(vec![layer(1)], vec![frame()], vec![cel(2, 0)]),
            Err(SpriteError::UnknownLayer(2))
        );
        assert_eq!(
            build(vec![layer(1)], vec![frame()], vec![cel(1, 1)]),
            Err(SpriteError::UnknownFrame(1))
        );
        // A group has no pixels of its own.
        let group = Layer::group(LayerId(2), "Group", vec![]);
        assert_eq!(
            build(vec![layer(1), group], vec![frame()], vec![cel(2, 0)]),
            Err(SpriteError::NotAnImageLayer(2))
        );

        // A cel hanging over the edge is clipped to the canvas.
        let sprite = build(vec![layer(1)], vec![frame()], vec![cel(1, 0)]).unwrap();
        assert_eq!(sprite.cel(L1, 0).unwrap().rect(), Rect::new(6, 6, 2, 2));
    }

    #[test]
    fn walking_visits_groups_and_their_children() {
        let sprite = tree();
        assert_eq!(ids(&sprite.walk()), [1, 4, 2, 3, 5]);
        assert_eq!(ids(&sprite.walk_top_down()), [5, 4, 3, 2, 1]);
        assert_eq!(sprite.layer_count(), 5);

        let entries = sprite.walk();
        let inner = entries.iter().find(|e| e.layer.id == LayerId(3)).unwrap();
        assert_eq!(inner.depth, 1);
        assert_eq!(inner.slot, Slot::new(Some(LayerId(4)), 1));
        let top = entries.iter().find(|e| e.layer.id == LayerId(5)).unwrap();
        assert_eq!((top.depth, top.slot), (0, Slot::new(None, 2)));
    }

    #[test]
    fn finding_layers_and_their_places() {
        let sprite = tree();
        assert_eq!(sprite.layer(LayerId(3)).unwrap().name, "Inner top");
        assert!(sprite.layer(LayerId(9)).is_none());
        assert_eq!(
            sprite.slot_of(LayerId(2)),
            Some(Slot::new(Some(LayerId(4)), 0))
        );
        assert_eq!(sprite.slot_of(LayerId(9)), None);

        assert_eq!(sprite.siblings(None).unwrap().len(), 3);
        assert_eq!(sprite.siblings(Some(LayerId(4))).unwrap().len(), 2);
        assert_eq!(
            sprite.siblings(Some(LayerId(1))).err(),
            Some(SpriteError::NotAGroup(1))
        );
        assert_eq!(
            sprite.siblings(Some(LayerId(9))).err(),
            Some(SpriteError::UnknownLayer(9))
        );

        assert!(sprite.is_within(LayerId(3), LayerId(4)));
        assert!(sprite.is_within(LayerId(4), LayerId(4)));
        assert!(!sprite.is_within(LayerId(5), LayerId(4)));
        assert!(!sprite.is_within(LayerId(4), LayerId(3)));
    }

    #[test]
    fn a_hidden_group_hides_what_is_inside_it() {
        let mut sprite = tree();
        assert!(sprite.is_shown(LayerId(3)));

        let mut props = sprite.layer(LayerId(4)).unwrap().props();
        props.visible = false;
        sprite.set_layer_props(LayerId(4), &props);
        assert!(!sprite.is_shown(LayerId(4)));
        assert!(!sprite.is_shown(LayerId(3)));
        assert!(sprite.is_shown(LayerId(5)));
        // The child's own flag is untouched.
        assert!(sprite.layer(LayerId(3)).unwrap().visible);
    }

    #[test]
    fn removing_and_reinserting_a_group_restores_the_sprite() {
        let mut sprite = tree();
        let original = sprite.clone();

        let (slot, layer, cels) = sprite.remove_layer(LayerId(4)).unwrap();
        assert_eq!(slot, Slot::new(None, 1));
        assert_eq!(cels.len(), 2);
        assert_eq!(ids(&sprite.walk()), [1, 5]);
        assert!(sprite.cel(LayerId(2), 0).is_none());
        assert_eq!(sprite.cels().count(), 2);

        sprite.insert_layer(slot, layer, cels);
        assert_eq!(sprite, original);
        assert!(sprite.remove_layer(LayerId(9)).is_none());
    }

    #[test]
    fn moving_a_layer_keeps_its_pixels() {
        let mut sprite = tree();
        // Out of the group, to the very top.
        sprite.move_layer(LayerId(2), Slot::new(None, 3));
        assert_eq!(ids(&sprite.walk()), [1, 4, 3, 5, 2]);
        assert_eq!(sprite.pixel(LayerId(2), 0, 2, 0), RED);

        // Into the group, at the bottom.
        sprite.move_layer(LayerId(5), Slot::new(Some(LayerId(4)), 0));
        assert_eq!(ids(&sprite.walk()), [1, 4, 5, 3, 2]);
        assert_eq!(
            sprite.slot_of(LayerId(5)),
            Some(Slot::new(Some(LayerId(4)), 0))
        );
    }

    #[test]
    fn properties_apply_to_the_right_kind_of_layer() {
        let mut sprite = tree();
        let props = LayerProps {
            name: "Renamed".to_owned(),
            visible: false,
            image: Some(ImageLayer {
                opacity: 100,
                blend: BlendMode::Multiply,
                locked: true,
                alpha_lock: true,
            }),
            reference: None,
        };
        sprite.set_layer_props(LayerId(1), &props);
        assert_eq!(sprite.layer(LayerId(1)).unwrap().props(), props);

        // A group takes the name and visibility and ignores the rest.
        sprite.set_layer_props(LayerId(4), &props);
        let group = sprite.layer(LayerId(4)).unwrap();
        assert_eq!((group.name.as_str(), group.visible), ("Renamed", false));
        assert_eq!(group.props().image, None);
        assert_eq!(group.children().len(), 2);

        assert!(sprite.set_collapsed(LayerId(4), true));
        assert!(
            sprite
                .layer(LayerId(4))
                .unwrap()
                .as_group()
                .unwrap()
                .collapsed
        );
        assert!(!sprite.set_collapsed(LayerId(1), true));
    }

    #[test]
    fn drawable_means_an_unlocked_shown_image_layer() {
        let mut sprite = tree();
        assert!(sprite.check_drawable(LayerId(3), 0).is_ok());
        assert_eq!(
            sprite.check_drawable(LayerId(4), 0),
            Err(SpriteError::NotAnImageLayer(4))
        );
        assert_eq!(
            sprite.check_drawable(LayerId(3), 7),
            Err(SpriteError::UnknownFrame(7))
        );

        let mut props = sprite.layer(LayerId(3)).unwrap().props();
        props.image = Some(ImageLayer {
            locked: true,
            ..ImageLayer::default()
        });
        sprite.set_layer_props(LayerId(3), &props);
        assert_eq!(
            sprite.check_drawable(LayerId(3), 0),
            Err(SpriteError::LayerLocked(3))
        );

        let mut group = sprite.layer(LayerId(4)).unwrap().props();
        group.visible = false;
        sprite.set_layer_props(LayerId(4), &group);
        assert_eq!(
            sprite.check_drawable(LayerId(2), 0),
            Err(SpriteError::LayerHidden(2))
        );
    }

    #[test]
    fn layer_bounds_cover_a_whole_group() {
        let sprite = tree();
        assert_eq!(sprite.layer_bounds(LayerId(1)), Rect::new(1, 0, 1, 1));
        assert_eq!(sprite.layer_bounds(LayerId(4)), Rect::new(2, 0, 2, 1));
        assert_eq!(sprite.layer_bounds(LayerId(9)), Rect::EMPTY);
    }

    #[test]
    fn cropped_cels_drop_the_empty_border() {
        let mut image = Image::new(6, 6);
        image.set(2, 3, RED);
        image.set(4, 3, Rgba8::new(9, 9, 9, 0));
        let cel = Cel::cropped(&image, Point::new(10, 20)).unwrap();
        assert_eq!(cel.rect(), Rect::new(12, 23, 1, 1));
        assert!(Cel::cropped(&Image::new(4, 4), Point::new(0, 0)).is_none());
    }

    #[test]
    fn blend_modes_have_stable_ids() {
        for mode in BlendMode::ALL {
            assert_eq!(BlendMode::from_id(mode.id()), Some(mode));
        }
        assert_eq!(BlendMode::from_id("dissolve"), None);
        assert_eq!(BlendMode::default(), BlendMode::Normal);
    }

    /// Groups inside one another, `depth` deep, with an image layer at the bottom.
    fn nested(depth: u32) -> Vec<Layer> {
        let mut layer = Layer::image(LayerId(depth + 1), "Inside");
        for id in (1..=depth).rev() {
            layer = Layer::group(LayerId(id), "Group", vec![layer]);
        }
        vec![layer]
    }

    fn built(layers: Vec<Layer>, frames: Vec<Frame>) -> Result<Sprite, SpriteError> {
        Sprite::from_parts(4, 4, Palette::default_palette(), layers, frames, Vec::new())
    }

    fn one_frame() -> Vec<Frame> {
        vec![Frame { duration_ms: 100 }]
    }

    #[test]
    fn groups_too_deep_are_refused_before_the_tree_is_walked() {
        let deepest = MAX_GROUP_DEPTH as u32;
        assert!(built(nested(deepest), one_frame()).is_ok());
        assert_eq!(
            built(nested(deepest + 1), one_frame()),
            Err(SpriteError::TooDeep)
        );
        // Far deeper than any stack would take, and still only an error.
        assert_eq!(
            built(nested(10_000), one_frame()).map(|_| ()),
            Err(SpriteError::TooDeep)
        );
    }

    #[test]
    fn frame_durations_from_a_file_are_kept_in_range() {
        let frames = vec![
            Frame { duration_ms: 0 },
            Frame {
                duration_ms: u32::MAX,
            },
        ];
        let sprite = built(vec![Layer::image(LayerId(1), "A")], frames).unwrap();
        let durations: Vec<u32> = sprite.frames().iter().map(|f| f.duration_ms).collect();
        assert_eq!(durations, [1, MAX_FRAME_MS]);
    }

    #[test]
    fn layer_ids_must_leave_room_for_new_layers() {
        for id in [0, MAX_LAYER_ID + 1, u32::MAX] {
            assert_eq!(
                built(vec![Layer::image(LayerId(id), "A")], one_frame()),
                Err(SpriteError::InvalidLayerId(id))
            );
        }
        assert!(built(vec![Layer::image(LayerId(MAX_LAYER_ID), "A")], one_frame()).is_ok());
    }

    #[test]
    fn a_pixel_far_from_a_cel_is_clear_however_far() {
        let cel = Cel {
            origin: Point::new(5, -5),
            image: Arc::new(Image::from_pixels(1, 1, vec![Rgba8::WHITE]).unwrap()),
        };
        assert_eq!(cel.pixel(5, -5), Rgba8::WHITE);
        assert_eq!(cel.pixel(i32::MIN, i32::MAX), Rgba8::TRANSPARENT);
        assert_eq!(cel.pixel(i32::MAX, i32::MIN), Rgba8::TRANSPARENT);
    }
}
