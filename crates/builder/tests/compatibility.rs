//! Projects that were written for earlier versions keep working.

use installwerk_builder::{Loaded, Severity, compile, project::settings};
use std::{fs, path::Path};

/// One file for each version that has brought new settings.
const PROJECTS: [&str; 4] = [
    include_str!("compatibility/version-1.toml"),
    include_str!("compatibility/version-1.2.toml"),
    include_str!("compatibility/version-1.3.toml"),
    include_str!("compatibility/version-1.4.toml"),
];

#[test]
fn projects_for_earlier_versions_keep_working() {
    for text in PROJECTS {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, data: &[u8]| {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        };
        for name in ["dist/tool", "dist/tool.exe", "dist/extra.txt", "license.txt"] {
            write(name, b"text");
        }
        write("dist/server.json", b"{ \"port\": {answer:port} }");
        let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/notes/assets/icon.png");
        write("icon.png", &fs::read(icon).unwrap());
        write("installwerk.toml", text.as_bytes());

        let loaded = Loaded::open(dir.path()).unwrap().unwrap_or_else(|p| panic!("{}", p.diagnostic));
        let messages = compile::check(&loaded);
        let errors: Vec<String> =
            messages.iter().filter(|m| m.severity == Severity::Error).map(ToString::to_string).collect();
        assert!(errors.is_empty(), "{errors:#?}");
    }

    // The files show what they promise: nothing that exists today is missing.
    let missing: Vec<_> = settings()
        .into_iter()
        .map(|s| s.path)
        .filter(|path| {
            let name = path.rsplit('.').next().unwrap_or_default();
            !PROJECTS.iter().flat_map(|text| text.lines()).any(|line| {
                line.starts_with(&format!("{name} "))
                    || line.contains(&format!("{{ {name} "))
                    || line.contains(&format!(", {name} ="))
                    || line.starts_with(&format!("[{path}]"))
                    || line.starts_with(&format!("[{path}."))
                    || line.starts_with(&format!("[[{path}]]"))
            })
        })
        .collect();
    assert_eq!(missing, Vec::<String>::new());
}
