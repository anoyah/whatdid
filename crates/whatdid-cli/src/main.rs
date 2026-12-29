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
    /// Also save a standalone offline report to a new file
    #[arg(long, value_name = "PATH")]
    html: Option<PathBuf>,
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
    let result = if args.json {
        writeln!(io::stdout(), "{}", whatdid_report::json(&report)?)
    } else {
        let tty =
            io::stderr().is_terminal() && std::env::var_os("TERM").is_none_or(|s| s != "dumb");
        let color = tty && std::env::var_os("NO_COLOR").is_none();
        let width = whatdid_platform::width().unwrap_or(100);
        let ascii = args.ascii || !tty;
        let mut summary = whatdid_report::summary(&report, width, ascii, color);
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

fn main() {
    let code = execute(Args::parse()).unwrap_or_else(|e| {
        let _ = writeln!(io::stderr(), "whatdid: {e}");
        125
    });
    std::process::exit(code);
}
