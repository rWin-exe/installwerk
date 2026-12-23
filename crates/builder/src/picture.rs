//! Pictures of a project: PNG files, and for icons also the format that Windows uses.

use image::{ImageReader, RgbaImage, imageops::FilterType};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Png,
    Ico,
}

/// Type and size of a picture. Both are in the first bytes, so nothing has to be decoded.
pub fn examine(path: &Path) -> io::Result<Option<(Kind, u32, u32)>> {
    let mut head = Vec::new();
    File::open(path)?.take(1024).read_to_end(&mut head)?;
    if head.len() >= 24 && head.starts_with(b"\x89PNG\r\n\x1a\n") {
        let int = |at: usize| u32::from_be_bytes(head[at..at + 4].try_into().expect("four bytes"));
        return Ok(Some((Kind::Png, int(16), int(20))));
    }
    if head.starts_with(&[0, 0, 1, 0]) && head.len() > 6 {
        // One picture for each size, described by 16 bytes; a size of zero means 256.
        let edge = |b: u8| if b == 0 { 256 } else { u32::from(b) };
        let count = usize::from(u16::from_le_bytes([head[4], head[5]]));
        let sizes = head[6..].as_chunks::<16>().0.iter().take(count).map(|e| (edge(e[0]), edge(e[1])));
        return Ok(sizes.max().map(|(width, height)| (Kind::Ico, width, height)));
    }
    Ok(None)
}

pub fn size(path: &Path) -> Option<(u32, u32)> {
    examine(path).ok().flatten().map(|(_, width, height)| (width, height))
}

/// Reads a picture and shrinks it to a size that is sharp enough for every screen.
pub fn load(path: &Path, width: u32, height: u32) -> Result<RgbaImage, String> {
    let reader = ImageReader::open(path).map_err(|e| e.to_string())?;
    let image =
        reader.with_guessed_format().map_err(|e| e.to_string())?.decode().map_err(|e| e.to_string())?;
    let image = if image.width() > width || image.height() > height {
        image.resize(width, height, FilterType::Lanczos3)
    } else {
        image
    };
    Ok(image.into_rgba8())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageFormat, Rgba};

    #[test]
    fn icons_of_windows_are_understood() {
        let dir = tempfile::tempdir().unwrap();
        let red = |edge| DynamicImage::from(RgbaImage::from_pixel(edge, edge, Rgba([255, 0, 0, 255])));
        for (name, format, kind) in
            [("a.png", ImageFormat::Png, Kind::Png), ("a.ico", ImageFormat::Ico, Kind::Ico)]
        {
            let path = dir.path().join(name);
            red(256).save_with_format(&path, format).unwrap();
            assert_eq!(examine(&path).unwrap(), Some((kind, 256, 256)));
            let small = load(&path, 64, 64).unwrap();
            assert_eq!((small.width(), *small.get_pixel(30, 30)), (64, Rgba([255, 0, 0, 255])));
        }
        // The largest of several sizes counts.
        let several = dir.path().join("several.ico");
        let entry = |edge: u8| [edge, edge, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let head = [vec![0, 0, 1, 0, 3, 0], [entry(16), entry(48), entry(32)].concat()].concat();
        std::fs::write(&several, head).unwrap();
        assert_eq!(size(&several), Some((48, 48)));
        std::fs::write(&several, "text").unwrap();
        assert_eq!(size(&several), None);
    }
}
