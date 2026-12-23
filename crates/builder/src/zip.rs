//! Writes ZIP archives that keep the rights of programs. The result depends only on the contents.

use anyhow::{Result, ensure};
use miniz_oxide::deflate::compress_to_vec;
use std::io::Write;

/// 1 January 2026: a fixed date, because equal input has to give equal output.
const DATE: u16 = (2026 - 1980) << 9 | 1 << 5 | 1;

pub struct Zip<W: Write> {
    out: W,
    position: u64,
    /// The table of contents, which comes last.
    directory: Vec<u8>,
    count: u16,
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
        let position = u32::try_from(self.position);
        ensure!(
            position.is_ok() && u32::try_from(size).is_ok() && self.count < u16::MAX,
            "the archive is too large for the ZIP format"
        );
        // Version 2.0, names in UTF-8.
        let mut common = Vec::new();
        for value in [20, 1 << 11, method, 0, DATE] {
            common.extend(value.to_le_bytes());
        }
        for value in [crc, data.len() as u32, size as u32] {
            common.extend(value.to_le_bytes());
        }
        common.extend((name.len() as u16).to_le_bytes());
        common.extend(0u16.to_le_bytes());

        let mut head = b"PK\x03\x04".to_vec();
        head.extend(&common);
        head.extend(name.as_bytes());
        self.out.write_all(&head)?;
        self.out.write_all(data)?;

        // "Made by Unix" makes programs look for the rights.
        self.directory.extend(b"PK\x01\x02");
        self.directory.extend((3u16 << 8 | 20).to_le_bytes());
        self.directory.extend(&common);
        self.directory.extend([0; 6]);
        let folder_flag = u32::from(name.ends_with('/')) << 4;
        self.directory.extend((mode << 16 | folder_flag).to_le_bytes());
        self.directory.extend(position.unwrap_or(0).to_le_bytes());
        self.directory.extend(name.as_bytes());
        self.position += (head.len() + data.len()) as u64;
        self.count += 1;
        Ok(())
    }

    pub fn finish(mut self) -> Result<W> {
        let position = u32::try_from(self.position)?;
        self.out.write_all(&self.directory)?;
        let mut end = b"PK\x05\x06\0\0\0\0".to_vec();
        end.extend(self.count.to_le_bytes());
        end.extend(self.count.to_le_bytes());
        end.extend((self.directory.len() as u32).to_le_bytes());
        end.extend(position.to_le_bytes());
        end.extend([0; 2]);
        self.out.write_all(&end)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Other programs have to be able to read it, so one of them is the judge.
    #[cfg(target_os = "linux")]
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
