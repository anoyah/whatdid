use std::{
    ffi::{OsStr, OsString},
    io,
    os::windows::io::AsRawHandle,
    process::{Child, Command, Stdio},
};
use whatdid_core::Usage;
use windows::{
    Win32::{
        Foundation::{CloseHandle, FILETIME, HANDLE, WAIT_OBJECT_0},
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
        crate::cancel_post_run();
    }
    handled.into()
}
pub fn install_handlers() -> io::Result<()> {
    // SAFETY: handle has the console callback ABI and static lifetime.
    unsafe { SetConsoleCtrlHandler(Some(handle), true) }.map_err(io::Error::other)
}
pub fn spawn(program: &OsStr, args: &[OsString], redirect_stdout: bool) -> io::Result<Child> {
    let mut command = Command::new(program);
    command.args(args);
    if redirect_stdout {
        command.stdout(Stdio::from(io::stderr()));
    }
    let child = command.spawn()?;
    drop(command);
    release_pipe(STD_INPUT_HANDLE, STD_OUTPUT_HANDLE);
    if !redirect_stdout {
        release_pipe(STD_OUTPUT_HANDLE, STD_INPUT_HANDLE);
    }
    Ok(child)
}

fn release_pipe(slot: STD_HANDLE, other: STD_HANDLE) {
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
        if [other, STD_ERROR_HANDLE]
            .iter()
            .any(|&id| GetStdHandle(id).is_ok_and(|h| h == handle))
        {
            return;
        }
        if SetStdHandle(slot, HANDLE::default()).is_ok() {
            let _ = CloseHandle(handle);
        }
    }
}

fn nanos(t: FILETIME) -> Option<u64> {
    ((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)).checked_mul(100)
}
pub fn wait_for_exit(child: &Child) -> bool {
    // SAFETY: the child owns the process handle throughout this wait.
    unsafe { WaitForSingleObject(HANDLE(child.as_raw_handle()), INFINITE) == WAIT_OBJECT_0 }
}

fn accounting(child: &Child) -> (Usage, Option<u64>) {
    let h = HANDLE(child.as_raw_handle());
    let mut times = [FILETIME::default(); 4];
    let [start, end, kernel, user] = &mut times;
    let mut mem = PROCESS_MEMORY_COUNTERS::default();
    let mut usage = Usage::default();
    // SAFETY: child owns the live process handle, all outputs are distinct and sized correctly.
    unsafe {
        if GetProcessTimes(h, start, end, kernel, user).is_ok() {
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
    )
}

pub const IO_SOURCE: &str = "windows_process_io";
pub fn sample(child: &Child) -> whatdid_core::Counters {
    let (usage, rss_bytes) = accounting(child);
    let mut io = IO_COUNTERS::default();
    // SAFETY: the child handle stays open and io is a writable IO_COUNTERS.
    let ok = unsafe { GetProcessIoCounters(HANDLE(child.as_raw_handle()), &mut io) }.is_ok();
    whatdid_core::Counters {
        cpu_ns: usage
            .user_cpu_ns
            .zip(usage.system_cpu_ns)
            .and_then(|(a, b)| a.checked_add(b)),
        rss_bytes,
        read_bytes: ok.then_some(io.ReadTransferCount),
        write_bytes: ok.then_some(io.WriteTransferCount),
    }
}
pub fn wait(mut child: Child) -> io::Result<(i32, Option<i32>, Usage)> {
    let code = child
        .wait()?
        .code()
        .ok_or_else(|| io::Error::other("missing exit code"))?;
    Ok((code, None, accounting(&child).0))
}
pub fn width() -> Option<usize> {
    let mut info = CONSOLE_SCREEN_BUFFER_INFO::default();
    // SAFETY: query the borrowed standard handle into a valid output buffer.
    unsafe {
        GetConsoleScreenBufferInfo(GetStdHandle(STD_ERROR_HANDLE).ok()?, &mut info).ok()?;
    }
    usize::try_from(info.srWindow.Right - info.srWindow.Left + 1).ok()
}
