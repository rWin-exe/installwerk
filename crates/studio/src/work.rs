//! Everything that takes time happens on threads of its own, so that the window never stalls.

use anyhow::Context as _;
use egui::Context;
use installwerk_builder::{
    Diagnostic, Loaded,
    build::{self, Built, Runtimes},
    compile,
    diagnostic::{Phrase, causes},
    files,
    project::Format,
    publish,
};
use installwerk_core::{Manifest, Platform, container::Level};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

/// Width, height and RGBA pixels.
pub type Picture = (u32, u32, Vec<u8>);

/// What a check has found out about a project.
#[derive(Clone, Default)]
pub struct Report {
    pub revision: u64,
    pub messages: Vec<Diagnostic>,
    /// For the preview; available even if the project has mistakes.
    pub manifest: Option<Arc<Manifest>>,
    pub icon: Option<Picture>,
    pub banner: Option<Picture>,
    /// Number of files and bytes that each `[[files]]` section contributes.
    pub sections: Vec<Option<(usize, u64)>>,
    /// Programs among the files, as suggestions.
    pub programs: Vec<String>,
}

struct Request {
    revision: u64,
    file: PathBuf,
    text: String,
    target: Platform,
}

pub struct Checker {
    requests: Sender<Request>,
    reports: Receiver<Report>,
}

impl Checker {
    pub fn new(ctx: &Context) -> Self {
        let (requests, incoming) = channel::<Request>();
        let (outgoing, reports) = channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            while let Ok(mut request) = incoming.recv() {
                // Only the latest state is of interest.
                while let Ok(newer) = incoming.try_recv() {
                    request = newer;
                }
                let revision = request.revision;
                // A mistake in the program must not stop all further checks.
                let report = catch_unwind(AssertUnwindSafe(|| check(request))).unwrap_or_else(|panic| {
                    let text = panic.downcast_ref::<String>().cloned();
                    let text = text.or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()));
                    let message = Phrase { text: "{}", values: vec![text.unwrap_or_else(|| "panic".into())] };
                    let message = Diagnostic::error("", message);
                    Report { revision, messages: vec![message], ..Default::default() }
                });
                if outgoing.send(report).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Checker { requests, reports }
    }

    pub fn request(&self, revision: u64, file: PathBuf, text: String, target: Platform) {
        let _ = self.requests.send(Request { revision, file, text, target });
    }

    pub fn latest(&self) -> Option<Report> {
        self.reports.try_iter().last()
    }

    /// Waits for the answer; only for tests.
    pub fn wait(&self) -> Option<Report> {
        self.reports.recv_timeout(std::time::Duration::from_secs(20)).ok()
    }
}

fn check(request: Request) -> Report {
    let loaded = match Loaded::from_text(&request.file, request.text) {
        Ok(loaded) => loaded,
        Err(problem) => {
            let messages = vec![*problem.diagnostic];
            return Report { revision: request.revision, messages, ..Default::default() };
        }
    };
    let messages = compile::check(&loaded);
    let (draft, _) = compile::draft(&loaded, request.target);
    let sections = loaded.project.files.iter().map(|section| {
        let found = files::collect(&loaded, section, "", request.target, &loaded.project.app.version).ok()?;
        let size = |f: &files::Found| match &f.kind {
            files::Kind::File { source, .. } => source.metadata().map_or(0, |m| m.len()),
            _ => 0,
        };
        Some((found.len(), found.iter().map(size).sum()))
    });
    let picture = |image: Option<image::RgbaImage>, edge: u32| {
        let image = image?;
        let image = if image.width() > edge {
            let height = image.height() * edge / image.width();
            image::imageops::resize(&image, edge, height.max(1), image::imageops::FilterType::Triangle)
        } else {
            image
        };
        Some((image.width(), image.height(), image.into_raw()))
    };
    let mut manifest = draft.manifest;
    // The sizes make the preview of the component page realistic.
    for group in &draft.groups {
        for (position, source) in group {
            let size = match &source.content {
                installwerk_core::container::Content::File(path) => path.metadata().map_or(0, |m| m.len()),
                installwerk_core::container::Content::Bytes(bytes) => bytes.len() as u64,
            };
            let data = installwerk_core::manifest::Data { size, ..Default::default() };
            manifest.entries[*position].data = Some(data);
        }
    }
    Report {
        revision: request.revision,
        messages,
        sections: sections.collect(),
        programs: compile::programs(&manifest),
        icon: picture(draft.icon, 256),
        banner: picture(draft.banner, 480),
        manifest: Some(Arc::new(manifest)),
    }
}

/// One installer that is being built.
#[derive(Clone)]
pub struct Job {
    pub target: Platform,
    pub format: Format,
    pub fraction: f32,
    /// Only the window knows the language, so failures get translated there.
    pub result: Option<Result<Built, Vec<Phrase>>>,
}

/// State of the last build, shared with the thread that does it.
#[derive(Clone)]
pub struct Build {
    jobs: Arc<Mutex<Vec<Job>>>,
    /// Names of the package managers that got a description.
    described: Arc<Mutex<Result<Vec<&'static str>, Vec<Phrase>>>>,
}

impl Default for Build {
    fn default() -> Self {
        Build { jobs: Arc::default(), described: Arc::new(Mutex::new(Ok(Vec::new()))) }
    }
}

impl Build {
    pub fn jobs(&self) -> Vec<Job> {
        self.jobs.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Shows jobs without doing them, for pictures.
    pub fn pretend(&self, jobs: Vec<Job>) {
        *self.jobs.lock().unwrap_or_else(|e| e.into_inner()) = jobs;
    }

    pub fn described(&self) -> Result<Vec<&'static str>, Vec<Phrase>> {
        self.described.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn is_running(&self) -> bool {
        self.jobs().iter().any(|j| j.result.is_none())
    }

    /// Builds everything that the project wants. With `start` the installer is opened afterwards.
    pub fn run(&self, loaded: Loaded, start: bool, ctx: &Context) {
        let wanted = build::jobs(&loaded);
        let count = wanted.len();
        let new = wanted.iter().map(|(t, f)| Job { target: *t, format: *f, fraction: 0.0, result: None });
        *self.jobs.lock().unwrap_or_else(|e| e.into_inner()) = new.collect();
        *self.described.lock().unwrap_or_else(|e| e.into_inner()) = Ok(Vec::new());
        let (jobs, described, ctx) = (Arc::clone(&self.jobs), Arc::clone(&self.described), ctx.clone());
        thread::spawn(move || {
            let mut finished = Vec::new();
            for (i, (target, format)) in wanted.into_iter().enumerate() {
                let change = |change: &dyn Fn(&mut Job)| {
                    if let Some(job) = jobs.lock().unwrap_or_else(|e| e.into_inner()).get_mut(i) {
                        change(job);
                    }
                    ctx.request_repaint();
                };
                let level = start.then_some(Level::Fast);
                let result =
                    build::build(&loaded, target, format, level, &Runtimes::find(), &mut |done, total| {
                        let fraction = if total == 0 { 1.0 } else { done as f32 / total as f32 };
                        change(&|job| job.fraction = fraction);
                    })
                    .and_then(|built| {
                        if start {
                            launch(&built.path).with_context(|| built.path.display().to_string())?;
                        }
                        Ok(built)
                    })
                    .map_err(|e| causes(&e));
                finished.extend(result.as_ref().ok().cloned());
                // The descriptions belong to the last file, so nobody opens the folder too early.
                if !start && finished.len() == count {
                    let managers = loaded.project.publish.managers.iter().map(|m| m.label()).collect();
                    let result = publish::finish(&loaded, &finished).map(|_| managers);
                    *described.lock().unwrap_or_else(|e| e.into_inner()) = result.map_err(|e| causes(&e));
                }
                change(&|job| job.result = Some(result.clone()));
            }
        });
    }
}

/// Starts an installer like a double click would.
fn launch(path: &Path) -> std::io::Result<()> {
    use std::process::{Command, Stdio};
    let mut command = if cfg!(target_os = "macos") {
        // The installer is an application inside of an archive.
        let folder = path.with_extension("");
        let _ = std::fs::remove_dir_all(&folder);
        let _ = Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(path).arg(&folder).status();
        let inside = std::fs::read_dir(&folder).into_iter().flatten().flatten().map(|e| e.path());
        let app = inside.into_iter().find(|p| p.extension().is_some_and(|e| e == "app"));
        let mut command = Command::new("/usr/bin/open");
        command.arg(app.unwrap_or_else(|| path.to_owned()));
        command
    } else {
        Command::new(path)
    };
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // While another program is just being started, Linux takes a new file for one that is still in use.
    let mut attempts = 0;
    loop {
        match command.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempts < 50 => {
                attempts += 1;
                thread::sleep(std::time::Duration::from_millis(20));
            }
            result => return result.map(drop),
        }
    }
}

/// A folder of this person for files that can be made again. The usual one for temporary files belongs to everybody on
/// Linux and FreeBSD, and nobody else may exchange the installers that are started from here.
pub fn workshop() -> PathBuf {
    let folder = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let own = || folder("XDG_CACHE_HOME").or_else(|| Some(folder("HOME")?.join(".cache")));
    let is_shared = cfg!(all(unix, not(target_os = "macos")));
    is_shared.then(own).flatten().unwrap_or_else(std::env::temp_dir).join("installwerk")
}

/// Shows a folder in the file manager.
pub fn show_folder(path: &Path) {
    use std::process::{Command, Stdio};
    let program = match std::env::consts::OS {
        "windows" => "explorer",
        "macos" => "/usr/bin/open",
        _ => "xdg-open",
    };
    let _ = Command::new(program).arg(path).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}
