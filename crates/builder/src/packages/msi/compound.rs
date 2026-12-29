//! The container of an MSI file: a small file system inside of one file, which Microsoft calls Compound File.
//!
//! It consists of sectors with 512 bytes each. A table (FAT) says for each sector which one comes next. Everything that
//! is smaller than 4 KB shares a stream of its own, which is divided into pieces of 64 bytes.

use crate::diagnostic::{Explain, say};
use anyhow::{Result, ensure};
use std::io::{Seek, SeekFrom, Write};

const SECTOR: usize = 512;
const PIECE: usize = 64;
/// Smaller streams consist of pieces.
const SMALL: usize = 4096;

const END: u32 = 0xffff_fffe;
const TABLE: u32 = 0xffff_fffd;
const TABLE_LIST: u32 = 0xffff_fffc;
const NOTHING: u32 = 0xffff_ffff;

/// Numbers in one sector.
const PER_SECTOR: usize = SECTOR / 4;
/// This many sectors of the table are listed in the head of the file.
const IN_HEAD: usize = 109;

/// Marks the file as an installation package.
const PACKAGE: [u8; 16] = [0x84, 0x10, 0x0c, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];

struct Entry {
    name: Vec<u16>,
    start: u32,
    size: u64,
}

pub struct Compound<W> {
    out: W,
    /// The next sector for each one.
    table: Vec<u32>,
    entries: Vec<Entry>,
    /// The shared stream and the next piece for each one.
    pieces: Vec<u8>,
    next_piece: Vec<u32>,
}

impl<W: Write + Seek> Compound<W> {
    pub fn new(mut out: W) -> Result<Self> {
        // The head is known at the end.
        out.write_all(&[0; SECTOR])?;
        Ok(Compound {
            out,
            table: Vec::new(),
            entries: Vec::new(),
            pieces: Vec::new(),
            next_piece: Vec::new(),
        })
    }

    pub fn add(&mut self, name: &str, data: &[u8]) -> Result<()> {
        if data.len() >= SMALL {
            return self.add_large(name, |out| Ok(out.write_all(data)?));
        }
        let start = self.next_piece.len() as u32;
        let count = data.len().div_ceil(PIECE) as u32;
        self.next_piece.extend((1..=count).map(|i| if i == count { END } else { start + i }));
        self.pieces.extend(data);
        self.pieces.resize(self.next_piece.len() * PIECE, 0);
        self.remember(name, if count == 0 { END } else { start }, data.len() as u64);
        Ok(())
    }

    /// Adds a stream that is written in parts, for example because it does not fit into the memory. It has at least
    /// 4 KB. Inside of it, `write` can go back and forth.
    pub fn add_large(&mut self, name: &str, write: impl FnOnce(&mut W) -> Result<()>) -> Result<()> {
        let begin = self.position(self.table.len());
        write(&mut self.out)?;
        let mut size = self.out.seek(SeekFrom::End(0))? - begin;
        if size < SMALL as u64 {
            self.out.write_all(&vec![0; SMALL - size as usize])?;
            size = SMALL as u64;
        }
        let start = self.close_chain(size as usize)?;
        self.remember(name, start, size);
        Ok(())
    }

    fn remember(&mut self, name: &str, start: u32, size: u64) {
        self.entries.push(Entry { name: name.encode_utf16().collect(), start, size });
    }

    fn position(&self, sector: usize) -> u64 {
        ((sector + 1) * SECTOR) as u64
    }

    /// Fills the last sector of what was just written at the end of the file and connects its sectors.
    fn close_chain(&mut self, size: usize) -> Result<u32> {
        self.out.write_all(&vec![0; size.next_multiple_of(SECTOR) - size])?;
        let start = self.table.len() as u32;
        let count = size.div_ceil(SECTOR) as u32;
        self.table.extend((1..=count).map(|i| if i == count { END } else { start + i }));
        Ok(if count == 0 { END } else { start })
    }

    fn add_sectors(&mut self, data: &[u8]) -> Result<u32> {
        self.out.write_all(data)?;
        self.close_chain(data.len())
    }

    pub fn finish(mut self) -> Result<W> {
        let pieces = std::mem::take(&mut self.pieces);
        let size = pieces.len() as u64;
        let start = self.add_sectors(&pieces)?;
        let numbers = |list: &[u32]| {
            let mut list = list.to_vec();
            list.resize(list.len().next_multiple_of(PER_SECTOR), NOTHING);
            list.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>()
        };
        let next_piece = numbers(&self.next_piece);
        let piece_table = self.add_sectors(&next_piece)?;
        let directory = directory(&mut self.entries, start, size);
        let directory = self.add_sectors(&directory)?;

        // The table also covers its own sectors and those of the list that says where they are.
        let used = self.table.len();
        let (mut tables, mut lists) = (0, 0);
        loop {
            let needed = (used + tables + lists).div_ceil(PER_SECTOR);
            let listed = tables.saturating_sub(IN_HEAD).div_ceil(PER_SECTOR - 1);
            if needed == tables && listed == lists {
                break;
            }
            (tables, lists) = (needed, listed);
        }
        self.table.extend(std::iter::repeat_n(TABLE, tables));
        self.table.extend(std::iter::repeat_n(TABLE_LIST, lists));
        ensure!(self.position(self.table.len()) < 1 << 31, say!("an MSI package cannot be larger than 2 GB"));
        self.out.write_all(&numbers(&self.table))?;
        let places: Vec<u32> = (used..used + tables).map(|n| n as u32).collect();
        let (first, others) = places.split_at(places.len().min(IN_HEAD));
        let list = used + tables;
        for (i, part) in others.chunks(PER_SECTOR - 1).enumerate() {
            let mut part = part.to_vec();
            part.resize(PER_SECTOR - 1, NOTHING);
            part.push(if i + 1 == lists { END } else { (list + i + 1) as u32 });
            self.out.write_all(&numbers(&part))?;
        }

        let mut head = vec![0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
        head.extend([0; 16]);
        // Version 3.62, the order of bytes, and the sizes of sectors and pieces as powers of two.
        for number in [62u16, 3, 0xfffe, 9, 6, 0, 0, 0] {
            head.extend(number.to_le_bytes());
        }
        let count = next_piece.len() / SECTOR;
        let list = if lists == 0 { END } else { list as u32 };
        let sizes =
            [0, tables as u32, directory, 0, SMALL as u32, piece_table, count as u32, list, lists as u32];
        head.extend(sizes.iter().flat_map(|n| n.to_le_bytes()));
        let mut first = first.to_vec();
        first.resize(IN_HEAD, NOTHING);
        head.extend(first.iter().flat_map(|n| n.to_le_bytes()));
        self.out.seek(SeekFrom::Start(0))?;
        self.out.write_all(&head)?;
        self.out.seek(SeekFrom::End(0)).explain(|| say!("cannot write the installer"))?;
        Ok(self.out)
    }
}

/// All names form a tree in which every name is found quickly. It begins with the entry that contains all others.
fn directory(entries: &mut [Entry], pieces: u32, size: u64) -> Vec<u8> {
    // Short names come first. There are no names that only differ in case.
    let order = |e: &Entry| {
        (e.name.len(), String::from_utf16_lossy(&e.name).to_uppercase().encode_utf16().collect::<Vec<_>>())
    };
    entries.sort_by_cached_key(order);
    let mut links = vec![(NOTHING, NOTHING, true); entries.len()];
    let levels = (entries.len() + 1).next_power_of_two().ilog2();
    let top = connect(0, entries.len(), 1, levels, &mut links);

    let name: Vec<u16> = "Root Entry".encode_utf16().collect();
    let mut out = record(&name, 5, (NOTHING, NOTHING, true), top, pieces, size);
    for (entry, links) in entries.iter().zip(links) {
        out.extend(record(&entry.name, 2, links, NOTHING, entry.start, entry.size));
    }
    while !out.len().is_multiple_of(SECTOR) {
        let unused = record(&[], 0, (NOTHING, NOTHING, false), NOTHING, 0, 0);
        out.extend(unused);
    }
    out
}

/// Puts the middle one on top, and the halves below it to the left and right. Only the lowest level can have gaps, so
/// all of its entries are red: then every way to the bottom has the same number of black ones, as it has to be.
fn connect(from: usize, to: usize, level: u32, levels: u32, links: &mut [(u32, u32, bool)]) -> u32 {
    if from == to {
        return NOTHING;
    }
    let middle = (from + to) / 2;
    let left = connect(from, middle, level + 1, levels, links);
    let right = connect(middle + 1, to, level + 1, levels, links);
    links[middle] = (left, right, level < levels || levels == 1);
    // The first number belongs to the entry that contains all others.
    middle as u32 + 1
}

fn record(name: &[u16], kind: u8, links: (u32, u32, bool), child: u32, start: u32, size: u64) -> Vec<u8> {
    let (left, right, black) = links;
    let mut out: Vec<u8> = name.iter().flat_map(|n| n.to_le_bytes()).collect();
    let length = if name.is_empty() { 0 } else { out.len() as u16 + 2 };
    out.resize(64, 0);
    out.extend(length.to_le_bytes());
    out.extend([kind, u8::from(black)]);
    for number in [left, right, child] {
        out.extend(number.to_le_bytes());
    }
    out.extend(if kind == 5 { PACKAGE } else { [0; 16] });
    // No flags, and no times, because equal input has to give equal output.
    out.extend([0; 20]);
    out.extend(start.to_le_bytes());
    out.extend(size.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read};

    /// Another program reads what comes out, for every size at which something changes.
    #[test]
    fn others_find_every_stream() {
        for count in [1, 2, 3, 4, 7, 8, 30, 200] {
            let mut out = Compound::new(Cursor::new(Vec::new())).unwrap();
            let sizes = [0, 1, 63, 64, 65, 511, 4095, 4096, 4097, 70_000];
            let data = |i: usize| vec![i as u8 + 1; sizes[i % sizes.len()]];
            for i in 0..count {
                out.add(&format!("stream {i}"), &data(i)).unwrap();
            }
            let bytes = out.finish().unwrap().into_inner();
            assert_eq!(bytes.len() % SECTOR, 0);
            let mut file = cfb::CompoundFile::open_strict(Cursor::new(bytes)).unwrap();
            for i in 0..count {
                let mut found = Vec::new();
                file.open_stream(format!("stream {i}")).unwrap().read_to_end(&mut found).unwrap();
                assert_eq!(found, data(i), "stream {i} of {count}");
            }
            assert_eq!(file.walk().count(), count + 1);
        }
    }

    /// From 7 MB on, the head has no room for the places of all tables.
    #[test]
    fn large_files_have_more_tables() {
        for size in [6_900_000, 7_200_000, 20_000_000] {
            let data: Vec<u8> = (0..size).map(|i: usize| (i / 512) as u8).collect();
            let mut out = Compound::new(Cursor::new(Vec::new())).unwrap();
            out.add_large("large", |out| {
                out.write_all(&data[..1000])?;
                out.seek(SeekFrom::Current(-1000))?;
                Ok(out.write_all(&data)?)
            })
            .unwrap();
            out.add("small", b"text").unwrap();
            let bytes = out.finish().unwrap().into_inner();
            let mut file = cfb::CompoundFile::open_strict(Cursor::new(bytes)).unwrap();
            let mut found = Vec::new();
            file.open_stream("large").unwrap().read_to_end(&mut found).unwrap();
            assert!(found == data, "{size}");
        }
    }
}
