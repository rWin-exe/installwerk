//! Questions about the computer, and software of others: loading, checking and starting it.

use super::{is_admin, state_folder, wide};
use crate::engine::reason::Reason;
use anyhow::{Context, Result, bail, ensure};
use installwerk_core::manifest::{Requirements, Scope};
use std::{
    ffi::{OsString, c_void},
    fs::File,
    io::{self, Write},
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::{
    Wdk::System::SystemServices::RtlGetVersion,
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Networking::WinHttp::{
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_CONTENT_LENGTH,
            WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
            WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
            WinHttpSendRequest,
        },
        Security::{
            Cryptography::{CERT_NAME_ATTR_TYPE, CertGetNameStringW, szOID_ORGANIZATION_NAME},
            WinTrust::{
                WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_FILE_INFO, WTD_CHOICE_FILE,
                WTD_REVOKE_WHOLECHAIN, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
                WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData,
                WinVerifyTrust,
            },
        },
        Storage::FileSystem::FILE_SHARE_READ,
        System::{
            Console::{ENABLE_ECHO_INPUT, GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE, SetConsoleMode},
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX, OSVERSIONINFOW},
            Threading::{CREATE_NO_WINDOW, GetExitCodeProcess, INFINITE, WaitForSingleObject},
        },
        UI::{
            Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
};

fn build_number() -> u32 {
    // SAFETY: plain data with the announced size.
    unsafe {
        let mut info: OSVERSIONINFOW = std::mem::zeroed();
        info.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
        RtlGetVersion(&mut info);
        info.dwBuildNumber
    }
}

/// Names of the needed and the installed system if the latter is too old.
pub fn too_old(requirements: &Requirements) -> Option<(String, String)> {
    let (needed, found) = (requirements.windows?, build_number());
    let name = |build: u32| format!("Windows {} ({build})", if build >= 22000 { 11 } else { 10 });
    (found < needed).then(|| (name(needed), name(found)))
}

/// Memory of the computer in bytes.
pub fn memory() -> Option<u64> {
    // SAFETY: plain data with the announced size.
    unsafe {
        let mut info: MEMORYSTATUSEX = std::mem::zeroed();
        info.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut info) != 0).then_some(info.ullTotalPhys)
    }
}

pub fn registry_text(key: &str, name: &str) -> Option<String> {
    super::read_text(key, name)
}

/// Temporary files of an installation with administrator rights must not lie where others can change them.
pub fn private_base() -> PathBuf {
    if is_admin() { state_folder(Scope::Machine) } else { std::env::temp_dir() }
}

/// Creates a file where nothing may be yet. Folders for temporary files are private already.
pub fn create_private_file(path: &Path) -> io::Result<File> {
    File::create_new(path)
}

pub fn create_private(path: &Path) -> io::Result<()> {
    std::fs::create_dir(path)
}

/// As long as the result exists, the file can be read and started but not changed.
pub fn protect(path: &Path) -> io::Result<File> {
    File::options().read(true).share_mode(FILE_SHARE_READ).open(path)
}

/// A connection or request that is closed at the end.
struct Internet(*mut c_void);

impl Internet {
    fn new(handle: *mut c_void, what: &str) -> Result<Internet> {
        if handle.is_null() {
            return Err(io::Error::last_os_error()).with_context(|| format!("cannot {what}"));
        }
        Ok(Internet(handle))
    }
}

impl Drop for Internet {
    fn drop(&mut self) {
        // SAFETY: the handle belongs to us and is closed only here.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Loads a file over an encrypted connection, with the certificates and the proxy settings of Windows.
/// `step` receives finished and total bytes; zero means unknown.
pub fn fetch(url: &str, target: &Path, step: &mut dyn FnMut(u64, u64) -> Result<()>) -> Result<()> {
    let local = installwerk_core::update::is_local(url);
    let address = url.strip_prefix(if local { "http://" } else { "https://" });
    let address = address.context("only encrypted connections are allowed")?;
    let (host, path) = address.split_at(address.find('/').unwrap_or(address.len()));
    let (host, port) = match host.split_once(':') {
        Some((host, port)) => (host, port.parse().context("the port is not valid")?),
        None => (host, 443),
    };
    let ok = |result: i32| {
        if result == 0 { Err(io::Error::last_os_error()).context("the connection failed") } else { Ok(()) }
    };
    // SAFETY: all texts end with zero and live until the end of the function, all handles are valid.
    unsafe {
        let (name, host, path) =
            (wide("Installwerk"), wide(host), wide(if path.is_empty() { "/" } else { path }));
        let proxy = WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
        let session = Internet::new(WinHttpOpen(name.as_ptr(), proxy, null(), null(), 0), "open a session")?;
        let connection = Internet::new(WinHttpConnect(session.0, host.as_ptr(), port, 0), "connect")?;
        let flags = if local { 0 } else { WINHTTP_FLAG_SECURE };
        let request = WinHttpOpenRequest(connection.0, null(), path.as_ptr(), null(), null(), null(), flags);
        let request = Internet::new(request, "ask for the file")?;
        ok(WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0))?;
        ok(WinHttpReceiveResponse(request.0, null_mut()))?;
        let number = |what: u32| {
            let (mut value, mut size) = (0u32, size_of::<u32>() as u32);
            let kind = what | WINHTTP_QUERY_FLAG_NUMBER;
            let found =
                WinHttpQueryHeaders(request.0, kind, null(), (&raw mut value).cast(), &mut size, null_mut());
            if found == 0 { 0 } else { value }
        };
        let status = number(WINHTTP_QUERY_STATUS_CODE);
        ensure!(status == 200, "the server answered with {status}");
        let total = u64::from(number(WINHTTP_QUERY_CONTENT_LENGTH));
        let mut file = File::create(target)?;
        let mut buffer = vec![0u8; 1 << 16];
        let mut done = 0;
        loop {
            let mut read = 0;
            ok(WinHttpReadData(request.0, buffer.as_mut_ptr().cast(), buffer.len() as u32, &mut read))?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read as usize])?;
            done += u64::from(read);
            step(done, total)?;
        }
        ensure!(total == 0 || done == total, "the connection was interrupted");
        Ok(())
    }
}

/// The organisation whose valid signature a program carries.
pub fn signed_by(path: &Path) -> Option<String> {
    let path = wide(path);
    // SAFETY: plain data with the announced sizes; the state is released before the function returns.
    unsafe {
        let mut file: WINTRUST_FILE_INFO = std::mem::zeroed();
        file.cbStruct = size_of::<WINTRUST_FILE_INFO>() as u32;
        file.pcwszFilePath = path.as_ptr();
        let mut data: WINTRUST_DATA = std::mem::zeroed();
        data.cbStruct = size_of::<WINTRUST_DATA>() as u32;
        data.dwUIChoice = WTD_UI_NONE;
        data.fdwRevocationChecks = WTD_REVOKE_WHOLECHAIN;
        data.dwUnionChoice = WTD_CHOICE_FILE;
        data.Anonymous.pFile = &mut file;
        data.dwStateAction = WTD_STATEACTION_VERIFY;
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let valid = WinVerifyTrust(null_mut(), &mut action, (&raw mut data).cast()) == 0;
        let name = if valid { organisation(&data) } else { None };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(null_mut(), &mut action, (&raw mut data).cast());
        name
    }
}

/// # Safety
/// `data` must hold the state of a successful check.
unsafe fn organisation(data: &WINTRUST_DATA) -> Option<String> {
    // SAFETY: every pointer is checked before it is used.
    unsafe {
        let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
        let signer = (!provider.is_null()).then(|| WTHelperGetProvSignerFromChain(provider, 0, 0, 0))?;
        let certificate = (!signer.is_null()).then(|| WTHelperGetProvCertFromChain(signer, 0))?;
        let certificate = (!certificate.is_null()).then(|| (*certificate).pCert)?;
        let mut name = [0u16; 256];
        let len = CertGetNameStringW(
            certificate,
            CERT_NAME_ATTR_TYPE,
            0,
            szOID_ORGANIZATION_NAME.cast(),
            name.as_mut_ptr(),
            name.len() as u32,
        );
        // The length includes the zero at the end.
        (len > 1).then(|| OsString::from_wide(&name[..len as usize - 1]).to_string_lossy().into_owned())
    }
}

/// Runs the installer of another program and returns its result.
pub fn run_installer(path: &Path, args: &[String]) -> Result<i32> {
    let package = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("msi"));
    let quote = |text: &str| {
        if text.is_empty() || text.contains([' ', '\t']) { format!("\"{text}\"") } else { text.to_owned() }
    };
    let mut line: Vec<String> = args.iter().map(|a| quote(a)).collect();
    let program = if package {
        let own = ["/i".to_owned(), quote(&path.to_string_lossy()), "/qn".into(), "/norestart".into()];
        line.splice(0..0, own);
        PathBuf::from("msiexec.exe")
    } else {
        path.to_owned()
    };
    if is_admin() {
        let mut command = std::process::Command::new(&program);
        let status = command.raw_arg(line.join(" ")).creation_flags(CREATE_NO_WINDOW).status();
        let status = status.with_context(|| format!("cannot start {}", program.display()))?;
        return status.code().context("the program ended without a result");
    }
    // Windows asks for administrator rights if the program wants them; packages always need them.
    let (file, args) = (wide(&program), wide(line.join(" ")));
    let verb = wide(if package { "runas" } else { "open" });
    // SAFETY: plain data; all texts end with zero and live until the end of the function.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = args.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            bail!(Reason::NeedsAdmin);
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 0;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        Ok(code as i32)
    }
}

/// Letters stay invisible as long as this exists.
pub struct HiddenTyping {
    input: HANDLE,
    mode: Option<u32>,
}

pub fn hide_typing() -> HiddenTyping {
    // SAFETY: the handle belongs to the process; a failure only means that there is no console.
    unsafe {
        let input = GetStdHandle(STD_INPUT_HANDLE);
        let mut mode = 0;
        if GetConsoleMode(input, &mut mode) == 0 {
            return HiddenTyping { input, mode: None };
        }
        SetConsoleMode(input, mode & !ENABLE_ECHO_INPUT);
        HiddenTyping { input, mode: Some(mode) }
    }
}

impl Drop for HiddenTyping {
    fn drop(&mut self) {
        if let Some(mode) = self.mode {
            // SAFETY: restores what the console itself has reported.
            unsafe { SetConsoleMode(self.input, mode) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_programs_with_a_valid_signature_have_a_signer() {
        // Our own test program was never signed.
        assert_eq!(signed_by(&std::env::current_exe().unwrap()), None);
        // This one exists on the computers of the continuous integration.
        let signed = Path::new("C:\\Program Files\\dotnet\\dotnet.exe");
        if signed.is_file() {
            assert_eq!(signed_by(signed).as_deref(), Some("Microsoft Corporation"));
        }
    }

    #[test]
    fn protected_files_cannot_be_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("setup.exe");
        std::fs::write(&path, "x").unwrap();
        let guard = protect(&path).unwrap();
        assert!(std::fs::write(&path, "y").is_err() && std::fs::remove_file(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"x");
        drop(guard);
        std::fs::write(&path, "y").unwrap();
    }
}
