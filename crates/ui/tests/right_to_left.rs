//! Arabic, Hebrew, Persian and Urdu are written from right to left. egui cannot do that by itself, so this
//! project brings a copy of its text engine along (`vendor/epaint`). These tests also fail if an update of
//! egui silently leaves that copy behind.
//!
//! No fonts for these languages are needed: what counts is where each character ends up.
//!
//! The interface of these languages is mirrored; `mirror` turns what is drawn and what the mouse does.

use egui::{
    Color32, Context, Event, FontId, Galley, Modifiers, PointerButton, RawInput, Rect, Theme,
    epaint::text::{CharIndex, cursor::CCursor, set_right_to_left_interface},
    pos2, vec2,
};
use installwerk_ui::{mirror, offscreen::Offscreen};
use std::{cell::Cell, sync::Arc};

fn layout(text: &str, width: f32) -> Arc<Galley> {
    let ctx = Context::default();
    installwerk_ui::fonts::install(&ctx);
    // Nothing is drawn, so the pictures of the letters are not needed.
    ctx.run_ui(RawInput::default(), |_| {}).textures_delta.clear();
    ctx.fonts_mut(|fonts| fonts.layout(text.to_owned(), FontId::proportional(14.0), Color32::BLACK, width))
}

/// The characters of each row from left to right, as people see them.
fn seen(galley: &Galley) -> Vec<String> {
    galley
        .rows
        .iter()
        .map(|row| {
            let mut glyphs: Vec<_> = row.glyphs.iter().filter(|g| g.advance_width > 0.0).collect();
            glyphs.sort_by(|a, b| a.pos.x.total_cmp(&b.pos.x));
            glyphs.iter().map(|g| g.chr).collect::<String>().trim().to_owned()
        })
        .collect()
}

#[test]
fn text_from_left_to_right_stays_as_it_is() {
    assert_eq!(seen(&layout("Version 1.4.0 (beta)", f32::INFINITY)), ["Version 1.4.0 (beta)"]);
}

#[test]
fn right_to_left_text_is_turned_around() {
    assert_eq!(seen(&layout("אבג דהו", f32::INFINITY)), ["והד גבא"]);
    // Numbers and words in Latin letters keep their own direction and stay together, like a number and its unit.
    assert_eq!(seen(&layout("אבג 123 abc", f32::INFINITY)), ["123 abc גבא"]);
    // In a sentence that begins with Latin letters only the other words are turned around.
    assert_eq!(seen(&layout("abc אבג דהו def", f32::INFINITY)), ["abc והד גבא def"]);
    // The text itself does not change, so that screen readers read it correctly.
    assert_eq!(layout("אבג דהו", f32::INFINITY).text(), "אבג דהו");
}

#[test]
fn an_interface_from_right_to_left_keeps_sentences_that_begin_with_a_name_together() {
    set_right_to_left_interface(true);
    let name_first = seen(&layout("Acme אבג", f32::INFINITY));
    let path = seen(&layout("/opt/אבג/app", f32::INFINITY));
    set_right_to_left_interface(false);
    assert_eq!(name_first, ["גבא Acme"]);
    // Paths are read from left to right everywhere.
    assert_eq!(path, ["/opt/גבא/app"]);
}

#[test]
fn code_in_right_to_left_text_stays_as_it_is_written() {
    set_right_to_left_interface(true);
    for code in [
        "https://",
        "/quiet",
        "*.pdb",
        "}}",
        "{programs}/Acme/2.*",
        "on = \"install\"",
        "[texts]",
        "C:",
        "--silent",
        "45 MB",
        "Ctrl+S",
    ] {
        let text = format!("אבג {code} דהו");
        assert_eq!(seen(&layout(&text, f32::INFINITY)), [format!("והד {code} גבא")], "{code}");
    }
    // A separator between two parts stays between them.
    assert_eq!(seen(&layout("אבג · 39 MB", f32::INFINITY)), ["39 MB · גבא"]);
    assert_eq!(seen(&layout("39 MB  ·  אבג", f32::INFINITY)), ["גבא  ·  39 MB"]);
    // A hyphen that joins a letter to a Latin word stays between them.
    assert_eq!(seen(&layout("אבג ב-Windows", f32::INFINITY)), ["Windows-ב גבא"]);
    // Punctuation of the sentence stays with the sentence, on the left of its end.
    let sentence = seen(&layout("אבג example.com. Acme: דהו", f32::INFINITY));
    set_right_to_left_interface(false);
    assert_eq!(sentence, ["והד :example.com. Acme גבא"]);
}

#[test]
fn lines_are_broken_in_the_order_of_the_text_and_end_on_the_right() {
    let galley = layout("אבג דהו זחט יכל", 60.0);
    let rows = seen(&galley);
    assert!(rows.len() > 1, "{rows:?}");
    // The first words are on top.
    assert!(rows[0].ends_with("גבא"), "{rows:?}");
    let right = |row: usize| {
        let row = &galley.rows[row];
        let letters = row.glyphs.iter().filter(|g| !g.chr.is_whitespace());
        row.pos.x + letters.map(|g| g.max_x()).fold(0.0, f32::max)
    };
    for row in 1..rows.len() {
        assert!((right(row) - right(0)).abs() <= 1.0, "row {row} of {rows:?}");
    }
}

#[test]
fn the_cursor_follows_the_direction_of_the_text() {
    let galley = layout("אבג", f32::INFINITY);
    let at = |i: usize| galley.pos_from_cursor(CCursor::new(CharIndex(i))).min.x;
    // Before the first letter is at the right end, after the last one at the left end.
    assert!(at(0) > at(1) && at(1) > at(2) && at(2) > at(3), "{:?}", [at(0), at(1), at(2), at(3)]);
    assert!(at(3).abs() <= 1.0);
    // A click finds the closest place again.
    for i in 0..=3 {
        assert_eq!(galley.cursor_from_pos(egui::vec2(at(i), 5.0)).index, CharIndex(i));
    }
    // The left arrow key goes to the next letter.
    let start = CCursor::new(CharIndex(1));
    assert_eq!(galley.cursor_left_one_character(&start).index, CharIndex(2));
    assert_eq!(galley.cursor_right_one_character(&start).index, CharIndex(0));
}

#[test]
fn a_mirrored_window_takes_clicks_where_things_are_seen() {
    let mut screen = Offscreen::new(vec2(300.0, 80.0), 1.0, Theme::Light);
    let (place, clicks) = (Cell::new(Rect::NOTHING), Cell::new(0));
    let mut ui = |ui: &mut egui::Ui| {
        mirror::set(ui.ctx(), true);
        let button = ui.button("OK");
        place.set(button.rect);
        clicks.set(clicks.get() + u32::from(button.clicked()));
    };
    screen.settle(&mut ui);
    // The button was laid out at the left and is seen at the right.
    let laid_out = place.get().center();
    let seen = pos2(300.0 - laid_out.x, laid_out.y);
    assert!(seen.x > 150.0, "{seen:?}");

    let mut click = |at: egui::Pos2| {
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        screen.frame(vec![Event::PointerMoved(at), button(true)], &mut ui);
        screen.frame(vec![button(false)], &mut ui);
        screen.frame(Vec::new(), &mut ui);
    };
    click(seen);
    assert_eq!(clicks.get(), 1, "where it is seen");
    click(laid_out);
    assert_eq!(clicks.get(), 1, "where it was laid out, there is nothing");
}
