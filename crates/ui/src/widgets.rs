//! The controls of the wizard. All of them work with mouse, keyboard and screen reader.

use crate::{
    fonts::{bold, regular},
    icons::{self, Icon},
    mirror,
    theme::{RADIUS, palette},
};
use egui::{
    Align, Align2, Color32, Context, CornerRadius, CursorIcon, FontId, Id, Label, Layout, Margin, Rect,
    Response, RichText, Role, Sense, Stroke, StrokeKind, TextEdit, TextWrapMode, Ui, UiBuilder, Vec2,
    WidgetInfo, WidgetText,
    accesskit::{AriaCurrent, Invalid, Live},
    pos2, vec2,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The one thing most people want to do next. In a dialog, it has the focus at first.
    Primary,
    Secondary,
    /// For actions that delete something.
    Danger,
}

pub const BUTTON_HEIGHT: f32 = 36.0;

/// The focus frame helps when working with the keyboard and disturbs when working with the mouse.
fn keyboard_in_use(ctx: &Context) -> bool {
    let id = Id::unique("keyboard in use");
    let (key, pointer) = ctx.input(|i| {
        let key = i.events.iter().any(|e| {
            use egui::{Event, Key};
            matches!(
                e,
                Event::Key {
                    key: Key::Tab | Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight,
                    pressed: true,
                    ..
                }
            )
        });
        (key, i.pointer.any_pressed())
    });
    if key || pointer {
        ctx.data_mut(|d| d.insert_temp(id, key));
    }
    ctx.data(|d| d.get_temp(id)).unwrap_or(false)
}

/// Shows which control has the focus, but only to people who use the keyboard.
pub fn focus_frame(ui: &Ui, response: &Response, rect: Rect, radius: u8) {
    if response.has_focus() && keyboard_in_use(ui.ctx()) {
        let stroke = Stroke::new(2.0, palette(ui.ctx()).accent_text);
        ui.painter().rect_stroke(
            rect.expand(3.0),
            CornerRadius::same(radius + 3),
            stroke,
            StrokeKind::Middle,
        );
    }
}

/// Lets screen readers say a text as soon as it appears or changes, no matter where people are.
pub fn announce(response: &Response) {
    response.ctx.accesskit_node_builder(response.id, |node| node.set_live(Live::Polite));
}

/// Adds an explanation to a control. Screen readers say it after the name.
pub fn describe(response: &Response, text: &str) {
    if !text.is_empty() {
        response.ctx.accesskit_node_builder(response.id, |node| node.set_description(text));
    }
}

/// Tells screen readers that some controls belong together, and what they are about.
pub fn group<R>(ui: &mut Ui, role: Role, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
            node.set_role(role);
            if !name.is_empty() {
                node.set_label(name);
            }
        });
        add(ui)
    })
    .inner
}

pub fn button(ui: &mut Ui, kind: Kind, text: &str) -> Response {
    let p = palette(ui.ctx());
    let enabled = ui.is_enabled();
    let font = if kind == Kind::Secondary { regular(14.0) } else { bold(14.0) };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    let size = vec2(button_width(ui, kind, text), BUTTON_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
    if kind == Kind::Primary && enabled {
        focus_in_dialog(ui, &response);
    }

    let hover = ui.ctx().animate_bool(response.id, response.hovered() && enabled);
    let (fill, hovered, color) = match kind {
        Kind::Primary => (p.accent, p.accent_hover, p.on_accent),
        Kind::Secondary => (p.button, p.button_hover, p.text),
        Kind::Danger => (
            p.danger,
            p.danger.lerp_to_gamma(p.text, 0.15),
            if p.dark { p.background } else { Color32::WHITE },
        ),
    };
    let mut fill = fill.lerp_to_gamma(hovered, hover);
    let mut color = color;
    if !enabled {
        fill = p.button;
        color = p.muted;
    }
    let pressed = response.is_pointer_button_down_on() && enabled;
    let rect_now = if pressed { rect.shrink(0.75) } else { rect };
    ui.painter().rect_filled(rect_now, RADIUS, fill);
    if kind == Kind::Secondary {
        ui.painter().rect_stroke(rect_now, RADIUS, Stroke::new(1.0, p.line), StrokeKind::Inside);
    }
    ui.painter().galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, color);
    focus_frame(ui, &response, rect, RADIUS);
    if enabled { response.on_hover_cursor(CursorIcon::PointingHand) } else { response }
}

/// Width that [`button`] needs for a text.
pub fn button_width(ui: &Ui, kind: Kind, text: &str) -> f32 {
    let font = if kind == Kind::Secondary { regular(14.0) } else { bold(14.0) };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    (galley.size().x + 36.0).max(100.0)
}

pub fn link_width(ui: &Ui, text: &str) -> f32 {
    ui.painter().layout_no_wrap(text.to_owned(), regular(14.0), Color32::PLACEHOLDER).size().x
}

/// Text that reacts to clicks, for things that are rarely needed.
pub fn link(ui: &mut Ui, text: &str) -> Response {
    let p = palette(ui.ctx());
    let galley = ui.painter().layout_no_wrap(text.to_owned(), regular(14.0), p.accent_text);
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(0.0, 6.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Link, true, text));
    let origin = rect.left_center() - vec2(0.0, galley.size().y / 2.0);
    let width = galley.size().x;
    ui.painter().galley(origin, galley, p.accent_text);
    if response.hovered() || response.has_focus() {
        let y = rect.bottom() - 3.0;
        ui.painter().hline(rect.left()..=rect.left() + width, y, Stroke::new(1.0, p.accent_text));
    }
    focus_frame(ui, &response, rect, 2);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A title that screen readers recognise as one.
pub fn title(ui: &mut Ui, text: &str, size: f32) -> Response {
    let label = ui.add(Label::new(rich(text, bold(size), palette(ui.ctx()).text)).wrap());
    label.widget_info(|| WidgetInfo::labeled(Role::Heading, true, text));
    label
}

/// Heading of a page with an explanation below.
pub fn heading(ui: &mut Ui, title: &str, text: &str) {
    ui.spacing_mut().item_spacing.y = 6.0;
    let label = ui.add(Label::new(RichText::new(title).font(bold(24.0)).line_height(Some(30.0))).wrap());
    label.widget_info(|| WidgetInfo::labeled(Role::Heading, true, title));
    announce(&label);
    if !text.is_empty() {
        paragraph(ui, text);
    }
    ui.add_space(12.0);
}

/// Explaining text.
pub fn paragraph(ui: &mut Ui, text: &str) -> Response {
    let color = palette(ui.ctx()).muted;
    ui.add(Label::new(RichText::new(text).font(regular(14.0)).color(color).line_height(Some(21.0))).wrap())
}

pub fn small(ui: &mut Ui, text: &str, color: Color32) -> Response {
    ui.add(Label::new(RichText::new(text).font(regular(12.5)).color(color)).wrap())
}

/// A row that can be ticked. The whole row reacts to clicks.
pub struct Check<'a> {
    pub label: &'a str,
    pub description: &'a str,
    /// Short text at the right, for example a size.
    pub note: &'a str,
    pub enabled: bool,
}

pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: &str) -> Response {
    check(ui, checked, Check { label, description: "", note: "", enabled: true })
}

pub fn check(ui: &mut Ui, checked: &mut bool, row: Check) -> Response {
    const BOX: f32 = 18.0;
    const INDENT: f32 = BOX + 12.0;
    const PAD: Vec2 = vec2(10.0, 7.0);
    let p = palette(ui.ctx());
    let width = ui.available_width();
    let layout = |text: &str, font: FontId, color, width: f32| {
        ui.painter().layout(text.to_owned(), font, color, width)
    };
    let note = layout(row.note, regular(13.0), p.muted, 200.0);
    let space = width - INDENT - PAD.x * 2.0 - if row.note.is_empty() { 0.0 } else { note.size().x + 12.0 };
    let label = layout(row.label, regular(14.0), p.text, space);
    let description =
        (!row.description.is_empty()).then(|| layout(row.description, regular(12.5), p.muted, space));
    let text_height = label.size().y + description.as_ref().map_or(0.0, |d| d.size().y + 3.0);
    // Rows line up with other content although they have a margin for the highlight.
    let size = vec2(width, text_height.max(BOX) + PAD.y * 2.0);
    let sense = if row.enabled { Sense::click() } else { Sense::hover() };
    let (rect, mut response) = ui.allocate_exact_size(size, sense);
    if response.clicked() && row.enabled {
        *checked = !*checked;
        response.mark_changed();
    }
    let state = *checked;
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, row.enabled, state, row.label));
    let about = [row.description, row.note].into_iter().filter(|text| !text.is_empty());
    describe(&response, &about.collect::<Vec<_>>().join(" · "));

    let painter = ui.painter();
    let highlight = ui.ctx().animate_bool(response.id.with("hover"), response.hovered() && row.enabled);
    painter.rect_filled(rect, RADIUS, p.side.gamma_multiply(highlight));
    let inner = rect.shrink2(PAD);
    let square =
        Rect::from_min_size(pos2(inner.left(), inner.top() + (label.size().y - BOX) / 2.0), Vec2::splat(BOX));
    let on = ui.ctx().animate_bool(response.id, state);
    let dim = |c: Color32| if row.enabled { c } else { c.gamma_multiply(0.5) };
    painter.rect(square, 5.0, p.field, Stroke::new(1.5, p.field_line), StrokeKind::Inside);
    painter.rect_filled(square, 5.0, dim(p.accent.gamma_multiply(on)));
    if on > 0.0 {
        icons::paint(painter, Icon::Check, square.shrink(1.5), dim(p.on_accent.gamma_multiply(on)));
    }
    let origin = pos2(inner.left() + INDENT, inner.top());
    let label_height = label.size().y;
    painter.galley(origin, label, p.text);
    if let Some(d) = description {
        painter.galley(origin + vec2(0.0, label_height + 3.0), d, p.muted);
    }
    painter.galley(pos2(inner.right() - note.size().x, inner.top() + 1.0), note, p.muted);
    focus_frame(ui, &response, rect.shrink(3.0), RADIUS);
    if row.enabled { response.on_hover_cursor(CursorIcon::PointingHand) } else { response }
}

/// A large choice with icon and explanation.
pub fn card(ui: &mut Ui, selected: Option<bool>, icon: Icon, title: &str, text: &str) -> Response {
    const PAD: Vec2 = vec2(16.0, 13.0);
    const ICON: f32 = 24.0;
    let p = palette(ui.ctx());
    let width = ui.available_width();
    let left = PAD.x + ICON + 14.0;
    let space = width - left - PAD.x - 26.0;
    let title_galley = ui.painter().layout(title.to_owned(), bold(14.0), p.text, space);
    let text_galley = ui.painter().layout(text.to_owned(), regular(13.0), p.muted, space);
    let height = title_galley.size().y + 3.0 + text_galley.size().y;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height + PAD.y * 2.0), Sense::click());
    let kind = if selected.is_some() { Role::RadioButton } else { Role::Button };
    response.widget_info(|| match selected {
        Some(on) => WidgetInfo::selected(kind, true, on, title),
        None => WidgetInfo::labeled(kind, true, title),
    });
    describe(&response, text);

    let on = ui.ctx().animate_bool(response.id, selected == Some(true));
    let hover = ui.ctx().animate_bool(response.id.with("hover"), response.hovered());
    let painter = ui.painter();
    let fill = p.background.lerp_to_gamma(p.side, hover).lerp_to_gamma(p.accent_soft, on);
    let line = p.line.lerp_to_gamma(p.field_line, hover).lerp_to_gamma(p.accent, on);
    painter.rect(rect, 10.0, fill, Stroke::new(1.0 + on * 0.75, line), StrokeKind::Inside);
    let icon_rect =
        Rect::from_center_size(pos2(rect.left() + PAD.x + ICON / 2.0, rect.center().y), Vec2::splat(ICON));
    icons::paint(painter, icon, icon_rect, p.muted.lerp_to_gamma(p.accent_text, on.max(hover)));
    let origin = pos2(rect.left() + left, rect.top() + PAD.y);
    let title_height = title_galley.size().y;
    painter.galley(origin, title_galley, p.text);
    painter.galley(origin + vec2(0.0, title_height + 3.0), text_galley, p.muted);
    if selected.is_some() {
        let center = pos2(rect.right() - PAD.x - 8.0, rect.center().y);
        painter.circle(center, 8.0, p.field, Stroke::new(1.5, p.field_line.lerp_to_gamma(p.accent, on)));
        painter.circle_filled(center, 4.5 * on, p.accent);
    }
    focus_frame(ui, &response, rect, 10);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// One of a few alternatives that exclude each other.
pub fn radio(ui: &mut Ui, selected: bool, label: &str) -> Response {
    let p = palette(ui.ctx());
    let space = ui.available_width() - 40.0;
    let galley = ui.painter().layout(label.to_owned(), regular(14.0), p.text, space);
    let size = vec2(ui.available_width(), galley.size().y + 12.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, label));
    let on = ui.ctx().animate_bool(response.id, selected);
    let hover = ui.ctx().animate_bool(response.id.with("hover"), response.hovered());
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS, p.side.gamma_multiply(hover));
    let center = pos2(rect.left() + 12.0, rect.top() + 6.0 + galley.size().y.min(20.0) / 2.0);
    painter.circle(center, 8.5, p.field, Stroke::new(1.5, p.field_line.lerp_to_gamma(p.accent, on)));
    painter.circle_filled(center, 4.5 * on, p.accent);
    painter.galley(rect.min + vec2(30.0, 6.0), galley, p.text);
    focus_frame(ui, &response, rect.shrink(1.0), RADIUS);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Single-line text field.
#[derive(Default)]
pub struct Field<'a> {
    pub label: &'a str,
    pub width: f32,
    /// The contents are not acceptable.
    pub wrong: bool,
    /// An explanation or the problem with the contents, for screen readers. Others see it next to the field.
    pub about: &'a str,
    /// Shown as long as the field is empty.
    pub hint: &'a str,
    /// Only dots are shown.
    pub secret: bool,
    /// A name of its own keeps the focus even if other things appear above the field.
    pub id: Option<Id>,
}

pub fn text_field(ui: &mut Ui, text: &mut String, field: Field) -> Response {
    let p = palette(ui.ctx());
    let id = field.id.unwrap_or_else(|| ui.next_auto_id().with("field"));
    let focused = ui.memory(|m| m.has_focus(id));
    let line = if field.wrong {
        p.danger
    } else if focused {
        p.accent
    } else {
        p.field_line
    };
    let frame = egui::Frame::new()
        .fill(p.field)
        .stroke(Stroke::new(if focused || field.wrong { 1.5 } else { 1.0 }, line))
        .corner_radius(RADIUS)
        .inner_margin(Margin::symmetric(12, 9));
    let hint = RichText::new(field.hint).font(regular(14.0)).color(p.muted);
    let edit = TextEdit::singleline(text)
        .id(id)
        .font(regular(14.0))
        .hint_text(hint)
        .password(field.secret)
        .frame(frame)
        .align(if mirror::is_right_to_left(ui.ctx()) { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER })
        .desired_width(field.width);
    // What is typed must not be turned around.
    let mark = mirror::mark(ui);
    let response = ui.add(edit);
    mark.keep(ui, response.rect);
    response.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, field.label));
    describe(&response, field.about);
    if field.wrong {
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_invalid(Invalid::True));
    }
    response
}

/// `fraction` from 0 to 1; without a value the bar only shows that something is going on.
pub fn progress(ui: &mut Ui, fraction: Option<f32>, label: &str) -> Response {
    let p = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
    let value = fraction.map(f64::from);
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ProgressIndicator, true, label);
        info.value = value.map(|v| v * 100.0);
        info
    });
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, p.button_hover);
    match fraction {
        Some(f) => {
            let f = ui.ctx().animate_value_with_time(response.id, f.clamp(0.0, 1.0), 0.15);
            let width = (rect.width() * f).max(if f > 0.0 { 8.0 } else { 0.0 });
            painter.rect_filled(Rect::from_min_size(rect.min, vec2(width, 8.0)), 4.0, p.accent);
        }
        None => {
            let time = ui.input(|i| i.time) as f32;
            let width = rect.width() * 0.3;
            let x = rect.left() - width + (time * 0.6).fract() * (rect.width() + width);
            painter.rect_filled(Rect::from_min_size(pos2(x, rect.top()), vec2(width, 8.0)), 4.0, p.accent);
            ui.ctx().request_repaint();
        }
    }
    response
}

/// Small button that shows the current value and opens a list. The icon says to others what `name` says to screen
/// readers.
pub fn menu<'a>(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    current: &str,
    items: &[(&'a str, &str)],
) -> Option<&'a str> {
    let p = palette(ui.ctx());
    let galley = ui.painter().layout_no_wrap(current.to_owned(), regular(13.0), Color32::PLACEHOLDER);
    let size = vec2(galley.size().x + 60.0, 30.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, true, name);
        info.current_text_value = Some(current.to_owned());
        info
    });
    let hover = ui.ctx().animate_bool(response.id, response.hovered());
    ui.painter().rect_filled(rect, RADIUS, p.button_hover.gamma_multiply(hover));
    let square = |x: f32, size: f32| Rect::from_center_size(pos2(x, rect.center().y), Vec2::splat(size));
    icons::paint(ui.painter(), icon, square(rect.left() + 17.0, 16.0), p.muted);
    icons::paint(ui.painter(), Icon::Down, square(rect.right() - 14.0, 14.0), p.muted);
    let color = p.muted.lerp_to_gamma(p.text, hover);
    let origin = pos2(rect.left() + 32.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley_with_override_text_color(origin, galley, color);
    focus_frame(ui, &response, rect, RADIUS);

    let mut chosen = None;
    egui::Popup::menu(&response).show(|ui| {
        ui.set_min_width(rect.width().max(150.0));
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                for (value, name) in items {
                    if ui.selectable_label(*name == current, *name).clicked() {
                        chosen = Some(*value);
                    }
                }
            });
        });
    });
    response.on_hover_cursor(CursorIcon::PointingHand);
    chosen
}

/// One entry in the overview of all steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    Done,
    /// It was tried, but did not work or was stopped.
    Failed,
    Current,
    Later,
}

pub fn step(ui: &mut Ui, text: &str, state: StepState, last: bool) {
    const HEIGHT: f32 = 34.0;
    let p = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    let current = state == StepState::Current;
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    if current {
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_aria_current(AriaCurrent::Step));
    }
    let painter = ui.painter();
    let center = pos2(rect.left() + 9.0, rect.top() + 11.0);
    if !last {
        let color = if state == StepState::Done { p.accent } else { p.field_line };
        painter.vline(center.x, center.y + 11.0..=center.y + HEIGHT - 11.0, Stroke::new(1.5, color));
    }
    let amount = ui.ctx().animate_bool(response.id, state != StepState::Later);
    let color = if state == StepState::Failed { p.danger } else { p.accent };
    let line = p.field_line.lerp_to_gamma(color, amount);
    painter.circle(center, 8.0, p.side.lerp_to_gamma(color, amount), Stroke::new(1.5, line));
    let mark = |icon, color| {
        icons::paint(painter, icon, Rect::from_center_size(center, Vec2::splat(13.0)), color);
    };
    match state {
        StepState::Done => mark(Icon::Check, p.on_accent),
        StepState::Failed => mark(Icon::Cross, if p.dark { p.background } else { Color32::WHITE }),
        StepState::Current => {
            painter.circle_filled(center, 3.0, p.on_accent);
        }
        StepState::Later => {}
    }
    let (font, color) = match state {
        StepState::Current => (bold(13.5), p.text),
        StepState::Done | StepState::Failed => (regular(13.5), p.text),
        StepState::Later => (regular(13.5), p.muted),
    };
    let galley = painter.layout(text.to_owned(), font, color, rect.width() - 28.0);
    painter.galley(pos2(rect.left() + 28.0, center.y - galley.size().y / 2.0), galley, color);
}

/// Places content into a fixed part of the window.
pub fn area<R>(ui: &mut Ui, rect: Rect, layout: Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(rect).layout(layout), |ui| {
        ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
        add(ui)
    })
    .inner
}

/// The dialog that is in front of everything else.
#[derive(Clone, Copy)]
struct Dialog {
    id: Id,
    /// When it was there for the last time.
    last: u64,
    /// Whether one of its controls has got the focus.
    entered: bool,
    /// The control that had the focus before.
    opener: Option<Id>,
}

impl Dialog {
    fn key() -> Id {
        Id::unique("dialog")
    }

    fn get(ctx: &Context) -> Option<Dialog> {
        ctx.data(|d| d.get_temp(Dialog::key()))
    }

    fn set(self, ctx: &Context) {
        ctx.data_mut(|d| d.insert_temp(Dialog::key(), self));
    }
}

/// Gives the focus to a control of a dialog, as long as nothing else there has it. The first one that asks gets it.
pub fn focus_in_dialog(ui: &Ui, response: &Response) {
    let (front, focused) = ui.memory(|m| (m.top_modal_layer(), m.focused()));
    let Some(dialog) = Dialog::get(ui.ctx()).filter(|_| front == Some(ui.layer_id())) else { return };
    if !dialog.entered || focused.is_none() {
        response.request_focus();
        Dialog { entered: true, ..dialog }.set(ui.ctx());
    }
}

/// Call this after all dialogs. When the last one has disappeared, the control that opened it gets the focus back.
pub fn end_of_dialogs(ctx: &Context) {
    let Some(dialog) = Dialog::get(ctx).filter(|d| d.last != ctx.cumulative_pass_nr()) else { return };
    ctx.data_mut(|d| d.remove::<Dialog>(Dialog::key()));
    if let Some(opener) = dialog.opener {
        ctx.memory_mut(|m| m.request_focus(opener));
    }
}

/// Something in front of everything else. Screen readers call it by its `name`, for example the question. The
/// first [`Kind::Primary`] button has the focus, so it has to be the harmless choice.
pub fn modal<R>(ctx: &Context, id: &str, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = palette(ctx);
    let id = Id::unique(id);
    let now = ctx.cumulative_pass_nr();
    let known = Dialog::get(ctx).filter(|d| d.id == id && d.last + 1 >= now);
    let new = || Dialog { id, last: now, entered: false, opener: ctx.memory(|m| m.focused()) };
    Dialog { last: now, ..known.unwrap_or_else(new) }.set(ctx);
    let frame = egui::Frame::new()
        .fill(p.background)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(14.0)
        .inner_margin(Margin::same(24));
    egui::Modal::new(id)
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha(if p.dark { 150 } else { 90 }))
        .show(ctx, |ui| {
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_label(name);
                node.set_modal();
            });
            ui.set_width(380.0);
            add(ui)
        })
        .inner
}

/// Centred text without wrapping, for drawing.
pub fn centered(ui: &Ui, center: egui::Pos2, text: impl Into<String>, font: FontId, color: Color32) {
    ui.painter().text(center, Align2::CENTER_CENTER, text.into(), font, color);
}

pub fn rich(text: &str, font: FontId, color: Color32) -> WidgetText {
    RichText::new(text).font(font).color(color).into()
}
