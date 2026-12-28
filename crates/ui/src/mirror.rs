//! Languages that are written from right to left expect the whole interface to be mirrored: the overview on
//! the right, buttons on the left, boxes to tick on the right of their text. Instead of building every page
//! twice, the interface is laid out from left to right as always, mirrored when it is drawn, and the mouse is
//! mirrored back. Letters stay as they are; only the place of each text changes.
//!
//! Some things must not be turned around inside, such as a text field with a path, code, or the picture of
//! another window. A [`mark`] before painting them and [`Mark::keep`] afterwards moves them to their mirrored
//! place as they are.

use egui::{
    Context, Event, FullOutput, Id, Key, LayerId, Pos2, RawInput, Rect, Shape, TextureId, Ui, accesskit,
    epaint::{ClippedShape, text::right_to_left_interface, text::set_right_to_left_interface},
    layers::ShapeIdx,
    pos2, vec2,
};

#[derive(Clone, Default)]
struct State {
    on: bool,
    /// Areas that are moved as they are, with their layer: those of the pass that is being built ...
    kept: Vec<(LayerId, Rect)>,
    /// ... and those of the picture on the screen, which the mouse points at.
    shown: Vec<(LayerId, Rect)>,
    /// The kept area in which a button of the mouse went down. Dragging stays in it.
    held: Option<Rect>,
}

fn id() -> Id {
    Id::unique("installwerk mirror")
}

fn state(ctx: &Context) -> State {
    ctx.data_mut(|d| d.get_temp::<State>(id())).unwrap_or_default()
}

fn change(ctx: &Context, change: impl FnOnce(&mut State)) {
    ctx.data_mut(|d| change(d.get_temp_mut_or_default::<State>(id())));
}

/// Sets whether the interface of this window reads from right to left. Call it at the start of every pass.
pub fn set(ctx: &Context, right_to_left: bool) {
    change(ctx, |state| state.on = right_to_left);
    set_right_to_left_interface(right_to_left);
}

pub fn is_right_to_left(ctx: &Context) -> bool {
    state(ctx).on
}

/// Where something inside of a kept area has to be anchored, such as a hint, so that it appears next to what
/// it belongs to: hints are mirrored like the rest of the window, but the kept area is not.
pub fn anchor_in_kept(ctx: &Context, area: Rect, part: Rect) -> Rect {
    if is_right_to_left(ctx) { flip(part, area.min.x + area.max.x) } else { part }
}

/// Where something that stays as it is inside begins to be painted.
#[must_use = "call `keep` after painting"]
pub struct Mark {
    layer: LayerId,
    first: usize,
}

fn painted(ctx: &Context, layer: LayerId) -> usize {
    ctx.graphics(|g| g.get(layer).map_or(0, |list| list.next_idx().0))
}

/// Call this before painting something that must not be turned around inside.
pub fn mark(ui: &Ui) -> Mark {
    let layer = ui.layer_id();
    Mark { layer, first: painted(ui.ctx(), layer) }
}

impl Mark {
    /// Keeps the inside of everything that was painted since the mark; only `area` as a whole goes to its
    /// mirrored place.
    pub fn keep(self, ui: &Ui, area: Rect) {
        let ctx = ui.ctx();
        change(ctx, |state| state.kept.push((self.layer, area)));
        if !is_right_to_left(ctx) {
            return;
        }
        // Mirrored within the area now, and with the whole window later, is moved and nothing else.
        let axis = area.min.x + area.max.x;
        let last = painted(ctx, self.layer);
        ctx.graphics_mut(|g| {
            let list = g.entry(self.layer);
            for i in self.first..last {
                list.mutate_shape(ShapeIdx(i), |clipped| mirror_clipped(clipped, axis));
            }
        });
    }
}

/// One pass of the interface, with the input and the drawing mirrored where the language needs it.
pub fn run(ctx: &Context, mut input: RawInput, ui: impl FnMut(&mut Ui)) -> FullOutput {
    let screen = input.screen_rect.unwrap_or_else(|| ctx.viewport_rect());
    let axis = screen.left() + screen.right();
    mirror_input(ctx, &mut input, axis);
    change(ctx, |state| state.shown = std::mem::take(&mut state.kept));
    // The preview of the Studio runs a pass of its own inside of a pass.
    let before = right_to_left_interface();
    set_right_to_left_interface(is_right_to_left(ctx));
    let mut output = ctx.run_ui(input, ui);
    set_right_to_left_interface(before);
    mirror_output(ctx, &mut output, axis);
    output
}

/// How far a kept area moves.
fn shift(area: Rect, axis: f32) -> f32 {
    axis - area.max.x - area.min.x
}

fn flip(area: Rect, axis: f32) -> Rect {
    Rect::from_x_y_ranges(axis - area.max.x..=axis - area.min.x, area.y_range())
}

/// The kept area of the topmost layer that is shown at this place of the screen.
fn kept_at(ctx: &Context, state: &State, on_screen: Pos2, axis: f32) -> Option<Rect> {
    let layer = ctx.layer_id_at(pos2(axis - on_screen.x, on_screen.y)).unwrap_or_else(LayerId::background);
    let found = state.shown.iter().find(|(l, area)| *l == layer && flip(*area, axis).contains(on_screen));
    found.map(|(_, area)| *area)
}

fn mirror_input(ctx: &Context, input: &mut RawInput, axis: f32) {
    let state = state(ctx);
    if !state.on {
        return;
    }
    let mut held = state.held;
    let typing = ctx.text_edit_focused();
    // Where the mouse points in the interface as it was laid out.
    let place = |held: Option<Rect>, p: Pos2| match held.or_else(|| kept_at(ctx, &state, p, axis)) {
        Some(area) => p - vec2(shift(area, axis), 0.0),
        None => pos2(axis - p.x, p.y),
    };
    for event in &mut input.events {
        match event {
            Event::PointerMoved(pos) => *pos = place(held, *pos),
            Event::PointerButton { pos, pressed, .. } => {
                if *pressed {
                    held = kept_at(ctx, &state, *pos, axis);
                }
                *pos = place(held, *pos);
                if !*pressed {
                    held = None;
                }
            }
            Event::Touch { pos, .. } => *pos = place(held, *pos),
            Event::MouseWheel { delta, .. } => delta.x = -delta.x,
            Event::MouseMoved(delta) => delta.x = -delta.x,
            // Text fields know which way their text goes. Everything else is mirrored.
            Event::Key { key, physical_key, .. } if !typing => {
                let other = |key: Key| match key {
                    Key::ArrowLeft => Key::ArrowRight,
                    Key::ArrowRight => Key::ArrowLeft,
                    key => key,
                };
                *key = other(*key);
                *physical_key = physical_key.map(other);
            }
            _ => {}
        }
    }
    change(ctx, |state| state.held = held);
}

fn mirror_output(ctx: &Context, output: &mut FullOutput, axis: f32) {
    let state = state(ctx);
    if !state.on {
        return;
    }
    output.shapes.iter_mut().for_each(|clipped| mirror_clipped(clipped, axis));
    // Whatever lies inside of a kept area moves along with it.
    let place = |rect: Rect| {
        let area = state.kept.iter().find(|(_, area)| area.expand(1.5).contains_rect(rect));
        match area {
            Some((_, area)) => rect.translate(vec2(shift(*area, axis), 0.0)),
            None => flip(rect, axis),
        }
    };
    if let Some(ime) = &mut output.platform_output.ime {
        ime.rect = place(ime.rect);
        ime.cursor_rect = place(ime.cursor_rect);
    }
    // Screen readers show where each control is.
    if let Some(update) = &mut output.platform_output.accesskit_update {
        for (_, node) in &mut update.nodes {
            let Some(bounds) = node.bounds() else { continue };
            let rect = Rect::from_min_max(
                pos2(bounds.x0 as f32, bounds.y0 as f32),
                pos2(bounds.x1 as f32, bounds.y1 as f32),
            );
            let rect = place(rect);
            node.set_bounds(accesskit::Rect { x0: rect.min.x.into(), x1: rect.max.x.into(), ..bounds });
        }
    }
}

fn mirror_clipped(clipped: &mut ClippedShape, axis: f32) {
    clipped.clip_rect = flip(clipped.clip_rect, axis);
    clipped.transform_after_tessellation.translation.x *= -1.0;
    mirror_shape(&mut clipped.shape, axis);
}

fn mirror_shape(shape: &mut Shape, axis: f32) {
    let point = |p: &mut Pos2| p.x = axis - p.x;
    match shape {
        Shape::Noop | Shape::Callback(_) => {}
        Shape::Vec(shapes) => shapes.iter_mut().for_each(|s| mirror_shape(s, axis)),
        Shape::Circle(circle) => point(&mut circle.center),
        Shape::Ellipse(ellipse) => {
            point(&mut ellipse.center);
            ellipse.angle = -ellipse.angle;
        }
        Shape::LineSegment { points, .. } => points.iter_mut().for_each(point),
        Shape::Path(path) => {
            path.points.iter_mut().for_each(point);
            // Filled paths are smoothed towards the outside, which depends on their direction.
            path.points.reverse();
        }
        // The samples of a band have to stay in the order from left to right.
        Shape::Band(band) => {
            band.points.iter_mut().for_each(|p| p.x = axis - p.x);
            band.points.reverse();
            band.angle = -band.angle;
        }
        Shape::Clear(area) => *area = flip(*area, axis),
        Shape::Rect(rect) => {
            rect.rect = flip(rect.rect, axis);
            let corners = &mut rect.corner_radius;
            std::mem::swap(&mut corners.nw, &mut corners.ne);
            std::mem::swap(&mut corners.sw, &mut corners.se);
            rect.angle = -rect.angle;
        }
        // The letters of a text stay as they are; the text as a whole changes its place.
        Shape::Text(text) => {
            let size = text.galley.rect;
            text.pos.x = axis - text.pos.x - size.min.x - size.max.x;
            text.angle = -text.angle;
        }
        Shape::Mesh(mesh) if mesh.texture_id != TextureId::default() => {
            // A picture keeps its inside.
            let bounds = mesh.calc_bounds();
            let dx = shift(bounds, axis);
            std::sync::Arc::make_mut(mesh).translate(vec2(dx, 0.0));
        }
        Shape::Mesh(mesh) => {
            std::sync::Arc::make_mut(mesh).vertices.iter_mut().for_each(|v| point(&mut v.pos));
        }
        Shape::QuadraticBezier(curve) => curve.points.iter_mut().for_each(point),
        Shape::CubicBezier(curve) => curve.points.iter_mut().for_each(point),
    }
}
