//! Puts together what gets installed with Installwerk itself; `setup/installwerk.toml` packs it afterwards.
//!
//! `cargo run -p installwerk-builder --example prepare -- PROGRAMS RUNTIMES VERSION`
//!
//! `PROGRAMS` contains a folder for each system, such as `windows-x64`, with `installwerk` and
//! `installwerk-studio`.

use anyhow::{Context, Result};
use installwerk_builder::{macos, windows};
use installwerk_core::manifest::App;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

const NAMES: [(&str, &str); 2] =
    [("installwerk", "Installwerk command line"), ("installwerk-studio", "Installwerk Studio")];

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let [programs, runtimes, version] = args.as_slice() else {
        anyhow::bail!("expected are three arguments: PROGRAMS RUNTIMES VERSION")
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let icon = image::open(root.join("crates/studio/assets/icon.png"))?.into_rgba8();
    let output = root.join("setup/dist");
    if output.exists() {
        fs::remove_dir_all(&output)?;
    }
    let mut systems: Vec<PathBuf> = fs::read_dir(programs)?.map(|e| Ok(e?.path())).collect::<Result<_>>()?;
    systems.sort();
    for from in systems {
        let system = from.file_name().context("no name")?.to_string_lossy().into_owned();
        let to = output.join(&system);
        let (code, data) = if system.starts_with("macos") {
            let contents = to.join("Installwerk.app/Contents");
            (contents.join("MacOS"), contents.join("Resources"))
        } else {
            (to.clone(), to.clone())
        };
        fs::create_dir_all(&code)?;
        fs::create_dir_all(data.join("runtimes"))?;
        let ending = if system.starts_with("windows") { ".exe" } else { "" };
        for (file, name) in NAMES {
            let path = from.join(format!("{file}{ending}"));
            let mut program = fs::read(&path).with_context(|| path.display().to_string())?;
            if system.starts_with("windows") {
                let app = App {
                    name: name.into(),
                    version: version.clone(),
                    publisher: "Installwerk".into(),
                    copyright: "MIT licence".into(),
                    ..App::default()
                };
                program = windows::brand(&program, &app, Some(&icon))?;
            }
            write_program(&code.join(format!("{file}{ending}")), &program)?;
        }
        if system.starts_with("macos") {
            fs::write(data.join("icon.icns"), macos::icns(&icon)?)?;
            fs::write(to.join("Installwerk.app/Contents/PkgInfo"), "APPL????")?;
            fs::write(to.join("Installwerk.app/Contents/Info.plist"), info(version))?;
        }
        for entry in fs::read_dir(runtimes)? {
            let path = entry?.path();
            write_program(
                &data.join("runtimes").join(path.file_name().context("no name")?),
                &fs::read(&path)?,
            )?;
        }
        fs::copy(root.join("LICENSE"), data.join("LICENSE.txt"))?;
        fs::copy(root.join("setup/THIRD-PARTY.txt"), data.join("THIRD-PARTY.txt"))?;
        println!("{system} is ready");
    }
    Ok(())
}

fn write_program(path: &Path, bytes: &[u8]) -> Result<()> {
    fs::write(path, bytes).with_context(|| path.display().to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, PermissionsExt::from_mode(0o755))?;
    }
    Ok(())
}

fn info(version: &str) -> String {
    let entries = [
        ("CFBundleDevelopmentRegion", "en"),
        ("CFBundleDisplayName", "Installwerk"),
        ("CFBundleExecutable", "installwerk-studio"),
        ("CFBundleIconFile", "icon"),
        ("CFBundleIdentifier", "installwerk.studio"),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleName", "Installwerk"),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", version),
        ("LSApplicationCategoryType", "public.app-category.developer-tools"),
        ("LSMinimumSystemVersion", "11.0"),
    ];
    let lines: String =
        entries.iter().map(|(k, v)| format!("\t<key>{k}</key>\n\t<string>{v}</string>\n")).collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n{lines}\t<key>NSHighResolutionCapable</key>\n\t<true/>\n</dict>\n</plist>\n"
    )
}
