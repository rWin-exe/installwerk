//! The schema and the reference are generated from the comments in `project.rs`. This test keeps them up to
//! date. After a change, run `UPDATE_DOCS=1 cargo test -p installwerk-builder --test reference`.

use installwerk_builder::project::Setting;
use serde_json::Value;
use std::{fmt::Write, path::PathBuf};

fn compare(file: &str, expected: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(file);
    if std::env::var_os("UPDATE_DOCS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, expected).unwrap();
    }
    let actual = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(actual == expected, "{file} is outdated; run the tests again with UPDATE_DOCS=1");
}

#[test]
fn schema_is_up_to_date() {
    compare("schema/installwerk.schema.json", &format!("{:#}\n", installwerk_builder::project::schema()));
}

#[test]
fn reference_is_up_to_date() {
    let mut out = String::from(
        "# Project file reference\n\n\
         *Generated from the source code; changes belong into `crates/builder/src/project.rs`.*\n\n\
         A project is a file called `installwerk.toml`. Only `[app]` with a name and a version and one\n\
         `[[files]]` section are required.\n",
    );
    for setting in installwerk_builder::project::settings() {
        let path = &setting.path;
        let depth = path.matches('.').count();
        if depth == 0 || path == "shortcuts.extra" {
            let title = if setting.list { format!("[[{path}]]") } else { format!("[{path}]") };
            let _ =
                write!(out, "\n{} `{title}`\n\n{help}\n", "#".repeat(depth + 2), help = meaning(&setting));
            if path != "texts" {
                out.push_str("\n| Setting | Meaning | Default |\n|---|---|---|\n");
            }
        } else {
            row(&mut out, &setting);
        }
    }
    out.push_str("\n## Folders\n\nPaths on the target computer start with one of these:\n\n| Placeholder | Stands for |\n|---|---|\n");
    for (name, meaning) in installwerk_core::placeholder::FOLDERS {
        let _ = writeln!(out, "| `{{{name}}}` | {meaning} |");
    }
    out.push_str(
        "\n`{name}`, `{version}`, `{publisher}`, `{id}`, `{os}`, `{arch}`, `{target}` and `{env:NAME}` are filled in\n\
         while building. Write `{{` and `}}` for plain braces.\n",
    );
    compare("docs/reference.md", &out);
}

fn meaning(setting: &Setting) -> String {
    format!("{} {}", setting.help, setting.notation).trim_end().to_owned()
}

fn row(out: &mut String, setting: &Setting) {
    let name = setting.path.trim_start_matches("shortcuts.extra.");
    let name = if name == setting.path { setting.path.split_once('.').unwrap().1 } else { name };
    let mut meaning = meaning(setting).replace('|', "\\|");
    for (word, help) in &setting.values {
        let _ = write!(meaning, "<br>`{word}`: {help}");
    }
    let default = match &setting.default {
        _ if setting.required => "**required**".into(),
        Value::Null => String::new(),
        Value::String(s) if s.is_empty() => String::new(),
        Value::Array(a) if a.is_empty() => String::new(),
        value => format!("`{value}`"),
    };
    let _ = writeln!(out, "| `{name}` | {meaning} | {default} |");
}
