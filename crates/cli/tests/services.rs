//! Installs for everyone, including a background service. That changes the whole computer and needs
//! administrator rights, so it only runs when `INSTALLWERK_TEST_ADMIN` is set, as in continuous integration.

use std::{env, fs, path::Path, process::Command};

const EXE: &str = env::consts::EXE_SUFFIX;
const SERVICE: &str = "installwerk-test-service";

const PROJECT: &str = r#"
[app]
id = "installwerk-test-service"
name = "Service Test"
version = "VERSION"
publisher = "Acme"

[install]
scope = "machine"

[[files]]
from = "dist"

[[services]]
name = "installwerk-test-service"
label = "Installwerk test"
description = "Does nothing"
program = "service"
args = ["--folder", "{app}"]
start = "START"

[environment]
variables = { INSTALLWERK_TEST = "{app}" }
"#;

/// Runs a program with administrator rights and returns whether it succeeded and what it said.
fn admin(program: impl AsRef<Path>, args: &[&str]) -> (bool, String) {
    let program = program.as_ref();
    let mut command = if cfg!(windows) {
        Command::new(program)
    } else {
        let mut command = Command::new("sudo");
        command.arg("-n").arg(program);
        command
    };
    let out = command.args(args).output().unwrap_or_else(|e| panic!("{}: {e}", program.display()));
    let text = [&out.stdout, &out.stderr].map(|b| String::from_utf8_lossy(b).into_owned()).concat();
    (out.status.success(), text)
}

fn service_exists() -> bool {
    match env::consts::OS {
        "windows" => admin("sc", &["qc", SERVICE]).0,
        "macos" => admin("launchctl", &["print", &format!("system/{SERVICE}")]).0,
        _ => admin("systemctl", &["is-active", SERVICE]).0,
    }
}

#[test]
fn services_come_and_go() {
    if env::var_os("INSTALLWERK_TEST_ADMIN").is_none() {
        return;
    }
    let runtimes = env::var_os("INSTALLWERK_RUNTIMES").expect("the runtimes are needed for this test");
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("dist")).unwrap();
    let build = |version: &str| {
        // Windows only starts programs that were written as services, so there it is only set up.
        let start = if cfg!(windows) { "manual" } else { "automatic" };
        let text = PROJECT.replace("VERSION", version).replace("START", start);
        fs::write(dir.path().join("installwerk.toml"), text).unwrap();
        let script = format!("#!/bin/sh\n# {version}\nwhile :; do sleep 1; done\n");
        fs::write(dir.path().join(format!("dist/service{EXE}")), script).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_installwerk"));
        command.args(["build", "--fast"]).current_dir(dir.path()).env("INSTALLWERK_RUNTIMES", &runtimes);
        let out = command.output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let mut files = fs::read_dir(dir.path().join("out")).unwrap().map(|e| e.unwrap().path());
        let file = files.find(|p| p.to_string_lossy().contains(&format!("-{version}-"))).unwrap();
        if file.extension().is_none_or(|e| e != "zip") {
            return file;
        }
        let folder = dir.path().join(version);
        fs::create_dir(&folder).unwrap();
        assert!(
            Command::new("unzip").arg("-q").arg(&file).arg("-d").arg(&folder).status().unwrap().success()
        );
        fs::read_dir(&folder).unwrap().next().unwrap().unwrap().path().join("Contents/MacOS/installer")
    };

    assert!(!service_exists(), "left over from an earlier test");
    for version in ["1.0", "2.0"] {
        let (ok, text) = admin(build(version), &["--silent"]);
        assert!(ok, "{text}");
        assert!(service_exists(), "the service of version {version} is there");
    }
    let state = match env::consts::OS {
        "windows" => Path::new(&env::var("CommonProgramFiles").unwrap()).join("Installwerk"),
        "macos" => "/Library/Application Support/Installwerk".into(),
        _ => "/var/lib/installwerk".into(),
    };
    let record = fs::read_to_string(state.join(SERVICE).join("record.json")).unwrap();
    assert!(record.contains("\"version\": \"2.0\""));
    let (ok, text) = admin(state.join(SERVICE).join(format!("uninstall{EXE}")), &["--silent"]);
    assert!(ok, "{text}");
    assert!(!service_exists(), "the service is gone");
    let left: &[&str] = match env::consts::OS {
        "windows" => &["C:\\Program Files\\Service Test"],
        "macos" => &["/Applications/Service Test", "/Library/LaunchDaemons/installwerk-test-service.plist"],
        _ => &[
            "/opt/service-test",
            "/etc/systemd/system/installwerk-test-service.service",
            "/etc/profile.d/installwerk-test-service.sh",
        ],
    };
    for path in left {
        assert!(!Path::new(path).exists(), "{path} is still there");
    }
}
