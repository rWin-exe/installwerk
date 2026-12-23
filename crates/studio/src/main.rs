#![cfg_attr(windows, windows_subsystem = "windows")]

use installwerk_studio::{Studio, preferences::Preferences};
use installwerk_ui::{egui::vec2, picture::Picture, shell};
use std::{path::PathBuf, process::ExitCode};

const ICON: &[u8] = include_bytes!("../assets/icon.png");

fn main() -> ExitCode {
    let start = std::env::args_os().nth(1).map(PathBuf::from);
    let icon = image::load_from_memory(ICON).map(|i| i.into_rgba8()).ok();
    let icon = icon.map(|i| (i.width(), i.height(), i.into_raw()));
    let options = shell::Options {
        title: "Installwerk Studio".into(),
        size: vec2(1320.0, 840.0),
        min_size: Some(vec2(820.0, 560.0)),
        icon: icon.clone(),
    };
    let result = shell::run(options, |ctx| {
        let logo = icon.and_then(|(width, height, rgba)| Picture::new("logo", width, height, &rgba));
        Box::new(Studio::new(ctx, Preferences::load(), logo, start.as_deref()))
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}
