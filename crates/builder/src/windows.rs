//! Gives the Windows runtime an icon, version details and a manifest.
//!
//! Windows keeps these in a section of the program file. The runtime is built without one, so a complete
//! section is added here. That works on every system and needs no tools.

use anyhow::{Context, Result, ensure};
use image::{
    ExtendedColorType, ImageEncoder, RgbaImage,
    codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder},
    imageops::{FilterType, resize},
};
use installwerk_core::manifest::App;

/// Types of resources, as defined by Windows.
const ICON: u32 = 3;
const ICON_GROUP: u32 = 14;
const VERSION: u32 = 16;
const MANIFEST: u32 = 24;

const ENGLISH: u32 = 0x0409;
const SIZES: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];

struct Resource {
    kind: u32,
    id: u32,
    language: u32,
    data: Vec<u8>,
}

/// Returns the runtime with everything that Explorer and the security prompt show.
pub fn brand(program: &[u8], app: &App, icon: Option<&RgbaImage>) -> Result<Vec<u8>> {
    let mut resources = Vec::new();
    if let Some(icon) = icon {
        let mut group = vec![0, 0, 1, 0, SIZES.len() as u8, 0];
        for (i, size) in SIZES.into_iter().enumerate() {
            let data = icon_image(icon, size)?;
            let id = i as u32 + 1;
            // 256 does not fit into one byte and is written as zero.
            group.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
            group.extend((data.len() as u32).to_le_bytes());
            group.extend((id as u16).to_le_bytes());
            resources.push(Resource { kind: ICON, id, language: 0, data });
        }
        resources.push(Resource { kind: ICON_GROUP, id: 1, language: 0, data: group });
    }
    resources.push(Resource { kind: VERSION, id: 1, language: ENGLISH, data: version_info(app) });
    let manifest = include_bytes!("windows.manifest").to_vec();
    resources.push(Resource { kind: MANIFEST, id: 1, language: ENGLISH, data: manifest });
    add_section(program, &resources)
}

/// The same icon as a file (`.ico`).
pub fn icon(icon: &RgbaImage) -> Result<Vec<u8>> {
    let images = SIZES.into_iter().map(|size| icon_image(icon, size)).collect::<Result<Vec<_>>>()?;
    let mut out = vec![0, 0, 1, 0, SIZES.len() as u8, 0];
    let mut position = 6 + 16 * SIZES.len();
    for (size, image) in SIZES.into_iter().zip(&images) {
        out.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        out.extend((image.len() as u32).to_le_bytes());
        out.extend((position as u32).to_le_bytes());
        position += image.len();
    }
    images.into_iter().for_each(|image| out.extend(image));
    Ok(out)
}

/// The version of a program or library with four numbers, and its language, as Windows itself reads them.
pub fn file_version(program: &[u8]) -> Option<(String, u16)> {
    let short = |at: usize| Some(u16::from_le_bytes(program.get(at..at + 2)?.try_into().ok()?));
    let long = |at: usize| Some(u32::from_le_bytes(program.get(at..at + 4)?.try_into().ok()?));
    let pe = long(60).filter(|_| program.starts_with(b"MZ"))? as usize;
    program.get(pe..)?.starts_with(b"PE\0\0").then_some(())?;
    let optional = pe + 24;
    let table = optional + usize::from(short(pe + 20)?);
    let place = |address: u32| {
        (0..usize::from(short(pe + 6)?)).map(|i| table + i * 40).find_map(|at| {
            let (start, size) = (long(at + 12)?, long(at + 8)?.max(long(at + 16)?));
            let inside = address.checked_sub(start).filter(|offset| *offset < size)?;
            Some((long(at + 20)? + inside) as usize)
        })
    };
    let directories = optional + if short(optional)? == 0x20b { 112 } else { 96 };
    let root = place(long(directories + 2 * 8)?)?;
    // Three levels: the kind, the number and the language. Of the last two, the first one is enough.
    let find = |folder: usize, kind: Option<u32>| {
        let count = usize::from(short(folder + 12)?) + usize::from(short(folder + 14)?);
        let mut entries = (0..count).map(|i| folder + 16 + i * 8);
        let entry = entries.find(|at| kind.is_none_or(|kind| long(*at) == Some(kind)))?;
        Some(root + (long(entry + 4)? & 0x7fff_ffff) as usize)
    };
    let leaf = find(find(find(root, Some(VERSION))?, None)?, None)?;
    let (start, size) = (place(long(leaf)?)?, long(leaf + 4)? as usize);
    let details = program.get(start..start.checked_add(size)?)?;
    // Behind the heading `VS_VERSION_INFO`
    let fixed = start + 40;
    (long(fixed)? == 0xfeef_04bd).then_some(())?;
    let version = [fixed + 10, fixed + 8, fixed + 14, fixed + 12].map(short);
    let version = version.into_iter().collect::<Option<Vec<_>>>()?;
    let key: Vec<u8> = "Translation\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let language = details.windows(key.len()).position(|w| w == key);
    let language = language.and_then(|at| short(start + (at + key.len()).next_multiple_of(4)));
    Some((version.iter().map(u16::to_string).collect::<Vec<_>>().join("."), language.unwrap_or(0)))
}

/// Small sizes as bitmap, which every part of Windows can read, the large one as PNG.
fn icon_image(icon: &RgbaImage, size: u32) -> Result<Vec<u8>> {
    let image = resize(icon, size, size, FilterType::Lanczos3);
    if size == 256 {
        return png(&image);
    }
    let row = (size as usize).div_ceil(32) * 4;
    let mut out = Vec::new();
    for value in [40, size, size * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        out.extend(value.to_le_bytes());
    }
    for y in (0..size).rev() {
        for x in 0..size {
            let [r, g, b, a] = image.get_pixel(x, y).0;
            out.extend([b, g, r, a]);
        }
    }
    // The mask is only used by very old programs, but it has to be there.
    for y in (0..size).rev() {
        let mut bits = vec![0u8; row];
        for x in (0..size).filter(|x| image.get_pixel(*x, y).0[3] < 128) {
            bits[x as usize / 8] |= 0x80 >> (x % 8);
        }
        out.extend(bits);
    }
    Ok(out)
}

pub fn png(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    PngEncoder::new_with_quality(&mut out, CompressionType::Best, PngFilter::Adaptive)
        .write_image(image, image.width(), image.height(), ExtendedColorType::Rgba8)
        .context("cannot create the icon")?;
    Ok(out)
}

/// The first four numbers of a version, because Windows knows no others.
fn numbers(version: &str) -> [u16; 4] {
    let main = version.trim_start_matches(['v', 'V']).split(['-', '+']).next().unwrap_or_default();
    let mut parts = main.split('.').map(|p| p.parse().unwrap_or(0));
    [(); 4].map(|()| parts.next().unwrap_or(0))
}

/// A block of the version details: length, name, value and further blocks inside.
fn block(name: &str, text: bool, value_len: usize, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0; 6];
    out.extend(name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    pad(&mut out, 4);
    out.extend(value);
    for child in children {
        pad(&mut out, 4);
        out.extend(child);
    }
    let len = out.len() as u16;
    out[..2].copy_from_slice(&len.to_le_bytes());
    out[2..4].copy_from_slice(&(value_len as u16).to_le_bytes());
    out[4..6].copy_from_slice(&u16::from(text).to_le_bytes());
    out
}

fn pad(out: &mut Vec<u8>, to: usize) {
    out.resize(out.len().next_multiple_of(to), 0);
}

fn version_info(app: &App) -> Vec<u8> {
    let [a, b, c, d] = numbers(&app.version).map(u32::from);
    let (high, low) = (a << 16 | b, c << 16 | d);
    // Signature, structure version, file version, product version, flags, "Windows program".
    let fixed: Vec<u8> = [0xfeef_04bd, 0x0001_0000, high, low, high, low, 0x3f, 0, 0x0004_0004, 1, 0, 0, 0]
        .iter()
        .flat_map(|v: &u32| v.to_le_bytes())
        .collect();
    let strings: Vec<Vec<u8>> = [
        ("CompanyName", app.publisher.as_str()),
        ("FileDescription", &format!("{} Setup", app.name)),
        ("FileVersion", &app.version),
        ("LegalCopyright", &app.copyright),
        ("ProductName", &app.name),
        ("ProductVersion", &app.version),
    ]
    .iter()
    .filter(|(_, value)| !value.is_empty())
    .map(|(name, value)| {
        let value: Vec<u8> = value.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        block(name, true, value.len() / 2, &value, &[])
    })
    .collect();
    // American English with Unicode texts; every tool understands that combination.
    let table = block("040904B0", true, 0, &[], &strings);
    let translation = block("Translation", false, 4, &[0x09, 0x04, 0xb0, 0x04], &[]);
    let children =
        [block("StringFileInfo", true, 0, &[], &[table]), block("VarFileInfo", true, 0, &[], &[translation])];
    block("VS_VERSION_INFO", false, fixed.len(), &fixed, &children)
}

/// Resources form a tree of three levels: type, number, language.
fn section(resources: &[Resource], address: u32) -> Vec<u8> {
    let mut kinds: Vec<u32> = resources.iter().map(|r| r.kind).collect();
    kinds.sort_unstable();
    kinds.dedup();
    let of = |kind: u32| resources.iter().filter(move |r| r.kind == kind);

    const TABLE: usize = 16;
    const ENTRY: usize = 8;
    let level2 = TABLE + kinds.len() * ENTRY;
    let level3 = level2 + kinds.iter().map(|k| TABLE + of(*k).count() * ENTRY).sum::<usize>();
    let leaves = level3 + resources.len() * (TABLE + ENTRY);
    let mut data = (leaves + resources.len() * 16).next_multiple_of(8);

    let table = |out: &mut Vec<u8>, entries: usize| {
        out.extend([0; 14]);
        out.extend((entries as u16).to_le_bytes());
    };
    let entry = |out: &mut Vec<u8>, id: u32, target: usize, is_table: bool| {
        out.extend(id.to_le_bytes());
        out.extend((target as u32 | if is_table { 0x8000_0000 } else { 0 }).to_le_bytes());
    };
    let mut out = Vec::new();
    table(&mut out, kinds.len());
    let mut position = level2;
    for kind in &kinds {
        entry(&mut out, *kind, position, true);
        position += TABLE + of(*kind).count() * ENTRY;
    }
    position = level3;
    for kind in &kinds {
        table(&mut out, of(*kind).count());
        for resource in of(*kind) {
            entry(&mut out, resource.id, position, true);
            position += TABLE + ENTRY;
        }
    }
    let ordered: Vec<&Resource> = kinds.iter().flat_map(|k| of(*k)).collect();
    for (i, resource) in ordered.iter().enumerate() {
        table(&mut out, 1);
        entry(&mut out, resource.language, leaves + i * 16, false);
    }
    for resource in &ordered {
        for value in [address + data as u32, resource.data.len() as u32, 0, 0] {
            out.extend(value.to_le_bytes());
        }
        data = (data + resource.data.len()).next_multiple_of(8);
    }
    for resource in &ordered {
        pad(&mut out, 8);
        out.extend(&resource.data);
    }
    out
}

fn add_section(program: &[u8], resources: &[Resource]) -> Result<Vec<u8>> {
    let mut out = program.to_vec();
    let get16 = |out: &[u8], at: usize| u16::from_le_bytes([out[at], out[at + 1]]);
    let get = |out: &[u8], at: usize| u32::from_le_bytes(out[at..at + 4].try_into().unwrap());
    fn put(out: &mut [u8], at: usize, value: u32) {
        out[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    ensure!(out.len() > 0x400 && out.starts_with(b"MZ"), "the Windows runtime is damaged");
    let pe = get(&out, 60) as usize;
    ensure!(pe < 0x400 && out[pe..].starts_with(b"PE\0\0"), "the Windows runtime is damaged");
    let sections = get16(&out, pe + 6) as usize;
    let optional = pe + 24;
    ensure!(get16(&out, optional) == 0x20b, "the Windows runtime is not a 64-bit program");
    let table = optional + get16(&out, pe + 20) as usize;
    let (section_align, file_align) = (get(&out, optional + 32), get(&out, optional + 36));
    let headers = get(&out, optional + 60) as usize;
    let directory = optional + 112 + 2 * 8;
    ensure!(get(&out, directory) == 0, "the Windows runtime already has resources");
    let header = table + sections * 40;
    ensure!(
        header + 40 <= headers && out[header..header + 40].iter().all(|b| *b == 0),
        "no room for resources"
    );

    let end = (0..sections)
        .map(|i| table + i * 40)
        .map(|at| get(&out, at + 12) + get(&out, at + 8).max(get(&out, at + 16)))
        .max()
        .context("the Windows runtime is damaged")?;
    let address = end.next_multiple_of(section_align);
    let data = section(resources, address);
    pad(&mut out, file_align as usize);
    let position = out.len() as u32;
    let raw = (data.len() as u32).next_multiple_of(file_align);
    out.extend(&data);
    pad(&mut out, file_align as usize);

    out[header..header + 8].copy_from_slice(b".rsrc\0\0\0");
    put(&mut out, header + 8, data.len() as u32);
    put(&mut out, header + 12, address);
    put(&mut out, header + 16, raw);
    put(&mut out, header + 20, position);
    // Initialised data, readable.
    put(&mut out, header + 36, 0x4000_0040);
    out[pe + 6..pe + 8].copy_from_slice(&(sections as u16 + 1).to_le_bytes());
    let initialised = get(&out, optional + 8) + raw;
    put(&mut out, optional + 8, initialised);
    put(&mut out, optional + 56, (address + data.len() as u32).next_multiple_of(section_align));
    // The checksum would no longer be right; zero means "not calculated".
    put(&mut out, optional + 64, 0);
    put(&mut out, directory, address);
    put(&mut out, directory + 4, data.len() as u32);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_become_four_numbers() {
        assert_eq!(numbers("1.4.0"), [1, 4, 0, 0]);
        assert_eq!(numbers("v2.0-beta.3"), [2, 0, 0, 0]);
        assert_eq!(numbers("2026.12.23.4.5"), [2026, 12, 23, 4]);
    }

    #[test]
    fn version_details_contain_all_texts() {
        let app = App {
            name: "Notizen für Ärzte".into(),
            version: "1.2".into(),
            publisher: "Acme".into(),
            ..Default::default()
        };
        let info = version_info(&app);
        assert_eq!(usize::from(u16::from_le_bytes([info[0], info[1]])), info.len());
        let has = |text: &str| {
            let wanted: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
            info.windows(wanted.len()).any(|w| w == wanted)
        };
        assert!(has("Notizen für Ärzte Setup") && has("Acme") && has("040904B0"));
        assert!(!has("LegalCopyright"), "empty details are left out");
    }

    #[test]
    fn the_resource_tree_is_consistent() {
        let resource = |kind, id, len| Resource { kind, id, language: 0, data: vec![id as u8; len] };
        let list = [resource(3, 1, 5), resource(3, 2, 9), resource(14, 1, 3), resource(24, 1, 100)];
        let address = 0x9000;
        let bytes = section(&list, address);
        let get = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let count = |at: usize| usize::from(u16::from_le_bytes([bytes[at + 14], bytes[at + 15]]));
        let mut found = Vec::new();
        for i in 0..count(0) {
            let second = get(16 + i * 8 + 4) & 0x7fff_ffff;
            for j in 0..count(second) {
                let third = get(second + 16 + j * 8 + 4) & 0x7fff_ffff;
                let leaf = get(third + 16 + 4);
                let (data, len) = (get(leaf) - address as usize, get(leaf + 4));
                found.push((get(16 + i * 8), get(second + 16 + j * 8), len, bytes[data]));
            }
        }
        assert_eq!(found, [(3, 1, 5, 1), (3, 2, 9, 2), (14, 1, 3, 1), (24, 1, 100, 1)]);
    }
}
