//! Texts of the wizard in all languages.
//!
//! Each language is one file in `crates/core/lang`. To add one, copy `en.json`, translate the values and
//! enter it in [`LANGUAGES`]; the tests check that nothing is missing.

use crate::placeholder;
use std::{
    collections::{BTreeMap, HashMap},
    sync::OnceLock,
};

macro_rules! languages {
    ($($code:literal $name:literal)*) => {
        /// Code and own name of every language.
        pub const LANGUAGES: &[(&str, &str)] = &[$(($code, $name)),*];
        /// The builder puts the chosen languages into the package, so installers only need English.
        #[cfg(not(feature = "write"))]
        const SOURCES: &[&str] = &[include_str!("../lang/en.json")];
        #[cfg(feature = "write")]
        const SOURCES: &[&str] = &[$(include_str!(concat!("../lang/", $code, ".json"))),*];
    };
}

languages! {
    "en" "English"
    "id" "Bahasa Indonesia"
    "ms" "Bahasa Melayu"
    "ca" "Català"
    "cs" "Čeština"
    "da" "Dansk"
    "de" "Deutsch"
    "et" "Eesti"
    "es" "Español"
    "fr" "Français"
    "hr" "Hrvatski"
    "it" "Italiano"
    "lv" "Latviešu"
    "lt" "Lietuvių"
    "hu" "Magyar"
    "nl" "Nederlands"
    "nb" "Norsk"
    "pl" "Polski"
    "pt-BR" "Português (Brasil)"
    "pt-PT" "Português (Portugal)"
    "ro" "Română"
    "sk" "Slovenčina"
    "sl" "Slovenščina"
    "sr-Latn" "Srpski"
    "fi" "Suomi"
    "sv" "Svenska"
    "vi" "Tiếng Việt"
    "tr" "Türkçe"
    "el" "Ελληνικά"
    "bg" "Български"
    "ru" "Русский"
    "sr" "Српски"
    "uk" "Українська"
    "he" "עברית"
    "ur" "اردو"
    "ar" "العربية"
    "fa" "فارسی"
    "hi" "हिन्दी"
    "bn" "বাংলা"
    "th" "ไทย"
    "ja" "日本語"
    "ko" "한국어"
    "zh-CN" "简体中文"
    "zh-TW" "繁體中文"
}

macro_rules! messages {
    ($($name:ident $key:literal)*) => {
        /// Every text of the wizard. The names in quotes are the keys in the language files and in the
        /// `[texts]` section of projects.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Msg { $($name),* }

        impl Msg {
            pub const ALL: &[Msg] = &[$(Msg::$name),*];

            pub const fn key(self) -> &'static str {
                match self { $(Msg::$name => $key),* }
            }
        }
    };
}

messages! {
    // Buttons
    Next "next"
    Back "back"
    Install "install"
    Update "update"
    Cancel "cancel"
    Close "close"
    Finish "finish"
    Browse "browse"
    Retry "retry"
    Yes "yes"
    No "no"
    Language "language"
    Continue "continue"
    Remove "remove"
    Repair "repair"
    Customize "customize"
    ShowLog "show_log"

    // Window titles
    SetupTitle "setup_title"
    UninstallTitle "uninstall_title"

    // Names of the steps
    StepWelcome "step_welcome"
    StepLicense "step_license"
    StepFolder "step_folder"
    StepComponents "step_components"
    StepOptions "step_options"
    StepInstall "step_install"
    StepFinish "step_finish"

    // Welcome
    WelcomeTitle "welcome_title"
    WelcomeText "welcome_text"
    WelcomeHint "welcome_hint"
    UpdateTitle "update_title"
    UpdateText "update_text"
    InstalledTitle "installed_title"
    InstalledText "installed_text"
    RepairText "repair_text"
    CustomizeText "customize_text"
    RemoveText "remove_text"

    // Licence
    LicenseTitle "license_title"
    LicenseText "license_text"
    LicenseAccept "license_accept"
    LicenseImplied "license_implied"

    // Folder
    FolderTitle "folder_title"
    FolderText "folder_text"
    FolderLabel "folder_label"
    ScopeUser "scope_user"
    ScopeUserText "scope_user_text"
    ScopeMachine "scope_machine"
    ScopeMachineText "scope_machine_text"
    SpaceNeeded "space_needed"
    SpaceFree "space_free"

    // Components and options
    ComponentsTitle "components_title"
    ComponentsText "components_text"
    Required "required"
    OptionsTitle "options_title"
    OptionsText "options_text"
    SoftwareNeeded "software_needed"
    AnswerMissing "answer_missing"
    AnswerNumber "answer_number"
    AnswerSmall "answer_small"
    AnswerLarge "answer_large"
    AnswerShort "answer_short"
    AnswerLong "answer_long"
    AnswerChoice "answer_choice"
    AnswerFolder "answer_folder"
    AnswerFile "answer_file"
    OptionMenu "option_menu"
    OptionDesktop "option_desktop"
    OptionAutostart "option_autostart"

    // Progress
    InstallTitle "install_title"
    InstallText "install_text"
    WorkPrepare "work_prepare"
    WorkSoftware "work_software"
    WorkDownload "work_download"
    WorkFiles "work_files"
    WorkSystem "work_system"
    WorkCleanup "work_cleanup"
    WorkUndo "work_undo"
    CancelQuestion "cancel_question"

    // Result
    DoneTitle "done_title"
    DoneText "done_text"
    DoneUpdate "done_update"
    DoneRestart "done_restart"
    StartNow "start_now"
    FailedTitle "failed_title"
    FailedText "failed_text"
    FailedPartly "failed_partly"
    CancelledTitle "cancelled_title"
    CancelledText "cancelled_text"

    // Uninstalling
    UninstallQuestion "uninstall_question"
    UninstallText "uninstall_text"
    UninstallData "uninstall_data"
    UninstallWork "uninstall_work"
    UninstallDone "uninstall_done"
    UninstallDoneText "uninstall_done_text"
    UninstallLeft "uninstall_left"
    UninstallFailed "uninstall_failed"

    // New versions
    NewsSearch "news_search"
    NewsLatest "news_latest"
    NewsLatestText "news_latest_text"
    NewsTitle "news_title"
    NewsText "news_text"
    NewsLater "news_later"
    NewsSkip "news_skip"
    NewsLoad "news_load"
    NewsFailed "news_failed"
    NewsOption "news_option"

    // Problems
    ErrorDamaged "error_damaged"
    ErrorNewer "error_newer"
    ErrorSpace "error_space"
    ErrorFull "error_full"
    ErrorFolder "error_folder"
    ErrorAccess "error_access"
    ErrorInUse "error_in_use"
    ErrorOccupied "error_occupied"
    ErrorAdmin "error_admin"
    AdminPrompt "admin_prompt"
    ErrorSystem "error_system"
    ErrorMemory "error_memory"
    ErrorSoftware "error_software"
    ErrorDownload "error_download"
    ErrorSignature "error_signature"
    RunningTitle "running_title"
    RunningText "running_text"
    RunningLost "running_lost"
    RunningClose "running_close"
}

fn table(index: usize) -> Option<&'static HashMap<String, String>> {
    static TABLES: [OnceLock<HashMap<String, String>>; SOURCES.len()] =
        [const { OnceLock::new() }; SOURCES.len()];
    let table = TABLES.get(index)?;
    Some(table.get_or_init(|| serde_json::from_str(SOURCES[index]).expect("language files are tested")))
}

/// Texts by language, then by key.
pub type Texts = BTreeMap<String, BTreeMap<String, String>>;

/// All texts of these languages, with the changes of the project on top.
#[cfg(feature = "write")]
pub fn complete(languages: &[String], changes: &Texts) -> Texts {
    let mut all = Texts::new();
    for code in languages {
        let known = index(code).filter(|i| *i > 0).and_then(table).into_iter().flatten();
        let mut texts: BTreeMap<_, _> = known.map(|(key, text)| (key.clone(), text.clone())).collect();
        texts.extend(changes.get(code).cloned().unwrap_or_default());
        if !texts.is_empty() {
            all.insert(code.clone(), texts);
        }
    }
    all
}

fn index(code: &str) -> Option<usize> {
    LANGUAGES.iter().position(|(c, _)| *c == code)
}

/// The texts of one language, including changes made by the project.
#[derive(Clone, Debug)]
pub struct Language {
    pub code: String,
    index: usize,
    changes: BTreeMap<String, String>,
}

impl Language {
    pub fn new(code: &str, changes: &Texts) -> Self {
        Language {
            code: code.to_owned(),
            index: index(code).unwrap_or(0),
            changes: changes.get(code).cloned().unwrap_or_default(),
        }
    }

    pub fn get(&self, msg: Msg) -> &str {
        let key = msg.key();
        self.changes
            .get(key)
            .or_else(|| table(self.index)?.get(key))
            .or_else(|| table(0)?.get(key))
            .map_or(key, String::as_str)
    }

    /// The text with its placeholders filled in. Unknown ones stay visible instead of failing.
    pub fn fill(&self, msg: Msg, values: &[(&str, &str)]) -> String {
        let text = self.get(msg);
        placeholder::expand(text, |name| {
            let value = values.iter().find(|(n, _)| *n == name).map(|(_, v)| (*v).to_owned());
            Some(value.unwrap_or_else(|| format!("{{{name}}}")))
        })
        .unwrap_or_else(|_| text.to_owned())
    }

    /// `12.3 MB` in the notation of the language.
    pub fn size(&self, bytes: u64) -> String {
        size(bytes, &self.code)
    }

    /// Own name of the language, for example "Deutsch".
    pub fn name(code: &str) -> &str {
        index(code).map_or(code, |i| LANGUAGES[i].1)
    }
}

/// Whether the language is written from right to left.
pub fn is_right_to_left(language: &str) -> bool {
    let base = language.split(['-', '_']).next().unwrap_or_default();
    ["ar", "fa", "he", "ur"].contains(&base)
}

/// `1.5 MB`, or `1,5 MB` where people write numbers with a comma.
pub fn size(bytes: u64, language: &str) -> String {
    let base = language.split(['-', '_']).next().unwrap_or_default();
    // In French, bytes are called octets.
    const FRENCH: [&str; 4] = ["Ko", "Mo", "Go", "To"];
    const USUAL: [&str; 4] = ["KB", "MB", "GB", "TB"];
    let units = if base == "fr" { FRENCH } else { USUAL };
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 999.5 && unit < units.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if value >= 9.95 || unit == 0 {
        return format!("{:.0} {}", value.ceil(), units[unit]);
    }
    let text = format!("{value:.1} {}", units[unit]);
    const POINT: [&str; 12] = ["", "ar", "bn", "en", "fa", "he", "hi", "ja", "ko", "ms", "th", "ur"];
    if POINT.contains(&base) || base == "zh" { text } else { text.replace('.', ",") }
}

pub fn is_known(code: &str) -> bool {
    index(code).is_some()
}

/// What a system says, such as `sr_RS.UTF-8@latin`, as a code of this project.
fn usual(language: &str) -> String {
    let (name, modifier) = match language.split_once('@') {
        Some((name, modifier)) => (name, modifier),
        None => (language, ""),
    };
    let name = name.split('.').next().unwrap_or_default().replace('_', "-");
    let small = name.to_lowercase();
    let part = |wanted: &str| small.split('-').skip(1).any(|part| part == wanted);
    match small.split('-').next().unwrap_or_default() {
        // The alphabet counts more than the country, as in `zh-Hans-HK`.
        "zh" if !part("hans") && ["hant", "tw", "hk", "mo"].iter().any(|p| part(p)) => "zh-TW".to_owned(),
        "zh" => "zh-CN".to_owned(),
        "no" | "nn" => "nb".to_owned(),
        // Serbian is written in two alphabets, and Cyrillic is the official one.
        "sr" if part("latn") || modifier == "latin" => "sr-Latn".to_owned(),
        "sr" => "sr".to_owned(),
        "sh" => "sr-Latn".to_owned(),
        // The Portuguese of Africa and Asia is closer to the one of Portugal.
        "pt" if ["ao", "cv", "gw", "mo", "mz", "st", "tl"].iter().any(|p| part(p)) => "pt-PT".to_owned(),
        // Old codes that some systems still use.
        "iw" => "he".to_owned(),
        "in" => "id".to_owned(),
        _ => name,
    }
}

/// The first language the user prefers and the installer offers. Without a match the first one offered.
pub fn choose<'a>(preferred: &[String], offered: &'a [String]) -> Option<&'a str> {
    let base = |s: &str| s.split(['-', '_']).next().unwrap_or_default().to_lowercase();
    let same = |a: &str, b: &str| a.replace('_', "-").eq_ignore_ascii_case(b);
    let preferred: Vec<String> = preferred.iter().map(|p| usual(p)).collect();
    preferred
        .iter()
        .find_map(|p| {
            offered.iter().find(|o| same(p, o)).or_else(|| offered.iter().find(|o| base(o) == base(p)))
        })
        .or(offered.first())
        .map(String::as_str)
}

/// One text in all the given languages.
pub fn everywhere(msg: Msg, languages: &[String], changes: &Texts) -> crate::Text {
    let text = |code: &String| (code.clone(), Language::new(code, changes).get(msg).to_owned());
    crate::Text::PerLanguage(languages.iter().map(text).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_short_and_follow_the_language() {
        for (bytes, en, de) in [
            (0, "0 KB", "0 KB"),
            (1, "1 KB", "1 KB"),
            (999_000, "999 KB", "999 KB"),
            (1_500_000, "1.5 MB", "1,5 MB"),
            (52_300_000, "53 MB", "53 MB"),
            (4_200_000_000, "4.2 GB", "4,2 GB"),
        ] {
            assert_eq!((size(bytes, "en").as_str(), size(bytes, "de-AT").as_str()), (en, de));
        }
        for code in ["ar", "bn", "fa", "he", "hi", "ms", "th", "ur", "zh-TW"] {
            assert_eq!(size(1_500_000, code), "1.5 MB", "{code}");
        }
    }

    #[test]
    #[cfg(feature = "write")]
    fn every_language_is_complete() {
        let english = table(0).unwrap();
        assert_eq!(english.len(), Msg::ALL.len(), "en.json has unknown keys");
        for (i, (code, _)) in LANGUAGES.iter().enumerate() {
            let own = table(i).unwrap();
            for msg in Msg::ALL {
                let key = msg.key();
                let text = own.get(key).unwrap_or_else(|| panic!("{code}.json lacks \"{key}\""));
                assert!(!text.trim().is_empty(), "{code}.json: \"{key}\" is empty");
                let sorted = |t: &str| {
                    let mut names = placeholder::names(t).unwrap_or_else(|e| panic!("{code}.json: {e}"));
                    names.sort();
                    names
                };
                assert_eq!(sorted(text), sorted(&english[key]), "{code}.json: placeholders of \"{key}\"");
            }
            assert_eq!(own.len(), english.len(), "{code}.json has unknown keys");
        }
    }

    #[test]
    fn picks_the_best_language() {
        let list = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let offered = list(&["en", "de", "pt-BR"]);
        assert_eq!(choose(&list(&["de-AT", "en"]), &offered), Some("de"));
        assert_eq!(choose(&list(&["fr", "pt_PT"]), &offered), Some("pt-BR"));
        assert_eq!(choose(&list(&["ja"]), &offered), Some("en"));
        let offered = list(&["en", "nb", "zh-CN", "zh-TW"]);
        assert_eq!(choose(&list(&["zh_HK.UTF-8"]), &offered), Some("zh-TW"));
        assert_eq!(choose(&list(&["zh-Hant-TW"]), &offered), Some("zh-TW"));
        for simplified in ["zh", "zh-Hans-HK", "zh-Hans-TW"] {
            assert_eq!(choose(&list(&[simplified]), &offered), Some("zh-CN"));
        }
        assert_eq!(choose(&list(&["nn_NO"]), &offered), Some("nb"));
        let offered = list(&["en", "he", "id", "pt-BR", "pt-PT", "sr-Latn", "sr"]);
        for (system, code) in [
            ("iw_IL", "he"),
            ("in_ID", "id"),
            ("pt_PT.UTF-8", "pt-PT"),
            ("pt-AO", "pt-PT"),
            ("pt-BR", "pt-BR"),
            ("sr_RS", "sr"),
            ("sr-Cyrl-RS", "sr"),
            ("sr_RS.UTF-8@latin", "sr-Latn"),
            ("sr-Latn-ME", "sr-Latn"),
        ] {
            assert_eq!(choose(&list(&[system]), &offered), Some(code), "{system}");
        }
    }

    /// A finished installer only has English built in and gets everything else from its package.
    #[test]
    #[cfg(feature = "write")]
    fn packages_contain_their_languages() {
        let changes = [("de".to_owned(), [("next".to_owned(), "Los".to_owned())].into())].into();
        let texts = complete(&["en".into(), "de".into()], &changes);
        assert_eq!(texts.keys().collect::<Vec<_>>(), ["de"]);
        assert_eq!((texts["de"]["next"].as_str(), texts["de"]["back"].as_str()), ("Los", "Zurück"));
        assert_eq!(texts["de"].len(), Msg::ALL.len());
    }

    #[test]
    fn projects_can_change_texts() {
        let changes = [("de".to_owned(), [("next".to_owned(), "Los".to_owned())].into())].into();
        assert_eq!(Language::new("de", &changes).get(Msg::Next), "Los");
        assert_eq!(Language::new("en", &changes).get(Msg::Next), "Next");
        let text = Language::new("en", &changes).fill(Msg::WelcomeTitle, &[("name", "Notes")]);
        assert!(text.contains("Notes"), "{text}");
    }
}
