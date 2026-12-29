//! Programs that run while installing: many of them have a setting of their own.

use super::{
    paths::{APP, file_name, is_program},
    sketch::{Command, Place, Run, Service, Sketch, When},
};
use crate::arguments;

/// Programs of Windows that end by themselves, whether somebody waits for them or not.
const SHORT: [&str; 10] =
    ["regsvr32", "sc", "net", "netsh", "reg", "schtasks", "icacls", "attrib", "taskkill", "certutil"];

/// A program that the script starts.
pub struct Start {
    pub line: String,
    /// The way it is written in the script.
    pub shown: String,
    /// The error is something without a counterpart.
    pub run: Result<Run, String>,
    pub waits: bool,
    pub when: When,
    /// Something that only the script can decide.
    pub unclear: Option<String>,
}

impl Start {
    /// The file name of the program in lower case.
    fn name(&self) -> String {
        let first = arguments::split(&self.shown).into_iter().next().unwrap_or_default();
        file_name(&first.replace('\\', "/")).to_lowercase()
    }
}

impl Sketch {
    /// Turns what runs into services, software and commands. `stops` runs when uninstalling, and `temporary` are the names
    /// of files that are only unpacked for a moment.
    pub fn run(&mut self, starts: Vec<Start>, stops: Vec<Start>, temporary: &[String]) {
        let mut stops: Vec<Start> = stops.into_iter().collect();
        let mut others = Vec::new();
        for start in starts {
            match start.run.as_ref().ok().and_then(service) {
                Some(service) => self.services.push(service),
                None => others.push(start),
            }
        }
        for start in others {
            let (line, shown) = (&start.line, &start.shown);
            let name = start.name();
            if let Some(software) = known_software(&name) {
                if !self.software.contains(&software) {
                    self.software.push(software.clone());
                }
                let text = "This software is loaded from its publisher if it is missing, and is no longer a part of your installer";
                self.note_about(line, text, &software);
                continue;
            }
            if temporary.contains(&name) {
                let text = "Another installer runs. Describe it in [[software]] with from and found, so that it only runs if \
                            something is missing";
                self.note_about(line, text, shown);
                continue;
            }
            let run = match start.run {
                Ok(run) => run,
                Err(what) => {
                    let text = format!("Not taken over, because Installwerk has no counterpart of {what}");
                    self.note_about(line, text, shown);
                    continue;
                }
            };
            if self.describes_service(&run) {
                continue;
            }
            if let Some(unclear) = &start.unclear {
                let text = format!("Left out, because Installwerk cannot check whether {unclear}");
                self.note_about(line, text, shown);
                continue;
            }
            if !start.waits && !SHORT.iter().any(|name| run.program.eq_ignore_ascii_case(name)) {
                let text = "Left out, because Installwerk waits until a command has finished";
                self.note_about(line, text, shown);
                continue;
            }
            let own = |stop: &Start| stop.run.as_ref().is_ok_and(|stop| stop.program == run.program);
            let undo = stops.iter().position(own).and_then(|i| stops.remove(i).run.ok());
            // The scripts go on whatever happens.
            self.commands.push(Command { run, undo, optional: true, when: start.when });
        }
        for stop in stops {
            if !stop.run.is_ok_and(|run| self.describes_service(&run)) {
                let text = "Runs when uninstalling. In Installwerk, that is the undo of a command that runs while installing";
                self.note_about(&stop.line, text, &stop.shown);
            }
        }
    }

    /// Whether a command only says more about a service that is known. Those are started and ended without commands.
    fn describes_service(&mut self, run: &Run) -> bool {
        let tool = file_name(&run.program).to_lowercase();
        if !["sc", "net", "net1"].contains(&tool.as_str()) {
            return false;
        }
        let [verb, name, rest @ ..] = run.args.as_slice() else { return false };
        let Some(service) = self.services.iter_mut().find(|s| s.name.eq_ignore_ascii_case(name)) else {
            return false;
        };
        if verb.eq_ignore_ascii_case("description") {
            service.description = rest.join(" ");
        }
        true
    }

    /// Finds the program that people start. `offered` are those that they can open on the last page, with their lines, and
    /// `icon` is where the picture in the list of installed programs comes from. All are relative to the folder of the
    /// program.
    pub fn choose_main(&mut self, offered: &[(String, String)], icon: Option<String>) {
        let mut shortcuts: Vec<_> = self.shortcuts.iter().filter(|s| is_program(&s.target)).collect();
        shortcuts.sort_by_key(|s| (!s.args.is_empty(), s.place != Place::Desktop));
        let offers = offered.iter().map(|(program, _)| program);
        let named: Vec<&String> = offers.chain(&icon).filter(|program| is_program(program)).collect();
        // Something that is said twice is right.
        let twice = named.iter().find(|program| shortcuts.iter().any(|s| s.target == ***program));
        let main = twice.copied().or(shortcuts.first().map(|s| &s.target)).or(named.first().copied());
        let main = main.cloned();
        for (program, line) in offered.iter().filter(|(program, _)| Some(program) != main.as_ref()) {
            self.note_about(line, "The last page does not offer to open this", program);
        }
        self.main = main;
    }
}

/// The program at `path` for a command. Those of the project are relative to its folder.
pub fn program(path: &str) -> String {
    let path = path.strip_prefix(APP).unwrap_or(path);
    let is_exe = path.to_ascii_lowercase().ends_with(".exe");
    if is_exe { path[..path.len() - 4].to_owned() } else { path.to_owned() }
}

/// Common software that Installwerk can load by itself, from the file name of its installer in lower case.
fn known_software(file: &str) -> Option<String> {
    if file.contains("webview2") {
        return Some("webview2".into());
    }
    if file.contains("vcredist") || file.contains("vc_redist") {
        // Older ones are different software.
        let old = ["2005", "2008", "2010", "2012", "2013"].iter().any(|year| file.contains(year));
        return (!old).then(|| "vcredist".into());
    }
    let kinds = [
        ("windowsdesktop-runtime-", "dotnet-desktop"),
        ("aspnetcore-runtime-", "aspnetcore"),
        ("dotnet-runtime-", "dotnet"),
    ];
    let (rest, kind) = kinds.iter().find_map(|(start, kind)| Some((file.split_once(start)?.1, kind)))?;
    let major: u32 = rest.split('.').next()?.parse().ok()?;
    Some(format!("{kind}-{major}"))
}

/// `sc create Name binPath= "{app}\service.exe --run" start= auto`
fn service(run: &Run) -> Option<Service> {
    let [verb, name, rest @ ..] = run.args.as_slice() else { return None };
    if !file_name(&run.program).eq_ignore_ascii_case("sc") || !verb.eq_ignore_ascii_case("create") {
        return None;
    }
    // The value is either behind the sign or the next argument.
    let value = |wanted: &str| {
        let is_name = |arg: &String| arg.split('=').next().is_some_and(|n| n.eq_ignore_ascii_case(wanted));
        let at = rest.iter().position(is_name)?;
        let (_, inside) = rest[at].split_once('=')?;
        if inside.is_empty() { rest.get(at + 1).cloned() } else { Some(inside.to_owned()) }
    };
    let mut command = arguments::split(&value("binPath")?).into_iter();
    let program = command.next()?.replace('\\', "/");
    Some(Service {
        name: name.clone(),
        label: value("DisplayName").unwrap_or_default(),
        description: String::new(),
        program: program.strip_prefix(APP)?.to_owned(),
        args: command.collect(),
        // Without a word about it, somebody has to start the service.
        manual: value("start").is_none_or(|start| !start.to_lowercase().contains("auto")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_software_is_recognised() {
        for (file, id) in [
            ("vc_redist.x64.exe", Some("vcredist")),
            ("vcredist_2010_x64.exe", None),
            ("microsoftedgewebview2setup.exe", Some("webview2")),
            ("windowsdesktop-runtime-8.0.11-win-x64.exe", Some("dotnet-desktop-8")),
            ("dotnet-runtime-9.0.0-win-x64.exe", Some("dotnet-9")),
            ("driver.exe", None),
        ] {
            assert_eq!(known_software(file).as_deref(), id, "{file}");
        }
    }

    #[test]
    fn services_are_recognised() {
        let read = |text: &str| service(&Run { program: "sc".into(), args: arguments::split(text) });
        let service =
            read(r#"create Sync binPath= "\"{app}\bin\Sync.exe\" --run" start= delayed-auto"#).unwrap();
        assert_eq!((service.name.as_str(), service.program.as_str()), ("Sync", "bin/Sync.exe"));
        assert_eq!((service.args, service.manual), (vec!["--run".to_owned()], false));
        assert!(read("create Sync binPath={app}\\Sync.exe DisplayName=x").unwrap().manual);
        assert_eq!(read("create Sync binPath= C:\\Sync.exe"), None);
        assert_eq!(read("start Sync"), None);
    }
}
