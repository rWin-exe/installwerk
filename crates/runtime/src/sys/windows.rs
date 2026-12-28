//! Windows.

#[path = "windows/admin.rs"]
mod admin;
#[path = "windows/computer.rs"]
mod computer;
#[path = "windows/integration.rs"]
mod integration;
#[path = "windows/process.rs"]
mod process;
#[path = "windows/registry.rs"]
mod registry;
#[path = "windows/rules.rs"]
mod rules;
#[path = "windows/service.rs"]
mod service;

pub use admin::*;
pub use computer::*;
pub use integration::*;
pub use process::*;
pub use registry::*;
pub use rules::*;
pub use service::*;

use installwerk_core::manifest::Scope;
use std::{
    ffi::OsString,
    fs::File,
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

/// The program inside of a loaded installer.
pub fn unpack_installer(file: &Path) -> anyhow::Result<PathBuf> {
    Ok(file.to_owned())
}

/// Files of one person are private because of the folder they are in.
pub fn write_file(path: &Path, bytes: &[u8], _: bool) -> io::Result<()> {
    std::fs::write(path, bytes)
}

pub fn set_executable(_: &Path, _: bool) -> io::Result<()> {
    Ok(())
}

pub fn create_link(_: &str, _: &Path) -> io::Result<()> {
    // The builder replaces links with copies, because Windows allows them only to administrators.
    Err(io::ErrorKind::Unsupported.into())
}

pub fn flush() {}

/// Commands say so with their result.
pub fn wants_restart(_: std::time::SystemTime) -> bool {
    false
}

pub fn is_in_use(error: &io::Error) -> bool {
    let code = error.raw_os_error().unwrap_or(0) as u32;
    code == ERROR_SHARING_VIOLATION || code == ERROR_LOCK_VIOLATION
}

/// Whether it is worth trying again in a moment. Programs that have just ended still protect their files, and
/// Windows calls that a lack of rights.
pub fn may_pass(error: &io::Error) -> bool {
    is_in_use(error) || error.kind() == io::ErrorKind::PermissionDenied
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
/// Windows does not delete running programs but allows renaming them. So the program leaves its folder at
/// once, and the command interpreter deletes it as soon as this process has ended. It notices that because
/// its input, a pipe from this process, comes to an end. All names are our own, so nothing has to be quoted.
pub fn discard_program(path: &Path) -> io::Result<()> {
    use std::{os::windows::process::CommandExt, process::Stdio};
    use windows_sys::Win32::System::{SystemInformation::GetSystemDirectoryW, Threading::CREATE_NO_WINDOW};

    // `path` is `…\Installwerk\<id>\uninstall.exe`.
    let shared = path.parent().and_then(Path::parent).ok_or(io::ErrorKind::NotFound)?;
    let (Some(base), Some(folder)) = (shared.parent(), shared.file_name().and_then(|n| n.to_str())) else {
        return Err(io::ErrorKind::NotFound.into());
    };
    let name = format!("{DISCARDED}{}.exe", std::process::id());
    std::fs::rename(path, shared.join(&name))?;

    let mut buffer = [0u16; 260];
    // SAFETY: the buffer has the given size.
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    let system = PathBuf::from(OsString::from_wide(&buffer[..len.min(buffer.len())]));
    let file = format!("{folder}\\{name}");
    let mut helper = std::process::Command::new(system.join("cmd.exe"))
        .raw_arg(format!(
            "/d /q /c \"set /p _=& (for /l %i in (1,1,20000) do if exist {file} del /f /q {file})& rd {folder}\""
        ))
        .current_dir(base)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    // Stays open until this process ends.
    std::mem::forget(helper.stdin.take());
    Ok(())
}

const DISCARDED: &str = "old-";

/// Deletes discarded programs that are still there, for example because the computer was switched off.
pub fn clean_discarded(shared: &Path) {
    for entry in std::fs::read_dir(shared).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name
            .strip_prefix(DISCARDED)
            .and_then(|n| n.strip_suffix(".exe"))
            .is_some_and(|n| n.parse::<u32>().is_ok())
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Whether an open file is still the one at this place, and not a deleted or replaced one.
pub fn is_at(file: &File, path: &Path) -> bool {
    File::open(path).is_ok_and(|there| place(file) == place(&there))
}

/// The drive and the number of a file on it.
fn place(file: &File) -> Option<(u64, u64)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};
    let mut about = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle belongs to an open file, and the structure has the expected size.
    let known = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut about) } != 0;
    let number = u64::from(about.nFileIndexHigh) << 32 | u64::from(about.nFileIndexLow);
    known.then_some((about.dwVolumeSerialNumber.into(), number))
}

/// What a name on the disk stands for. Two names with the same result lead to the same file, folder or link.
pub fn identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT};
    // Asking for no rights at all also works with files that another program has opened exclusively.
    let mut options = File::options();
    options.access_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT);
    options.open(path).ok().as_ref().and_then(place)
}

/// Whether a file can be started. That depends only on its name here.
pub fn is_executable(_: &std::fs::Metadata) -> bool {
    true
}

/// Whether this process may create something in a folder. Windows only knows after trying.
pub fn is_writable(folder: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE;
    std::fs::File::options()
        .write(true)
        .create_new(true)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(folder.join(format!("installwerk-{}.tmp", std::process::id())))
        .is_ok()
}

fn shell_open(target: impl AsRef<std::ffi::OsStr>, folder: Option<&Path>) -> io::Result<()> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let (verb, target) = (wide("open"), wide(target));
    let folder = folder.map(wide);
    // SAFETY: all texts end with zero and live until the call returns.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            folder.as_ref().map_or(std::ptr::null(), |f| f.as_ptr()),
            SW_SHOWNORMAL,
        )
    };
    // Values up to 32 are error codes; that is how this function has always been.
    if result as usize > 32 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Opens a file or web address with the program the user has chosen for it.
pub fn open(target: &str) -> io::Result<()> {
    shell_open(target, None)
}

pub fn launch(program: &Path, folder: &Path) -> io::Result<()> {
    shell_open(program, Some(folder))
}

/// The architecture of the computer, even if this program runs in the emulation for x64 programs.
pub fn native_arch() -> installwerk_core::Arch {
    use installwerk_core::Arch;
    use windows_sys::Win32::System::{
        SystemInformation::IMAGE_FILE_MACHINE_ARM64, Threading::IsWow64Process2,
    };
    let (mut process, mut native) = (0, 0);
    // SAFETY: both results have the right type.
    let ok = unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, &mut native) };
    if ok != 0 && native == IMAGE_FILE_MACHINE_ARM64 { Arch::Arm64 } else { Arch::compiled() }
}
