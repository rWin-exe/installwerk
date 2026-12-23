//! Tools for tests: somebody who operates a window like a person, and the comparison of pictures.

use installwerk_ui::{
    egui::{
        Event, Key, Modifiers, PointerButton, Pos2,
        accesskit::{Node, Role},
    },
    offscreen::Offscreen,
    shell::View,
};
use std::{
    fs::File,
    io::{BufReader, BufWriter},
    path::Path,
};

/// Sees a window only through the information that screen readers get, and uses mouse and keyboard.
pub struct Person<V> {
    pub screen: Offscreen,
    pub view: V,
    pub nodes: Vec<Node>,
}

impl<V: View> Person<V> {
    pub fn new(screen: Offscreen, view: V) -> Self {
        screen.ctx.enable_accesskit();
        let mut person = Person { screen, view, nodes: Vec::new() };
        person.look();
        person
    }

    pub fn frame(&mut self, events: Vec<Event>) {
        let view = &mut self.view;
        let output = self.screen.frame(events, &mut |ui| view.ui(ui));
        if let Some(update) = output.accesskit_update {
            self.nodes = update.nodes.into_iter().map(|(_, node)| node).collect();
        }
    }

    pub fn look(&mut self) {
        for _ in 0..3 {
            self.frame(Vec::new());
        }
    }

    /// Something with this name, or at least one that starts like this.
    pub fn find(&self, text: &str) -> Option<&Node> {
        let label = |n: &Node| n.label().or(n.value()).map(str::to_owned).unwrap_or_default();
        self.nodes
            .iter()
            .find(|n| label(n) == text)
            .or_else(|| self.nodes.iter().find(|n| label(n).starts_with(text)))
    }

    /// Like [`find`](Self::find), but only things that can be used.
    pub fn find_control(&self, text: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| is_operable(n) && n.label() == Some(text))
    }

    /// Everything there is to see or to hear.
    pub fn names(&self) -> Vec<&str> {
        self.nodes.iter().filter_map(|n| n.label().or(n.value())).collect()
    }

    pub fn sees(&self, text: &str) -> bool {
        self.find(text).is_some()
    }

    pub fn click(&mut self, text: &str) {
        let Some(node) = self.find_control(text).or_else(|| self.find(text)) else {
            panic!("nobody can see \"{text}\", only {:?}", self.names());
        };
        let b = node.bounds().expect("visible things have a place");
        self.click_at(Pos2::new((b.x0 + b.x1) as f32 / 2.0, (b.y0 + b.y1) as f32 / 2.0));
    }

    pub fn click_at(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            let modifiers = Modifiers::NONE;
            self.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            }]);
        }
        self.look();
    }

    pub fn press(&mut self, key: Key) {
        self.press_with(Modifiers::NONE, key);
    }

    pub fn press_with(&mut self, modifiers: Modifiers, key: Key) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
        }
        self.look();
    }

    /// Types into whatever has the focus.
    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.frame(vec![Event::Text(c.to_string())]);
        }
        self.look();
    }

    /// Replaces the contents of a field.
    pub fn fill(&mut self, field: &str, text: &str) {
        self.click(field);
        self.press_with(Modifiers::COMMAND, Key::A);
        self.press(Key::Delete);
        self.type_text(text);
    }

    pub fn focused(&self) -> String {
        let id = self.screen.ctx.memory(|m| m.focused());
        id.and_then(|id| self.screen.ctx.read_response(id)).map_or(String::new(), |r| {
            let center = r.rect.center();
            let inside = |n: &&Node| {
                n.bounds().is_some_and(|b| {
                    (b.x0..=b.x1).contains(&f64::from(center.x))
                        && (b.y0..=b.y1).contains(&f64::from(center.y))
                })
            };
            let mut inside = self.nodes.iter().filter(inside).filter_map(|n| n.label());
            inside.next_back().unwrap_or_default().to_owned()
        })
    }

    /// Everything that can be operated needs a name, or people with a screen reader are lost.
    /// What people need who hear the window instead of seeing it.
    pub fn assert_is_accessible(&self) {
        for node in &self.nodes {
            if is_operable(node) {
                assert!(node.label().is_some_and(|l| !l.is_empty()), "no name: {node:?}");
            } else if node.role() == Role::Label {
                assert!(node.toggled().is_none(), "macOS reads this state instead of the text: {node:?}");
            }
        }
    }

    /// Like [`assert_is_accessible`](Self::assert_is_accessible), for a page that also says what it is about.
    pub fn assert_is_accessible_page(&self) {
        self.assert_is_accessible();
        let is_title = |n: &Node| n.role() == Role::Heading && n.label().is_some_and(|l| !l.is_empty());
        assert!(self.nodes.iter().any(is_title), "nothing tells what this is about: {:?}", self.names());
    }
}

fn is_operable(node: &Node) -> bool {
    matches!(
        node.role(),
        Role::Button
            | Role::CheckBox
            | Role::ComboBox
            | Role::Link
            | Role::MultilineTextInput
            | Role::RadioButton
            | Role::TextInput
    )
}

/// Writes what is on the screen into a PNG file.
pub fn save(screen: &Offscreen, path: &Path) {
    let (width, height, pixels) = screen.image();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path).unwrap()), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::High);
    encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
}

/// Compares the last frame with a stored picture. Tiny differences between processors do not matter.
/// With `UPDATE_IMAGES=1` the picture is replaced instead.
pub fn compare(screen: &Offscreen, path: &Path) {
    let (width, height, pixels) = screen.image();
    if std::env::var_os("UPDATE_IMAGES").is_some() {
        save(screen, path);
        return;
    }
    let name = path.display();
    let file = File::open(path).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut reader = png::Decoder::new(BufReader::new(file)).read_info().unwrap();
    let mut expected = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut expected).unwrap();
    assert_eq!((info.width, info.height), (width, height), "{name}: size");
    let different = pixels.iter().zip(&expected).filter(|(a, b)| a.abs_diff(**b) > 24).count();
    assert!(different <= pixels.len() / 2000, "{name}: {different} colour values differ");
}
