//! Pictures of the project: icon and banner, always sharp.

use crate::raster::shrink;
use egui::{Color32, ColorImage, Context, Id, Rect, TextureHandle, TextureOptions, Ui, Vec2, pos2};
use std::{collections::HashMap, sync::Arc};

/// Decoded pixels. Cheap to clone.
#[derive(Clone)]
pub struct Picture {
    id: Id,
    size: [usize; 2],
    pixels: Arc<Vec<Color32>>,
}

/// Prepared versions of a picture for the sizes in use.
type Cache = HashMap<(Id, [usize; 2]), TextureHandle>;

impl Picture {
    /// `rgba` contains four bytes per pixel, not premultiplied.
    pub fn new(name: &str, width: u32, height: u32, rgba: &[u8]) -> Option<Picture> {
        let size = [width as usize, height as usize];
        if size[0] == 0 || size[1] == 0 || rgba.len() != size[0] * size[1] * 4 {
            return None;
        }
        let pixels =
            rgba.as_chunks::<4>().0.iter().map(|&[r, g, b, a]| Color32::from_rgba_unmultiplied(r, g, b, a));
        Some(Picture {
            id: Id::unique((name, width, height, egui::util::hash(rgba))),
            size,
            pixels: Arc::new(pixels.collect()),
        })
    }

    /// Paints the whole picture into a square or rectangle.
    pub fn paint(&self, ui: &Ui, rect: Rect) {
        let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let texture = self.texture(ui.ctx(), rect.size());
        ui.painter().image(texture.id(), rect, full, Color32::WHITE);
    }

    /// Fills the area completely and cuts off what sticks out.
    pub fn cover(&self, ui: &Ui, rect: Rect) {
        let (width, height) = (self.size[0] as f32, self.size[1] as f32);
        let scale = (rect.width() / width).max(rect.height() / height);
        let shown = rect.size() / (Vec2::new(width, height) * scale);
        let uv = Rect::from_center_size(pos2(0.5, 0.5), shown);
        let texture = self.texture(ui.ctx(), Vec2::new(width, height) * scale);
        ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
    }

    /// Shrinks the picture once to exactly the size on the screen instead of leaving that to the renderer.
    fn texture(&self, ctx: &Context, size: Vec2) -> TextureHandle {
        let pixels = size * ctx.pixels_per_point();
        let wanted = [pixels.x, pixels.y].map(|v| v.round().max(1.0) as usize);
        let target = [wanted[0].min(self.size[0]), wanted[1].min(self.size[1])];
        let cache_id = Id::unique("pictures");
        let mut cache: Cache = ctx.data(|d| d.get_temp(cache_id)).unwrap_or_default();
        if let Some(texture) = cache.get(&(self.id, target)) {
            return texture.clone();
        }
        let image = if target == self.size {
            ColorImage::new(self.size, self.pixels.to_vec())
        } else {
            ColorImage::new(target, shrink(&self.pixels, self.size, target))
        };
        let texture = ctx.load_texture("picture", image, TextureOptions::LINEAR);
        cache.insert((self.id, target), texture.clone());
        ctx.data_mut(|d| d.insert_temp(cache_id, cache));
        texture
    }
}
