pub use std::process::Child;
use std::{
    ffi::{OsStr, OsString},
    io::{self, IsTerminal},
    os::windows::io::AsRawHandle,
    process::{Command, Stdio},
};
use whatdid_core::Usage;
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, FILETIME, HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation,
            WAIT_OBJECT_0,
        },
        Storage::FileSystem::{FILE_TYPE_PIPE, GetFileType},
        System::{
            Console::*,
            ProcessStatus::*,
            Threading::{
                GetProcessIoCounters, GetProcessTimes, INFINITE, IO_COUNTERS, WaitForSingleObject,
            },
        },
    },
    core::BOOL,
};

extern "system" fn handle(event: u32) -> BOOL {
    // The console also delivers the event to the child.
    let handled = event == CTRL_C_EVENT || event == CTRL_BREAK_EVENT;
    if handled {
        crate::record_interrupt(130);
        crate::cancel_post_run();
    }
    handled.into()
}
pub fn install_handlers() -> io::Result<()> {
    // SAFETY: handle has the console callback ABI and static lifetime.
    unsafe { SetConsoleCtrlHandler(Some(handle), true) }.map_err(io::Error::other)
}
pub fn spawn(program: &OsStr, args: &[OsString], redirect_stdout: bool) -> io::Result<Child> {
    spawn_inner(program, args, redirect_stdout, false)
}

/// Spawn a child for `--live` mode, routing child TTY output to `NUL` so it
/// does not overwrite the alternate-screen UI. Piped stdout is preserved.
pub fn spawn_live(program: &OsStr, args: &[OsString]) -> io::Result<Child> {
    spawn_inner(program, args, false, true)
}

fn spawn_inner(
    program: &OsStr,
    args: &[OsString],
    redirect_stdout: bool,
    quiet_tty: bool,
) -> io::Result<Child> {
    // Clear HANDLE_FLAG_INHERIT on our original std handles before spawn so
    // the child only receives the exact three stdio handles created by Command
    // (avoiding leaked duplicate pipe handles when bInheritHandles=TRUE).
    clear_inherit(STD_INPUT_HANDLE);
    clear_inherit(STD_OUTPUT_HANDLE);
    clear_inherit(STD_ERROR_HANDLE);

    let mut command = Command::new(program);
    command.args(args);
    if quiet_tty {
        command.stderr(Stdio::null());
        if io::stdout().is_terminal() {
            command.stdout(Stdio::null());
        }
    } else if redirect_stdout {
        command.stdout(Stdio::from(io::stderr()));
    }
    let child = command.spawn()?;
    drop(command);
    release_pipe(STD_INPUT_HANDLE, &[STD_OUTPUT_HANDLE, STD_ERROR_HANDLE]);
    if !redirect_stdout {
        release_pipe(STD_OUTPUT_HANDLE, &[STD_INPUT_HANDLE, STD_ERROR_HANDLE]);
    }
    Ok(child)
}

fn clear_inherit(slot: STD_HANDLE) {
    // SAFETY: clearing the inherit flag on our own valid standard handle does
    // not close it or affect I/O in this process.
    unsafe {
        if let Ok(handle) = GetStdHandle(slot)
            && !handle.is_invalid()
        {
            let _ = SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
        }
    }
}

fn release_pipe(slot: STD_HANDLE, others: &[STD_HANDLE]) {
    // SAFETY: the single-use CLI owns its standard handles. The child has
    // inherited separate references. Only close a non-aliased pipe after
    // detaching it from the parent's table. The control handler never does I/O.
    unsafe {
        let Ok(handle) = GetStdHandle(slot) else {
            return;
        };
        if handle.is_invalid() || GetFileType(handle) != FILE_TYPE_PIPE {
            return;
        }
        if others
            .iter()
            .any(|&id| GetStdHandle(id).is_ok_and(|h| !h.is_invalid() && h == handle))
        {
            return;
        }
        let _ = SetStdHandle(slot, HANDLE::default());
        let _ = CloseHandle(handle);
    }
}

fn nanos(t: FILETIME) -> Option<u64> {
    ((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)).checked_mul(100)
}
pub fn wait_for_exit(child: &Child) -> bool {
    // SAFETY: the child owns the process handle throughout this wait.
    unsafe { WaitForSingleObject(HANDLE(child.as_raw_handle()), INFINITE) == WAIT_OBJECT_0 }
}

fn accounting(h: HANDLE) -> (Usage, Option<u64>, Option<u64>) {
    let mut times = [FILETIME::default(); 4];
    let [start, end, kernel, user] = &mut times;
    let mut mem = PROCESS_MEMORY_COUNTERS::default();
    let mut usage = Usage::default();
    let mut birth = None;
    // SAFETY: callers retain the live process handle, outputs are distinct and sized correctly.
    unsafe {
        if GetProcessTimes(h, start, end, kernel, user).is_ok() {
            birth = Some((u64::from(start.dwHighDateTime) << 32) | u64::from(start.dwLowDateTime));
            usage.user_cpu_ns = nanos(*user);
            usage.system_cpu_ns = nanos(*kernel);
        }
        if GetProcessMemoryInfo(h, &mut mem, size_of::<PROCESS_MEMORY_COUNTERS>() as u32).is_ok()
            && mem.PeakWorkingSetSize > 0
        {
            usage.peak_memory_bytes = Some(mem.PeakWorkingSetSize as u64);
        }
    }
    (
        usage,
        (mem.WorkingSetSize > 0).then_some(mem.WorkingSetSize as u64),
        birth,
    )
}

pub const IO_SOURCE: &str = "windows_process_io";
pub fn sample(child: &Child) -> whatdid_core::Counters {
    counters(HANDLE(child.as_raw_handle())).0
}
pub fn sample_pid(pid: u32) -> whatdid_core::Counters {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: only a successful OpenProcess returns an owned process handle.
    let Ok(raw) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return whatdid_core::Counters::default();
    };
    // SAFETY: transfer the successful OpenProcess result exactly once.
    let handle = unsafe { OwnedHandle::from_raw_handle(raw.0) };
    counters(HANDLE(handle.as_raw_handle())).0
}
pub fn process_alive(pid: u32) -> bool {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE};
    // SAFETY: only a successful OpenProcess returns an owned process handle.
    let Ok(raw) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else {
        return false;
    };
    // SAFETY: transfer the successful OpenProcess result exactly once.
    let handle = unsafe { OwnedHandle::from_raw_handle(raw.0) };
    // SAFETY: the owned handle permits a zero-timeout wait. Exit code 259
    // is also a legitimate final status, so never infer liveness from it.
    unsafe {
        WaitForSingleObject(HANDLE(handle.as_raw_handle()), 0)
            == windows::Win32::Foundation::WAIT_TIMEOUT
    }
}
pub fn process_name(pid: u32) -> Option<String> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    // SAFETY: snapshot handle is owned and closed on drop.
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let _snapshot = OwnedHandle::from_raw_handle(handle.0);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut next = Process32FirstW(handle, &mut entry);
        while next.is_ok() {
            if entry.th32ProcessID == pid {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                return Some(String::from_utf16_lossy(&entry.szExeFile[..len]));
            }
            next = Process32NextW(handle, &mut entry);
        }
    }
    None
}
pub fn processes_by_pid(pid: u32) -> whatdid_core::ProcessScan {
    use std::collections::HashMap;
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows::Win32::System::{
        Diagnostics::ToolHelp::*,
        Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    };
    let mut entries = HashMap::new();
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    // SAFETY: successful snapshots transfer ownership once. The initialized
    // structure carries its ABI size and remains live during enumeration.
    unsafe {
        let Ok(handle) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return whatdid_core::ProcessScan {
                incomplete: true,
                ..Default::default()
            };
        };
        let _snapshot = OwnedHandle::from_raw_handle(handle.0);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut next = Process32FirstW(handle, &mut entry);
        while next.is_ok() {
            let current = entry.th32ProcessID;
            children
                .entry(entry.th32ParentProcessID)
                .or_default()
                .push(current);
            entries.insert(current, entry);
            next = Process32NextW(handle, &mut entry);
        }
    }
    crate::descendants(
        pid,
        |current| {
            let entry = entries.get(&current)?;
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            // SAFETY: only a successful open returns an owned process handle.
            let handle = unsafe {
                OwnedHandle::from_raw_handle(
                    OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, current)
                        .ok()?
                        .0,
                )
            };
            let (counters, birth) = counters(HANDLE(handle.as_raw_handle()));
            Some(whatdid_core::ProcessReading {
                pid: current,
                parent: entry.th32ParentProcessID,
                birth: birth?,
                name,
                counters,
            })
        },
        |current| Some(children.remove(&current).unwrap_or_default()),
    )
}
fn counters(h: HANDLE) -> (whatdid_core::Counters, Option<u64>) {
    let (usage, rss_bytes, birth) = accounting(h);
    let mut io = IO_COUNTERS::default();
    // SAFETY: callers retain the process handle and io is a writable IO_COUNTERS.
    let ok = unsafe { GetProcessIoCounters(h, &mut io) }.is_ok();
    (
        whatdid_core::Counters {
            cpu_ns: usage
                .user_cpu_ns
                .zip(usage.system_cpu_ns)
                .and_then(|(a, b)| a.checked_add(b)),
            rss_bytes,
            read_bytes: ok.then_some(io.ReadTransferCount),
            write_bytes: ok.then_some(io.WriteTransferCount),
        },
        birth,
    )
}
pub fn wait(mut child: Child) -> io::Result<(i32, Option<i32>, Usage)> {
    let code = child
        .wait()?
        .code()
        .ok_or_else(|| io::Error::other("missing exit code"))?;
    Ok((code, None, accounting(HANDLE(child.as_raw_handle())).0))
}

pub fn child_id(child: &Child) -> u32 {
    child.id()
}

pub fn processes(child: &Child) -> whatdid_core::ProcessScan {
    processes_by_pid(child.id())
}

pub fn terminal_size() -> Option<(usize, usize)> {
    let mut info = CONSOLE_SCREEN_BUFFER_INFO::default();
    // SAFETY: query the borrowed standard handle into a valid output buffer.
    unsafe {
        GetConsoleScreenBufferInfo(GetStdHandle(STD_ERROR_HANDLE).ok()?, &mut info).ok()?;
    }
    let cols = usize::try_from(info.srWindow.Right - info.srWindow.Left + 1).ok()?;
    let rows = usize::try_from(info.srWindow.Bottom - info.srWindow.Top + 1).ok()?;
    (cols > 0 && rows > 0).then_some((cols, rows))
}

pub fn width() -> Option<usize> {
    terminal_size().map(|(cols, _)| cols)
}

pub struct RawTerminal(std::fs::File);

impl RawTerminal {
    pub fn enter() -> io::Result<Option<Self>> {
        // Read input records directly without changing console modes or stdin.
        std::fs::File::open("CONIN$").map(Self).map(Some)
    }

    pub fn poll_key(&self, timeout: std::time::Duration) -> Option<crate::Key> {
        let input = HANDLE(self.0.as_raw_handle());
        let mut record = [INPUT_RECORD::default()];
        let mut count = 0;
        let ms = timeout.as_millis().min(u128::from(INFINITE - 1)) as u32;
        // SAFETY: self owns the handle, the single-record slice and count are
        // writable, and only a returned KEY_EVENT permits reading KeyEvent.
        unsafe {
            if WaitForSingleObject(input, ms) != WAIT_OBJECT_0 {
                return None;
            }
            ReadConsoleInputW(input, &mut record, &mut count).ok()?;
            if count != 1 || u32::from(record[0].EventType) != KEY_EVENT {
                return None;
            }
            let key = record[0].Event.KeyEvent;
            if !key.bKeyDown.as_bool() {
                return None;
            }
            match key.wVirtualKeyCode {
                0x26 => Some(crate::Key::Up),
                0x28 => Some(crate::Key::Down),
                _ => crate::decode_key(&[u8::try_from(key.uChar.UnicodeChar).ok()?]),
            }
        }
    }
}
