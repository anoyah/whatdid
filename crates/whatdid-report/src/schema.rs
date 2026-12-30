/// Return a JSON Schema (Draft 2020-12) for one of `whatdid`'s JSON output formats.
pub fn get(kind: &str) -> Option<&'static str> {
    match kind {
        "report" => Some(REPORT_SCHEMA),
        "benchmark" => Some(BENCHMARK_SCHEMA),
        "history" => Some(HISTORY_SCHEMA),
        "session" => Some(SESSION_SCHEMA),
        _ => None,
    }
}

pub const REPORT_SCHEMA: &str = r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://github.com/anoyah/whatdid/schemas/report.schema.json",
  "title": "whatdid Report",
  "type": "object",
  "required": ["exit_code", "signal", "elapsed_ns", "user_cpu_ns", "system_cpu_ns", "peak_memory_bytes", "resources"],
  "properties": {
    "exit_code": { "type": "integer" },
    "signal": { "type": ["integer", "null"] },
    "elapsed_ns": { "type": "integer", "minimum": 0 },
    "user_cpu_ns": { "type": ["integer", "null"], "minimum": 0 },
    "system_cpu_ns": { "type": ["integer", "null"], "minimum": 0 },
    "peak_memory_bytes": { "type": ["integer", "null"], "minimum": 0 },
    "resources": {
      "type": "object",
      "required": ["average_cpu_percent", "io_source", "read_bytes", "write_bytes", "io_elapsed_ns", "samples"],
      "properties": {
        "average_cpu_percent": { "type": ["number", "null"] },
        "io_source": { "type": ["string", "null"] },
        "read_bytes": { "type": ["integer", "null"], "minimum": 0 },
        "write_bytes": { "type": ["integer", "null"], "minimum": 0 },
        "io_elapsed_ns": { "type": ["integer", "null"], "minimum": 0 },
        "samples": {
          "type": "array",
          "items": {
            "type": "object",
            "required": ["elapsed_ns", "cpu_percent", "rss_bytes", "read_bytes", "write_bytes"],
            "properties": {
              "elapsed_ns": { "type": "integer", "minimum": 0 },
              "cpu_percent": { "type": ["number", "null"] },
              "rss_bytes": { "type": ["integer", "null"], "minimum": 0 },
              "read_bytes": { "type": ["integer", "null"], "minimum": 0 },
              "write_bytes": { "type": ["integer", "null"], "minimum": 0 }
            }
          }
        }
      }
    },
    "files": { "type": "object" },
    "processes": { "type": "object" }
  }
}
"#;

pub const BENCHMARK_SCHEMA: &str = r##"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://github.com/anoyah/whatdid/schemas/benchmark.schema.json",
  "title": "whatdid BenchmarkReport",
  "type": "object",
  "required": ["warmup", "runs", "succeeded", "failed", "wall_ns", "cpu_total_ns", "peak_memory_bytes", "samples"],
  "properties": {
    "warmup": { "type": "integer", "minimum": 0 },
    "runs": { "type": "integer", "minimum": 1 },
    "succeeded": { "type": "integer", "minimum": 0 },
    "failed": { "type": "integer", "minimum": 0 },
    "wall_ns": { "$ref": "#/$defs/stats_or_null" },
    "cpu_total_ns": { "$ref": "#/$defs/stats_or_null" },
    "peak_memory_bytes": { "$ref": "#/$defs/stats_or_null" },
    "files_delta_bytes": { "$ref": "#/$defs/stats_or_null" },
    "samples": {
      "type": "array",
      "items": {
        "type": "object",
        "required": ["index", "exit_code", "signal", "elapsed_ns", "user_cpu_ns", "system_cpu_ns", "peak_memory_bytes", "average_cpu_percent"],
        "properties": {
          "index": { "type": "integer", "minimum": 1 },
          "exit_code": { "type": "integer" },
          "signal": { "type": ["integer", "null"] },
          "elapsed_ns": { "type": "integer", "minimum": 0 },
          "user_cpu_ns": { "type": ["integer", "null"] },
          "system_cpu_ns": { "type": ["integer", "null"] },
          "peak_memory_bytes": { "type": ["integer", "null"] },
          "average_cpu_percent": { "type": ["number", "null"] },
          "files": {
            "type": "object",
            "required": ["added", "modified", "deleted", "delta_bytes", "scan_errors"],
            "properties": {
              "added": { "type": "integer", "minimum": 0 },
              "modified": { "type": "integer", "minimum": 0 },
              "deleted": { "type": "integer", "minimum": 0 },
              "delta_bytes": { "type": "integer" },
              "scan_errors": { "type": "integer", "minimum": 0 }
            }
          }
        }
      }
    },
    "regression": {
      "type": "object",
      "required": ["baseline_median_ns", "current_median_ns", "delta_ns", "percent_change", "max_regression_percent", "passed"],
      "properties": {
        "baseline_median_ns": { "type": "number" },
        "current_median_ns": { "type": "number" },
        "delta_ns": { "type": "number" },
        "percent_change": { "type": ["number", "null"] },
        "max_regression_percent": { "type": "number" },
        "passed": { "type": "boolean" }
      }
    }
  },
  "$defs": {
    "stats_or_null": {
      "type": ["object", "null"],
      "properties": {
        "count": { "type": "integer", "minimum": 1 },
        "min": { "type": "number" },
        "mean": { "type": "number" },
        "median": { "type": "number" },
        "stddev": { "type": "number", "minimum": 0 },
        "p95": { "type": "number" },
        "p99": { "type": "number" },
        "max": { "type": "number" }
      }
    }
  }
}
"##;

pub const HISTORY_SCHEMA: &str = r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://github.com/anoyah/whatdid/schemas/history.schema.json",
  "title": "whatdid HistoryRecord",
  "type": "object",
  "required": ["id", "recorded_at_ms", "source", "exit_code", "elapsed_ns", "sample_count"],
  "properties": {
    "id": { "type": "integer", "minimum": 1 },
    "recorded_at_ms": { "type": "integer" },
    "source": { "type": "string", "enum": ["command", "watch"] },
    "program": { "type": ["string", "null"] },
    "tag": { "type": ["string", "null"] },
    "exit_code": { "type": "integer" },
    "signal": { "type": ["integer", "null"] },
    "elapsed_ns": { "type": "integer", "minimum": 0 },
    "user_cpu_ns": { "type": ["integer", "null"] },
    "system_cpu_ns": { "type": ["integer", "null"] },
    "peak_memory_bytes": { "type": ["integer", "null"] },
    "average_cpu_percent": { "type": ["number", "null"] },
    "io_source": { "type": ["string", "null"] },
    "read_bytes": { "type": ["integer", "null"] },
    "write_bytes": { "type": ["integer", "null"] },
    "io_elapsed_ns": { "type": ["integer", "null"] },
    "sample_count": { "type": "integer", "minimum": 0 }
  }
}
"#;

pub const SESSION_SCHEMA: &str = r#"{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://github.com/anoyah/whatdid/schemas/session.schema.json",
  "title": "whatdid SessionSummary",
  "type": "object",
  "required": ["root", "source", "files_changed", "lines_added", "lines_removed", "languages", "files"],
  "properties": {
    "root": { "type": "string" },
    "source": { "type": "string", "enum": ["git", "snapshot"] },
    "files_changed": { "type": "integer", "minimum": 0 },
    "lines_added": { "type": "integer", "minimum": 0 },
    "lines_removed": { "type": "integer", "minimum": 0 },
    "languages": {
      "type": "array",
      "items": {
        "type": "object",
        "required": ["language", "files", "lines_added", "lines_removed"],
        "properties": {
          "language": { "type": "string" },
          "files": { "type": "integer", "minimum": 0 },
          "lines_added": { "type": "integer", "minimum": 0 },
          "lines_removed": { "type": "integer", "minimum": 0 }
        }
      }
    },
    "files": { "type": "array" },
    "git": { "type": ["object", "null"] },
    "note": { "type": ["string", "null"] }
  }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_schemas_are_valid_draft_2020_12_json() {
        for kind in ["report", "benchmark", "history", "session"] {
            let raw = get(kind).expect(kind);
            let parsed: serde_json::Value = serde_json::from_str(raw).unwrap();
            assert_eq!(
                parsed["$schema"],
                "https://json-schema.org/draft/2020-12/schema"
            );
            assert!(parsed["properties"].is_object());
        }
        assert!(get("unknown").is_none());
    }
}
