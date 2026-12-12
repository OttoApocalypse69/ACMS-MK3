//! Pictures shown as several textures side by side.
//!
//! Graphics cards take textures up to a size of their own (egui knows it as
//! `max_texture_side`, and refuses anything larger), and a sprite can be larger than that. A
//! picture larger than a tile is cut into tiles, each its own texture, drawn next to each
//! other. A picture that fits is one texture, as it always was.

use acms_core::geom::Rect as PixelRect;
use acms_core::image::Image;
use egui::{Color32, ColorImage, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2};

/// Largest side of one texture, when the graphics card takes that much.
pub const TILE: u32 = 4096;

/// The side of the tiles for this graphics card: [`TILE`], or less if it takes less.
pub fn tile_side(ctx: &egui::Context) -> u32 {
    let card = ctx.input(|input| input.max_texture_side);
    u32::try_from(card).unwrap_or(TILE).clamp(1, TILE)
}

fn color_image(image: &Image) -> ColorImage {
    let size = [image.width() as usize, image.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, &image.to_rgba_bytes())
}

/// The tiles a picture of this size is cut into, row by row, `side` at most on a side.
fn tiles_of(width: u32, height: u32, side: u32) -> Vec<PixelRect> {
    let side = side.max(1);
    let mut tiles = Vec::new();
    let mut y = 0;
    while y < height {
        let mut x = 0;
        while x < width {
            let w = side.min(width - x);
            let h = side.min(height - y);
            tiles.push(PixelRect::new(x as i32, y as i32, w, h));
            x += side;
        }
        y += side;
    }
    tiles
}

/// A picture as textures, each covering one tile of it.
pub struct TiledTexture {
    size: [u32; 2],
    options: TextureOptions,
    tiles: Vec<(PixelRect, TextureHandle)>,
}

impl TiledTexture {
    pub fn new(ctx: &egui::Context, name: &str, image: &Image, options: TextureOptions) -> Self {
        let tiles = tiles_of(image.width(), image.height(), tile_side(ctx))
            .into_iter()
            .map(|tile| {
                let texture = ctx.load_texture(name, color_image(&image.crop(tile)), options);
                (tile, texture)
            })
            .collect();
        Self {
            size: [image.width(), image.height()],
            options,
            tiles,
        }
    }

    /// The size of the picture, in pixels.
    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// Uploads `region` of `image` (the picture, as it is now) again.
    pub fn update(&mut self, image: &Image, region: PixelRect) {
        for (tile, texture) in &mut self.tiles {
            let part = region.intersect(*tile);
            if part.is_empty() {
                continue;
            }
            let at = [(part.x - tile.x) as usize, (part.y - tile.y) as usize];
            texture.set_partial(at, color_image(&image.crop(part)), self.options);
        }
    }

    /// Draws the whole picture over `rect` on screen.
    pub fn paint(&self, painter: &Painter, rect: Rect, tint: Color32) {
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        let scale = Vec2::new(
            rect.width() / self.size[0].max(1) as f32,
            rect.height() / self.size[1].max(1) as f32,
        );
        for (tile, texture) in &self.tiles {
            let min = rect.min + Vec2::new(tile.x as f32 * scale.x, tile.y as f32 * scale.y);
            let size = Vec2::new(tile.w as f32 * scale.x, tile.h as f32 * scale.y);
            let on_screen = Rect::from_min_size(min, size);
            if painter.clip_rect().intersects(on_screen) {
                painter.image(texture.id(), on_screen, whole, tint);
            }
        }
    }

    /// The textures, for tests.
    #[cfg(test)]
    pub fn tile_count(&self) -> usize {
        self.tiles.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_cut_into_tiles_no_larger_than_any_card_takes() {
        assert_eq!(tiles_of(100, 50, TILE), [PixelRect::new(0, 0, 100, 50)]);
        assert_eq!(tiles_of(TILE, TILE, TILE).len(), 1);
        let tiles = tiles_of(16384, 9000, TILE);
        assert_eq!(tiles.len(), 4 * 3);
        assert!(tiles.iter().all(|t| t.w <= TILE && t.h <= TILE));
        // Every pixel is in exactly one tile.
        let area: usize = tiles.iter().map(|t| t.area()).sum();
        assert_eq!(area, 16384 * 9000);
        assert_eq!(tiles.last(), Some(&PixelRect::new(12288, 8192, 4096, 808)));
    }

    #[test]
    fn a_large_picture_becomes_several_textures_and_updates_only_where_it_changed() {
        // egui's own default: a card that takes 2048 pixels on a side.
        let ctx = egui::Context::default();
        let side = tile_side(&ctx);
        assert_eq!(side, 2048);
        let image = Image::new(side + 10, 20);
        let mut texture = TiledTexture::new(&ctx, "test", &image, TextureOptions::NEAREST);
        assert_eq!(texture.tile_count(), 2);
        assert_eq!(texture.size(), [side + 10, 20]);
        // A change across the seam reaches both tiles without a panic.
        texture.update(&image, PixelRect::new(side as i32 - 2, 0, 5, 5));
    }
}
