//! Examples in the documents are copied, so every one of them has to work.

use installwerk_builder::load;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn documents() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = vec![root.join("README.md"), root.join("README.de.md")];
    for folder in ["docs", "docs/de"] {
        files.extend(fs::read_dir(root.join(folder)).unwrap().map(|e| e.unwrap().path()));
    }
    files.retain(|f| f.extension().is_some_and(|e| e == "md"));
    files
}

#[test]
fn every_example_can_be_read() {
    let mut count = 0;
    for file in documents() {
        let text = fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
        // The reference is generated from the program itself and shows parts of sections.
        if file.ends_with("reference.md") {
            continue;
        }
        for example in text.split("```toml\n").skip(1).map(|rest| rest.split("```").next().unwrap()) {
            // In lists, examples are indented.
            let indent = example.len() - example.trim_start_matches(' ').len();
            let example: String =
                example.lines().map(|l| format!("{}\n", l.get(indent..).unwrap_or(""))).collect();
            // A few examples only show one line of the section that the text is about.
            let example =
                if example.starts_with("url = ") { format!("[publish]\n{example}") } else { example };
            let app = if example.contains("[app]") { "" } else { "[app]\nname = \"A\"\nversion = \"1\"\n" };
            let project = format!("{app}{example}");
            if let Err(e) = load::parse(&project) {
                panic!("{}: {e}\n{project}", file.display());
            }
            count += 1;
        }
    }
    assert!(count > 40, "only {count} examples were found");
}

#[test]
fn every_link_leads_somewhere() {
    for file in documents() {
        let text = fs::read_to_string(&file).unwrap();
        let folder = file.parent().unwrap();
        let links = text.split("](").skip(1).filter_map(|rest| rest.split(')').next());
        let pictures = text.split("src=\"").skip(1).filter_map(|rest| rest.split('"').next());
        for link in links.chain(pictures).filter(|l| !l.contains("://") && !l.starts_with('#')) {
            let path = link.split('#').next().unwrap();
            assert!(folder.join(path).exists(), "{}: {link} does not exist", file.display());
        }
    }
}

/// The page of a release shows this section, and so does the window that offers the new version.
#[test]
fn the_changelog_knows_the_current_version() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let heading = format!("## {} – ", env!("CARGO_PKG_VERSION"));
    let text = fs::read_to_string(root.join("CHANGELOG.md")).unwrap();
    assert!(
        text.lines().any(|line| line.starts_with(&heading)),
        "a section starting with {heading:?} is missing"
    );
    if cfg!(unix) {
        let script = root.join("setup/changes.sh");
        let out = Command::new("sh").arg(script).args([env!("CARGO_PKG_VERSION"), "plain"]).output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        // The window only shows text, so nothing of the notation may be left.
        let is_emphasized = text.split('*').skip(1).any(|rest| rest.starts_with(char::is_alphabetic));
        let is_plain = !["**", "`", "]("].iter().any(|sign| text.contains(sign)) && !is_emphasized;
        assert!(text.starts_with("• ") && is_plain, "{text}");
    }
}
