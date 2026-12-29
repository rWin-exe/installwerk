//! Everything besides files: shortcuts, file types, links, variables, the registry and services. All of it is the same
//! as what the installer sets up for everyone.

use super::{
    ICON, KEY_IN_REGISTRY, MACHINE, PERSON, Package, WIDE,
    database::row,
    names::both,
    path_of,
    text::{APP, APP_TEXT, literal},
};
use anyhow::Result;
use installwerk_core::manifest::{Place, RegistryData};
use std::collections::{BTreeMap, BTreeSet};

const CLASSES: &str = "Software\\Classes";
/// Where the package remembers the installation folder, with a backslash at the end and the way texts contain it.
pub(super) const FOLDER: &str = "Folder";
pub(super) const FOLDER_TEXT: &str = "FolderText";

/// What happens to a service: it is stopped while files are replaced, and it is stopped and deleted at the end.
const STOP_AND_DELETE: i32 = 2 | 32 | 128;
const START: i32 = 1;

impl Package<'_> {
    pub(super) fn add_system(&mut self) -> Result<()> {
        let main = self.features[&(None, None)].clone();
        self.extras(&main);
        self.add_shortcuts()?;
        self.add_file_types()?;
        self.add_links()?;
        self.add_variables()?;
        self.add_registry()?;
        self.add_services()
    }

    /// Where the package remembers something in the registry.
    pub(super) fn own_key(&self) -> String {
        format!("Software\\Installwerk\\Packages\\{}", self.manifest.app.id)
    }

    /// The component of a feature for everything that is not a file.
    fn extras(&mut self, feature: &str) -> String {
        if let Some(id) = self.extras.get(feature) {
            return id.clone();
        }
        let (id, number) = self.component("with_", feature, feature);
        let key = self.own_key();
        let value = if self.extras.is_empty() {
            // The next version looks for the folder here, and whoever removes the program has to find every text again
            // that contains it.
            self.add_value(MACHINE, &key, FOLDER_TEXT, &format!("[{APP_TEXT}]"), &id);
            self.add_value(MACHINE, &key, FOLDER, &format!("[{APP}]"), &id)
        } else {
            self.add_value(MACHINE, &key, feature, "#1", &id)
        };
        self.add_component(feature, &id, number, "", value);
        self.extras.insert(feature.to_owned(), id.clone());
        id
    }

    /// A component that Windows recognises by one of its values in the registry.
    fn add_component(&mut self, feature: &str, id: &str, number: String, condition: &str, key: String) {
        self.database.add("Component", row![id, number, APP, WIDE | KEY_IN_REGISTRY, condition, key]);
        self.database.add("FeatureComponents", row![feature, id]);
    }

    /// Key, name and value may contain folders. Returns the name of the row.
    fn add_value(&mut self, root: i32, key: &str, name: &str, value: &str, component: &str) -> String {
        let about = if name.is_empty() { key.rsplit('\\').next().unwrap_or_default() } else { name };
        let id = self.ids.make("value_", about, 72);
        self.database.add("Registry", row![&id, root, key, name, value, component]);
        id
    }

    fn add_shortcuts(&mut self) -> Result<()> {
        let m = self.manifest;
        let several = m.shortcuts.iter().filter(|s| s.place == Place::Menu).count() > 1;
        let mut cleaned = BTreeSet::new();
        // The rules of Microsoft for packages want shortcuts to be by themselves, together with a value in the registry
        // of the person who installs the program. Companies check that before they distribute a package.
        let mut components: BTreeMap<String, String> = BTreeMap::new();
        for s in &m.shortcuts {
            let Some(feature) = self.feature(&s.when) else { continue };
            let component = match components.get(&feature) {
                Some(id) => id.clone(),
                None => {
                    let (id, number) = self.component("shortcuts_", &feature, &feature);
                    let (key, name) = (self.own_key(), format!("shortcuts_{feature}"));
                    let key = self.add_value(PERSON, &key, &name, "#1", &id);
                    self.add_component(&feature, &id, number, "", key);
                    components.insert(feature.clone(), id.clone());
                    id
                }
            };
            let folder = match s.place {
                Place::Menu if several => {
                    let menu = self.root("ProgramMenuFolder");
                    let folder = self.folder(&menu, &file_name(&m.app.name), None);
                    // Windows only deletes this folder if somebody tells it to.
                    if cleaned.insert(feature.clone()) {
                        let id = self.ids.make("clean_", &feature, 72);
                        self.database.add("RemoveFile", row![id, &component, "", &folder, 2]);
                    }
                    folder
                }
                Place::Menu => self.root("ProgramMenuFolder"),
                Place::Desktop => self.root("DesktopFolder"),
                Place::Autostart => self.root("StartupFolder"),
            };
            let target = self.template(&s.target)?;
            let working = target.place().and_then(|(folder, mut parts)| {
                parts.pop();
                self.place(folder, &parts)
            });
            let args = s.args.iter().map(|a| Ok(self.template(a)?.argument())).collect::<Result<Vec<_>>>()?;
            let name = file_name(s.name.get(self.language));
            let id = self.ids.make("shortcut_", &name, 72);
            let own = s.target.to_lowercase().ends_with(".exe");
            let icon = (self.icon && !own).then_some(ICON);
            let about = m.app.description.get(self.language).replace(['\r', '\n'], " ");
            let about: String = about.trim().chars().take(255).collect();
            self.database.add(
                "Shortcut",
                row![
                    id,
                    &folder,
                    both(&name, &folder),
                    component,
                    target.path(),
                    args.join(" "),
                    about,
                    "",
                    icon,
                    icon.map(|_| 0),
                    "",
                    working
                ],
            );
        }
        Ok(())
    }

    /// The command that opens something, and the icon for it.
    fn add_opener(&mut self, class: &str, target: &str, component: &str) -> Result<()> {
        let target = self.template(target)?.path();
        let key = format!("{CLASSES}\\{}", literal(class));
        if target.to_lowercase().ends_with(".exe") {
            self.add_value(
                MACHINE,
                &format!("{key}\\DefaultIcon"),
                "",
                &format!("\"{target}\",0"),
                component,
            );
        }
        let command = format!("\"{target}\" \"%1\"");
        self.add_value(MACHINE, &format!("{key}\\shell\\open\\command"), "", &command, component);
        Ok(())
    }

    fn add_file_types(&mut self) -> Result<()> {
        let m = self.manifest;
        for (i, t) in m.file_types.iter().enumerate() {
            let Some(feature) = self.feature(&t.when) else { continue };
            let component = self.extras(&feature);
            let class = format!("{}.{}", m.app.id, t.extension);
            let name = literal(t.name.get(self.language));
            self.add_value(MACHINE, &format!("{CLASSES}\\{class}"), "", &string(&name), &component);
            self.add_opener(&class, &t.target, &component)?;
            let extension = format!("{CLASSES}\\.{}", literal(&t.extension));
            self.add_value(MACHINE, &format!("{extension}\\OpenWithProgids"), &class, "", &component);

            // It only becomes the standard program if there is none. Everything else is up to the user.
            let property = format!("FILETYPE{}", i + 1);
            self.search(&property, &extension, "");
            let (id, number) = self.component("opens_", &t.extension, &t.extension);
            let key = self.add_value(MACHINE, &extension, "", &class, &id);
            self.add_value(MACHINE, &extension, "Content Type", &string(&literal(&t.mime)), &id);
            let condition = format!("NOT {property} OR {property} = \"{class}\"");
            self.add_component(&feature, &id, number, &condition, key);
        }
        Ok(())
    }

    /// Puts a value from the registry into a property before anything else happens.
    pub(super) fn search(&mut self, property: &str, key: &str, name: &str) {
        let id = self.ids.make("search_", property, 72);
        // As it is, and from the registry of 64-bit programs.
        const VALUE: i32 = 2 | 16;
        self.database.add("RegLocator", row![&id, MACHINE, key, name, VALUE]);
        self.database.add("AppSearch", row![property, id]);
        self.database.table("Signature");
        self.public.push(property.to_owned());
    }

    fn add_links(&mut self) -> Result<()> {
        let m = self.manifest;
        for s in &m.url_schemes {
            let Some(feature) = self.feature(&s.when) else { continue };
            let component = self.extras(&feature);
            let key = format!("{CLASSES}\\{}", literal(&s.scheme));
            self.add_value(MACHINE, &key, "", &format!("URL:{}", literal(&m.app.name)), &component);
            self.add_value(MACHINE, &key, "URL Protocol", "", &component);
            self.add_opener(&s.scheme, &s.target, &component)?;
        }
        Ok(())
    }

    fn add_variables(&mut self) -> Result<()> {
        let m = self.manifest;
        // Both come and go with the program, and are for everyone.
        const KIND: &str = "=-*";
        let mut known = BTreeSet::new();
        for t in &m.terminal {
            let Some(feature) = self.feature(&t.when) else { continue };
            let Some((folder, _)) = t.target.rsplit_once('/') else { continue };
            if !known.insert(folder) {
                continue;
            }
            let component = self.extras(&feature);
            let folder = self.template(folder)?.path();
            let id = self.ids.make("path_", &t.name, 72);
            // Behind everything that is there already.
            self.database
                .add("Environment", row![id, format!("{KIND}PATH"), format!("[~];{folder}"), component]);
        }
        for v in &m.variables {
            let Some(feature) = self.feature(&v.when) else { continue };
            let component = self.extras(&feature);
            let value = self.template(&v.value)?.text();
            let id = self.ids.make("variable_", &v.name, 72);
            self.database.add("Environment", row![id, format!("{KIND}{}", v.name), value, component]);
        }
        Ok(())
    }

    fn add_registry(&mut self) -> Result<()> {
        // Values of a single person cannot be together with those for everyone.
        let mut personal: BTreeMap<String, String> = BTreeMap::new();
        for r in &self.manifest.registry {
            let Some(feature) = self.feature(&r.when) else { continue };
            let value = match &r.data {
                RegistryData::Number(number) => format!("#{number}"),
                RegistryData::Text(text) => string(&self.template(text)?.text()),
                RegistryData::List(list) => {
                    let list: Vec<String> =
                        list.iter().map(|t| Ok(self.template(t)?.text())).collect::<Result<_>>()?;
                    // Without a separator, a single text would not be a list.
                    if list.len() == 1 { format!("[~]{}[~]", list[0]) } else { list.join("[~]") }
                }
            };
            let name = literal(&r.name);
            let Some(key) = r.key.strip_prefix("HKCU\\") else {
                let component = self.extras(&feature);
                let key = literal(r.key.strip_prefix("HKLM\\").unwrap_or(&r.key));
                self.add_value(MACHINE, &key, &name, &value, &component);
                continue;
            };
            if let Some(component) = personal.get(&feature) {
                self.add_value(PERSON, &literal(key), &name, &value, &component.clone());
                continue;
            }
            let (id, number) = self.component("person_", &feature, &feature);
            let key = self.add_value(PERSON, &literal(key), &name, &value, &id);
            self.add_component(&feature, &id, number, "", key);
            personal.insert(feature, id);
        }
        Ok(())
    }

    fn add_services(&mut self) -> Result<()> {
        for s in &self.manifest.services {
            let Some(feature) = self.feature(&s.when) else { continue };
            // Windows ties a service to the file of its program.
            let Some((folder, parts)) = self.template(&s.target)?.place() else { continue };
            let path = path_of(folder, &parts).to_lowercase();
            let Some((component, of_file)) = self.files.get(&path).cloned() else { continue };
            // If only the service can be left out, but not its program, the suggestion of the project applies.
            if feature != of_file && !self.suggested.allows(&s.when) {
                continue;
            }
            let args = s.args.iter().map(|a| Ok(self.template(a)?.argument())).collect::<Result<Vec<_>>>()?;
            let (name, label, about) = (literal(&s.name), literal(&s.label), literal(&s.description));
            let (start, begin) = if s.automatic { (2, START) } else { (3, 0) };
            let id = self.ids.make("service_", &s.name, 72);
            // A program of its own, and the installation fails without it.
            const KIND: i32 = 16;
            const VITAL: i32 = 32768 | 1;
            self.database.add(
                "ServiceInstall",
                row![
                    &id,
                    &name,
                    label,
                    KIND,
                    start,
                    VITAL,
                    "",
                    "",
                    "",
                    "",
                    args.join(" "),
                    &component,
                    about
                ],
            );
            self.database.add("ServiceControl", row![id, name, begin | STOP_AND_DELETE, "", 1, component]);
        }
        Ok(())
    }
}

/// The same letters that the installer leaves out.
fn file_name(text: &str) -> String {
    let allowed = text.chars().filter(|c| !"<>:\"/\\|?*".contains(*c));
    allowed.collect::<String>().trim_end_matches(['.', ' ']).to_owned()
}

/// A number sign at the beginning would announce a number.
fn string(text: &str) -> String {
    if text.starts_with('#') { format!("#{text}") } else { text.to_owned() }
}
