//! Who may do what with something new, in the short notation of Windows (SDDL).

use super::{known_folder, wide};
use std::{io, path::Path, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::{
        Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
        PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
    },
    Storage::FileSystem::CreateDirectoryW,
    UI::Shell::FOLDERID_ProgramFiles,
};

pub struct Rules(PSECURITY_DESCRIPTOR);

impl Rules {
    pub fn new(text: &str) -> io::Result<Rules> {
        let mut rules = null_mut();
        // SAFETY: the text ends with zero; the result belongs to us.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(text).as_ptr(),
                SDDL_REVISION_1,
                &mut rules,
                null_mut(),
            )
        };
        if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(Rules(rules)) }
    }

    /// Only valid as long as the rules exist.
    pub fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0,
            bInheritHandle: 0,
        }
    }
}

impl Drop for Rules {
    fn drop(&mut self) {
        // SAFETY: the memory belongs to us and is freed only here.
        unsafe { LocalFree(self.0) };
    }
}

/// Creates a folder. `programs` means that it contains programs for everyone: then only administrators may
/// change it. The usual folder for programs takes care of that, but on other drives everybody could
/// exchange the programs that others start.
pub fn create_folder(path: &Path, programs: bool) -> io::Result<()> {
    if !programs || known_folder(&FOLDERID_ProgramFiles).is_some_and(|f| path.starts_with(f)) {
        return std::fs::create_dir(path);
    }
    let rules = Rules::new("D:PAI(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)(A;OICI;GRGX;;;BU)")?;
    // SAFETY: the text ends with zero, and the rules live until the end.
    if unsafe { CreateDirectoryW(wide(path).as_ptr(), &rules.attributes()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_administrators_may_change_shared_programs() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("programs");
        create_folder(&folder, true).unwrap();
        assert!(create_folder(&folder, true).is_err(), "an existing folder is never taken over");
        let out = std::process::Command::new("icacls").arg(&folder).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        // Imitations of Windows do not have a working program for this.
        if text.contains("(OI)(CI)") {
            assert!(text.contains("(OI)(CI)(RX)") && !text.contains("(I)"), "{text}");
            assert!(!text.contains("(M)") && !text.contains("(W"), "{text}");
        }
    }
}
