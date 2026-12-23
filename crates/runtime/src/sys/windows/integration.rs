//! Start menu, list of installed programs, file types, links, search path, variables and services.

use super::{
    Service, Value, delete_empty_key, delete_value, environment_key, known_folder, read_text,
    remove_search_path, remove_service, wide,
};
use crate::engine::action::{Action, Setting};
use anyhow::{Context, Result};
use installwerk_core::{
    manifest::{Data, Place, RegistryData},
    record::Item,
};
use std::{
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_CommonStartup, FOLDERID_Desktop, FOLDERID_Programs,
    FOLDERID_PublicDesktop, FOLDERID_Startup,
};

/// A shortcut file (`.lnk`).
#[derive(Clone, Debug, PartialEq)]
pub struct Shortcut {
    pub path: PathBuf,
    pub target: PathBuf,
    pub args: Vec<String>,
    pub folder: PathBuf,
    pub description: String,
    pub icon: PathBuf,
}

impl Shortcut {
    pub fn create(&self) -> Result<()> {
        use windows::{
            Win32::{
                System::Com::{
                    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                    CoUninitialize, IPersistFile,
                },
                UI::Shell::{IShellLinkW, ShellLink},
            },
            core::{HSTRING, Interface},
        };
        let args: Vec<String> = self.args.iter().map(|a| quote(a)).collect();
        // SAFETY: the interfaces are used on this thread only and released before the matching end.
        unsafe {
            let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let result = (|| {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(&HSTRING::from(self.target.as_os_str()))?;
                link.SetArguments(&HSTRING::from(args.join(" ")))?;
                link.SetWorkingDirectory(&HSTRING::from(self.folder.as_os_str()))?;
                link.SetDescription(&HSTRING::from(self.description.as_str()))?;
                link.SetIconLocation(&HSTRING::from(self.icon.as_os_str()), 0)?;
                link.cast::<IPersistFile>()?.Save(&HSTRING::from(self.path.as_os_str()), true)
            })();
            if started {
                CoUninitialize();
            }
            Ok(result?)
        }
    }
}

/// Quotes one part of a command line the way Windows programs take it apart.
fn quote(text: &str) -> String {
    if !text.is_empty() && !text.contains([' ', '\t', '"']) {
        return text.to_owned();
    }
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in text.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', slashes));
    out + "\""
}

fn value(key: &str, name: &str, value: Value) -> Action {
    Action::Registry { key: key.into(), name: name.into(), value }
}

fn text(key: &str, name: &str, content: &str) -> Action {
    value(key, name, Value::Text(content.to_owned()))
}

pub fn integrate(setting: &Setting, _: &mut dyn FnMut(&Data) -> Result<Vec<u8>>) -> Result<Vec<Action>> {
    let m = setting.manifest;
    let everyone = setting.everyone();
    let language = setting.language();
    let root = if everyone { "HKLM" } else { "HKCU" };
    let uninstaller = setting.state.join(crate::engine::UNINSTALLER);
    let mut actions = Vec::new();
    // The uninstaller contains the icon of the project, so programs without one of their own can use it.
    let icon_of = |target: &Path| {
        let own = target.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
        if own { target.to_owned() } else { uninstaller.clone() }
    };

    let shortcuts: Vec<_> = m.shortcuts.iter().filter(|s| setting.allows(&s.when)).collect();
    let several = shortcuts.iter().filter(|s| s.place == Place::Menu).count() > 1;
    for s in shortcuts {
        let place = |own, shared| known_folder(if everyone { shared } else { own });
        let folder = match s.place {
            Place::Menu => {
                let menu = place(&FOLDERID_Programs, &FOLDERID_CommonPrograms);
                menu.map(|f| if several { f.join(file_name(&m.app.name)) } else { f })
            }
            Place::Desktop => place(&FOLDERID_Desktop, &FOLDERID_PublicDesktop),
            Place::Autostart => place(&FOLDERID_Startup, &FOLDERID_CommonStartup),
        };
        let folder = folder.context("a folder of Windows is missing")?;
        let target = setting.folders.resolve(&s.target)?;
        actions.push(Action::Shortcut(Shortcut {
            path: folder.join(format!("{}.lnk", file_name(s.name.get(language)))),
            icon: icon_of(&target),
            args: s.args.iter().map(|a| setting.folders.fill(a)).collect::<Result<_>>()?,
            folder: target.parent().unwrap_or(&setting.choices.folder).to_owned(),
            description: m.app.description.get(language).to_owned(),
            target,
        }));
    }

    let classes = format!("{root}\\Software\\Classes");
    let open = |class: &str, target: &str, actions: &mut Vec<Action>| -> Result<()> {
        let target = setting.folders.resolve(target)?;
        let icon = format!("\"{}\",0", icon_of(&target).display());
        actions.push(text(&format!("{classes}\\{class}\\DefaultIcon"), "", &icon));
        let command = format!("\"{}\" \"%1\"", target.display());
        actions.push(text(&format!("{classes}\\{class}\\shell\\open\\command"), "", &command));
        Ok(())
    };
    for t in m.file_types.iter().filter(|t| setting.allows(&t.when)) {
        let class = format!("{}.{}", m.app.id, t.extension);
        actions.push(text(&format!("{classes}\\{class}"), "", t.name.get(language)));
        open(&class, &t.target, &mut actions)?;
        let extension = format!("{classes}\\.{}", t.extension);
        actions.push(text(&format!("{extension}\\OpenWithProgids"), &class, ""));
        // Only become the standard program if there is none; everything else is up to the user.
        let current = read_text(&extension, "").filter(|c| !c.is_empty());
        if current.is_none_or(|c| c == class) {
            actions.push(text(&extension, "", &class));
            actions.push(text(&extension, "Content Type", &t.mime));
        }
    }
    for s in m.url_schemes.iter().filter(|s| setting.allows(&s.when)) {
        let key = format!("{classes}\\{}", s.scheme);
        actions.push(text(&key, "", &format!("URL:{}", m.app.name)));
        actions.push(text(&key, "URL Protocol", ""));
        open(&s.scheme, &s.target, &mut actions)?;
    }

    let mut folders: Vec<PathBuf> = Vec::new();
    for t in m.terminal.iter().filter(|t| setting.allows(&t.when)) {
        if let Some(folder) = setting.folders.resolve(&t.target)?.parent().map(Path::to_owned)
            && !folders.contains(&folder)
        {
            folders.push(folder);
        }
    }
    actions.extend(folders.into_iter().map(|folder| Action::SearchPath { folder, everyone }));
    for v in m.variables.iter().filter(|v| setting.allows(&v.when)) {
        actions.push(text(environment_key(everyone), &v.name, &setting.folders.fill(&v.value)?));
    }
    for r in m.registry.iter().filter(|r| setting.allows(&r.when)) {
        let rooted = ["HKCU\\", "HKLM\\"].iter().any(|p| r.key.starts_with(p));
        let key = if rooted { r.key.clone() } else { format!("{root}\\{}", r.key) };
        let content = match &r.data {
            RegistryData::Number(n) => Value::Number(*n),
            RegistryData::Text(t) => Value::Text(setting.folders.fill(t)?),
            RegistryData::List(l) => {
                Value::List(l.iter().map(|t| setting.folders.fill(t)).collect::<Result<_>>()?)
            }
        };
        actions.push(value(&key, &r.name, content));
    }
    for s in m.services.iter().filter(|s| setting.allows(&s.when)) {
        let mut command = quote(&setting.folders.resolve(&s.target)?.to_string_lossy());
        for arg in &s.args {
            command.push(' ');
            command.push_str(&quote(&setting.folders.fill(arg)?));
        }
        actions.push(Action::Service(Service {
            name: s.name.clone(),
            label: s.label.clone(),
            description: s.description.clone(),
            command,
            automatic: s.automatic,
            everyone,
        }));
    }
    actions.extend(installed_programs(setting, root, &uninstaller));
    Ok(actions)
}

/// The entry in the list of installed programs.
fn installed_programs(setting: &Setting, root: &str, uninstaller: &Path) -> Vec<Action> {
    let app = &setting.manifest.app;
    let key = format!("{root}\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{}", app.id);
    let uninstaller = uninstaller.display();
    let entries = setting.manifest.entries.iter().filter(|e| setting.allows(&e.when));
    let size: u64 = entries.filter_map(|e| e.data.as_ref()).map(|d| d.size).sum();
    let date = crate::log::timestamp(std::time::SystemTime::now())[..10].replace('-', "");
    let mut actions: Vec<Action> = [
        ("DisplayName", app.name.as_str()),
        ("DisplayVersion", app.version.as_str()),
        ("Publisher", app.publisher.as_str()),
        ("DisplayIcon", &format!("{uninstaller},0")),
        ("InstallLocation", &setting.choices.folder.to_string_lossy()),
        ("InstallDate", &date),
        ("UninstallString", &format!("\"{uninstaller}\"")),
        ("QuietUninstallString", &format!("\"{uninstaller}\" --silent")),
        ("URLInfoAbout", app.website.as_str()),
        ("HelpLink", app.support.as_str()),
        ("Comments", app.description.get(setting.language())),
    ]
    .iter()
    .filter(|(_, content)| !content.is_empty())
    .map(|(name, content)| text(&key, name, content))
    .collect();
    // Changes are made by starting the installer again.
    let kilobytes = u32::try_from(size / 1024).unwrap_or(u32::MAX);
    for (name, number) in [("EstimatedSize", kilobytes), ("NoModify", 1), ("NoRepair", 1)] {
        actions.push(value(&key, name, Value::Number(number)));
    }
    actions
}

fn file_name(text: &str) -> String {
    let allowed = text.chars().filter(|c| !"<>:\"/\\|?*".contains(*c));
    allowed.collect::<String>().trim_end_matches(['.', ' ']).to_owned()
}

/// Removes items that are not simply files.
pub fn remove_item(item: &Item) -> Result<()> {
    match item {
        Item::Registry { key, name } => delete_value(key, name),
        Item::RegistryKey(key) => delete_empty_key(key),
        Item::SearchPath { folder, everyone } => remove_search_path(folder, *everyone),
        Item::Service { name, everyone } => remove_service(name, *everyone),
        _ => Ok(()),
    }
}

/// Tells running programs about changed file types and variables.
pub fn refresh(items: &[Item]) {
    use windows_sys::Win32::UI::{
        Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify},
        WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE},
    };
    let registry =
        |part: &str| items.iter().any(|i| matches!(i, Item::Registry { key, .. } if key.contains(part)));
    // SAFETY: the text ends with zero and lives until the call returns.
    unsafe {
        if registry("\\Classes\\") {
            SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null());
        }
        if registry("Environment") || items.iter().any(|i| matches!(i, Item::SearchPath { .. })) {
            let name = wide("Environment");
            let text = name.as_ptr() as isize;
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                text,
                SMTO_ABORTIFHUNG,
                3000,
                null_mut(),
            );
        }
    }
}

/// Only needed on Linux.
pub fn remove_caches(_: &[Item]) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::{missing_keys, read_value, write_value};

    #[test]
    fn arguments_are_quoted_like_windows_reads_them() {
        assert_eq!(quote("plain"), "plain");
        assert_eq!(quote("with space"), "\"with space\"");
        assert_eq!(quote("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(quote("C:\\my dir\\"), "\"C:\\my dir\\\\\"");
    }

    #[test]
    fn registry_values_come_and_go() {
        let base = format!("HKCU\\Software\\installwerk-test-{}", std::process::id());
        let key = format!("{base}\\a\\b");
        assert_eq!(missing_keys(&key), [base.clone(), format!("{base}\\a"), key.clone()]);
        write_value(&key, "text", &Value::Text("grüße".into())).unwrap();
        write_value(&key, "number", &Value::Number(7)).unwrap();
        assert_eq!(read_text(&key, "text").as_deref(), Some("grüße"));
        assert!(missing_keys(&key).is_empty());
        delete_empty_key(&key).unwrap();
        assert!(read_value(&key, "number").is_some(), "keys with contents stay");
        for name in ["text", "number"] {
            delete_value(&key, name).unwrap();
        }
        for key in [key.clone(), format!("{base}\\a"), base.clone()] {
            delete_empty_key(&key).unwrap();
        }
        assert_eq!(missing_keys(&base), [base]);
    }
}
