//! The command line of finished installers.

use installwerk_core::manifest::Scope;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::{OsStr, OsString},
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
    /// Only show what the action would do.
    pub dry_run: bool,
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
            dry_run: false,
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

  --dry-run              Show what would be done without changing anything, also with --uninstall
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
        let mut order: Option<(Action, String)> = None;
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let (name, inline) = split(&arg);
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
            let mut wants = |action: Action| match &order {
                // Whoever asks for help gets nothing else.
                Some((Action::Help, _)) => Ok(()),
                Some((other, first)) if action != Action::Help && *other != action => {
                    Err(format!("{first} and {name} exclude each other"))
                }
                _ => {
                    order = Some((action, name.clone()));
                    Ok(())
                }
            };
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
                "--dry-run" => out.dry_run = true,
                "--list" => wants(Action::List)?,
                "--verify" => wants(Action::Verify)?,
                "--extract" => wants(Action::Extract(value()?.into()))?,
                "--uninstall" => wants(Action::Uninstall)?,
                "--delete-settings" => out.delete_settings = true,
                "--update" => wants(Action::Update)?,
                "--check-update" => wants(Action::CheckUpdate)?,
                "--offer-update" => wants(Action::OfferUpdate)?,
                "--version" => wants(Action::Version)?,
                "--licenses" => wants(Action::Licenses)?,
                "--help" | "-h" | "/?" => wants(Action::Help)?,
                _ => {
                    return Err(format!(
                        "unknown option {}; --help shows all of them",
                        arg.to_string_lossy()
                    ));
                }
            }
        }
        if let Some((action, name)) = order {
            // Nobody who wants to change nothing may be surprised.
            if out.dry_run && matches!(action, Action::Extract(_) | Action::OfferUpdate) {
                return Err(format!("--dry-run and {name} exclude each other"));
            }
            out.action = action;
        }
        if let Some(file) = out.answers_file.clone() {
            out.take_preset(&file)?;
        }
        Ok(out)
    }

    fn take_preset(&mut self, file: &Path) -> Result<(), String> {
        let explain = |e: &dyn std::fmt::Display| format!("{}: {e}", file.display());
        let text = std::fs::read_to_string(file).map_err(|e| explain(&e))?;
        // Programs on Windows like to put this invisible letter in front.
        let preset: Preset =
            serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| explain(&e))?;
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

/// Takes `--name=value` apart. The value may be a path that is not valid text.
fn split(arg: &OsStr) -> (String, Option<OsString>) {
    let bytes = arg.as_encoded_bytes();
    let end = bytes.iter().position(|b| *b == b'=').filter(|_| bytes.starts_with(b"--"));
    let Some(end) = end else { return (arg.to_string_lossy().into_owned(), None) };
    // SAFETY: the bytes come from such a text and begin right after an ASCII character.
    let value = unsafe { OsStr::from_encoded_bytes_unchecked(&bytes[end + 1..]) };
    (String::from_utf8_lossy(&bytes[..end]).into_owned(), Some(value.to_owned()))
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
        // PowerShell marks its files as Unicode with an invisible letter.
        std::fs::write(&file, "\u{feff}{\"language\": \"de\"}").unwrap();
        let args = Args::parse(["--answers".into(), file.clone().into_os_string()]).unwrap();
        assert_eq!(args.language.as_deref(), Some("de"));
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
    fn orders_do_not_replace_each_other() {
        let uninstall = parse("--dry-run --uninstall").unwrap();
        assert_eq!((uninstall.action, uninstall.dry_run), (Action::Uninstall, true));
        assert_eq!(parse("--uninstall --dry-run").unwrap().action, Action::Uninstall);
        assert_eq!(parse("--uninstall --help --list").unwrap().action, Action::Help);
        for line in ["--uninstall --verify", "--list --licenses", "--dry-run --extract x"] {
            assert!(parse(line).unwrap_err().contains("exclude each other"), "{line}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn paths_do_not_have_to_be_valid_text() {
        use std::os::unix::ffi::OsStrExt;
        let path = OsStr::from_bytes(b"/opt/caf\xe9=1");
        let joined = [OsStr::new("--folder="), path].into_iter().collect::<OsString>();
        for args in [vec![joined], vec!["--folder".into(), path.to_owned()]] {
            assert_eq!(Args::parse(args).unwrap().folder, Some(path.into()));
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
