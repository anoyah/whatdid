use clap::Parser;
use std::{
    ffi::OsString,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};
use whatdid_runner::Error;

#[derive(Parser)]
#[command(
    name = "whatdid",
    version,
    about = "DevTools for your terminal. Understand what happens when you run a command."
)]
struct Args {
    /// Reserve stdout for JSON and send both child streams to stderr
    #[arg(long)]
    json: bool,
    /// Use ASCII instead of Unicode symbols
    #[arg(long)]
    ascii: bool,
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
    #[arg(required=true,trailing_var_arg=true,num_args=1..,value_name="COMMAND")]
    command: Vec<OsString>,
}

fn execute(args: Args) -> anyhow::Result<i32> {
    use whatdid_fs::{Mode, Observation};
    let observe = args.all
        || args.files
        || args.hash
        || args.diff
        || args.root.is_some()
        || args.no_gitignore
        || !args.exclude.is_empty();
    let observation = if observe {
        let mode = if args.diff {
            Mode::Diff
        } else if args.hash {
            Mode::Hash
        } else {
            Mode::Metadata
        };
        let root = args.root.as_deref().unwrap_or(Path::new("."));
        match Observation::begin(root, &args.exclude, !args.no_gitignore, mode) {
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
    let mut report = match whatdid_runner::run(
        &args.command[0],
        &args.command[1..],
        args.json,
        args.low_overhead,
        args.processes || args.all,
    ) {
        Ok(r) => r,
        Err(e @ Error::Spawn(_)) => {
            let missing = matches!(&e,Error::Spawn(err) if err.kind()==io::ErrorKind::NotFound);
            let _ = writeln!(io::stderr(), "whatdid: {e}");
            return Ok(if missing { 127 } else { 126 });
        }
        Err(e) => return Err(e.into()),
    };
    if let Some(scan) = observation {
        whatdid_platform::start_post_run();
        report.files = Some(scan.finish(whatdid_platform::cancelled));
    }
    let result = if args.json {
        writeln!(io::stdout(), "{}", whatdid_report::json(&report)?)
    } else {
        let tty =
            io::stderr().is_terminal() && std::env::var_os("TERM").is_none_or(|s| s != "dumb");
        let color = tty && std::env::var_os("NO_COLOR").is_none();
        let width = whatdid_platform::width().unwrap_or(100);
        writeln!(
            io::stderr(),
            "{}",
            whatdid_report::summary(&report, width, args.ascii || !tty, color)
        )
    };
    if let Err(e) = result {
        let _ = writeln!(io::stderr(), "whatdid: cannot write report: {e}");
    }
    Ok(report.exit_code)
}

fn main() {
    let code = execute(Args::parse()).unwrap_or_else(|e| {
        let _ = writeln!(io::stderr(), "whatdid: {e}");
        125
    });
    std::process::exit(code);
}
