//! What editors, the Studio and the documentation know about project files. All of it comes from the comments at the
//! settings themselves.

use super::Project;
use schemars::JsonSchema;
use std::collections::BTreeMap;

/// The JSON Schema that gives editors completion and help for project files.
pub fn schema() -> serde_json::Value {
    let mut schema = serde_json::to_value(schemars::schema_for!(Project)).expect("the schema is plain data");
    schema["title"] = "Installwerk project".into();
    schema
}

/// One setting with its explanation, taken from the comments in this file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setting {
    /// For example `files.from`. A whole section has a name without dot.
    pub path: String,
    /// What it is good for.
    pub help: String,
    /// How to write it into the file, if that is not obvious.
    pub notation: String,
    /// The words that can be chosen, with their explanations.
    pub values: Vec<(String, String)>,
    pub required: bool,
    pub default: serde_json::Value,
    /// There can be several of them.
    pub list: bool,
}

/// All settings of a project file in their usual order.
pub fn settings() -> Vec<Setting> {
    let schema = schema();
    let mut all = Vec::new();
    collect_settings(&schema, &schema, "", &mut all);
    all
}

fn collect_settings(
    schema: &serde_json::Value,
    table: &serde_json::Value,
    prefix: &str,
    all: &mut Vec<Setting>,
) {
    let text = |item: &serde_json::Value| {
        let (help, notation) =
            item["description"].as_str().map(|t| t.split_once("\n\n").unwrap_or((t, "")))?;
        Some((help.replace('\n', " "), notation.replace('\n', " ")))
    };
    for (key, item) in table["properties"].as_object().into_iter().flatten() {
        let (kind, list) = resolve(schema, item);
        let path = format!("{prefix}{key}");
        let values = kind["oneOf"].as_array().into_iter().flatten();
        let (help, notation) = text(item).or_else(|| text(kind)).unwrap_or_default();
        all.push(Setting {
            help,
            notation,
            values: values
                .filter_map(|v| Some((v["const"].as_str()?.to_owned(), text(v).unwrap_or_default().0)))
                .collect(),
            required: table["required"].as_array().is_some_and(|r| r.iter().any(|v| v == key)),
            default: item["default"].clone(),
            list,
            path: path.clone(),
        });
        // Values that differ between systems are one setting, not three.
        if !item.to_string().contains("PerSystem") {
            collect_settings(schema, kind, &format!("{path}."), all);
        }
    }
}

/// Follows references; the flag says whether it is a list.
fn resolve<'a>(schema: &'a serde_json::Value, item: &'a serde_json::Value) -> (&'a serde_json::Value, bool) {
    if let Some(reference) = item["$ref"].as_str() {
        return (&schema["$defs"][reference.rsplit('/').next().unwrap_or_default()], false);
    }
    if item["items"].is_object() {
        return (resolve(schema, &item["items"]).0, true);
    }
    match item["anyOf"].as_array().and_then(|a| a.first()) {
        Some(first) if first["$ref"].is_string() => resolve(schema, first),
        _ => (item, false),
    }
}

// Types of the core crate as they appear in the schema.

/// One text for everybody or one per language: `{ en = "Notes", de = "Notizen" }`.
#[derive(JsonSchema)]
#[serde(untagged)]
#[allow(dead_code)]
pub enum TextSchema {
    Same(String),
    PerLanguage(BTreeMap<String, String>),
}

#[derive(JsonSchema)]
#[serde(untagged)]
#[allow(dead_code)]
pub enum RegistryDataSchema {
    Number(u32),
    Text(String),
    List(Vec<String>),
}

#[derive(JsonSchema)]
#[allow(dead_code)]
pub enum PlatformSchema {
    #[serde(rename = "windows")]
    Windows,
    #[serde(rename = "windows-x64")]
    WindowsX64,
    #[serde(rename = "windows-arm64")]
    WindowsArm64,
    #[serde(rename = "macos")]
    Macos,
    #[serde(rename = "macos-x64")]
    MacosX64,
    #[serde(rename = "macos-arm64")]
    MacosArm64,
    #[serde(rename = "linux")]
    Linux,
    #[serde(rename = "linux-x64")]
    LinuxX64,
    #[serde(rename = "linux-arm64")]
    LinuxArm64,
    #[serde(rename = "freebsd")]
    Freebsd,
    #[serde(rename = "freebsd-x64")]
    FreebsdX64,
    #[serde(rename = "freebsd-arm64")]
    FreebsdArm64,
}

#[derive(JsonSchema)]
#[serde(rename_all = "lowercase")]
#[allow(dead_code)]
pub enum KindSchema {
    /// Any text.
    Text,
    /// A whole number.
    Number,
    /// Hidden while typing and never stored anywhere.
    Password,
    /// One of several alternatives.
    Choice,
    /// A folder on the computer.
    Folder,
    /// A file that exists on the computer.
    File,
    /// Yes or no; the answer is `true` or `false`.
    Checkbox,
}

#[derive(JsonSchema)]
#[serde(rename_all = "lowercase")]
#[allow(dead_code)]
pub enum ThemeSchema {
    /// Follows the setting of the computer.
    Auto,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

#[derive(JsonSchema)]
#[serde(rename_all = "lowercase")]
#[allow(dead_code)]
pub enum StyleSchema {
    /// Leads through several pages and explains every step.
    Guided,
    /// A single click is enough. Whoever wants to know more can open the details.
    Express,
}
