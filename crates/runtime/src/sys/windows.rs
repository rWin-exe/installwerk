//! Windows.

use installwerk_core::manifest::Scope;
use std::{
    ffi::OsString,
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION},
        Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        Storage::FileSystem::{GetDiskFreeSpaceExW, MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW},
        System::{
            Com::CoTaskMemFree,
            Console::{
                ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
                SetStdHandle,
            },
            LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories},
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_LocalAppData, FOLDERID_Profile,
            FOLDERID_ProgramData, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesCommon, FOLDERID_PublicDesktop,
            FOLDERID_RoamingAppData, FOLDERID_UserProgramFiles, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath,
        },
    },
    core::GUID,
};

/// Text in the form that Windows functions expect.
pub fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// Asks Windows itself. Environment variables would be easier but can be changed by any program, which must
/// not influence an installation with administrator rights.
fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: the text belongs to us after the call and is freed exactly once.
    unsafe {
        let mut text = null_mut();
        let result = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY as u32, null_mut(), &mut text);
        let path = (result >= 0 && !text.is_null()).then(|| {
            let len = (0..).take_while(|&i| *text.add(i) != 0).count();
            PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(text, len)))
        });
        CoTaskMemFree(text.cast());
        path
    }
}

pub fn folder(name: &str, scope: Scope) -> Option<PathBuf> {
    let user = scope == Scope::User;
    let choose = |own: &GUID, shared: &GUID| known_folder(if user { own } else { shared });
    match name {
        "programs" if user => known_folder(&FOLDERID_UserProgramFiles)
            .or_else(|| Some(known_folder(&FOLDERID_LocalAppData)?.join("Programs"))),
        "programs" => known_folder(&FOLDERID_ProgramFiles),
        "home" => known_folder(&FOLDERID_Profile),
        "desktop" => choose(&FOLDERID_Desktop, &FOLDERID_PublicDesktop),
        "documents" => known_folder(&FOLDERID_Documents),
        "config" => choose(&FOLDERID_RoamingAppData, &FOLDERID_ProgramData),
        "data" => choose(&FOLDERID_LocalAppData, &FOLDERID_ProgramData),
        "bin" if user => Some(known_folder(&FOLDERID_LocalAppData)?.join("Microsoft").join("WindowsApps")),
        "bin" => Some(known_folder(&FOLDERID_ProgramFilesCommon)?.join("Installwerk").join("bin")),
        "temp" => Some(std::env::temp_dir()),
        _ => None,
    }
}

/// The folder for everybody has to be one that only administrators can write to. The usual place for shared
/// data is not: any user could prepare a manipulated record there.
pub fn state_folder(scope: Scope) -> PathBuf {
    let base = match scope {
        Scope::User => known_folder(&FOLDERID_LocalAppData),
        Scope::Machine => known_folder(&FOLDERID_ProgramFilesCommon),
    };
    base.expect("Windows always has these folders").join("Installwerk")
}

/// Whether this process has administrator rights.
pub fn is_admin() -> bool {
    // SAFETY: the handle is valid after the first call succeeded and is closed once.
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut size = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut elevation).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

/// Free space for the current user in bytes. The folder must exist.
pub fn free_space(folder: &Path) -> Option<u64> {
    let mut free = 0;
    // SAFETY: the text ends with zero and the result has the right type.
    let ok = unsafe { GetDiskFreeSpaceExW(wide(folder).as_ptr(), &mut free, null_mut(), null_mut()) };
    (ok != 0).then_some(free)
}

pub fn set_executable(_: &Path, _: bool) -> io::Result<()> {
    Ok(())
}

pub fn create_link(_: &str, _: &Path) -> io::Result<()> {
    // The builder replaces links with copies, because Windows allows them only to administrators.
    Err(io::ErrorKind::Unsupported.into())
}

pub fn flush() {}

pub fn is_in_use(error: &io::Error) -> bool {
    let code = error.raw_os_error().unwrap_or(0) as u32;
    code == ERROR_SHARING_VIOLATION || code == ERROR_LOCK_VIOLATION
}

/// Asks Windows to delete a file during the next start. Works only with administrator rights.
pub fn delete_later(path: &Path) -> bool {
    // SAFETY: the text ends with zero; no new name means "delete".
    unsafe { MoveFileExW(wide(path).as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT) != 0 }
}

/// Languages the user prefers, the best one first.
pub fn languages() -> Vec<String> {
    let (mut count, mut len) = (0, 0);
    // SAFETY: the first call only asks for the size, the second one gets a buffer of exactly that size.
    unsafe {
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, null_mut(), &mut len);
        let mut buffer = vec![0u16; len as usize];
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buffer.as_mut_ptr(), &mut len) == 0 {
            return Vec::new();
        }
        buffer.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

/// Installers are usually started from the downloads folder. Windows would load libraries from there, so
/// anything that a website placed next to the installer could take it over. From here on only the system
/// folder counts.
pub fn prepare_process() {
    // SAFETY: has no preconditions.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
}

/// Programs with a window have no connection to the terminal they were started from. This creates it, unless
/// the output is redirected anyway.
pub fn attach_console() {
    use std::os::windows::io::IntoRawHandle;
    // SAFETY: the handles stay open until the program ends.
    unsafe {
        let missing = |id| {
            let handle = GetStdHandle(id);
            handle.is_null() || handle == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE
        };
        if !missing(STD_OUTPUT_HANDLE) || AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }
        for id in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            if missing(id)
                && let Ok(console) = std::fs::File::options().read(true).write(true).open("CONOUT$")
            {
                SetStdHandle(id, console.into_raw_handle());
            }
        }
    }
}

/// Removes a program that is still running, for example the uninstaller itself.
///
/// Windows does not delete running programs but allows renaming them. So the program moves to the folder for
/// temporary files, and a copy of it waits there until it can be deleted. The copy is opened in a way that
/// makes Windows delete it by itself as soon as it ends. Nothing is left, and no command line tricks that
/// alarm virus scanners are needed.
pub fn discard_program(path: &Path) -> io::Result<()> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle, process::CommandExt};
    use windows_sys::Win32::{
        Foundation::{GENERIC_READ, HANDLE_FLAG_INHERIT, SetHandleInformation},
        Storage::FileSystem::{DELETE, FILE_FLAG_DELETE_ON_CLOSE, FILE_SHARE_DELETE, FILE_SHARE_READ},
        System::Threading::CREATE_NO_WINDOW,
    };
    let temp = std::env::temp_dir();
    let name = |what: &str| temp.join(format!("installwerk-{what}-{}.exe", std::process::id()));
    let (old, helper) = (name("old"), name("cleanup"));
    std::fs::copy(path, &helper)?;
    let renamed = std::fs::rename(path, &old).is_ok();
    let open = std::fs::File::options()
        .access_mode(GENERIC_READ | DELETE)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(&helper)?;
    // SAFETY: the handle is valid; the helper inherits it and keeps the file alive until it ends.
    unsafe { SetHandleInformation(open.as_raw_handle(), HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
    // On another drive the program could not be moved; then the helper deletes it where it is.
    let victim = if renamed { &old } else { path };
    std::process::Command::new(&helper)
        .arg("--discard")
        .arg(victim)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    Ok(())
}

/// What the helper of [`discard_program`] does: waiting for the program to end and deleting it.
pub fn finish_discarding(path: &Path) {
    for _ in 0..600 {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            _ => break,
        }
    }
    // Only relevant when the program could not be moved: its folder was not empty until now.
    if let Some(state) = path.parent().filter(|p| !p.starts_with(std::env::temp_dir())) {
        let _ = std::fs::remove_dir(state);
        let _ = state.parent().map(std::fs::remove_dir);
    }
}
