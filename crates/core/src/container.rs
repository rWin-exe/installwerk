//! The package that is attached to the runtime.
//!
//! ```text
//! [block][block]…[index][trailer]
//! ```
//!
//! Blocks and index are ordinary `.xz` data. The index holds the [`Manifest`] as JSON. The trailer has a
//! fixed size, so the package can be found from the end of a file, no matter what precedes it.

#[cfg(feature = "write")]
mod write;
#[cfg(feature = "write")]
pub use write::{Content, Level, Source, Writer};

use crate::manifest::{Block, Data, Manifest};
use anyhow::{Context, Result, anyhow, bail, ensure};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, sync_channel},
    },
    thread,
};

/// The line ends reveal files that were damaged by a text-mode transfer.
const MAGIC: [u8; 8] = *b"IWPK\r\n\x1a\n";
const FORMAT: u32 = 1;
const TRAILER: usize = 64;
/// Upper limit for the index, so that a damaged file cannot exhaust the memory.
const MAX_INDEX: u64 = 512 << 20;
/// Blocks are never larger than this, packed or not.
const MAX_BLOCK: u64 = 64 << 20;

/// The file was changed or not transferred completely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Damaged;

impl std::fmt::Display for Damaged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the package is damaged")
    }
}

impl std::error::Error for Damaged {}

/// An opened package. Contents are read on demand.
#[derive(Clone, Debug)]
pub struct Package {
    pub manifest: Manifest,
    path: PathBuf,
    start: u64,
    len: u64,
}

impl Package {
    /// Looks for a package at the end of a file. `None` means the file is fine but carries no package.
    pub fn open(path: &Path) -> Result<Option<Package>> {
        let mut file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
        let Some((position, trailer)) = find_trailer(&mut file)? else { return Ok(None) };
        let int = |at: usize| u64::from_le_bytes(trailer[at..at + 8].try_into().unwrap());
        let format = u32::from_le_bytes(trailer[8..12].try_into().unwrap());
        ensure!(
            format == FORMAT,
            "this package was made for another version of Installwerk (format {format})"
        );
        let (len, index_len) = (int(16), int(24));
        ensure!(len <= position && index_len <= len && index_len <= MAX_INDEX, Damaged);

        let mut index = vec![0; index_len as usize];
        file.seek(SeekFrom::Start(position - index_len))?;
        file.read_exact(&mut index)?;
        ensure!(Sha256::digest(&index)[..] == trailer[32..64], Damaged);
        let manifest =
            serde_json::from_slice(&unpack(&index, None)?).context("the package index is invalid")?;
        Ok(Some(Package {
            manifest,
            path: path.to_owned(),
            start: position - len,
            len: len + TRAILER as u64,
        }))
    }

    /// The file that contains the package.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Number of bytes in front of the package, that is the size of the bare runtime.
    pub fn runtime_len(&self) -> u64 {
        self.start
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.manifest.groups.is_empty()
    }

    /// Prepares reading some files of one group. They must be read in ascending order of their offsets;
    /// blocks that contain none of them are not even unpacked.
    pub fn read_group(&self, group: usize, wanted: &[&Data]) -> Result<GroupReader> {
        let blocks = &self.manifest.groups.get(group).context(Damaged)?.blocks;
        let mut start = 0;
        let (mut needed, mut starts) = (Vec::new(), VecDeque::new());
        for block in blocks {
            ensure!(block.size <= MAX_BLOCK && block.unpacked <= MAX_BLOCK, Damaged);
            let end = start + block.unpacked;
            if wanted.iter().any(|d| d.size > 0 && d.offset < end && d.offset.saturating_add(d.size) > start)
            {
                needed.push(*block);
                starts.push_back(start);
            }
            start = end;
        }
        let stream = BlockStream::start(&self.path, self.start, needed);
        Ok(GroupReader { stream, starts, start: 0, current: Vec::new() })
    }

    /// Reads a single small item such as the icon.
    pub fn read(&self, data: &Data) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(data.size.min(MAX_BLOCK) as usize);
        self.read_group(data.group, &[data])?.read(data, &mut |bytes| {
            out.extend_from_slice(bytes);
            Ok(())
        })?;
        Ok(out)
    }
}

/// Unpacked data of one group, delivered file by file.
pub struct GroupReader {
    stream: BlockStream,
    starts: VecDeque<u64>,
    start: u64,
    current: Vec<u8>,
}

impl GroupReader {
    /// Hands the contents of a file to `sink` piece by piece and verifies its checksum.
    pub fn read(&mut self, data: &Data, sink: &mut dyn FnMut(&[u8]) -> Result<()>) -> Result<()> {
        let (mut position, end) = (data.offset, data.offset.checked_add(data.size).context(Damaged)?);
        let mut hash = Sha256::new();
        while position < end {
            while position >= self.start + self.current.len() as u64 {
                self.start = self.starts.pop_front().context(Damaged)?;
                self.current = self.stream.next()?;
            }
            ensure!(position >= self.start, "files must be read in order");
            let from = (position - self.start) as usize;
            let to = self.current.len().min((end - self.start) as usize);
            hash.update(&self.current[from..to]);
            sink(&self.current[from..to])?;
            position = self.start + to as u64;
        }
        ensure!(hex(&hash.finalize()) == data.sha256, Damaged);
        Ok(())
    }
}

/// Unpacks blocks on several threads and returns them in order. Each thread works one block ahead, which
/// keeps the memory use predictable.
struct BlockStream {
    workers: Vec<Receiver<Result<Vec<u8>>>>,
    next: usize,
}

impl BlockStream {
    fn start(path: &Path, base: u64, blocks: Vec<Block>) -> Self {
        let cores = thread::available_parallelism().map_or(1, usize::from);
        let threads = cores.min(4).min(blocks.len());
        let (path, blocks) = (Arc::new(path.to_owned()), Arc::new(blocks));
        let workers = (0..threads)
            .map(|worker| {
                let (path, blocks) = (path.clone(), blocks.clone());
                let (sender, receiver) = sync_channel(0);
                thread::spawn(move || {
                    let mut file = File::open(&*path);
                    for block in blocks.iter().skip(worker).step_by(threads) {
                        let result = match &mut file {
                            Ok(file) => read_block(file, base, block),
                            Err(e) => Err(anyhow!("cannot open {}: {e}", path.display())),
                        };
                        let failed = result.is_err();
                        if sender.send(result).is_err() || failed {
                            return;
                        }
                    }
                });
                receiver
            })
            .collect();
        BlockStream { workers, next: 0 }
    }

    fn next(&mut self) -> Result<Vec<u8>> {
        ensure!(!self.workers.is_empty(), Damaged);
        let worker = self.next % self.workers.len();
        self.next += 1;
        self.workers[worker].recv().map_err(|_| Damaged)?
    }
}

fn read_block(file: &mut File, base: u64, block: &Block) -> Result<Vec<u8>> {
    file.seek(SeekFrom::Start(base + block.offset))?;
    let mut packed = vec![0; usize::try_from(block.size)?];
    file.read_exact(&mut packed).map_err(|_| Damaged)?;
    unpack(&packed, Some(block.unpacked))
}

/// Unpacks something that was compressed on its own. If its size is not known, it must at least not be huge.
pub fn unpack(packed: &[u8], expected: Option<u64>) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(expected.unwrap_or(0) as usize);
    let limit = expected.unwrap_or(MAX_INDEX);
    lzma_rust2::XzReader::new(packed, false).take(limit + 1).read_to_end(&mut out).map_err(|_| Damaged)?;
    if out.len() as u64 > limit || expected.is_some_and(|e| e != out.len() as u64) {
        bail!(Damaged);
    }
    Ok(out)
}

/// Finds the trailer at the end of the file or, for signed Windows programs, in front of the signature.
///
/// In a signed program, no other place counts. A signature covers the whole file except for itself, so it
/// stays valid when somebody adds another package to its end.
fn find_trailer(file: &mut File) -> Result<Option<(u64, [u8; TRAILER])>> {
    let ends: Vec<u64> = match signature_position(file) {
        // It starts at a multiple of eight, so a few padding bytes may precede it.
        Some(signature) => (0..8).filter_map(|padding| signature.checked_sub(padding)).collect(),
        None => vec![file.seek(SeekFrom::End(0))?],
    };
    for end in ends {
        let Some(position) = end.checked_sub(TRAILER as u64) else { continue };
        let mut trailer = [0; TRAILER];
        file.seek(SeekFrom::Start(position))?;
        // Of an incomplete download, the end may be missing.
        if file.read_exact(&mut trailer).is_ok() && trailer[..8] == MAGIC {
            return Ok(Some((position, trailer)));
        }
    }
    Ok(None)
}

/// Start of the signature in a Windows program, if the file is one and is signed.
fn signature_position(file: &mut File) -> Option<u64> {
    let mut head = Vec::new();
    file.seek(SeekFrom::Start(0)).ok()?;
    file.take(4096).read_to_end(&mut head).ok()?;
    let (_, directory) = signed_fields(&head)?;
    let position = u32::from_le_bytes(head[directory..directory + 4].try_into().ok()?);
    Some(u64::from(position)).filter(|p| *p > 0)
}

/// The two places in the head of a program for Windows that change when it is signed: its checksum (4 bytes)
/// and where the signature is (8 bytes).
pub fn signed_fields(head: &[u8]) -> Option<(usize, usize)> {
    let pe = u32::from_le_bytes(head.get(60..64)?.try_into().ok()?) as usize;
    if !head.starts_with(b"MZ") || head.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    // The list of data directories starts later in 64-bit programs.
    let directories = pe + 24 + if head.get(pe + 24..pe + 26)? == [0x0b, 0x02] { 112 } else { 96 };
    let directory = directories + 4 * 8;
    (head.len() >= directory + 8).then_some((pe + 24 + 64, directory))
}

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Checksum of a file on disk, in the same notation as [`Data::sha256`].
pub fn file_hash(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 128 << 10];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hex(&hash.finalize())),
            n => hash.update(&buffer[..n]),
        }
    }
}
