//! Everything that runs while installing or uninstalling.

use super::{Reader, contents::file_name, is_address, script::Entry};
use crate::{
    arguments,
    import::{
        known_software,
        sketch::{APP, Command, Run, Service, is_program},
    },
};

impl Reader<'_> {
    pub(super) fn programs(&mut self) {
        let undo = self.entries("uninstallrun");
        let mut undo: Vec<(Entry, Option<Run>)> =
            undo.into_iter().map(|entry| (entry.clone(), self.run(&entry).ok())).collect();
        let mut others = Vec::new();
        for entry in self.entries("run") {
            match self.service(&entry) {
                Some(service) if self.condition(&entry).is_some() => self.sketch.services.push(service),
                Some(_) => {}
                None => others.push(entry),
            }
        }
        for entry in others {
            let Some(condition) = self.condition(&entry) else { continue };
            let line = &entry.line;
            let shown = entry.command();
            if entry.flag("postinstall") {
                let target = self.target(entry.get("filename"), line).ok();
                match target.as_deref().and_then(|target| target.strip_prefix(APP)) {
                    Some(own) if is_program(own) => self.offered.push((own.to_owned(), line.clone())),
                    _ => self.sketch.note_about(line, "The last page does not offer to open this", &shown),
                }
                continue;
            }
            let name = file_name(&entry.get("filename").replace('\\', "/")).to_lowercase();
            if let Some(software) = known_software(&name) {
                if !self.sketch.software.contains(&software) {
                    self.sketch.software.push(software.clone());
                }
                let text = "This software is loaded from its publisher if it is missing, and is no longer a part of your installer";
                self.sketch.note_about(line, text, &software);
                continue;
            }
            if self.temporary.iter().any(|(file, _)| *file == name) {
                let text = "Another installer runs. Describe it in [[software]] with from and found, so that it only runs if \
                            something is missing";
                self.sketch.note_about(line, text, &shown);
                continue;
            }
            let run = match self.run(&entry) {
                Ok(run) => run,
                Err(what) => {
                    let text = format!("Not taken over, because Installwerk has no counterpart of {what}");
                    self.sketch.note_about(line, text, &shown);
                    continue;
                }
            };
            if self.describes_service(&run) {
                continue;
            }
            if let Some(unclear) = &condition.unclear {
                let text = format!("Left out, because Installwerk cannot check whether {unclear}");
                self.sketch.note_about(line, text, &shown);
                continue;
            }
            if entry.flag("nowait") {
                let text = "Left out, because Installwerk waits until a command has finished";
                self.sketch.note_about(line, text, &shown);
                continue;
            }
            let own =
                undo.iter().position(|(_, undo)| undo.as_ref().is_some_and(|u| u.program == run.program));
            let undo = own.and_then(|i| undo.remove(i).1);
            // Inno Setup goes on whatever happens.
            self.sketch.commands.push(Command { run, undo, optional: true, when: condition.when });
        }
        for (entry, run) in undo {
            if !run.is_some_and(|run| self.describes_service(&run)) {
                let text = "Runs when uninstalling. In Installwerk, that is the undo of a command that runs while installing";
                self.sketch.note_about(&entry.line, text, &entry.command());
            }
        }
    }

    /// The program of a line. The error is a constant without a counterpart.
    fn run(&mut self, entry: &Entry) -> Result<Run, String> {
        let args = arguments::split(&self.value(entry.get("parameters"), &entry.line)?);
        Ok(Run { program: self.program(entry.get("filename"), &entry.line)?, args })
    }

    /// Programs of the project are relative to its folder. Those of the system are found by their name.
    fn program(&mut self, file: &str, line: &str) -> Result<String, String> {
        let clean = file.replace('\\', "/");
        if clean.eq_ignore_ascii_case("{cmd}") {
            return Ok("cmd".into());
        }
        let folders = ["{sys}/", "{sysnative}/", "{syswow64}/", "{win}/"];
        let system = folders.iter().find(|folder| clean.to_lowercase().starts_with(**folder));
        let name = system.map_or(clean.as_str(), |folder| &clean[folder.len()..]);
        if is_address(name) {
            return Err(name.to_owned());
        }
        let path = if name.contains(['/', '{']) { self.target(file, line)? } else { name.to_owned() };
        let path = path.strip_prefix(APP).unwrap_or(&path);
        let is_exe = path.to_lowercase().ends_with(".exe");
        Ok(if is_exe { path[..path.len() - 4].to_owned() } else { path.to_owned() })
    }

    /// `sc.exe create Name binPath= "{app}\service.exe" start= auto`.
    fn service(&mut self, entry: &Entry) -> Option<Service> {
        if !self.program(entry.get("filename"), &entry.line).ok()?.eq_ignore_ascii_case("sc") {
            return None;
        }
        let text = self.value(entry.get("parameters"), &entry.line).ok()?;
        crate::import::service(&arguments::split(&text))
    }

    /// Whether a command only says more about a service that is known. Those are started and ended without commands.
    fn describes_service(&mut self, run: &Run) -> bool {
        let tool = file_name(&run.program).to_lowercase();
        if !["sc", "net", "net1"].contains(&tool.as_str()) {
            return false;
        }
        let [verb, name, rest @ ..] = run.args.as_slice() else { return false };
        let Some(service) = self.sketch.services.iter_mut().find(|s| s.name.eq_ignore_ascii_case(name))
        else {
            return false;
        };
        if verb.eq_ignore_ascii_case("description") {
            service.description = rest.join(" ");
        }
        true
    }
}
