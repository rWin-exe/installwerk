//! The command line of finished installers.

use installwerk_core::manifest::Scope;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    path::{Path, PathBuf},
};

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
    /// Install the latest version. An installer that is started like this asks nothing that is known already.
    Update,
    /// Only tell whether there is a new version.
    CheckUpdate,
    /// Look quietly, once a day, and open a window only if there is something new.
    OfferUpdate,
    DryRun,
    List,
    Verify,
    Extract(PathBuf),
    Help,
    Version,
    /// Licences of the libraries in the installer itself.
    Licenses,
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
    /// Answers to the questions of the project: ID and text.
    pub answers: BTreeMap<String, String>,
    /// A file with answers to everything; the command line has priority.
    pub answers_file: Option<PathBuf>,
    /// Where to write all answers, so that they can be used again.
    pub save_answers: Option<PathBuf>,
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
            answers: BTreeMap::new(),
            answers_file: None,
            save_answers: None,
            log: None,
            delete_settings: false,
            yes: false,
        }
    }
}

/// `docs,tools` selects exactly these, `+docs,-tools` changes the suggestion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection(Vec<String>);

/// Contents of a file with answers. Everything that is missing keeps the suggestion.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Preset {
    scope: Option<Scope>,
    folder: Option<PathBuf>,
    components: Option<Vec<String>>,
    options: Option<Vec<String>>,
    language: Option<String>,
    answers: BTreeMap<String, serde_json::Value>,
}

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
  --answer ID=VALUE      Answer to a question of the program; can be repeated
  --answers FILE         Take all answers from a file
  --save-answers FILE    Write all answers except for passwords into a file
  --log PATH             Write the log to this file

  --dry-run              Show what would be done without changing anything
  --list                 List the contents
  --verify               Check whether the file is complete and undamaged
  --extract PATH         Unpack the files without installing them

  --uninstall            Remove the installed program
  --delete-settings      With --uninstall: also delete settings

The uninstaller that stays on the computer also knows:
  --update               Install the latest version
  --check-update         Tell whether there is a newer version
  --offer-update         Look quietly once a day and open a window if there is something new

  --version              Show the version
  --licenses             Show the licences of the software in this installer
  --help                 Show this help

Exit codes: 0 success, 1 failed and undone, 2 wrong command line, 3 cancelled,
4 administrator rights needed, 5 not possible on this computer, 6 file damaged,
7 the program is still open, 10 success, but the computer has to be restarted,
11 there is a newer version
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
                "--scope"
                    | "--folder"
                    | "--components"
                    | "--options"
                    | "--language"
                    | "--answer"
                    | "--answers"
                    | "--save-answers"
                    | "--log"
                    | "--extract"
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
                "--answer" => {
                    let pair = text_value(value()?)?;
                    let (id, answer) = pair.split_once('=').ok_or("--answer needs ID=VALUE")?;
                    out.answers.insert(id.trim().to_owned(), answer.to_owned());
                }
                "--answers" => out.answers_file = Some(value()?.into()),
                "--save-answers" => out.save_answers = Some(value()?.into()),
                "--log" => out.log = Some(value()?.into()),
                "--dry-run" => out.action = Action::DryRun,
                "--list" => out.action = Action::List,
                "--verify" => out.action = Action::Verify,
                "--extract" => out.action = Action::Extract(value()?.into()),
                "--uninstall" => out.action = Action::Uninstall,
                "--delete-settings" => out.delete_settings = true,
                "--update" => out.action = Action::Update,
                "--check-update" => out.action = Action::CheckUpdate,
                "--offer-update" => out.action = Action::OfferUpdate,
                "--version" => out.action = Action::Version,
                "--licenses" => out.action = Action::Licenses,
                "--help" | "-h" | "/?" => out.action = Action::Help,
                _ => return Err(format!("unknown option {text}; --help shows all of them")),
            }
        }
        if let Some(file) = out.answers_file.clone() {
            out.take_preset(&file)?;
        }
        Ok(out)
    }

    fn take_preset(&mut self, file: &Path) -> Result<(), String> {
        let explain = |e: &dyn std::fmt::Display| format!("{}: {e}", file.display());
        let text = std::fs::read_to_string(file).map_err(|e| explain(&e))?;
        let preset: Preset = serde_json::from_str(&text).map_err(|e| explain(&e))?;
        self.scope = self.scope.or(preset.scope);
        // An empty folder means the suggestion.
        let folder = preset.folder.filter(|f| !f.as_os_str().is_empty());
        self.folder = self.folder.take().or(folder);
        self.components = self.components.take().or(preset.components.map(Selection));
        self.options = self.options.take().or(preset.options.map(Selection));
        self.language = self.language.take().or(preset.language.filter(|l| !l.is_empty()));
        for (id, answer) in preset.answers {
            let answer = answer.as_str().map_or_else(|| answer.to_string(), str::to_owned);
            self.answers.entry(id).or_insert(answer);
        }
        Ok(())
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
    fn answers_come_from_a_file_and_the_command_line() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("answers.json");
        let text =
            r#"{"scope": "machine", "components": ["a"], "answers": {"port": 80, "host": "x", "tls": true}}"#;
        std::fs::write(&file, text).unwrap();
        let args = Args::parse(
            ["--answer", "host=example.org", "--answers", file.to_str().unwrap()].map(OsString::from),
        )
        .unwrap();
        assert_eq!(args.scope, Some(Scope::Machine));
        let answers: Vec<_> = args.answers.iter().map(|(k, v)| format!("{k}={v}")).collect();
        assert_eq!(answers, ["host=example.org", "port=80", "tls=true"]);
        std::fs::write(&file, r#"{"compnents": []}"#).unwrap();
        assert!(Args::parse(["--answers".into(), file.into_os_string()]).unwrap_err().contains("compnents"));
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
