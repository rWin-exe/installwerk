//! The archive with all files of an MSI package. Windows itself unpacks it, so it has to be a cabinet (CAB).
//!
//! Its contents are divided into parts that are compressed on their own, so all processor cores have something to do.
//! Inside of a part, every 32 KB are a stream for themselves that may refer to the ones before.

use crate::{
    diagnostic::{Explain, say},
    packages::copy,
};
use anyhow::{Result, ensure};
use installwerk_core::container::Content;
use miniz_oxide::deflate::core::{
    CompressorOxide, TDEFLFlush, TDEFLStatus, compress_to_output, create_comp_flags_from_zip_params,
};
use std::io::{Seek, SeekFrom, Write};

/// 1 January 2026: a fixed date, because equal input has to give equal output.
const DATE: u16 = (2026 - 1980) << 9 | 1 << 5 | 1;

const BLOCK: usize = 32 * 1024;
/// A part grows until it has this size, or further with a single large file.
const PART: u64 = 16 << 20;
/// Files have at most as many blocks as a part can count.
pub const LARGEST: u64 = 65_535 * BLOCK as u64;
/// Files in one archive.
pub const MOST: usize = 60_000;

pub struct Item<'a> {
    /// Letters, digits, dots and underscores.
    pub name: String,
    pub size: u64,
    pub content: &'a Content,
}

/// Writes the archive at the current position.
pub fn write<W: Write + Seek>(
    out: &mut W,
    items: &[Item],
    small: bool,
    step: &mut dyn FnMut(u64),
) -> Result<()> {
    let mut parts: Vec<&[Item]> = Vec::new();
    let (mut first, mut size) = (0, 0);
    for (i, item) in items.iter().enumerate() {
        if i > first && size + item.size > PART {
            parts.push(&items[first..i]);
            (first, size) = (i, 0);
        }
        size += item.size;
    }
    parts.push(&items[first..]);

    let begin = out.stream_position()?;
    let names: usize = items.iter().map(|item| 16 + item.name.len() + 1).sum();
    let head = 36 + parts.len() * 8 + names;
    out.write_all(&vec![0; head])?;
    let mut position = head as u64;
    let mut places = Vec::new();
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    for group in parts.chunks(cores) {
        // One after the other, the finished parts leave the memory again.
        let finished: Vec<Result<Vec<u8>>> = std::thread::scope(|scope| {
            let threads: Vec<_> = group.iter().map(|part| scope.spawn(|| compress(part, small))).collect();
            threads.into_iter().map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
        });
        for (part, data) in group.iter().zip(finished) {
            let data = data?;
            let size: u64 = part.iter().map(|item| item.size).sum();
            places.push((position as u32, size.div_ceil(BLOCK as u64) as u16));
            position += data.len() as u64;
            ensure!(position < 1 << 31, say!("an MSI package cannot be larger than 2 GB"));
            out.write_all(&data)?;
            step(size);
        }
    }

    let mut table = b"MSCF".to_vec();
    for number in [0, position as u32, 0, (36 + parts.len() * 8) as u32, 0] {
        table.extend(number.to_le_bytes());
    }
    // Version 1.3, and nothing before or after this archive.
    table.extend([3, 1]);
    for number in [parts.len() as u16, items.len() as u16, 0, 0, 0] {
        table.extend(number.to_le_bytes());
    }
    for (position, blocks) in places {
        table.extend(position.to_le_bytes());
        table.extend(blocks.to_le_bytes());
        // Compressed as MSZIP
        table.extend(1u16.to_le_bytes());
    }
    for (number, part) in parts.iter().enumerate() {
        let mut offset = 0;
        for item in *part {
            table.extend((item.size as u32).to_le_bytes());
            table.extend((offset as u32).to_le_bytes());
            // The part, the date, midnight, and the usual attribute of files
            for value in [number as u16, DATE, 0, 0x20] {
                table.extend(value.to_le_bytes());
            }
            table.extend(item.name.as_bytes());
            table.push(0);
            offset += item.size;
        }
    }
    out.seek(SeekFrom::Start(begin))?;
    out.write_all(&table)?;
    out.seek(SeekFrom::End(0))?;
    Ok(())
}

/// All blocks of one part, each with its checksum.
fn compress(items: &[Item], small: bool) -> Result<Vec<u8>> {
    // The negative number leaves out the head that other formats have.
    let flags = create_comp_flags_from_zip_params(if small { 9 } else { 1 }, -15, 0);
    let mut compressor = CompressorOxide::new(flags);
    let mut out = Vec::new();
    let mut block = Vec::with_capacity(BLOCK);
    for item in items {
        let mut size = 0;
        copy(item.content, &mut |mut data| {
            size += data.len() as u64;
            while !data.is_empty() {
                let (now, later) = data.split_at(data.len().min(BLOCK - block.len()));
                block.extend_from_slice(now);
                data = later;
                if block.len() == BLOCK {
                    add_block(&mut out, &mut compressor, &block)?;
                    block.clear();
                }
            }
            Ok(())
        })?;
        ensure!(size == item.size, "a file has changed while it was being packed");
    }
    if !block.is_empty() {
        add_block(&mut out, &mut compressor, &block)?;
    }
    Ok(out)
}

fn add_block(out: &mut Vec<u8>, compressor: &mut CompressorOxide, block: &[u8]) -> Result<()> {
    let mut data = b"CK".to_vec();
    let (status, read) = compress_to_output(compressor, block, TDEFLFlush::Sync, |part| {
        data.extend_from_slice(part);
        true
    });
    ensure!(status == TDEFLStatus::Okay && read == block.len(), "a file could not be compressed");
    // The stream goes on in the next block, but every block has to have an end: an empty piece that is the last one.
    data.extend([3, 0]);
    // Some files do not become smaller, such as pictures and other archives. Windows only accepts blocks with up to 12
    // additional bytes, so these are stored as they are. The compressor still knows them for the blocks that follow.
    let head =
        [&b"CK\x01"[..], &(block.len() as u16).to_le_bytes(), &(!block.len() as u16).to_le_bytes()].concat();
    if data.len() > head.len() + block.len() {
        data = [&head, block].concat();
    }
    let sizes = [(data.len() as u16).to_le_bytes(), (block.len() as u16).to_le_bytes()].concat();
    let sum = checksum(&sizes, checksum(&data, 0));
    out.extend(sum.to_le_bytes());
    out.extend(sizes);
    out.extend(data);
    Ok(())
}

/// Every four bytes are a number, and the rest at the end is one in the opposite order.
fn checksum(data: &[u8], start: u32) -> u32 {
    let (numbers, rest) = data.as_chunks();
    let sum = numbers.iter().fold(start, |sum, n| sum ^ u32::from_le_bytes(*n));
    sum ^ rest.iter().fold(0, |sum, byte| sum << 8 | u32::from(*byte))
}

/// The size of a file, if an archive can contain it.
pub fn size_of(content: &Content, name: &str) -> Result<u64> {
    let size = match content {
        Content::Bytes(bytes) => bytes.len() as u64,
        Content::File(path) => path.metadata().explain(|| say!("cannot read {}", path.display()))?.len(),
    };
    ensure!(size <= LARGEST, say!("{} is too large for an MSI package: files can have up to 2 GB", name));
    Ok(size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read};

    /// Numbers that look like chance but are the same every time. They cannot be compressed.
    fn noise(size: usize) -> Vec<u8> {
        let mut state = 88_172_645_463_325_252u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as u8
        };
        (0..size).map(|_| next()).collect()
    }

    /// The sizes of all blocks in the part that begins at this position: compressed and unpacked.
    fn blocks(bytes: &[u8], mut at: usize, count: usize) -> Vec<(usize, usize)> {
        let short = |at: usize| usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
        let mut sizes = Vec::new();
        for _ in 0..count {
            sizes.push((short(at + 4), short(at + 6)));
            at += 8 + short(at + 4);
        }
        sizes
    }

    #[test]
    fn others_can_unpack_it() {
        let text = "The same line comes again and again, but with another number: ".repeat(3000);
        let files = [
            ("empty", Vec::new()),
            ("text", text.into_bytes()),
            ("noise", noise(100_000)),
            ("block", vec![7; BLOCK]),
            // The repetitions are in the same block and in the one before.
            ("large", noise(20_000).repeat(1000)),
            ("last", b"end".to_vec()),
        ]
        .map(|(name, data)| (name, Content::Bytes(data)));
        for small in [true, false] {
            let items: Vec<Item> = files
                .iter()
                .map(|(name, content)| Item {
                    name: (*name).into(),
                    size: size_of(content, name).unwrap(),
                    content,
                })
                .collect();
            // It is a part of a larger file.
            let mut out = Cursor::new(b"before".to_vec());
            out.seek(SeekFrom::End(0)).unwrap();
            let mut done = 0;
            write(&mut out, &items, small, &mut |n| done += n).unwrap();
            assert_eq!(done, items.iter().map(|i| i.size).sum::<u64>());
            let bytes = out.into_inner().split_off(6);
            // Without a look at the block before, it would be twice as large.
            assert!(!small || bytes.len() < 400_000, "{} bytes", bytes.len());
            // The limits of Windows, about which others do not care
            for part in 0..3 {
                let head = &bytes[36 + part * 8..];
                let place = u32::from_le_bytes(head[..4].try_into().unwrap()) as usize;
                let count = usize::from(u16::from_le_bytes([head[4], head[5]]));
                for (packed, size) in blocks(&bytes, place, count) {
                    assert!(packed <= BLOCK + 12 && size <= BLOCK, "{packed} bytes for {size}");
                }
            }
            let mut archive = cab::Cabinet::new(Cursor::new(bytes)).unwrap();
            assert_eq!(archive.folder_entries().count(), 3);
            for (name, content) in &files {
                let mut found = Vec::new();
                archive.read_file(name).unwrap().read_to_end(&mut found).unwrap();
                let Content::Bytes(expected) = content else { unreachable!() };
                assert!(found == *expected, "{name}");
            }
        }
    }
}
