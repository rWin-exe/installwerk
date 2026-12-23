//! The registry. Keys are written as `HKCU\Software\…` or `HKLM\Software\…`.

use super::wide;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{io, path::Path, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_DWORD, REG_EXPAND_SZ,
        REG_MULTI_SZ, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW, RegOpenKeyExW,
        RegQueryInfoKeyW, RegQueryValueExW, RegSetValueExW,
    },
};

/// Contents of a value exactly as Windows stores them, so that they can be restored exactly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RawValue {
    kind: u32,
    data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Number(u32),
    List(Vec<String>),
}

impl Value {
    fn raw(&self) -> RawValue {
        let units = |text: &str| wide(text).into_iter().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        match self {
            Value::Text(text) => RawValue { kind: REG_SZ, data: units(text) },
            Value::Number(number) => RawValue { kind: REG_DWORD, data: number.to_le_bytes().to_vec() },
            Value::List(list) => {
                let mut data: Vec<u8> = list.iter().flat_map(|t| units(t)).collect();
                data.extend([0; 2]);
                RawValue { kind: REG_MULTI_SZ, data }
            }
        }
    }
}

impl RawValue {
    fn text(&self) -> String {
        let units: Vec<u16> = self.data.as_chunks().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        String::from_utf16_lossy(&units).trim_end_matches('\0').to_owned()
    }
}

/// An open key that closes itself.
struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by us and is closed only here.
        unsafe { RegCloseKey(self.0) };
    }
}

fn split(key: &str) -> Result<(HKEY, &str)> {
    match key.split_once('\\') {
        Some(("HKCU", path)) => Ok((HKEY_CURRENT_USER, path)),
        Some(("HKLM", path)) => Ok((HKEY_LOCAL_MACHINE, path)),
        _ => bail!("the registry key \"{key}\" must start with HKCU\\ or HKLM\\"),
    }
}

fn check(code: u32) -> io::Result<()> {
    if code == ERROR_SUCCESS { Ok(()) } else { Err(io::Error::from_raw_os_error(code as i32)) }
}

fn open(key: &str, access: u32) -> Result<Option<Key>> {
    let (root, path) = split(key)?;
    let mut handle = null_mut();
    // SAFETY: the text ends with zero, the handle is only used after success.
    match unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, access, &mut handle) } {
        ERROR_SUCCESS => Ok(Some(Key(handle))),
        ERROR_FILE_NOT_FOUND => Ok(None),
        code => Err(io::Error::from_raw_os_error(code as i32)).with_context(|| format!("cannot open {key}")),
    }
}

/// The parts of a path that do not exist yet, parents first.
pub fn missing_keys(key: &str) -> Vec<String> {
    let ends = key.match_indices('\\').map(|(i, _)| i).skip(1).chain([key.len()]);
    ends.map(|end| key[..end].to_owned()).filter(|k| matches!(open(k, KEY_READ), Ok(None))).collect()
}

pub fn read_value(key: &str, name: &str) -> Option<RawValue> {
    let key = open(key, KEY_READ).ok()??;
    let name = wide(name);
    let (mut kind, mut size) = (0, 0);
    // SAFETY: the first call asks for the size, the second gets a buffer of that size.
    unsafe {
        let query = RegQueryValueExW(key.0, name.as_ptr(), null_mut(), &mut kind, null_mut(), &mut size);
        check(query).ok()?;
        let mut data = vec![0u8; size as usize];
        let query =
            RegQueryValueExW(key.0, name.as_ptr(), null_mut(), &mut kind, data.as_mut_ptr(), &mut size);
        check(query).ok()?;
        data.truncate(size as usize);
        Some(RawValue { kind, data })
    }
}

pub fn read_text(key: &str, name: &str) -> Option<String> {
    read_value(key, name).map(|v| v.text())
}

pub fn write_value(key: &str, name: &str, value: &Value) -> Result<()> {
    write_raw_value(key, name, &value.raw())
}

pub fn write_raw_value(key: &str, name: &str, value: &RawValue) -> Result<()> {
    let (root, path) = split(key)?;
    let mut handle = null_mut();
    // SAFETY: all texts end with zero; the handle is closed by `Key`.
    unsafe {
        let code = RegCreateKeyExW(
            root,
            wide(path).as_ptr(),
            0,
            null_mut(),
            0,
            KEY_READ | KEY_WRITE,
            null_mut(),
            &mut handle,
            null_mut(),
        );
        check(code)?;
        let handle = Key(handle);
        let (data, size) = (value.data.as_ptr(), value.data.len() as u32);
        check(RegSetValueExW(handle.0, wide(name).as_ptr(), 0, value.kind, data, size))?;
    }
    Ok(())
}

pub fn delete_value(key: &str, name: &str) -> Result<()> {
    let Some(handle) = open(key, KEY_WRITE)? else { return Ok(()) };
    // SAFETY: the text ends with zero.
    match unsafe { RegDeleteValueW(handle.0, wide(name).as_ptr()) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        code => Err(io::Error::from_raw_os_error(code as i32).into()),
    }
}

/// Deletes a key, but only if others have not put anything into it.
pub fn delete_empty_key(key: &str) -> Result<()> {
    let (root, path) = split(key)?;
    let Some(handle) = open(key, KEY_READ)? else { return Ok(()) };
    let (mut keys, mut values) = (0, 0);
    // SAFETY: unused results may be null.
    let code = unsafe {
        RegQueryInfoKeyW(
            handle.0,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut keys,
            null_mut(),
            null_mut(),
            &mut values,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    check(code)?;
    drop(handle);
    if keys == 0 && values == 0 {
        // SAFETY: the text ends with zero.
        check(unsafe { RegDeleteKeyW(root, wide(path).as_ptr()) })?;
    }
    Ok(())
}

/// Where Windows keeps environment variables.
pub fn environment_key(everyone: bool) -> &'static str {
    if everyone {
        "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment"
    } else {
        "HKCU\\Environment"
    }
}

fn same_folder(a: &str, b: &Path) -> bool {
    a.trim().trim_end_matches('\\').eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches('\\'))
}

pub fn has_search_path(folder: &Path, everyone: bool) -> bool {
    let path = read_text(environment_key(everyone), "Path").unwrap_or_default();
    path.split(';').any(|p| same_folder(p, folder))
}

pub fn add_search_path(folder: &Path, everyone: bool) -> Result<()> {
    if has_search_path(folder, everyone) {
        return Ok(());
    }
    change_search_path(everyone, |path| with_folder(path, &folder.to_string_lossy()))
}

pub fn remove_search_path(folder: &Path, everyone: bool) -> Result<()> {
    change_search_path(everyone, |path| {
        path.split(';').filter(|p| !same_folder(p, folder)).collect::<Vec<_>>().join(";")
    })
}

/// Appends a folder in such a way that removing it restores exactly the old text.
fn with_folder(path: &str, folder: &str) -> String {
    match path {
        "" => folder.to_owned(),
        _ if path.ends_with(';') => format!("{path}{folder};"),
        _ => format!("{path};{folder}"),
    }
}

/// Keeps the type of the value, because entries such as `%SystemRoot%` only work with the right one.
fn change_search_path(everyone: bool, change: impl FnOnce(&str) -> String) -> Result<()> {
    let key = environment_key(everyone);
    let old = read_value(key, "Path");
    let before = old.as_ref().map(RawValue::text).unwrap_or_default();
    let after = change(&before);
    if after == before {
        return Ok(());
    }
    if after.is_empty() {
        return delete_value(key, "Path");
    }
    let data = Value::Text(after).raw().data;
    write_raw_value(key, "Path", &RawValue { kind: old.map_or(REG_EXPAND_SZ, |o| o.kind), data })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_path_is_restored_exactly() {
        for old in ["", "C:\\a", "C:\\a;C:\\b", "C:\\a;C:\\b;", "C:\\a;;%X%"] {
            let new = with_folder(old, "C:\\new one");
            assert!(new.split(';').any(|p| same_folder(p, Path::new("c:\\NEW one\\"))), "{new}");
            let folder = Path::new("C:\\new one");
            let back: Vec<&str> = new.split(';').filter(|p| !same_folder(p, folder)).collect();
            assert_eq!(back.join(";"), old);
        }
    }
}
