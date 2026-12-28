//! Fonts: a bundled one for European languages, fonts of the system for everything else.

use egui::{
    Context, FontData, FontDefinitions, FontFamily, FontId,
    epaint::text::{FallbackRequest, FontInsert, FontPriority, FontProvider, InsertFontFamily},
};
use installwerk_core::container::unpack;
use skrifa::{FontRef, MetadataProvider};
use std::sync::{Arc, Mutex, OnceLock};

/// Regular and semi-bold letters, as `build.rs` has packed them.
fn bundled() -> [&'static [u8]; 2] {
    static ALL: OnceLock<Vec<u8>> = OnceLock::new();
    let packed = include_bytes!(concat!(env!("OUT_DIR"), "/fonts.xz"));
    let all = ALL.get_or_init(|| unpack(packed, None).expect("nobody can change the fonts"));
    let (size, fonts) = all.split_first_chunk().expect("the size comes first");
    fonts.split_at(u32::from_le_bytes(*size) as usize).into()
}

fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

/// Letters of the alphabets that join their letters, Arabic, Persian and Urdu. All of them have to come from
/// one font: a word falls apart where one letter comes from another font than its neighbour.
const JOINED: &str = "ابتةثجحخدذرزسشصضطظعغفقكلمنهوىيءآأإؤئپچژگکیٹڈڑںھہۃے";

fn is_joined(character: char) -> bool {
    matches!(character, '\u{0600}'..='\u{06ff}' | '\u{0750}'..='\u{077f}' | '\u{08a0}'..='\u{08ff}')
}

/// Finds fonts of the system for characters that the bundled one lacks, such as Chinese or Japanese.
pub struct SystemFonts {
    /// The same character looks different in Chinese and Japanese, so the language matters.
    language: Mutex<String>,
    /// A font for code, which only the Studio brings along.
    monospace: Option<&'static [u8]>,
    /// Whether a font for a joined alphabet was put in front.
    prepared: Mutex<bool>,
}

impl SystemFonts {
    pub fn set_language(&self, code: &str) {
        *self.language.lock().unwrap_or_else(|e| e.into_inner()) = code.to_owned();
    }

    fn language(&self) -> String {
        self.language.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Call this in every pass. In languages with a joined alphabet, their font has to be there before any
    /// other one that only knows some of the letters.
    pub fn prepare(&self, ctx: &Context) {
        let language = self.language();
        let wanted = ["ar", "fa", "ur"].contains(&language.split('-').next().unwrap_or_default());
        let mut prepared = self.prepared.lock().unwrap_or_else(|e| e.into_inner());
        if *prepared == wanted {
            return;
        }
        *prepared = wanted;
        let mut fonts = definitions(self.monospace);
        if wanted && let Some((name, data)) = load('\u{06c1}', &language, JOINED) {
            fonts.font_data.insert(name.clone(), Arc::new(data));
            for family in fonts.families.values_mut() {
                family.push(name.clone());
            }
        }
        ctx.set_fonts(fonts);
        ctx.request_repaint();
    }
}

/// The first font of the system that has the character and all `others`.
fn load(character: char, language: &str, others: &str) -> Option<(String, FontData)> {
    candidates(character, language).into_iter().find_map(|(path, index)| {
        let bytes = std::fs::read(&path).ok()?;
        let font = FontRef::from_index(&bytes, index).ok()?;
        let letters = font.charmap();
        letters.map(character)?;
        others.chars().all(|c| letters.map(c).is_some()).then_some(())?;
        let mut data = FontData::from_owned(bytes);
        data.index = index;
        Some((path, data))
    })
}

impl FontProvider for SystemFonts {
    fn font_for(&self, request: &FallbackRequest<'_>) -> Option<FontInsert> {
        let character = request.cluster.chars().next()?;
        let language = self.language();
        let whole = is_joined(character).then(|| load(character, &language, JOINED)).flatten();
        let (name, data) = whole.or_else(|| load(character, &language, ""))?;
        let families = [FontFamily::Proportional, bold_family(), FontFamily::Monospace]
            .map(|family| InsertFontFamily { family, priority: FontPriority::Lowest });
        Some(FontInsert::new(&name, data, families.to_vec()))
    }
}

/// The fonts that come with the program.
fn definitions(monospace: Option<&'static [u8]>) -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    let [regular, semibold] = bundled();
    for (name, bytes, families) in [
        ("regular", regular, vec![FontFamily::Proportional, FontFamily::Monospace]),
        ("semibold", semibold, vec![bold_family()]),
    ] {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
        for family in families {
            fonts.families.entry(family).or_default().push(name.into());
        }
    }
    if let Some(bytes) = monospace {
        fonts.font_data.insert("mono".into(), Arc::new(FontData::from_static(bytes)));
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "mono".into());
    }
    fonts
}

pub fn install(ctx: &Context) -> Arc<SystemFonts> {
    install_with(ctx, None)
}

/// Like [`install`], with a font for code.
pub fn install_with(ctx: &Context, monospace: Option<&'static [u8]>) -> Arc<SystemFonts> {
    ctx.set_fonts(definitions(monospace));
    let system = Arc::new(SystemFonts { language: Mutex::default(), monospace, prepared: Mutex::default() });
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
        format!("{system}/SFArabic.ttf"),
        format!("{system}/SFHebrew.ttf"),
        format!("{system}/GeezaPro.ttc"),
        format!("{system}/Kohinoor.ttc"),
        format!("{system}/KohinoorBangla.ttc"),
        format!("{system}/ThonburiUI.ttc"),
        format!("{system}/Supplemental/Thonburi.ttc"),
        format!("{system}/Hiragino Sans GB.ttc"),
        format!("{system}/ヒラギノ角ゴシック W3.ttc"),
        format!("{system}/AppleSDGothicNeo.ttc"),
        format!("{system}/STHeiti Light.ttc"),
        format!("{system}/SFNS.ttf"),
        format!("{system}/Apple Symbols.ttf"),
        format!("{system}/Supplemental/Arial Unicode.ttf"),
    ];
    let preferred = match language.split('-').next() {
        Some("ja") => "ヒラギノ",
        Some("ko") => "SDGothic",
        _ => "PingFang",
    };
    let preferred = files.iter().position(|f| f.contains(preferred)).unwrap_or(0);
    let first = files.remove(preferred);
    files.insert(0, first);
    files.into_iter().map(|f| (f, 0)).collect()
}

/// Asks the font configuration of the system, which every desktop has.
#[cfg(all(unix, not(target_os = "macos")))]
fn candidates(character: char, language: &str) -> Vec<(String, u32)> {
    let ask = |options: &[&str], pattern: String| {
        let format = ["-f", "%{file}\t%{index}\n", &pattern];
        let output = std::process::Command::new("fc-match").args(options).args(format).output();
        let text = output.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        let found =
            text.lines().filter_map(|line| line.split_once('\t')).filter(|(file, _)| !file.is_empty());
        // The upper bits of the index name a style of a variable font.
        let font = |(file, index): (&str, &str)| (file.to_owned(), index.parse().unwrap_or(0) & 0xffff);
        found.map(font).collect::<Vec<_>>()
    };
    if !is_joined(character) {
        let pattern = format!("sans-serif:lang={}:charset={:x}", language.to_lowercase(), character as u32);
        return ask(&[], pattern);
    }
    // Some fonts only know the letters of Arabic itself, so several are tried. Urdu is often offered in a
    // slanted style that needs much more height than a line has, so the ordinary style is asked for.
    let mut fonts = ask(&[], "Noto Sans Arabic".to_owned());
    fonts.extend(ask(&[], "Noto Naskh Arabic".to_owned()));
    fonts.extend(ask(&["-s"], format!("sans-serif:lang=ar:charset={:x}", character as u32)));
    fonts
}
