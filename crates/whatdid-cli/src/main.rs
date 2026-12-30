mod bench;
mod completions;
mod history;
#[cfg(feature = "history")]
mod history_tui;
mod init;
mod live;
mod mcp;
#[cfg(feature = "history")]
mod track;

use clap::{CommandFactory, Parser, ValueEnum};
use std::{
    ffi::OsString,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};
use whatdid_core::history::{RunSource, StatusFilter};
use whatdid_runner::Error;

#[derive(Clone, Copy, ValueEnum)]
enum CliStatus {
    Ok,
    Fail,
}

impl From<CliStatus> for StatusFilter {
    fn from(value: CliStatus) -> Self {
        match value {
            CliStatus::Ok => StatusFilter::Ok,
            CliStatus::Fail => StatusFilter::Fail,
        }
    }
}

#[derive(Parser, Default)]
#[command(
    name = "whatdid",
    version,
    about = "DevTools for your terminal. Understand what happens when you run a command.",
    after_help = "Register read-only MCP: whatdid init <codex|antigravity> [--root DIR] [--config PATH]\nAI sessions and performance checkpoints (history builds): whatdid track --help"
)]
struct Args {
    /// Reserve stdout for JSON and send both child streams to stderr
    #[arg(long)]
    json: bool,
    /// Emit compact JSON for a command or --session, routing child output to stderr
    #[arg(long, conflicts_with_all = ["json","markdown","live","watch","mcp","bench","schema","completions","history","history_show","compare","trends","history_stats","prune","delete","clear_history"])]
    ai: bool,
    /// Also save a standalone offline report to a new file
    #[arg(long, value_name = "PATH")]
    html: Option<PathBuf>,
    /// Use ASCII instead of Unicode symbols
    #[arg(long)]
    ascii: bool,
    /// Show a live terminal dashboard during command execution
    #[arg(long, conflicts_with_all = ["json", "low_overhead", "watch"])]
    live: bool,
    /// Run an independent observer session without launching a command
    #[arg(long, conflicts_with_all = ["low_overhead", "command", "hash", "diff"])]
    watch: bool,
    /// Observe an existing process ID read-only (requires --watch)
    #[arg(long, value_name = "PID", requires = "watch", value_parser = clap::value_parser!(u32).range(1..))]
    pid: Option<u32>,
    /// Skip periodic sampling and I/O probes, keeping final OS accounting
    #[arg(long)]
    low_overhead: bool,
    /// Sample the process tree and show overlapping lifetimes
    #[arg(long, conflicts_with = "low_overhead")]
    processes: bool,
    /// Enable process and file observation (metadata by default)
    #[arg(long, conflicts_with = "low_overhead")]
    all: bool,
    /// Compare regular files before and after the command (size and mtime)
    #[arg(long)]
    files: bool,
    /// Observe this directory without changing the command's working directory
    #[arg(long, value_name = "DIR")]
    root: Option<PathBuf>,
    /// Exclude a gitignore-style glob from both scans (repeatable)
    #[arg(long, value_name = "GLOB")]
    exclude: Vec<String>,
    /// Include files normally ignored by .gitignore
    #[arg(long)]
    no_gitignore: bool,
    /// Compare BLAKE3 hashes of observed files (implies --files)
    #[arg(long)]
    hash: bool,
    /// Include bounded text patches, which may reveal secrets (implies --hash)
    #[arg(long)]
    diff: bool,
    /// Save summary metrics for this run to local SQLite history (never stores args or env)
    #[arg(long)]
    record: bool,
    /// Optional label for --record, or filter when querying history
    #[arg(long, value_name = "NAME")]
    tag: Option<String>,
    /// Omit the program basename when recording to history (requires --record)
    #[arg(long, requires = "record")]
    private: bool,
    /// Override the SQLite history database path (or set WHATDID_HISTORY_DB)
    #[arg(long, value_name = "PATH")]
    history_db: Option<PathBuf>,
    /// List recent runs recorded in SQLite history
    #[arg(long, conflicts_with_all = ["command", "watch", "live", "record"])]
    history: bool,
    /// Open the interactive history browser TUI (with --history)
    #[arg(long, requires = "history", conflicts_with_all = ["json", "markdown"])]
    tui: bool,
    /// Show detailed metrics for a recorded run ID
    #[arg(long, value_name = "ID", conflicts_with_all = ["command", "watch", "live", "record"])]
    history_show: Option<i64>,
    /// Compare two recorded runs (e.g. 10..15, prev..latest, or 10)
    #[arg(long, value_name = "SPEC", conflicts_with_all = ["command", "watch", "live", "record"])]
    compare: Option<String>,
    /// Show performance trends across matching recorded runs
    #[arg(long, conflicts_with_all = ["command", "watch", "live", "record"])]
    trends: bool,
    /// Show SQLite history database metadata and counts
    #[arg(long, conflicts_with_all = ["command", "watch", "live", "record"])]
    history_stats: bool,
    /// Delete old history records using --keep-days and/or --keep-last
    #[arg(long, conflicts_with_all = ["command", "watch", "live", "record"])]
    prune: bool,
    /// Delete one recorded run by ID
    #[arg(long, value_name = "ID", conflicts_with_all = ["command", "watch", "live", "record"])]
    delete: Option<i64>,
    /// Delete all recorded history (requires --yes)
    #[arg(long, conflicts_with_all = ["command", "watch", "live", "record"])]
    clear_history: bool,
    /// Confirm destructive history actions such as --clear-history
    #[arg(long)]
    yes: bool,
    /// Filter history queries by program basename
    #[arg(long, value_name = "NAME")]
    program: Option<String>,
    /// Filter history queries by exit status
    #[arg(long, value_enum)]
    status: Option<CliStatus>,
    /// Filter history queries to runs since duration (e.g. 24h, 7d) or YYYY-MM-DD
    #[arg(long, value_name = "SPEC")]
    since: Option<String>,
    /// Maximum number of runs to include in --history or --trends
    #[arg(long, value_name = "N")]
    limit: Option<usize>,
    /// Retention age limit in days (for --prune or auto-prune with --record)
    #[arg(long, value_name = "DAYS")]
    keep_days: Option<u64>,
    /// Print a read-only AI session summary (Git status, line changes, language breakdown)
    #[arg(long, conflicts_with_all = ["command", "watch", "live", "record", "mcp"])]
    session: bool,
    /// Run a read-only MCP server over stdio for AI assistants
    #[arg(long, conflicts_with_all = ["command", "watch", "live", "record", "session"])]
    mcp: bool,
    /// Render output as GitHub-flavored Markdown
    #[arg(long, conflicts_with_all = ["json", "live", "watch", "mcp"])]
    markdown: bool,
    /// Benchmark a command (example: --bench --runs 10 -- cargo test)
    #[arg(long, conflicts_with_all = ["live", "watch", "session", "mcp"])]
    bench: bool,
    /// Number of measured benchmark iterations (with --bench, default 5)
    #[arg(long, value_name = "N", default_value_t = 5)]
    runs: usize,
    /// Number of unmeasured warmup iterations (with --bench, default 1)
    #[arg(long, value_name = "N", default_value_t = 1)]
    warmup: usize,
    /// Compare benchmark median wall time against a baseline JSON report
    #[arg(long, value_name = "PATH", requires = "bench")]
    baseline: Option<PathBuf>,
    /// Maximum allowed median wall-time regression percentage (default 10.0)
    #[arg(long, value_name = "PCT", default_value_t = 10.0)]
    max_regression: f64,
    /// Print JSON Schema (Draft 2020-12) for report, benchmark, history or session
    #[arg(long, value_name = "KIND", num_args = 0..=1, default_missing_value = "report", conflicts_with_all = ["command", "watch", "live", "session", "mcp"])]
    schema: Option<String>,
    /// Generate shell completions (bash, zsh, fish, powershell, elvish)
    #[arg(long, value_name = "SHELL", conflicts_with_all = ["command", "watch", "live", "session", "mcp"])]
    completions: Option<String>,
    /// Retention count limit (for --prune or auto-prune with --record)
    #[arg(long, value_name = "N")]
    keep_last: Option<usize>,
    #[arg(
        required_unless_present_any = [
            "watch", "history", "history_show", "compare",
            "trends", "history_stats", "prune", "delete", "clear_history",
            "session", "mcp", "schema", "completions"
        ],
        trailing_var_arg = true,
        num_args = 1..,
        value_name = "COMMAND"
    )]
    command: Vec<OsString>,
}

fn output_directory(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn validate_destination(path: &Path) -> io::Result<()> {
    if path.file_name().is_none() || path == Path::new("-") || !output_directory(path).is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "choose a file in an existing directory",
        ));
    }
    match path.symlink_metadata() {
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination already exists",
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn save_html(path: &Path, render: impl FnOnce(&mut dyn Write) -> io::Result<()>) -> io::Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(output_directory(path))?;
    {
        let mut writer = io::BufWriter::new(temp.as_file_mut());
        render(&mut writer)?;
        writer.flush()?;
    }
    // The command can create the destination after validation. Never replace it.
    temp.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}

fn execute(args: Args) -> anyhow::Result<i32> {
    use whatdid_fs::{Mode, Observation};
    let history_opts = history::HistoryCliOptions {
        db: args.history_db.as_deref(),
        list: args.history,
        tui: args.tui,
        show: args.history_show,
        compare: args.compare.as_deref(),
        trends: args.trends,
        stats: args.history_stats,
        prune: args.prune,
        delete: args.delete,
        clear: args.clear_history,
        yes: args.yes,
        program: args.program.as_deref(),
        tag: args.tag.as_deref(),
        status: args.status.map(Into::into),
        since: args.since.as_deref(),
        limit: args.limit,
        keep_days: args.keep_days,
        keep_last: args.keep_last,
        json: args.json,
        ascii: args.ascii,
    };
    if let Some(kind) = &args.schema {
        let Some(schema) = whatdid_report::schema::get(kind) else {
            let _ = writeln!(
                io::stderr(),
                "whatdid: unknown schema '{kind}' (use report, benchmark, history or session)"
            );
            return Ok(2);
        };
        let _ = write!(io::stdout(), "{schema}");
        return Ok(0);
    }
    if let Some(shell) = &args.completions {
        let cmd = Args::command();
        let Some(script) = completions::generate(shell, &cmd) else {
            let _ = writeln!(
                io::stderr(),
                "whatdid: unsupported shell '{shell}' (use bash, zsh, fish, powershell or elvish)"
            );
            return Ok(2);
        };
        let _ = write!(io::stdout(), "{script}");
        return Ok(0);
    }
    if args.bench {
        whatdid_platform::install_handlers()?;
        let observe_files = args.all
            || args.files
            || args.root.is_some()
            || args.no_gitignore
            || !args.exclude.is_empty();
        let root_path = args.root.as_deref().unwrap_or(Path::new("."));
        let cfg = bench::BenchConfig {
            runs: args.runs,
            warmup: args.warmup,
            low_overhead: args.low_overhead,
            baseline: args.baseline.as_deref(),
            max_regression_percent: args.max_regression,
            files: observe_files.then_some(bench::BenchFilesConfig {
                root: root_path,
                exclude: &args.exclude,
                gitignore: !args.no_gitignore,
            }),
        };
        let report = match bench::execute(&args.command[0], &args.command[1..], &cfg) {
            Ok(r) => r,
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: {e}");
                return Ok(whatdid_platform::interrupt_exit_code().unwrap_or(2));
            }
        };
        let out = if args.json {
            writeln!(io::stdout(), "{}", whatdid_report::bench::json(&report)?)
        } else if args.markdown {
            writeln!(
                io::stdout(),
                "{}",
                whatdid_report::markdown::benchmark(&report)
            )
        } else {
            let tty =
                io::stdout().is_terminal() && std::env::var_os("TERM").is_none_or(|s| s != "dumb");
            let color = tty && std::env::var_os("NO_COLOR").is_none();
            let width = whatdid_platform::width().unwrap_or(100);
            let ascii = args.ascii || !tty;
            writeln!(
                io::stdout(),
                "{}",
                whatdid_report::bench::render(&report, width, ascii, color)
            )
        };
        if let Err(e) = out {
            let _ = writeln!(io::stderr(), "whatdid: cannot write benchmark report: {e}");
            return Ok(125);
        }
        let reg_failed = report.regression.as_ref().is_some_and(|r| !r.passed);
        return Ok(if reg_failed {
            1
        } else if report.failed > 0 {
            report
                .samples
                .iter()
                .find(|s| s.exit_code != 0)
                .map_or(1, |s| s.exit_code)
        } else {
            0
        });
    }
    if args.mcp {
        let root_path = args.root.as_deref().unwrap_or(Path::new("."));
        return Ok(mcp::serve(root_path, args.history_db.as_deref()));
    }
    if args.session {
        let root_path = args.root.as_deref().unwrap_or(Path::new("."));
        let summary = match whatdid_session::summarize_git(root_path) {
            Ok(s) => s,
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: cannot summarize session: {e}");
                return Ok(2);
            }
        };
        let out = if args.ai {
            writeln!(io::stdout(), "{}", whatdid_report::ai::session(&summary))
        } else if args.json {
            writeln!(io::stdout(), "{}", whatdid_report::session::json(&summary)?)
        } else {
            let tty =
                io::stdout().is_terminal() && std::env::var_os("TERM").is_none_or(|s| s != "dumb");
            let color = tty && std::env::var_os("NO_COLOR").is_none();
            let width = whatdid_platform::width().unwrap_or(100);
            let ascii = args.ascii || !tty;
            writeln!(
                io::stdout(),
                "{}",
                whatdid_report::session::render(&summary, width, ascii, color)
            )
        };
        if let Err(e) = out {
            let _ = writeln!(io::stderr(), "whatdid: cannot write session summary: {e}");
            return Ok(125);
        }
        return Ok(0);
    }
    if history_opts.any_action() {
        let tty =
            io::stdout().is_terminal() && std::env::var_os("TERM").is_none_or(|s| s != "dumb");
        let color = tty && std::env::var_os("NO_COLOR").is_none();
        let width = whatdid_platform::width().unwrap_or(100);
        let ascii = args.ascii || !tty;
        return Ok(history::run_action(history_opts, width, ascii, color));
    }
    if let Some(path) = &args.html
        && let Err(e) = validate_destination(path)
    {
        let _ = writeln!(io::stderr(), "whatdid: invalid HTML destination: {e}");
        return Ok(2);
    }
    let observe = args.all
        || args.files
        || args.hash
        || args.diff
        || args.root.is_some()
        || args.no_gitignore
        || !args.exclude.is_empty();
    let root_path = args.root.as_deref().unwrap_or(Path::new("."));
    let report = if args.watch {
        if args.pid.is_none() && !observe {
            let _ = writeln!(
                io::stderr(),
                "whatdid: --watch requires --pid PID or file observation (--files / --root DIR)"
            );
            return Ok(2);
        }
        whatdid_platform::install_handlers()?;
        whatdid_platform::start_post_run();
        let watch_root =
            observe.then_some((root_path, args.exclude.as_slice(), !args.no_gitignore));
        match live::run_watch_session(args.pid, watch_root, args.json, args.ascii) {
            Ok(r) => r,
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: cannot start observer: {e}");
                return Ok(2);
            }
        }
    } else {
        let observation = if observe {
            let mode = if args.diff {
                Mode::Diff
            } else if args.hash {
                Mode::Hash
            } else {
                Mode::Metadata
            };
            match Observation::begin(root_path, &args.exclude, !args.no_gitignore, mode) {
                Ok(scan) => Some(scan),
                Err(e) => {
                    let _ = writeln!(io::stderr(), "whatdid: cannot observe files: {e}");
                    return Ok(2);
                }
            }
        } else {
            None
        };
        whatdid_platform::install_handlers()?;
        let result = if args.live {
            let watch_root =
                observe.then_some((root_path, args.exclude.as_slice(), !args.no_gitignore));
            live::run_live_command(
                &args.command[0],
                &args.command[1..],
                args.processes || args.all,
                watch_root,
                args.ascii,
            )
        } else {
            whatdid_runner::run(
                &args.command[0],
                &args.command[1..],
                args.json || args.markdown || args.ai,
                args.low_overhead,
                args.processes || args.all,
            )
        };
        let mut r = match result {
            Ok(r) => r,
            Err(e @ Error::Spawn(_)) => {
                let missing =
                    matches!(&e, Error::Spawn(err) if err.kind() == io::ErrorKind::NotFound);
                let _ = writeln!(io::stderr(), "whatdid: {e}");
                return Ok(if missing { 127 } else { 126 });
            }
            Err(e) => return Err(e.into()),
        };
        if let Some(scan) = observation {
            whatdid_platform::start_post_run();
            r.files = Some(scan.finish(whatdid_platform::cancelled));
        }
        r
    };
    let saved = if let Some(path) = &args.html {
        match save_html(path, |out| whatdid_report::html::write(out, &report)) {
            Ok(()) => Some(path),
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: cannot save HTML report: {e}");
                None
            }
        }
    } else {
        None
    };
    let recorded_id = if args.record {
        let (source, argv0) = if args.watch {
            (RunSource::Watch, None)
        } else {
            (
                RunSource::Command,
                args.command.first().map(OsString::as_os_str),
            )
        };
        match history::record_run(
            &report,
            &history::RecordRequest {
                explicit_db: args.history_db.as_deref(),
                source,
                program_argv0: argv0,
                tag: args.tag.as_deref(),
                private: args.private,
                keep_days: args.keep_days,
                keep_last: args.keep_last,
            },
        ) {
            Ok(id) => Some(id),
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: cannot record history: {e}");
                None
            }
        }
    } else {
        None
    };
    let result = if args.ai {
        writeln!(io::stdout(), "{}", whatdid_report::ai::run(&report))
    } else if args.json {
        writeln!(io::stdout(), "{}", whatdid_report::json(&report)?)
    } else if args.markdown {
        writeln!(
            io::stdout(),
            "{}",
            whatdid_report::markdown::report(&report)
        )
    } else {
        let tty =
            io::stderr().is_terminal() && std::env::var_os("TERM").is_none_or(|s| s != "dumb");
        let color = tty && std::env::var_os("NO_COLOR").is_none();
        let width = whatdid_platform::width().unwrap_or(100);
        let ascii = args.ascii || !tty;
        let mut summary = whatdid_report::summary(&report, width, ascii, color);
        if let Some(id) = recorded_id {
            summary.push('\n');
            summary.push_str(&whatdid_report::history::recorded_notice(
                id, width, ascii, color,
            ));
        }
        if let Some(path) = saved {
            summary.push('\n');
            summary.push_str(&whatdid_report::html_notice(
                &path.to_string_lossy(),
                width,
                ascii,
                color,
            ));
        }
        writeln!(io::stderr(), "{summary}")
    };
    if let Err(e) = result {
        let _ = writeln!(io::stderr(), "whatdid: cannot write report: {e}");
    }
    Ok(report.exit_code)
}

fn parse_cli(mut argv: Vec<OsString>) -> Args {
    // With no wrapper flags the entire trailing argv belongs to the child.
    // Leave all options, help, and missing-command diagnostics to clap.
    let start = match argv.get(1) {
        Some(arg) if arg == "--" && argv.len() > 2 => 2,
        Some(arg) if !arg.as_encoded_bytes().starts_with(b"-") => 1,
        _ => return Args::parse_from(argv),
    };
    argv.drain(..start);
    Args {
        command: argv,
        ..Args::default()
    }
}

fn main() {
    let argv: Vec<_> = std::env::args_os().collect();
    let result = if argv.get(1).is_some_and(|a| a == "track") {
        #[cfg(feature = "history")]
        {
            track::run(argv.into_iter().skip(1))
        }
        #[cfg(not(feature = "history"))]
        {
            eprintln!("whatdid: track requires the history feature");
            Ok(2)
        }
    } else if argv.get(1).is_some_and(|a| a == "init") {
        init::install(argv.into_iter().skip(1)).map(|()| 0)
    } else {
        execute(parse_cli(argv))
    };
    let code = result.unwrap_or_else(|e| {
        let _ = writeln!(io::stderr(), "whatdid: {e}");
        125
    });
    std::process::exit(code);
}
