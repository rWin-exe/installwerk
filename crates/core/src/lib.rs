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
