//! Creating packages.

use super::{FORMAT, MAGIC, TRAILER, file_hash, hex};
use crate::manifest::{Block, Data, Group, Manifest};
use anyhow::{Context, Result, ensure};
use lzma_rust2::{CheckType, FilterType, XzOptions, XzWriter};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Write},
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// For trying things out: builds quickly.
    Fast,
    /// For publishing: small download.
    Small,
}

/// One file to be packed.
#[derive(Clone, Debug)]
pub struct Source {
    /// Only used to put similar files next to each other, which makes the result smaller.
    pub name: String,
    pub content: Content,
}

#[derive(Clone, Debug)]
pub enum Content {
    File(PathBuf),
    Bytes(Vec<u8>),
}

impl Content {
    fn open(&self) -> Result<Box<dyn Read + '_>> {
        Ok(match self {
            Content::File(path) => {
                Box::new(File::open(path).with_context(|| format!("cannot read {}", path.display()))?)
            }
            Content::Bytes(bytes) => Box::new(&bytes[..]),
        })
    }

    fn inspect(&self) -> Result<Inspected> {
        let mut head = Vec::new();
        self.open()?.take(4096).read_to_end(&mut head)?;
        let (size, sha256) = match self {
            Content::File(path) => {
                let context = || format!("cannot read {}", path.display());
                let size = path.metadata().with_context(context)?.len();
                (size, file_hash(path).with_context(context)?)
            }
            Content::Bytes(bytes) => (bytes.len() as u64, hex(&Sha256::digest(bytes))),
        };
        Ok(Inspected { size, sha256, code: Code::detect(&head) })
    }
}

struct Inspected {
    size: u64,
    sha256: String,
    code: Code,
}

/// Machine code gets smaller when jump targets are rewritten first; that depends on the processor.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Code {
    X64,
    Arm64,
    None,
}

impl Code {
    fn detect(head: &[u8]) -> Code {
        let at = |i: usize| head.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        let machine = if head.starts_with(b"MZ") {
            let pe = head.get(60..64).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap())) as usize;
            match at(pe.saturating_add(4).min(1 << 20)) {
                0x8664 => 1,
                0xaa64 => 2,
                _ => 0,
            }
        } else if head.starts_with(b"\x7fELF") {
            match at(18) {
                62 => 1,
                183 => 2,
                _ => 0,
            }
        } else if head.starts_with(&[0xcf, 0xfa, 0xed, 0xfe]) {
            match at(4) {
                7 => 1,
                12 => 2,
                _ => 0,
            }
        } else {
            0
        };
        [Code::None, Code::X64, Code::Arm64][machine]
    }
}

/// Writes a package behind whatever is already in `out`.
pub struct Writer<W: Write> {
    out: W,
    written: u64,
    level: Level,
    block: usize,
    groups: Vec<Group>,
}

impl<W: Write> Writer<W> {
    pub fn new(out: W, level: Level) -> Self {
        Writer { out, written: 0, level, block: 16 << 20, groups: Vec::new() }
    }

    /// Compresses files that belong together. The result has the same order as `sources`.
    /// `progress` receives the number of bytes finished since the last call.
    pub fn add_group(&mut self, sources: &[Source], progress: &mut dyn FnMut(u64)) -> Result<Vec<Data>> {
        let inspected = parallel(sources.len(), &|i| sources[i].content.inspect())?;

        let mut order: Vec<usize> = (0..sources.len()).collect();
        order.sort_by_cached_key(|&i| {
            let name = sources[i].name.rsplit('/').next().unwrap_or_default().to_lowercase();
            let extension = name.rsplit_once('.').map_or("", |(_, e)| e).to_owned();
            (inspected[i].code, extension, name, sources[i].name.clone())
        });

        // Identical files are stored once.
        let mut known: HashMap<&str, u64> = HashMap::new();
        let mut offsets = vec![0; sources.len()];
        let mut unique = Vec::new();
        let mut total = 0;
        for i in order {
            let file = &inspected[i];
            offsets[i] = *known.entry(&file.sha256).or_insert_with(|| {
                unique.push(i);
                total += file.size;
                total - file.size
            });
        }

        let mut group = Group::default();
        let mut pending: Vec<(Code, Vec<u8>)> = Vec::new();
        let batch = threads();
        for i in unique {
            let file = &inspected[i];
            let mut reader = sources[i].content.open()?;
            let mut left = file.size;
            let mut hash = Sha256::new();
            while left > 0 {
                if !pending.last().is_some_and(|(code, b)| *code == file.code && b.len() < self.block) {
                    if pending.len() == batch {
                        self.flush(&mut pending, &mut group, progress)?;
                    }
                    pending.push((file.code, Vec::new()));
                }
                let (_, block) = pending.last_mut().expect("just added");
                let old = block.len();
                let part = left.min((self.block - old) as u64);
                let read = reader.by_ref().take(part).read_to_end(block)?;
                ensure!(read as u64 == part, "{} changed during the build", sources[i].name);
                hash.update(&block[old..]);
                left -= part;
            }
            ensure!(hex(&hash.finalize()) == file.sha256, "{} changed during the build", sources[i].name);
        }
        self.flush(&mut pending, &mut group, progress)?;

        let index = self.groups.len();
        self.groups.push(group);
        Ok(inspected
            .into_iter()
            .zip(offsets)
            .map(|(f, offset)| Data { group: index, offset, size: f.size, sha256: f.sha256 })
            .collect())
    }

    fn flush(
        &mut self,
        pending: &mut Vec<(Code, Vec<u8>)>,
        group: &mut Group,
        progress: &mut dyn FnMut(u64),
    ) -> Result<()> {
        let blocks = std::mem::take(pending);
        for (packed, (_, raw)) in
            parallel(blocks.len(), &|i| pack(&blocks[i].1, blocks[i].0, self.level))?.into_iter().zip(&blocks)
        {
            self.out.write_all(&packed)?;
            let (offset, size, unpacked) = (self.written, packed.len() as u64, raw.len() as u64);
            group.blocks.push(Block { offset, size, unpacked });
            self.written += size;
            progress(unpacked);
        }
        Ok(())
    }

    /// Adds index and trailer. The groups are entered into the manifest here.
    pub fn finish(mut self, mut manifest: Manifest) -> Result<W> {
        manifest.groups = self.groups;
        let index = pack(&serde_json::to_vec(&manifest)?, Code::None, Level::Small)?;
        self.out.write_all(&index)?;
        let mut trailer = [0; TRAILER];
        trailer[..8].copy_from_slice(&MAGIC);
        trailer[8..12].copy_from_slice(&FORMAT.to_le_bytes());
        trailer[16..24].copy_from_slice(&(self.written + index.len() as u64).to_le_bytes());
        trailer[24..32].copy_from_slice(&(index.len() as u64).to_le_bytes());
        trailer[32..].copy_from_slice(&Sha256::digest(&index));
        self.out.write_all(&trailer)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

fn pack(raw: &[u8], code: Code, level: Level) -> Result<Vec<u8>> {
    let mut options = XzOptions::with_preset(if level == Level::Fast { 1 } else { 6 });
    if level == Level::Small {
        options.lzma_options.dict_size = (raw.len() as u32).clamp(64 << 10, 16 << 20);
    }
    options.set_check_sum_type(CheckType::Crc32);
    match code {
        Code::X64 => options.prepend_pre_filter(FilterType::BcjX86, 0),
        Code::Arm64 => options.prepend_pre_filter(FilterType::BcjArm64, 0),
        Code::None => {}
    }
    let mut writer = XzWriter::new(Vec::with_capacity(raw.len() / 3), options)?;
    writer.write_all(raw)?;
    Ok(writer.finish()?)
}

/// Every thread needs up to 200 MB while compressing, so their number is limited.
fn threads() -> usize {
    thread::available_parallelism().map_or(1, usize::from).min(8)
}

/// Runs `job` for `0..count` on several threads and returns the results in order.
fn parallel<T: Send>(count: usize, job: &(dyn Fn(usize) -> Result<T> + Sync)) -> Result<Vec<T>> {
    let next = AtomicUsize::new(0);
    let results = Mutex::new((0..count).map(|_| None).collect::<Vec<Option<Result<T>>>>());
    thread::scope(|scope| {
        for _ in 0..threads().min(count) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= count {
                        return;
                    }
                    let result = job(i);
                    results.lock().unwrap()[i] = Some(result);
                }
            });
        }
    });
    results.into_inner().unwrap().into_iter().map(|r| r.expect("every job ran")).collect()
}

#[cfg(test)]
mod tests {
    use super::super::Package;
    use super::*;
    use std::path::Path;

    /// Data that is neither trivial nor random, different for every seed.
    fn sample(seed: u32, len: usize) -> Vec<u8> {
        let mut x = seed.wrapping_mul(2_654_435_761) | 1;
        (0..len)
            .map(|i| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                if i % 7 < 4 { (i / 64) as u8 } else { x as u8 }
            })
            .collect()
    }

    fn build(path: &Path, block: usize, files: &[(&str, Vec<u8>)]) -> Vec<Data> {
        let mut out = File::create(path).unwrap();
        out.write_all(b"the runtime comes first").unwrap();
        let mut writer = Writer::new(out, Level::Fast);
        writer.block = block;
        let sources: Vec<Source> = files
            .iter()
            .map(|(name, bytes)| Source { name: name.to_string(), content: Content::Bytes(bytes.clone()) })
            .collect();
        let data = writer.add_group(&sources, &mut |_| {}).unwrap();
        let mut manifest = Manifest::default();
        manifest.app.name = "Notes".into();
        writer.finish(manifest).unwrap();
        data
    }

    #[test]
    fn returns_what_was_packed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("setup");
        let files = [
            ("big.bin", sample(1, 300_000)),
            ("empty", vec![]),
            ("small.txt", b"hello".to_vec()),
            ("copy/of/big.bin", sample(1, 300_000)),
            ("other.bin", sample(2, 70_000)),
        ];
        let data = build(&path, 64 << 10, &files);
        assert_eq!(data[0].offset, data[3].offset, "identical files are stored once");

        let package = Package::open(&path).unwrap().unwrap();
        assert_eq!(package.manifest.app.name, "Notes");
        assert_eq!(package.runtime_len(), 23);
        assert_eq!(package.runtime_len() + package.len(), path.metadata().unwrap().len());
        for (d, (name, bytes)) in data.iter().zip(&files) {
            assert_eq!(&package.read(d).unwrap(), bytes, "{name}");
        }

        // All files in one pass, sorted by position.
        let mut order: Vec<usize> = (0..files.len()).collect();
        order.sort_by_key(|&i| data[i].offset);
        order.dedup_by_key(|&mut i| data[i].offset);
        let wanted: Vec<&Data> = order.iter().map(|&i| &data[i]).collect();
        let mut reader = package.read_group(0, &wanted).unwrap();
        for i in order {
            let mut out = Vec::new();
            reader
                .read(&data[i], &mut |b| {
                    out.extend_from_slice(b);
                    Ok(())
                })
                .unwrap();
            assert_eq!(out.len(), files[i].1.len());
        }
    }

    #[test]
    fn is_found_in_front_of_a_windows_signature() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("setup.exe");
        // The smallest file that looks like a 64-bit Windows program.
        let mut exe = vec![0; 512];
        exe[..2].copy_from_slice(b"MZ");
        exe[60..64].copy_from_slice(&128u32.to_le_bytes());
        exe[128..132].copy_from_slice(b"PE\0\0");
        exe[152..154].copy_from_slice(&[0x0b, 0x02]);
        let mut writer = Writer::new(exe, Level::Fast);
        let source = Source { name: "a".into(), content: Content::Bytes(b"hello".to_vec()) };
        let data = writer.add_group(&[source], &mut |_| {}).unwrap();
        let mut signed = writer.finish(Manifest::default()).unwrap();
        while !signed.len().is_multiple_of(8) {
            signed.push(0);
        }
        let position = signed.len() as u32;
        signed[128 + 24 + 112 + 32..][..4].copy_from_slice(&position.to_le_bytes());
        signed.extend([0xab; 1000]);
        std::fs::write(&path, &signed).unwrap();
        let package = Package::open(&path).unwrap().expect("found despite the signature");
        assert_eq!(package.read(&data[0]).unwrap(), b"hello");

        // A signature stays valid when somebody adds something to its end, so nothing there may count.
        let mut foreign = Writer::new(signed, Level::Fast);
        let source = Source { name: "a".into(), content: Content::Bytes(b"evil!".to_vec()) };
        foreign.add_group(&[source], &mut |_| {}).unwrap();
        let mut manifest = Manifest::default();
        manifest.app.name = "Foreign".into();
        std::fs::write(&path, foreign.finish(manifest).unwrap()).unwrap();
        let package = Package::open(&path).unwrap().expect("still the genuine one");
        assert_eq!(package.manifest.app.name, "");
        assert_eq!(package.read(&data[0]).unwrap(), b"hello");
    }

    #[test]
    fn impossible_sizes_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("setup");
        let data = build(&path, 64 << 10, &[("a", sample(1, 1000))]);
        let mut package = Package::open(&path).unwrap().unwrap();
        package.manifest.groups[0].blocks[0].unpacked = u64::MAX / 2;
        let huge = Data { size: u64::MAX / 2, ..data[0].clone() };
        assert!(package.read(&huge).unwrap_err().is::<crate::container::Damaged>());
        let beyond = Data { offset: u64::MAX, ..data[0].clone() };
        assert!(package.read(&beyond).is_err());
    }

    #[test]
    fn notices_damage() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("setup");
        let data = build(&path, 64 << 10, &[("a.bin", sample(3, 200_000))]);
        let good = std::fs::read(&path).unwrap();

        // One flipped bit somewhere in the data, the index or the trailer.
        for position in [1000, good.len() - 100, good.len() - 10] {
            let mut bad = good.clone();
            bad[position] ^= 4;
            std::fs::write(&path, bad).unwrap();
            let result = Package::open(&path).and_then(|p| p.unwrap().read(&data[0]));
            assert!(result.is_err(), "damage at {position} was not noticed");
        }
        // A download that stopped early has no trailer.
        std::fs::write(&path, &good[..good.len() - 1]).unwrap();
        assert!(Package::open(&path).unwrap().is_none());
    }

    #[test]
    fn same_input_gives_same_output() {
        let dir = tempfile::tempdir().unwrap();
        let files = [("b.txt", sample(5, 90_000)), ("a.txt", sample(6, 90_000))];
        let (one, two) = (dir.path().join("1"), dir.path().join("2"));
        build(&one, 32 << 10, &files);
        build(&two, 32 << 10, &files);
        assert_eq!(std::fs::read(one).unwrap(), std::fs::read(two).unwrap());
    }
}
