use nix::{
    errno::Errno,
    spawn::{PosixSpawnAttr, PosixSpawnFileActions, PosixSpawnFlags, posix_spawn},
    sys::signal::{SigSet, Signal},
    unistd::{Pid, dup2_stdin, dup2_stdout},
};
use std::{
    env,
    ffi::{CString, OsStr, OsString},
    io::{self, IsTerminal},
    mem::MaybeUninit,
    os::fd::AsRawFd,
    os::unix::ffi::OsStrExt,
    path::Path,
    sync::atomic::{AtomicI32, Ordering},
};
use whatdid_core::Usage;

// Zero during launch, negative for a pending signal, positive while waiting.
static PID: AtomicI32 = AtomicI32::new(0);

/// Install once in the single-command wrapper before spawning.
pub fn install_handlers() -> io::Result<()> {
    // An inherited SIG_IGN can cause automatic reaping on Linux.
    // SAFETY: this single-command wrapper owns its child and installs no callback here.
    unsafe {
        nix::sys::signal::signal(Signal::SIGCHLD, nix::sys::signal::SigHandler::SigDfl)?;
    }
    for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT] {
        // SAFETY: callback only uses lock-free atomics and async-signal-safe kill.
        unsafe {
            signal_hook_registry::register_sigaction(sig, move |info| {
                crate::record_interrupt(128 + sig);
                if crate::cancel_post_run() {
                    return;
                }
                // Terminal interrupts already reach the entire foreground group.
                #[cfg(target_os = "linux")]
                let terminal = info.si_code == libc::SI_KERNEL;
                #[cfg(not(target_os = "linux"))]
                let terminal = info.si_pid == 0;
                if !terminal
                    && let Err(pid) =
                        PID.compare_exchange(0, -sig, Ordering::Relaxed, Ordering::Relaxed)
                    && pid > 0
                {
                    libc::kill(pid, sig);
                }
            })?;
        }
    }
    Ok(())
}

pub struct Child(Pid);

pub fn spawn(program: &OsStr, args: &[OsString], redirect_stdout: bool) -> io::Result<Child> {
    spawn_inner(program, args, redirect_stdout, false)
}

/// Spawn a child for `--live` mode, routing child TTY output to `/dev/null` so
/// it does not overwrite the alternate-screen UI. Piped stdout is preserved.
pub fn spawn_live(program: &OsStr, args: &[OsString]) -> io::Result<Child> {
    spawn_inner(program, args, false, true)
}

fn spawn_inner(
    program: &OsStr,
    args: &[OsString],
    redirect_stdout: bool,
    quiet_tty: bool,
) -> io::Result<Child> {
    if program.is_empty() {
        return Err(Errno::ENOENT.into());
    }
    let argv = std::iter::once(program)
        .chain(args.iter().map(OsString::as_os_str))
        .map(|arg| CString::new(arg.as_bytes()))
        .collect::<Result<Vec<_>, _>>()?;
    let envp = env::vars_os()
        .map(|(mut key, value)| {
            key.push("=");
            key.push(value);
            CString::new(key.as_bytes())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut actions = PosixSpawnFileActions::init()?;
    let null_sink = if quiet_tty {
        let sink = std::fs::OpenOptions::new().write(true).open("/dev/null")?;
        actions.add_dup2(sink.as_raw_fd(), libc::STDERR_FILENO)?;
        if io::stdout().is_terminal() {
            actions.add_dup2(sink.as_raw_fd(), libc::STDOUT_FILENO)?;
        }
        Some(sink)
    } else {
        None
    };
    if redirect_stdout {
        actions.add_dup2(libc::STDERR_FILENO, libc::STDOUT_FILENO)?;
    }
    // Rust ignores SIGPIPE in the wrapper. Restore normal Unix pipeline behavior.
    let mut attrs = PosixSpawnAttr::init()?;
    let mut defaults = SigSet::empty();
    defaults.add(Signal::SIGPIPE);
    attrs.set_sigdefault(&defaults)?;
    attrs.set_flags(PosixSpawnFlags::POSIX_SPAWN_SETSIGDEF)?;

    // Avoid execvp/spawnp shell fallback for unrecognized executable formats.
    let launch = |path: &Path| posix_spawn(path, &actions, &attrs, &argv, &envp);
    let pid = if program.as_bytes().contains(&b'/') {
        launch(Path::new(program))?
    } else {
        let path = env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into());
        let mut failure = Errno::ENOENT;
        let mut dirs = env::split_paths(&path);
        loop {
            let Some(dir) = dirs.next() else {
                return Err(failure.into());
            };
            match launch(&dir.join(program)) {
                Ok(pid) => break pid,
                Err(Errno::ENOENT | Errno::ENOTDIR) => continue,
                Err(Errno::EACCES) => failure = Errno::EACCES,
                Err(e) => return Err(e.into()),
            }
        }
    };
    drop(null_sink);
    let pending = PID.swap(pid.as_raw(), Ordering::Relaxed);
    if pending < 0
        && let Ok(sig) = Signal::try_from(-pending)
    {
        let _ = nix::sys::signal::kill(pid, sig);
    }
    // Let peers observe EOF or EPIPE as soon as the child closes its end.
    // A failure here must never skip reaping an already running child.
    if let Ok(null) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/null")
    {
        let _ = dup2_stdin(&null);
        if !redirect_stdout {
            let _ = dup2_stdout(&null);
        }
    }
    Ok(Child(pid))
}

fn nanos(t: libc::timeval) -> Option<u64> {
    let seconds = u64::try_from(t.tv_sec).ok()?;
    let micros = u64::try_from(t.tv_usec).ok()?;
    seconds
        .checked_mul(1_000_000_000)?
        .checked_add(micros * 1000)
}

pub fn wait_for_exit(child: &Child) -> bool {
    let pid = child.0.as_raw();
    // Stop forwarding before wait4 frees the PID for reuse. WNOWAIT leaves
    // exit status and resource counters available for the final reap.
    let mut info = MaybeUninit::uninit();
    loop {
        // SAFETY: the owned child has a positive PID and info points to writable siginfo_t.
        let result = unsafe {
            libc::waitid(
                libc::P_PID,
                pid as libc::id_t,
                info.as_mut_ptr(),
                libc::WEXITED | libc::WNOWAIT,
            )
        };
        if result == 0 || io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            PID.store(0, Ordering::Relaxed);
            return result == 0;
        }
    }
}

pub fn wait(child: Child) -> io::Result<(i32, Option<i32>, Usage)> {
    let pid = child.0.as_raw();
    let mut status = 0;
    let mut data = MaybeUninit::uninit();
    loop {
        // SAFETY: child is exclusively owned and both output buffers are writable.
        let result = unsafe { libc::wait4(pid, &mut status, 0, data.as_mut_ptr()) };
        if result == pid {
            break;
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
    // SAFETY: successful wait4 initialized the usage buffer.
    let data = unsafe { data.assume_init() };
    let signal = libc::WIFSIGNALED(status).then(|| libc::WTERMSIG(status));
    let code = signal.map_or_else(|| libc::WEXITSTATUS(status), |s| 128 + s);
    Ok((
        code,
        signal,
        Usage {
            user_cpu_ns: nanos(data.ru_utime),
            system_cpu_ns: nanos(data.ru_stime),
            peak_memory_bytes: peak_bytes(data.ru_maxrss),
        },
    ))
}

fn peak_bytes(raw: libc::c_long) -> Option<u64> {
    let scale = if cfg!(target_os = "macos") { 1 } else { 1024 };
    u64::try_from(raw)
        .ok()
        .filter(|x| *x > 0)?
        .checked_mul(scale)
}

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod probe;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod probe;
pub use probe::{
    IO_SOURCE, process_alive, process_name, processes, processes_by_pid, sample, sample_pid,
};

pub fn child_id(child: &Child) -> u32 {
    child.0.as_raw() as u32
}

pub fn terminal_size() -> Option<(usize, usize)> {
    let mut size = MaybeUninit::<libc::winsize>::uninit();
    // SAFETY: TIOCGWINSZ initializes a winsize on success.
    unsafe {
        (libc::ioctl(libc::STDERR_FILENO, libc::TIOCGWINSZ, size.as_mut_ptr()) == 0)
            .then(|| {
                let s = size.assume_init();
                (s.ws_col as usize, s.ws_row as usize)
            })
            .filter(|&(cols, rows)| cols > 0 && rows > 0)
    }
}

pub fn width() -> Option<usize> {
    terminal_size().map(|(cols, _)| cols)
}

pub struct RawTerminal {
    fd: std::os::unix::io::RawFd,
    owned: bool,
    original: libc::termios,
}

impl RawTerminal {
    /// Enter non-canonical, no-echo mode on `/dev/tty` (falling back to stdin
    /// when it is a terminal) so live UI key handling never steals a child pipe.
    pub fn enter() -> io::Result<Option<Self>> {
        let mut owned = false;
        let path = c"/dev/tty";
        // SAFETY: the path is NUL terminated. A separate nonblocking open
        // cannot change the child's descriptor flags, even if it resets termios.
        let fd = unsafe {
            libc::open(
                path.as_ptr(),
                libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NONBLOCK,
            )
        };
        let fd = if fd >= 0 {
            owned = true;
            fd
        } else {
            // SAFETY: isatty only inspects the descriptor.
            if unsafe { libc::isatty(libc::STDIN_FILENO) } == 1 {
                libc::STDIN_FILENO
            } else {
                return Ok(None);
            }
        };
        let mut original = MaybeUninit::<libc::termios>::uninit();
        // SAFETY: tcgetattr fills termios when fd refers to a valid tty.
        if unsafe { libc::tcgetattr(fd, original.as_mut_ptr()) } != 0 {
            if owned {
                // SAFETY: fd is exclusively owned by this function on error.
                unsafe { libc::close(fd) };
            }
            return Ok(None);
        }
        // SAFETY: tcgetattr succeeded.
        let original = unsafe { original.assume_init() };
        let mut raw = original;
        raw.c_lflag &= !(libc::ICANON | libc::ECHO);
        raw.c_cc[libc::VMIN] = 0;
        raw.c_cc[libc::VTIME] = 0;
        // SAFETY: tcsetattr applies modified termios to the valid tty fd.
        if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &raw) } != 0 {
            if owned {
                // SAFETY: fd is exclusively owned by this function on error.
                unsafe { libc::close(fd) };
            }
            return Err(io::Error::last_os_error());
        }
        Ok(Some(Self {
            fd,
            owned,
            original,
        }))
    }

    pub fn poll_key(&self, timeout: std::time::Duration) -> Option<crate::Key> {
        // VMIN and VTIME are both zero, so a read returns immediately.
        // Darwin can report /dev/tty ready continuously with no bytes.
        let mut buf = [0u8; 8];
        // SAFETY: buf is writable and self.fd remains open for this read.
        let n = unsafe { libc::read(self.fd, buf.as_mut_ptr().cast(), buf.len()) };
        if n <= 0 {
            std::thread::sleep(timeout);
            return None;
        }
        decode_key(&buf[..n as usize])
    }
}

impl Drop for RawTerminal {
    fn drop(&mut self) {
        // SAFETY: restores the saved termios captured in RawTerminal::enter.
        unsafe {
            libc::tcsetattr(self.fd, libc::TCSANOW, &self.original);
            if self.owned {
                libc::close(self.fd);
            }
        }
    }
}

use crate::decode_key;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu_units() {
        assert_eq!(
            nanos(libc::timeval {
                tv_sec: 2,
                tv_usec: 345678
            }),
            Some(2_345_678_000)
        );
        assert_eq!(
            nanos(libc::timeval {
                tv_sec: -1,
                tv_usec: 0
            }),
            None
        );
    }
    #[test]
    fn rss_units() {
        assert_eq!(peak_bytes(0), None);
        assert_eq!(peak_bytes(-1), None);
        #[cfg(target_os = "macos")]
        assert_eq!(peak_bytes(4096), Some(4096));
        #[cfg(target_os = "linux")]
        assert_eq!(peak_bytes(4096), Some(4_194_304));
    }
    #[test]
    fn key_decoding() {
        assert_eq!(decode_key(b"q"), Some(crate::Key::Quit));
        assert_eq!(decode_key(b"Q"), Some(crate::Key::Quit));
        assert_eq!(decode_key(&[3]), Some(crate::Key::Interrupt));
        assert_eq!(decode_key(b" "), Some(crate::Key::Pause));
        assert_eq!(decode_key(b"\t"), Some(crate::Key::NextTab));
        assert_eq!(decode_key(b"1"), Some(crate::Key::Tab(0)));
        assert_eq!(decode_key(b"2"), Some(crate::Key::Tab(1)));
        assert_eq!(decode_key(b"3"), Some(crate::Key::Tab(2)));
        assert_eq!(decode_key(b"\x1b[A"), Some(crate::Key::Up));
        assert_eq!(decode_key(b"\x1b[B"), Some(crate::Key::Down));
        assert_eq!(decode_key(b"j"), Some(crate::Key::Down));
        assert_eq!(decode_key(b"k"), Some(crate::Key::Up));
        assert_eq!(decode_key(b"x"), None);
    }
}
