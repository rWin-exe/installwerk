//! Right-to-left scripts such as Arabic and Hebrew, after the Unicode Bidirectional Algorithm (UAX #9).
//!
//! This file is not part of the original epaint; see `INSTALLWERK.md`.
//!
//! The glyphs of a row stay in the order of the text, so that everything that counts characters works as
//! before: line breaks, cursors and selections. Only their places on the screen change.

use core::{cell::Cell, ops::Range};

use emath::Align;
use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};

use super::{
    font_id::FontFamily,
    text_layout::PointScale,
    text_layout_types::{Glyph, LayoutJob, PlacedRow, Row, TextFormat},
};

std::thread_local! {
    static RIGHT_TO_LEFT_INTERFACE: Cell<bool> = const { Cell::new(false) };
}

/// Tells the layout that the interface which is built on this thread reads from right to left.
///
/// Paragraphs with right-to-left letters then read from right to left even if they begin with a name in
/// Latin letters, and lines of text line up on the right. Code, written with [`FontFamily::Monospace`],
/// and paths stay as they are.
pub fn set_right_to_left_interface(on: bool) {
    RIGHT_TO_LEFT_INTERFACE.with(|flag| flag.set(on));
}

/// Whether [`set_right_to_left_interface`] is on.
pub fn right_to_left_interface() -> bool {
    RIGHT_TO_LEFT_INTERFACE.with(Cell::get)
}

/// How a glyph takes part in a row that does not simply read from left to right.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub struct GlyphBidi {
    /// Embedding level of UAX #9; odd levels read from right to left.
    pub level: u8,

    /// Whether the paragraph reads from right to left.
    pub paragraph: bool,

    /// First glyph of a cluster. A cluster is the smallest unit that keeps its inner order.
    pub first: bool,

    /// Where the glyph is, measured from the left edge of its cluster.
    pub offset: f32,

    /// Width of the whole cluster.
    pub width: f32,
}

impl GlyphBidi {
    /// Whether the glyph or its paragraph reads from right to left.
    pub(crate) fn matters(&self) -> bool {
        self.level > 0 || self.paragraph
    }
}

/// Level and direction of the paragraph for every byte of a text.
pub(crate) type Levels = Vec<(u8, bool)>;

fn is_right_to_left(c: char) -> bool {
    matches!(
        bidi_class(c),
        BidiClass::R | BidiClass::AL | BidiClass::RLE | BidiClass::RLO | BidiClass::RLI
    )
}

/// File paths read from left to right, whatever the names of the folders are.
fn is_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    text.starts_with(['/', '~'])
        || text.starts_with("\\\\")
        || matches!(bytes, [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic())
}

fn is_monospace(format: &TextFormat) -> bool {
    format.font_id.family == FontFamily::Monospace
}

/// A file of code, unlike a sentence that only mentions some.
fn is_code(job: &LayoutJob) -> bool {
    !job.sections.is_empty() && job.sections.iter().all(|s| is_monospace(&s.format))
}

/// Without these, something between right-to-left words is no code, but punctuation of the sentence.
fn belongs_to_code(c: char) -> bool {
    c.is_ascii_alphanumeric() || "/\\*{}_<>=$%#@~+|&".contains(c)
}

/// The part of a stretch without right-to-left letters that reads from left to right as a whole. Punctuation
/// that only belongs to the sentence around it stays outside. `after_letter` and `before_letter` say whether
/// a right-to-left letter comes directly before and after the stretch.
fn code_in(text: &str, after_letter: bool, before_letter: bool) -> Option<Range<usize>> {
    const PAIRS: [(char, char); 6] = [('(', ')'), ('[', ']'), ('“', '”'), ('«', '»'), ('„', '“'), ('‘', '’')];
    let (mut start, mut end) = (0, text.len());
    // A bracket or quote that has no partner inside belongs to the sentence.
    let alone = |part: &str, c: char| {
        if let Some((open, close)) = PAIRS.iter().find(|(open, close)| *open == c || *close == c) {
            part.matches(*open).count() != part.matches(*close).count()
        } else {
            matches!(c, '"' | '\'' | '`') && part.matches(c).count() % 2 == 1
        }
    };
    let ignored = |c: char| {
        c.is_whitespace() || matches!(bidi_class(c), BidiClass::NSM | BidiClass::BN)
    };
    // A dot or dash with spaces around it separates parts of a sentence.
    let separator = |c: char, next_to_it: Option<char>| {
        matches!(c, '·' | '•' | '|' | '/' | '-' | '–' | '—') && next_to_it.is_none_or(ignored)
    };
    loop {
        let part = &text[start..end];
        let Some(first) = part.chars().next() else {
            break;
        };
        let rest = &part[first.len_utf8()..];
        let trim = ignored(first)
            || matches!(first, ',' | ';' | ':' | '!' | '?' | '…' | '،')
            || separator(first, rest.chars().next())
            // A hyphen that joins a letter to a word, as in Hebrew `ב-Windows`, is no start of an option.
            || (first == '-' && start == 0 && after_letter && !rest.starts_with('-'))
            || (first == '.' && rest.chars().next().is_none_or(ignored))
            || alone(part, first);
        if !trim {
            break;
        }
        start += first.len_utf8();
    }
    loop {
        let part = &text[start..end];
        let Some(last) = part.chars().next_back() else {
            break;
        };
        // `C:` is a drive, not the end of a clause.
        let drive = last == ':' && part.len() == 2;
        let before = part[..part.len() - last.len_utf8()].chars().next_back();
        let trim = ignored(last)
            || separator(last, before)
            || (last == '-' && end == text.len() && before_letter && before != Some('-'))
            || matches!(last, ',' | ';' | '!' | '?' | '…' | '.' | '،')
            || (last == ':' && !drive)
            || alone(part, last);
        if !trim {
            break;
        }
        end -= last.len_utf8();
    }
    text[start..end].contains(belongs_to_code).then_some(start..end)
}

/// Code, paths and addresses read from left to right with all their signs, also in a right-to-left sentence.
/// Otherwise `*.log` would appear as `log.*`.
fn keep_code_together(paragraph: &str, levels: &mut [u8]) {
    let letters = paragraph.char_indices().filter(|(_, c)| is_right_to_left(*c));
    let mut from = 0;
    for (at, len) in letters.map(|(at, c)| (at, c.len_utf8())).chain([(paragraph.len(), 0)]) {
        if let Some(code) = code_in(&paragraph[from..at], from > 0, len > 0) {
            levels[from + code.start..from + code.end].fill(2);
        }
        from = at + len;
    }
}

/// The levels of the text of a job, or `None` if nothing in it reads from right to left.
pub(crate) fn levels(job: &LayoutJob) -> Option<Levels> {
    if !job.text.chars().any(is_right_to_left) {
        return None;
    }
    let interface = right_to_left_interface() && !is_code(job);
    let mut levels = Levels::with_capacity(job.text.len());
    let mut start = 0;
    for paragraph in job.text.split_inclusive('\n') {
        // Without a right-to-left interface the first letter decides, as the standard says.
        let forced = interface && !is_path(paragraph) && paragraph.chars().any(is_right_to_left);
        let info = BidiInfo::new(paragraph, forced.then(Level::rtl));
        let rtl = info.paragraphs.first().is_some_and(|p| p.level.is_rtl());
        let mut own: Vec<u8> = info.levels.iter().map(|level| level.number()).collect();
        if rtl {
            keep_code_together(paragraph, &mut own);
            // What is written as code is code.
            let end = start + paragraph.len();
            for section in job.sections.iter().filter(|s| is_monospace(&s.format)) {
                let from = section.byte_range.start.0.clamp(start, end);
                let to = section.byte_range.end.0.clamp(from, end);
                own[from - start..to - start].fill(2);
            }
        }
        levels.extend(own.into_iter().map(|level| (level, rtl)));
        start += paragraph.len();
    }
    debug_assert_eq!(levels.len(), job.text.len(), "one level for each byte");
    Some(levels)
}

/// A cluster of a row while it is moved.
struct Cluster {
    glyphs: Range<usize>,
    level: u8,
    left: f32,
    advance: f32,
}

/// Moves the glyphs of a row to their places (rules L1 and L2 of UAX #9).
pub(crate) fn reorder(row: &mut Row, point_scale: PointScale) {
    let glyphs = &mut row.glyphs;
    if !glyphs.iter().any(|g| g.bidi.level > 0) {
        return;
    }

    // L1: Spaces at the end of a row belong to the paragraph, not to the word before them.
    for glyph in glyphs.iter_mut().rev() {
        if !glyph.chr.is_whitespace() {
            break;
        }
        glyph.bidi.level = u8::from(glyph.bidi.paragraph);
    }

    let mut clusters: Vec<Cluster> = Vec::new();
    for (i, glyph) in glyphs.iter().enumerate() {
        if i == 0 || glyph.bidi.first {
            let left = glyph.pos.x - glyph.bidi.offset;
            if let Some(last) = clusters.last_mut() {
                last.glyphs.end = i;
                last.advance = left - last.left;
            }
            clusters.push(Cluster {
                glyphs: i..glyphs.len(),
                level: glyph.bidi.level,
                left,
                advance: glyph.bidi.width,
            });
        }
    }

    // L2: From the highest level down to the lowest odd one, turn around every run that is at least as high.
    let Some(highest) = clusters.iter().map(|c| c.level).max() else {
        return;
    };
    let Some(lowest_odd) = clusters.iter().map(|c| c.level).filter(|l| l % 2 == 1).min() else {
        return;
    };
    let mut order: Vec<usize> = (0..clusters.len()).collect();
    for level in (lowest_odd..=highest).rev() {
        let mut start = 0;
        while start < order.len() {
            if clusters[order[start]].level < level {
                start += 1;
                continue;
            }
            let end = order[start..]
                .iter()
                .position(|&c| clusters[c].level < level)
                .map_or(order.len(), |p| start + p);
            order[start..end].reverse();
            start = end;
        }
    }

    let mut x = clusters[0].left;
    for c in order {
        let cluster = &clusters[c];
        // Whole pixels keep the text as sharp as it was.
        let shift = point_scale.round_to_pixel(x - cluster.left);
        for glyph in &mut glyphs[cluster.glyphs.clone()] {
            glyph.pos.x += shift;
        }
        x += cluster.advance;
    }
}

/// Lets rows of right-to-left paragraphs, and all rows of a right-to-left interface, end at the same place.
///
/// Only for text that is aligned to the left; centred text and text aligned to the right stay as they are.
pub(crate) fn align(rows: &mut [PlacedRow], job: &LayoutJob, point_scale: PointScale) {
    if job.halign != Align::LEFT || job.justify {
        return;
    }
    let interface = right_to_left_interface() && !is_code(job);
    let applies = |row: &PlacedRow| {
        interface || row.glyphs.first().is_some_and(|g| g.bidi.paragraph)
    };
    if !rows.iter().any(applies) {
        return;
    }
    let right = |row: &PlacedRow| {
        let visible = row.glyphs.iter().filter(|g| !g.chr.is_whitespace());
        visible.map(Glyph::max_x).fold(None, |m: Option<f32>, x| {
            Some(m.map_or(x, |m| m.max(x)))
        })
    };
    let Some(end) = rows
        .iter()
        .filter_map(|row| right(row).map(|r| row.pos.x + r))
        .fold(None, |m: Option<f32>, x| Some(m.map_or(x, |m| m.max(x))))
    else {
        return;
    };
    for row in rows.iter_mut() {
        if applies(row)
            && let Some(right) = right(row)
        {
            row.pos.x += point_scale.round_to_pixel(end - row.pos.x - right);
        }
    }
}
