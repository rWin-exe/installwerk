//! Descriptions for package managers, in the form that their collections expect.

use super::{Published, license_name};
use crate::{
    compile::short_name,
    project::{Format, Manager},
};
use installwerk_core::{Arch, Manifest, Os, manifest::Scope, placeholder};
use serde_json::{Value, json};

/// Name of the file (with folders) and its contents.
pub fn describe(manager: Manager, files: &[Published]) -> Vec<(String, String)> {
    match manager {
        Manager::Winget => winget(files),
        Manager::Homebrew => homebrew(files).into_iter().collect(),
        Manager::Scoop => scoop(files).into_iter().collect(),
    }
}

fn of(files: &[Published], os: Os, format: Format) -> Vec<&Published> {
    files.iter().filter(|f| f.built.target.os == os && f.built.format == format).collect()
}

fn arch(file: &Published) -> &'static str {
    if file.built.target.arch == Some(Arch::Arm64) { "arm64" } else { "x64" }
}

fn version(m: &Manifest) -> &str {
    m.app.version.trim_start_matches(['v', 'V'])
}

fn license(m: &Manifest) -> &'static str {
    m.license.as_ref().map_or("Proprietary", |text| license_name(text.get("en")))
}

/// The first sentence is enough for lists.
fn summary(m: &Manifest) -> String {
    let text = m.app.description.get("en");
    let line = text.lines().next().filter(|l| l.len() > 2).unwrap_or(&m.app.name);
    line.trim_end_matches('.').chars().take(200).collect()
}

/// A text in quotes that is valid in JSON and YAML.
fn quoted(text: &str) -> String {
    Value::from(text).to_string()
}

fn winget(files: &[Published]) -> Vec<(String, String)> {
    let files = of(files, Os::Windows, Format::Installer);
    let Some(m) = files.first().map(|f| &f.compiled.manifest) else { return Vec::new() };
    let compact = |text: &str| text.chars().filter(|c| c.is_alphanumeric() || "-_+".contains(*c)).collect();
    let (publisher, name): (String, String) = (compact(&m.app.publisher), compact(&m.app.name));
    let publisher = if publisher.is_empty() { name.clone() } else { publisher };
    let id = format!("{publisher}.{name}");
    let head = |kind: &str| {
        format!(
            "# yaml-language-server: $schema=https://aka.ms/winget-manifest.{kind}.1.10.0.schema.json\n\n\
             PackageIdentifier: {id}\nPackageVersion: {}\n",
            quoted(version(m))
        )
    };
    let foot = |kind: &str| format!("ManifestType: {kind}\nManifestVersion: 1.10.0\n");

    let mut installer = head("installer");
    installer += "InstallerType: exe\nInstallModes:\n- interactive\n- silent\n- silentWithProgress\n\
                  InstallerSwitches:\n  Silent: --silent\n  SilentWithProgress: --silent\n  \
                  InstallLocation: --folder \"<INSTALLPATH>\"\n  Log: --log \"<LOGPATH>\"\n\
                  UpgradeBehavior: install\n";
    installer += &format!("ProductCode: {}\n", quoted(&m.app.id));
    if let Some(build) = m.requirements.windows {
        installer += &format!("MinimumOSVersion: 10.0.{build}.0\n");
    }
    installer += "ExpectedReturnCodes:\n";
    for (code, meaning) in [
        (2, "invalidParameter"),
        (3, "cancelledByUser"),
        (5, "systemNotSupported"),
        (7, "packageInUse"),
        (10, "rebootRequiredToFinish"),
    ] {
        installer += &format!("- InstallerReturnCode: {code}\n  ReturnResponse: {meaning}\n");
    }
    installer += "Installers:\n";
    for file in &files {
        for scope in &m.install.scopes {
            let (name, admin) = match scope {
                Scope::User => ("user", ""),
                Scope::Machine => ("machine", "  ElevationRequirement: elevationRequired\n"),
            };
            installer += &format!(
                "- Architecture: {}\n  Scope: {name}\n  InstallerUrl: {}\n  InstallerSha256: {}\n  \
                 InstallerSwitches:\n    Custom: --scope {name}\n{admin}",
                arch(file),
                file.url,
                file.sha256.to_uppercase()
            );
        }
    }
    installer += &foot("installer");

    let mut locale = head("defaultLocale");
    let publisher_text = if m.app.publisher.is_empty() { &m.app.name } else { &m.app.publisher };
    locale += &format!("PackageLocale: en-US\nPublisher: {}\n", quoted(publisher_text));
    if !m.app.support.is_empty() {
        locale += &format!("PublisherSupportUrl: {}\n", m.app.support);
    }
    locale += &format!("PackageName: {}\n", quoted(&m.app.name));
    if !m.app.website.is_empty() {
        locale += &format!("PackageUrl: {}\n", m.app.website);
    }
    locale += &format!("License: {}\n", license(m));
    if !m.app.copyright.is_empty() {
        locale += &format!("Copyright: {}\n", quoted(&m.app.copyright));
    }
    locale += &format!("ShortDescription: {}\n", quoted(&summary(m)));
    locale += &foot("defaultLocale");

    let main = format!("{}DefaultLocale: en-US\n{}", head("version"), foot("version"));
    let first = id.chars().next().unwrap_or('a').to_lowercase();
    let folder = format!("manifests/{first}/{publisher}/{name}/{}", version(m));
    vec![
        (format!("{folder}/{id}.yaml"), main),
        (format!("{folder}/{id}.installer.yaml"), installer),
        (format!("{folder}/{id}.locale.en-US.yaml"), locale),
    ]
}

/// Names of macOS versions, as the package manager wants them.
const MACOS: [(&str, &str); 6] = [
    ("11", "big_sur"),
    ("12", "monterey"),
    ("13", "ventura"),
    ("14", "sonoma"),
    ("15", "sequoia"),
    ("26", "tahoe"),
];

fn homebrew(files: &[Published]) -> Option<(String, String)> {
    // Copying an application is simpler than running an installer.
    let bundle = |f: &Published| {
        let main = placeholder::inside_app(f.compiled.manifest.app.main.as_ref()?)?;
        (main.ends_with(".app") && !main.contains('/')).then_some(main)
    };
    let images: Vec<_> = of(files, Os::Macos, Format::Dmg);
    let drag = |f: &&Published| crate::packages::dmg::application(&f.compiled).is_some();
    let candidates = [
        images.iter().copied().filter(drag).collect(),
        of(files, Os::Macos, Format::Portable).into_iter().filter(|f| bundle(f).is_some()).collect(),
        images,
        of(files, Os::Macos, Format::Installer),
    ];
    let files: Vec<&Published> = candidates.into_iter().find(|c: &Vec<_>| !c.is_empty())?;
    // One file for all processors, or one for each.
    let all = files.iter().find(|f| f.built.target.arch.is_none());
    let one = |arch: Arch| files.iter().find(|f| f.built.target.arch == Some(arch));
    let m = &files.first()?.compiled.manifest;
    let text = |text: &str| {
        let safe = text.replace('\\', "\\\\").replace('"', "\\\"").replace('#', "\\#");
        format!("\"{}\"", safe.replace(['\n', '\r'], " "))
    };
    let name = short_name(&m.app.name, &m.app.id);
    let mut out = format!("cask \"{name}\" do\n");
    let mut line = |text: String| out.push_str(&format!("{text}\n"));
    line(format!("  version {}", text(version(m))));
    match (all, one(Arch::Arm64), one(Arch::X64)) {
        (Some(file), ..) => {
            line(format!("  sha256 \"{}\"\n", file.sha256));
            line(format!("  url {}", text(&file.url)));
        }
        (None, Some(arm), Some(intel)) => {
            for (kind, file) in [("arm", arm), ("intel", intel)] {
                line(format!("\n  on_{kind} do\n    sha256 \"{}\"\n", file.sha256));
                line(format!("    url {}\n  end", text(&file.url)));
            }
            line(String::new());
        }
        (None, arm, intel) => {
            let file = arm.or(intel)?;
            line(format!("  sha256 \"{}\"\n", file.sha256));
            line(format!("  url {}", text(&file.url)));
        }
    }
    line(format!("  name {}", text(&m.app.name)));
    line(format!("  desc {}", text(&summary(m).chars().take(80).collect::<String>())));
    let website = if m.app.website.is_empty() { &files.first()?.url } else { &m.app.website };
    line(format!("  homepage {}\n", text(website)));
    if let Some((_, name)) = m.requirements.macos.as_ref().and_then(|v| {
        let major = v.split('.').next()?;
        MACOS.iter().find(|(number, _)| *number == major)
    }) {
        line(format!("  depends_on macos: \">= :{name}\"\n"));
    }
    let file = files.first()?;
    if let Some(bundle) = bundle(file).filter(|_| file.built.format == Format::Portable || drag(file)) {
        line(format!("  app {}", text(&bundle)));
        for command in &m.terminal {
            if let Some(path) = placeholder::inside_app(&command.target).filter(|p| p.starts_with(&bundle)) {
                let (path, name) = (text(&path), text(&command.name));
                line(format!("  binary \"#{{appdir}}/{}, target: {name}", path.trim_start_matches('"')));
            }
        }
    } else {
        let user = m.install.scopes.contains(&Scope::User);
        let (scope, state, sudo) = if user {
            ("user", "#{Dir.home}/Library", "")
        } else {
            ("machine", "/Library", "\n    sudo:       true,")
        };
        let program = format!("Install {}.app/Contents/MacOS/installer", m.app.name.replace(['/', ':'], "-"));
        line(format!(
            "  installer script: {{\n    executable: {},\n    args:       [\"--silent\", \"--scope\", \"{scope}\"],{sudo}\n  }}\n",
            text(&program)
        ));
        line(format!(
            "  uninstall script: {{\n    executable: \"{state}/Application Support/Installwerk/{}/uninstall\",\n    \
             args:       [\"--silent\"],{sudo}\n  }}",
            m.app.id
        ));
    }
    out.push_str("end\n");
    Some((format!("{name}.rb"), out))
}

fn scoop(files: &[Published]) -> Option<(String, String)> {
    let files = of(files, Os::Windows, Format::Portable);
    let m = &files.first()?.compiled.manifest;
    let inside = |path: &str| placeholder::inside_app(path).map(|p| p.replace('/', "\\"));
    let mut out = json!({
        "version": version(m),
        "description": summary(m),
        "homepage": if m.app.website.is_empty() { &files.first()?.url } else { &m.app.website },
        "license": license(m),
        "architecture": {},
        "extract_dir": crate::packages::portable::folder(m),
    });
    for file in &files {
        let arch = if arch(file) == "arm64" { "arm64" } else { "64bit" };
        out["architecture"][arch] = json!({ "url": file.url, "hash": file.sha256 });
    }
    let commands: Vec<Value> =
        m.terminal.iter().filter_map(|c| Some(json!([inside(&c.target)?, c.name]))).collect();
    if !commands.is_empty() {
        out["bin"] = commands.into();
    }
    if let Some(main) = m.app.main.as_ref().and_then(|main| inside(main)) {
        out["shortcuts"] = json!([[main, m.app.name]]);
    }
    let settings: Vec<Value> =
        m.entries.iter().filter(|e| e.keep).filter_map(|e| Some(inside(&e.path)?.into())).collect();
    if !settings.is_empty() {
        out["persist"] = settings.into();
    }
    let text = serde_json::to_string_pretty(&out).ok()?;
    Some((format!("{}.json", short_name(&m.app.name, &m.app.id)), text + "\n"))
}
