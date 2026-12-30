use super::{HistoryError, HistoryStore, Result, SELECT_COLUMNS, row_to_record};
use rusqlite::{OptionalExtension, params};
use whatdid_core::history::{
    AgentSession, CheckpointSnapshot, DevelopmentReport, GitCountDelta, HistoryRecord,
    PerformancePair,
};

impl HistoryStore {
    /// Read one consistent snapshot. Unlike the timeline, totals include every retained row.
    pub fn development(
        &self,
        project: &str,
        session: Option<&str>,
        baseline: Option<i64>,
    ) -> Result<DevelopmentReport> {
        let tx = self.conn.unchecked_transaction()?;
        let mut report = DevelopmentReport {
            session: session.map(str::to_owned),
            baseline_id: baseline,
            ..Default::default()
        };
        let filter = match (session, baseline) {
            (Some(s), None) => {
                report.commands = tx
                    .query_row(
                        "SELECT client,MIN(COALESCE(pre_ms,post_ms)),MAX(COALESCE(post_ms,pre_ms)),
                     COUNT(*),SUM(pre_ms IS NOT NULL AND post_ms IS NOT NULL),COUNT(exit_code),
                     COUNT(CASE WHEN exit_code<>0 THEN 1 END) FROM tool_events
                     WHERE project=?1 AND session=?2 GROUP BY client",
                        params![project, s],
                        |r| {
                            Ok(AgentSession {
                                session: s.to_owned(),
                                client: r.get(0)?,
                                first_seen_ms: r.get(1)?,
                                last_seen_ms: r.get(2)?,
                                calls: r.get(3)?,
                                paired: r.get(4)?,
                                known_exits: r.get(5)?,
                                failed: r.get(6)?,
                            })
                        },
                    )
                    .optional()?;
                let mut stmt = tx.prepare(
                    "SELECT program,COUNT(*) FROM tool_events
                    WHERE project=?1 AND session=?2 AND program IS NOT NULL
                    GROUP BY program ORDER BY 2 DESC,program LIMIT 10",
                )?;
                report.top_programs = stmt
                    .query_map(params![project, s], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?;
                "c.session=:scope"
            }
            (None, Some(id)) if self.baseline(project, id)?.is_some() => {
                "(c.run_id=:scope OR c.baseline=:scope)"
            }
            _ => {
                return Err(HistoryError::InvalidQuery(
                    "expected a session or a retained before run from this project".into(),
                ));
            }
        };
        {
            let sql=format!("SELECT {SELECT_COLUMNS}, c.baseline AS parent_run,c.git_summary FROM checkpoints c
                JOIN runs ON runs.id=c.run_id WHERE c.project=:project AND {filter} ORDER BY c.run_id DESC");
            let mut stmt = tx.prepare(&sql)?;
            let scope: &dyn rusqlite::ToSql = if session.is_some() {
                &session
            } else {
                &baseline
            };
            let mut rows =
                stmt.query(rusqlite::named_params! {":project":project,":scope":scope})?;
            while let Some(row) = rows.next()? {
                let run = row_to_record(row)??;
                let parent: Option<i64> = row.get("parent_run")?;
                let snapshot = CheckpointSnapshot {
                    run_id: run.id,
                    counts: row
                        .get::<_, Option<String>>("git_summary")?
                        .and_then(|v| serde_json::from_str(&v).ok()),
                };
                if report.last_checkpoint.is_none() {
                    report.last_checkpoint = Some(snapshot.clone());
                }
                report.first_checkpoint = Some(snapshot);
                add_resources(&mut report, &run);
                if let Some(id) = parent {
                    let Some(before) = self.get(id)?.filter(|b| {
                        b.exit_code == 0 && run.exit_code == 0 && b.program == run.program
                    }) else {
                        report.skipped_pairs += 1;
                        continue;
                    };
                    report.compared += 1;
                    report.faster += usize::from(run.elapsed_ns < before.elapsed_ns);
                    report.slower += usize::from(run.elapsed_ns > before.elapsed_ns);
                    if report.recent_pairs.len() < 20 {
                        let mut cmp = Self::compare_records(before, run);
                        cmp.metrics.retain(|m| {
                            matches!(
                                m.name,
                                "wall_ns"
                                    | "cpu_total_ns"
                                    | "peak_memory_bytes"
                                    | "read_bytes"
                                    | "write_bytes"
                            )
                        });
                        report.recent_pairs.push(PerformancePair {
                            baseline_id: id,
                            run_id: cmp.target.id,
                            program: cmp.target.program,
                            metrics: cmp.metrics,
                        });
                    }
                }
            }
        }
        if report.commands.is_none() && report.resources.runs == 0 {
            return Err(HistoryError::InvalidQuery(
                "no retained observations for this project and session".into(),
            ));
        }
        if report.resources.runs > 1 {
            let complete = |s: &CheckpointSnapshot| {
                s.counts.as_ref().is_some_and(|g| {
                    g.unknown_line_counts == 0 && g.git.as_ref().is_some_and(|v| !v.truncated)
                })
            };
            if let (Some(a), Some(b)) = (
                report
                    .first_checkpoint
                    .as_ref()
                    .filter(|s| complete(s))
                    .and_then(|s| s.counts.as_ref()),
                report
                    .last_checkpoint
                    .as_ref()
                    .filter(|s| complete(s))
                    .and_then(|s| s.counts.as_ref()),
            ) {
                report.checkpoint_count_delta = Some(GitCountDelta {
                    files_changed: i128::from(b.files_changed) - i128::from(a.files_changed),
                    lines_added: i128::from(b.lines_added) - i128::from(a.lines_added),
                    lines_removed: i128::from(b.lines_removed) - i128::from(a.lines_removed),
                });
            }
        }
        tx.commit()?;
        Ok(report)
    }
}

fn add_resources(out: &mut DevelopmentReport, run: &HistoryRecord) {
    let r = &mut out.resources;
    r.runs += 1;
    r.failed += usize::from(run.exit_code != 0);
    *r.elapsed_ns.get_or_insert(0) += run.elapsed_ns;
    if let (Some(user), Some(system)) = (run.user_cpu_ns, run.system_cpu_ns) {
        *r.cpu_ns.get_or_insert(0) += u128::from(user) + u128::from(system);
        r.cpu_runs += 1;
    }
    if let Some(peak) = run.peak_memory_bytes {
        r.peak_memory_bytes = Some(r.peak_memory_bytes.unwrap_or_default().max(peak));
        r.memory_runs += 1;
    }
    if let Some(n) = run.read_bytes {
        *r.read_bytes.get_or_insert(0) += u128::from(n);
        r.read_runs += 1;
    }
    if let Some(n) = run.write_bytes {
        *r.write_bytes.get_or_insert(0) += u128::from(n);
        r.write_runs += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatdid_core::{
        Report,
        history::{RecordOptions, ToolEvent},
    };
    #[test]
    fn totals_outlive_display_limits_and_skip_deleted_baselines() {
        let mut store = HistoryStore::open_in_memory().unwrap();
        let event = ToolEvent {
            session: "conversation".into(),
            client: "codex".into(),
            program: Some("cargo".into()),
            pre_ms: Some(crate::now_ms()),
            post_ms: None,
            exit_code: None,
        };
        let mut run = Report {
            exit_code: 0,
            signal: None,
            elapsed_ns: 10,
            usage: Default::default(),
            resources: Default::default(),
            files: None,
            processes: None,
        };
        let opts = RecordOptions {
            program: Some("cargo".into()),
            ..Default::default()
        };
        let before = store
            .checkpoint("p", Some("conversation"), None, None, &run, &opts)
            .unwrap();
        run.elapsed_ns = 8;
        run.usage.peak_memory_bytes = Some(100);
        run.resources.read_bytes = Some(0);
        for i in 0..101 {
            store.observe_tool("p", &i.to_string(), &event).unwrap();
            store
                .checkpoint("p", Some("conversation"), Some(before), None, &run, &opts)
                .unwrap();
        }
        let get = || store.development("p", Some("conversation"), None).unwrap();
        let task = get();
        assert_eq!(task.commands.unwrap().calls, 101);
        assert_eq!(task.resources.elapsed_ns, Some(818));
        assert_eq!(task.resources.peak_memory_bytes, Some(100));
        assert_eq!(task.resources.memory_runs, 101);
        assert_eq!(task.resources.read_bytes, Some(0));
        assert_eq!(task.resources.cpu_ns, None);
        assert_eq!(task.faster, 101);
        assert_eq!(task.recent_pairs.len(), 20);
        assert!(
            store
                .development("other", Some("conversation"), None)
                .is_err()
        );
        store.delete(before).unwrap();
        assert_eq!(get().skipped_pairs, 101);
    }
}
