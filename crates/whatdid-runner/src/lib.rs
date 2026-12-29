use std::{
    ffi::{OsStr, OsString},
    io,
    time::Instant,
};
use whatdid_core::Report;
use whatdid_monitor::{Monitor, interval, percent};
use whatdid_process::Tracker;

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
    processes: bool,
) -> Result<Report, Error> {
    let start = Instant::now();
    let child = whatdid_platform::spawn(program, args, redirect_stdout).map_err(Error::Spawn)?;
    let mut monitor = Monitor::default();
    let mut tracker = processes.then(|| {
        let name = std::path::Path::new(program)
            .file_name()
            .unwrap_or(program)
            .to_string_lossy()
            .into_owned();
        Tracker::new(whatdid_platform::child_id(&child), name)
    });
    let wait = || whatdid_platform::wait_for_exit(&child).then(|| start.elapsed().as_nanos());
    let observed = if low_overhead {
        wait()
    } else {
        std::thread::scope(|scope| {
            let (stop, receiver) = std::sync::mpsc::channel::<()>();
            let target = &child;
            let tree = &mut tracker;
            let worker = std::thread::Builder::new()
                .name("resource-sampler".into())
                .spawn_scoped(scope, move || {
                    let mut history = Monitor::default();
                    let mut resources_due = Instant::now() + interval(start.elapsed());
                    let mut tree_due = Instant::now();
                    loop {
                        let due = if tree.is_some() {
                            resources_due.min(tree_due)
                        } else {
                            resources_due
                        };
                        if !matches!(
                            receiver.recv_timeout(due.saturating_duration_since(Instant::now())),
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                        ) {
                            break;
                        }
                        if Instant::now() >= resources_due {
                            let counters = whatdid_platform::sample(target);
                            history.record(start.elapsed().as_nanos(), counters);
                            resources_due = Instant::now() + interval(start.elapsed());
                        }
                        if let Some(t) = tree
                            && Instant::now() >= tree_due
                        {
                            let at = start.elapsed();
                            let scan = whatdid_platform::processes(target);
                            if matches!(
                                receiver.try_recv(),
                                Err(std::sync::mpsc::TryRecvError::Disconnected)
                            ) {
                                break;
                            }
                            t.record(at.as_nanos(), scan);
                            tree_due = Instant::now() + whatdid_process::interval(at);
                        }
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
    finish(child, start, observed, monitor, tracker, low_overhead)
}

/// Consume the owned child after joining all workers. Sample before the
/// final reap so the kernel cannot reuse its PID during accounting.
pub fn finish(
    child: whatdid_platform::Child,
    start: Instant,
    observed: Option<u128>,
    mut monitor: Monitor,
    tracker: Option<Tracker>,
    low_overhead: bool,
) -> Result<Report, Error> {
    let mut final_root = whatdid_core::Counters::default();
    if !low_overhead && let Some(elapsed_ns) = observed {
        monitor
            .resources
            .samples
            .retain(|p| p.elapsed_ns <= elapsed_ns);
        if let Some(at) = monitor.resources.io_elapsed_ns.as_mut() {
            *at = (*at).min(elapsed_ns);
        }
        monitor.resources.io_source = Some(whatdid_platform::IO_SOURCE);
        final_root = whatdid_platform::sample(&child);
        monitor.record_io(elapsed_ns, final_root);
    }
    let (exit_code, signal, usage) = whatdid_platform::wait(child).map_err(Error::Wait)?;
    let elapsed_ns = observed.unwrap_or_else(|| start.elapsed().as_nanos());
    let cpu = usage
        .user_cpu_ns
        .zip(usage.system_cpu_ns)
        .and_then(|(a, b)| a.checked_add(b));
    monitor.resources.average_cpu_percent = percent(cpu, elapsed_ns);
    Ok(Report {
        processes: tracker.map(|t| t.finish(elapsed_ns, final_root, !cfg!(target_os = "linux"))),
        files: None,
        elapsed_ns,
        exit_code,
        signal,
        usage,
        resources: monitor.resources,
    })
}
