//! Fonts: a bundled one for European languages, fonts of the system for everything else.

use egui::{
    Context, FontData, FontDefinitions, FontFamily, FontId,
    epaint::text::{FallbackRequest, FontInsert, FontPriority, FontProvider, InsertFontFamily},
};
use skrifa::{FontRef, MetadataProvider};
use std::sync::{Arc, Mutex};

const REGULAR: &[u8] = include_bytes!("../assets/Inter-Regular.ttf");
const SEMIBOLD: &[u8] = include_bytes!("../assets/Inter-SemiBold.ttf");

fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

/// Finds fonts of the system for characters that the bundled one lacks, such as Chinese or Japanese.
#[derive(Default)]
pub struct SystemFonts {
    /// The same character looks different in Chinese and Japanese, so the language matters.
    language: Mutex<String>,
}

impl SystemFonts {
    pub fn set_language(&self, code: &str) {
        *self.language.lock().unwrap_or_else(|e| e.into_inner()) = code.to_owned();
    }
}

impl FontProvider for SystemFonts {
    fn font_for(&self, request: &FallbackRequest<'_>) -> Option<FontInsert> {
        let character = request.cluster.chars().next()?;
        let language = self.language.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let (name, bytes, index) =
            candidates(character, &language).into_iter().find_map(|(path, index)| {
                let bytes = std::fs::read(&path).ok()?;
                let font = FontRef::from_index(&bytes, index).ok()?;
                font.charmap().map(character)?;
                Some((path, bytes, index))
            })?;
        let mut data = FontData::from_owned(bytes);
        data.index = index;
        let families = [FontFamily::Proportional, bold_family(), FontFamily::Monospace]
            .map(|family| InsertFontFamily { family, priority: FontPriority::Lowest });
        Some(FontInsert::new(&name, data, families.to_vec()))
    }
}

pub fn install(ctx: &Context) -> Arc<SystemFonts> {
    let mut fonts = FontDefinitions::empty();
    for (name, bytes, families) in [
        ("regular", REGULAR, vec![FontFamily::Proportional, FontFamily::Monospace]),
        ("semibold", SEMIBOLD, vec![bold_family()]),
    ] {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
        for family in families {
            fonts.families.entry(family).or_default().push(name.into());
        }
    }
    ctx.set_fonts(fonts);
    let system = Arc::new(SystemFonts::default());
    ctx.add_font_provider(system.clone());
    system
}

/// Files that probably contain a character, the best one first.
#[cfg(windows)]
fn candidates(character: char, language: &str) -> Vec<(String, u32)> {
    let folder = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let chinese = if language.contains("TW") || language.contains("Hant") { "msjh.ttc" } else { "msyh.ttc" };
    let asian: &[&str] = match language.split('-').next() {
        Some("ja") => &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc", "msyh.ttc", "malgun.ttf"],
        Some("ko") => &["malgun.ttf", "msyh.ttc", "YuGothM.ttc"],
        _ => &["msyh.ttc", "msjh.ttc", "simsun.ttc", "YuGothM.ttc", "malgun.ttf"],
    };
    let others = ["segoeui.ttf", "seguisym.ttf", "Nirmala.ttc", "Nirmala.ttf", "LeelawUI.ttf", "ebrima.ttf"];
    let is_asian = character >= '\u{2e80}';
    let first = if is_asian && language.starts_with("zh") { Some(chinese) } else { None };
    let (one, two): (&[&str], &[&str]) = if is_asian { (asian, &others) } else { (&others, asian) };
    first
        .into_iter()
        .chain(one.iter().chain(two).copied())
        .map(|f| (format!("{folder}\\Fonts\\{f}"), 0))
        .collect()
}

#[cfg(target_os = "macos")]
fn candidates(_: char, language: &str) -> Vec<(String, u32)> {
    let system = "/System/Library/Fonts";
    let mut files = vec![
        format!("{system}/PingFang.ttc"),
        format!("{system}/Hiragino Sans GB.ttc"),
        format!("{system}/ヒラギノ角ゴシック W3.ttc"),
        format!("{system}/AppleSDGothicNeo.ttc"),
        format!("{system}/STHeiti Light.ttc"),
        format!("{system}/SFNS.ttf"),
        format!("{system}/Apple Symbols.ttf"),
        format!("{system}/Supplemental/Arial Unicode.ttf"),
    ];
    let preferred = match language.split('-').next() {
        Some("ja") => 2,
        Some("ko") => 3,
        _ => 0,
    };
    let first = files.remove(preferred);
    files.insert(0, first);
    files.into_iter().map(|f| (f, 0)).collect()
}

/// Asks the font configuration of the system, which every desktop has.
#[cfg(all(unix, not(target_os = "macos")))]
fn candidates(character: char, language: &str) -> Vec<(String, u32)> {
    let pattern = format!("sans-serif:lang={}:charset={:x}", language.to_lowercase(), character as u32);
    let output = std::process::Command::new("fc-match").args(["-f", "%{file}\n%{index}", &pattern]).output();
    let text = output.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let mut lines = text.lines();
    match (lines.next(), lines.next()) {
        (Some(file), index) if !file.is_empty() => {
            // The upper bits name a style of a variable font.
            let index = index.and_then(|i| i.trim().parse::<u32>().ok()).unwrap_or(0) & 0xffff;
            vec![(file.to_owned(), index)]
        }
        _ => Vec::new(),
    }
}
