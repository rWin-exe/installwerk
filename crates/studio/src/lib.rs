//! The Studio: edits a project with forms, shows the installer live and builds it.

pub mod app;
mod areas;
mod arguments;
pub mod catalog;
mod controls;
mod document;
mod editor;
mod form;
pub mod lang;
mod picker;
pub mod preferences;
mod preview;
mod search;
mod start;
mod text_view;
mod work;

pub use app::Studio;
pub use picker::Wish;
pub use work::Job;
