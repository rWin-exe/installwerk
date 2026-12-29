//! Installs for everyone, including a background service. That changes the whole computer and needs
//! administrator rights, so it only runs when `INSTALLWERK_TEST_ADMIN` is set, as in continuous integration.

use std::{env, fs, io::Write, path::Path, process::Command, thread, time::Duration};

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
args = ["--ignored", "--exact", "serve"]
start = "START"

[environment]
variables = { INSTALLWERK_TEST = "{app}" }
"#;

/// Runs a program with administrator rights and returns whether it succeeded and what it said.
fn admin(program: impl AsRef<Path>, args: &[&str]) -> (bool, String) {
    let program = program.as_ref();
    let root = Command::new("id").arg("-u").output().is_ok_and(|out| out.stdout.trim_ascii() == b"0");
    let mut command = if cfg!(windows) || root {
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
        "freebsd" => admin("sysrc", &["-n", "installwerk_test_service_enable"]).0,
        _ => admin("systemctl", &["cat", SERVICE]).0,
    }
}

fn service_runs() -> bool {
    match env::consts::OS {
        "windows" => admin("sc", &["query", SERVICE]).1.contains("RUNNING"),
        "macos" => admin("launchctl", &["print", &format!("system/{SERVICE}")]).1.contains("state = running"),
        "freebsd" => admin("service", &[SERVICE, "status"]).0,
        _ => admin("systemctl", &["is-active", SERVICE]).0,
    }
}

/// Not a test, but the service of the next one, which starts a copy of this file.
#[test]
#[ignore = "started by another test"]
fn serve() {
    #[cfg(windows)]
    windows::serve();
    thread::sleep(Duration::from_secs(600));
}

/// Windows ends services that do not answer.
#[cfg(windows)]
mod windows {
    use std::{ptr::null_mut, sync::OnceLock};
    use windows_sys::{
        Win32::System::Services::{
            RegisterServiceCtrlHandlerW, SERVICE_ACCEPT_STOP, SERVICE_CONTROL_STOP, SERVICE_RUNNING,
            SERVICE_STATUS, SERVICE_STATUS_HANDLE, SERVICE_STOPPED, SERVICE_TABLE_ENTRYW,
            SERVICE_WIN32_OWN_PROCESS, SetServiceStatus, StartServiceCtrlDispatcherW,
        },
        core::PWSTR,
    };

    static HANDLE: OnceLock<usize> = OnceLock::new();
    /// Services with a program of their own may leave the name empty.
    static NAME: u16 = 0;

    fn report(state: u32) {
        let status = SERVICE_STATUS {
            dwServiceType: SERVICE_WIN32_OWN_PROCESS,
            dwCurrentState: state,
            dwControlsAccepted: SERVICE_ACCEPT_STOP,
            ..Default::default()
        };
        // SAFETY: the handle comes from Windows, the structure is complete.
        unsafe { SetServiceStatus(*HANDLE.get().unwrap() as SERVICE_STATUS_HANDLE, &status) };
    }

    unsafe extern "system" fn control(code: u32) {
        if code == SERVICE_CONTROL_STOP {
            report(SERVICE_STOPPED);
        }
    }

    unsafe extern "system" fn main(_: u32, _: *mut PWSTR) {
        // SAFETY: the name ends with zero, the function lives as long as the program.
        let handle = unsafe { RegisterServiceCtrlHandlerW(&raw const NAME, Some(control)) };
        HANDLE.set(handle as usize).unwrap();
        report(SERVICE_RUNNING);
    }

    /// Returns when the service has been stopped.
    pub fn serve() {
        let mut name = [0u16];
        let table = [
            SERVICE_TABLE_ENTRYW { lpServiceName: name.as_mut_ptr(), lpServiceProc: Some(main) },
            SERVICE_TABLE_ENTRYW { lpServiceName: null_mut(), lpServiceProc: None },
        ];
        // SAFETY: the table ends with an empty entry and lives until the call returns.
        unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) };
        std::process::exit(0);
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
    let build = |version: &str, start: &str| {
        let text = PROJECT.replace("VERSION", version).replace("START", start);
        fs::write(dir.path().join("installwerk.toml"), text).unwrap();
        // The service is a real program, so that it could be mistaken for an open one.
        let program = dir.path().join(format!("dist/service{EXE}"));
        fs::copy(env::current_exe().unwrap(), &program).unwrap();
        fs::write(dir.path().join("dist/version.txt"), version).unwrap();
        // A few letters at the end make it another file. Only macOS would notice.
        if !cfg!(target_os = "macos") {
            fs::OpenOptions::new()
                .append(true)
                .open(&program)
                .unwrap()
                .write_all(version.as_bytes())
                .unwrap();
        }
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
    // The service keeps running while the next version is installed and while everything is removed.
    // The last version does not start it by itself any more, but it was running.
    let mut setups = Vec::new();
    for (version, start) in [("1.0", "automatic"), ("2.0", "automatic"), ("3.0", "manual")] {
        setups.push(build(version, start));
        let (ok, text) = admin(setups.last().unwrap().clone(), &["--silent"]);
        assert!(ok, "{version}: {text}");
        assert!(service_runs(), "the service of version {version} runs");
    }
    let state = match env::consts::OS {
        "windows" => Path::new(&env::var("CommonProgramFiles").unwrap()).join("Installwerk"),
        "macos" => "/Library/Application Support/Installwerk".into(),
        "freebsd" => "/var/db/installwerk".into(),
        _ => "/var/lib/installwerk".into(),
    };
    let record = fs::read_to_string(state.join(SERVICE).join("record.json")).unwrap();
    assert!(record.contains("\"version\": \"3.0\""));
    let (ok, text) = admin(state.join(SERVICE).join(format!("uninstall{EXE}")), &["--silent"]);
    assert!(ok, "{text}");
    assert!(!service_exists(), "the service is gone");
    let left: &[&str] = match env::consts::OS {
        "windows" => &["C:\\Program Files\\Service Test"],
        "macos" => &["/Applications/Service Test", "/Library/LaunchDaemons/installwerk-test-service.plist"],
        "freebsd" => &[
            "/usr/local/lib/service-test",
            "/usr/local/etc/rc.d/installwerk-test-service",
            "/usr/local/etc/profile.d/installwerk-test-service.sh",
        ],
        _ => &[
            "/opt/service-test",
            "/etc/systemd/system/installwerk-test-service.service",
            "/etc/profile.d/installwerk-test-service.sh",
        ],
    };
    for path in left {
        assert!(!Path::new(path).exists(), "{path} is still there");
    }

    // A trial does all of this at once and looks at more.
    let [old, _, new] =
        setups.iter().map(|path| path.to_str().unwrap()).collect::<Vec<_>>().try_into().unwrap();
    let (ok, text) = admin(env!("CARGO_BIN_EXE_installwerk"), &["test", new, "--from", old]);
    println!("{text}");
    assert!(ok, "{text}");
    assert!(!service_exists());
}
