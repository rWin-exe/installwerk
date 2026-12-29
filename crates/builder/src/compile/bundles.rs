//! Application bundles of macOS. File types and links are described inside of them.

use super::Compiler;
use crate::{
    diagnostic::{Diagnostic, say},
    project::PerSystem,
};
use installwerk_core::{
    Manifest,
    container::{Content, Source},
    manifest::{self, When},
};
use std::collections::BTreeMap;

impl Compiler<'_> {
    /// Writes file types and link schemes into the Info.plist of the application bundle on macOS.
    pub(super) fn macos_metadata(&mut self, m: &Manifest, groups: &mut [Vec<(usize, Source)>]) {
        if m.file_types.is_empty() && m.url_schemes.is_empty() {
            return;
        }
        let mut bundles: BTreeMap<String, (Vec<manifest::FileType>, Vec<manifest::UrlScheme>)> =
            BTreeMap::new();
        for file_type in &m.file_types {
            if let Some(bundle) = application_bundle(&file_type.target) {
                bundles.entry(bundle).or_default().0.push(file_type.clone());
            }
        }
        for scheme in &m.url_schemes {
            if let Some(bundle) = application_bundle(&scheme.target) {
                bundles.entry(bundle).or_default().1.push(scheme.clone());
            }
        }
        for (bundle, (types, schemes)) in bundles {
            let field = if types.is_empty() { "links" } else { "file_types" };
            let bundle = bundle.to_ascii_lowercase();
            let signature = format!("{bundle}/contents/_codesignature");
            let signed = m.entries.iter().any(|e| e.path.to_ascii_lowercase().starts_with(&signature));
            let wanted = format!("{bundle}/contents/info.plist");
            let mut problem = Some(
                Diagnostic::warning(field, say!("the application bundle has no Contents/Info.plist"))
                    .help(say!("build the application as a complete .app bundle")),
            );
            let sources = groups.iter_mut().flatten().map(|(_, source)| source);
            for source in sources.filter(|s| s.name.to_ascii_lowercase() == wanted) {
                let original = match &source.content {
                    Content::File(path) => std::fs::read(path).map_err(anyhow::Error::from),
                    Content::Bytes(bytes) => Ok(bytes.clone()),
                };
                let added = original.and_then(|o| crate::macos::add_metadata(&o, &m.app, &types, &schemes));
                problem = match added {
                    // The author has already taken care of everything.
                    Ok(None) => None,
                    Ok(Some(_)) if signed => Some(
                        Diagnostic::warning(
                            field,
                            say!("the application bundle is signed, so its Info.plist was not changed"),
                        )
                        .help(say!("add the file types and links to the application before signing it")),
                    ),
                    Ok(Some(changed)) => {
                        source.content = Content::Bytes(changed);
                        None
                    }
                    Err(e) => Some(
                        Diagnostic::warning(
                            field,
                            say!("the Info.plist of the application cannot be changed"),
                        )
                        .help(say!("{}", format!("{e:#}"))),
                    ),
                };
            }
            self.messages.extend(problem);
        }
    }

    /// On macOS, only applications can open files and links. Many projects have none, but are right for all other
    /// systems, so that is no mistake.
    pub(super) fn bundle(
        &mut self,
        m: &Manifest,
        own: &Option<PerSystem>,
        main: &Option<String>,
        when: &When,
        field: &str,
    ) -> Option<String> {
        let count = self.messages.len();
        let program = own.as_ref().map_or_else(|| main.clone(), |own| self.program(m, own, field));
        self.messages.truncate(count);
        let Some((program, bundle)) = program.and_then(|p| application_bundle(&p).map(|bundle| (p, bundle)))
        else {
            self.messages.push(
                Diagnostic::hint(field, say!("on macOS this needs an application bundle"))
                    .help(say!("set the main program or open_with to the .app bundle"))
                    .notation(say!("add only = [\"windows\", \"linux\"] if they are not meant for macOS")),
            );
            return None;
        };
        // Everybody gets the same application, unless all of it depends on the same choice.
        let info = format!("{bundle}/Contents/Info.plist");
        let application = m.entries.iter().find(|e| e.path.eq_ignore_ascii_case(&info)).map(|e| &e.when);
        let required = |id: &String| self.loaded.project.components.iter().any(|c| c.required && c.id == *id);
        let by_choice = application.is_some_and(|its| {
            let component = when.component.as_ref().filter(|id| !required(id));
            component.is_some() && component != its.component.as_ref()
                || when.option.is_some() && when.option != its.option
        });
        if by_choice {
            self.messages.push(
                Diagnostic::hint(field, say!("on macOS this cannot depend on a choice"))
                    .help(say!("the application is the same for everybody, and so is what it opens"))
                    .notation(say!("leave out component and option, or add only = [\"windows\", \"linux\"]")),
            );
            return None;
        }
        Some(program)
    }
}

/// The `.app` folder that an entry belongs to, if it is inside an application bundle.
pub(super) fn application_bundle(target: &str) -> Option<String> {
    let lower = target.to_ascii_lowercase();
    if lower.ends_with(".app") {
        return Some(target.to_owned());
    }
    let end = lower.find(".app/")? + 4;
    Some(target[..end].to_owned())
}
