//! The lock of an installation when other programs are started at the same time.

use installwerk_runtime::{engine::journal::Journal, log::Log};
use std::{
    process::Command,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    thread,
};

/// Between its birth and its start, a new program holds copies of all open files, and with them the lock.
#[test]
fn programs_that_are_just_being_started_do_not_look_like_an_installation() {
    let dir = tempfile::tempdir().unwrap();
    let log = Log::create(dir.path().join("log"));
    let state = dir.path().join("state");
    let done = AtomicBool::new(false);
    let failed = thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    let program = if cfg!(windows) { "hostname" } else { "true" };
                    let _ = Command::new(program).stdout(std::process::Stdio::null()).status();
                }
            });
        }
        let failed = (0..400).filter(|_| Journal::open(&state, &log).is_err()).count();
        done.store(true, Ordering::Relaxed);
        failed
    });
    assert_eq!(failed, 0, "attempts that were refused although nobody else was installing");
}

/// Installers that begin and end all the time, each for one of the programs. Returns what went wrong.
fn crowd(programs: &[usize]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let log = Log::create(dir.path().join("log"));
    let running: [AtomicUsize; 4] = Default::default();
    let installer = |program: usize| {
        let state = dir.path().join("shared").join(program.to_string());
        let attempt = || {
            let journal = Journal::open(&state, &log).map_err(|e| format!("{e:#}"))?;
            let others = running[program].fetch_add(1, Ordering::SeqCst);
            let is_safe = state.join("journal").exists();
            running[program].fetch_sub(1, Ordering::SeqCst);
            journal.remove().map_err(|e| format!("{e:#}"))?;
            match (others, is_safe) {
                (0, true) => Ok(()),
                (0, false) => Err("the journal is not on the disk".to_owned()),
                _ => Err("two installations at once".to_owned()),
            }
        };
        (0..800).filter_map(|_| attempt().err()).collect::<Vec<_>>()
    };
    thread::scope(|scope| {
        let start = |program: &usize| {
            let (installer, program) = (&installer, *program);
            scope.spawn(move || installer(program))
        };
        let all: Vec<_> = programs.iter().map(start).collect();
        all.into_iter().flat_map(|installer| installer.join().unwrap()).collect()
    })
}

/// The folders of all programs are in the same one, and whoever leaves it empty deletes it.
#[test]
fn installers_of_other_programs_may_end_at_the_same_moment() {
    assert_eq!(crowd(&[0, 1, 2, 3]), Vec::<String>::new());
}

/// The journal that somebody has been waiting for may be gone when its lock is free.
#[test]
fn whoever_waits_for_the_same_program_gets_a_journal_of_its_own() {
    assert_eq!(crowd(&[0, 0, 0]), Vec::<String>::new());
}
