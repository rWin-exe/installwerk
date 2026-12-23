//! Draws the shapes of egui with the processor.
//!
//! Installers run on fresh machines, in virtual machines and in remote sessions, where graphics
//! acceleration is often missing. This renderer needs nothing but memory.

use egui::{
    ClippedPrimitive, Color32, ImageData, TextureFilter, TextureId, TexturesDelta,
    epaint::{ImageDelta, Mesh, Primitive, Vertex},
};
use std::collections::HashMap;

/// Pixels as `0x00RRGGBB`, row by row.
pub struct Canvas<'a> {
    pub pixels: &'a mut [u32],
    pub width: usize,
    pub height: usize,
}

struct Texture {
    width: usize,
    height: usize,
    pixels: Vec<Color32>,
    smooth: bool,
}

#[derive(Default)]
pub struct Renderer {
    textures: HashMap<TextureId, Texture>,
}

impl Renderer {
    /// Applies changed textures. To be called before [`paint`](Self::paint).
    pub fn update(&mut self, delta: &mut TexturesDelta) {
        for (id, changes) in std::mem::take(&mut delta.set) {
            for change in &changes {
                self.change(id, change);
            }
        }
    }

    /// Drops textures that are no longer needed. To be called after [`paint`](Self::paint).
    pub fn free(&mut self, mut delta: TexturesDelta) {
        for id in std::mem::take(&mut delta.free) {
            self.textures.remove(&id);
        }
    }

    fn change(&mut self, id: TextureId, delta: &ImageDelta) {
        let ImageData::Color(image) = &delta.image;
        let [width, height] = image.resolution();
        let Some([x, y]) = delta.pos else {
            let smooth = delta.options.magnification == TextureFilter::Linear;
            self.textures.insert(id, Texture { width, height, pixels: image.pixels().to_vec(), smooth });
            return;
        };
        let Some(texture) = self.textures.get_mut(&id) else { return };
        for (row, pixels) in image.pixels().chunks_exact(width.max(1)).enumerate() {
            let start = (y + row) * texture.width + x;
            texture.pixels[start..start + width].copy_from_slice(pixels);
        }
    }

    /// `scale` is the number of pixels per point.
    pub fn paint(&self, canvas: &mut Canvas, scale: f32, primitives: &[ClippedPrimitive]) {
        for primitive in primitives {
            let Primitive::Mesh(mesh) = &primitive.primitive else { continue };
            let Some(texture) = self.textures.get(&mesh.texture_id) else { continue };
            let edge = |v: f32, max: usize| (v * scale).round().clamp(0.0, max as f32) as usize;
            let clip = Clip {
                left: edge(primitive.clip_rect.min.x, canvas.width),
                top: edge(primitive.clip_rect.min.y, canvas.height),
                right: edge(primitive.clip_rect.max.x, canvas.width),
                bottom: edge(primitive.clip_rect.max.y, canvas.height),
            };
            if clip.left < clip.right && clip.top < clip.bottom {
                paint_mesh(canvas, &clip, scale, mesh, texture);
            }
        }
    }
}

struct Clip {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

fn paint_mesh(canvas: &mut Canvas, clip: &Clip, scale: f32, mesh: &Mesh, texture: &Texture) {
    for triangle in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = triangle.map(|i| &mesh.vertices[i as usize]);
        let points = [a, b, c].map(|v| (v.pos.x * scale, v.pos.y * scale));
        let source = Source::new([a, b, c], points, texture);
        fill(canvas, clip, points, &source);
    }
}

/// Visits the pixels whose centre lies inside of a triangle. Triangles that share an edge neither leave a
/// gap nor touch a pixel twice, because both calculate the edge in exactly the same way.
fn fill(canvas: &mut Canvas, clip: &Clip, points: [(f32, f32); 3], source: &Source) {
    let top = points.iter().fold(f32::MAX, |m, p| m.min(p.1));
    let bottom = points.iter().fold(f32::MIN, |m, p| m.max(p.1));
    let first = |v: f32| (v - 0.5).ceil().max(0.0) as usize;
    let edges = [(0, 1), (1, 2), (2, 0)].map(|(i, j)| {
        let (a, b) = (points[i], points[j]);
        if (a.1, a.0) <= (b.1, b.0) { (a, b) } else { (b, a) }
    });
    for y in first(top).max(clip.top)..first(bottom).min(clip.bottom) {
        let centre = y as f32 + 0.5;
        let (mut left, mut right) = (f32::MAX, f32::MIN);
        for ((x0, y0), (x1, y1)) in edges {
            if y0 <= centre && centre < y1 {
                let x = x0 + (centre - y0) * ((x1 - x0) / (y1 - y0));
                left = left.min(x);
                right = right.max(x);
            }
        }
        let (start, end) = (first(left).max(clip.left), first(right).min(clip.right));
        if start < end {
            let row = &mut canvas.pixels[y * canvas.width..][start..end];
            source.span(row, start as f32 + 0.5, centre);
        }
    }
}

/// A value that changes evenly across a triangle.
#[derive(Clone, Copy)]
struct Ramp {
    origin: f32,
    dx: f32,
    dy: f32,
}

impl Ramp {
    fn at(&self, x: f32, y: f32) -> f32 {
        self.origin + self.dx * x + self.dy * y
    }
}

/// What the pixels of a triangle look like.
enum Source<'a> {
    Flat(Color32),
    Shaded([Ramp; 4]),
    /// Text: one texture pixel for each pixel on the screen.
    Glyph {
        color: Color32,
        u: Ramp,
        v: Ramp,
        texture: &'a Texture,
    },
    Image {
        color: [Ramp; 4],
        u: Ramp,
        v: Ramp,
        texture: &'a Texture,
    },
}

impl<'a> Source<'a> {
    fn new(vertices: [&Vertex; 3], points: [(f32, f32); 3], texture: &'a Texture) -> Self {
        let [a, b, c] = vertices;
        let flat = a.color == b.color && b.color == c.color;
        if a.uv == b.uv && b.uv == c.uv {
            let texel = texture.nearest(a.uv.x * texture.width as f32, a.uv.y * texture.height as f32);
            return if flat {
                Source::Flat(multiply(a.color, texel))
            } else {
                let colors = [a, b, c].map(|v| multiply(v.color, texel));
                Source::Shaded(color_ramps(points, colors))
            };
        }
        let u = ramp(points, [a, b, c].map(|v| v.uv.x * texture.width as f32));
        let v = ramp(points, [a, b, c].map(|v| v.uv.y * texture.height as f32));
        let one = |r: f32| (r - 1.0).abs() < 0.001;
        if flat && ((one(u.dx) && one(v.dy)) || !texture.smooth) {
            return Source::Glyph { color: a.color, u, v, texture };
        }
        Source::Image { color: color_ramps(points, [a.color, b.color, c.color]), u, v, texture }
    }

    fn span(&self, row: &mut [u32], x: f32, y: f32) {
        match self {
            Source::Flat(color) if color.a() == 255 => row.fill(pack(*color)),
            Source::Flat(color) => {
                if *color != Color32::TRANSPARENT {
                    row.iter_mut().for_each(|p| blend(p, *color));
                }
            }
            Source::Shaded(ramps) => {
                for (i, p) in row.iter_mut().enumerate() {
                    blend(p, shade(ramps, x + i as f32, y));
                }
            }
            Source::Glyph { color, u, v, texture } => {
                let (mut tu, mut tv) = (u.at(x, y), v.at(x, y));
                for p in row {
                    let texel = texture.nearest(tu, tv);
                    if texel != Color32::TRANSPARENT {
                        blend(p, multiply(*color, texel));
                    }
                    tu += u.dx;
                    tv += v.dx;
                }
            }
            Source::Image { color, u, v, texture } => {
                for (i, p) in row.iter_mut().enumerate() {
                    let x = x + i as f32;
                    let texel = texture.smooth(u.at(x, y), v.at(x, y));
                    blend(p, multiply(shade(color, x, y), texel));
                }
            }
        }
    }
}

fn ramp(points: [(f32, f32); 3], values: [f32; 3]) -> Ramp {
    let [(x0, y0), (x1, y1), (x2, y2)] = points;
    let area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
    if area.abs() < 1e-9 {
        return Ramp { origin: values[0], dx: 0.0, dy: 0.0 };
    }
    let (d1, d2) = (values[1] - values[0], values[2] - values[0]);
    let dx = (d1 * (y2 - y0) - d2 * (y1 - y0)) / area;
    let dy = (d2 * (x1 - x0) - d1 * (x2 - x0)) / area;
    Ramp { origin: values[0] - dx * x0 - dy * y0, dx, dy }
}

fn color_ramps(points: [(f32, f32); 3], colors: [Color32; 3]) -> [Ramp; 4] {
    [0, 1, 2, 3].map(|i| ramp(points, colors.map(|c| f32::from(c.to_array()[i]))))
}

fn shade(ramps: &[Ramp; 4], x: f32, y: f32) -> Color32 {
    let [r, g, b, a] = ramps.map(|ramp| (ramp.at(x, y) + 0.5) as u8);
    Color32::from_rgba_premultiplied(r, g, b, a)
}

impl Texture {
    fn nearest(&self, u: f32, v: f32) -> Color32 {
        let x = (u as usize).min(self.width - 1);
        let y = (v as usize).min(self.height - 1);
        self.pixels[y * self.width + x]
    }

    /// Mixes the four neighbours.
    fn smooth(&self, u: f32, v: f32) -> Color32 {
        let (u, v) = ((u - 0.5).max(0.0), (v - 0.5).max(0.0));
        let (x, y) = ((u as usize).min(self.width - 1), (v as usize).min(self.height - 1));
        let (x2, y2) = ((x + 1).min(self.width - 1), (y + 1).min(self.height - 1));
        let (fx, fy) = (((u - x as f32) * 256.0) as u32, ((v - y as f32) * 256.0) as u32);
        let get = |x: usize, y: usize| self.pixels[y * self.width + x].to_array();
        let (a, b, c, d) = (get(x, y), get(x2, y), get(x, y2), get(x2, y2));
        let mix = |i: usize| {
            let top = u32::from(a[i]) * (256 - fx) + u32::from(b[i]) * fx;
            let bottom = u32::from(c[i]) * (256 - fx) + u32::from(d[i]) * fx;
            ((top * (256 - fy) + bottom * fy + (1 << 15)) >> 16) as u8
        };
        Color32::from_rgba_premultiplied(mix(0), mix(1), mix(2), mix(3))
    }
}

/// `a * b / 255`, correctly rounded.
fn scale(a: u32, b: u32) -> u32 {
    let t = a * b + 128;
    (t + (t >> 8)) >> 8
}

fn multiply(a: Color32, b: Color32) -> Color32 {
    if a == Color32::WHITE {
        return b;
    }
    if b == Color32::WHITE {
        return a;
    }
    let (a, b) = (a.to_array(), b.to_array());
    let [r, g, b, a] = [0, 1, 2, 3].map(|i| scale(a[i].into(), b[i].into()) as u8);
    Color32::from_rgba_premultiplied(r, g, b, a)
}

fn pack(c: Color32) -> u32 {
    u32::from(c.r()) << 16 | u32::from(c.g()) << 8 | u32::from(c.b())
}

/// Colours are premultiplied, so the new one is simply added to the rest of the old one.
fn blend(pixel: &mut u32, color: Color32) {
    let rest = 255 - u32::from(color.a());
    let old = *pixel;
    let mix = |new: u8, shift: u32| (u32::from(new) + scale(old >> shift & 255, rest)).min(255) << shift;
    *pixel = mix(color.r(), 16) | mix(color.g(), 8) | mix(color.b(), 0);
}

/// Shrinks an image so that every pixel is the average of the area it covers. Icons stay clear that way.
pub fn shrink(pixels: &[Color32], from: [usize; 2], to: [usize; 2]) -> Vec<Color32> {
    // One direction at a time; `step` is the distance between neighbours in that direction.
    fn pass(
        pixels: &[Color32],
        len: usize,
        new: usize,
        lines: usize,
        step: usize,
        line: usize,
    ) -> Vec<[f32; 4]> {
        let mut out = Vec::with_capacity(new * lines);
        let ratio = len as f32 / new as f32;
        for l in 0..lines {
            for i in 0..new {
                let (start, end) = (i as f32 * ratio, (i + 1) as f32 * ratio);
                let mut sum = [0.0; 4];
                for j in start as usize..(end.ceil() as usize).min(len) {
                    let weight = end.min(j as f32 + 1.0) - start.max(j as f32);
                    let color = pixels[l * line + j * step].to_array();
                    for k in 0..4 {
                        sum[k] += f32::from(color[k]) * weight;
                    }
                }
                out.push(sum.map(|s| s / ratio));
            }
        }
        out
    }
    let color = |c: &[f32; 4]| {
        let [r, g, b, a] = c.map(|v| (v + 0.5) as u8);
        Color32::from_rgba_premultiplied(r, g, b, a)
    };
    let [width, height] = from;
    let [new_width, new_height] = to.map(|v| v.max(1));
    let rows: Vec<Color32> = pass(pixels, width, new_width, height, 1, width).iter().map(color).collect();
    let columns = pass(&rows, height, new_height, new_width, new_width, 1);
    (0..new_width * new_height).map(|i| color(&columns[i % new_width * new_height + i / new_width])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, pos2};

    const WHITE: Texture = Texture { width: 1, height: 1, pixels: Vec::new(), smooth: true };

    fn paint(size: usize, corners: &[(f32, f32)], color: Color32) -> Vec<u32> {
        let mut mesh = Mesh::default();
        for &(x, y) in corners {
            mesh.vertices.push(Vertex { pos: pos2(x, y), uv: Pos2::ZERO, color });
        }
        for i in 1..corners.len() as u32 - 1 {
            mesh.indices.extend([0, i, i + 1]);
        }
        let mut pixels = vec![0; size * size];
        let clip = Clip { left: 0, top: 0, right: size, bottom: size };
        let texture = Texture { pixels: vec![Color32::WHITE], ..WHITE };
        paint_mesh(
            &mut Canvas { pixels: &mut pixels, width: size, height: size },
            &clip,
            1.0,
            &mesh,
            &texture,
        );
        pixels
    }

    #[test]
    fn shared_edges_have_no_gaps_and_no_overlaps() {
        let half = Color32::from_rgba_premultiplied(100, 0, 0, 128);
        // Rotated in many ways, a polygon always has the same even colour inside.
        for step in 0..60 {
            let turn = |i: usize| {
                let angle = step as f32 * 0.021 + i as f32 * std::f32::consts::TAU / 7.0;
                (20.0 + 15.3 * angle.cos(), 20.0 + 15.3 * angle.sin())
            };
            let corners: Vec<_> = (0..7).map(turn).collect();
            let pixels = paint(40, &corners, half);
            for (i, pixel) in pixels.iter().enumerate() {
                let (x, y) = ((i % 40) as f32 - 19.5, (i / 40) as f32 - 19.5);
                if x.hypot(y) < 13.0 {
                    assert_eq!(*pixel, 100 << 16, "step {step} at {x}/{y}");
                }
            }
        }
    }

    #[test]
    fn rectangles_cover_exactly_their_pixels() {
        let pixels = paint(8, &[(2.0, 1.0), (6.0, 1.0), (6.0, 4.0), (2.0, 4.0)], Color32::WHITE);
        let count = pixels.iter().filter(|p| **p == 0x00ff_ffff).count();
        assert_eq!(count, 12);
        assert_eq!((pixels[8 + 2], pixels[8 + 6], pixels[4 * 8 + 2]), (0x00ff_ffff, 0, 0));
    }

    #[test]
    fn shrinking_keeps_the_average() {
        let pixels: Vec<Color32> =
            (0..64).map(|i| if (i / 8 + i) % 2 == 0 { Color32::WHITE } else { Color32::BLACK }).collect();
        for c in shrink(&pixels, [8, 8], [4, 2]) {
            assert!((126..=129).contains(&c.r()), "{c:?}");
        }
        let gradient: Vec<Color32> = (0..12).map(|i| Color32::from_gray(i * 10)).collect();
        let small = shrink(&gradient, [4, 3], [2, 3]);
        assert_eq!(small.iter().map(|c| c.r()).collect::<Vec<_>>(), [5, 25, 45, 65, 85, 105]);
    }
}
