//! Installers have to understand what earlier versions have left on the computer, or they could neither
//! upgrade nor remove it. So this file is never changed.

use installwerk_core::{
    manifest::Scope,
    record::{Item, RECORD_FILE, Record},
};
use std::fs;

#[test]
fn records_of_version_1_stay_readable() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(RECORD_FILE), include_str!("compatibility/record-1.json")).unwrap();
    let record = Record::load(dir.path()).unwrap().unwrap();
    assert_eq!((record.app.id.as_str(), record.app.version.as_str()), ("acme.notes", "1.0.0"));
    assert_eq!(record.choices.scope, Scope::Machine);
    assert!(record.choices.components.contains("manual") && record.known.contains("templates"));
    assert_eq!(record.choices.answers["port"], "8080");
    assert_eq!(record.items.len(), 9);
    assert!(matches!(&record.items[8], Item::Undo(run) if run.args == ["--forget"]));

    // Whatever is written today looks the same.
    let again: serde_json::Value = serde_json::from_slice(&record.to_bytes()).unwrap();
    let before: serde_json::Value =
        serde_json::from_str(include_str!("compatibility/record-1.json")).unwrap();
    assert_eq!(again["items"], before["items"]);
    assert_eq!(again["choices"], before["choices"]);
}
