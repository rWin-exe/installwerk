//! Disk images for macOS: a double click opens a window from which the application is dragged into the
//! folder of all applications.

mod volume;
mod window;

use super::{Node, Suggested, Tree};
use crate::{compile::Compiled, macos};
use anyhow::{Context, Result};
use installwerk_core::container::Content;
use lzma_rust2::{XzOptions, XzWriter};
use miniz_oxide::deflate::compress_to_vec_zlib;
use std::{
    io::{self, Write},
    num::NonZeroUsize,
    thread,
};

/// Parts that are compressed on their own, as large as in images that macOS creates.
const PART: usize = 1 << 20;
const SECTOR: u64 = 512;

/// The application that can be dragged, if copying it is all that has to be done.
pub fn application(compiled: &Compiled) -> Option<String> {
    let m = &compiled.manifest;
    let bundle = m.app.main.as_ref()?.strip_prefix("{app}/")?.to_owned();
    let inside = format!("{{app}}/{bundle}");
    let alone = m.entries.iter().all(|e| {
        let choice = e.when.component.is_some() || e.when.option.is_some();
        !choice && (e.path == inside || e.path.starts_with(&format!("{inside}/")))
    });
    let nothing_else = m.commands.is_empty()
        && m.services.is_empty()
        && m.terminal.is_empty()
        && m.variables.is_empty()
        && m.forms.is_empty()
        && m.license.is_none()
        && m.requirements.software.is_empty();
    (bundle.ends_with(".app") && !bundle.contains('/') && alone && nothing_else).then_some(bundle)
}

/// Writes the image. `installer` is only used if dragging the application is not enough.
pub fn write<W: Write>(
    out: W,
    compiled: &Compiled,
    installer: impl FnOnce() -> Result<(String, Tree)>,
    small: bool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<W> {
    let app = &compiled.manifest.app;
    let (item, mut tree) = match application(compiled) {
        Some(bundle) => {
            let place = |name: &str| (name == "app").then(|| "/".to_owned());
            let mut tree = Suggested::new(&compiled.manifest).files(compiled, &place)?;
            tree.add("Applications", Node::Link("/Applications".into()));
            (bundle, tree)
        }
        None => installer()?,
    };
    let bytes = |data: Vec<u8>| Node::File { content: Content::Bytes(data), executable: false };
    let accent = &compiled.manifest.design.accent;
    let part = |i: usize| u8::from_str_radix(accent.get(i..i + 2)?, 16).ok();
    let accent = [part(1), part(3), part(5)].map(|c| c.unwrap_or(0));
    let accent = if accent == [0; 3] { [0x25, 0x63, 0xeb] } else { accent };
    let drag = tree.nodes.contains_key("Applications");
    let background = match &compiled.background {
        Some(picture) => window::picture(picture),
        None => window::drawing(drag, accent),
    };
    tree.add(window::BACKGROUND, bytes(background));
    if let Some(icon) = &compiled.icon {
        tree.add(volume::ICON, bytes(macos::icns(icon)?));
    }
    // The description of the window refers to the background by its number.
    tree.add(".DS_Store", bytes(Vec::new()));
    let items = volume::items(&tree)?;
    let id = |path: &str| items.iter().find(|i| i.path == path).map(|i| i.id).context("incomplete image");
    let (folder, _) = window::BACKGROUND.split_once('/').context("incomplete image")?;
    let ids = (id(folder)?, id(window::BACKGROUND)?);
    tree.add(".DS_Store", bytes(window::description(&app.name, &item, drag, ids)?));

    let total = tree.size();
    let mut done = 0;
    let mut image = Image::new(out, small);
    volume::write(&mut image, &app.name, &tree, &mut |n| {
        done += n;
        progress(done, total);
    })?;
    image.finish()
}

/// A compressed image of a whole disk. Everything that is written ends up in parts of the same size.
struct Image<W: Write> {
    out: W,
    small: bool,
    buffer: Vec<u8>,
    /// How many parts are compressed at the same time.
    threads: usize,
    parts: Vec<Part>,
    sectors: u64,
    /// Of the disk and of the compressed data.
    checksums: (crc32fast::Hasher, crc32fast::Hasher),
    packed: u64,
}

struct Part {
    kind: u32,
    sectors: u64,
    start: u64,
    len: u64,
}

impl<W: Write> Image<W> {
    fn new(out: W, small: bool) -> Self {
        let threads = thread::available_parallelism().map_or(1, NonZeroUsize::get);
        let checksums = (crc32fast::Hasher::new(), crc32fast::Hasher::new());
        Image { out, small, buffer: Vec::new(), threads, parts: Vec::new(), sectors: 0, checksums, packed: 0 }
    }

    fn compress(&mut self) -> io::Result<()> {
        let small = self.small;
        let packed: Vec<io::Result<(u32, Vec<u8>)>> = thread::scope(|scope| {
            let workers: Vec<_> =
                self.buffer.chunks(PART).map(|part| scope.spawn(move || pack(part, small))).collect();
            workers
                .into_iter()
                .map(|w| w.join().unwrap_or_else(|_| Err(io::ErrorKind::Other.into())))
                .collect()
        });
        self.checksums.0.update(&self.buffer);
        for (part, packed) in self.buffer.chunks(PART).zip(packed) {
            let (kind, data) = packed?;
            self.out.write_all(&data)?;
            self.checksums.1.update(&data);
            let sectors = part.len() as u64 / SECTOR;
            self.parts.push(Part { kind, sectors, start: self.packed, len: data.len() as u64 });
            self.packed += data.len() as u64;
            self.sectors += sectors;
        }
        self.buffer.clear();
        Ok(())
    }

    fn finish(mut self) -> Result<W> {
        self.compress()?;
        let (disk, data) = self.checksums;
        let (disk, data) = (disk.finalize(), data.finalize());

        // The table of all parts.
        let mut table = b"mish\0\0\0\x01".to_vec();
        for value in [0, self.sectors, 0] {
            table.extend(value.to_be_bytes());
        }
        // The second number stands for the whole disk instead of one of its partitions.
        for value in [PART as u32 / SECTOR as u32 + 8, 0xffff_fffe, 0, 0, 0, 0, 0, 0] {
            table.extend(value.to_be_bytes());
        }
        checksum(&mut table, disk);
        table.extend((self.parts.len() as u32 + 1).to_be_bytes());
        let end = Part { kind: 0xffff_ffff, sectors: 0, start: self.packed, len: 0 };
        let mut sector = 0u64;
        for part in self.parts.iter().chain([&end]) {
            table.extend(part.kind.to_be_bytes());
            table.extend([0; 4]);
            for value in [sector, part.sectors, part.start, part.len] {
                table.extend(value.to_be_bytes());
            }
            sector += part.sectors;
        }
        let name = "whole disk (Apple_HFSX : 0)";
        let list = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n<dict>\n\t<key>resource-fork</key>\n\t<dict>\n\t\t<key>blkx</key>\n\t\t<array>\n\
             \t\t\t<dict>\n\t\t\t\t<key>Attributes</key>\n\t\t\t\t<string>0x0050</string>\n\
             \t\t\t\t<key>CFName</key>\n\t\t\t\t<string>{name}</string>\n\
             \t\t\t\t<key>Data</key>\n\t\t\t\t<data>\n{}\t\t\t\t</data>\n\
             \t\t\t\t<key>ID</key>\n\t\t\t\t<string>0</string>\n\
             \t\t\t\t<key>Name</key>\n\t\t\t\t<string>{name}</string>\n\t\t\t</dict>\n\
             \t\t</array>\n\t\t<key>plst</key>\n\t\t<array>\n\t\t\t<dict>\n\
             \t\t\t\t<key>Attributes</key>\n\t\t\t\t<string>0x0050</string>\n\
             \t\t\t\t<key>Data</key>\n\t\t\t\t<data>\n{}\t\t\t\t</data>\n\
             \t\t\t\t<key>ID</key>\n\t\t\t\t<string>0</string>\n\
             \t\t\t\t<key>Name</key>\n\t\t\t\t<string></string>\n\t\t\t</dict>\n\
             \t\t</array>\n\t</dict>\n</dict>\n</plist>\n",
            base64(&table),
            // The list of partitions must be there, although there are none.
            base64(&[0; 1032])
        );
        self.out.write_all(list.as_bytes())?;

        // The last sector tells where everything is.
        let mut end = b"koly\0\0\0\x04\0\0\x02\0\0\0\0\x01".to_vec();
        for value in [0, 0, self.packed, 0, 0] {
            end.extend(value.to_be_bytes());
        }
        end.extend([0, 0, 0, 1, 0, 0, 0, 1]);
        // Any number that differs between images, but not between two runs with the same files.
        for (value, salt) in [(disk, 0), (data, 1), (disk, 2), (data, 3)] {
            end.extend((value ^ salt).to_be_bytes());
        }
        checksum(&mut end, data);
        end.extend(self.packed.to_be_bytes());
        end.extend((list.len() as u64).to_be_bytes());
        end.extend([0; 120]);
        checksum(&mut end, crc32fast::hash(&disk.to_be_bytes()));
        end.extend(2u32.to_be_bytes());
        end.extend(self.sectors.to_be_bytes());
        end.extend([0; 12]);
        self.out.write_all(&end)?;
        Ok(self.out)
    }
}

impl<W: Write> Write for Image<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let space = self.threads * PART - self.buffer.len();
        let taken = &bytes[..bytes.len().min(space)];
        self.buffer.extend_from_slice(taken);
        if taken.len() == space {
            self.compress()?;
        }
        Ok(taken.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn pack(part: &[u8], small: bool) -> io::Result<(u32, Vec<u8>)> {
    if part.iter().all(|b| *b == 0) {
        return Ok((0, Vec::new()));
    }
    let (kind, data) = if small {
        let mut options = XzOptions::with_preset(6);
        options.lzma_options.dict_size = PART as u32;
        let mut writer = XzWriter::new(Vec::new(), options)?;
        writer.write_all(part)?;
        (0x8000_0008, writer.finish()?)
    } else {
        (0x8000_0005, compress_to_vec_zlib(part, 6))
    };
    Ok(if data.len() < part.len() { (kind, data) } else { (1, part.to_vec()) })
}

fn checksum(out: &mut Vec<u8>, value: u32) {
    for value in [2, 32, value] {
        out.extend(value.to_be_bytes());
    }
    out.extend([0; 124]);
}

/// In lines, as it is usual in such files.
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for line in bytes.chunks(57) {
        for group in line.chunks(3) {
            let value = group.iter().fold(0, |v, b| v << 8 | u32::from(*b)) << (8 * (3 - group.len()));
            for i in 0..4 {
                let letter = LETTERS[(value >> (18 - 6 * i) & 63) as usize];
                out.push(if i <= group.len() { char::from(letter) } else { '=' });
            }
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_is_filled_up_at_the_end() {
        assert_eq!(base64(b"any carnal pleas"), "YW55IGNhcm5hbCBwbGVhcw==\n");
        assert_eq!(base64(b"abc"), "YWJj\n");
    }
}
