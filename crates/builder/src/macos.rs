//! Wraps the macOS runtime into an application bundle.

use crate::{
    packages::{Node, Tree},
    windows::png,
};
use anyhow::{Context, Result};
use image::{
    RgbaImage,
    imageops::{FilterType, resize},
};
use installwerk_core::{
    container::Content,
    manifest::{App, FileType, UrlScheme},
    text::escape_xml,
};
use plist::{Dictionary, Value};
use std::{collections::BTreeSet, io::Cursor, path::Path};

/// The application `Install <name>.app` with its name. `package` is a separate file, because nothing may be
/// attached to a signed program on macOS.
pub fn bundle(
    program: Vec<u8>,
    package: Vec<u8>,
    app: &App,
    icon: Option<&RgbaImage>,
) -> Result<(String, Tree)> {
    let name = format!("Install {}", app.name.replace(['/', ':'], "-"));
    let mut tree = Tree::default();
    let mut add = |path: &str, data: Vec<u8>, executable: bool| {
        let node = Node::File { content: Content::Bytes(data), executable };
        tree.add(&format!("{name}.app/Contents/{path}"), node);
    };
    add("Info.plist", info(app, &name, icon.is_some()).into_bytes(), false);
    add("PkgInfo", b"APPL????".to_vec(), false);
    add("MacOS/installer", program, true);
    if let Some(icon) = icon {
        add("Resources/icon.icns", icns(icon)?, false);
    }
    add("Resources/installer.pack", package, false);
    Ok((format!("{name}.app"), tree))
}

fn info(app: &App, name: &str, icon: bool) -> String {
    let numbers = app.version.trim_start_matches(['v', 'V']).split(['-', '+']).next().unwrap_or("1");
    let mut entries = vec![
        ("CFBundleDevelopmentRegion", "en".to_owned()),
        ("CFBundleDisplayName", escape_xml(name)),
        ("CFBundleExecutable", "installer".into()),
        ("CFBundleIdentifier", format!("{}.installer", escape_xml(&app.id))),
        ("CFBundleInfoDictionaryVersion", "6.0".into()),
        ("CFBundleName", escape_xml(name)),
        ("CFBundlePackageType", "APPL".into()),
        ("CFBundleShortVersionString", escape_xml(numbers)),
        ("CFBundleVersion", escape_xml(numbers)),
        ("LSApplicationCategoryType", "public.app-category.utilities".into()),
        ("LSMinimumSystemVersion", "11.0".into()),
        ("NSPrincipalClass", "NSApplication".into()),
    ];
    if icon {
        entries.push(("CFBundleIconFile", "icon".into()));
    }
    if !app.copyright.is_empty() {
        entries.push(("NSHumanReadableCopyright", escape_xml(&app.copyright)));
    }
    let lines: String =
        entries.iter().map(|(k, v)| format!("\t<key>{k}</key>\n\t<string>{v}</string>\n")).collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n{lines}\t<key>NSHighResolutionCapable</key>\n\t<true/>\n</dict>\n</plist>\n"
    )
}

/// What an application says about itself, no matter in which notation.
pub fn read_info(bundle: &Path) -> Option<Dictionary> {
    Value::from_file(bundle.join("Contents/Info.plist")).ok()?.into_dictionary()
}

/// Adds file types and link schemes to an application's Info.plist. Existing entries stay as they are. Returns nothing
/// if everything is there already.
pub fn add_metadata(
    original: &[u8],
    app: &App,
    types: &[FileType],
    schemes: &[UrlScheme],
) -> Result<Option<Vec<u8>>> {
    let mut value = Value::from_reader(Cursor::new(original)).context("the Info.plist cannot be read")?;
    let dict = value.as_dictionary_mut().context("the Info.plist has no dictionary")?;
    let mut changed = false;
    for file_type in types {
        if knows(dict, "CFBundleDocumentTypes", "CFBundleTypeExtensions", &file_type.extension) {
            continue;
        }
        let mut entry = Dictionary::new();
        entry.insert("CFBundleTypeName".into(), Value::String(file_type.name.get("en").to_owned()));
        entry.insert(
            "CFBundleTypeExtensions".into(),
            Value::Array(vec![Value::String(file_type.extension.clone())]),
        );
        entry.insert("CFBundleTypeRole".into(), Value::String("Editor".into()));
        entry.insert("LSHandlerRank".into(), Value::String("Default".into()));
        array(dict, "CFBundleDocumentTypes")?.push(Value::Dictionary(entry));
        changed = true;
    }
    let new = |scheme: &&str| !knows(dict, "CFBundleURLTypes", "CFBundleURLSchemes", scheme);
    let new: BTreeSet<&str> = schemes.iter().map(|s| s.scheme.as_str()).filter(new).collect();
    if !new.is_empty() {
        let mut entry = Dictionary::new();
        entry.insert("CFBundleURLName".into(), Value::String(app.id.clone()));
        let new = new.into_iter().map(|scheme| Value::String(scheme.to_owned())).collect();
        entry.insert("CFBundleURLSchemes".into(), Value::Array(new));
        array(dict, "CFBundleURLTypes")?.push(Value::Dictionary(entry));
        changed = true;
    }
    if !changed {
        return Ok(None);
    }
    let mut out = Vec::new();
    value.to_writer_xml(&mut out).context("the Info.plist cannot be written")?;
    Ok(Some(out))
}

/// Whether one of the entries in a group already lists a file ending or a scheme.
fn knows(dict: &Dictionary, group: &str, list: &str, text: &str) -> bool {
    let entries = dict.get(group).and_then(Value::as_array).into_iter().flatten();
    let lists = entries.filter_map(|entry| entry.as_dictionary()?.get(list)?.as_array());
    lists.flatten().any(|value| value.as_string() == Some(text))
}

fn array<'a>(dict: &'a mut Dictionary, key: &str) -> Result<&'a mut Vec<Value>> {
    if !dict.contains_key(key) {
        dict.insert(key.to_owned(), Value::Array(Vec::new()));
    }
    dict.get_mut(key)
        .and_then(Value::as_array_mut)
        .with_context(|| format!("{key} in the Info.plist is not a list"))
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
    fn file_types_and_links_are_added_without_losing_existing_ones() {
        let app = App { id: "com.example.notes".into(), name: "Notes".into(), ..Default::default() };
        let type_of = |extension: &str, name: &str| FileType {
            extension: extension.into(),
            name: name.into(),
            mime: String::new(),
            target: "{app}/Notes.app".into(),
            when: Default::default(),
        };
        let link = |scheme: &str| UrlScheme {
            scheme: scheme.into(),
            target: "{app}/Notes.app".into(),
            when: Default::default(),
        };
        let original = br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key>
	<string>Notes</string>
	<key>CFBundleDocumentTypes</key>
	<array>
		<dict>
			<key>CFBundleTypeName</key>
			<string>Text</string>
			<key>CFBundleTypeExtensions</key>
			<array>
				<string>txt</string>
			</array>
		</dict>
	</array>
	<key>CFBundleURLTypes</key>
	<array>
		<dict>
			<key>CFBundleURLName</key>
			<string>Sign in</string>
			<key>CFBundleURLSchemes</key>
			<array>
				<string>existing</string>
			</array>
		</dict>
	</array>
</dict>
</plist>
"#;
        let types = [type_of("note", "Note"), type_of("txt", "Text")];
        let links = [link("acme-notes"), link("existing")];
        let once = add_metadata(original, &app, &types, &links).unwrap().unwrap();
        let value = Value::from_reader(Cursor::new(&once)).unwrap();
        let dict = value.as_dictionary().unwrap();
        assert_eq!(dict.get("CFBundleName").and_then(Value::as_string), Some("Notes"));
        let documents = dict.get("CFBundleDocumentTypes").and_then(Value::as_array).unwrap();
        assert_eq!(documents.len(), 2, "txt was already there");
        assert!(documents.iter().any(|d| {
            d.as_dictionary()
                .and_then(|d| d.get("CFBundleTypeExtensions"))
                .and_then(Value::as_array)
                .is_some_and(|a| a.iter().any(|e| e.as_string() == Some("note")))
        }));
        let urls = dict.get("CFBundleURLTypes").and_then(Value::as_array).unwrap();
        let names = |entry: &Value| {
            let schemes =
                entry.as_dictionary().unwrap().get("CFBundleURLSchemes").unwrap().as_array().unwrap();
            schemes.iter().filter_map(Value::as_string).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(
            urls.iter().map(names).collect::<Vec<_>>(),
            ["existing", "acme-notes"],
            "others stay alone"
        );

        // Then there is nothing left to do.
        assert_eq!(add_metadata(&once, &app, &types, &links).unwrap(), None);
        // No list appears that has nothing in it.
        let once = add_metadata(b"<plist><dict/></plist>", &app, &[], &links).unwrap().unwrap();
        assert!(!String::from_utf8(once).unwrap().contains("CFBundleDocumentTypes"));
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
