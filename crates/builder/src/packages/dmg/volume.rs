//! Writes a volume in the file system of the Mac: read-only, without gaps and in one go. The variant that
//! tells capital from small letters needs no table of all letters of the world.

use crate::packages::{DATE, Node, Tree, copy, size_of_node};
use anyhow::{Context, Result, ensure};
use std::{collections::BTreeMap, io::Write};
use unicode_normalization::UnicodeNormalization;

/// Icon of the volume itself.
pub const ICON: &str = ".VolumeIcon.icns";

/// A block of the disk and a node of the catalogue are equally large.
const BLOCK: usize = 4096;
/// Times are counted from 1904 on.
pub const TIME: u32 = DATE + 2_082_844_800;
/// Shown as belonging to whoever looks at it.
const NOBODY: u32 = 99;

pub struct Item<'a> {
    pub path: &'a str,
    pub id: u32,
    parent: u32,
    name: Vec<u16>,
    node: &'a Node,
    size: u64,
    files: u32,
    folders: u32,
}

/// All files and folders with their numbers. They only depend on the paths.
pub fn items(tree: &Tree) -> Result<Vec<Item<'_>>> {
    let mut ids = BTreeMap::from([("", 2u32)]);
    let mut items = Vec::new();
    for (path, node) in &tree.nodes {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let name = letters(name);
        ensure!(name.len() < 256, "the name of {path} is too long for macOS");
        let id = 16 + items.len() as u32;
        ids.insert(path, id);
        let parent = *ids.get(folder).context("a folder is missing")?;
        let size = if let Node::Link(target) = node { target.len() as u64 } else { size_of_node(node) };
        items.push(Item { path, id, parent, name, node, size, files: 0, folders: 0 });
    }
    for i in 0..items.len() {
        let is_folder = matches!(items[i].node, Node::Folder);
        if let Some(position) = items[i].parent.checked_sub(16) {
            let parent = &mut items[position as usize];
            if is_folder { parent.folders += 1 } else { parent.files += 1 }
        }
    }
    Ok(items)
}

/// Accents are letters of their own, and a slash is stored as colon the other way round.
fn letters(name: &str) -> Vec<u16> {
    let mut out = String::new();
    for c in name.chars() {
        match c {
            ':' => out.push('/'),
            '\u{2000}'..='\u{2fff}' | '\u{f900}'..='\u{faff}' | '\u{2f800}'..='\u{2faff}' => out.push(c),
            c => out.extend(std::iter::once(c).nfd()),
        }
    }
    out.encode_utf16().collect()
}

pub fn write(out: &mut dyn Write, name: &str, tree: &Tree, step: &mut dyn FnMut(u64)) -> Result<()> {
    let items = items(tree)?;
    let name = letters(&name.chars().filter(|c| !c.is_control() && *c != ':').take(100).collect::<String>());
    let blocks = |bytes: u64| -> Result<u32> {
        u32::try_from(bytes.div_ceil(BLOCK as u64)).context("the files are too large for a disk image")
    };
    // Its size does not depend on where the files are.
    let catalog_blocks = blocks(catalog(&items, &name, 0)?.len() as u64)?;
    let mut data = 0u64;
    for item in &items {
        data += u64::from(blocks(item.size)?);
    }
    // One block each for the head, the unused list of further positions, and the end.
    let fixed = 3 + data + u64::from(catalog_blocks);
    let mut map = 1u64;
    while map * BLOCK as u64 * 8 < fixed + map {
        map += 1;
    }
    let total = u32::try_from(fixed + map).context("the files are too large for a disk image")?;
    let map = map as u32;
    let first_file = 2 + map + catalog_blocks;

    let head = head(&items, total, map, catalog_blocks);
    let mut first = vec![0; BLOCK];
    first[1024..1536].copy_from_slice(&head);
    out.write_all(&first)?;
    // Every block is in use.
    let mut used = vec![0u8; map as usize * BLOCK];
    for block in 0..total as usize {
        used[block / 8] |= 0x80 >> (block % 8);
    }
    out.write_all(&used)?;
    out.write_all(&tree_head(&TreeHead { nodes: 1, key: 10, attributes: 2, ..TreeHead::default() }))?;
    out.write_all(&catalog(&items, &name, first_file)?)?;
    for item in &items {
        match item.node {
            Node::Folder => {}
            Node::Link(target) => out.write_all(target.as_bytes())?,
            Node::File { content, .. } => {
                let mut written = 0;
                copy(content, &mut |part| {
                    written += part.len() as u64;
                    step(part.len() as u64);
                    Ok(out.write_all(part)?)
                })?;
                ensure!(written == item.size, "{} was changed while it was being read", item.path);
            }
        }
        let rest = item.size as usize % BLOCK;
        if rest > 0 {
            out.write_all(&vec![0; BLOCK - rest])?;
        }
    }
    let mut last = vec![0; BLOCK];
    last[BLOCK - 1024..BLOCK - 512].copy_from_slice(&head);
    Ok(out.write_all(&last)?)
}

/// Collects numbers in the byte order of the file system.
#[derive(Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn short(&mut self, values: &[u16]) -> &mut Self {
        self.0.extend(values.iter().flat_map(|v| v.to_be_bytes()));
        self
    }

    fn int(&mut self, values: &[u32]) -> &mut Self {
        self.0.extend(values.iter().flat_map(|v| v.to_be_bytes()));
        self
    }

    fn zeros(&mut self, count: usize) -> &mut Self {
        self.0.resize(self.0.len() + count, 0);
        self
    }

    /// Where the contents of a file are.
    fn fork(&mut self, size: u64, start: u32) -> &mut Self {
        let blocks = size.div_ceil(BLOCK as u64) as u32;
        self.0.extend(size.to_be_bytes());
        self.int(&[0, blocks, if blocks > 0 { start } else { 0 }, blocks]).zeros(56)
    }
}

fn head(items: &[Item], total: u32, map: u32, catalog: u32) -> Vec<u8> {
    let files = items.iter().filter(|i| !matches!(i.node, Node::Folder)).count() as u32;
    let mut out = Bytes(b"HX\0\x05".to_vec());
    // Cleanly closed, last used by macOS 10.
    out.int(&[1 << 8, u32::from_be_bytes(*b"10.0"), 0, TIME, TIME, 0, TIME]);
    out.int(&[files, items.len() as u32 - files, BLOCK as u32, total, 0, 0, 65536, 65536]);
    out.int(&[16 + items.len() as u32, 1, 0, 1]);
    // The root folder opens by itself.
    out.int(&[0, 0, 2, 0, 0, 0, crc32fast::hash(&total.to_be_bytes()), TIME]);
    let size = |blocks: u32| u64::from(blocks) * BLOCK as u64;
    out.fork(size(map), 1).fork(size(1), 1 + map).fork(size(catalog), 2 + map).zeros(160);
    out.0
}

fn key(parent: u32, name: &[u16]) -> Bytes {
    let mut out = Bytes::default();
    out.short(&[6 + 2 * name.len() as u16]).int(&[parent]).short(&[name.len() as u16]).short(name);
    out
}

/// The sorted list of all files and folders.
fn catalog(items: &[Item], volume: &[u16], first_file: u32) -> Result<Vec<u8>> {
    let mut records: BTreeMap<(u32, &[u16]), Vec<u8>> = BTreeMap::new();
    let thread = |kind: u16, parent: u32, name: &[u16]| {
        let mut out = Bytes::default();
        out.short(&[kind, 0]).int(&[parent]).short(&[name.len() as u16]).short(name);
        out.0
    };
    let folder = |id: u32, files: u32, folders: u32, icon: bool| {
        let mut out = Bytes::default();
        // It counts its folders separately.
        out.short(&[1, 1 << 4]).int(&[files + folders, id, TIME, TIME, TIME, TIME, 0]);
        out.int(&[NOBODY, NOBODY]).short(&[0, 0o040_755]).int(&[0]).zeros(8);
        out.short(&[if icon { 1 << 10 } else { 0 }]).zeros(22).int(&[0, folders]);
        out.0
    };
    let root = |wanted: bool| {
        items.iter().filter(|i| i.parent == 2 && matches!(i.node, Node::Folder) == wanted).count() as u32
    };
    let icon = items.iter().any(|i| i.path == ICON);
    records.insert((1, volume), folder(2, root(false), root(true), icon));
    records.insert((2, &[]), thread(3, 1, volume));
    let mut position = first_file;
    for item in items {
        let is_folder = matches!(item.node, Node::Folder);
        records.insert((item.id, &[]), thread(if is_folder { 3 } else { 4 }, item.parent, &item.name));
        let record = if is_folder {
            folder(item.id, item.files, item.folders, false)
        } else {
            let (mode, kind): (u16, &[u8; 8]) = match item.node {
                Node::Link(_) => (0o120_755, b"slnkrhap"),
                Node::File { executable: true, .. } => (0o100_755, &[0; 8]),
                _ => (0o100_644, &[0; 8]),
            };
            let mut out = Bytes::default();
            out.short(&[2, 2]).int(&[0, item.id, TIME, TIME, TIME, TIME, 0]);
            out.int(&[NOBODY, NOBODY]).short(&[0, mode]).int(&[1]);
            out.0.extend(kind);
            out.zeros(32).fork(item.size, position).zeros(80);
            position += item.size.div_ceil(BLOCK as u64) as u32;
            out.0
        };
        let double = records.insert((item.parent, &item.name), record);
        ensure!(double.is_none(), "{} is there twice", item.path);
    }

    // Leaves first, then level by level above them until a single node is left.
    let count = records.len() as u32;
    let mut level: Vec<(Vec<u8>, Vec<u8>)> =
        records.into_iter().map(|((parent, name), record)| (key(parent, name).0, record)).collect();
    let mut nodes: Vec<Vec<u8>> = Vec::new();
    let (mut depth, mut leaves) = (0u8, 0);
    while level.len() > 1 || depth == 0 {
        depth += 1;
        let mut groups: Vec<Vec<(Vec<u8>, Vec<u8>)>> = Vec::new();
        let mut space = 0;
        for (key, value) in level {
            // Each record also needs two bytes for its position.
            let size = key.len() + value.len() + 2;
            if size > space || groups.is_empty() {
                groups.push(Vec::new());
                space = BLOCK - 16;
            }
            space -= size;
            groups.last_mut().context("no node")?.push((key, value));
        }
        let first = nodes.len() as u32 + 1;
        let last = first + groups.len() as u32 - 1;
        level = Vec::new();
        for (number, group) in (first..).zip(groups) {
            level.push((group[0].0.clone(), number.to_be_bytes().to_vec()));
            let next = if number < last { number + 1 } else { 0 };
            let previous = if number > first { number - 1 } else { 0 };
            let kind = if depth == 1 { 0xff } else { 0 };
            let records: Vec<Vec<u8>> = group.into_iter().map(|(key, value)| [key, value].concat()).collect();
            nodes.push(node([next, previous], kind, depth, &records));
        }
        if depth == 1 {
            leaves = last;
        }
    }
    ensure!(nodes.len() < (BLOCK - 256) * 8, "there are too many files for a disk image");
    let mut out = tree_head(&TreeHead {
        depth: u16::from(depth),
        root: nodes.len() as u32,
        records: count,
        leaves,
        nodes: nodes.len() as u32 + 1,
        key: 516,
        compare: 0xbc,
        attributes: 6,
    });
    out.extend(nodes.concat());
    Ok(out)
}

fn node(links: [u32; 2], kind: u8, height: u8, records: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Bytes::default();
    out.int(&links);
    out.0.extend([kind, height]);
    out.short(&[records.len() as u16, 0]);
    let mut positions = Vec::new();
    for record in records {
        positions.push(out.0.len() as u16);
        out.0.extend(record);
    }
    positions.push(out.0.len() as u16);
    out.0.resize(BLOCK - 2 * positions.len(), 0);
    positions.reverse();
    out.short(&positions);
    out.0
}

#[derive(Default)]
struct TreeHead {
    depth: u16,
    root: u32,
    records: u32,
    leaves: u32,
    nodes: u32,
    key: u16,
    compare: u8,
    attributes: u32,
}

/// The first node of a tree describes it.
fn tree_head(t: &TreeHead) -> Vec<u8> {
    let mut head = Bytes::default();
    head.short(&[t.depth]).int(&[t.root, t.records, u32::from(t.leaves > 0), t.leaves]);
    head.short(&[BLOCK as u16, t.key]).int(&[t.nodes, 0]).short(&[0]).int(&[BLOCK as u32]);
    head.0.extend([0, t.compare]);
    head.int(&[t.attributes]).zeros(64);
    let mut used = vec![0u8; BLOCK - 256];
    for i in 0..t.nodes as usize {
        used[i / 8] |= 0x80 >> (i % 8);
    }
    node([0, 0], 1, 0, &[head.0, vec![0; 128], used])
}
