//! The lock of an installation when other programs are started at the same time.

use installwerk_runtime::{engine::journal::Journal, log::Log};
use std::{
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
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
