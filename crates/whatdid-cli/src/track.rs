mod hooks;
mod rtk;
use crate::init::Client;
use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
};
use whatdid_core::history::RecordOptions;
use whatdid_history::{HistoryStore, sanitize_program};

#[derive(Parser)]
#[command(
    bin_name = "whatdid track",
    about = "Track AI tool sessions and measure changes in the current directory"
)]
struct Track {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Inspect optional RTK and JSON hook registrations without changing them
    Rtk,
    /// Install project-local pre/post command hooks
    Install { client: Client },
    #[command(hide = true)]
    Hook { client: Client, project: String },
    /// List recent conversations for this directory
    List {
        /// Include all retained conversations across projects with their project hashes
        #[arg(long)]
        all: bool,
    },
    /// Show recent tool calls and linked measurements
    Show { session: String },
    /// Summarize all retained task evidence as text, Markdown or JSON
    Report {
        #[arg(required_unless_present = "baseline", conflicts_with = "baseline")]
        session: Option<String>,
        /// Use one before run and its repeats instead of a conversation
        #[arg(long, value_name = "RUN_ID")]
        baseline: Option<i64>,
        #[arg(long, conflicts_with = "markdown")]
        json: bool,
        #[arg(long)]
        markdown: bool,
        /// Include RTK's project-wide savings estimate, if available
        #[arg(long)]
        rtk: bool,
        /// Summarize this development report as compact JSON
        #[arg(long, conflicts_with_all=["json","markdown"])]
        ai: bool,
    },
    /// Measure a baseline, optionally linking it to a session from list
    Before {
        #[arg(long)]
        session: Option<String>,
        #[arg(required = true, trailing_var_arg = true)]
        command: Vec<OsString>,
    },
    /// Repeat a command and compare with a successful before run
    After {
        baseline: i64,
        #[arg(required = true, trailing_var_arg = true)]
        command: Vec<OsString>,
    },
}

fn key(data: &[u8]) -> String {
    blake3::hash(data).to_hex()[..32].to_string()
}
fn project(root: &Path) -> Result<String> {
    Ok(key(root.canonicalize()?.as_os_str().as_encoded_bytes()))
}
fn db_path() -> Result<PathBuf> {
    whatdid_history::default_db_path().context("cannot resolve history database")
}
pub(crate) fn query(store: &HistoryStore, root: &Path, session: Option<&str>) -> Result<Value> {
    let project = project(root)?;
    match session {
        None => Ok(json!(store.sessions(&project)?)),
        Some(s) => {
            let events = store.events(&project, s)?;
            let runs = store.session_runs(&project, s)?;
            ensure!(
                !events.is_empty() || !runs.is_empty(),
                "unknown session for this project"
            );
            Ok(whatdid_report::ai::timeline(&events, &runs))
        }
    }
}

pub(crate) fn development(
    store: &HistoryStore,
    root: &Path,
    session: Option<&str>,
    baseline: Option<i64>,
    compact: bool,
) -> Result<whatdid_core::history::DevelopmentReport> {
    let mut report = store.development(&project(root)?, session, baseline)?;
    if !compact && let Ok(summary) = whatdid_session::summarize_git(root) {
        report.current_worktree = Some(serde_json::from_value(whatdid_report::ai::session(
            &summary,
        ))?);
    }
    Ok(report)
}

pub fn run(argv: impl Iterator<Item = OsString>) -> Result<i32> {
    let args = Track::parse_from(argv);
    let root = Path::new(".");
    match args.action {
        Action::Rtk => writeln!(io::stdout(), "{}", rtk::status(root))?,
        Action::Hook { client, project } => {
            // A telemetry failure must never deny or rewrite a tool call.
            if hooks::receive(client, &project).is_err() {
                eprintln!("whatdid: hook event not recorded");
            }
            println!("{{}}");
        }
        Action::Install { client } => hooks::install(root, client)?,
        Action::Report {
            session,
            baseline,
            json,
            markdown,
            rtk,
            ai,
        } => {
            let store = HistoryStore::read_only(&db_path()?)?;
            let mut report = development(&store, root, session.as_deref(), baseline, ai)?;
            if rtk {
                report.rtk_project = Some(rtk::project_gain(root));
            }
            if ai {
                writeln!(
                    io::stdout(),
                    "{}",
                    whatdid_report::development::compact(&report)
                )?;
            } else if json {
                writeln!(io::stdout(), "{}", serde_json::to_string(&report)?)?;
            } else {
                write!(
                    io::stdout(),
                    "{}",
                    whatdid_report::development::render(&report, markdown)
                )?;
            }
        }
        Action::List { all } => {
            let store = HistoryStore::open(db_path()?)?;
            if all {
                println!("{}", serde_json::to_string(&store.all_sessions()?)?);
            } else {
                println!("{}", query(&store, root, None)?);
            }
        }
        Action::Show { session } => println!(
            "{}",
            query(&HistoryStore::open(db_path()?)?, root, Some(&session))?
        ),
        Action::Before { session, command } => return measure(root, session, None, command),
        Action::After { baseline, command } => return measure(root, None, Some(baseline), command),
    }
    Ok(0)
}

fn measure(
    root: &Path,
    mut session: Option<String>,
    baseline: Option<i64>,
    command: Vec<OsString>,
) -> Result<i32> {
    let project = project(root)?;
    let store = HistoryStore::open(db_path()?)?;
    let mut program = sanitize_program(&command[0]).context("missing program basename")?;
    if rtk::is_rtk(&program)
        && let Some(tool) = rtk::tool(command.get(1).and_then(|s| s.to_str()))
    {
        // Keep wrapper measurements distinct from direct invocations.
        program = format!("rtk:{tool}");
    }
    let mut previous_git = None;
    if let Some(id) = baseline {
        let (linked, git) = store
            .baseline(&project, id)?
            .context("expected a before run from this directory")?;
        let prior = store.get(id)?.context("baseline no longer available")?;
        ensure!(prior.exit_code == 0, "baseline did not succeed");
        ensure!(
            prior.program.as_deref() == Some(&program),
            "baseline program differs"
        );
        session = linked;
        previous_git = git.map(|s| serde_json::from_str::<Value>(&s)).transpose()?;
    } else if let Some(s) = &session {
        ensure!(
            !store.events(&project, s)?.is_empty(),
            "unknown session for this project"
        );
    }
    whatdid_platform::install_handlers()?;
    let git = whatdid_session::summarize_git(root)
        .ok()
        .map(|s| whatdid_report::ai::session(&s));
    let report = match whatdid_runner::run(&command[0], &command[1..], true, false, false) {
        Ok(r) => r,
        Err(whatdid_runner::Error::Spawn(e)) => {
            eprintln!("whatdid: {e}");
            return Ok(if e.kind() == io::ErrorKind::NotFound {
                127
            } else {
                126
            });
        }
        Err(e) => return Err(e.into()),
    };
    let opts = RecordOptions {
        program: Some(program),
        ..Default::default()
    };
    let output = (|| -> Result<Value> {
        let id = store.checkpoint(
            &project,
            session.as_deref(),
            baseline,
            git.as_ref().map(Value::to_string).as_deref(),
            &report,
            &opts,
        )?;
        let mut out = json!({"run_id":id,"session":session,"git":git,"report":whatdid_report::ai::run(&report)});
        if let Some(before) = baseline {
            out["baseline_id"] = json!(before);
            out["baseline_git"] = json!(previous_git);
            if report.exit_code == 0 {
                out["metrics"] = json!(store.compare(before, id)?.metrics);
            } else {
                out["metrics"] = Value::Null;
            }
        }
        Ok(out)
    })();
    match output {
        Ok(v) => {
            if let Err(e) = writeln!(io::stdout(), "{v}") {
                eprintln!("whatdid: cannot write checkpoint: {e}");
            }
        }
        Err(e) => {
            eprintln!("whatdid: cannot save or compare checkpoint: {e}");
        }
    }
    Ok(report.exit_code)
}
