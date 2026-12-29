//! The parts of the Windows registry that installers use.

use super::state::own_names;
use installwerk_core::{Manifest, manifest::Scope};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS},
    System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegEnumKeyExW, RegEnumValueW,
        RegOpenKeyExW,
    },
};

/// How much of a key to look at.
#[derive(Clone, Copy)]
enum View {
    /// The names of the keys, this many levels deep.
    Keys(usize),
    /// The values, but no further keys.
    Values,
    Everything,
}

/// Reports every key and, where they matter, every value with its contents.
pub fn look(manifest: &Manifest, scope: Scope, found: &mut dyn FnMut(String, Option<Vec<u8>>)) {
    let own = [
        (r"Software", View::Keys(1)),
        (r"Software\Classes", View::Keys(1)),
        (r"Software\Microsoft\Windows\CurrentVersion\Uninstall", View::Keys(1)),
        (r"Software\Microsoft\Windows\CurrentVersion\App Paths", View::Keys(1)),
        (r"Software\Microsoft\Windows\CurrentVersion\Run", View::Values),
    ];
    let user = [("Environment", View::Values)];
    let machine = [
        (r"SYSTEM\CurrentControlSet\Services", View::Keys(1)),
        (r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment", View::Values),
    ];
    // Commands of an installation for everyone can also write something for the person who starts it.
    for (path, view) in own.iter().chain(&user) {
        look_at("HKCU", path, *view, found);
    }
    if scope == Scope::Machine {
        for (path, view) in own.iter().chain(&machine) {
            look_at("HKLM", path, *view, found);
        }
    }
    // Other programs may do in their keys whatever they like.
    for name in own_names(manifest) {
        look_at("HKCU", &format!("Software\\{name}"), View::Keys(2), found);
        if scope == Scope::Machine {
            look_at("HKLM", &format!("Software\\{name}"), View::Keys(2), found);
        }
    }
    let usual = if scope == Scope::Machine { "HKLM" } else { "HKCU" };
    for value in &manifest.registry {
        let (root, path) = match value.key.split_once('\\') {
            Some((root @ ("HKCU" | "HKLM"), path)) => (root, path),
            _ => (usual, value.key.as_str()),
        };
        look_at(root, path, View::Everything, found);
    }
}

fn look_at(root: &str, path: &str, view: View, found: &mut dyn FnMut(String, Option<Vec<u8>>)) {
    let Some(key) = Key::open(root, path) else { return };
    let name = format!("{root}\\{path}");
    if matches!(view, View::Everything) {
        found(name.clone(), None);
    }
    if !matches!(view, View::Keys(_)) {
        key.values(&mut |value, data| found(format!("{name}\\[{value}]"), Some(data)));
    }
    let deeper = match view {
        View::Values => return,
        View::Everything => Some(View::Everything),
        View::Keys(depth) => (depth > 1).then(|| View::Keys(depth - 1)),
    };
    for child in key.names() {
        let path = format!("{path}\\{child}");
        found(format!("{root}\\{path}"), None);
        if let Some(view) = deeper {
            look_at(root, &path, view, found);
        }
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

impl Key {
    /// Keys that do not exist or must not be read are of no interest.
    fn open(root: &str, path: &str) -> Option<Key> {
        let root = if root == "HKLM" { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER };
        let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
        let mut handle = null_mut();
        // SAFETY: the text ends with zero, and the handle is only used after success.
        let code = unsafe { RegOpenKeyExW(root, path.as_ptr(), 0, KEY_READ, &mut handle) };
        (code == ERROR_SUCCESS).then_some(Key(handle))
    }

    fn names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for index in 0.. {
            // Longer names are not possible.
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            // SAFETY: the buffer has the size that is passed along.
            let code = unsafe {
                RegEnumKeyExW(
                    self.0,
                    index,
                    name.as_mut_ptr(),
                    &mut len,
                    null(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if code != ERROR_SUCCESS {
                break;
            }
            names.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        names
    }

    fn values(&self, found: &mut dyn FnMut(String, Vec<u8>)) {
        for index in 0.. {
            let mut name = vec![0u16; 16384];
            let mut data = vec![0u8; 1 << 16];
            let (mut len, mut size, mut kind) = (name.len() as u32, data.len() as u32, 0);
            // SAFETY: both buffers have the sizes that are passed along.
            let code = unsafe {
                RegEnumValueW(
                    self.0,
                    index,
                    name.as_mut_ptr(),
                    &mut len,
                    null(),
                    &mut kind,
                    data.as_mut_ptr(),
                    &mut size,
                )
            };
            match code {
                ERROR_SUCCESS => data.truncate(size as usize),
                // Nobody writes something that large by accident, so its size has to do.
                ERROR_MORE_DATA => data = size.to_le_bytes().to_vec(),
                _ => break,
            }
            data.push(kind as u8);
            found(String::from_utf16_lossy(&name[..len as usize]), data);
        }
    }
}
