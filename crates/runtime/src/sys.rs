//! Everything that differs between operating systems. Each file offers the same functions.

#[cfg(windows)]
#[path = "sys/windows.rs"]
mod platform;

#[cfg(target_os = "macos")]
#[path = "sys/macos.rs"]
mod platform;

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "sys/linux.rs"]
mod platform;

#[cfg(unix)]
mod unix;

pub use platform::*;
