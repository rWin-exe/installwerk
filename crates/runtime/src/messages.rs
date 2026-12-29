//! Explains what went wrong or is missing, in the language of the user.

use crate::{
    engine::{
        self,
        reason::{Reason, Trouble},
    },
    requirements::{self, Lack},
};
use anyhow::Error;
use installwerk_core::{
    Manifest,
    lang::{Language, Msg},
};
use std::path::Path;

/// Why the program does not fit this computer, and whether that is final.
pub fn lacks(manifest: &Manifest, language: &Language) -> Vec<(String, bool)> {
    let explain = |lack: &Lack| match lack {
        Lack::System(needed, found) => {
            (language.fill(Msg::ErrorSystem, &[("needed", needed), ("found", found)]), true)
        }
        Lack::Memory(needed, found) => {
            let (needed, found) = (language.size(*needed), language.size(*found));
            (language.fill(Msg::ErrorMemory, &[("needed", &needed), ("found", &found)]), false)
        }
    };
    requirements::lacks(&manifest.requirements).iter().map(explain).collect()
}

/// Explains an error in the language of the user.
pub fn describe(error: &Error, manifest: &Manifest, language: &Language) -> String {
    if engine::is_damaged(error) {
        return language.get(Msg::ErrorDamaged).to_owned();
    }
    match error.downcast_ref::<Reason>() {
        Some(reason) => message(reason, manifest, language),
        None => format!("{error:#}"),
    }
}

pub fn message(reason: &Reason, manifest: &Manifest, language: &Language) -> String {
    let path = |p: &Path| p.display().to_string();
    let version = manifest.app.version.as_str();
    match reason {
        Reason::Cancelled => language.get(Msg::CancelledText).to_owned(),
        Reason::Newer(old) => language.fill(Msg::ErrorNewer, &[("old", old), ("version", version)]),
        Reason::Space { needed, free } => language
            .fill(Msg::ErrorSpace, &[("needed", &language.size(*needed)), ("free", &language.size(*free))]),
        Reason::Full => language.get(Msg::ErrorFull).to_owned(),
        Reason::Access(p) => language.fill(Msg::ErrorAccess, &[("path", &path(p))]),
        Reason::InUse(p) => language.fill(Msg::ErrorInUse, &[("path", &path(p))]),
        Reason::Occupied(p) => language.fill(Msg::ErrorOccupied, &[("path", &path(p))]),
        Reason::Folder(_) => language.get(Msg::ErrorFolder).to_owned(),
        Reason::NeedsAdmin => language.get(Msg::ErrorAdmin).to_owned(),
        Reason::Running(_) => language.fill(Msg::RunningTitle, &[("name", &manifest.app.name)]),
        Reason::System(needed, found) => {
            language.fill(Msg::ErrorSystem, &[("needed", needed), ("found", found)])
        }
        Reason::Command(text) => text.clone(),
        Reason::Software(name, trouble) => {
            language.fill(Msg::ErrorSoftware, &[("name", name), ("reason", &explain(*trouble, language))])
        }
        Reason::Update(trouble) => explain(*trouble, language),
    }
}

fn explain(trouble: Trouble, language: &Language) -> String {
    match trouble {
        Trouble::Download => language.get(Msg::ErrorDownload).to_owned(),
        Trouble::Signature => language.get(Msg::ErrorSignature).to_owned(),
        Trouble::Code(code) => code.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::action::run_and_wait;
    use installwerk_core::manifest::Run;

    /// The log also tells which command it was, but that does not help the people in front of the window.
    #[test]
    fn commands_explain_failures_in_their_own_words() {
        let (program, args) = if cfg!(windows) {
            ("cmd", ["/c", "echo The port is taken.>&2& exit 3"])
        } else {
            ("sh", ["-c", "echo 'The port is taken.' >&2; exit 3"])
        };
        let run = Run { program: program.into(), args: args.map(str::to_owned).into() };
        let error = run_and_wait(&run, Path::new("")).unwrap_err();
        assert!(format!("{error:#}").starts_with(&format!("{program} failed (exit ")));
        let manifest = Manifest::default();
        assert_eq!(describe(&error, &manifest, &Language::new("en", &manifest.texts)), "The port is taken.");
    }
}
