//! Writes ZIP archives that keep the rights of programs. The result depends only on the contents.
//!
//! The format is old, so its numbers have 16 or 32 bits. Where one of them is not enough, the highest possible value
//! stands there, and the real one follows in an extension that all common programs know (ZIP64).

use anyhow::Result;
use miniz_oxide::deflate::compress_to_vec;
use std::io::Write;

/// 1 January 2026: a fixed date, because equal input has to give equal output.
const DATE: u16 = (2026 - 1980) << 9 | 1 << 5 | 1;

pub struct Zip<W: Write> {
    out: W,
    position: u64,
    /// The table of contents, which comes last.
    directory: Vec<u8>,
    count: u64,
}

/// A number for a field with 32 bits.
fn short(number: u64) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

/// The extension for numbers that have no room in their fields.
fn extension(numbers: &[u64]) -> Vec<u8> {
    if numbers.is_empty() {
        return Vec::new();
    }
    let head = [1, numbers.len() as u16 * 8];
    let numbers = numbers.iter().flat_map(|n| n.to_le_bytes());
    head.iter().flat_map(|n| n.to_le_bytes()).chain(numbers).collect()
}

impl<W: Write> Zip<W> {
    pub fn new(out: W) -> Self {
        Zip { out, position: 0, directory: Vec::new(), count: 0 }
    }

    /// Adds a file. Data that is compressed already is stored as it is.
    pub fn file(&mut self, name: &str, data: &[u8], executable: bool) -> Result<()> {
        let packed = compress_to_vec(data, 8);
        let mode = if executable { 0o100_755 } else { 0o100_644 };
        if packed.len() < data.len() {
            self.entry(name, 8, &packed, crc32fast::hash(data), data.len(), mode)
        } else {
            self.entry(name, 0, data, crc32fast::hash(data), data.len(), mode)
        }
    }

    pub fn folder(&mut self, name: &str) -> Result<()> {
        self.entry(&format!("{name}/"), 0, &[], 0, 0, 0o040_755)
    }

    pub fn link(&mut self, name: &str, target: &str) -> Result<()> {
        self.entry(name, 0, target.as_bytes(), crc32fast::hash(target.as_bytes()), target.len(), 0o120_777)
    }

    fn entry(
        &mut self,
        name: &str,
        method: u16,
        data: &[u8],
        crc: u32,
        size: usize,
        mode: u32,
    ) -> Result<()> {
        let (packed, size) = (data.len() as u64, size as u64);
        // Both sizes or none of them: whoever unpacks an entry without the table of contents needs them together.
        let mut long = if short(packed.max(size)) == u32::MAX { vec![size, packed] } else { Vec::new() };
        let sizes = [packed, size].map(|n| if long.is_empty() { n as u32 } else { u32::MAX });
        let extra = extension(&long);
        if short(self.position) == u32::MAX {
            long.push(self.position);
        }
        let more = extension(&long);
        // The version that is needed to unpack it, and names in UTF-8.
        let version = |extended: bool| if extended { 45u16 } else { 20 };
        let common = |extra: &[u8]| {
            let mut out = Vec::new();
            for value in [version(!extra.is_empty()), 1 << 11, method, 0, DATE] {
                out.extend(value.to_le_bytes());
            }
            for value in [crc, sizes[0], sizes[1]] {
                out.extend(value.to_le_bytes());
            }
            out.extend((name.len() as u16).to_le_bytes());
            out.extend((extra.len() as u16).to_le_bytes());
            out
        };

        let head = [b"PK\x03\x04", &common(&extra)[..], name.as_bytes(), &extra].concat();
        self.out.write_all(&head)?;
        self.out.write_all(data)?;

        // "Made by Unix" makes programs look for the rights.
        self.directory.extend(b"PK\x01\x02");
        self.directory.extend((3u16 << 8 | version(!more.is_empty())).to_le_bytes());
        self.directory.extend(common(&more));
        self.directory.extend([0; 6]);
        let folder_flag = u32::from(name.ends_with('/')) << 4;
        self.directory.extend((mode << 16 | folder_flag).to_le_bytes());
        self.directory.extend(short(self.position).to_le_bytes());
        self.directory.extend(name.as_bytes());
        self.directory.extend(more);
        self.position += (head.len() + data.len()) as u64;
        self.count += 1;
        Ok(())
    }

    pub fn finish(mut self) -> Result<W> {
        self.out.write_all(&self.directory)?;
        let (start, size) = (self.position, self.directory.len() as u64);
        let count = u16::try_from(self.count).unwrap_or(u16::MAX);
        let mut end = Vec::new();
        if count == u16::MAX || short(start.max(size)) == u32::MAX {
            end.extend(b"PK\x06\x06");
            end.extend(44u64.to_le_bytes());
            end.extend([3 << 8 | 45u16, 45].iter().flat_map(|n| n.to_le_bytes()));
            end.extend([0; 8]);
            end.extend([self.count, self.count, size, start].iter().flat_map(|n| n.to_le_bytes()));
            // Where this part begins, and that there is only one file.
            end.extend(b"PK\x06\x07\0\0\0\0");
            end.extend((start + size).to_le_bytes());
            end.extend(1u32.to_le_bytes());
        }
        end.extend(b"PK\x05\x06\0\0\0\0");
        end.extend([count, count].iter().flat_map(|n| n.to_le_bytes()));
        end.extend([short(size), short(start)].iter().flat_map(|n| n.to_le_bytes()));
        end.extend([0; 2]);
        self.out.write_all(&end)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// The names of all files, if another program finds no mistakes.
    fn read(path: &std::path::Path) -> Option<Vec<String>> {
        let script = "import sys, zipfile; z = zipfile.ZipFile(sys.argv[1]); assert z.testzip() is None; \
                      print('\\n'.join(z.namelist()))";
        let out = std::process::Command::new("python3").args(["-c", script]).arg(path).output().ok()?;
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        Some(String::from_utf8(out.stdout).unwrap().lines().map(str::to_owned).collect())
    }

    #[test]
    fn archives_can_be_larger_than_the_old_format_allows() {
        use std::{fs::File, io::Seek};
        let dir = tempfile::tempdir().unwrap();
        // Pretend that there is a lot of data already. The gap in the file needs no space on the disk.
        let path = dir.path().join("large.zip");
        let mut out = File::create(&path).unwrap();
        out.seek(std::io::SeekFrom::Start(5 << 30)).unwrap();
        let mut zip = Zip { position: 5 << 30, ..Zip::new(out) };
        zip.file("one.txt", b"one", false).unwrap();
        zip.file("two.txt", &[2; 1000], false).unwrap();
        zip.finish().unwrap();
        assert!(read(&path).is_none_or(|names| names == ["one.txt", "two.txt"]));

        let path = dir.path().join("many.zip");
        let mut zip = Zip::new(std::io::BufWriter::new(File::create(&path).unwrap()));
        for i in 0..70_000 {
            zip.file(&i.to_string(), b"", false).unwrap();
        }
        zip.finish().unwrap();
        assert!(read(&path).is_none_or(|names| names.len() == 70_000));
    }

    /// Other programs have to be able to read it, so one of them is the judge.
    #[test]
    fn other_programs_can_read_it() {
        use std::{fs, os::unix::fs::PermissionsExt, process::Command};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.zip");
        let mut zip = Zip::new(fs::File::create(&path).unwrap());
        zip.folder("Ordner").unwrap();
        zip.file("Ordner/programm", &[7; 10_000], true).unwrap();
        zip.file("Ordner/grüße.txt", b"hallo", false).unwrap();
        zip.link("Ordner/link", "programm").unwrap();
        zip.finish().unwrap();
        let script = "import sys, zipfile; z = zipfile.ZipFile(sys.argv[1]); assert z.testzip() is None; \
                      print([(i.filename, oct(i.external_attr >> 16)) for i in z.infolist()])";
        let Ok(out) = Command::new("python3").args(["-c", script]).arg(&path).output() else { return };
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("('Ordner/grüße.txt', '0o100644')"), "{text}{out:?}");
        assert!(text.contains("('Ordner/programm', '0o100755')"), "{text}");
        if Command::new("unzip")
            .arg("-q")
            .arg(&path)
            .current_dir(dir.path())
            .status()
            .is_ok_and(|s| s.success())
        {
            let mode = fs::metadata(dir.path().join("Ordner/programm")).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
            assert_eq!(fs::read_link(dir.path().join("Ordner/link")).unwrap().to_str(), Some("programm"));
        }
    }
}
