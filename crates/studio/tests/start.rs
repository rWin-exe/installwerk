//! Starts the finished program where it cannot open a window.
#![cfg(target_os = "linux")]

use std::{fs, process::Command};

/// What the Studio says if it ends at once. A library that is `broken` counts as missing, wherever else it is.
fn start(display: Option<&str>, broken: &[&str]) -> String {
    let dir = tempfile::tempdir().unwrap();
    for name in broken {
        fs::write(dir.path().join(name), "").unwrap();
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_installwerk-studio"));
    command.env("LD_LIBRARY_PATH", dir.path()).env("XDG_CONFIG_HOME", dir.path());
    for name in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
        command.env_remove(name);
    }
    command.envs(display.map(|display| ("DISPLAY", display)));
    let out = command.output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    String::from_utf8(out.stderr).unwrap()
}

#[test]
fn the_studio_says_why_there_is_no_window() {
    let keyboard = ["libxkbcommon.so.0", "libxkbcommon.so"];
    let x11 = ["libxkbcommon-x11.so.0", "libxkbcommon-x11.so"];
    let no_screen = "error: there is no screen: neither WAYLAND_DISPLAY nor DISPLAY is set\n";
    assert_eq!(start(None, &[]), no_screen);
    assert_eq!(start(Some(""), &[]), no_screen);
    // Nobody has to install libraries on a server.
    assert_eq!(start(None, &[keyboard, x11].concat()), no_screen);
    for broken in [keyboard, x11] {
        let error = start(Some(":4711"), &broken);
        let is_plain =
            error.starts_with("error: the library libxkbcommon") && error.ends_with(" is missing\n");
        assert!(is_plain, "{error}");
    }
}
