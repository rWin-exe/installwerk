//! Turns a project file into installers.

pub mod arguments;
pub mod build;
pub mod compile;
pub mod diagnostic;
pub mod edit;
pub mod files;
pub mod import;
pub mod keys;
pub mod load;
pub mod macos;
pub mod packages;
pub mod picture;
pub mod project;
pub mod publish;
pub mod scaffold;
pub mod signing;
pub mod software;
pub mod windows;
pub mod zip;

pub use diagnostic::{Diagnostic, Severity};
pub use load::Loaded;
pub use project::Project;
