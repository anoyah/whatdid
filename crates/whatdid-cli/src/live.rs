//! Interactive live TUI session driver and independent observer mode.
use std::{
    ffi::OsString,
    io::{self, IsTerminal, Write},
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use whatdid_core::{
    ChangeKind, FileChange, FileEventKind, FileImpact, LiveSnapshot, LiveTab, LiveView, Report,
    Resources, Timeline, Usage,
};
use whatdid_fs::{EventLog, EventStream};
use whatdid_monitor::Monitor;
use whatdid_platform::{Key, RawTerminal};
use whatdid_process::Tracker;
use whatdid_runner::Error;

struct AltScreen {
    active: bool,
}

impl AltScreen {
    fn enter() -> Self {
        let mut stderr = io::stderr();
        let active = stderr
            .write_all(b"\x1b[?1049h\x1b[?25l\x1b[H\x1b[2J")
            .is_ok()
            && stderr.flush().is_ok();
        Self { active }
    }

    fn draw(&self, frame: &str) {
        if !self.active {
            return;
        }
        let mut out = Vec::with_capacity(frame.len() + 64);
        out.extend_from_slice(b"\x1b[H");
        for (i, line) in frame.split('\n').enumerate() {
            if i > 0 {
                out.extend_from_slice(b"\r\n");
            }
            out.extend_from_slice(line.as_bytes());
            out.extend_from_slice(b"\x1b[K");
        }
        out.extend_from_slice(b"\x1b[J");
        let mut stderr = io::stderr();
        let _ = stderr.write_all(&out);
        let _ = stderr.flush();
    }
}

impl Drop for AltScreen {
    fn drop(&mut self) {
        if self.active {
            let mut stderr = io::stderr();
            let _ = stderr.write_all(b"\x1b[?25h\x1b[?1049l");
            let _ = stderr.flush();
        }
    }
}

#[derive(Default)]
struct SharedState {
    resources: Resources,
    peak_rss_bytes: Option<u64>,
    timeline: Option<Timeline>,
    events: EventLog,
}

fn apply_key(view: &mut LiveView, key: Key) -> bool {
    match key {
        Key::Quit | Key::Interrupt => return true,
        Key::Pause => view.paused = !view.paused,
        Key::NextTab => {
            view.tab = match view.tab {
                LiveTab::Overview => LiveTab::Processes,
                LiveTab::Processes => LiveTab::Files,
                LiveTab::Files => LiveTab::Overview,
            };
            view.scroll = 0;
        }
        Key::Tab(0) => {
            view.tab = LiveTab::Overview;
            view.scroll = 0;
        }
        Key::Tab(1) => {
            view.tab = LiveTab::Processes;
            view.scroll = 0;
        }
        Key::Tab(2) => {
            view.tab = LiveTab::Files;
            view.scroll = 0;
        }
        Key::Up => view.scroll = view.scroll.saturating_sub(1),
        Key::Down => view.scroll = view.scroll.saturating_add(1),
        Key::Tab(_) => {}
    }
    false
}

fn term_dims() -> (usize, usize) {
    let (w, h) = whatdid_platform::terminal_size().unwrap_or((100, 28));
    // Reserve one column so the rightmost glyph never clips on terminal wrap.
    (w.saturating_sub(1).max(1), h)
}

fn default_view(ascii_flag: bool) -> (bool, LiveView) {
    let tty = io::stderr().is_terminal() && std::env::var_os("TERM").is_none_or(|s| s != "dumb");
    let color = tty && std::env::var_os("NO_COLOR").is_none();
    let ascii = ascii_flag || !tty;
    (
        tty,
        LiveView {
            tab: LiveTab::Overview,
            scroll: 0,
            paused: false,
            ascii,
            color,
        },
    )
}

pub fn run_live_command(
    program: &std::ffi::OsStr,
    args: &[OsString],
    processes: bool,
    watch_root: Option<(&Path, &[String], bool)>,
    ascii_flag: bool,
) -> Result<Report, Error> {
    let (tty, mut view) = default_view(ascii_flag);
    if !tty {
        let _ = writeln!(
            io::stderr(),
            "whatdid: --live requires a terminal on stderr; running standard summary"
        );
        return whatdid_runner::run(program, args, false, false, processes);
    }

    let mut stream = watch_root
        .and_then(|(root, exclude, gitignore)| EventStream::start(root, exclude, gitignore).ok());
    let start = Instant::now();
    let child = whatdid_platform::spawn_live(program, args).map_err(Error::Spawn)?;
    let target_label = Path::new(program)
        .file_name()
        .unwrap_or(program)
        .to_string_lossy()
        .into_owned();
    let root_label = watch_root.map(|(root, _, _)| root.to_string_lossy().into_owned());
    let shared = Arc::new(Mutex::new(SharedState::default()));
    let done = Arc::new(AtomicBool::new(false));
    let mut raw = RawTerminal::enter().ok().flatten();
    let mut screen = Some(AltScreen::enter());

    let mut tracker =
        processes.then(|| Tracker::new(whatdid_platform::child_id(&child), target_label.clone()));

    let (monitor, elapsed_ns) = std::thread::scope(|scope| {
        let target = &child;
        let shared_sampler = Arc::clone(&shared);
        let done_sampler = Arc::clone(&done);
        let tree_ref = &mut tracker;
        let sampler = std::thread::Builder::new()
            .name("live-sampler".into())
            .spawn_scoped(scope, move || {
                let mut history = Monitor::default();
                let mut resources_due = Instant::now() + whatdid_monitor::interval(Duration::ZERO);
                let mut tree_due = Instant::now();
                while !done_sampler.load(Ordering::Relaxed) {
                    let now = Instant::now();
                    if now >= resources_due {
                        let counters = whatdid_platform::sample(target);
                        let at = start.elapsed();
                        history.record(at.as_nanos(), counters);
                        history.resources.io_source = Some(whatdid_platform::IO_SOURCE);
                        if let Ok(mut st) = shared_sampler.lock() {
                            st.peak_rss_bytes = st.peak_rss_bytes.max(counters.rss_bytes);
                            st.resources.average_cpu_percent =
                                history.resources.average_cpu_percent;
                            st.resources.io_source = history.resources.io_source;
                            st.resources.read_bytes = history.resources.read_bytes;
                            st.resources.write_bytes = history.resources.write_bytes;
                            st.resources.io_elapsed_ns = history.resources.io_elapsed_ns;
                            st.resources.samples.clone_from(&history.resources.samples);
                        }
                        resources_due = now + whatdid_monitor::interval(at);
                    }
                    if let Some(t) = tree_ref
                        && now >= tree_due
                    {
                        let at = start.elapsed();
                        let scan = whatdid_platform::processes(target);
                        if !done_sampler.load(Ordering::Relaxed) {
                            t.record(at.as_nanos(), scan);
                            let snap = t.snapshot(at.as_nanos(), !cfg!(target_os = "linux"));
                            if let Ok(mut st) = shared_sampler.lock() {
                                st.timeline = Some(snap);
                            }
                        }
                        tree_due = now + whatdid_process::interval(at);
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                history
            })
            .ok();

        let shared_fs = Arc::clone(&shared);
        let done_fs = Arc::clone(&done);
        let fs_worker = stream.as_mut().and_then(|s| {
            std::thread::Builder::new()
                .name("live-fs".into())
                .spawn_scoped(scope, move || {
                    while !done_fs.load(Ordering::Relaxed) {
                        let at = start.elapsed();
                        let events = s.poll(at.as_nanos(), whatdid_platform::cancelled);
                        if let Ok(mut st) = shared_fs.lock() {
                            st.events.push_all(events);
                            st.events.scan_errors = s.scan_errors;
                        }
                        let wait = whatdid_fs::event_interval(at);
                        let mut slept = Duration::ZERO;
                        while slept < wait && !done_fs.load(Ordering::Relaxed) {
                            let step = Duration::from_millis(40).min(wait - slept);
                            std::thread::sleep(step);
                            slept += step;
                        }
                    }
                })
                .ok()
        });

        let done_wait = Arc::clone(&done);
        let waiter = std::thread::Builder::new()
            .name("live-wait".into())
            .spawn_scoped(scope, move || {
                let ok = whatdid_platform::wait_for_exit(target);
                let elapsed = ok.then(|| start.elapsed().as_nanos());
                done_wait.store(true, Ordering::Relaxed);
                elapsed
            })
            .ok();

        // If a waiter thread cannot start, wait synchronously and stop both workers.
        let fallback = if waiter.is_none() {
            let elapsed =
                whatdid_platform::wait_for_exit(target).then(|| start.elapsed().as_nanos());
            done.store(true, Ordering::Relaxed);
            elapsed
        } else {
            None
        };
        while !done.load(Ordering::Relaxed) {
            if screen.is_some() {
                let was_paused = view.paused;
                if let Some(r) = &raw {
                    if let Some(key) = r.poll_key(Duration::from_millis(80))
                        && apply_key(&mut view, key)
                    {
                        screen.take();
                        raw.take();
                        continue;
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(80));
                }
                if was_paused && view.paused {
                    continue;
                }
                if let Ok(st) = shared.lock() {
                    let (w, h) = term_dims();
                    let snap = LiveSnapshot {
                        mode_label: "command",
                        target_label: &target_label,
                        elapsed_ns: start.elapsed().as_nanos(),
                        active: true,
                        status_text: "running",
                        resources: &st.resources,
                        peak_rss_bytes: st.peak_rss_bytes,
                        timeline: st.timeline.as_ref(),
                        events: &st.events.events,
                        events_dropped: st.events.dropped,
                        event_scan_errors: st.events.scan_errors,
                        file_watch_root: root_label.as_deref(),
                    };
                    let frame = whatdid_report::live::render_frame(&snap, &view, w, h);
                    drop(st);
                    if let Some(scr) = &screen {
                        scr.draw(&frame);
                    }
                }
            } else {
                std::thread::sleep(Duration::from_millis(40));
            }
        }

        let elapsed = waiter.and_then(|w| w.join().ok().flatten()).or(fallback);
        if let Some(fw) = fs_worker {
            let _ = fw.join();
        }
        let history = sampler.and_then(|s| s.join().ok()).unwrap_or_default();
        (history, elapsed)
    });

    drop(screen);
    drop(raw);

    whatdid_runner::finish(child, start, elapsed_ns, monitor, tracker, false)
}

/// Run an independent observer session (read-only PID attachment and/or file events).
pub fn run_watch_session(
    pid: Option<u32>,
    watch_root: Option<(&Path, &[String], bool)>,
    json_mode: bool,
    ascii_flag: bool,
) -> anyhow::Result<Report> {
    let start = Instant::now();
    let (tty, mut view) = default_view(ascii_flag);
    let interactive = tty && !json_mode;

    // Pin the root identity before any potentially expensive directory scan.
    let initial = pid.map(whatdid_platform::processes_by_pid);
    let root = initial.as_ref().and_then(|scan| scan.readings.first());
    if let Some(p) = pid {
        anyhow::ensure!(
            root.is_some_and(|r| r.pid == p) && whatdid_platform::process_alive(p),
            "PID {p} is unavailable or has exited"
        );
    }
    let birth = root.map(|r| r.birth);
    let target_label = match (root, watch_root) {
        (Some(r), _) => format!("{} [{}]", r.name, r.pid),
        (None, Some((root, _, _))) => root.to_string_lossy().into_owned(),
        (None, None) => "observer".into(),
    };
    let root_label = watch_root.map(|(root, _, _)| root.to_string_lossy().into_owned());
    let mut stream = if let Some((root, exclude, gitignore)) = watch_root {
        Some(EventStream::start_interruptible(
            root,
            exclude,
            gitignore,
            whatdid_platform::cancelled,
        )?)
    } else {
        None
    };
    let mut monitor = Monitor::default();
    let mut peak_rss_bytes = root.and_then(|r| r.counters.rss_bytes);
    let mut tracker = root.map(|r| {
        monitor.seed(0, r.counters);
        monitor.resources.io_source = Some(whatdid_platform::IO_SOURCE);
        Tracker::new(r.pid, r.name.clone())
    });
    if let (Some(t), Some(scan)) = (&mut tracker, initial) {
        t.record(0, scan);
    }
    let mut events = EventLog::default();
    if let Some(s) = &stream {
        events.scan_errors = s.scan_errors;
    }
    let mut resources_due = start + whatdid_monitor::interval(Duration::ZERO);
    let mut tree_due = start + whatdid_process::interval(Duration::ZERO);
    let mut fs_due = Instant::now();

    let raw = if interactive {
        RawTerminal::enter().ok().flatten()
    } else {
        None
    };
    let screen = if interactive {
        Some(AltScreen::enter())
    } else {
        None
    };

    loop {
        if whatdid_platform::cancelled() {
            break;
        }
        let now = Instant::now();
        let at = start.elapsed();
        if let Some(p) = pid {
            if !whatdid_platform::process_alive(p) {
                break;
            }
            if let Some(t) = tracker.as_mut()
                && !view.paused
                && (now >= tree_due || now >= resources_due)
            {
                let scan = whatdid_platform::processes_by_pid(p);
                if let Some(r) = scan.readings.first() {
                    if r.pid != p || Some(r.birth) != birth {
                        break;
                    }
                    if now >= resources_due {
                        peak_rss_bytes = peak_rss_bytes.max(r.counters.rss_bytes);
                        monitor.record(at.as_nanos(), r.counters);
                        resources_due = now + whatdid_monitor::interval(at);
                    }
                }
                t.record(at.as_nanos(), scan);
                tree_due = now + whatdid_process::interval(at);
            }
        }
        if let Some(s) = stream.as_mut()
            && !view.paused
            && now >= fs_due
        {
            let batch = s.poll(at.as_nanos(), whatdid_platform::cancelled);
            events.push_all(batch);
            events.scan_errors = s.scan_errors;
            fs_due = now + whatdid_fs::event_interval(at);
        }

        if let Some(scr) = &screen {
            let tree_snap = tracker
                .as_ref()
                .map(|t| t.snapshot(at.as_nanos(), !cfg!(target_os = "linux")));
            let (w, h) = term_dims();
            let snap = LiveSnapshot {
                mode_label: "watch",
                target_label: &target_label,
                elapsed_ns: at.as_nanos(),
                active: !view.paused,
                status_text: if view.paused { "paused" } else { "observing" },
                resources: &monitor.resources,
                peak_rss_bytes,
                timeline: tree_snap.as_ref(),
                events: &events.events,
                events_dropped: events.dropped,
                event_scan_errors: events.scan_errors,
                file_watch_root: root_label.as_deref(),
            };
            let frame = whatdid_report::live::render_frame(&snap, &view, w, h);
            scr.draw(&frame);
        }

        if let Some(r) = &raw {
            if let Some(key) = r.poll_key(Duration::from_millis(80))
                && apply_key(&mut view, key)
            {
                break;
            }
        } else {
            std::thread::sleep(Duration::from_millis(80));
        }
    }

    drop(screen);
    drop(raw);

    let elapsed_ns = start.elapsed().as_nanos();
    let files = root_label.map(|root| {
        let mut added = 0usize;
        let mut modified = 0usize;
        let mut deleted = 0usize;
        let mut delta_bytes = 0i128;
        let mut changes = Vec::with_capacity(events.events.len());
        for e in events.events {
            let kind = match e.kind {
                FileEventKind::Created => {
                    added += 1;
                    ChangeKind::Added
                }
                FileEventKind::Modified => {
                    modified += 1;
                    ChangeKind::Modified
                }
                FileEventKind::Deleted => {
                    deleted += 1;
                    ChangeKind::Deleted
                }
            };
            delta_bytes += e.delta_bytes;
            changes.push(FileChange {
                path: e.path,
                path_bytes_hex: e.path_bytes_hex,
                kind,
                before_bytes: match e.kind {
                    FileEventKind::Created => None,
                    _ => {
                        u64::try_from(i128::from(e.bytes.unwrap_or_default()) - e.delta_bytes).ok()
                    }
                },
                after_bytes: e.bytes,
                delta_bytes: e.delta_bytes,
                before_hash: None,
                after_hash: None,
                diff: None,
                diff_omitted: None,
            });
        }
        FileImpact {
            root,
            mode: "events",
            gitignore: watch_root.is_some_and(|(_, _, g)| g),
            exclusions: watch_root.map_or(0, |(_, ex, _)| ex.len()),
            added,
            modified,
            deleted,
            delta_bytes,
            scan_errors: events.scan_errors,
            dropped_events: Some(events.dropped),
            changes,
        }
    });
    let final_root = whatdid_core::Counters::default();
    let processes = tracker.map(|t| t.finish(elapsed_ns, final_root, !cfg!(target_os = "linux")));
    let usage = Usage {
        user_cpu_ns: None,
        system_cpu_ns: None,
        peak_memory_bytes: peak_rss_bytes,
    };
    Ok(Report {
        exit_code: 0,
        signal: None,
        elapsed_ns,
        usage,
        resources: monitor.resources,
        files,
        processes,
    })
}
