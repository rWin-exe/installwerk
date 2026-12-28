//! The project file as text, with colours, line numbers and marks at mistakes.

use crate::{
    controls::mono,
    document::Document,
    lang::{phrase, t},
    work::Report,
};
use installwerk_builder::{Severity, diagnostic::Place};
use installwerk_ui::{
    egui::{
        self, Align, Align2, Color32, Frame, Galley, Rect, ScrollArea, Stroke, TextBuffer, TextEdit,
        TextFormat, Ui, pos2, text::CCursor, text::LayoutJob, vec2,
    },
    mirror,
    theme::{Palette, palette, parse_color},
};
use std::sync::Arc;

const SIZE: f32 = 13.0;
const LINE: f32 = 20.0;
const GUTTER: f32 = 52.0;

#[derive(Default)]
pub struct TextView {
    /// Line to show next, counted from one.
    pub jump: Option<usize>,
}

impl TextView {
    pub fn show(&mut self, ui: &mut Ui, document: &mut Document, report: &Report) {
        let p = palette(ui.ctx());
        let mut marks: Vec<(Place, Severity, String)> = Vec::new();
        for d in document.broken.iter().chain(&report.messages) {
            if let Some(place) = d.place {
                marks.push((place, d.severity, phrase(&d.message)));
            }
        }
        let mut layouter = |ui: &Ui, text: &dyn TextBuffer, _: f32| -> Arc<Galley> {
            let mut job = highlight(text.as_str(), &p);
            underline(&mut job, &marks, &p);
            job.wrap.max_width = f32::INFINITY;
            ui.painter().layout_job(job)
        };
        // Code reads from left to right in every language.
        let area = ui.available_rect_before_wrap();
        let mark = mirror::mark(ui);
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            let mut text = document.text.clone();
            let lines = text.matches('\n').count() + 1;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let height = (lines as f32 * LINE + 24.0).max(ui.available_height());
                let (gutter, _) = ui.allocate_exact_size(vec2(GUTTER, height), egui::Sense::hover());
                let edit = TextEdit::multiline(&mut text)
                    .id_salt("project file")
                    .font(mono(SIZE))
                    .frame(Frame::new().inner_margin(egui::Margin {
                        left: 12,
                        right: 24,
                        top: 12,
                        bottom: 12,
                    }))
                    .desired_width(f32::INFINITY)
                    .desired_rows(((height - 24.0) / LINE) as usize)
                    .layouter(&mut layouter);
                let output = edit.show(ui);
                let name = t("Project file as text");
                output
                    .response
                    .widget_info(|| egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, name));
                self.numbers(ui, area, gutter, output.galley_pos.y, lines, &marks);
                if let Some(line) = self.jump.take() {
                    let start: usize = text.split('\n').take(line - 1).map(|l| l.chars().count() + 1).sum();
                    let rect = output.galley.pos_from_cursor(CCursor::new(start));
                    ui.scroll_to_rect(rect.translate(output.galley_pos.to_vec2()), Some(Align::Center));
                }
            });
            document.type_text(text);
        });
        mark.keep(ui, area);
    }

    fn numbers(
        &self,
        ui: &Ui,
        code: Rect,
        gutter: Rect,
        top: f32,
        lines: usize,
        marks: &[(Place, Severity, String)],
    ) {
        let p = palette(ui.ctx());
        ui.painter().vline(gutter.right(), gutter.y_range(), Stroke::new(1.0, p.line));
        let visible = ui.clip_rect();
        for line in 1..=lines {
            let y = top + (line as f32 - 0.5) * LINE;
            if y < visible.top() - LINE || y > visible.bottom() + LINE {
                continue;
            }
            let mark = marks.iter().filter(|(place, ..)| place.line == line).min_by_key(|(_, s, _)| *s);
            let color = mark.map_or(p.muted, |(_, severity, _)| color_of(*severity, &p));
            let place = pos2(gutter.right() - 12.0, y);
            ui.painter().text(place, Align2::RIGHT_CENTER, line.to_string(), mono(12.0), color);
            if let Some((_, _, message)) = mark {
                ui.painter().circle_filled(pos2(gutter.left() + 10.0, y), 3.5, color);
                let area = Rect::from_center_size(pos2(gutter.center().x, y), vec2(GUTTER, LINE));
                let response = ui.interact(area, ui.scope_id().with(("mark", line)), egui::Sense::hover());
                let mut tooltip = egui::Tooltip::for_enabled(&response);
                tooltip.popup = tooltip.popup.anchor(mirror::anchor_in_kept(ui.ctx(), code, area));
                tooltip.show(|ui| {
                    ui.label(crate::form::capital(message));
                });
            }
        }
    }
}

pub fn color_of(severity: Severity, p: &Palette) -> Color32 {
    let warning = if p.dark { "#f5b84c" } else { "#b45309" };
    match severity {
        Severity::Error => p.danger,
        Severity::Warning => parse_color(warning).unwrap_or(p.danger),
        Severity::Hint => p.accent_text,
    }
}

/// Splits the text into coloured parts. Works for unfinished text as well.
fn highlight(text: &str, p: &Palette) -> LayoutJob {
    let color = |light: &str, dark: &str| parse_color(if p.dark { dark } else { light }).unwrap_or(p.text);
    let (string, number, section) =
        (color("#0a7a4b", "#7fd6a4"), color("#b4470b", "#f0a870"), color("#6d28d9", "#c4a7ff"));
    let mut job = LayoutJob::default();
    let mut add = |text: &str, color: Color32| {
        let format = TextFormat { font_id: mono(SIZE), color, line_height: Some(LINE), ..Default::default() };
        job.append(text, 0.0, format);
    };
    for line in text.split_inclusive('\n') {
        if line.trim_start().starts_with('[') && !line.contains('=') {
            let (head, comment) = split_comment(line);
            add(head, section);
            add(comment, p.muted);
            continue;
        }
        let mut rest = line;
        let mut key = true;
        while let Some(c) = rest.chars().next() {
            let end = match c {
                '#' => rest.len(),
                '"' | '\'' => {
                    let mut end = rest.len();
                    let mut skip = false;
                    for (i, x) in rest.char_indices().skip(1) {
                        if skip {
                            skip = false;
                        } else if x == '\\' && c == '"' {
                            skip = true;
                        } else if x == c {
                            end = i + 1;
                            break;
                        }
                    }
                    end
                }
                c if c.is_alphanumeric() || c == '_' || c == '-' => {
                    rest.find(|x: char| !(x.is_alphanumeric() || "_-.+:".contains(x))).unwrap_or(rest.len())
                }
                c => c.len_utf8(),
            };
            let (word, after) = rest.split_at(end);
            let is_key = after.trim_start().starts_with('=');
            add(
                word,
                match c {
                    '#' => p.muted,
                    _ if (key && word.trim() != "=") || is_key => p.text,
                    '"' | '\'' => string,
                    c if c.is_alphanumeric() || c == '-' => number,
                    _ => p.muted,
                },
            );
            key &= c != '=';
            rest = after;
        }
    }
    job
}

fn split_comment(line: &str) -> (&str, &str) {
    line.split_at(line.find('#').unwrap_or(line.len()))
}

/// Marks the places of all messages.
fn underline(job: &mut LayoutJob, marks: &[(Place, Severity, String)], p: &Palette) {
    for (place, severity, _) in marks {
        let Some(range) = range_of(&job.text, *place) else { continue };
        let stroke = Stroke::new(1.5, color_of(*severity, p));
        let mut sections = Vec::with_capacity(job.sections.len() + 2);
        for section in std::mem::take(&mut job.sections) {
            let bytes = section.byte_range.start.0..section.byte_range.end.0;
            let (from, to) =
                (range.start.clamp(bytes.start, bytes.end), range.end.clamp(bytes.start, bytes.end));
            for (part, marked) in [(bytes.start..from, false), (from..to, true), (to..bytes.end, false)] {
                if part.is_empty() {
                    continue;
                }
                let mut piece = section.clone();
                piece.byte_range = part.start.into()..part.end.into();
                if marked {
                    piece.format.underline = stroke;
                }
                sections.push(piece);
            }
        }
        job.sections = sections;
    }
}

fn range_of(text: &str, place: Place) -> Option<std::ops::Range<usize>> {
    let start = text.split_inclusive('\n').take(place.line - 1).map(str::len).sum::<usize>();
    let line = text.get(start..)?.split('\n').next()?;
    let at = |column: usize| line.char_indices().nth(column).map_or(line.len(), |(i, _)| i);
    Some(start + at(place.column - 1)..start + at(place.column - 1 + place.length))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_stays_complete() {
        let p = Palette::new(false, Color32::BLUE);
        for text in [
            "# c\n[app] # x\nname = \"A \\\" b\" # c\nn = { a = 1, \"b c\" = true }\n",
            "x = \"open",
            "ä = 'ü'\n\n",
            "[[files",
        ] {
            let mut job = highlight(text, &p);
            assert_eq!(job.text, text);
            let place = Place { line: 1, column: 3, length: 4 };
            underline(&mut job, &[(place, Severity::Error, String::new())], &p);
            let covered: usize = job.sections.iter().map(|s| s.byte_range.end.0 - s.byte_range.start.0).sum();
            assert_eq!(covered, text.len());
        }
    }

    #[test]
    fn places_are_counted_in_letters() {
        assert_eq!(range_of("a\nüb = 1\n", Place { line: 2, column: 2, length: 1 }), Some(4..5));
    }
}
