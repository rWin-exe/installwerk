//! The command line itself: help, completions and the manual page.

use std::process::{Command, Stdio};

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
    // It is the only page, so it has to explain everything itself.
    let text = text.replace("\\-", "-");
    for part in [
        ".TH installwerk",
        ".SS installwerk new",
        ".SS installwerk build",
        "--target",
        "--format",
        "--unsigned",
        "--import",
        "Look for mistakes without building anything",
    ] {
        assert!(text.contains(part), "{part} is missing in\n{text}");
    }
    assert!(!text.contains("installwerk-build(1)"), "there is no such page\n{text}");
}

/// People copy them into their project, whatever letters they consist of.
#[test]
fn printed_texts_are_a_valid_part_of_a_project() {
    for (code, _) in installwerk_core::lang::LANGUAGES {
        let (ok, text) = run(&["texts", code]);
        let project = format!("[app]\nname = \"Notes\"\nversion = \"1.0\"\n{text}");
        let parsed = installwerk_builder::load::parse(&project);
        assert!(ok && parsed.is_ok(), "{code}: {}", parsed.unwrap_err().message);
    }
}

/// Somebody who only looks at the beginning is no reason to fail.
#[test]
fn output_can_be_cut_off() {
    for args in [&["completions", "zsh"][..], &["man"], &["schema"], &["texts"]] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_installwerk"));
        let mut child = command.args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        drop(child.stdout.take());
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }
}
