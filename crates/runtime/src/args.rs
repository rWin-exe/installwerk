//! The command line of finished installers.

use installwerk_core::manifest::Scope;
use std::{collections::BTreeSet, ffi::OsString, path::PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Window if there is a screen, otherwise text.
    Auto,
    Text,
    /// No questions and no output except for errors.
    Silent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Install,
    Uninstall,
    DryRun,
    List,
    Verify,
    Extract(PathBuf),
    Help,
    Version,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    pub mode: Mode,
    pub action: Action,
    pub scope: Option<Scope>,
    pub folder: Option<PathBuf>,
    pub components: Option<Selection>,
    pub options: Option<Selection>,
    pub language: Option<String>,
    pub log: Option<PathBuf>,
    pub delete_settings: bool,
    /// Take the suggested answer to every question.
    pub yes: bool,
}

impl Default for Args {
    fn default() -> Self {
        Args {
            mode: Mode::Auto,
            action: Action::Install,
            scope: None,
            folder: None,
            components: None,
            options: None,
            language: None,
            log: None,
            delete_settings: false,
            yes: false,
        }
    }
}

/// `docs,tools` selects exactly these, `+docs,-tools` changes the suggestion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection(Vec<String>);

impl Selection {
    fn parse(text: &str) -> Self {
        Selection(text.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect())
    }

    /// Changes the current selection. Unknown names are an error, so that typing mistakes are noticed.
    pub fn apply(&self, current: &mut BTreeSet<String>, known: &[&str]) -> Result<(), String> {
        if self.0.iter().any(|s| !s.starts_with(['+', '-'])) || self.0.is_empty() {
            current.clear();
        }
        for item in &self.0 {
            let name = item.trim_start_matches(['+', '-']);
            if !known.contains(&name) {
                let known = if known.is_empty() { "none".into() } else { known.join(", ") };
                return Err(format!("\"{name}\" does not exist; available: {known}"));
            }
            if item.starts_with('-') {
                current.remove(name);
            } else {
                current.insert(name.to_owned());
            }
        }
        Ok(())
    }
}

pub const HELP: &str = "\
Options:
  --silent               Install without window and without questions
  --text                 Ask in the terminal instead of opening a window
  --yes                  With --text: take all suggestions
  --scope user|machine   Install just for me or for everyone
  --folder PATH          Installation folder
  --components LIST      Components: \"a,b\" exactly these, \"+a,-b\" changes the suggestion
  --options LIST         Options, same notation
  --language CODE        Language, for example en or de
  --log PATH             Write the log to this file

  --dry-run              Show what would be done without changing anything
  --list                 List the contents
  --verify               Check whether the file is complete and undamaged
  --extract PATH         Unpack the files without installing them

  --uninstall            Remove the installed program
  --delete-settings      With --uninstall: also delete settings

  --version              Show the version
  --help                 Show this help

Exit codes: 0 success, 1 failed and undone, 2 wrong command line, 3 cancelled,
4 administrator rights needed, 5 not possible on this computer, 6 file damaged,
7 the program is still open, 10 success, but the computer has to be restarted
";

impl Args {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Args, String> {
        let mut out = Args::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let text = arg.to_string_lossy().into_owned();
            let (name, inline) = match text.split_once('=') {
                Some((name, value)) if name.starts_with("--") => {
                    (name.to_owned(), Some(OsString::from(value)))
                }
                _ => (text.clone(), None),
            };
            let takes_value = matches!(
                name.as_str(),
                "--scope" | "--folder" | "--components" | "--options" | "--language" | "--log" | "--extract"
            );
            if inline.is_some() && !takes_value {
                return Err(format!("{name} takes no value"));
            }
            let mut value = || inline.clone().or_else(|| args.next()).ok_or(format!("{name} needs a value"));
            let text_value =
                |v: OsString| v.into_string().map_err(|_| format!("the value of {name} is not readable"));
            match name.as_str() {
                "--silent" | "/S" => out.mode = Mode::Silent,
                "--text" => out.mode = Mode::Text,
                "--yes" => {
                    out.yes = true;
                    if out.mode == Mode::Auto {
                        out.mode = Mode::Text;
                    }
                }
                "--scope" => {
                    out.scope = Some(match text_value(value()?)?.as_str() {
                        "user" => Scope::User,
                        "machine" => Scope::Machine,
                        other => return Err(format!("--scope is \"user\" or \"machine\", not \"{other}\"")),
                    })
                }
                "--folder" => out.folder = Some(value()?.into()),
                "--components" => out.components = Some(Selection::parse(&text_value(value()?)?)),
                "--options" => out.options = Some(Selection::parse(&text_value(value()?)?)),
                "--language" => out.language = Some(text_value(value()?)?),
                "--log" => out.log = Some(value()?.into()),
                "--dry-run" => out.action = Action::DryRun,
                "--list" => out.action = Action::List,
                "--verify" => out.action = Action::Verify,
                "--extract" => out.action = Action::Extract(value()?.into()),
                "--uninstall" => out.action = Action::Uninstall,
                "--delete-settings" => out.delete_settings = true,
                "--version" => out.action = Action::Version,
                "--help" | "-h" | "/?" => out.action = Action::Help,
                _ => return Err(format!("unknown option {text}; --help shows all of them")),
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Args, String> {
        Args::parse(line.split_whitespace().map(OsString::from))
    }

    #[test]
    fn understands_both_notations() {
        let args = parse("--silent --folder=/opt/x --scope machine --components docs,tools").unwrap();
        assert_eq!(args.mode, Mode::Silent);
        assert_eq!(args.folder, Some("/opt/x".into()));
        assert_eq!(args.scope, Some(Scope::Machine));
        assert_eq!(parse("/S").unwrap().mode, Mode::Silent);
    }

    #[test]
    fn rejects_mistakes() {
        for line in ["--slient", "--folder", "--scope all", "--silent=yes", "setup.txt"] {
            assert!(parse(line).is_err(), "{line}");
        }
    }

    #[test]
    fn selections_replace_or_adjust() {
        let known = ["docs", "tools", "core"];
        let run = |text: &str| {
            let mut set = BTreeSet::from(["core".to_owned(), "docs".to_owned()]);
            Selection::parse(text)
                .apply(&mut set, &known)
                .map(|_| set.into_iter().collect::<Vec<_>>().join(","))
        };
        assert_eq!(run("tools").unwrap(), "tools");
        assert_eq!(run("+tools,-docs").unwrap(), "core,tools");
        assert_eq!(run("").unwrap(), "");
        assert!(run("+tool").unwrap_err().contains("available: docs, tools, core"));
    }
}
