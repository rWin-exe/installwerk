//! Writes TAR archives in which everything belongs to the administrator.

use super::{DATE, Node, copy, size_of_node};
use crate::diagnostic::say;
use anyhow::{Result, ensure};
use std::io::Write;

/// How an archive says what does not fit into the head of an entry, such as a long name.
#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    Gnu,
    /// The way of the standard, which also allows further details.
    Posix,
}

pub struct Tar<W: Write> {
    out: W,
    style: Style,
    /// The group of the administrator, which has another name on FreeBSD.
    group: &'static str,
    /// More about the next entry.
    details: Vec<(&'static str, String)>,
}

impl<W: Write> Tar<W> {
    pub fn new(out: W) -> Self {
        Tar { out, style: Style::Gnu, group: "root", details: Vec::new() }
    }

    pub fn style(self, style: Style) -> Self {
        Tar { style, ..self }
    }

    pub fn group(self, group: &'static str) -> Self {
        Tar { group, ..self }
    }

    /// Says something about the next entry. Only possible in the way of the standard.
    pub fn detail(&mut self, name: &'static str, value: String) {
        self.details.push((name, value));
    }

    pub fn add(&mut self, path: &str, node: &Node, progress: &mut dyn FnMut(u64)) -> Result<()> {
        match node {
            Node::Folder => self.head(&format!("{path}/"), b'5', 0o755, 0, ""),
            Node::Link(target) => self.head(path, b'2', 0o777, 0, target),
            Node::File { content, executable } => {
                let size = size_of_node(node);
                self.head(path, b'0', if *executable { 0o755 } else { 0o644 }, size, "")?;
                let mut written = 0;
                copy(content, &mut |part| {
                    written += part.len() as u64;
                    progress(part.len() as u64);
                    Ok(self.out.write_all(part)?)
                })?;
                ensure!(written == size, say!("{} was changed while it was being read", path));
                self.pad(size)
            }
        }
    }

    pub fn text(&mut self, path: &str, text: &str, executable: bool) -> Result<()> {
        self.head(path, b'0', if executable { 0o755 } else { 0o644 }, text.len() as u64, "")?;
        self.out.write_all(text.as_bytes())?;
        self.pad(text.len() as u64)
    }

    fn pad(&mut self, size: u64) -> Result<()> {
        let rest = (512 - size % 512) % 512;
        Ok(self.out.write_all(&vec![0; rest as usize])?)
    }

    fn head(&mut self, path: &str, kind: u8, mode: u32, size: u64, link: &str) -> Result<()> {
        ensure!(size < 8 << 30, say!("{} is too large for a package", path));
        // Longer names are announced by an entry of their own.
        for (text, kind, name) in [(path, b'L', "path"), (link, b'K', "linkpath")] {
            if text.len() > 100 && self.style == Style::Posix {
                self.detail(name, text.to_owned());
            } else if text.len() > 100 {
                self.head("././@LongLink", kind, 0o644, text.len() as u64 + 1, "")?;
                self.out.write_all(text.as_bytes())?;
                self.out.write_all(&[0])?;
                self.pad(text.len() as u64 + 1)?;
            }
        }
        let details: String = std::mem::take(&mut self.details).iter().map(|(k, v)| detail(k, v)).collect();
        if !details.is_empty() {
            self.head("././@PaxHeader", b'x', 0o644, details.len() as u64, "")?;
            self.out.write_all(details.as_bytes())?;
            self.pad(details.len() as u64)?;
        }
        let mut head = [0u8; 512];
        let mut put = |at: usize, text: &[u8]| head[at..at + text.len()].copy_from_slice(text);
        put(0, &path.as_bytes()[..path.len().min(100)]);
        put(100, format!("{mode:07o}\0{:07o}\0{:07o}\0{size:011o}\0{DATE:011o}\0        ", 0, 0).as_bytes());
        put(156, &[kind]);
        put(157, &link.as_bytes()[..link.len().min(100)]);
        put(257, b"ustar  \0root");
        put(297, self.group.as_bytes());
        let sum: u32 = head.iter().map(|b| u32::from(*b)).sum();
        head[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        Ok(self.out.write_all(&head)?)
    }

    pub fn finish(mut self) -> Result<W> {
        self.out.write_all(&[0; 1024])?;
        Ok(self.out)
    }

    /// Without the end, because another archive follows.
    pub fn open_end(self) -> W {
        self.out
    }
}

/// A line that starts with its own length.
fn detail(name: &str, value: &str) -> String {
    let rest = format!(" {name}={value}\n");
    let digits = |length: usize| rest.len() + length.to_string().len();
    // One digit more can make the number itself longer.
    let length = digits(digits(rest.len()));
    format!("{length}{rest}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_know_their_length() {
        assert_eq!(detail("path", "a"), "9 path=a\n");
        for length in 80..110 {
            let line = detail("path", &"x".repeat(length));
            assert_eq!(line.split(' ').next().unwrap().parse::<usize>().unwrap(), line.len());
        }
    }
}
