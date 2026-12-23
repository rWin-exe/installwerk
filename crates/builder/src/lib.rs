//! Turns a project file into installers.

pub mod build;
pub mod compile;
pub mod diagnostic;
pub mod files;
pub mod load;
pub mod project;
pub mod scaffold;
pub mod windows;

pub use diagnostic::{Diagnostic, Severity};
pub use load::Loaded;
pub use project::Project;
