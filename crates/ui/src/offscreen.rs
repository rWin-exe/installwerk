//! Draws without a window: for tests and for pictures in the documentation.

use crate::raster::{Canvas, Renderer};
use egui::{Context, Event, RawInput, Rect, Theme, Ui, Vec2, ViewportId};

pub struct Offscreen {
    pub ctx: Context,
    renderer: Renderer,
    size: Vec2,
    scale: f32,
    time: f64,
    pixels: Vec<u32>,
}

impl Offscreen {
    pub fn new(size: Vec2, scale: f32, theme: Theme) -> Self {
        let ctx = Context::default();
        ctx.set_theme(theme);
        let pixels = vec![0; Self::resolution(size, scale).iter().product()];
        Offscreen { ctx, renderer: Renderer::default(), size, scale, time: 0.0, pixels }
    }

    fn resolution(size: Vec2, scale: f32) -> [usize; 2] {
        [(size.x * scale).round() as usize, (size.y * scale).round() as usize]
    }

    /// One frame with the given input.
    pub fn frame(&mut self, events: Vec<Event>, ui: &mut dyn FnMut(&mut Ui)) -> egui::PlatformOutput {
        self.time += 1.0 / 30.0;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Default::default(), self.size)),
            time: Some(self.time),
            events,
            focused: true,
            ..Default::default()
        };
        input.viewports.entry(ViewportId::ROOT).or_default().native_pixels_per_point = Some(self.scale);
        let mut output = self.ctx.run_ui(input, |root| ui(root));
        self.renderer.update(&mut output.textures_delta);
        let primitives = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let [width, height] = Self::resolution(self.size, self.scale);
        self.pixels.fill(0);
        self.renderer.paint(
            &mut Canvas { pixels: &mut self.pixels, width, height },
            output.pixels_per_point,
            &primitives,
        );
        self.renderer.free(output.textures_delta);
        output.platform_output
    }

    /// Draws until all animations have come to rest.
    pub fn settle(&mut self, ui: &mut dyn FnMut(&mut Ui)) {
        for _ in 0..20 {
            self.frame(Vec::new(), ui);
        }
    }

    /// Width, height and RGB pixels of the last frame.
    pub fn image(&self) -> (u32, u32, Vec<u8>) {
        let [width, height] = Self::resolution(self.size, self.scale);
        let rgb = self.pixels.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
        (width as u32, height as u32, rgb)
    }
}
