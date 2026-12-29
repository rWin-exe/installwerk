//! Everything the builder and the runtime have in common: the package container, the description of an
//! installer, placeholders, translated texts and version comparison.

pub mod container;
pub mod freedesktop;
pub mod lang;
pub mod manifest;
pub mod placeholder;
pub mod platform;
pub mod record;
pub mod text;
pub mod update;
pub mod version;

pub use anyhow::{Context, Error, Result, anyhow, bail, ensure};
pub use manifest::Manifest;
pub use platform::{Arch, Os, Platform};
pub use text::Text;

/// Locks a value that threads share. If one of them has crashed, the others go on with what it has left behind.
pub fn lock<T: ?Sized>(shared: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
