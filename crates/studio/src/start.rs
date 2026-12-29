//! The start page and everything about finding and creating projects.

use crate::{
    controls::{self, icon_button},
    lang::{fill, t},
    preferences::Preferences,
    work::workshop,
};
use installwerk_builder::{Loaded, load::FILE_NAME, scaffold};
use installwerk_ui::{
    egui::{
        self, Align, CursorIcon, Label, Layout, Rect, ScrollArea, Sense, Ui, Vec2, WidgetInfo, pos2, vec2,
    },
    fonts::{bold, regular},
    icons::Icon,
    picture::Picture,
    theme::palette,
    widgets::{self, area, card, rich},
};
use std::path::{Path, PathBuf};

pub enum Choice {
    New,
    Open,
    Example,
    Recent(PathBuf),
    Forget(PathBuf),
    Preferences,
}

pub fn show(ui: &mut Ui, preferences: &Preferences, logo: Option<&Picture>) -> Option<Choice> {
    let p = palette(ui.ctx());
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, p.background);
    let mut choice = None;

    let width = (full.width() - 96.0).min(940.0);
    let height = 430.0_f32;
    let top = full.top() + ((full.height() - height) * 0.42).max(28.0);
    let place = Rect::from_min_size(pos2(full.center().x - width / 2.0, top), vec2(width, height));
    let head = Rect::from_min_size(place.min, vec2(width, 72.0));
    area(ui, head, Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        if let Some(logo) = logo {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
            logo.paint(ui, rect);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add_space(8.0);
            widgets::title(ui, "Installwerk Studio", 27.0);
            let text = t("Installers for Windows, macOS, Linux and FreeBSD, made in minutes.");
            ui.add(Label::new(rich(text, regular(14.5), p.muted)));
        });
    });

    let half = (width - 44.0) / 2.0;
    let left = Rect::from_min_size(pos2(place.left(), head.bottom() + 34.0), vec2(half, 330.0));
    area(ui, left, Layout::top_down(Align::LEFT), |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        let new = card(
            ui,
            None,
            Icon::Plus,
            t("New installer"),
            t(
                "Choose the folder with your finished program. Everything else is filled in as far as possible.",
            ),
        );
        if new.clicked() {
            choice = Some(Choice::New);
        }
        if card(
            ui,
            None,
            Icon::Folder,
            t("Open project"),
            t("An installwerk.toml, or a script of Inno Setup or NSIS."),
        )
        .clicked()
        {
            choice = Some(Choice::Open);
        }
        let text = t("A small notes program with components, languages and its own look.");
        if card(ui, None, Icon::Eye, t("Look at an example"), text).clicked() {
            choice = Some(Choice::Example);
        }
        ui.add_space(4.0);
        widgets::small(ui, t("You can also drag a folder or a project file into this window."), p.muted);
    });

    // In a small window the list ends above the line with the preferences.
    let room = (full.bottom() - 62.0 - left.top()).clamp(150.0, 460.0);
    let right = Rect::from_min_size(pos2(left.right() + 44.0, left.top()), vec2(half, room));
    area(ui, right, Layout::top_down(Align::LEFT), |ui| {
        controls::title(ui, t("Recent projects"), "");
        ui.add_space(6.0);
        if preferences.recent.is_empty() {
            widgets::small(ui, t("Your projects will appear here."), p.muted);
        }
        ui.spacing_mut().item_spacing.y = 4.0;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for project in &preferences.recent {
                choice = recent(ui, project).or(choice.take());
            }
        });
    });

    let bottom =
        Rect::from_min_max(pos2(full.left() + 16.0, full.bottom() - 50.0), full.max - vec2(24.0, 12.0));
    area(ui, bottom, Layout::left_to_right(Align::Center), |ui| {
        if controls::small_button(ui, Some(Icon::Settings), t("Preferences")).clicked() {
            choice = Some(Choice::Preferences);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let version = fill(t("Version {0}"), &[env!("CARGO_PKG_VERSION")]);
            ui.add(Label::new(rich(&version, regular(12.5), p.muted)));
        });
    });
    choice
}

fn recent(ui: &mut Ui, project: &Path) -> Option<Choice> {
    let p = palette(ui.ctx());
    let folder = project.parent().unwrap_or(project);
    let name =
        folder.file_name().map_or_else(|| folder.display().to_string(), |n| n.to_string_lossy().into_owned());
    let mut choice = None;
    ui.push_id(project, |ui| {
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &name));
        let hovered = ui.rect_contains_pointer(rect);
        if hovered {
            ui.painter().rect_filled(rect, 8.0, p.side);
        }
        let text = Rect::from_min_max(rect.min + vec2(12.0, 0.0), rect.max - vec2(44.0, 0.0));
        let painter = ui.painter().with_clip_rect(text);
        let left = egui::Align2::LEFT_CENTER;
        painter.text(pos2(text.left(), rect.top() + 16.0), left, &name, bold(14.0), p.text);
        let path = folder.display().to_string();
        painter.text(pos2(text.left(), rect.top() + 33.0), left, path, regular(12.5), p.muted);
        widgets::focus_frame(ui, &response, rect, 8);
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            choice = Some(Choice::Recent(project.to_owned()));
        }
        // Always there, because people without a mouse need it as well, but it does not push itself forward.
        let button = Rect::from_center_size(rect.right_center() - vec2(24.0, 0.0), Vec2::splat(32.0));
        area(ui, button, Layout::left_to_right(Align::Center), |ui| {
            if !hovered {
                ui.multiply_opacity(0.45);
            }
            let name = fill(t("Remove {0} from the list"), &[&name]);
            if icon_button(ui, Icon::Cross, &name, true).clicked() {
                choice = Some(Choice::Forget(project.to_owned()));
            }
        });
    });
    choice
}

/// A project for a finished program. `text` is only there if the file does not exist yet.
pub struct Found {
    pub file: PathBuf,
    pub text: Option<String>,
}

/// The chosen folder is either the finished program itself or contains it in a folder such as `dist`.
pub fn project_for(chosen: &Path) -> Found {
    let (root, from) = if chosen.join(FILE_NAME).is_file() {
        (chosen, String::new())
    } else if let Some(sub) = scaffold::guess_folder(chosen).filter(|sub| sub != ".") {
        (chosen, sub)
    } else {
        around(chosen).unwrap_or((chosen, ".".into()))
    };
    let file = root.join(FILE_NAME);
    let text = (!file.is_file()).then(|| scaffold::inspect(root, &from).to_toml());
    Found { file, text }
}

/// The place for the project of a finished program outside of its folder, if there is a good one.
fn around(program: &Path) -> Option<(&Path, String)> {
    let root = scaffold::home_of(program)?;
    // Nobody wants files directly on a drive, and most people may not even create them there.
    root.parent()?;
    let from = program.strip_prefix(root).ok()?.to_string_lossy().replace('\\', "/");
    let file = root.join(FILE_NAME);
    (!file.is_file() || takes(&file, &from)).then_some((root, from))
}

/// Whether a project is about this folder and not about another program next to it.
fn takes(project: &Path, folder: &str) -> bool {
    // One with mistakes gets opened as well, because the editor explains them.
    let Ok(Ok(loaded)) = Loaded::open(project) else { return true };
    loaded.project.files.iter().any(|section| {
        let fixed = section.from.split('/').take_while(|part| !part.contains(['{', '*', '?', '[']));
        let fixed: PathBuf = fixed.filter(|part| *part != ".").collect();
        fixed.starts_with(folder) || Path::new(folder).starts_with(fixed)
    })
}

macro_rules! example {
    ($($file:literal),* $(,)?) => {
        &[$(($file, include_bytes!(concat!("../../../examples/notes/", $file)))),*]
    };
}

const EXAMPLE: &[(&str, &[u8])] = example![
    "installwerk.toml",
    "assets/banner.png",
    "assets/icon.png",
    "assets/license.de.txt",
    "assets/license.en.txt",
    "dist/freebsd/notes",
    "dist/linux/notes",
    "dist/macos/notes",
    "dist/windows/notes.cmd",
    "shared/manual/manual.txt",
    "shared/settings.ini",
    "shared/templates/diary.md",
    "shared/templates/meeting.md",
    "shared/templates/shopping-list.md",
];

/// Writes the example to a folder of its own, so that people can do with it whatever they like.
pub fn unpack_example() -> std::io::Result<PathBuf> {
    unpack_example_into(&workshop().join("example"))
}

fn unpack_example_into(place: &Path) -> std::io::Result<PathBuf> {
    // Whoever has changed the last one and saved it wants to find it again.
    let is_free = |folder: &PathBuf| {
        let original = EXAMPLE.iter().find(|(name, _)| *name == FILE_NAME).map(|(_, bytes)| *bytes);
        std::fs::read(folder.join(FILE_NAME)).map_or(true, |text| Some(&text[..]) == original)
    };
    let names = std::iter::once("notes".to_owned()).chain((2..).map(|n| format!("notes-{n}")));
    let folder = names.map(|name| place.join(name)).find(is_free).expect("some name is free");
    for (name, bytes) in EXAMPLE {
        let path = folder.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, bytes)?;
    }
    Ok(folder.join(FILE_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_project_file_goes_next_to_the_program() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("notes");
        fs::create_dir_all(project.join("dist")).unwrap();
        fs::write(project.join("dist/notes"), "#!").unwrap();
        // The project folder and the program folder both lead to the same project.
        for chosen in [project.clone(), project.join("dist")] {
            let found = project_for(&chosen);
            assert_eq!(found.file, project.join(FILE_NAME));
            assert!(found.text.unwrap().contains("from = \"dist\""));
        }
        fs::write(project.join(FILE_NAME), "").unwrap();
        assert!(project_for(&project).text.is_none(), "an existing project is opened");
    }

    #[test]
    fn programs_next_to_each_other_do_not_share_a_project() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["Pixel Mal", "Notes"] {
            fs::create_dir_all(dir.path().join(name).join("bin")).unwrap();
            fs::write(dir.path().join(name).join("bin/start"), b"\x7fELF").unwrap();
        }
        let first = project_for(&dir.path().join("Pixel Mal"));
        let text = first.text.unwrap();
        assert_eq!(first.file, dir.path().join(FILE_NAME));
        assert!(
            text.contains("from = \"Pixel Mal\""),
            "everything belongs to the program, not just bin: {text}"
        );
        fs::write(&first.file, text).unwrap();

        let again = project_for(&dir.path().join("Pixel Mal"));
        assert_eq!((again.file, again.text), (first.file, None), "its own project is opened again");
        let second = project_for(&dir.path().join("Notes"));
        assert_eq!(second.file, dir.path().join("Notes").join(FILE_NAME));
        assert!(second.text.unwrap().contains("from = \".\""));
    }

    #[test]
    fn the_project_file_never_goes_to_the_root_of_a_drive() {
        let root = Path::new(if cfg!(windows) { "C:\\" } else { "/" });
        let program = root.join("no such program");
        assert_eq!(project_for(&program).file, program.join(FILE_NAME));
    }

    #[test]
    fn a_changed_example_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let first = unpack_example_into(dir.path()).unwrap();
        assert_eq!(unpack_example_into(dir.path()).unwrap(), first, "nobody has changed it");
        fs::write(&first, "[app]\nname = \"Mine\"\nversion = \"1\"\n").unwrap();
        let second = unpack_example_into(dir.path()).unwrap();
        assert_ne!(second, first);
        assert!(fs::read_to_string(&first).unwrap().contains("Mine"));
        assert!(second.with_file_name("dist/linux/notes").is_file());
    }

    #[test]
    fn the_example_is_complete() {
        let mut files = Vec::new();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/notes");
        let mut folders = vec![root.clone()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
                let name = entry.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                if entry.is_dir() && name != "out" {
                    folders.push(entry);
                } else if entry.is_file() && !name.ends_with(".svg") {
                    files.push(name);
                }
            }
        }
        files.sort();
        let mut known: Vec<&str> = EXAMPLE.iter().map(|(name, _)| *name).collect();
        known.sort_unstable();
        assert_eq!(files, known);
    }
}
