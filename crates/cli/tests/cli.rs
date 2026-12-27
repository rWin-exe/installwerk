//! The command line itself: help, completions and the manual page.

use std::process::Command;

fn run(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_installwerk")).args(args).output().unwrap();
    let text = [out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).into_owned()).concat();
    (out.status.success(), text)
}

#[test]
fn prints_completions_for_common_shells() {
    for (shell, marker) in [
        ("bash", "complete "),
        ("zsh", "#compdef"),
        ("fish", "complete "),
        ("powershell", "Register-ArgumentCompleter"),
    ] {
        let (ok, text) = run(&["completions", shell]);
        assert!(ok, "{shell}: {text}");
        assert!(text.contains("installwerk") && text.contains(marker), "{shell}: {text}");
    }
    let (ok, text) = run(&["completions", "no-such-shell"]);
    assert!(!ok && text.contains("possible values"), "{text}");
}

#[test]
fn prints_a_manual_page() {
    let (ok, text) = run(&["man"]);
    assert!(ok, "{text}");
    assert!(text.contains(".TH installwerk") && text.contains("completions"), "{text}");
}
