//! The command owns a job on Windows or a new process group on Unix.
//! This bounds ordinary subprocesses, including compilers and workload helpers.
use std::process::{Child, Command};

pub fn configure(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = command;
}

#[cfg(windows)]
pub fn attach(child: &Child) -> std::io::Result<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::JobObjects::*;
    // SAFETY: the job is unnamed and non-inheritable. We take ownership of
    // its only handle immediately. The child and limit data outlive the calls.
    unsafe {
        let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if raw.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let job = OwnedHandle::from_raw_handle(raw);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            raw,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            std::mem::size_of_val(&limits) as u32,
        ) == 0
            || AssignProcessToJobObject(raw, child.as_raw_handle()) == 0
        {
            return Err(std::io::Error::last_os_error());
        }
        Ok(job)
    }
}

#[cfg(unix)]
pub fn abort(child: &Child) {
    // SAFETY: the still-unreaped child is leader of the group created above.
    // A negative group ID targets only that group.
    if let Ok(id) = i32::try_from(child.id())
        && id > 1
    {
        unsafe {
            libc::kill(-id, libc::SIGKILL);
        }
    }
}
