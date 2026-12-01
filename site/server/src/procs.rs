//! Killing a bot this program started. The release's TradebotRBX is one file
//! but two processes: the first unpacks it, then runs the real bot as a copy
//! of itself. Killing only the first would leave the bot trading.

use std::process::Child;
use std::time::{Duration, Instant};

/// How long the outer process gets to clean up once its copy is gone.
const CLEANUP_WAIT: Duration = Duration::from_secs(3);

/// Kills the bot's inner process. The outer one then deletes what it unpacked
/// and exits by itself. Returns whether there was one.
pub(crate) fn kill_inner(child: &Child) -> bool {
    let copies = sys::copies(child.id());
    copies.iter().for_each(|pid| sys::kill(*pid));
    !copies.is_empty()
}

/// Kills the bot and waits until it's gone.
pub(crate) fn kill_all(child: &mut Child) {
    if kill_inner(child) {
        let started = Instant::now();
        while started.elapsed() < CLEANUP_WAIT {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        kill_inner(child);
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(target_os = "linux")]
mod sys {
    /// The processes `parent` started that run the same program.
    pub fn copies(parent: u32) -> Vec<u32> {
        let exe = |pid: u32| std::fs::read_link(format!("/proc/{pid}/exe")).ok();
        let Some(own) = exe(parent) else { return Vec::new() };
        let Ok(dir) = std::fs::read_dir("/proc") else { return Vec::new() };
        dir.filter_map(|e| e.ok()?.file_name().to_str()?.parse::<u32>().ok())
            .filter(|pid| parent_of(*pid) == Some(parent) && exe(*pid).as_ref() == Some(&own))
            .collect()
    }

    /// From `/proc/PID/stat`: "pid (name) state ppid ...". The name can hold
    /// spaces and brackets, so read after the last one.
    fn parent_of(pid: u32) -> Option<u32> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
    }

    pub fn kill(pid: u32) {
        // SAFETY: kill(2) with a standard signal
        unsafe {
            libc::kill(pid as libc::pid_t, libc::SIGKILL);
        }
    }
}

#[cfg(windows)]
mod sys {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};

    /// The processes `parent` started that run the same program. By name too:
    /// Windows reuses process ids, so a parent id alone could be an old one.
    pub fn copies(parent: u32) -> Vec<u32> {
        let all = processes();
        let Some(own) = all.iter().find(|p| p.th32ProcessID == parent).map(|p| p.szExeFile) else {
            return Vec::new();
        };
        all.iter().filter(|p| p.th32ParentProcessID == parent && p.szExeFile == own).map(|p| p.th32ProcessID).collect()
    }

    fn processes() -> Vec<PROCESSENTRY32W> {
        let mut found = Vec::new();
        // SAFETY: the entry is zeroed with its size set, as the API asks, and
        // the snapshot is closed once
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return found;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snapshot, &mut entry);
            while more != 0 {
                // What's after the name's end is left over from other entries
                let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
                entry.szExeFile[end..].fill(0);
                found.push(entry);
                more = Process32NextW(snapshot, &mut entry);
            }
            CloseHandle(snapshot);
        }
        found
    }

    pub fn kill(pid: u32) {
        // SAFETY: the handle is checked before use and closed once
        unsafe {
            let process = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !process.is_null() {
                TerminateProcess(process, 1);
                CloseHandle(process);
            }
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod sys {
    pub fn copies(_parent: u32) -> Vec<u32> {
        Vec::new()
    }

    pub fn kill(_pid: u32) {}
}
