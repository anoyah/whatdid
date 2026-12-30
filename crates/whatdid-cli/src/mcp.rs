#[cfg(feature = "history")]
use crate::history::resolve_db_path;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::path::Path;
#[cfg(feature = "history")]
use whatdid_core::bench::{BenchStats, RegressionCheck};
#[cfg(feature = "history")]
use whatdid_core::history::{HistoryQuery, StatusFilter};
#[cfg(feature = "history")]
use whatdid_history::{HistoryStore, now_ms, parse_compare_spec, parse_since};

const PROTOCOL_VERSION: &str = "2024-11-05";

/// Run a strictly read-only MCP JSON-RPC 2.0 server over stdin/stdout.
pub fn serve(root: &Path, explicit_db: Option<&Path>) -> i32 {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = io::BufWriter::new(stdout.lock());
    let mut line = String::new();

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid mcp: read error: {e}");
                return 125;
            }
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("parse error: {e}") }
                });
                if write_msg(&mut writer, &err).is_err() {
                    return 125;
                }
                continue;
            }
        };

        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").unwrap_or(&Value::Null);

        // JSON-RPC notifications have no `id` and expect no reply.
        let Some(req_id) = id else {
            continue;
        };

        let response = match method {
            "initialize" => ok_response(
                req_id,
                json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "whatdid",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }),
            ),
            "ping" => ok_response(req_id, json!({})),
            "tools/list" => ok_response(req_id, json!({ "tools": tool_definitions() })),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").unwrap_or(&Value::Null);
                let result = call_tool(name, args, root, explicit_db);
                ok_response(req_id, result)
            }
            _ => err_response(req_id, -32601, format!("method not found: {method}")),
        };

        if write_msg(&mut writer, &response).is_err() {
            return 125;
        }
    }
    0
}

fn write_msg(writer: &mut impl Write, val: &Value) -> io::Result<()> {
    serde_json::to_writer(&mut *writer, val).map_err(io::Error::other)?;
    writer.write_all(b"\n")?;
    writer.flush()
}

fn ok_response(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn err_response(id: Value, code: i32, message: String) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

fn tool_ok(text: String) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": false
    })
}

fn tool_err(message: impl Into<String>) -> Value {
    json!({
        "content": [{ "type": "text", "text": message.into() }],
        "isError": true
    })
}

fn tool_definitions() -> Value {
    let ro = json!({
        "readOnlyHint": true,
        "destructiveHint": false,
        "idempotentHint": true,
        "openWorldHint": false
    });
    #[cfg_attr(not(feature = "history"), allow(unused_mut))]
    let mut tools = vec![json!({
        "name": "whatdid_session_summary",
        "description": "Summarize Git working tree status, line changes, and language breakdown for the configured root directory (read-only).",
        "annotations": ro,
        "inputSchema": {
            "type": "object",
            "properties": {"compact":{"type":"boolean","description":"Return counts only, omitting paths and per-file details."}},
            "additionalProperties": false
        }
    })];
    #[cfg(feature = "history")]
    tools.extend(history_tool_definitions(&ro));
    Value::Array(tools)
}

#[cfg(feature = "history")]
fn history_tool_definitions(ro: &Value) -> Vec<Value> {
    let val = json!([
        {
            "name":"whatdid_development_report",
            "description":"Summarize a session or baseline. Prefer compact=true for counts and measured totals. Current Git counts do not establish attribution.",
            "annotations":ro,
            "inputSchema":{"type":"object","properties":{"session":{"type":"string"},"baseline_id":{"type":"integer","minimum":1},"compact":{"type":"boolean"}},"oneOf":[{"required":["session"]},{"required":["baseline_id"]}],"additionalProperties":false}
        },
        {
            "name":"whatdid_ai_sessions",
            "description":"List recent AI conversations under the configured root, or inspect a session's last 100 tool calls and checkpoint IDs. Hook intervals are not process durations.",
            "annotations":ro,
            "inputSchema":{"type":"object","properties":{"session":{"type":"string"}},"additionalProperties":false}
        },
        {
            "name": "whatdid_history_list",
            "description": "Query recorded command runs from local SQLite history (read-only; never exposes arguments or environment).",
            "annotations": ro,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "program": { "type": "string", "description": "Filter by executable basename" },
                    "tag": { "type": "string", "description": "Filter by user-supplied tag" },
                    "status": { "type": "string", "enum": ["ok", "fail"], "description": "Filter by exit status" },
                    "since": { "type": "string", "description": "Duration (e.g. 24h, 7d) or YYYY-MM-DD" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500, "description": "Maximum rows to return (default 20)" }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "whatdid_history_show",
            "description": "Return detailed metrics for one recorded run ID from local SQLite history.",
            "annotations": ro,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "minimum": 1 }
                },
                "required": ["id"],
                "additionalProperties": false
            }
        },
        {
            "name": "whatdid_history_compare",
            "description": "Compare two recorded runs (e.g. '10..15', 'prev..latest', or '10').",
            "annotations": ro,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "spec": { "type": "string" },
                    "program": { "type": "string" },
                    "tag": { "type": "string" }
                },
                "required": ["spec"],
                "additionalProperties": false
            }
        },
        {
            "name": "whatdid_history_trends",
            "description": "Compute chronological trend statistics across matching recorded runs.",
            "annotations": ro,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "program": { "type": "string" },
                    "tag": { "type": "string" },
                    "status": { "type": "string", "enum": ["ok", "fail"] },
                    "since": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500 }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "whatdid_history_stats",
            "description": "Return SQLite history database path, size, schema version and record counts.",
            "annotations": ro,
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
        {
            "name": "whatdid_regression_check",
            "description": "Compare the latest recorded run against the median of prior matching runs and report whether wall time regressed beyond max_regression_percent (read-only).",
            "annotations": ro,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "program": { "type": "string", "description": "Filter by executable basename" },
                    "tag": { "type": "string", "description": "Filter by user-supplied tag" },
                    "max_regression_percent": { "type": "number", "minimum": 0, "description": "Maximum allowed regression percentage (default 10.0)" },
                    "baseline_runs": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Number of prior runs used for the baseline median (default 5)" }
                },
                "additionalProperties": false
            }
        }
    ]);
    val.as_array().cloned().unwrap_or_default()
}

fn call_tool(name: &str, args: &Value, root: &Path, explicit_db: Option<&Path>) -> Value {
    if name == "whatdid_session_summary" {
        let compact = match args.get("compact") {
            Some(Value::Bool(value)) => *value,
            None => false,
            _ => return tool_err("compact must be a boolean".to_owned()),
        };
        return match whatdid_session::summarize_git(root) {
            Ok(summary) if compact => tool_ok(whatdid_report::ai::session(&summary).to_string()),
            Ok(summary) => match whatdid_report::session::json(&summary) {
                Ok(text) => tool_ok(text),
                Err(e) => tool_err(format!("serialization error: {e}")),
            },
            Err(e) => tool_err(e.to_string()),
        };
    }
    #[cfg(feature = "history")]
    {
        if name == "whatdid_development_report" {
            let compact = match args.get("compact") {
                Some(Value::Bool(b)) => *b,
                None => false,
                _ => return tool_err("compact must be a boolean"),
            };
            let (session, baseline) = match (args.get("session"), args.get("baseline_id")) {
                (Some(Value::String(s)), None) if !s.is_empty() => (Some(s.as_str()), None),
                (None, Some(v)) if v.as_i64().is_some_and(|n| n > 0) => (None, v.as_i64()),
                _ => return tool_err("provide either session or a positive baseline_id"),
            };
            return match open_store(explicit_db).and_then(|store| {
                crate::track::development(&store, root, session, baseline, compact)
                    .map_err(|e| e.to_string())
            }) {
                Ok(report) if compact => {
                    tool_ok(whatdid_report::development::compact(&report).to_string())
                }
                Ok(report) => match serde_json::to_string(&report) {
                    Ok(text) => tool_ok(text),
                    Err(e) => tool_err(e.to_string()),
                },
                Err(e) => tool_err(e),
            };
        }
        if name == "whatdid_ai_sessions" {
            let session = match args.get("session") {
                Some(Value::String(s)) => Some(s.as_str()),
                None => None,
                _ => return tool_err("session must be a string"),
            };
            return match open_store(explicit_db).and_then(|store| {
                crate::track::query(&store, root, session).map_err(|e| e.to_string())
            }) {
                Ok(val) => tool_ok(val.to_string()),
                Err(e) => tool_err(e),
            };
        }
        call_history_tool(name, args, explicit_db)
    }
    #[cfg(not(feature = "history"))]
    {
        let _ = (args, explicit_db);
        tool_err(format!(
            "tool '{name}' unavailable: binary built without the 'history' feature"
        ))
    }
}

#[cfg(feature = "history")]
fn call_history_tool(name: &str, args: &Value, explicit_db: Option<&Path>) -> Value {
    match name {
        "whatdid_history_list" => {
            let store = match open_store(explicit_db) {
                Ok(s) => s,
                Err(e) => return tool_err(e),
            };
            let query = match parse_query(args, 20) {
                Ok(q) => q,
                Err(e) => return tool_err(e),
            };
            match store.query(&query) {
                Ok(rows) => match whatdid_report::history::json_list(&rows) {
                    Ok(text) => tool_ok(text),
                    Err(e) => tool_err(format!("serialization error: {e}")),
                },
                Err(e) => tool_err(e.to_string()),
            }
        }
        "whatdid_history_show" => {
            let Some(id) = args.get("id").and_then(Value::as_i64).filter(|v| *v > 0) else {
                return tool_err("argument 'id' must be a positive integer");
            };
            let store = match open_store(explicit_db) {
                Ok(s) => s,
                Err(e) => return tool_err(e),
            };
            match store.get(id) {
                Ok(Some(rec)) => match whatdid_report::history::json_show(&rec) {
                    Ok(text) => tool_ok(text),
                    Err(e) => tool_err(format!("serialization error: {e}")),
                },
                Ok(None) => tool_err(format!("run #{id} not found")),
                Err(e) => tool_err(e.to_string()),
            }
        }
        "whatdid_history_compare" => {
            let Some(spec) = args.get("spec").and_then(Value::as_str) else {
                return tool_err("argument 'spec' is required");
            };
            let (left_ref, right_ref) = match parse_compare_spec(spec) {
                Ok(pair) => pair,
                Err(e) => return tool_err(e.to_string()),
            };
            let store = match open_store(explicit_db) {
                Ok(s) => s,
                Err(e) => return tool_err(e),
            };
            let query = match parse_query(args, 2) {
                Ok(q) => q,
                Err(e) => return tool_err(e),
            };
            let left = match store.resolve_ref(left_ref, &query) {
                Ok(r) => r,
                Err(e) => return tool_err(e.to_string()),
            };
            let right = match store.resolve_ref(right_ref, &query) {
                Ok(r) => r,
                Err(e) => return tool_err(e.to_string()),
            };
            let cmp = HistoryStore::compare_records(left, right);
            match whatdid_report::history::json_compare(&cmp) {
                Ok(text) => tool_ok(text),
                Err(e) => tool_err(format!("serialization error: {e}")),
            }
        }
        "whatdid_history_trends" => {
            let store = match open_store(explicit_db) {
                Ok(s) => s,
                Err(e) => return tool_err(e),
            };
            let query = match parse_query(args, 50) {
                Ok(q) => q,
                Err(e) => return tool_err(e),
            };
            match store.trends(&query) {
                Ok(t) => match whatdid_report::history::json_trends(&t) {
                    Ok(text) => tool_ok(text),
                    Err(e) => tool_err(format!("serialization error: {e}")),
                },
                Err(e) => tool_err(e.to_string()),
            }
        }
        "whatdid_history_stats" => {
            let store = match open_store(explicit_db) {
                Ok(s) => s,
                Err(e) => return tool_err(e),
            };
            match store.stats() {
                Ok(s) => match whatdid_report::history::json_stats(&s) {
                    Ok(text) => tool_ok(text),
                    Err(e) => tool_err(format!("serialization error: {e}")),
                },
                Err(e) => tool_err(e.to_string()),
            }
        }
        "whatdid_regression_check" => {
            let store = match open_store(explicit_db) {
                Ok(s) => s,
                Err(e) => return tool_err(e),
            };
            let max_pct = args
                .get("max_regression_percent")
                .and_then(Value::as_f64)
                .unwrap_or(10.0);
            if !max_pct.is_finite() || max_pct < 0.0 {
                return tool_err("argument 'max_regression_percent' must be a non-negative number");
            }
            let baseline_runs = args
                .get("baseline_runs")
                .and_then(Value::as_u64)
                .map(|v| v.clamp(1, 100) as usize)
                .unwrap_or(5);
            let query = match parse_query(args, baseline_runs + 1) {
                Ok(mut q) => {
                    q.limit = Some(baseline_runs + 1);
                    q
                }
                Err(e) => return tool_err(e),
            };
            let rows = match store.query(&query) {
                Ok(r) => r,
                Err(e) => return tool_err(e.to_string()),
            };
            if rows.len() < 2 {
                return tool_err("need at least 2 matching recorded runs to check for regression");
            }
            let latest = &rows[0];
            let prior = &rows[1..];
            let Some(base_stats) =
                BenchStats::from_values(prior.iter().map(|r| r.elapsed_ns as f64))
            else {
                return tool_err("unable to compute baseline median from prior runs");
            };
            let check =
                RegressionCheck::evaluate(base_stats.median, latest.elapsed_ns as f64, max_pct);
            let payload = json!({
                "latest_id": latest.id,
                "baseline_runs": prior.len(),
                "baseline_stats_ns": base_stats,
                "regression": check,
            });
            tool_ok(payload.to_string())
        }
        other => tool_err(format!("unknown tool: {other}")),
    }
}

#[cfg(feature = "history")]
fn open_store(explicit_db: Option<&Path>) -> Result<HistoryStore, String> {
    let path = resolve_db_path(explicit_db)?;
    if !path.exists() {
        return Err(format!(
            "history database not found at {} (record a run with --record first)",
            path.display()
        ));
    }
    HistoryStore::read_only(&path).map_err(|e| e.to_string())
}

#[cfg(feature = "history")]
fn parse_query(args: &Value, default_limit: usize) -> Result<HistoryQuery, String> {
    let program = args
        .get("program")
        .and_then(Value::as_str)
        .map(str::to_string);
    let tag = args.get("tag").and_then(Value::as_str).map(str::to_string);
    let status = match args.get("status").and_then(Value::as_str) {
        None => None,
        Some("ok") => Some(StatusFilter::Ok),
        Some("fail") => Some(StatusFilter::Fail),
        Some(other) => return Err(format!("invalid status '{other}' (use 'ok' or 'fail')")),
    };
    let since_ms = match args.get("since").and_then(Value::as_str) {
        None => None,
        Some(spec) => Some(parse_since(spec, now_ms()).map_err(|e| e.to_string())?),
    };
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map(|v| v.clamp(1, 500) as usize)
        .unwrap_or(default_limit);
    Ok(HistoryQuery {
        program,
        tag,
        status,
        since_ms,
        limit: Some(limit),
    })
}
