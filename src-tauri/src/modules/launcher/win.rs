use std::{
    collections::{HashMap, HashSet},
    fs::{File, OpenOptions},
    io, mem,
    os::windows::{fs::OpenOptionsExt, io::IntoRawHandle},
    path::{Path, PathBuf},
    process::Child,
    ptr,
    sync::Mutex,
};

use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE, STILL_ACTIVE},
    System::{
        IO::{CreateIoCompletionPort, GetQueuedCompletionStatus, OVERLAPPED},
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_CPU_RATE_CONTROL_ENABLE,
            JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP, JOB_OBJECT_LIMIT_JOB_MEMORY,
            JOBOBJECT_ASSOCIATE_COMPLETION_PORT, JOBOBJECT_CPU_RATE_CONTROL_INFORMATION,
            JOBOBJECT_NOTIFICATION_LIMIT_INFORMATION, JobObjectAssociateCompletionPortInformation,
            JobObjectCpuRateControlInformation, JobObjectNotificationLimitInformation,
            SetInformationJobObject,
        },
        SystemServices::{
            JOB_OBJECT_MSG_ABNORMAL_EXIT_PROCESS, JOB_OBJECT_MSG_EXIT_PROCESS,
            JOB_OBJECT_MSG_NOTIFICATION_LIMIT,
        },
        Threading::{
            CreateMutexW, GetExitCodeProcess, GetProcessTimes, INFINITE, OpenProcess,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
            QueryFullProcessImageNameW, TerminateProcess,
        },
    },
};

struct Handle(HANDLE);

unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn check(handle: HANDLE) -> io::Result<Handle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        Err(io::Error::last_os_error())
    } else {
        Ok(Handle(handle))
    }
}

const SINGLETON: &str = "ROBLOX_singletonEvent";

pub struct Singleton {
    _handle: Handle,
}

impl Singleton {
    pub fn claim() -> io::Result<Self> {
        Self::named(SINGLETON)
    }

    fn named(name: &str) -> io::Result<Self> {
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let raw = unsafe { CreateMutexW(ptr::null(), 0, wide.as_ptr()) };
        Ok(Self {
            _handle: check(raw)?,
        })
    }
}

pub struct FileLock {
    _files: Vec<File>,
}

impl FileLock {
    pub fn exclusive(paths: &[PathBuf]) -> io::Result<Self> {
        let open = |path: &PathBuf| {
            OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .share_mode(0)
                .open(path)
        };
        let _files = paths.iter().map(open).collect::<io::Result<_>>()?;
        Ok(Self { _files })
    }
}

pub struct Process {
    handle: Handle,
}

impl From<Child> for Process {
    fn from(child: Child) -> Self {
        Self {
            handle: Handle(child.into_raw_handle()),
        }
    }
}

impl Process {
    pub fn reopen(pid: u32, started: u64, exe: &str) -> Option<Self> {
        let access = PROCESS_SET_QUOTA | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION;
        let handle = check(unsafe { OpenProcess(access, 0, pid) }).ok()?;
        let process = Self { handle };
        let same = process.started() == Some(started)
            && process.exit_code().is_none()
            && process
                .exe_name()
                .is_some_and(|n| n.eq_ignore_ascii_case(exe));
        same.then_some(process)
    }

    pub fn raw(&self) -> HANDLE {
        self.handle.0
    }

    pub fn started(&self) -> Option<u64> {
        let mut times = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut times;
        let ok = unsafe { GetProcessTimes(self.raw(), created, exited, kernel, user) };
        (ok != 0)
            .then(|| (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
    }

    pub fn exit_code(&self) -> Option<i32> {
        let mut code = 0u32;
        let ok = unsafe { GetExitCodeProcess(self.raw(), &mut code) };
        (ok != 0 && code != STILL_ACTIVE as u32).then_some(code as i32)
    }

    pub fn exe_name(&self) -> Option<String> {
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(self.raw(), 0, path.as_mut_ptr(), &mut len) };
        if ok == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&path[..len as usize]);
        Some(Path::new(&path).file_name()?.to_string_lossy().into_owned())
    }

    pub fn kill(&self) {
        unsafe { TerminateProcess(self.raw(), 1) };
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum JobMessage {
    Exited { pid: u32, abnormal: bool },
    MemoryHigh { pid: u32 },
    Other,
}

pub struct ClientJob {
    port: Handle,
    jobs: Mutex<HashMap<u32, Handle>>,
    uncapped: Mutex<HashSet<u32>>,
}

fn set_info<T>(job: &Handle, class: i32, info: &T) -> io::Result<()> {
    let ok = unsafe {
        SetInformationJobObject(
            job.0,
            class,
            (info as *const T).cast(),
            mem::size_of::<T>() as u32,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

impl ClientJob {
    pub fn new() -> io::Result<Self> {
        let port =
            check(unsafe { CreateIoCompletionPort(INVALID_HANDLE_VALUE, ptr::null_mut(), 0, 1) })?;
        Ok(Self {
            port,
            jobs: Mutex::default(),
            uncapped: Mutex::default(),
        })
    }

    fn jobs(&self) -> std::sync::MutexGuard<'_, HashMap<u32, Handle>> {
        self.jobs.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn assign(&self, pid: u32, process: HANDLE) -> io::Result<()> {
        let job = check(unsafe { CreateJobObjectW(ptr::null(), ptr::null()) })?;
        let info = JOBOBJECT_ASSOCIATE_COMPLETION_PORT {
            CompletionKey: pid as usize as *mut _,
            CompletionPort: self.port.0,
        };
        set_info(&job, JobObjectAssociateCompletionPortInformation, &info)?;
        if unsafe { AssignProcessToJobObject(job.0, process) } == 0 {
            return Err(io::Error::last_os_error());
        }
        self.jobs().insert(pid, job);
        Ok(())
    }

    fn uncapped(&self) -> std::sync::MutexGuard<'_, HashSet<u32>> {
        self.uncapped.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn forget(&self, pid: u32) {
        self.jobs().remove(&pid);
        self.uncapped().remove(&pid);
    }

    pub fn never_cap(&self, pid: u32) {
        self.uncapped().insert(pid);
    }

    pub fn cpu_cap(&self, pid: u32, percent: Option<u32>) -> io::Result<()> {
        if self.uncapped().contains(&pid) {
            return Ok(());
        }
        let jobs = self.jobs();
        let job = jobs.get(&pid).ok_or(io::ErrorKind::NotFound)?;
        let mut info: JOBOBJECT_CPU_RATE_CONTROL_INFORMATION = unsafe { mem::zeroed() };
        if let Some(percent) = percent {
            info.ControlFlags =
                JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP;
            info.Anonymous.CpuRate = percent.clamp(1, 100) * 100;
        }
        set_info(job, JobObjectCpuRateControlInformation, &info)
    }

    pub fn memory_alert(&self, pid: u32, bytes: Option<u64>) -> io::Result<()> {
        let jobs = self.jobs();
        let job = jobs.get(&pid).ok_or(io::ErrorKind::NotFound)?;
        let mut info: JOBOBJECT_NOTIFICATION_LIMIT_INFORMATION = unsafe { mem::zeroed() };
        if let Some(bytes) = bytes {
            info.JobMemoryLimit = bytes;
            info.LimitFlags = JOB_OBJECT_LIMIT_JOB_MEMORY;
        }
        set_info(job, JobObjectNotificationLimitInformation, &info)
    }

    pub fn next(&self) -> io::Result<JobMessage> {
        let mut message = 0u32;
        let mut key = 0usize;
        let mut overlapped: *mut OVERLAPPED = ptr::null_mut();
        let ok = unsafe {
            GetQueuedCompletionStatus(
                self.port.0,
                &mut message,
                &mut key,
                &mut overlapped,
                INFINITE,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let pid = key as u32;
        let exited = overlapped as usize as u32 == pid;
        Ok(match message {
            JOB_OBJECT_MSG_EXIT_PROCESS if exited => JobMessage::Exited {
                pid,
                abnormal: false,
            },
            JOB_OBJECT_MSG_ABNORMAL_EXIT_PROCESS if exited => JobMessage::Exited {
                pid,
                abnormal: true,
            },
            JOB_OBJECT_MSG_NOTIFICATION_LIMIT => JobMessage::MemoryHigh { pid },
            _ => JobMessage::Other,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::windows::io::AsRawHandle, process::Command};

    fn exit_of(script: &str, kill: bool) -> (bool, Option<i32>) {
        let job = ClientJob::new().unwrap();
        let mut child = Command::new("cmd").args(["/C", script]).spawn().unwrap();
        let pid = child.id();
        job.assign(pid, child.as_raw_handle()).unwrap();
        if kill {
            child.kill().unwrap();
        }
        loop {
            match job.next().unwrap() {
                JobMessage::Exited { pid: p, abnormal } if p == pid => {
                    return (abnormal, child.wait().unwrap().code());
                }
                _ => continue,
            }
        }
    }

    #[test]
    fn job_reports_a_normal_exit() {
        assert_eq!(exit_of("ping -n 2 127.0.0.1 >NUL", false), (false, Some(0)));
    }

    #[test]
    fn job_reports_a_killed_process() {
        assert_eq!(exit_of("ping -n 30 127.0.0.1 >NUL", true), (false, Some(1)));
    }

    #[test]
    fn job_marks_a_crash_as_abnormal() {
        let (abnormal, code) = exit_of("exit -1073741819", false);
        assert!(abnormal);
        assert_eq!(code, Some(-1073741819));
    }

    #[test]
    fn caps_cpu_and_reports_high_memory() {
        let job = ClientJob::new().unwrap();
        let mut child = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "Start-Sleep 2; $a = New-Object byte[] 200MB; $a[0] = 1; Start-Sleep 3",
            ])
            .spawn()
            .unwrap();
        let pid = child.id();
        job.assign(pid, child.as_raw_handle()).unwrap();
        job.cpu_cap(pid, Some(20)).unwrap();
        job.cpu_cap(pid, None).unwrap();
        job.memory_alert(pid, Some(150 * 1024 * 1024)).unwrap();
        let mut high = false;
        loop {
            match job.next().unwrap() {
                JobMessage::MemoryHigh { pid: p } if p == pid => high = true,
                JobMessage::Exited { pid: p, .. } if p == pid => break,
                _ => {}
            }
        }
        child.wait().unwrap();
        assert!(high);
        assert!(job.cpu_cap(pid + 1, Some(20)).is_err());
        job.never_cap(pid + 1);
        assert!(job.cpu_cap(pid + 1, Some(20)).is_ok());
    }

    #[test]
    fn holding_the_singleton_stops_roblox_creating_its_event() {
        use windows_sys::Win32::System::Threading::CreateEventW;
        let name = format!("clover-singleton-{}", std::process::id());
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let event = || check(unsafe { CreateEventW(ptr::null(), 0, 0, wide.as_ptr()) });

        let roblox = event().unwrap();
        assert!(Singleton::named(&name).is_err());
        drop(roblox);
        let held = Singleton::named(&name).unwrap();
        assert!(Singleton::named(&name).is_ok());
        assert!(event().is_err());
        drop(held);
        assert!(event().is_ok());
    }

    #[test]
    fn file_lock_denies_reads_and_writes_until_dropped() {
        let path = std::env::temp_dir().join(format!("clover-lock-{}", std::process::id()));
        std::fs::write(&path, "a").unwrap();
        let lock = FileLock::exclusive(std::slice::from_ref(&path)).unwrap();
        assert!(std::fs::read(&path).is_err());
        assert!(std::fs::write(&path, "b").is_err());
        assert!(FileLock::exclusive(std::slice::from_ref(&path)).is_err());
        drop(lock);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a");
        std::fs::remove_file(path).unwrap();
    }
}
