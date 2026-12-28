//! Simple line icons, drawn instead of loaded.

use crate::mirror;
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Check,
    Down,
    Folder,
    Globe,
    Person,
    People,
    Repair,
    Settings,
    Trash,
    Warning,
    Cross,
    Info,
    Box,
    Files,
    Link,
    Brush,
    Hammer,
    Undo,
    Redo,
    Search,
    Code,
    Form,
    Eye,
    Plus,
    Save,
    Sun,
    Moon,
    Play,
    Home,
    More,
    Install,
}

/// Draws an icon into a square. The coordinates below refer to a grid of 24 × 24.
pub fn paint(painter: &Painter, icon: Icon, rect: Rect, color: Color32) {
    let scale = rect.width() / 24.0;
    let stroke = Stroke::new((1.8 * scale).max(1.0), color);
    // In a mirrored window, only arrows that point back or forth and lists turn around.
    let turns = matches!(icon, Icon::Undo | Icon::Redo | Icon::Form);
    let upright = !turns && mirror::is_right_to_left(painter.ctx());
    let p = |x: f32, y: f32| {
        let x = if upright { 24.0 - x } else { x };
        rect.min + egui::vec2(x, y) * scale
    };
    let line = |points: &[(f32, f32)]| {
        painter.add(Shape::line(points.iter().map(|&(x, y)| p(x, y)).collect(), stroke));
    };
    let closed = |points: &[(f32, f32)]| {
        painter.add(Shape::closed_line(points.iter().map(|&(x, y)| p(x, y)).collect(), stroke));
    };
    let circle = |x: f32, y: f32, r: f32| {
        painter.circle_stroke(p(x, y), r * scale, stroke);
    };
    let dot = |x: f32, y: f32| {
        painter.circle_filled(p(x, y), 1.3 * scale, color);
    };
    // Part of a circle; angles in degrees, zero is right, 90 is down.
    let arc = |x: f32, y: f32, rx: f32, ry: f32, from: f32, to: f32| {
        let points: Vec<Pos2> = (0..=16)
            .map(|i| {
                let angle = (from + (to - from) * i as f32 / 16.0).to_radians();
                p(x + rx * angle.cos(), y + ry * angle.sin())
            })
            .collect();
        painter.add(Shape::line(points, stroke));
    };
    match icon {
        Icon::Check => line(&[(5.0, 12.5), (10.0, 17.5), (19.0, 7.0)]),
        Icon::Down => line(&[(6.0, 9.5), (12.0, 15.5), (18.0, 9.5)]),
        Icon::Cross => {
            line(&[(6.0, 6.0), (18.0, 18.0)]);
            line(&[(18.0, 6.0), (6.0, 18.0)]);
        }
        Icon::Folder => {
            closed(&[(3.0, 19.0), (3.0, 5.0), (9.0, 5.0), (11.5, 8.0), (21.0, 8.0), (21.0, 19.0)])
        }
        Icon::Globe => {
            circle(12.0, 12.0, 9.0);
            arc(12.0, 12.0, 4.0, 9.0, 0.0, 360.0);
            line(&[(3.0, 12.0), (21.0, 12.0)]);
        }
        Icon::Person => {
            circle(12.0, 8.0, 4.0);
            arc(12.0, 21.0, 8.0, 7.0, 180.0, 360.0);
        }
        Icon::People => {
            circle(9.0, 8.5, 3.7);
            arc(9.0, 20.5, 7.0, 6.0, 180.0, 360.0);
            arc(16.0, 8.5, 3.7, 3.7, -80.0, 80.0);
            arc(16.0, 20.5, 6.0, 6.0, 285.0, 360.0);
        }
        Icon::Repair => {
            arc(12.0, 12.0, 8.0, 8.0, 200.0, 335.0);
            arc(12.0, 12.0, 8.0, 8.0, 20.0, 155.0);
            line(&[(20.0, 4.0), (19.5, 9.0), (14.5, 8.5)]);
            line(&[(4.0, 20.0), (4.5, 15.0), (9.5, 15.5)]);
        }
        Icon::Settings => {
            for (y, x) in [(6.0, 15.0), (12.0, 8.0), (18.0, 13.0)] {
                line(&[(3.0, y), (x - 2.4, y)]);
                line(&[(x + 2.4, y), (21.0, y)]);
                circle(x, y, 2.4);
            }
        }
        Icon::Trash => {
            line(&[(4.0, 6.5), (20.0, 6.5)]);
            line(&[(9.0, 6.5), (9.0, 3.5), (15.0, 3.5), (15.0, 6.5)]);
            line(&[(6.0, 6.5), (7.0, 20.5), (17.0, 20.5), (18.0, 6.5)]);
            line(&[(10.0, 10.5), (10.3, 16.5)]);
            line(&[(14.0, 10.5), (13.7, 16.5)]);
        }
        Icon::Warning => {
            closed(&[(12.0, 3.5), (21.5, 20.0), (2.5, 20.0)]);
            line(&[(12.0, 9.5), (12.0, 14.0)]);
            dot(12.0, 17.0);
        }
        Icon::Info => {
            circle(12.0, 12.0, 9.0);
            line(&[(12.0, 11.0), (12.0, 16.5)]);
            dot(12.0, 7.7);
        }
        Icon::Box => {
            closed(&[(12.0, 3.0), (20.0, 7.5), (20.0, 16.5), (12.0, 21.0), (4.0, 16.5), (4.0, 7.5)]);
            line(&[(4.0, 7.5), (12.0, 12.0), (20.0, 7.5)]);
            line(&[(12.0, 12.0), (12.0, 21.0)]);
        }
        Icon::Files => {
            closed(&[(8.0, 3.0), (15.5, 3.0), (20.0, 7.5), (20.0, 17.0), (8.0, 17.0)]);
            line(&[(15.0, 3.0), (15.0, 8.0), (20.0, 8.0)]);
            line(&[(4.5, 7.0), (4.5, 20.5), (16.0, 20.5)]);
        }
        Icon::Link => {
            closed(&[(3.5, 3.5), (10.0, 3.5), (10.0, 10.0), (3.5, 10.0)]);
            closed(&[(14.0, 3.5), (20.5, 3.5), (20.5, 10.0), (14.0, 10.0)]);
            closed(&[(3.5, 14.0), (10.0, 14.0), (10.0, 20.5), (3.5, 20.5)]);
            line(&[(17.25, 13.5), (17.25, 21.0)]);
            line(&[(13.5, 17.25), (21.0, 17.25)]);
        }
        Icon::Brush => {
            circle(12.0, 12.0, 9.0);
            dot(8.0, 9.0);
            dot(12.5, 7.0);
            dot(16.5, 10.0);
            arc(16.0, 17.5, 4.0, 3.5, 160.0, 290.0);
        }
        Icon::Hammer => {
            closed(&[(4.0, 6.0), (15.0, 6.0), (18.5, 9.5), (4.0, 9.5)]);
            closed(&[(9.0, 9.5), (13.0, 9.5), (13.0, 21.0), (9.0, 21.0)]);
        }
        Icon::Undo => {
            line(&[(8.0, 5.0), (4.0, 9.0), (8.0, 13.0)]);
            line(&[(4.0, 9.0), (14.0, 9.0)]);
            arc(14.0, 14.0, 5.0, 5.0, -90.0, 90.0);
            line(&[(14.0, 19.0), (9.0, 19.0)]);
        }
        Icon::Redo => {
            line(&[(16.0, 5.0), (20.0, 9.0), (16.0, 13.0)]);
            line(&[(20.0, 9.0), (10.0, 9.0)]);
            arc(10.0, 14.0, 5.0, 5.0, 90.0, 270.0);
            line(&[(10.0, 19.0), (15.0, 19.0)]);
        }
        Icon::Search => {
            circle(10.5, 10.5, 6.5);
            line(&[(15.5, 15.5), (20.5, 20.5)]);
        }
        Icon::Code => {
            line(&[(8.5, 6.0), (3.0, 12.0), (8.5, 18.0)]);
            line(&[(15.5, 6.0), (21.0, 12.0), (15.5, 18.0)]);
        }
        Icon::Form => {
            closed(&[(3.5, 4.0), (20.5, 4.0), (20.5, 10.0), (3.5, 10.0)]);
            line(&[(3.5, 14.5), (20.5, 14.5)]);
            line(&[(3.5, 19.0), (14.0, 19.0)]);
        }
        Icon::Eye => {
            arc(12.0, 17.5, 11.0, 11.0, 212.0, 328.0);
            arc(12.0, 6.5, 11.0, 11.0, 32.0, 148.0);
            circle(12.0, 12.0, 2.8);
        }
        Icon::Plus => {
            line(&[(12.0, 5.0), (12.0, 19.0)]);
            line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        Icon::Save => {
            closed(&[(4.0, 4.0), (16.0, 4.0), (20.0, 8.0), (20.0, 20.0), (4.0, 20.0)]);
            line(&[(8.0, 4.0), (8.0, 9.0), (15.0, 9.0), (15.0, 4.0)]);
            line(&[(8.0, 20.0), (8.0, 14.0), (16.0, 14.0), (16.0, 20.0)]);
        }
        Icon::Sun => {
            circle(12.0, 12.0, 4.0);
            for i in 0..8 {
                let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                line(&[(12.0 + 6.8 * cos, 12.0 + 6.8 * sin), (12.0 + 9.2 * cos, 12.0 + 9.2 * sin)]);
            }
        }
        Icon::Moon => {
            arc(11.0, 13.0, 8.0, 8.0, 25.0, 245.0);
            arc(17.0, 7.5, 9.0, 8.0, 92.0, 200.0);
        }
        Icon::Play => closed(&[(7.0, 4.5), (19.0, 12.0), (7.0, 19.5)]),
        Icon::Home => {
            line(&[(3.0, 11.5), (12.0, 4.0), (21.0, 11.5)]);
            line(&[(6.0, 9.5), (6.0, 20.0), (18.0, 20.0), (18.0, 9.5)]);
        }
        Icon::Install => {
            line(&[(12.0, 3.5), (12.0, 15.0)]);
            line(&[(7.0, 10.5), (12.0, 15.5), (17.0, 10.5)]);
            line(&[(4.0, 15.5), (4.0, 20.5), (20.0, 20.5), (20.0, 15.5)]);
        }
        Icon::More => {
            dot(6.0, 12.0);
            dot(12.0, 12.0);
            dot(18.0, 12.0);
        }
    }
}

/// A circle with an icon inside, for the big messages.
pub fn paint_badge(painter: &Painter, icon: Icon, center: Pos2, radius: f32, fill: Color32, color: Color32) {
    painter.circle_filled(center, radius, fill);
    let size = egui::Vec2::splat(radius * 1.05);
    paint(painter, icon, Rect::from_center_size(pos2(center.x, center.y), size), color);
}
