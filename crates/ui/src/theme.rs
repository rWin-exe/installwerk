//! Colours and measures.

use crate::fonts::{bold, regular};
use egui::{
    Color32, Context, CornerRadius, Id, Stroke, Style, TextStyle, Theme, Vec2, Visuals, style::Selection,
    vec2,
};

pub const RADIUS: u8 = 8;
pub const DEFAULT_ACCENT: Color32 = Color32::from_rgb(0x25, 0x63, 0xeb);

/// All colours of one theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub background: Color32,
    /// Side bar and other quiet areas.
    pub side: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub field: Color32,
    /// Edges that show where a control is.
    pub field_line: Color32,
    pub button: Color32,
    pub button_hover: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    /// Text on top of `accent`.
    pub on_accent: Color32,
    /// The accent colour, made readable as text on `background`.
    pub accent_text: Color32,
    /// Background of selected items.
    pub accent_soft: Color32,
    pub danger: Color32,
    pub success: Color32,
}

impl Palette {
    pub fn new(dark: bool, accent: Color32) -> Palette {
        let c = |hex: u32| Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
        let (background, text) = if dark { (c(0x17191e), c(0xeceef2)) } else { (c(0xffffff), c(0x1a1f2b)) };
        // The accent must be visible as a surface and readable as text.
        let accent = until_contrast(accent, text, background, 2.2);
        // White writing suits most colours. Those of medium brightness get a little darker, so that it can be read.
        let (accent, on_accent, away) = if contrast(accent, Color32::WHITE) >= 3.0 {
            let darker = until_contrast(accent, Color32::BLACK, Color32::WHITE, 4.5);
            (darker, Color32::WHITE, Color32::BLACK)
        } else {
            (accent, c(0x14161a), Color32::WHITE)
        };
        let mut palette = Palette {
            dark,
            background,
            text,
            side: c(0xf4f6f9),
            line: c(0xe3e7ed),
            muted: c(0x5c6675),
            field: c(0xffffff),
            field_line: c(0x848e9d),
            button: c(0xf0f3f7),
            button_hover: c(0xe4e9f0),
            accent,
            accent_hover: mix(accent, away, 0.12),
            on_accent,
            accent_text: until_contrast(accent, text, background, 4.5),
            accent_soft: mix(background, accent, 0.08),
            danger: c(0xc62f2f),
            success: c(0x1f9d57),
        };
        if dark {
            palette = Palette {
                side: c(0x1e2127),
                line: c(0x2c3038),
                muted: c(0xa1a8b4),
                field: c(0x1f2229),
                field_line: c(0x6b7381),
                button: c(0x2a2e36),
                button_hover: c(0x353a44),
                accent_soft: mix(background, accent, 0.18),
                danger: c(0xf07070),
                success: c(0x3ecf82),
                ..palette
            };
        }
        palette
    }

    fn visuals(&self) -> Visuals {
        let mut v = if self.dark { Visuals::dark() } else { Visuals::light() };
        let radius = CornerRadius::same(RADIUS);
        v.panel_fill = self.background;
        v.window_fill = self.background;
        v.window_stroke = Stroke::new(1.0, self.line);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = radius;
        v.extreme_bg_color = self.field;
        v.override_text_color = Some(self.text);
        v.weak_text_color = Some(self.muted);
        v.hyperlink_color = self.accent_text;
        v.selection = Selection {
            bg_fill: mix(self.background, self.accent, 0.35),
            stroke: Stroke::new(1.0, self.text),
        };
        let states = [
            (&mut v.widgets.noninteractive, self.background, self.line),
            (&mut v.widgets.inactive, self.button, self.field_line),
            (&mut v.widgets.hovered, self.button_hover, self.field_line),
            (&mut v.widgets.active, self.button_hover, self.accent),
            (&mut v.widgets.open, self.button_hover, self.accent),
        ];
        for (widget, fill, line) in states {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = Stroke::new(1.0, line);
            widget.fg_stroke = Stroke::new(1.5, self.text);
            widget.corner_radius = radius;
            widget.expansion = 0.0;
        }
        v
    }
}

/// Sets the look for light and dark at once; egui switches between them.
pub fn apply(ctx: &Context, accent: Option<Color32>) {
    let accent = accent.unwrap_or(DEFAULT_ACCENT);
    // For systems that do not tell their preference.
    ctx.options_mut(|o| o.fallback_theme = Theme::Light);
    for theme in [Theme::Light, Theme::Dark] {
        let palette = Palette::new(theme == Theme::Dark, accent);
        ctx.data_mut(|d| d.insert_temp(key(theme), palette));
        let mut style = Style { visuals: palette.visuals(), ..Default::default() };
        style.text_styles = [
            (TextStyle::Heading, bold(24.0)),
            (TextStyle::Body, regular(14.0)),
            (TextStyle::Button, regular(14.0)),
            (TextStyle::Small, regular(12.5)),
            (TextStyle::Monospace, regular(13.0)),
        ]
        .into();
        style.spacing.item_spacing = vec2(10.0, 8.0);
        style.spacing.button_padding = vec2(14.0, 8.0);
        style.spacing.interact_size = Vec2::splat(20.0);
        style.interaction.selectable_labels = false;
        style.animation_time = 0.12;
        ctx.set_style_of(theme, style);
    }
}

fn key(theme: Theme) -> Id {
    Id::unique(("palette", theme))
}

/// The colours of the current theme.
pub fn palette(ctx: &Context) -> Palette {
    let theme = ctx.theme();
    ctx.data(|d| d.get_temp(key(theme))).unwrap_or_else(|| Palette::new(theme == Theme::Dark, DEFAULT_ACCENT))
}

/// Reads `#rrggbb`.
pub fn parse_color(text: &str) -> Option<Color32> {
    let hex = text.strip_prefix('#').filter(|h| h.len() == 6)?;
    let value = u32::from_str_radix(hex, 16).ok()?;
    Some(Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8))
}

pub fn mix(a: Color32, b: Color32, amount: f32) -> Color32 {
    a.lerp_to_gamma(b, amount)
}

/// Contrast between two colours as defined for accessibility, from 1 (none) to 21 (black on white).
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let luminance = |c: Color32| {
        let [r, g, b, _] = c.to_array().map(|v| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Moves a colour towards another one until it stands out enough from the background.
fn until_contrast(color: Color32, towards: Color32, background: Color32, wanted: f32) -> Color32 {
    (0..=20)
        .map(|step| mix(color, towards, step as f32 / 20.0))
        .find(|c| contrast(*c, background) >= wanted)
        .unwrap_or(towards)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_accent_colour_stays_readable() {
        for r in (0..=255).step_by(51) {
            for g in (0..=255).step_by(51) {
                for b in (0..=255).step_by(51) {
                    let accent = Color32::from_rgb(r, g, b);
                    for dark in [false, true] {
                        let p = Palette::new(dark, accent);
                        assert!(contrast(p.accent_text, p.background) >= 4.5, "{accent:?} as text");
                        assert!(contrast(p.on_accent, p.accent) >= 4.5, "text on {accent:?}");
                        assert!(contrast(p.on_accent, p.accent_hover) >= 4.5, "text below the mouse");
                        assert!(contrast(p.accent, p.background) >= 2.2, "{accent:?} on the background");
                    }
                }
            }
        }
    }

    #[test]
    fn ordinary_text_is_easy_to_read() {
        for dark in [false, true] {
            let p = Palette::new(dark, DEFAULT_ACCENT);
            for background in [p.background, p.side, p.field] {
                assert!(contrast(p.text, background) >= 12.0);
                assert!(contrast(p.muted, background) >= 4.5);
                assert!(contrast(p.danger, background) >= 4.5);
                assert!(contrast(p.field_line, background) >= 3.0, "the edges of controls");
            }
        }
    }
}
