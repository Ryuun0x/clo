use std::{io, mem};

use windows_sys::{
    Wdk::Graphics::Direct3D::{
        D3DKMT_SCHEDULINGPRIORITYCLASS_BELOW_NORMAL, D3DKMT_SCHEDULINGPRIORITYCLASS_NORMAL,
        D3DKMTSetProcessSchedulingPriorityClass,
    },
    Win32::{
        Foundation::{CloseHandle, FILETIME, HANDLE},
        System::{
            ProcessStatus::{
                K32EmptyWorkingSet, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
                PROCESS_MEMORY_COUNTERS_EX2,
            },
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::{
                BELOW_NORMAL_PRIORITY_CLASS, GetProcessTimes, IDLE_PRIORITY_CLASS,
                MEMORY_PRIORITY_INFORMATION, MEMORY_PRIORITY_NORMAL, MEMORY_PRIORITY_VERY_LOW,
                NORMAL_PRIORITY_CLASS, OpenProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
                PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
                PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_SET_QUOTA,
                ProcessMemoryPriority, ProcessPowerThrottling, SetPriorityClass,
                SetProcessAffinityMask, SetProcessInformation,
            },
        },
    },
};

use super::Priority;

const PROCESS_IO_PRIORITY: i32 = 33;
const IO_LOW: u32 = 1;
const IO_NORMAL: u32 = 2;

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtSetInformationProcess(
        process: HANDLE,
        class: i32,
        info: *const std::ffi::c_void,
        len: u32,
    ) -> i32;
}

struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn last_error() -> io::Error {
    io::Error::last_os_error()
}

pub fn tune(pid: u32, priority: Priority, efficiency: bool) -> io::Result<()> {
    let handle = unsafe { OpenProcess(PROCESS_SET_INFORMATION, 0, pid) };
    if handle.is_null() {
        return Err(last_error());
    }
    let handle = Owned(handle);
    let class = match priority {
        Priority::Normal => NORMAL_PRIORITY_CLASS,
        Priority::BelowNormal => BELOW_NORMAL_PRIORITY_CLASS,
        Priority::Idle => IDLE_PRIORITY_CLASS,
    };
    if unsafe { SetPriorityClass(handle.0, class) } == 0 {
        return Err(last_error());
    }
    let throttle = |mask: u32| {
        let on = if efficiency { mask } else { 0 };
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: mask,
            StateMask: on,
        };
        let ok = unsafe {
            SetProcessInformation(
                handle.0,
                ProcessPowerThrottling,
                (&raw const state).cast(),
                mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            )
        };
        if ok == 0 { Err(last_error()) } else { Ok(()) }
    };
    throttle(
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
    )
    .or_else(|_| throttle(PROCESS_POWER_THROTTLING_EXECUTION_SPEED))
}

pub fn give_way(pid: u32, on: bool) -> io::Result<()> {
    let handle = unsafe { OpenProcess(PROCESS_SET_INFORMATION, 0, pid) };
    if handle.is_null() {
        return Err(last_error());
    }
    let handle = Owned(handle);
    let memory = MEMORY_PRIORITY_INFORMATION {
        MemoryPriority: if on {
            MEMORY_PRIORITY_VERY_LOW
        } else {
            MEMORY_PRIORITY_NORMAL
        },
    };
    let ok = unsafe {
        SetProcessInformation(
            handle.0,
            ProcessMemoryPriority,
            (&raw const memory).cast(),
            mem::size_of::<MEMORY_PRIORITY_INFORMATION>() as u32,
        )
    };
    if ok == 0 {
        return Err(last_error());
    }
    let gpu = if on {
        D3DKMT_SCHEDULINGPRIORITYCLASS_BELOW_NORMAL
    } else {
        D3DKMT_SCHEDULINGPRIORITYCLASS_NORMAL
    };
    let io = if on { IO_LOW } else { IO_NORMAL };
    unsafe { D3DKMTSetProcessSchedulingPriorityClass(handle.0, gpu) };
    let status = unsafe {
        NtSetInformationProcess(
            handle.0,
            PROCESS_IO_PRIORITY,
            (&raw const io).cast(),
            mem::size_of::<u32>() as u32,
        )
    };
    if status < 0 {
        return Err(io::Error::other(format!(
            "disk priority refused: {status:#x}"
        )));
    }
    Ok(())
}

pub fn cpu_time_100ns(pid: u32) -> Option<u64> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let handle = Owned(handle);
    let mut t: [FILETIME; 4] = unsafe { mem::zeroed() };
    let [created, exited, kernel, user] = &mut t;
    (unsafe { GetProcessTimes(handle.0, created, exited, kernel, user) } != 0).then(|| {
        let ticks = |f: &FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
        ticks(&t[2]) + ticks(&t[3])
    })
}

#[derive(Debug, Clone, Copy)]
pub struct Memory {
    pub ram: u64,
    pub own_ram: u64,
    pub reserved: u64,
}

pub fn memory_of(pid: u32) -> Option<Memory> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let handle = Owned(handle);
    let mut c: PROCESS_MEMORY_COUNTERS_EX2 = unsafe { mem::zeroed() };
    let read = |c: &mut PROCESS_MEMORY_COUNTERS_EX2, size: usize| {
        c.cb = size as u32;
        let counters = (c as *mut PROCESS_MEMORY_COUNTERS_EX2).cast::<PROCESS_MEMORY_COUNTERS>();
        unsafe { K32GetProcessMemoryInfo(handle.0, counters, size as u32) != 0 }
    };
    let ok = read(&mut c, mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>())
        || read(&mut c, mem::size_of::<PROCESS_MEMORY_COUNTERS>());
    let mb = |bytes: usize| bytes as u64 / (1024 * 1024);
    ok.then(|| Memory {
        ram: mb(c.WorkingSetSize),
        own_ram: mb(if c.PrivateWorkingSetSize > 0 {
            c.PrivateWorkingSetSize
        } else {
            c.WorkingSetSize
        }),
        reserved: mb(c.PagefileUsage),
    })
}

pub fn working_set_mb(pid: u32) -> Option<u64> {
    memory_of(pid).map(|m| m.ram)
}

pub fn set_affinity(pid: u32, mask: u64) -> io::Result<()> {
    let handle = unsafe { OpenProcess(PROCESS_SET_INFORMATION, 0, pid) };
    if handle.is_null() {
        return Err(last_error());
    }
    let handle = Owned(handle);
    if unsafe { SetProcessAffinityMask(handle.0, mask as usize) } == 0 {
        return Err(last_error());
    }
    Ok(())
}

pub fn all_cores() -> u64 {
    let cores = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(64);
    if cores == 64 {
        u64::MAX
    } else {
        (1u64 << cores) - 1
    }
}

fn memory() -> Option<MEMORYSTATUSEX> {
    let mut status = MEMORYSTATUSEX {
        dwLength: mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..unsafe { mem::zeroed() }
    };
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status)
}

fn fullest(ram_pct: u32, total: u64, free: u64) -> u32 {
    let used = total.saturating_sub(free) * 100 / total.max(1);
    ram_pct.max(used as u32)
}

pub fn memory_load() -> Option<u32> {
    memory().map(|m| fullest(m.dwMemoryLoad, m.ullTotalPageFile, m.ullAvailPageFile))
}

pub fn free_memory() -> Option<u64> {
    memory().map(|m| m.ullAvailPageFile)
}

pub fn trim(pid: u32) -> io::Result<()> {
    let handle = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA,
            0,
            pid,
        )
    };
    if handle.is_null() {
        return Err(last_error());
    }
    let handle = Owned(handle);
    if unsafe { K32EmptyWorkingSet(handle.0) } == 0 {
        return Err(last_error());
    }
    Ok(())
}

pub fn pids_named(exe: &str) -> Vec<u32> {
    use windows_sys::Win32::{
        Foundation::INVALID_HANDLE_VALUE,
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
    };
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Vec::new();
    }
    let snapshot = Owned(snapshot);
    let mut entry = PROCESSENTRY32W {
        dwSize: mem::size_of::<PROCESSENTRY32W>() as u32,
        ..unsafe { mem::zeroed() }
    };
    let mut pids = Vec::new();
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
    while more {
        let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
        if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case(exe) {
            pids.push(entry.th32ProcessID);
        }
        more = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
    }
    pids
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::windows::io::AsRawHandle, process::Command};
    use windows_sys::Win32::System::Threading::GetPriorityClass;

    #[test]
    fn tunes_and_finds_a_process() {
        let mut child = Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        assert!(pids_named("PING.EXE").contains(&child.id()));

        tune(child.id(), Priority::Idle, true).unwrap();
        set_affinity(child.id(), 1).unwrap();
        set_affinity(child.id(), all_cores()).unwrap();
        assert!(memory_load().is_some_and(|l| l <= 100));
        assert_eq!(fullest(60, 77, 1), 98);
        assert_eq!(fullest(60, 77, 70), 60);
        assert_eq!(
            unsafe { GetPriorityClass(child.as_raw_handle()) },
            IDLE_PRIORITY_CLASS
        );

        assert!(working_set_mb(child.id()).is_some());
        assert!(cpu_time_100ns(child.id()).is_some());
        give_way(child.id(), true).unwrap();
        let mut memory = MEMORY_PRIORITY_INFORMATION { MemoryPriority: 0 };
        let read = unsafe {
            windows_sys::Win32::System::Threading::GetProcessInformation(
                child.as_raw_handle(),
                ProcessMemoryPriority,
                (&raw mut memory).cast(),
                mem::size_of::<MEMORY_PRIORITY_INFORMATION>() as u32,
            )
        };
        assert!(read != 0 && memory.MemoryPriority == MEMORY_PRIORITY_VERY_LOW);
        give_way(child.id(), false).unwrap();
        tune(child.id(), Priority::Normal, false).unwrap();
        assert_eq!(
            unsafe { GetPriorityClass(child.as_raw_handle()) },
            NORMAL_PRIORITY_CLASS
        );
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn trims_a_process_and_reads_its_memory() {
        let mut child = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "$b = New-Object byte[] 150MB; [Array]::Clear($b, 0, $b.Length); Start-Sleep 60; $b.Length",
            ])
            .spawn()
            .unwrap();
        let used = || working_set_mb(child.id()).unwrap_or(0);
        let grew = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            used() > 170
        });
        let full = memory_of(child.id());
        let trimmed = trim(child.id()).is_ok() && used() < 100;
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(grew && trimmed);
        assert!(full.is_some_and(|m| m.own_ram > 150 && m.own_ram <= m.ram && m.reserved > 150));
    }
}
