//! The schema and the reference are generated from the comments in `project.rs`. This test keeps them up to
//! date. After a change, run `UPDATE_DOCS=1 cargo test -p installwerk-builder --test reference`.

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
    let schema = installwerk_builder::project::schema();
    let mut out = String::from(
        "# Project file reference\n\n\
         *Generated from the source code; changes belong into `crates/builder/src/project.rs`.*\n\n\
         A project is a file called `installwerk.toml`. Only `[app]` with a name and a version and one\n\
         `[[files]]` section are required.\n",
    );
    let required =
        |table: &Value, key: &str| table["required"].as_array().is_some_and(|r| r.iter().any(|v| v == key));
    for (name, property) in schema["properties"].as_object().unwrap() {
        let (item, list) = resolve(&schema, property);
        let title = if list { format!("[[{name}]]") } else { format!("[{name}]") };
        let _ = write!(out, "\n## `{title}`\n\n{}\n", text(property).unwrap_or_default());
        let Some(settings) = item["properties"].as_object() else { continue };
        out.push_str("\n| Setting | Meaning | Default |\n|---|---|---|\n");
        for (key, setting) in settings {
            if key == "extra" {
                continue;
            }
            row(&mut out, &schema, key, setting, required(item, key));
        }
        if let Some(extra) = settings.get("extra") {
            let (item, _) = resolve(&schema, extra);
            let _ = write!(out, "\n### `[[{name}.extra]]`\n\n{}\n", text(extra).unwrap_or_default());
            out.push_str("\n| Setting | Meaning | Default |\n|---|---|---|\n");
            for (key, setting) in item["properties"].as_object().unwrap() {
                row(&mut out, &schema, key, setting, required(item, key));
            }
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

fn row(out: &mut String, schema: &Value, key: &str, setting: &Value, required: bool) {
    let mut meaning = text(setting).or_else(|| text(resolve(schema, setting).0)).unwrap_or_default();
    // Lists of fixed words explain themselves.
    if let Some(values) = resolve(schema, setting).0["oneOf"].as_array() {
        for value in values.iter().filter(|v| v["const"].is_string()) {
            let _ = write!(
                meaning,
                "<br>`{}`: {}",
                value["const"].as_str().unwrap(),
                text(value).unwrap_or_default()
            );
        }
    }
    let default = match &setting["default"] {
        _ if required => "**required**".into(),
        Value::Null => String::new(),
        Value::String(s) if s.is_empty() => String::new(),
        Value::Array(a) if a.is_empty() => String::new(),
        value => format!("`{value}`"),
    };
    let _ = writeln!(out, "| `{key}` | {meaning} | {default} |");
}

/// Follows references; the flag says whether it is a list.
fn resolve<'a>(schema: &'a Value, item: &'a Value) -> (&'a Value, bool) {
    if let Some(reference) = item["$ref"].as_str() {
        return (&schema["$defs"][reference.rsplit('/').next().unwrap()], false);
    }
    if item["items"].is_object() {
        return (resolve(schema, &item["items"]).0, true);
    }
    if let Some(first) = item["anyOf"].as_array().and_then(|a| a.first()).filter(|f| f["$ref"].is_string()) {
        return resolve(schema, first);
    }
    (item, false)
}

fn text(item: &Value) -> Option<String> {
    Some(item["description"].as_str()?.replace('\n', " ").replace('|', "\\|"))
}
