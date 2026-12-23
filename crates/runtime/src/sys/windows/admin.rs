//! The engine with administrator rights and the connection to it.

use super::{Rules, wide};
use crate::{
    elevate::{Reader, Writer},
    engine::reason::Reason,
};
use anyhow::{Result, ensure};
use std::{
    fs::File,
    hash::{BuildHasher, Hasher},
    io,
    os::windows::io::{FromRawHandle, RawHandle},
    path::Path,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
    Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, PIPE_ACCESS_OUTBOUND},
    System::{
        Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT},
        Threading::WaitForSingleObject,
    },
    UI::{
        Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
        WindowsAndMessaging::SW_HIDE,
    },
};

/// Two pipes, one for each direction: Windows does not read and write the same one at the same time.
pub struct Listener {
    name: String,
    answers: File,
    orders: File,
}

fn pipe(name: &str, direction: u32) -> io::Result<File> {
    // Answers may contain passwords. Without rules of their own, everybody could read from pipes.
    let rules = Rules::new("D:P(A;;GA;;;OW)(A;;GA;;;BA)(A;;GA;;;SY)")?;
    // SAFETY: the text ends with zero; the rules live until the end; the file takes over the handle.
    unsafe {
        let handle = CreateNamedPipeW(
            wide(name).as_ptr(),
            direction | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            1 << 16,
            1 << 16,
            0,
            &rules.attributes(),
        );
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(File::from_raw_handle(handle as RawHandle))
    }
}

fn wait_for_client(pipe: &File) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    // SAFETY: the handle is a pipe that was created by us.
    if unsafe { ConnectNamedPipe(pipe.as_raw_handle() as HANDLE, std::ptr::null_mut()) } != 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    // The client was faster.
    if error.raw_os_error() == Some(ERROR_PIPE_CONNECTED as i32) { Ok(()) } else { Err(error) }
}

impl Listener {
    pub fn new() -> io::Result<Self> {
        // Random, so that no other program can guess the name and be there first.
        let random = std::hash::RandomState::new().build_hasher().finish();
        let name = format!("\\\\.\\pipe\\installwerk-{}-{random:x}", std::process::id());
        Ok(Listener {
            answers: pipe(&format!("{name}-answers"), PIPE_ACCESS_INBOUND)?,
            orders: pipe(&format!("{name}-orders"), PIPE_ACCESS_OUTBOUND)?,
            name,
        })
    }

    pub fn address(&self) -> String {
        self.name.clone()
    }

    pub fn accept(self) -> io::Result<(Reader, Writer)> {
        wait_for_client(&self.answers)?;
        wait_for_client(&self.orders)?;
        Ok((Box::new(self.answers), Box::new(self.orders)))
    }
}

pub fn connect(address: &str) -> io::Result<(Reader, Writer)> {
    let open = |suffix: &str, write: bool| {
        let start = Instant::now();
        loop {
            match File::options().read(!write).write(write).open(format!("{address}-{suffix}")) {
                Err(e) if start.elapsed() > Duration::from_secs(10) => return Err(e),
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
                file => return file,
            }
        }
    };
    let answers = open("answers", true)?;
    let orders = open("orders", false)?;
    Ok((Box::new(orders), Box::new(answers)))
}

pub struct Elevated(HANDLE);

impl Elevated {
    pub fn has_ended(&mut self) -> bool {
        // SAFETY: the handle belongs to us.
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }
}

impl Drop for Elevated {
    fn drop(&mut self) {
        // SAFETY: the handle belongs to us and is closed only here.
        unsafe { CloseHandle(self.0) };
    }
}

/// Starts the engine with administrator rights. Windows shows its usual question.
pub fn run_as_admin(exe: &Path, address: &str, _: &str) -> Result<Elevated> {
    let (verb, file, args) = (wide("runas"), wide(exe), wide(format!("--engine {address}")));
    // SAFETY: plain data; all texts end with zero and live until the call returns.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = args.as_ptr();
        info.nShow = SW_HIDE;
        // The only common failure is that somebody has declined.
        ensure!(ShellExecuteExW(&mut info) != 0 && !info.hProcess.is_null(), Reason::NeedsAdmin);
        Ok(Elevated(info.hProcess))
    }
}

/// Windows passes the rights of the folder on to new files.
pub fn give_to_user(_: &Path) {}
