//! Wraps the macOS runtime into an application bundle.

use crate::{windows::png, zip::Zip};
use anyhow::Result;
use image::{
    RgbaImage,
    imageops::{FilterType, resize},
};
use installwerk_core::manifest::App;
use std::io::Write;

/// Writes `Install <name>.app` into an archive. `package` is stored as separate file, because nothing may be
/// attached to a signed program on macOS.
pub fn bundle<W: Write>(
    out: W,
    program: &[u8],
    package: &[u8],
    app: &App,
    icon: Option<&RgbaImage>,
) -> Result<W> {
    let name = format!("Install {}", app.name.replace(['/', ':'], "-"));
    let mut zip = Zip::new(out);
    let contents = format!("{name}.app/Contents");
    for folder in
        [&format!("{name}.app"), &contents, &format!("{contents}/MacOS"), &format!("{contents}/Resources")]
    {
        zip.folder(folder)?;
    }
    zip.file(&format!("{contents}/Info.plist"), info(app, &name, icon.is_some()).as_bytes(), false)?;
    zip.file(&format!("{contents}/PkgInfo"), b"APPL????", false)?;
    zip.file(&format!("{contents}/MacOS/installer"), program, true)?;
    if let Some(icon) = icon {
        zip.file(&format!("{contents}/Resources/icon.icns"), &icns(icon)?, false)?;
    }
    zip.file(&format!("{contents}/Resources/installer.pack"), package, false)?;
    zip.finish()
}

fn info(app: &App, name: &str, icon: bool) -> String {
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let numbers = app.version.trim_start_matches(['v', 'V']).split(['-', '+']).next().unwrap_or("1");
    let mut entries = vec![
        ("CFBundleDevelopmentRegion", "en".to_owned()),
        ("CFBundleDisplayName", safe(name)),
        ("CFBundleExecutable", "installer".into()),
        ("CFBundleIdentifier", format!("{}.installer", safe(&app.id))),
        ("CFBundleInfoDictionaryVersion", "6.0".into()),
        ("CFBundleName", safe(name)),
        ("CFBundlePackageType", "APPL".into()),
        ("CFBundleShortVersionString", safe(numbers)),
        ("CFBundleVersion", safe(numbers)),
        ("LSApplicationCategoryType", "public.app-category.utilities".into()),
        ("LSMinimumSystemVersion", "11.0".into()),
        ("NSPrincipalClass", "NSApplication".into()),
    ];
    if icon {
        entries.push(("CFBundleIconFile", "icon".into()));
    }
    if !app.copyright.is_empty() {
        entries.push(("NSHumanReadableCopyright", safe(&app.copyright)));
    }
    let lines: String =
        entries.iter().map(|(k, v)| format!("\t<key>{k}</key>\n\t<string>{v}</string>\n")).collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n{lines}\t<key>NSHighResolutionCapable</key>\n\t<true/>\n</dict>\n</plist>\n"
    )
}

/// The icon in all sizes that macOS asks for, each as PNG with a four-letter name.
pub fn icns(icon: &RgbaImage) -> Result<Vec<u8>> {
    let kinds: [(&[u8; 4], u32); 8] = [
        (b"ic11", 32),
        (b"ic12", 64),
        (b"ic07", 128),
        (b"ic13", 256),
        (b"ic08", 256),
        (b"ic14", 512),
        (b"ic09", 512),
        (b"ic10", 1024),
    ];
    let largest = icon.width().max(256);
    let mut out = b"icns\0\0\0\0".to_vec();
    for (kind, size) in kinds.into_iter().filter(|(_, size)| *size <= largest) {
        let data = png(&resize(icon, size, size, FilterType::Lanczos3))?;
        out.extend(kind);
        out.extend((data.len() as u32 + 8).to_be_bytes());
        out.extend(data);
    }
    let len = out.len() as u32;
    out[4..8].copy_from_slice(&len.to_be_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn special_characters_do_not_break_the_description() {
        let app = App {
            name: "Cut & <Paste>".into(),
            id: "a.b".into(),
            version: "v2.1-beta".into(),
            ..Default::default()
        };
        let text = info(&app, &app.name, true);
        assert!(text.contains("<string>Cut &amp; &lt;Paste&gt;</string>"));
        assert!(text.contains("<key>CFBundleShortVersionString</key>\n\t<string>2.1</string>"));
    }

    #[test]
    fn the_icon_file_lists_its_own_size() {
        let icon = icns(&RgbaImage::new(300, 300)).unwrap();
        assert_eq!(u32::from_be_bytes(icon[4..8].try_into().unwrap()) as usize, icon.len());
        let mut at = 8;
        let mut kinds = Vec::new();
        while at < icon.len() {
            kinds.push(String::from_utf8_lossy(&icon[at..at + 4]).into_owned());
            assert_eq!(&icon[at + 8..at + 12], b"\x89PNG");
            at += u32::from_be_bytes(icon[at + 4..at + 8].try_into().unwrap()) as usize;
        }
        assert_eq!(kinds, ["ic11", "ic12", "ic07", "ic13", "ic08"], "nothing is enlarged");
    }
}
