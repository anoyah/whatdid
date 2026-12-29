use std::{
    ffi::{OsStr, OsString},
    io,
    time::Instant,
};
use whatdid_core::Report;
use whatdid_monitor::{Monitor, interval, percent};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot start command: {0}")]
    Spawn(io::Error),
    #[error("cannot wait for command: {0}")]
    Wait(io::Error),
}

/// Run once in the foreground wrapper. Unused pipe endpoints are released after spawn.
pub fn run(
    program: &OsStr,
    args: &[OsString],
    redirect_stdout: bool,
    low_overhead: bool,
) -> Result<Report, Error> {
    let start = Instant::now();
    let child = whatdid_platform::spawn(program, args, redirect_stdout).map_err(Error::Spawn)?;
    let mut monitor = Monitor::default();
    let wait = || whatdid_platform::wait_for_exit(&child).then(|| start.elapsed().as_nanos());
    let observed = if low_overhead {
        wait()
    } else {
        std::thread::scope(|scope| {
            let (stop, receiver) = std::sync::mpsc::channel::<()>();
            let target = &child;
            let worker = std::thread::Builder::new()
                .name("resource-sampler".into())
                .spawn_scoped(scope, move || {
                    let mut history = Monitor::default();
                    while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                        receiver.recv_timeout(interval(start.elapsed()))
                    {
                        let counters = whatdid_platform::sample(target);
                        history.record(start.elapsed().as_nanos(), counters);
                    }
                    history
                })
                .ok();
            let elapsed = wait();
            drop(stop);
            if let Some(worker) = worker {
                monitor = worker.join().unwrap_or_default();
            }
            elapsed
        })
    };
    if !low_overhead && let Some(elapsed_ns) = observed {
        monitor
            .resources
            .samples
            .retain(|p| p.elapsed_ns <= elapsed_ns);
        if let Some(at) = monitor.resources.io_elapsed_ns.as_mut() {
            *at = (*at).min(elapsed_ns);
        }
        monitor.resources.io_source = Some(whatdid_platform::IO_SOURCE);
        monitor.record_io(elapsed_ns, whatdid_platform::sample(&child));
    }
    let (exit_code, signal, usage) = whatdid_platform::wait(child).map_err(Error::Wait)?;
    let elapsed_ns = observed.unwrap_or_else(|| start.elapsed().as_nanos());
    let cpu = usage
        .user_cpu_ns
        .zip(usage.system_cpu_ns)
        .and_then(|(a, b)| a.checked_add(b));
    monitor.resources.average_cpu_percent = percent(cpu, elapsed_ns);
    Ok(Report {
        files: None,
        elapsed_ns,
        exit_code,
        signal,
        usage,
        resources: monitor.resources,
    })
}
