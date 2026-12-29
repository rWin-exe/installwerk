//! The wizard with the real engine behind it.

use crate::{
    app::default_folder,
    elevate::{self, Answer, Order},
    engine::{self, Failed, Observer, action::Setting, reason::Reason},
    folders::Folders,
    log::Log,
    messages::{self, describe},
    requirements,
    session::Session,
    sys,
    update::Memory,
};
use anyhow::Error;
use installwerk_core::{
    Manifest,
    container::Package,
    lang::{Language, Msg},
    lock,
    manifest::{Image, Scope},
    placeholder,
    record::{Choices, Record, Stage},
    update::Release,
};
use installwerk_ui::{
    dialogs::{self, Pick},
    egui::Context,
    shell::{self, Options, View},
    update::{self, News, State, Updater},
    wizard::{Browse, Host, Installed, Job, Outcome, Pictures, Purpose, Wizard, Work, window_size},
};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// The window could not be opened. Nothing has happened, so the terminal can take over.
pub struct NoWindow {
    pub error: Error,
    pub session: Box<Session>,
}

/// Shows the wizard and returns how it ended; `None` if the window was closed before anything was done.
pub fn run(session: Session) -> Result<Option<Outcome>, NoWindow> {
    let manifest = Arc::new(session.package.manifest.clone());
    let read = |image: &Option<Image>| {
        let image = image.as_ref()?;
        Some((image.width, image.height, session.package.read(&image.data).ok()?))
    };
    let pictures = Pictures { icon: read(&manifest.design.icon), banner: read(&manifest.design.banner) };
    let purpose = if session.removing {
        Purpose::Remove
    } else {
        Purpose::Install(
            session
                .previous
                .as_ref()
                .map(|r| Installed { version: r.app.version.clone(), choices: r.choices.clone() }),
        )
    };
    let options = Options {
        title: manifest.app.name.clone(),
        size: window_size(&manifest, &purpose),
        min_size: None,
        icon: pictures.icon.clone(),
    };
    let choices = session.choices.clone();
    let result = Rc::new(RefCell::new(None));
    let session = Arc::new(session);
    let (window, shared) = (Rc::clone(&result), Arc::clone(&session));
    let shown = shell::run(options, move |ctx| {
        let at_once = shared.at_once;
        let host = Real::new(shared);
        let mut wizard = Wizard::new(ctx, manifest, pictures, purpose, choices, host);
        if at_once {
            wizard.begin(ctx);
        }
        Box::new(Window { wizard, result: window })
    });
    match shown {
        Ok(()) => Ok(result.take()),
        Err(error) => match Arc::try_unwrap(session) {
            Ok(session) => Err(NoWindow { error, session: Box::new(session) }),
            Err(_) => unreachable!("without a window nobody else uses the session"),
        },
    }
}

/// Shows the window for updates. Returns whether the installer of the new version has taken over.
pub fn run_update(
    package: Package,
    record: Record,
    language: &str,
    log: Log,
    memory: Memory,
    found: Option<Release>,
) -> anyhow::Result<bool> {
    let manifest = Arc::new(package.manifest.clone());
    let icon = manifest.design.icon.as_ref();
    let icon = icon.and_then(|i| Some((i.width, i.height, package.read(&i.data).ok()?)));
    let options =
        Options { title: manifest.app.name.clone(), size: update::SIZE, min_size: None, icon: icon.clone() };
    let state = found.as_ref().map(found_state).unwrap_or_default();
    let shared = Arc::new(Search {
        manifest: Arc::clone(&manifest),
        installed: record.app.version.clone(),
        record,
        log,
        state: Mutex::new(state),
        release: Mutex::new(found),
        memory: Mutex::new(memory),
        cancel: AtomicBool::new(false),
        ctx: Mutex::default(),
    });
    let (host, language) = (Arc::clone(&shared), language.to_owned());
    shell::run(options, move |ctx| {
        let installed = host.installed.clone();
        let pictures = Pictures { icon, banner: None };
        Box::new(Updater::new(ctx, manifest, pictures, &language, &installed, SearchHost(host)))
    })?;
    Ok(shared.state() == State::Started)
}

fn found_state(release: &Release) -> State {
    State::Found(News { version: release.version.clone(), text: release.notes.clone() })
}

/// Everything about the search for updates that the window and the threads behind it share.
struct Search {
    manifest: Arc<Manifest>,
    record: Record,
    installed: String,
    log: Log,
    state: Mutex<State>,
    release: Mutex<Option<Release>>,
    memory: Mutex<Memory>,
    cancel: AtomicBool,
    ctx: Mutex<Option<Context>>,
}

impl Search {
    fn state(&self) -> State {
        lock(&self.state).clone()
    }

    fn change(&self, state: State) {
        *lock(&self.state) = state;
        if let Some(ctx) = &*lock(&self.ctx) {
            ctx.request_repaint();
        }
    }

    fn fail(&self, error: &Error) {
        self.log.write(format!("{error:#}"));
        let language = Language::new(&self.record.choices.language, &self.manifest.texts);
        self.change(State::Failed(describe(error, &self.manifest, &language)));
    }

    fn release(&self) -> Option<Release> {
        lock(&self.release).clone()
    }
}

impl Observer for Search {
    fn progress(&self, done: u64, total: u64) {
        self.change(State::Loading(done as f32 / total.max(1) as f32));
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

struct SearchHost(Arc<Search>);

impl update::Host for SearchHost {
    fn state(&self) -> State {
        self.0.state()
    }

    fn search(&mut self, ctx: &Context) {
        *lock(&self.0.ctx) = Some(ctx.clone());
        self.0.change(State::Searching);
        let shared = Arc::clone(&self.0);
        thread::spawn(move || match crate::update::search(&shared.manifest, &shared.record) {
            Ok(Some(release)) => {
                let state = found_state(&release);
                *lock(&shared.release) = Some(release);
                shared.change(state);
            }
            Ok(None) => shared.change(State::Latest),
            Err(e) => shared.fail(&e),
        });
    }

    fn load(&mut self, ctx: &Context) {
        let Some(release) = self.0.release() else { return };
        *lock(&self.0.ctx) = Some(ctx.clone());
        self.0.change(State::Loading(0.0));
        let shared = Arc::clone(&self.0);
        thread::spawn(move || {
            let loaded = crate::update::load(&shared.manifest, &release, &*shared, &shared.log);
            match loaded.and_then(crate::update::Loaded::start) {
                Ok(()) => shared.change(State::Started),
                Err(e) => shared.fail(&e),
            }
        });
    }

    fn cancel(&mut self) {
        self.0.cancel.store(true, Ordering::Relaxed);
    }

    fn skip(&mut self) {
        if let Some(release) = self.0.release() {
            lock(&self.0.memory).skip(&release.version);
        }
    }
}

/// Passes the outcome on when the window closes.
struct Window {
    wizard: Wizard<Real>,
    result: Rc<RefCell<Option<Outcome>>>,
}

impl View for Window {
    fn ui(&mut self, ui: &mut installwerk_ui::egui::Ui) {
        self.wizard.ui(ui);
        *self.result.borrow_mut() = self.wizard.outcome().cloned();
    }

    fn close_requested(&mut self) -> bool {
        self.wizard.close_requested()
    }

    fn finished(&self) -> bool {
        self.wizard.finished()
    }

    fn title(&mut self) -> Option<String> {
        self.wizard.title()
    }
}

struct Real {
    session: Arc<Session>,
    shared: Arc<Shared>,
    choices: Choices,
    problems: RefCell<Answers<(PathBuf, bool), Option<Reason>>>,
    space: RefCell<Answers<PathBuf, Option<u64>>>,
    picked: Arc<Mutex<Option<PathBuf>>>,
    closing: Arc<AtomicBool>,
}

/// Answers about folders. The disk is not asked for every frame, but people may make room or create a folder meanwhile.
struct Answers<K, V> {
    known: BTreeMap<K, V>,
    since: Instant,
}

impl<K: Ord, V: Clone> Answers<K, V> {
    fn new() -> Self {
        Answers { known: BTreeMap::new(), since: Instant::now() }
    }

    fn get(&mut self, question: K, ask: impl FnOnce() -> V) -> V {
        if self.since.elapsed() > Duration::from_secs(2) {
            *self = Answers::new();
        }
        self.known.entry(question).or_insert_with(ask).clone()
    }
}

/// Progress and result of the thread that does the work.
struct Shared {
    work: Mutex<Work>,
    cancel: AtomicBool,
    ctx: Mutex<Option<Context>>,
    drawn: Mutex<Instant>,
}

impl Shared {
    fn change(&self, urgent: bool, change: impl FnOnce(&mut Work)) {
        change(&mut lock(&self.work));
        let mut drawn = lock(&self.drawn);
        if urgent || drawn.elapsed() > Duration::from_millis(30) {
            *drawn = Instant::now();
            if let Some(ctx) = &*lock(&self.ctx) {
                ctx.request_repaint();
            }
        }
    }
}

impl Observer for Shared {
    fn stage(&self, stage: Stage) {
        self.change(true, |w| (w.stage, w.fraction) = (stage, 0.0));
    }

    fn about(&self, name: &str) {
        self.change(true, |w| name.clone_into(&mut w.about));
    }

    fn progress(&self, done: u64, total: u64) {
        // Without a total, a download has only begun; everything else has nothing left to do.
        let unknown = |stage| if stage == Stage::Download { 0.0 } else { 1.0 };
        self.change(false, |w| {
            w.fraction = if total == 0 { unknown(w.stage) } else { done as f32 / total as f32 };
        });
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

impl Real {
    fn new(session: Arc<Session>) -> Self {
        Real {
            choices: session.choices.clone(),
            session,
            shared: Arc::new(Shared {
                work: Mutex::default(),
                cancel: AtomicBool::new(false),
                ctx: Mutex::default(),
                drawn: Mutex::new(Instant::now()),
            }),
            problems: RefCell::new(Answers::new()),
            space: RefCell::new(Answers::new()),
            picked: Arc::default(),
            closing: Arc::default(),
        }
    }
}

impl Host for Real {
    fn default_folder(&self, scope: Scope) -> PathBuf {
        default_folder(&self.session.package.manifest, scope).unwrap_or_default()
    }

    fn free_space(&self, folder: &Path) -> Option<u64> {
        let ask = || folder.ancestors().find(|p| p.is_dir()).and_then(sys::free_space);
        self.space.borrow_mut().get(folder.to_owned(), ask)
    }

    fn lacks(&self, language: &Language) -> Vec<(String, bool)> {
        messages::lacks(&self.session.package.manifest, language)
    }

    fn missing_software(&self, choices: &Choices) -> Vec<String> {
        if self.session.removing {
            return Vec::new();
        }
        let setting = Setting::new(&self.session.package.manifest, choices, PathBuf::new());
        requirements::missing(&setting).iter().map(|s| s.name.clone()).collect()
    }

    fn problem_with(&self, folder: &Path, scope: Scope, language: &Language) -> Option<String> {
        let question = (folder.to_owned(), scope == Scope::Machine);
        let reason = self.problems.borrow_mut().get(question, || check_folder(folder, scope));
        reason.map(|r| messages::message(&r, &self.session.package.manifest, language))
    }

    fn can_browse(&self) -> bool {
        dialogs::available()
    }

    fn browse(&mut self, what: Browse, current: &Path, ctx: &Context) {
        let start = current.ancestors().find(|p| p.is_dir()).unwrap_or(Path::new("")).to_owned();
        let suggested = &self.session.package.manifest.install.user_folder;
        // Without a name of its own, there is nothing to complete.
        let name = suggested.rsplit('/').next().and_then(|name| placeholder::expand(name, |_| None).ok());
        let (picked, ctx) = (Arc::clone(&self.picked), ctx.clone());
        let kind = if what == Browse::File { Pick::File(&[]) } else { Pick::Folder };
        dialogs::pick(kind, start, move |path| {
            // People choose the place for the program, not a folder that only belongs to it.
            let path = match &name {
                Some(name) if what == Browse::Installation && !path.ends_with(name) => path.join(name),
                _ => path,
            };
            *lock(&picked) = Some(path);
            ctx.request_repaint();
        });
    }

    fn browsed(&mut self) -> Option<PathBuf> {
        lock(&self.picked).take()
    }

    fn start(&mut self, job: Job, ctx: &Context) {
        *lock(&self.shared.ctx) = Some(ctx.clone());
        // This may be another attempt.
        *lock(&self.shared.work) = Work::default();
        self.shared.cancel.store(false, Ordering::Relaxed);
        if let Job::Install(choices) = &job {
            self.choices = choices.clone();
            if let Err(e) = self.session.save_answers(choices) {
                self.session.log.write(format!("{e:#}"));
            }
        }
        let (session, shared) = (Arc::clone(&self.session), Arc::clone(&self.shared));
        let language = Language::new(&self.choices.language, &session.package.manifest.texts);
        thread::spawn(move || {
            let result = work(&session, &shared, job, &language);
            shared.change(true, |w| w.result = Some(result));
        });
    }

    fn cancel(&mut self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
    }

    fn work(&self) -> Work {
        lock(&self.shared.work).clone()
    }

    fn has_settings(&self) -> bool {
        self.session.previous.as_ref().is_some_and(Record::has_settings)
    }

    fn open_programs(&mut self) -> Vec<String> {
        let Some(record) = &self.session.previous else { return Vec::new() };
        let mut names: Vec<String> = engine::open_programs(record)
            .iter()
            .filter_map(|(_, path)| Some(path.file_stem()?.to_string_lossy().into_owned()))
            .collect();
        names.sort();
        names.dedup();
        names
    }

    fn close_programs(&mut self, ctx: &Context, force: bool) {
        let (session, closing, ctx) = (Arc::clone(&self.session), Arc::clone(&self.closing), ctx.clone());
        closing.store(true, Ordering::Relaxed);
        thread::spawn(move || {
            if let Some(record) = &session.previous {
                engine::close_programs(record, force, &session.log);
            }
            closing.store(false, Ordering::Relaxed);
            ctx.request_repaint();
        });
    }

    fn is_closing(&self) -> bool {
        self.closing.load(Ordering::Relaxed)
    }

    fn launch(&mut self) {
        let folders = Folders::new(self.choices.scope, self.choices.folder.clone());
        let main = self.session.package.manifest.app.main.as_deref();
        if let Some(program) = main.and_then(|m| folders.resolve(m).ok())
            && let Err(e) = sys::launch(&program, &self.choices.folder)
        {
            self.session.log.write(format!("cannot start {}: {e}", program.display()));
        }
    }

    fn show_log(&mut self) {
        let _ = sys::open(&self.session.log.path().to_string_lossy());
    }

    fn open_website(&mut self, address: &str) {
        // Only real web addresses; the builder checks this as well.
        if address.starts_with("https://") || address.starts_with("http://") {
            let _ = sys::open(address);
        }
    }
}

fn work(session: &Session, shared: &Shared, job: Job, language: &Language) -> Outcome {
    let manifest = &session.package.manifest;
    let failed = |error: &Error, undone| {
        session.log.write(format!("failed: {error:#}"));
        Outcome::Failed { message: describe(error, manifest, language), undone }
    };
    let machine = |scope| scope == Scope::Machine && !sys::is_admin();
    let order = match &job {
        Job::Install(choices) if machine(choices.scope) => Some(Order::Install(choices.clone())),
        Job::Remove { delete_settings }
            if session.previous.as_ref().is_some_and(|r| machine(r.choices.scope)) =>
        {
            Some(Order::Remove { delete_settings: *delete_settings, language: language.code.clone() })
        }
        _ => None,
    };
    if let Some(order) = order {
        return match as_admin(session, shared, &order, language) {
            Ok(outcome) => outcome,
            Err(e) => failed(&e, true),
        };
    }
    match job {
        Job::Install(choices) => match session.installer(shared).install(&choices) {
            Ok(done) => Outcome::Done { restart: done.restart },
            Err(Failed { error, .. }) if error.downcast_ref() == Some(&Reason::Cancelled) => {
                Outcome::Cancelled
            }
            Err(Failed { error, problems }) => failed(&error, problems.is_empty()),
        },
        Job::Remove { delete_settings } => {
            let Some(record) = &session.previous else { return Outcome::Done { restart: false } };
            let state = Folders::new(record.choices.scope, PathBuf::new()).state(&record.app.id);
            match engine::uninstall(&state, delete_settings, shared, &session.log) {
                Ok(left) if left.is_empty() => Outcome::Done { restart: false },
                Ok(left) => Outcome::Left(left.iter().map(|p| p.display().to_string()).collect()),
                Err(e) => failed(&e, true),
            }
        }
    }
}

/// Lets the engine work in a process with administrator rights.
fn as_admin(
    session: &Session,
    shared: &Shared,
    order: &Order,
    language: &Language,
) -> anyhow::Result<Outcome> {
    let prompt = language.fill(Msg::AdminPrompt, &[("name", &session.package.manifest.app.name)]);
    let mut observe = |answer| match answer {
        Answer::Stage(stage) => shared.stage(stage),
        Answer::About(name) => shared.about(&name),
        Answer::Progress { done, total } => shared.progress(done, total),
        Answer::Log(line) => session.log.write(line),
        _ => {}
    };
    Ok(match elevate::run(&session.exe, order, &prompt, &|| shared.cancelled(), &mut observe)? {
        Answer::Done { restart } => Outcome::Done { restart },
        Answer::Left(paths) => Outcome::Left(paths.iter().map(|p| p.display().to_string()).collect()),
        Answer::Failed { message, undone } => Outcome::Failed { message, undone },
        _ => Outcome::Cancelled,
    })
}

/// Looks for reasons why a folder cannot be used, before anything is started.
fn check_folder(folder: &Path, scope: Scope) -> Option<Reason> {
    if !folder.is_absolute() || folder.parent().is_none() || folder.is_file() {
        return Some(Reason::Folder(folder.to_owned()));
    }
    let existing = folder.ancestors().find(|p| p.exists())?;
    if !existing.is_dir() {
        return Some(Reason::Folder(folder.to_owned()));
    }
    // Shared installations are written with administrator rights, whatever this process may do.
    (scope == Scope::User && !sys::is_writable(existing)).then(|| Reason::Access(existing.to_owned()))
}
