//! Finds settings by name, explanation or the word in the file.

use crate::{
    catalog::{self, Area},
    lang::t,
};
use installwerk_builder::{edit, edit::toml_edit::DocumentMut, project::Setting};
use installwerk_ui::{
    egui::{
        self, Align2, Color32, Context, CursorIcon, Frame, Id, Key, Margin, Rect, Sense, Stroke, Ui,
        WidgetInfo, vec2,
    },
    fonts::{bold, regular},
    icons,
    theme::palette,
    widgets::{self, Field},
};

#[derive(Default)]
pub struct Search {
    text: String,
    selected: usize,
}

pub enum Found {
    Nothing,
    Setting(String),
}

/// How many results are shown; whoever needs more should type another letter.
const MOST: usize = 7;

fn matches(text: &str) -> Vec<&'static Setting> {
    let words: Vec<String> = text.to_lowercase().split_whitespace().map(str::to_owned).collect();
    let mut found: Vec<(usize, &Setting)> = catalog::settings()
        .iter()
        // Whole sections are not settings.
        .filter(|s| s.path.contains('.') && !s.path.ends_with("extra"))
        .filter_map(|s| {
            let label = catalog::label(&s.path).to_lowercase();
            let area = Area::of(&s.path).name().to_lowercase();
            let values = s.values.iter().map(|(word, help)| format!(" {word} {}", t(help)));
            let help = (catalog::help(&s.path).to_owned() + &values.collect::<String>()).to_lowercase();
            // Settings with a word in their name that starts like this come first.
            let word_starts = |text: &str, w: &str| text.split(' ').any(|t| t.starts_with(w));
            let score = |w: &String| {
                [
                    label.starts_with(w),
                    word_starts(&label, w),
                    label.contains(w),
                    s.path.contains(w),
                    area.contains(w),
                    word_starts(&help, w),
                    help.contains(w),
                ]
                .iter()
                .position(|hit| *hit)
            };
            // Settings of lists come later, because an entry has to exist first.
            let list = usize::from(s.path.matches('.').count() > 1 || Area::of(&s.path) == Area::Integration);
            words.iter().map(score).sum::<Option<usize>>().map(|score| (score * 2 + list, s))
        })
        .collect();
    found.sort_by_key(|(score, _)| *score);
    found.into_iter().map(|(_, s)| s).take(MOST).collect()
}

/// `files.from` becomes `files[0].from`, or `files` if there is no entry yet.
fn place(document: &DocumentMut, path: &str) -> String {
    let mut out = String::new();
    for part in path.split('.') {
        if !out.is_empty() {
            out.push('.');
        }
        out.push_str(part);
        let list = catalog::settings().iter().any(|s| s.list && s.path == catalog::without_numbers(&out));
        if list && catalog::without_numbers(&out) != path {
            if edit::count(document, &out) == 0 {
                return out;
            }
            out.push_str("[0]");
        }
    }
    out
}

impl Search {
    /// Returns something as soon as the search is over.
    pub fn show(&mut self, ctx: &Context, document: &DocumentMut) -> Option<Found> {
        let p = palette(ctx);
        let (up, down, enter, escape) = ctx.input_mut(|i| {
            let none = egui::Modifiers::NONE;
            (
                i.consume_key(none, Key::ArrowUp),
                i.consume_key(none, Key::ArrowDown),
                i.consume_key(none, Key::Enter),
                i.consume_key(none, Key::Escape),
            )
        });
        if escape {
            return Some(Found::Nothing);
        }
        let found = matches(&self.text);
        self.selected = if up {
            self.selected.saturating_sub(1)
        } else {
            (self.selected + usize::from(down)).min(found.len().saturating_sub(1))
        };
        let mut chosen = found.get(self.selected).filter(|_| enter).copied();
        let frame = Frame::new()
            .fill(p.background)
            .stroke(Stroke::new(1.0, p.line))
            .corner_radius(14)
            .inner_margin(Margin::same(14));
        let area =
            egui::Modal::default_area(Id::unique("search")).anchor(Align2::CENTER_TOP, vec2(0.0, 90.0));
        let response = egui::Modal::new(Id::unique("search"))
            .area(area)
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(if p.dark { 130 } else { 60 }))
            .show(ctx, |ui| {
                ui.set_width(560.0);
                ui.spacing_mut().item_spacing.y = 4.0;
                let id = Id::unique("search field");
                let name = t("Search all settings");
                let field =
                    Field { label: name, hint: name, width: 560.0, id: Some(id), ..Default::default() };
                let field = widgets::text_field(ui, &mut self.text, field);
                if field.changed() {
                    self.selected = 0;
                }
                field.request_focus();
                ui.add_space(6.0);
                if found.is_empty() {
                    widgets::small(ui, t("Nothing found. Try another word."), p.muted);
                }
                for (i, setting) in found.iter().enumerate() {
                    if row(ui, setting, i == self.selected).clicked() {
                        chosen = Some(setting);
                    }
                }
            });
        if let Some(setting) = chosen {
            return Some(Found::Setting(place(document, &setting.path)));
        }
        response.should_close().then_some(Found::Nothing)
    }
}

fn row(ui: &mut Ui, setting: &Setting, selected: bool) -> egui::Response {
    let p = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
    let label = catalog::label(&setting.path);
    response.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, selected, label));
    if selected || response.hovered() {
        ui.painter().rect_filled(rect, 8.0, if selected { p.accent_soft } else { p.side });
    }
    let area = Area::of(&setting.path);
    let square = Rect::from_center_size(rect.left_center() + vec2(22.0, 0.0), vec2(18.0, 18.0));
    icons::paint(ui.painter(), area.icon(), square, p.muted);
    let painter = ui.painter().with_clip_rect(rect.shrink2(vec2(10.0, 0.0)));
    let left = rect.left() + 46.0;
    painter.text(egui::pos2(left, rect.top() + 17.0), Align2::LEFT_CENTER, label, bold(14.0), p.text);
    let help = catalog::help(&setting.path).replace('`', "");
    painter.text(egui::pos2(left, rect.top() + 35.0), Align2::LEFT_CENTER, help, regular(12.5), p.muted);
    // Several settings have the same name, so it matters which section they belong to.
    let section = setting.path.rsplit_once('.').map_or("", |(section, _)| catalog::label(section));
    let name = painter.layout_no_wrap(section.to_owned(), regular(12.5), p.muted);
    let origin = egui::pos2(rect.right() - 12.0 - name.size().x, rect.top() + 9.0);
    painter.galley(origin, name, p.muted);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_found_by_name_word_and_explanation() {
        assert_eq!(matches("icon")[0].path, "app.icon");
        assert_eq!(matches("allow_downgrade")[0].path, "install.allow_downgrade");
        assert_eq!(matches("administrator")[0].path, "install.scope");
        assert_eq!(matches("older")[0].path, "install.allow_downgrade", "not \"Output folder\"");
        assert!(matches("no such thing at all").is_empty());
    }

    #[test]
    fn the_first_entry_of_a_list_is_meant() {
        let document: DocumentMut = "[[files]]\nfrom = \"x\"\n[shortcuts]\n".parse().unwrap();
        assert_eq!(place(&document, "files.from"), "files[0].from");
        assert_eq!(place(&document, "services.name"), "services");
        assert_eq!(place(&document, "shortcuts.extra.name"), "shortcuts.extra");
        assert_eq!(place(&document, "app.name"), "app.name");
    }
}
