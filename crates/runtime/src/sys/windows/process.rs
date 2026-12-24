//! Running programs.

use std::{
    ffi::OsString,
    os::windows::{ffi::OsStringExt, process::CommandExt},
    path::PathBuf,
    time::Duration,
};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM},
        System::{
            ProcessStatus::EnumProcesses,
            Threading::{
                CREATE_NO_WINDOW, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
                WaitForSingleObject,
            },
        },
        UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE},
    },
    core::BOOL,
};

/// Commands of the installation must not open black windows.
pub fn hide_window(command: &mut std::process::Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}

/// All running programs whose file can be seen.
pub fn processes() -> Vec<(u32, PathBuf)> {
    let mut ids = vec![0u32; 4096];
    let mut size = 0;
    // SAFETY: the buffer has the announced size.
    if unsafe { EnumProcesses(ids.as_mut_ptr(), size_of_val(&ids[..]) as u32, &mut size) } == 0 {
        return Vec::new();
    }
    ids.truncate(size as usize / size_of::<u32>());
    ids.into_iter().filter(|id| *id != 0).filter_map(|id| Some((id, file_of(id)?))).collect()
}

fn file_of(id: u32) -> Option<PathBuf> {
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    // SAFETY: the handle is closed again; the buffer has the announced size.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut len);
        CloseHandle(process);
        (ok != 0).then(|| OsString::from_wide(&buffer[..len as usize]).into())
    }
}

/// A running program. As long as this exists, no other one gets its number.
pub struct Running(HANDLE);

impl Running {
    pub fn new(id: u32) -> Option<Self> {
        // SAFETY: has no preconditions.
        let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, id) };
        (!process.is_null()).then_some(Running(process))
    }

    /// Returns as soon as the program has ended, or when the time is up.
    pub fn wait(&self, patience: Duration) {
        // SAFETY: the handle is valid.
        unsafe { WaitForSingleObject(self.0, patience.as_millis() as u32) };
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // SAFETY: the handle is valid and used by nobody else.
        unsafe { CloseHandle(self.0) };
    }
}

/// Asks a program to end, as if its windows were closed, or ends it without asking.
pub fn end_process(id: u32, force: bool) {
    unsafe extern "system" fn close(window: HWND, wanted: LPARAM) -> BOOL {
        let mut id = 0;
        // SAFETY: Windows passes a valid window.
        unsafe {
            GetWindowThreadProcessId(window, &mut id);
            if id == wanted as u32 {
                PostMessageW(window, WM_CLOSE, 0, 0);
            }
        }
        1
    }
    // SAFETY: the callback only uses its arguments; the handle is closed again.
    unsafe {
        if !force {
            EnumWindows(Some(close), id as LPARAM);
            return;
        }
        let process = OpenProcess(PROCESS_TERMINATE, 0, id);
        if !process.is_null() {
            TerminateProcess(process, 1);
            CloseHandle(process);
        }
    }
}
