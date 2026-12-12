//! ACMG, "advanced character imagery": a whole sprite written as text, one character per
//! pixel, any Unicode character a colour. The format and its reader and writer live in their
//! own repository, <https://github.com/OttoApocalypse69/ACMG> (the `acmg` crate); this module
//! turns its documents into sprites and back, within the limits of a sprite.

use std::collections::HashMap;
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

/// Whether a file name looks like an ACMG file.
pub fn is_acmg_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("acmg"))
}

/// What ACMS reads: the limits of a sprite, and 2³⁰ pixels (four gigabytes) for all cels.
pub fn limits() -> acmg::Limits {
    acmg::Limits {
        max_side: MAX_SPRITE_SIZE,
        max_frames: MAX_FRAMES,
        max_layers: MAX_LAYERS,
        max_group_depth: MAX_GROUP_DEPTH,
        max_tags: MAX_TAGS,
        max_slices: MAX_SLICES,
        max_palette: MAX_PALETTE_COLORS,
        max_ramps: MAX_RAMPS,
        max_pixels: 1 << 30,
    }
}

fn error(err: acmg::Error) -> IoError {
    match err.kind {
        acmg::ErrorKind::TooNew { found } => IoError::TooNew {
            found: u64::from(found),
            supported: acmg::VERSION,
        },
        acmg::ErrorKind::Limit => IoError::Unsupported(err.to_string()),
        acmg::ErrorKind::Invalid => IoError::Invalid(err.to_string()),
    }
}

fn color_in(color: acmg::Rgba) -> Rgba8 {
    Rgba8::new(color.r, color.g, color.b, color.a).normalized()
}

fn color_out(color: Rgba8) -> acmg::Rgba {
    let color = color.normalized();
    acmg::Rgba::new(color.r, color.g, color.b, color.a)
}

fn rect_in(rect: acmg::Rect) -> Rect {
    Rect::new(rect.x, rect.y, rect.width, rect.height)
}

fn rect_out(rect: Rect) -> acmg::Rect {
    acmg::Rect {
        x: rect.x,
        y: rect.y,
        width: rect.w,
        height: rect.h,
    }
}

// Reading -----------------------------------------------------------------------------------

/// The layers of a document as the layers of a sprite, numbered in the order they are
/// listed. Groups are at most [`MAX_GROUP_DEPTH`] deep: the reader saw to that.
fn layers_in(nodes: &[acmg::Node], ids: &mut HashMap<String, LayerId>) -> Vec<Layer> {
    nodes
        .iter()
        .map(|node| {
            let id = LayerId(ids.len() as u32 + 1);
            ids.insert(node.name().to_owned(), id);
            match node {
                acmg::Node::Layer(layer) => {
                    let mut out = Layer::image(id, layer.name.clone());
                    out.visible = layer.visible;
                    out.kind = LayerKind::Image(ImageLayer {
                        opacity: layer.opacity,
                        blend: match layer.blend {
                            acmg::Blend::Normal => BlendMode::Normal,
                            acmg::Blend::Multiply => BlendMode::Multiply,
                            acmg::Blend::Screen => BlendMode::Screen,
                            acmg::Blend::Overlay => BlendMode::Overlay,
                            acmg::Blend::Add => BlendMode::Add,
                        },
                        locked: layer.locked,
                        alpha_lock: layer.alpha_lock,
                    });
                    out
                }
                acmg::Node::Group(group) => {
                    let children = layers_in(&group.children, ids);
                    let mut out = Layer::group(id, group.name.clone(), Vec::new());
                    out.visible = group.visible;
                    out.kind = LayerKind::Group(GroupLayer {
                        children,
                        collapsed: group.collapsed,
                    });
                    out
                }
            }
        })
        .collect()
}

/// A document as a sprite.
fn sprite_in(document: acmg::Document) -> Result<Sprite, IoError> {
    let mut ids = HashMap::new();
    let layers = layers_in(&document.layers, &mut ids);
    let palette = Palette::new(
        document
            .palette
            .into_iter()
            .map(|entry| PaletteEntry {
                color: color_in(entry.color),
                name: entry.name,
            })
            .collect(),
    )
    .with_ramps(
        document
            .ramps
            .iter()
            .map(|ramp| ramp.iter().copied().map(color_in).collect())
            .collect(),
    );
    let frames = document
        .frames
        .iter()
        .map(|frame| Frame {
            duration_ms: frame.duration_ms.clamp(1, MAX_FRAME_MS),
        })
        .collect();

    let mut cels = Vec::new();
    let mut groups: HashMap<(LayerId, usize), Vec<usize>> = HashMap::new();
    for (index, frame) in document.frames.into_iter().enumerate() {
        for cel in frame.cels {
            let Some(&layer) = ids.get(&cel.layer) else {
                continue;
            };
            match cel.content {
                acmg::CelContent::Pixels { x, y, image } => {
                    let (w, h) = (image.width(), image.height());
                    let pixels = image.pixels().iter().copied().map(color_in).collect();
                    let image = Image::from_pixels(w, h, pixels)
                        .ok_or_else(|| IoError::Invalid("a cel has the wrong size".to_owned()))?;
                    cels.push(CelSource {
                        layer,
                        frame: index,
                        origin: Point::new(x, y),
                        image,
                    });
                }
                acmg::CelContent::Same { frame: source } => {
                    groups
                        .entry((layer, source))
                        .or_insert_with(|| vec![source])
                        .push(index);
                }
            }
        }
    }
    let mut links: Vec<(LayerId, Vec<usize>)> = groups
        .into_iter()
        .map(|((layer, _), frames)| (layer, frames))
        .collect();
    links.sort();

    // A radial symmetry has as many copies as ACMS draws at most.
    let symmetry = match document.symmetry {
        acmg::Symmetry::Off => Symmetry::Off,
        acmg::Symmetry::Horizontal => Symmetry::Horizontal,
        acmg::Symmetry::Vertical => Symmetry::Vertical,
        acmg::Symmetry::Both => Symmetry::Both,
        acmg::Symmetry::Radial(count) => Symmetry::from_id("radial", count).unwrap_or_default(),
    };
    let tags = document
        .tags
        .into_iter()
        .map(|tag| Tag {
            name: tag.name,
            from: tag.from,
            to: tag.to,
            direction: match tag.direction {
                acmg::Direction::Forward => Direction::Forward,
                acmg::Direction::Reverse => Direction::Reverse,
                acmg::Direction::PingPong => Direction::PingPong,
            },
            color: color_in(tag.color),
        })
        .collect();
    let slices = document
        .slices
        .into_iter()
        .map(|slice| Slice {
            name: slice.name,
            rect: rect_in(slice.rect),
            center: slice.center.map(rect_in),
            pivot: slice.pivot.map(|(x, y)| Point::new(x, y)),
            color: color_in(slice.color),
        })
        .collect();

    Ok(Sprite::from_parts(
        document.width,
        document.height,
        palette,
        layers,
        frames,
        cels,
    )?
    .with_symmetry(symmetry)
    .with_links(links)
    .with_tags(tags)
    .with_slices(slices))
}

/// Reads an ACMG file.
pub fn import_acmg(bytes: &[u8]) -> Result<Imported, IoError> {
    let document = acmg::read(bytes, &limits()).map_err(error)?;
    Ok(Imported {
        sprite: sprite_in(document)?,
        notes: Vec::new(),
    })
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

/// What writing the layers met on the way.
#[derive(Default)]
struct Found {
    references: usize,
    tilemaps: usize,
}

/// The layers of a sprite as the layers of a document: reference layers are left out,
/// tilemap layers become ordinary layers. Groups are at most [`MAX_GROUP_DEPTH`] deep.
fn layers_out(
    layers: &[Layer],
    names: &HashMap<LayerId, String>,
    found: &mut Found,
) -> Vec<acmg::Node> {
    let mut nodes = Vec::new();
    for layer in layers {
        let name = names
            .get(&layer.id)
            .cloned()
            .unwrap_or_else(|| layer.name.clone());
        match &layer.kind {
            LayerKind::Group(group) => nodes.push(acmg::Node::Group(acmg::Group {
                name,
                visible: layer.visible,
                collapsed: group.collapsed,
                children: layers_out(&group.children, names, found),
            })),
            LayerKind::Reference(_) => found.references += 1,
            _ => {
                if layer.is_tilemap() {
                    found.tilemaps += 1;
                }
                let Some(style) = layer.as_image() else {
                    continue;
                };
                nodes.push(acmg::Node::Layer(acmg::Layer {
                    name,
                    opacity: style.opacity,
                    blend: match style.blend {
                        BlendMode::Normal => acmg::Blend::Normal,
                        BlendMode::Multiply => acmg::Blend::Multiply,
                        BlendMode::Screen => acmg::Blend::Screen,
                        BlendMode::Overlay => acmg::Blend::Overlay,
                        BlendMode::Add => acmg::Blend::Add,
                    },
                    visible: layer.visible,
                    locked: style.locked,
                    alpha_lock: style.alpha_lock,
                }));
            }
        }
    }
    nodes
}

/// A sprite as a document, and what did not come across.
fn document_out(sprite: &Sprite) -> (acmg::Document, Vec<String>) {
    let walk = sprite.walk();
    let mut notes = Vec::new();

    // Names must be different: cels refer to layers by name.
    let mut names: HashMap<LayerId, String> = HashMap::new();
    let mut taken = std::collections::HashSet::new();
    let mut renamed = 0;
    for entry in &walk {
        let base = &entry.layer.name;
        let mut name = base.clone();
        let mut number = 1;
        while taken.contains(&name) {
            number += 1;
            name = format!("{base} {number}");
        }
        if name != *base {
            renamed += 1;
        }
        taken.insert(name.clone());
        names.insert(entry.layer.id, name);
    }
    if renamed > 0 {
        notes.push(format!(
            "{renamed} layers had the name of another and were given a number after it."
        ));
    }

    let mut found = Found::default();
    let layers = layers_out(sprite.layers(), &names, &mut found);
    if found.references > 0 {
        notes.push(format!(
            "{} reference layers were left out: ACMG holds only what is drawn.",
            found.references
        ));
    }
    if found.tilemaps > 0 {
        notes.push(format!(
            "{} tilemap layers became ordinary layers, with the pictures their tiles make.",
            found.tilemaps
        ));
    }

    let frames = (0..sprite.frames().len())
        .map(|index| {
            let mut cels = Vec::new();
            for entry in &walk {
                let layer = entry.layer;
                if layer.is_reference() || layer.as_image().is_none() {
                    continue;
                }
                let Some(cel) = sprite.cel(layer.id, index) else {
                    continue;
                };
                let first = sprite.linked_frames(layer.id, index).first().copied();
                let content = match first.filter(|first| *first < index) {
                    Some(first) => acmg::CelContent::Same { frame: first },
                    None => {
                        let image = cel.image();
                        let pixels = image.pixels().iter().copied().map(color_out).collect();
                        acmg::CelContent::Pixels {
                            x: cel.origin().x,
                            y: cel.origin().y,
                            image: acmg::Image::from_pixels(image.width(), image.height(), pixels)
                                .unwrap_or_default(),
                        }
                    }
                };
                cels.push(acmg::Cel {
                    layer: names[&layer.id].clone(),
                    content,
                });
            }
            acmg::Frame {
                duration_ms: sprite.frames()[index].duration_ms,
                cels,
            }
        })
        .collect();

    let document = acmg::Document {
        width: sprite.width(),
        height: sprite.height(),
        palette: sprite
            .palette()
            .entries()
            .iter()
            .map(|entry| acmg::PaletteColor {
                color: color_out(entry.color),
                name: entry.name.clone(),
            })
            .collect(),
        ramps: sprite
            .palette()
            .ramps()
            .iter()
            .map(|ramp| ramp.iter().copied().map(color_out).collect())
            .collect(),
        symmetry: match sprite.symmetry() {
            Symmetry::Off => acmg::Symmetry::Off,
            Symmetry::Horizontal => acmg::Symmetry::Horizontal,
            Symmetry::Vertical => acmg::Symmetry::Vertical,
            Symmetry::Both => acmg::Symmetry::Both,
            Symmetry::Radial(count) => acmg::Symmetry::Radial(count),
        },
        layers,
        frames,
        tags: sprite
            .tags()
            .iter()
            .map(|tag| acmg::Tag {
                name: tag.name.clone(),
                from: tag.from,
                to: tag.to,
                direction: match tag.direction {
                    Direction::Forward => acmg::Direction::Forward,
                    Direction::Reverse => acmg::Direction::Reverse,
                    Direction::PingPong => acmg::Direction::PingPong,
                },
                color: color_out(tag.color),
            })
            .collect(),
        slices: sprite
            .slices()
            .iter()
            .map(|slice| acmg::Slice {
                name: slice.name.clone(),
                rect: rect_out(slice.rect),
                center: slice.center.map(rect_out),
                pivot: slice.pivot.map(|p| (p.x, p.y)),
                color: color_out(slice.color),
            })
            .collect(),
    };
    (document, notes)
}

/// Writes a whole sprite as ACMG text.
pub fn export_acmg(sprite: &Sprite) -> Result<(String, AcmgExport), IoError> {
    let (document, mut notes) = document_out(sprite);
    let written = acmg::write(&document).map_err(|err| IoError::Unsupported(err.to_string()))?;
    if written.wide {
        notes.push(
            "The sprite has so many colours that some are written as characters that take two \
             places in a text editor, so rows with them look stretched there."
                .to_owned(),
        );
    }
    Ok((
        written.text,
        AcmgExport {
            wide: written.wide,
            notes,
        },
    ))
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
    fn many_colours_say_when_they_take_wide_characters() {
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
        assert!(report.notes.iter().any(|note| note.contains("two places")));
        assert_same(document.sprite(), &read);
    }

    #[test]
    fn what_the_library_refuses_comes_through_as_errors_of_acms() {
        let broken = "ACMG 1\nsize 2 2\nlayer \"A\"\nframe 1\ncel \"A\"\nZé\n\n";
        assert!(matches!(
            import_acmg(broken.as_bytes()),
            Err(IoError::Invalid(message)) if message.starts_with("line 6:")
        ));
        assert!(matches!(
            import_acmg(b"ACMG 9\n"),
            Err(IoError::TooNew { found: 9, .. })
        ));
        // Larger than a sprite can be: a limit of ACMS, not a mistake in the file.
        let too_large = format!("ACMG 1\nsize {} 1\n", MAX_SPRITE_SIZE + 1);
        assert!(matches!(
            import_acmg(too_large.as_bytes()),
            Err(IoError::Unsupported(_))
        ));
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
