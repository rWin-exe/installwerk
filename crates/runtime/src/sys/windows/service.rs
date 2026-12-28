//! Background services.

use super::{Running, wide};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    io,
    ptr::{null, null_mut},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_MORE_DATA, ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_DOES_NOT_EXIST,
        ERROR_SERVICE_NOT_ACTIVE,
    },
    System::Services::{
        ChangeServiceConfig2W, ChangeServiceConfigW, CloseServiceHandle, ControlService, CreateServiceW,
        DeleteService, ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW, OpenSCManagerW, OpenServiceW,
        QUERY_SERVICE_CONFIGW, QueryServiceConfigW, QueryServiceStatus, QueryServiceStatusEx,
        SC_ENUM_PROCESS_INFO, SC_HANDLE, SC_MANAGER_CONNECT, SC_MANAGER_CREATE_SERVICE,
        SC_MANAGER_ENUMERATE_SERVICE, SC_STATUS_PROCESS_INFO, SERVICE_ACTIVE, SERVICE_ALL_ACCESS,
        SERVICE_AUTO_START, SERVICE_CONFIG_DESCRIPTION, SERVICE_CONTROL_STOP, SERVICE_DEMAND_START,
        SERVICE_DESCRIPTIONW, SERVICE_ERROR_NORMAL, SERVICE_NO_CHANGE, SERVICE_QUERY_CONFIG,
        SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_STATUS, SERVICE_STATUS_PROCESS, SERVICE_STOPPED,
        SERVICE_WIN32, SERVICE_WIN32_OWN_PROCESS, StartServiceW,
    },
};

#[derive(Clone, Debug, PartialEq)]
pub struct Service {
    pub name: String,
    pub label: String,
    pub description: String,
    /// Program and arguments, quoted for Windows.
    pub command: String,
    pub automatic: bool,
    pub everyone: bool,
}

#[derive(Serialize, Deserialize)]
struct Config {
    command: String,
    automatic: bool,
}

struct Handle(SC_HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: opened by us, closed only here.
        unsafe { CloseServiceHandle(self.0) };
    }
}

fn manager(access: u32) -> Result<Handle> {
    // SAFETY: null means this computer and the usual database.
    let handle = unsafe { OpenSCManagerW(null(), null(), access) };
    ensure!(!handle.is_null(), io::Error::last_os_error());
    Ok(Handle(handle))
}

fn open(name: &str, access: u32) -> Result<Option<Handle>> {
    let manager = manager(SC_MANAGER_CONNECT)?;
    // SAFETY: the text ends with zero.
    let handle = unsafe { OpenServiceW(manager.0, wide(name).as_ptr(), access) };
    if !handle.is_null() {
        return Ok(Some(Handle(handle)));
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(ERROR_SERVICE_DOES_NOT_EXIST as i32) {
        Ok(None)
    } else {
        Err(error.into())
    }
}

fn state(service: &Handle) -> Result<u32> {
    // SAFETY: plain data that the call fills in.
    unsafe {
        let mut status: SERVICE_STATUS = std::mem::zeroed();
        ensure!(QueryServiceStatus(service.0, &mut status) != 0, io::Error::last_os_error());
        Ok(status.dwCurrentState)
    }
}

fn wait_for(service: &Handle, wanted: u32) -> Result<()> {
    let start = Instant::now();
    while state(service)? != wanted {
        ensure!(start.elapsed() < Duration::from_secs(30), "the service does not react");
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

impl Service {
    /// The configuration of an existing service of this name.
    pub fn current(&self) -> Result<Option<String>> {
        let Some(service) = open(&self.name, SERVICE_QUERY_CONFIG)? else { return Ok(None) };
        let mut needed = 0;
        // SAFETY: the first call asks for the size. The buffer consists of large units, so it is aligned.
        unsafe {
            QueryServiceConfigW(service.0, null_mut(), 0, &mut needed);
            let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
            let config: *mut QUERY_SERVICE_CONFIGW = buffer.as_mut_ptr().cast();
            ensure!(
                QueryServiceConfigW(service.0, config, needed, &mut needed) != 0,
                io::Error::last_os_error()
            );
            let text = (*config).lpBinaryPathName;
            let len = (0..).take_while(|&i| *text.add(i) != 0).count();
            let command = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
            let automatic = (*config).dwStartType == SERVICE_AUTO_START;
            Ok(Some(serde_json::to_string(&Config { command, automatic })?))
        }
    }

    pub fn install(&self) -> Result<()> {
        let start = if self.automatic { SERVICE_AUTO_START } else { SERVICE_DEMAND_START };
        if self.current()?.is_some() {
            configure(&self.name, &self.command, self.automatic)?;
        } else {
            let manager = manager(SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE)?;
            // SAFETY: all texts end with zero and live until the call returns.
            let handle = unsafe {
                CreateServiceW(
                    manager.0,
                    wide(&self.name).as_ptr(),
                    wide(&self.label).as_ptr(),
                    SERVICE_ALL_ACCESS,
                    SERVICE_WIN32_OWN_PROCESS,
                    start,
                    SERVICE_ERROR_NORMAL,
                    wide(&self.command).as_ptr(),
                    null(),
                    null_mut(),
                    null(),
                    null(),
                    null(),
                )
            };
            ensure!(!handle.is_null(), io::Error::last_os_error());
            drop(Handle(handle));
        }
        if let Some(service) = open(&self.name, SERVICE_ALL_ACCESS)? {
            let mut text = wide(&self.description);
            let info = SERVICE_DESCRIPTIONW { lpDescription: text.as_mut_ptr() };
            // SAFETY: the structure belongs to this kind of information.
            unsafe { ChangeServiceConfig2W(service.0, SERVICE_CONFIG_DESCRIPTION, (&raw const info).cast()) };
        }
        if self.automatic { start_service(&self.name, true) } else { Ok(()) }
    }
}

fn configure(name: &str, command: &str, automatic: bool) -> Result<()> {
    let service = open(name, SERVICE_ALL_ACCESS)?.context("the service has disappeared")?;
    // SAFETY: the text ends with zero; null leaves the other settings as they are.
    let ok = unsafe {
        ChangeServiceConfigW(
            service.0,
            SERVICE_NO_CHANGE,
            if automatic { SERVICE_AUTO_START } else { SERVICE_DEMAND_START },
            SERVICE_NO_CHANGE,
            wide(command).as_ptr(),
            null(),
            null_mut(),
            null(),
            null(),
            null(),
            null(),
        )
    };
    ensure!(ok != 0, io::Error::last_os_error());
    Ok(())
}

pub fn restore_service(name: &str, _: bool, before: &str) -> Result<()> {
    let config: Config = serde_json::from_str(before)?;
    configure(name, &config.command, config.automatic)
}

/// Programs that run as a service, no matter who has set them up.
pub fn service_processes(_: &[&str]) -> Vec<u32> {
    let mut ids = Vec::new();
    let Ok(manager) = manager(SC_MANAGER_ENUMERATE_SERVICE) else { return ids };
    // Windows fills 256 KB at most. The buffer consists of large units, so it is aligned.
    let mut buffer = vec![0u64; 32 * 1024];
    let mut next = 0;
    loop {
        let (mut needed, mut count) = (0, 0);
        // SAFETY: the buffer has the announced size and begins with as many entries as Windows has counted.
        unsafe {
            let ok = EnumServicesStatusExW(
                manager.0,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_ACTIVE,
                buffer.as_mut_ptr().cast(),
                size_of_val(&buffer[..]) as u32,
                &mut needed,
                &mut count,
                &mut next,
                null(),
            ) != 0;
            if !ok && io::Error::last_os_error().raw_os_error() != Some(ERROR_MORE_DATA as i32) {
                return ids;
            }
            let entries: *const ENUM_SERVICE_STATUS_PROCESSW = buffer.as_ptr().cast();
            let entries = std::slice::from_raw_parts(entries, count as usize);
            ids.extend(entries.iter().map(|e| e.ServiceStatusProcess.dwProcessId));
            if ok {
                return ids;
            }
        }
    }
}

pub fn is_service_running(name: &str, _: bool) -> bool {
    matches!(open(name, SERVICE_QUERY_STATUS), Ok(Some(s)) if state(&s).is_ok_and(|s| s == SERVICE_RUNNING))
}

/// Services that run have nothing to wait for on Windows.
pub fn is_service_awake(name: &str, everyone: bool) -> bool {
    is_service_running(name, everyone)
}

pub fn start_service(name: &str, _: bool) -> Result<()> {
    let service = open(name, SERVICE_ALL_ACCESS)?.context("the service does not exist")?;
    // SAFETY: no arguments are passed.
    if unsafe { StartServiceW(service.0, 0, null()) } == 0 {
        let error = io::Error::last_os_error();
        ensure!(error.raw_os_error() == Some(ERROR_SERVICE_ALREADY_RUNNING as i32), error);
    }
    wait_for(&service, SERVICE_RUNNING)
}

/// The program behind a running service.
fn process(service: &Handle) -> Option<Running> {
    // SAFETY: the structure belongs to this kind of information and has the announced size.
    unsafe {
        let mut status: SERVICE_STATUS_PROCESS = std::mem::zeroed();
        let (size, mut needed) = (size_of_val(&status) as u32, 0);
        let buffer = (&raw mut status).cast();
        let ok = QueryServiceStatusEx(service.0, SC_STATUS_PROCESS_INFO, buffer, size, &mut needed) != 0;
        (ok && status.dwProcessId != 0).then(|| Running::new(status.dwProcessId))?
    }
}

pub fn stop_service(name: &str, _: bool) -> Result<()> {
    let Some(service) = open(name, SERVICE_ALL_ACCESS)? else { return Ok(()) };
    let process = process(&service);
    // SAFETY: plain data that the call fills in.
    unsafe {
        let mut status: SERVICE_STATUS = std::mem::zeroed();
        if ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) == 0 {
            let error = io::Error::last_os_error();
            ensure!(error.raw_os_error() == Some(ERROR_SERVICE_NOT_ACTIVE as i32), error);
        }
    }
    wait_for(&service, SERVICE_STOPPED)?;
    // Services count as stopped while their programs are still ending. Until then, nobody can delete the files.
    if let Some(process) = process {
        process.wait(Duration::from_secs(10));
    }
    Ok(())
}

pub fn remove_service(name: &str, everyone: bool) -> Result<()> {
    if is_service_running(name, everyone) {
        stop_service(name, everyone)?;
    }
    if let Some(service) = open(name, SERVICE_ALL_ACCESS)? {
        // SAFETY: the handle is valid.
        ensure!(unsafe { DeleteService(service.0) } != 0, io::Error::last_os_error());
    }
    Ok(())
}
