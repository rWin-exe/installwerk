//! Controls that only the Studio needs. Like those of the wizard, they work with mouse, keyboard and screen
//! reader.

use installwerk_ui::{
    egui::{
        self, Align, Color32, CursorIcon, FontFamily, FontId, Label, Layout, Rect, Response, Role, Sense,
        Stroke, StrokeKind, TextFormat, Ui, Vec2, WidgetInfo, pos2, text::LayoutJob, vec2,
    },
    fonts::{bold, regular},
    icons::{self, Icon},
    theme::{RADIUS, palette},
    widgets::{describe, focus_frame, group},
};

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Square button without text; the name appears when the mouse rests on it.
pub fn icon_button(ui: &mut Ui, icon: Icon, name: &str, enabled: bool) -> Response {
    let p = palette(ui.ctx());
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(32.0), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    let hover = ui.ctx().animate_bool(response.id, response.hovered() && enabled);
    ui.painter().rect_filled(rect, RADIUS, p.button_hover.gamma_multiply(hover));
    let color = p.muted.lerp_to_gamma(p.text, hover).gamma_multiply(if enabled { 1.0 } else { 0.4 });
    icons::paint(ui.painter(), icon, Rect::from_center_size(rect.center(), Vec2::splat(18.0)), color);
    focus_frame(ui, &response, rect, RADIUS);
    let response = if enabled { response.on_hover_cursor(CursorIcon::PointingHand) } else { response };
    response.on_hover_text(name)
}

/// Small button with icon and text, for example "Add folder".
pub fn small_button(ui: &mut Ui, icon: Option<Icon>, text: &str) -> Response {
    let p = palette(ui.ctx());
    let galley = ui.painter().layout_no_wrap(text.to_owned(), regular(13.5), Color32::PLACEHOLDER);
    let left = if icon.is_some() { 34.0 } else { 14.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(left + galley.size().x + 14.0, 32.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
    let hover = ui.ctx().animate_bool(response.id, response.hovered());
    let fill = p.button.lerp_to_gamma(p.button_hover, hover);
    ui.painter().rect(rect, RADIUS, fill, Stroke::new(1.0, p.line), StrokeKind::Inside);
    if let Some(icon) = icon {
        let square = Rect::from_center_size(pos2(rect.left() + 19.0, rect.center().y), Vec2::splat(16.0));
        icons::paint(ui.painter(), icon, square, p.muted.lerp_to_gamma(p.text, hover));
    }
    let origin = pos2(rect.left() + left, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley_with_override_text_color(origin, galley, p.text);
    focus_frame(ui, &response, rect, RADIUS);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Entry of the side bar. `badge` shows the number of problems in the given colour.
pub fn nav(ui: &mut Ui, icon: Icon, name: &str, selected: bool, badge: Option<(usize, Color32)>) -> Response {
    let p = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, name));
    let hover = ui.ctx().animate_bool(response.id, response.hovered());
    let on = ui.ctx().animate_bool(response.id.with("on"), selected);
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS, p.button_hover.gamma_multiply(hover * 0.7));
    painter.rect_filled(rect, RADIUS, p.accent_soft.lerp_to_gamma(p.accent, 0.06).gamma_multiply(on));
    let square = Rect::from_center_size(pos2(rect.left() + 21.0, rect.center().y), Vec2::splat(18.0));
    icons::paint(painter, icon, square, p.muted.lerp_to_gamma(p.accent_text, on));
    let font = if selected { bold(14.0) } else { regular(14.0) };
    let color = p.text;
    let galley = painter.layout(name.to_owned(), font, color, rect.width() - 80.0);
    painter.galley(pos2(rect.left() + 42.0, rect.center().y - galley.size().y / 2.0), galley, color);
    if let Some((count, color)) = badge {
        let center = pos2(rect.right() - 20.0, rect.center().y);
        painter.circle_filled(center, 9.5, color);
        let text = if count > 9 { "9+".to_owned() } else { count.to_string() };
        let on_color = if p.dark { p.background } else { Color32::WHITE };
        installwerk_ui::widgets::centered(ui, center, text, bold(11.0), on_color);
    }
    focus_frame(ui, &response, rect, RADIUS);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A few alternatives, next to each other if there is enough space. Otherwise they go into a list, because the names
/// can be long in some languages.
pub fn alternatives<'a>(
    ui: &mut Ui,
    name: &str,
    items: &[(&'a str, &str)],
    current: &str,
) -> Option<&'a str> {
    let width = ui.available_width();
    if segments(ui, items).iter().sum::<f32>() + 6.0 <= width {
        return segmented(ui, name, items, current);
    }
    let entries: Vec<Entry> = items.iter().map(|(value, name)| Entry::new(*value, *name)).collect();
    let chosen = select(ui, name, "", &entries, current, width)?;
    items.iter().map(|(value, _)| *value).find(|value| *value == chosen)
}

/// How much space each of the alternatives needs.
fn segments(ui: &Ui, items: &[(&str, &str)]) -> Vec<f32> {
    let layout = |name: &str| ui.painter().layout_no_wrap(name.to_owned(), bold(13.5), Color32::PLACEHOLDER);
    items.iter().map(|(_, name)| layout(name).size().x + 28.0).collect()
}

/// A few alternatives next to each other. Returns the one that was clicked.
pub fn segmented<'a>(ui: &mut Ui, name: &str, items: &[(&'a str, &str)], current: &str) -> Option<&'a str> {
    group(ui, Role::RadioGroup, name, |ui| cells(ui, items, current))
}

fn cells<'a>(ui: &mut Ui, items: &[(&'a str, &str)], current: &str) -> Option<&'a str> {
    let p = palette(ui.ctx());
    let widths = segments(ui, items);
    let (rect, _) = ui.allocate_exact_size(vec2(widths.iter().sum::<f32>() + 6.0, 34.0), Sense::hover());
    ui.painter().rect(rect, RADIUS, p.button, Stroke::new(1.0, p.line), StrokeKind::Inside);
    let mut left = rect.left() + 3.0;
    let mut chosen = None;
    for ((value, name), width) in items.iter().zip(widths) {
        let cell = Rect::from_min_size(pos2(left, rect.top() + 3.0), vec2(width, rect.height() - 6.0));
        left += width;
        let response = ui.interact(cell, ui.scope_id().with(("segment", value)), Sense::click());
        let selected = *value == current;
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, *name));
        let on = ui.ctx().animate_bool(response.id, selected);
        let painter = ui.painter();
        let line = Stroke::new(1.0, p.field_line.gamma_multiply(on));
        painter.rect(cell, 6.0, p.field.gamma_multiply(on), line, StrokeKind::Inside);
        let hover = ui.ctx().animate_bool(response.id.with("hover"), response.hovered());
        let font = if selected { bold(13.5) } else { regular(13.5) };
        let color = p.muted.lerp_to_gamma(p.text, on.max(hover));
        installwerk_ui::widgets::centered(ui, cell.center(), *name, font, color);
        focus_frame(ui, &response, cell, 6);
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            chosen = Some(*value);
        }
    }
    chosen
}

/// Several [`chip`]s with a common name.
pub fn chips<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    group(ui, Role::Group, name, |ui| flow(ui, add))
}

/// Something that can be switched on and off, among others of its kind.
pub fn chip(ui: &mut Ui, name: &str, on: bool) -> Response {
    let p = palette(ui.ctx());
    let galley = ui.painter().layout_no_wrap(name.to_owned(), regular(13.5), Color32::PLACEHOLDER);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 42.0, 30.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, name));
    let amount = ui.ctx().animate_bool(response.id, on);
    let hover = ui.ctx().animate_bool(response.id.with("hover"), response.hovered());
    let painter = ui.painter();
    let fill = p.field.lerp_to_gamma(p.button, hover).lerp_to_gamma(p.accent_soft, amount);
    let line = p.field_line.lerp_to_gamma(p.accent, amount);
    painter.rect(rect, 15.0, fill, Stroke::new(1.0, line), StrokeKind::Inside);
    let square = Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), Vec2::splat(14.0));
    let icon = if on { Icon::Check } else { Icon::Plus };
    icons::paint(painter, icon, square, p.muted.lerp_to_gamma(p.accent_text, amount));
    let origin = pos2(rect.left() + 30.0, rect.center().y - galley.size().y / 2.0);
    painter.galley_with_override_text_color(origin, galley, p.muted.lerp_to_gamma(p.text, amount.max(hover)));
    focus_frame(ui, &response, rect, 15);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn switch(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    let p = palette(ui.ctx());
    let (rect, mut response) = ui.allocate_exact_size(vec2(44.0, 26.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let state = *on;
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, state, name));
    let amount = ui.ctx().animate_bool(response.id, state);
    let painter = ui.painter();
    let line = p.field_line.lerp_to_gamma(p.accent, amount);
    painter.rect(
        rect,
        13.0,
        p.button_hover.lerp_to_gamma(p.accent, amount),
        Stroke::new(1.0, line),
        StrokeKind::Inside,
    );
    let x = egui::lerp(rect.left() + 13.0..=rect.right() - 13.0, amount);
    painter.circle(
        pos2(x, rect.center().y),
        9.0,
        if state { p.on_accent } else { p.background },
        Stroke::new(1.0, line),
    );
    focus_frame(ui, &response, rect, 13);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// One entry of a [`select`] list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub value: String,
    pub name: String,
    pub help: String,
}

impl Entry {
    pub fn new(value: impl Into<String>, name: impl Into<String>) -> Self {
        Entry { value: value.into(), name: name.into(), help: String::new() }
    }

    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = help.into();
        self
    }
}

/// Shows the current choice like a field and opens a list of all of them. Screen readers also say what it is `about`.
pub fn select(
    ui: &mut Ui,
    name: &str,
    about: &str,
    entries: &[Entry],
    current: &str,
    width: f32,
) -> Option<String> {
    let p = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(vec2(width, 36.0), Sense::click());
    let shown = entries.iter().find(|e| e.value == current).map_or(current, |e| e.name.as_str());
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, true, name);
        info.current_text_value = Some(shown.to_owned());
        info
    });
    describe(&response, about);
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let line = if open { p.accent } else { p.field_line };
    let painter = ui.painter();
    painter.rect(rect, RADIUS, p.field, Stroke::new(1.0, line), StrokeKind::Inside);
    let galley = painter.layout_no_wrap(shown.to_owned(), regular(14.0), p.text);
    let origin = pos2(rect.left() + 12.0, rect.center().y - galley.size().y / 2.0);
    let visible = Rect::from_min_max(rect.min, rect.max - vec2(28.0, 0.0));
    painter.with_clip_rect(visible).galley(origin, galley, p.text);
    let arrow = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), Vec2::splat(15.0));
    icons::paint(painter, Icon::Down, arrow, p.muted);
    focus_frame(ui, &response, rect, RADIUS);
    let chosen = list(&response, entries, current, width);
    response.on_hover_cursor(CursorIcon::PointingHand);
    chosen
}

/// The list below a button.
pub fn list(button: &Response, entries: &[Entry], current: &str, width: f32) -> Option<String> {
    let mut chosen = None;
    egui::Popup::menu(button).show(|ui| {
        ui.set_width(width.max(180.0));
        ui.spacing_mut().item_spacing.y = 2.0;
        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            for entry in entries {
                if entry_row(ui, entry, entry.value == current).clicked() {
                    chosen = Some(entry.value.clone());
                }
            }
        });
    });
    chosen
}

fn entry_row(ui: &mut Ui, entry: &Entry, selected: bool) -> Response {
    let p = palette(ui.ctx());
    let width = ui.available_width();
    let layout =
        |text: &str, size, color| ui.painter().layout(text.to_owned(), regular(size), color, width - 20.0);
    let name = layout(&entry.name, 14.0, p.text);
    let help = (!entry.help.is_empty()).then(|| layout(&entry.help, 12.5, p.muted));
    let height = name.size().y + help.as_ref().map_or(0.0, |h| h.size().y + 2.0) + 12.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &entry.name));
    describe(&response, &entry.help);
    let fill = if response.hovered() || response.has_focus() {
        p.button_hover
    } else if selected {
        p.accent_soft
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 6.0, fill);
    let origin = rect.min + vec2(10.0, 6.0);
    let below = origin + vec2(0.0, name.size().y + 2.0);
    ui.painter().galley(origin, name, p.text);
    if let Some(help) = help {
        ui.painter().galley(below, help, p.muted);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Explaining text. Words between backticks look like code.
pub fn explanation(ui: &mut Ui, text: &str) -> Response {
    let p = palette(ui.ctx());
    let mut job = LayoutJob::default();
    for (i, part) in text.split('`').enumerate() {
        let format = if i % 2 == 1 {
            TextFormat { font_id: mono(12.0), color: p.text, background: p.button, ..Default::default() }
        } else {
            TextFormat { font_id: regular(12.5), color: p.muted, ..Default::default() }
        };
        job.append(part, 0.0, TextFormat { line_height: Some(18.0), ..format });
    }
    ui.add(Label::new(job).wrap())
}

/// Heading above a group of settings.
pub fn title(ui: &mut Ui, text: &str, explanation_text: &str) {
    installwerk_ui::widgets::title(ui, text, 16.0);
    if !explanation_text.is_empty() {
        ui.add_space(-2.0);
        explanation(ui, explanation_text);
    }
}

/// Controls next to each other, all on the same height.
pub fn line<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let size = vec2(ui.available_width(), 36.0);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        add(ui)
    })
    .inner
}

/// Small symbol that shows an explanation when the mouse rests on it.
pub fn info(ui: &mut Ui, text: &str) {
    let p = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(vec2(16.0, 18.0), Sense::hover());
    let color = p.muted.lerp_to_gamma(p.accent_text, ui.ctx().animate_bool(response.id, response.hovered()));
    let square = Rect::from_center_size(rect.center(), Vec2::splat(14.0));
    icons::paint(ui.painter(), Icon::Info, square, color.gamma_multiply(0.8));
    response.on_hover_ui(|ui| {
        ui.set_max_width(320.0);
        explanation(ui, text);
    });
}

/// Buttons in a row that continue on the next line if there is not enough space.
pub fn flow<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.with_layout(Layout::left_to_right(Align::Min).with_main_wrap(true), |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        add(ui)
    })
    .inner
}
