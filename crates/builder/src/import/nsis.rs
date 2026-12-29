//! Scripts of NSIS.
//!
//! They are programs and not lists. This reader walks through them once, like an installer that people click through: it
//! follows what is certain, takes over what depends on something as if it always happened, and says so.

mod commands;
mod flow;
mod source;
mod values;

use super::{
    language,
    paths::{APP, join},
    programs::Start,
    sketch::{Old, Part, Sketch, When, short_id},
};
use flow::Mode;
use installwerk_core::Text;
use source::{Source, Statement};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

/// Functions that the installer calls by itself, and what does the same here.
const EVENTS: [(&str, &str); 8] = [
    (".onInit", "[requirements] and [[software]]"),
    (".onGUIInit", "[design]"),
    (".onSelChange", "component and option"),
    (".onVerifyInstDir", "install.folder"),
    (".onInstSuccess", "[[commands]]"),
    (".onGUIEnd", "[[commands]]"),
    ("un.onInit", "undo in [[commands]]"),
    ("un.onUninstSuccess", "undo in [[commands]]"),
];

struct Function {
    name: String,
    statements: Vec<Statement>,
}

struct Section {
    line: String,
    /// The name for people, without its signs.
    name: String,
    /// Its name in the script.
    id: String,
    group: String,
    is_hidden: bool,
    is_off: bool,
    statements: Vec<Statement>,
}

struct Reader<'a> {
    sketch: Sketch,
    folder: &'a Path,
    /// `!define`, with names in lower case.
    names: HashMap<String, String>,
    /// Names whose value is in a file that is not there, with that file.
    missing: HashMap<String, String>,
    /// By their name in lower case.
    functions: BTreeMap<String, Function>,
    /// Functions whose statements have been followed.
    followed: Vec<String>,
    /// Texts by their name in lower case and the code of the language.
    strings: HashMap<String, BTreeMap<String, String>>,
    languages: Vec<&'static str>,
    /// `Name`
    title: String,
    /// Names of variables that the script declares, in lower case.
    declared: Vec<String>,
    /// Their values, as far as they are certain.
    variables: HashMap<String, Option<String>>,
    /// `SetOutPath` in the notation of a project, or what has no counterpart.
    out: Result<String, String>,
    /// `SetOverwrite off`
    keeps: bool,
    /// `SetShellVarContext all`
    is_for_all: bool,
    /// Whether the installer writes to the part of the registry for programs with 32 bits.
    is_narrow: bool,
    /// Components by the name of their section in lower case.
    parts: HashMap<String, String>,
    /// What the script enters into the list of installed programs, by its name in lower case.
    listed: HashMap<String, String>,
    /// Files that the installer makes itself: the uninstaller and links to web pages.
    made: Vec<String>,
    mode: Mode,
    /// Folders that the script creates: the line, how it is written and where it is.
    folders: Vec<(String, String, String)>,
    temporary: Vec<String>,
    offered: Vec<(String, String)>,
    starts: Vec<Start>,
    stops: Vec<Start>,
}

pub fn read(text: &str, folder: &Path, definitions: &BTreeMap<String, String>) -> Sketch {
    let Source { statements, notes, names, missing, .. } = source::read(text, folder, definitions);
    let mut reader = Reader {
        sketch: Sketch::default(),
        folder,
        names,
        missing,
        functions: BTreeMap::new(),
        followed: Vec::new(),
        strings: HashMap::new(),
        languages: Vec::new(),
        title: String::new(),
        declared: Vec::new(),
        variables: HashMap::new(),
        out: Ok("{app}".into()),
        keeps: false,
        is_for_all: false,
        is_narrow: true,
        parts: HashMap::new(),
        listed: HashMap::new(),
        made: Vec::new(),
        mode: Mode::Install,
        folders: Vec::new(),
        temporary: Vec::new(),
        offered: Vec::new(),
        starts: Vec::new(),
        stops: Vec::new(),
    };
    for (line, text, thing) in notes {
        reader.sketch.note_about(&line, text, &thing);
    }
    let (general, sections) = reader.sort(statements);
    reader.texts(&general);
    reader.general(&general);
    reader.sections(sections, &general);
    reader.about();
    // Windows has a list for uninstalling, and links to web pages have been mentioned already.
    let made = std::mem::take(&mut reader.made);
    reader.sketch.shortcuts.retain(|shortcut| !made.contains(&join("{app}", &shortcut.target)));
    let (starts, stops) = (std::mem::take(&mut reader.starts), std::mem::take(&mut reader.stops));
    let temporary = std::mem::take(&mut reader.temporary);
    reader.sketch.run(starts, stops, &temporary);
    let icon = reader.listed.get("displayicon").cloned().unwrap_or_default();
    let icon = icon.split(',').next().unwrap_or_default().trim_matches('"').replace('\\', "/");
    let icon = icon.strip_prefix(APP).map(str::to_owned);
    reader.sketch.choose_main(&reader.offered, icon);
    reader.functions(&general);
    for (line, shown, folder) in std::mem::take(&mut reader.folders) {
        let is_used = reader.sketch.files.iter().any(|file| file.to.starts_with(&folder));
        if !is_used && folder != "{app}" {
            let text = "Empty folders are not created. Your program can do that when it needs them";
            reader.sketch.note_about(&line, text, &shown);
        }
    }
    reader.sketch
}

impl Reader<'_> {
    /// Separates sections and functions from what is outside of them.
    fn sort(&mut self, statements: Vec<Statement>) -> (Vec<Statement>, Vec<Section>) {
        let mut general = Vec::new();
        let mut sections: Vec<Section> = Vec::new();
        let mut groups: Vec<String> = Vec::new();
        let mut function: Option<String> = None;
        let mut is_inside = false;
        for statement in statements {
            match statement.command().as_str() {
                // The second and the third remember the choice of the last time.
                "section" | "${mementosection}" | "${mementounselectedsection}" => {
                    let mut words =
                        statement.words[1..].iter().filter(|word| !word.eq_ignore_ascii_case("/e"));
                    let mut is_off = statement.command().contains("unselected");
                    let mut name = words.next().cloned().unwrap_or_default();
                    if name.eq_ignore_ascii_case("/o") {
                        is_off = true;
                        name = words.next().cloned().unwrap_or_default();
                    }
                    is_inside = true;
                    sections.push(Section {
                        line: statement.line,
                        is_hidden: name.is_empty() || name.starts_with('-'),
                        name: name.trim_start_matches(['!', '-']).to_owned(),
                        id: words.next().cloned().unwrap_or_default().to_lowercase(),
                        group: groups.last().cloned().unwrap_or_default(),
                        is_off,
                        statements: Vec::new(),
                    });
                }
                "sectionend" | "${mementosectionend}" => is_inside = false,
                "sectiongroup" | "subsection" => {
                    let name = statement.words[1..].iter().find(|word| !word.starts_with('/'));
                    groups.push(name.map_or("", |name| name.trim_start_matches(['!', '-'])).to_owned());
                }
                "sectiongroupend" | "subsectionend" => drop(groups.pop()),
                "function" => {
                    let (name, statements) = (statement.word(1).to_owned(), Vec::new());
                    self.functions.insert(name.to_lowercase(), Function { name: name.clone(), statements });
                    function = Some(name.to_lowercase());
                }
                "functionend" => function = None,
                _ => match (&function, sections.last_mut().filter(|_| is_inside)) {
                    (Some(name), _) => {
                        let function = self.functions.get_mut(name);
                        function.into_iter().for_each(|function| function.statements.push(statement.clone()));
                    }
                    (None, Some(section)) => section.statements.push(statement),
                    (None, None) => general.push(statement),
                },
            }
        }
        (general, sections)
    }

    /// Languages and texts come first, because everything else can use them.
    fn texts(&mut self, general: &[Statement]) {
        let code_of = |word: &str| {
            language(word.trim_start_matches("${").trim_end_matches('}').trim_start_matches("LANG_"))
        };
        for statement in general {
            let line = &statement.line;
            let name = match statement.command().as_str() {
                "!insertmacro" if statement.word(1).eq_ignore_ascii_case("mui_language") => statement.word(2),
                "loadlanguagefile" => {
                    let file = statement.word(1).rsplit(['\\', '/']).next().unwrap_or_default();
                    file.split('.').next().unwrap_or_default()
                }
                "langstring" | "licenselangstring" => {
                    // Texts of a language that nobody knows are better than none.
                    let code = code_of(statement.word(2)).unwrap_or("en");
                    let texts = self.strings.entry(statement.word(1).to_lowercase()).or_default();
                    texts.insert(code.to_owned(), statement.word(3).to_owned());
                    continue;
                }
                "var" => {
                    let name = statement.words[1..].iter().find(|word| !word.starts_with('/'));
                    self.declared.extend(name.map(|name| name.to_ascii_lowercase()));
                    continue;
                }
                _ => continue,
            };
            match language(name) {
                Some(code) if self.languages.contains(&code) => {}
                Some(code) => self.languages.push(code),
                None => self.sketch.note_about(line, "Installwerk does not know this language yet", name),
            }
        }
        self.sketch.languages = self.languages.iter().map(|code| (*code).to_owned()).collect();
    }

    /// Everything outside of sections and functions.
    fn general(&mut self, general: &[Statement]) {
        let words = |statement: &Statement| (statement.line.clone(), statement.word(1).to_owned());
        // Who gets the program decides about many paths.
        let mut rights = String::from("admin");
        for statement in general {
            match (statement.command().as_str(), statement.word(1).to_lowercase().as_str()) {
                ("requestexecutionlevel", level) => rights = level.to_owned(),
                ("!insertmacro", "multiuser_page_installmode") => rights = "ask".into(),
                _ => {}
            }
        }
        // Some ask for them later, and others have forgotten to ask.
        let mut functions = self.functions.values().flat_map(|function| &function.statements);
        let asks = functions.any(|statement| statement.text().to_lowercase().contains("uac_runelevated"));
        let folder = general.iter().find(|statement| statement.command() == "installdir");
        let folder = folder.filter(|folder| folder.word(1).to_lowercase().starts_with("$programfiles"));
        if rights == "user" && (asks || folder.is_some()) {
            if let Some(folder) = folder.filter(|_| !asks) {
                let text = "Only administrators can write to this folder, so the program is installed for everybody now";
                self.sketch.note_about(&folder.line, text, folder.word(1));
            }
            rights = "admin".into();
        }
        self.sketch.scope = Some(match rights.as_str() {
            "ask" => "ask",
            "user" => "user",
            _ => "machine",
        });
        self.is_for_all = false;
        for statement in general {
            let (line, first) = words(statement);
            match statement.command().as_str() {
                "name" => self.title = first,
                "outfile" => self.out_file(&first, &line),
                "installdir" => self.install_dir(&first, &line),
                "icon" => self.sketch.icon = self.fixed_source(&first, &statement.base, &line),
                "licensedata" => self.license(&first, &statement.base, &line),
                "setcompress" => self.sketch.fast = first.eq_ignore_ascii_case("off"),
                "viaddversionkey" => {
                    let options =
                        statement.words[1..].iter().take_while(|word| word.starts_with('/')).count();
                    let (key, value) = (statement.word(options + 1), statement.word(options + 2));
                    self.names.insert(format!("/{}", key.to_lowercase()), value.to_owned());
                }
                "viproductversion" => {
                    self.names.entry("/productversion".into()).or_insert(first);
                }
                "setoverwrite" => self.keeps = first.eq_ignore_ascii_case("off"),
                "insttype" if !first.starts_with('/') => {
                    let text = "There are no kinds of installation such as \"compact\". People choose the parts themselves, and \
                                the first kind decides what is ticked";
                    self.sketch.note_about(&line, text, &self.word(&first, "en"));
                }
                "page" if first.eq_ignore_ascii_case("custom") => {
                    self.custom_page(statement.word(2), &line);
                    // The second one is called when people leave the page.
                    self.followed.push(statement.word(3).to_lowercase());
                }
                "!insertmacro" => {
                    let argument = statement.word(2);
                    match first.to_lowercase().as_str() {
                        "mui_page_license" => self.license(argument, &statement.base, &line),
                        "nsd_page" => self.custom_page(argument, &line),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        self.interface(general);
    }

    /// Definitions for the pages that come with NSIS.
    fn interface(&mut self, general: &[Statement]) {
        let get = |names: &HashMap<String, String>, name: &str| {
            names.get(name).cloned().filter(|value| !value.is_empty())
        };
        if let Some(icon) = get(&self.names, "mui_icon") {
            self.sketch.icon = self.fixed_source(&icon, "", "");
        }
        for name in ["mui_welcomefinishpage_bitmap", "mui_headerimage_bitmap"] {
            if get(&self.names, name).is_some_and(|value| !value.contains(source::NSIS)) {
                let text = "The pictures of the wizard have another shape here. Save one as PNG and enter it as design.banner.";
                self.sketch.note("", text);
            }
        }
        if let Some(program) = get(&self.names, "mui_finishpage_run")
            && let Ok(target) = self.target(&program, "")
            && let Some(own) = target.strip_prefix(APP)
        {
            self.offered.push((own.to_owned(), String::new()));
        }
        if let Some(file) = get(&self.names, "mui_finishpage_showreadme") {
            self.sketch.note_about("", "The last page does not offer to read this", &file);
        }
        if let Some(folder) = get(&self.names, "multiuser_installmode_instdir") {
            let folder = format!("$PROGRAMFILES\\{folder}");
            self.install_dir(&folder, "");
        }
        let has = |page: &str, own: &str| {
            general.iter().any(|statement| match statement.command().as_str() {
                "page" => statement.word(1).eq_ignore_ascii_case(page),
                "!insertmacro" => statement.word(1).eq_ignore_ascii_case(own),
                _ => false,
            })
        };
        let has_pages = has("instfiles", "mui_page_instfiles");
        self.sketch.fixed_folder = has_pages && !has("directory", "mui_page_directory");
    }

    fn custom_page(&mut self, function: &str, line: &str) {
        self.followed.push(function.to_lowercase());
        self.sketch.note_about(line, "Pages with questions of your own are described in [[pages]]", function);
    }

    fn out_file(&mut self, file: &str, line: &str) {
        let Ok(file) = self.value(file, line) else { return };
        let file = file.replace('\\', "/");
        let (folder, name) = file.rsplit_once('/').unwrap_or(("", &file));
        self.sketch.file_name = Some(name.trim_end_matches(".exe").trim_end_matches(".EXE").to_owned());
        // Everything in this folder is left out of the installer, so it cannot be the one of the project.
        let is_own = !folder.is_empty() && !folder.contains(['{', ':']) && !folder.starts_with(['.', '/']);
        self.sketch.output = is_own.then(|| folder.to_owned());
    }

    fn install_dir(&mut self, folder: &str, line: &str) {
        match self.target(folder, line) {
            Ok(folder) => self.sketch.folder = Some(folder),
            Err(what) => {
                let text = format!("The folder of the program depends on {what}. It gets the usual one.");
                self.sketch.note(line, text);
            }
        }
    }

    fn license(&mut self, file: &str, base: &str, line: &str) {
        let files = match file.strip_prefix("$(").and_then(|rest| rest.strip_suffix(')')) {
            Some(name) => self.strings.get(&name.to_lowercase()).cloned().unwrap_or_default(),
            None => BTreeMap::from([(String::new(), file.to_owned())]),
        };
        let files =
            files.into_iter().filter_map(|(code, file)| Some((code, self.fixed_source(&file, base, line)?)));
        let files: BTreeMap<String, String> = files.collect();
        if let Some(file) = files.values().find(|file| file.to_lowercase().ends_with(".rtf")) {
            let text = "The licence is shown as plain text. Save it as a text file and change app.license";
            self.sketch.note_about(line, text, file);
        }
        let first = files.values().next().cloned();
        self.sketch.license = match files.len() {
            0 | 1 => first.map(Text::Same),
            _ => Some(Text::PerLanguage(files)),
        };
    }

    /// Goes through the installer and then through the uninstaller.
    fn sections(&mut self, sections: Vec<Section>, general: &[Statement]) {
        let kinds =
            general.iter().filter(|s| s.command() == "insttype" && !s.word(1).starts_with('/')).count();
        let has_choice = general.iter().any(|statement| match statement.command().as_str() {
            "page" => statement.word(1).eq_ignore_ascii_case("components"),
            "!insertmacro" => statement.word(1).eq_ignore_ascii_case("mui_page_components"),
            _ => false,
        });
        let is_undo = |section: &Section| {
            section.name.eq_ignore_ascii_case("uninstall") || section.name.to_lowercase().starts_with("un.")
        };
        let (undo, sections): (Vec<Section>, Vec<Section>) = sections.into_iter().partition(is_undo);
        // Settings that count for everything that comes later.
        let first = self.functions.get(".oninit").map(|function| function.statements.clone());
        self.follow(&first.unwrap_or_default(), &When::default(), Mode::Prepare);
        for section in sections {
            self.out = Ok("{app}".into());
            let kinds_of: Vec<&str> = section
                .statements
                .iter()
                .filter(|statement| statement.command() == "sectionin")
                .flat_map(|statement| statement.words[1..].iter().map(String::as_str))
                .collect();
            let is_required = kinds_of.iter().any(|word| word.eq_ignore_ascii_case("ro"));
            let is_off = section.is_off || (kinds > 0 && !is_required && !kinds_of.contains(&"1"));
            let mut when = When::default();
            if !has_choice && section.is_off {
                let text = "Nobody can choose this part, so only the code of the script could install it. It is left out";
                self.sketch.note_about(&section.line, text, &section.name);
                continue;
            }
            if has_choice && !section.is_hidden {
                let name = self.words(&section.name, &section.line);
                let base = if section.id.is_empty() { name.get("en").to_owned() } else { section.id.clone() };
                let part = Part {
                    id: short_id(
                        base.trim_start_matches("sec").trim_start_matches('_'),
                        &self.sketch.components,
                    ),
                    description: self.description(&section, general),
                    name,
                    required: is_required,
                    selected: !is_off,
                };
                when.component = Some(part.id.clone());
                self.parts.insert(section.id.clone(), part.id.clone());
                self.sketch.components.push(part);
            }
            self.follow(&section.statements, &when, Mode::Install);
        }
        self.questions_about_shortcuts();
        for section in undo {
            self.out = Ok("{app}".into());
            self.follow(&section.statements, &When::default(), Mode::Uninstall);
        }
    }

    /// `!insertmacro MUI_DESCRIPTION_TEXT ${SecDocs} $(DESC_Docs)` or else the name of the group.
    fn description(&mut self, section: &Section, general: &[Statement]) -> Option<Text> {
        let wanted = format!("${{{}}}", section.id);
        let is_about = |statement: &&Statement| {
            statement.word(1).eq_ignore_ascii_case("mui_description_text")
                && statement.word(2).eq_ignore_ascii_case(&wanted)
        };
        // The macro may be in a function of the author.
        let functions = self.functions.values().flat_map(|function| &function.statements);
        let found = general.iter().chain(functions).find(is_about);
        let found = found.map(|statement| (statement.word(3).to_owned(), statement.line.clone()));
        let (text, line) = found.unwrap_or_else(|| (section.group.clone(), section.line.clone()));
        Some(self.words(&text, &line)).filter(|text| !text.is_empty())
    }

    /// Parts that contain nothing but shortcuts are questions: "Icon on the desktop".
    fn questions_about_shortcuts(&mut self) {
        for part in std::mem::take(&mut self.sketch.components) {
            let is_used = |when: &When| when.component.as_ref() == Some(&part.id);
            let starts = self.starts.iter().any(|start| is_used(&start.when));
            let has_shortcut = self.sketch.shortcuts.iter().any(|shortcut| is_used(&shortcut.when));
            if part.required || starts || !has_shortcut || self.sketch.whens().any(is_used) {
                self.sketch.components.push(part);
                continue;
            }
            for shortcut in &mut self.sketch.shortcuts {
                if shortcut.when.component.as_ref() == Some(&part.id) {
                    shortcut.when = When { option: Some(part.id.clone()), ..Default::default() };
                }
            }
            self.sketch.options.push(part);
        }
    }

    /// What the program is called and who made it. Scripts say that in the list of installed programs, in the properties of
    /// the installer or in definitions.
    fn about(&mut self) {
        let first = |names: &[&str]| {
            let listed = names.iter().find_map(|name| self.listed.get(*name));
            let defined = || names.iter().find_map(|name| self.names.get(*name));
            listed.or_else(defined).cloned().unwrap_or_default()
        };
        let version = first(&[
            "displayversion",
            "/productversion",
            "/fileversion",
            "product_version",
            "app_version",
            "appversion",
            "version",
            "myversion",
            "ver",
        ]);
        let publisher = first(&[
            "publisher",
            "/companyname",
            "product_publisher",
            "app_publisher",
            "company_name",
            "companyname",
        ]);
        let mut urls = vec![
            first(&["urlinfoabout", "product_web_site"]),
            first(&["helplink"]),
            first(&["urlupdateinfo"]),
        ];
        let copyright = first(&["/legalcopyright"]);

        // `Name "Acme Notes 1.2"`
        let title = self.word(&self.title, "en").replace("&&", "&");
        let is_version = |word: &&str| word.contains('.') && word.starts_with(|c: char| c.is_ascii_digit());
        let in_title = title.split_whitespace().find(is_version).unwrap_or_default().to_owned();
        let version = match version.trim() {
            version if version.contains("${") && !in_title.is_empty() => in_title.clone(),
            "" => in_title.clone(),
            version => version.to_owned(),
        };
        let shown = if in_title.is_empty() { self.word(&version, "en") } else { in_title };
        let name = title.split_once(&shown).map_or("", |(name, _)| name).trim_end_matches([' ', '-', '_']);
        // `Notes v1.2`, but not `Dev 1.2`
        let name = [" v", " V", " Version"].iter().find_map(|end| name.strip_suffix(end)).unwrap_or(name);
        let is_whole = shown.is_empty() || name.trim().is_empty();
        self.sketch.name = if is_whole { title.clone() } else { name.trim().to_owned() };
        let parts = version.split("${").filter_map(|part| part.split('}').next());
        let file = parts.filter_map(|name| self.missing.get(&name.to_lowercase())).next().cloned();
        self.sketch.version = match file {
            Some(file) => {
                let text = "The version is in a file that is not there yet. Enter it in [app]";
                self.sketch.note_about("", text, &file);
                "1.0.0".into()
            }
            None => self.value(&version, "").unwrap_or_default(),
        };
        self.sketch.publisher = self.word(&publisher, "en");
        self.sketch.copyright = self.word(&copyright, "en");
        urls = urls.iter().map(|url| self.word(url, "en")).filter(|url| url.starts_with("http")).collect();
        urls.dedup();
        let mut urls = urls.into_iter();
        self.sketch.website = urls.next().unwrap_or_default();
        self.sketch.support = urls.next().unwrap_or_default();
        if let (Some(name), false) = (&mut self.sketch.file_name, self.sketch.version.is_empty()) {
            *name = name.replace(&self.sketch.version, "{version}");
        }
        self.sketch.old = self.listed.get("/key").map(|key| Old { key: key.clone(), args: "/S" });
    }

    /// Functions that only the script knows what they are for.
    fn functions(&mut self, general: &[Statement]) {
        for statement in general.iter().filter(|statement| statement.command() == "uninstpage") {
            self.followed.push(statement.word(2).to_lowercase());
        }
        for (key, Function { name, statements }) in &self.functions {
            let Some(first) = statements.first() else { continue };
            if !commands::matter(statements, key.starts_with("un.")) {
                continue;
            }
            if let Some((_, instead)) = EVENTS.iter().find(|(event, _)| event.eq_ignore_ascii_case(name)) {
                let text = format!("What the function {name} does may be possible with {instead}.");
                self.sketch.note(&first.line, text);
            } else if !self.followed.contains(key) {
                let text = "These functions are not taken over, because only the script knows when they run";
                self.sketch.note_about(&first.line, text, name);
            }
        }
    }
}
