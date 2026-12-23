//! Installing for everyone needs administrator rights. Only the engine gets them, in a process of its own; the
//! window keeps running with the rights of the user. That way the program started at the end does not run with
//! administrator rights either.
//!
//! Both processes exchange one JSON object per line. The engine opens its own package and writes no file at a
//! place that the other side has named, except for the installation itself.

use crate::{
    app::code,
    engine::{self, Failed, Installer, Observer, reason::Reason},
    folders::Folders,
    gui::describe,
    log::Log,
    sys,
};
use anyhow::{Context, Result, bail};
use installwerk_core::{
    container::Package,
    lang::Language,
    record::{Choices, Record, Stage},
};
use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

pub type Reader = Box<dyn Read + Send>;
pub type Writer = Box<dyn Write + Send>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    Install(Choices),
    Remove { delete_settings: bool, language: String },
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Stage(Stage),
    About(String),
    Progress {
        done: u64,
        total: u64,
    },
    Log(String),
    Done {
        restart: bool,
    },
    Left(Vec<PathBuf>),
    Cancelled,
    /// With an explanation in the language of the user.
    Failed {
        message: String,
        undone: bool,
    },
}

fn send(out: &Mutex<Writer>, message: &impl Serialize) -> Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    let mut out = out.lock().unwrap_or_else(|e| e.into_inner());
    out.write_all(&line)?;
    Ok(out.flush()?)
}

/// The side of the window: starts the engine with administrator rights and follows its work. Returns the
/// final answer.
pub fn run(
    exe: &Path,
    order: &Order,
    prompt: &str,
    cancelled: &dyn Fn() -> bool,
    observe: &mut dyn FnMut(Answer),
) -> Result<Answer> {
    let listener = sys::Listener::new().context("cannot prepare the connection")?;
    let mut process = sys::run_as_admin(exe, &listener.address(), prompt)?;
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || sender.send(listener.accept()));
    let connection = loop {
        match receiver.recv_timeout(Duration::from_millis(100)) {
            Ok(connection) => break connection.context("no connection to the engine")?,
            // Somebody has declined, or the rights were not given.
            Err(_) if process.has_ended() => bail!(Reason::NeedsAdmin),
            Err(_) => {}
        }
    };
    follow(connection, order, cancelled, observe)
}

/// Sends the order and passes on everything that comes back.
fn follow(
    (reader, writer): (Reader, Writer),
    order: &Order,
    cancelled: &dyn Fn() -> bool,
    observe: &mut dyn FnMut(Answer),
) -> Result<Answer> {
    let writer = Mutex::new(writer);
    send(&writer, order)?;
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(reader).lines().map_while(Result::ok) {
            if sender.send(serde_json::from_str::<Answer>(&line)).is_err() {
                return;
            }
        }
    });
    let mut told = false;
    loop {
        if cancelled() && !told {
            told = true;
            send(&writer, &Order::Cancel)?;
        }
        match receiver.recv_timeout(Duration::from_millis(50)) {
            Ok(Ok(
                answer @ (Answer::Stage(_) | Answer::About(_) | Answer::Progress { .. } | Answer::Log(_)),
            )) => observe(answer),
            Ok(result) => return result.context("the engine gave an answer that nobody understands"),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => bail!("the engine stopped unexpectedly"),
        }
    }
}

/// The side of the engine; called when the program is started with `--engine`.
pub fn serve(address: &str, package: Option<Package>, exe: &Path) -> u8 {
    let result = sys::connect(address).context("no connection to the window").and_then(|connection| {
        let package = package.ok_or(installwerk_core::container::Damaged)?;
        work(connection, &package, exe)
    });
    match result {
        Ok(()) => code::OK,
        Err(_) => code::FAILED,
    }
}

/// Passes progress on, but not more often than anybody could see.
struct Remote {
    out: Arc<Mutex<Writer>>,
    cancel: Arc<AtomicBool>,
    last: Mutex<Instant>,
}

impl Observer for Remote {
    fn stage(&self, stage: Stage) {
        let _ = send(&self.out, &Answer::Stage(stage));
    }

    fn about(&self, name: &str) {
        let _ = send(&self.out, &Answer::About(name.to_owned()));
    }

    fn progress(&self, done: u64, total: u64) {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if last.elapsed() > Duration::from_millis(30) || done == total {
            *last = Instant::now();
            let _ = send(&self.out, &Answer::Progress { done, total });
        }
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

fn work((reader, writer): (Reader, Writer), package: &Package, exe: &Path) -> Result<()> {
    let out = Arc::new(Mutex::new(writer));
    let mut lines = BufReader::new(reader).lines();
    let order: Order = serde_json::from_str(&lines.next().context("there is no order")??)?;
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    thread::spawn(move || {
        // A closed connection means that the window is gone; then nobody wants the installation any more.
        let _ = lines.next();
        flag.store(true, Ordering::Relaxed);
    });
    let copy = Arc::clone(&out);
    let log = Log::remote(move |line| {
        let _ = send(&copy, &Answer::Log(line.to_owned()));
    });
    let observer = Remote { out: Arc::clone(&out), cancel, last: Mutex::new(Instant::now()) };
    let manifest = &package.manifest;
    let answer = match order {
        Order::Install(choices) => {
            let language = Language::new(&choices.language, &manifest.texts);
            let installer = Installer { package, runtime: exe, observer: &observer, log: &log };
            match installer.install(&choices) {
                Ok(done) => Answer::Done { restart: done.restart },
                Err(Failed { error, .. }) if error.downcast_ref() == Some(&Reason::Cancelled) => {
                    Answer::Cancelled
                }
                Err(Failed { error, problems }) => Answer::Failed {
                    message: describe(&error, manifest, &language),
                    undone: problems.is_empty(),
                },
            }
        }
        Order::Remove { delete_settings, language } => {
            let language = Language::new(&language, &manifest.texts);
            let state = Folders::new(installwerk_core::manifest::Scope::Machine, PathBuf::new());
            let state = state.state(&manifest.app.id);
            let result = Record::load(&state)
                .and_then(|r| r.context("the program is not installed"))
                .and_then(|record| engine::uninstall(&record, &state, delete_settings, &observer, &log));
            match result {
                Ok(left) if left.is_empty() => Answer::Done { restart: false },
                Ok(left) => Answer::Left(left),
                Err(e) => Answer::Failed { message: describe(&e, manifest, &language), undone: true },
            }
        }
        Order::Cancel => Answer::Cancelled,
    };
    send(&out, &answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both sides in one process, connected like the real ones.
    fn connected() -> ((Reader, Writer), (Reader, Writer)) {
        let listener = sys::Listener::new().unwrap();
        let address = listener.address();
        let client = thread::spawn(move || sys::connect(&address).unwrap());
        let server = listener.accept().unwrap();
        (server, client.join().unwrap())
    }

    #[test]
    fn both_directions_work_at_the_same_time() {
        let ((reader, writer), (far_reader, far_writer)) = connected();
        let echo = thread::spawn(move || {
            let mut out = far_writer;
            for line in BufReader::new(far_reader).lines().take(200) {
                writeln!(out, "{}", line.unwrap()).unwrap();
                out.flush().unwrap();
            }
        });
        let sender = thread::spawn(move || {
            let mut out = writer;
            for i in 0..200 {
                writeln!(out, "{i} grüße").unwrap();
                out.flush().unwrap();
            }
            out
        });
        let lines: Vec<String> = BufReader::new(reader).lines().take(200).map(|l| l.unwrap()).collect();
        assert_eq!(lines[199], "199 grüße");
        echo.join().unwrap();
        drop(sender.join().unwrap());
    }

    #[test]
    fn orders_and_answers_survive_the_way() {
        let (window, (reader, writer)) = connected();
        let engine = thread::spawn(move || {
            let out = Mutex::new(writer);
            let mut lines = BufReader::new(reader).lines();
            let order: Order = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
            send(&out, &Answer::Stage(Stage::Files)).unwrap();
            send(&out, &Answer::Progress { done: 1, total: 2 }).unwrap();
            // Waits until the window has passed on the wish to stop.
            let cancel: Order = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
            assert_eq!(cancel, Order::Cancel);
            send(&out, &Answer::Cancelled).unwrap();
            order
        });
        let seen = Mutex::new(Vec::new());
        let order = Order::Remove { delete_settings: true, language: "de".into() };
        let cancelled = || seen.lock().unwrap().len() == 2;
        let end = follow(window, &order, &cancelled, &mut |a| seen.lock().unwrap().push(a)).unwrap();
        assert_eq!(end, Answer::Cancelled);
        assert_eq!(engine.join().unwrap(), order);
    }

    #[test]
    fn a_vanished_engine_is_noticed() {
        let (window, engine) = connected();
        drop(engine);
        let order = Order::Remove { delete_settings: false, language: "en".into() };
        assert!(follow(window, &order, &|| false, &mut |_| {}).is_err());
    }
}
