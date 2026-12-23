//! How the window looks that opens with a disk image: its size, a picture in the background and the
//! positions of the icons. The file manager of macOS reads all this from a file with the name `.DS_Store`.

use super::volume::{ICON, TIME};
use anyhow::{Result, ensure};
use image::{
    Rgb, RgbImage, RgbaImage,
    imageops::{FilterType, resize},
};

pub const BACKGROUND: &str = ".background/background.tiff";

/// Size of the window in points. The picture has twice as many pixels, for sharp screens.
const WIDTH: u32 = 640;
const HEIGHT: u32 = 400;
const TITLE_BAR: u32 = 28;
/// Height of the icons and their distance from the left: alone, or the application and its destination.
const ROW: u32 = 190;
const CENTRE: u32 = 320;
const LEFT: u32 = 170;
const RIGHT: u32 = 470;

/// A picture from the project, cut to the shape of the window.
pub fn picture(picture: &RgbaImage) -> Vec<u8> {
    let (width, height) = (WIDTH * 2, HEIGHT * 2);
    let scale = (width as f32 / picture.width() as f32).max(height as f32 / picture.height() as f32);
    let size = |n: u32, least: u32| ((n as f32 * scale).round() as u32).max(least);
    let large =
        resize(picture, size(picture.width(), width), size(picture.height(), height), FilterType::Lanczos3);
    let (left, top) = ((large.width() - width) / 2, (large.height() - height) / 2);
    let flat = RgbImage::from_fn(width, height, |x, y| {
        let [r, g, b, a] = large.get_pixel(left + x, top + y).0.map(u32::from);
        Rgb([r, g, b].map(|c| ((c * a + 255 * (255 - a)) / 255) as u8))
    });
    tiff(&flat)
}

/// A calm background. With something to drag, an arrow shows the way.
pub fn drawing(drag: bool, accent: [u8; 3]) -> Vec<u8> {
    let (top, bottom) = ([251.0, 252.0, 254.0], [233.0, 237.0, 244.0]);
    let y = ROW as f32 * 2.0;
    let (start, tip) = (556.0, 724.0);
    let strokes = [[start, y, tip, y], [tip - 44.0, y - 44.0, tip, y], [tip - 44.0, y + 44.0, tip, y]];
    let image = RgbImage::from_fn(WIDTH * 2, HEIGHT * 2, |x, row| {
        let (px, py) = (x as f32 + 0.5, row as f32 + 0.5);
        // Distance to the nearest stroke; its ends are round.
        let distance = strokes.iter().map(|[x1, y1, x2, y2]| {
            let (dx, dy) = (x2 - x1, y2 - y1);
            let along = (((px - x1) * dx + (py - y1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            (px - x1 - along * dx).hypot(py - y1 - along * dy)
        });
        let distance = distance.fold(f32::MAX, f32::min);
        let ink = if drag { (6.5 - distance).clamp(0.0, 1.0) * 0.9 } else { 0.0 };
        let down = py / (HEIGHT * 2) as f32;
        let color = |i: usize| {
            let paper = top[i] + (bottom[i] - top[i]) * down;
            (paper + (f32::from(accent[i]) - paper) * ink).round() as u8
        };
        Rgb([color(0), color(1), color(2)])
    });
    tiff(&image)
}

/// The picture in both resolutions, so that it is sharp on every screen.
fn tiff(large: &RgbImage) -> Vec<u8> {
    let small = resize(large, WIDTH, HEIGHT, FilterType::Triangle);
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    for (image, dpi, last) in [(&small, 72u32, false), (large, 144, true)] {
        let start = out.len() as u32;
        // The directory, then the values that do not fit into it, then the pixels.
        let (short, long, fraction) = (3u16, 4u16, 5u16);
        let count = 12u32;
        let extra = start + 2 + count * 12 + 4;
        let pixels = extra + 24;
        let size = image.as_raw().len() as u32;
        let entries: [(u16, u16, u32, u32); 12] = [
            (256, long, 1, image.width()),
            (257, long, 1, image.height()),
            (258, short, 3, extra),
            (259, short, 1, 1),
            (262, short, 1, 2),
            (273, long, 1, pixels),
            (277, short, 1, 3),
            (278, long, 1, image.height()),
            (279, long, 1, size),
            (282, fraction, 1, extra + 8),
            (283, fraction, 1, extra + 16),
            (296, short, 1, 2),
        ];
        out.extend((count as u16).to_le_bytes());
        for (tag, kind, count, value) in entries {
            out.extend(tag.to_le_bytes());
            out.extend(kind.to_le_bytes());
            out.extend(count.to_le_bytes());
            out.extend(value.to_le_bytes());
        }
        out.extend(if last { 0 } else { pixels + size }.to_le_bytes());
        out.extend([8, 0, 8, 0, 8, 0, 0, 0]);
        for value in [dpi, 1, dpi, 1] {
            out.extend(value.to_le_bytes());
        }
        out.extend(image.as_raw());
    }
    out
}

/// The file `.DS_Store`. `ids` are the numbers of the background picture's folder and of itself.
pub fn description(volume: &str, item: &str, drag: bool, ids: (u32, u32)) -> Result<Vec<u8>> {
    let bounds = format!("{{{{240, 160}}, {{{WIDTH}, {}}}}}", HEIGHT + TITLE_BAR);
    let window = plist(&[
        ("ContainerShowSidebar", Value::Bool(false)),
        ("ShowPathbar", Value::Bool(false)),
        ("ShowSidebar", Value::Bool(false)),
        ("ShowStatusBar", Value::Bool(false)),
        ("ShowTabView", Value::Bool(false)),
        ("ShowToolbar", Value::Bool(false)),
        ("WindowBounds", Value::Text(bounds)),
    ]);
    let icons = plist(&[
        ("arrangeBy", Value::Text("none".into())),
        ("backgroundColorBlue", Value::Number(1.0)),
        ("backgroundColorGreen", Value::Number(1.0)),
        ("backgroundColorRed", Value::Number(1.0)),
        ("backgroundImageAlias", Value::Data(alias(volume, ids))),
        ("backgroundType", Value::Count(2)),
        ("gridOffsetX", Value::Number(0.0)),
        ("gridOffsetY", Value::Number(0.0)),
        ("gridSpacing", Value::Number(100.0)),
        ("iconSize", Value::Number(128.0)),
        ("labelOnBottom", Value::Bool(true)),
        ("showIconPreview", Value::Bool(true)),
        ("showItemInfo", Value::Bool(false)),
        ("textSize", Value::Number(13.0)),
        ("viewOptionsVersion", Value::Count(1)),
    ]);
    let mut records = vec![
        (".".to_owned(), b"bwsp", blob(&window)),
        (".".to_owned(), b"icvl", b"typeicnv".to_vec()),
        (".".to_owned(), b"icvp", blob(&icons)),
        (".".to_owned(), b"vSrn", b"long\0\0\0\x01".to_vec()),
    ];
    let position = |x: u32, y: u32| {
        blob(&[x, y, u32::MAX, 0xffff_0000].iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<_>>())
    };
    records.push((item.to_owned(), b"Iloc", position(if drag { LEFT } else { CENTRE }, ROW)));
    if drag {
        records.push(("Applications".to_owned(), b"Iloc", position(RIGHT, ROW)));
    }
    // Whoever has hidden files shown finds them below.
    for (name, x) in [(".background", LEFT), (ICON, CENTRE), (".DS_Store", RIGHT)] {
        records.push((name.to_owned(), b"Iloc", position(x, HEIGHT + 200)));
    }
    records.sort_by_key(|(name, kind, _)| (name.to_lowercase(), **kind));

    let count = records.len() as u32;
    let mut list = [0u32.to_be_bytes(), count.to_be_bytes()].concat();
    for (name, kind, data) in records {
        let name: Vec<u16> = name.encode_utf16().collect();
        list.extend((name.len() as u32).to_be_bytes());
        list.extend(name.iter().flat_map(|c| c.to_be_bytes()));
        list.extend(kind);
        list.extend(data);
    }
    ensure!(list.len() <= 0x1000, "the name of the program is too long for a disk image");

    // The file consists of blocks whose sizes are powers of two: the overview of the list at 0x20, the
    // list at 0x1000 and the table of all blocks at 0x2000.
    let mut out = vec![0u8; 4 + 0x2800];
    let mut put = |at: usize, bytes: &[u8]| out[4 + at..4 + at + bytes.len()].copy_from_slice(bytes);
    let ints = |values: &[u32]| values.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>();
    put(0, b"Bud1");
    put(4, &ints(&[0x2000, 0x800, 0x2000, 0x100c, 0x87, 0x200b, 0]));
    put(0x20, &ints(&[2, 0, count, 1, 0x1000]));
    put(0x1000, &list);
    put(0x2000, &ints(&[3, 0, 0x2000 | 11, 0x20 | 5, 0x1000 | 12]));
    let mut table = ints(&[1]);
    table.extend(b"\x04DSDB\0\0\0\x01");
    // Free blocks, by size.
    for size in 0..32u32 {
        let free: &[u32] = match size {
            6..=10 => &[1 << size],
            11 => &[0x800, 0x2800],
            12 => &[0x3000],
            14..=30 => &[1 << size],
            _ => &[],
        };
        table.extend(ints(&[free.len() as u32]));
        table.extend(ints(free));
    }
    put(0x2000 + 8 + 256 * 4, &table);
    out[3] = 1;
    Ok(out)
}

fn blob(data: &[u8]) -> Vec<u8> {
    [b"blob", &(data.len() as u32).to_be_bytes()[..], data].concat()
}

/// A reference to the background picture, in the way that the file manager looks it up.
fn alias(volume: &str, (folder, file): (u32, u32)) -> Vec<u8> {
    let (folder_name, name) = BACKGROUND.split_once('/').unwrap_or_default();
    let mut out = vec![0u8; 6];
    out.extend([0, 2, 0, 0]);
    let short = |text: &str, space: usize| {
        let mut end = text.len().min(space - 1);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let mut field = vec![end as u8];
        field.extend(&text.as_bytes()[..end]);
        field.resize(space, 0);
        field
    };
    let (volume_field, name_field) = (short(volume, 28), short(name, 64));
    out.extend(volume_field);
    out.extend(TIME.to_be_bytes());
    out.extend(b"H+\0\0");
    out.extend(folder.to_be_bytes());
    out.extend(name_field);
    out.extend(file.to_be_bytes());
    out.extend(TIME.to_be_bytes());
    out.extend([0; 8]);
    out.extend([0xff; 4]);
    out.extend([0; 16]);

    let mut part = |tag: u16, data: &[u8]| {
        out.extend(tag.to_be_bytes());
        out.extend((data.len() as u16).to_be_bytes());
        out.extend(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
    };
    let wide = |text: &str| {
        let letters: Vec<u16> = text.encode_utf16().collect();
        let mut data = (letters.len() as u16).to_be_bytes().to_vec();
        data.extend(letters.iter().flat_map(|c| c.to_be_bytes()));
        data
    };
    // In parts of a second.
    let time = (u64::from(TIME) << 16).to_be_bytes();
    part(0, folder_name.as_bytes());
    part(16, &time);
    part(17, &time);
    part(1, &folder.to_be_bytes());
    part(2, format!("{volume}:{folder_name}:\0{name}").as_bytes());
    part(14, &wide(name));
    part(15, &wide(volume));
    part(18, format!("/{BACKGROUND}").as_bytes());
    part(19, format!("/Volumes/{volume}").as_bytes());
    out.extend([0xff, 0xff, 0, 0]);
    let len = out.len() as u16;
    out[4..6].copy_from_slice(&len.to_be_bytes());
    out
}

enum Value {
    Bool(bool),
    Count(u8),
    Number(f64),
    Text(String),
    Data(Vec<u8>),
}

/// A binary property list with a single level.
fn plist(entries: &[(&str, Value)]) -> Vec<u8> {
    let sized = |kind: u8, len: usize| match len {
        0..15 => vec![kind | len as u8],
        15..256 => vec![kind | 15, 0x10, len as u8],
        _ => [&[kind | 15, 0x11][..], &(len as u16).to_be_bytes()].concat(),
    };
    let text = |text: &str| [sized(0x50, text.len()), text.as_bytes().to_vec()].concat();
    let count = entries.len();
    let mut objects = vec![sized(0xd0, count)];
    objects[0].extend(1..=2 * count as u8);
    objects.extend(entries.iter().map(|(key, _)| text(key)));
    objects.extend(entries.iter().map(|(_, value)| match value {
        Value::Bool(v) => vec![if *v { 9 } else { 8 }],
        Value::Count(v) => vec![0x10, *v],
        Value::Number(v) => [&[0x23][..], &v.to_be_bytes()].concat(),
        Value::Text(v) => text(v),
        Value::Data(v) => [sized(0x40, v.len()), v.clone()].concat(),
    }));
    let mut out = b"bplist00".to_vec();
    let mut positions = Vec::new();
    for object in &objects {
        positions.extend((out.len() as u16).to_be_bytes());
        out.extend(object);
    }
    let table = out.len() as u64;
    out.extend(positions);
    out.extend([0, 0, 0, 0, 0, 0, 2, 1]);
    for value in [objects.len() as u64, 0, table] {
        out.extend(value.to_be_bytes());
    }
    out
}
