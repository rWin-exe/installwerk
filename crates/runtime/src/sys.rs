//! Everything that differs between operating systems. Each file offers the same functions.

#[cfg(windows)]
#[path = "sys/windows.rs"]
mod platform;

#[cfg(target_os = "macos")]
#[path = "sys/macos.rs"]
mod platform;

#[cfg(target_os = "freebsd")]
#[path = "sys/freebsd.rs"]
mod platform;

#[cfg(all(unix, not(any(target_os = "macos", target_os = "freebsd"))))]
#[path = "sys/linux.rs"]
mod platform;

#[cfg(all(unix, not(target_os = "macos")))]
mod freedesktop;

#[cfg(unix)]
mod unix;

pub use platform::*;
