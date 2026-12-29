//! Everything that runs while installing or uninstalling.

use super::{Reader, is_address, parts::Condition, script::Entry};
use crate::{
    arguments,
    import::{
        paths::{APP, is_program},
        programs::{self, Start},
        sketch::Run,
    },
};

impl Reader<'_> {
    pub(super) fn programs(&mut self) {
        let mut starts = Vec::new();
        for entry in self.entries("run") {
            let Some(condition) = self.condition(&entry) else { continue };
            if !entry.flag("postinstall") {
                starts.push(self.start(&entry, condition));
                continue;
            }
            let target = self.target(entry.get("filename"), &entry.line).ok();
            match target.as_deref().and_then(|target| target.strip_prefix(APP)) {
                Some(own) if is_program(own) => self.offered.push((own.to_owned(), entry.line)),
                _ => {
                    let text = "The last page does not offer to open this";
                    self.sketch.note_about(&entry.line, text, &entry.command());
                }
            }
        }
        let mut stops = Vec::new();
        for entry in self.entries("uninstallrun") {
            if let Some(condition) = self.condition(&entry) {
                stops.push(self.start(&entry, condition));
            }
        }
        let temporary = std::mem::take(&mut self.temporary);
        self.sketch.run(starts, stops, &temporary);
    }

    fn start(&mut self, entry: &Entry, condition: Condition) -> Start {
        let Condition { when, unclear } = condition;
        let shown = format!("\"{}\" {}", entry.get("filename"), entry.get("parameters")).trim().to_owned();
        let waits = !entry.flag("nowait");
        Start { line: entry.line.clone(), shown, run: self.run(entry), waits, when, unclear }
    }

    /// The program of a line. The error is a constant without a counterpart.
    fn run(&mut self, entry: &Entry) -> Result<Run, String> {
        let args = arguments::split(&self.value(entry.get("parameters"), &entry.line)?);
        let file = entry.get("filename");
        let clean = file.replace('\\', "/");
        if clean.eq_ignore_ascii_case("{cmd}") {
            return Ok(Run { program: "cmd".into(), args });
        }
        // Those of the system are found by their name.
        let folders = ["{sys}/", "{sysnative}/", "{syswow64}/", "{win}/"];
        let system = folders.iter().find(|folder| clean.to_ascii_lowercase().starts_with(**folder));
        let name = system.map_or(clean.as_str(), |folder| &clean[folder.len()..]);
        if is_address(name) {
            return Err(name.to_owned());
        }
        let path = if name.contains(['/', '{']) { self.target(file, &entry.line)? } else { name.to_owned() };
        Ok(Run { program: programs::program(&path), args })
    }
}
