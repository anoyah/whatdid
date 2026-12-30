use super::{HistoryStore, Result, now_ms};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::path::Path;
use whatdid_core::{
    Report,
    history::{AgentSession, ProjectSession, RecordOptions, ToolEvent},
};

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS tool_events (
 project TEXT NOT NULL, session TEXT NOT NULL, call_id TEXT NOT NULL, client TEXT NOT NULL,
 program TEXT, pre_ms INTEGER, post_ms INTEGER, exit_code INTEGER,
 PRIMARY KEY(project,session,call_id)
);
CREATE INDEX IF NOT EXISTS idx_events_time ON tool_events(COALESCE(post_ms,pre_ms));
CREATE TABLE IF NOT EXISTS checkpoints (
 run_id INTEGER PRIMARY KEY, project TEXT NOT NULL, session TEXT, baseline INTEGER,
 git_summary TEXT
);
CREATE INDEX IF NOT EXISTS idx_checkpoint_session ON checkpoints(project,session,run_id);
CREATE TRIGGER IF NOT EXISTS cleanup_checkpoint AFTER DELETE ON runs
 BEGIN DELETE FROM checkpoints WHERE run_id=OLD.id; END;";

impl HistoryStore {
    /// MCP reads must never create or migrate a database.
    pub fn read_only(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Ok(Self {
            conn,
            path: Some(path.to_owned()),
        })
    }

    pub fn observe_tool(&mut self, project: &str, call: &str, event: &ToolEvent) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("INSERT INTO tool_events(project,session,call_id,client,program,pre_ms,post_ms,exit_code)
          VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
          ON CONFLICT(project,session,call_id) DO UPDATE SET
          program=COALESCE(program,excluded.program),pre_ms=COALESCE(pre_ms,excluded.pre_ms),
          post_ms=COALESCE(post_ms,excluded.post_ms),exit_code=COALESCE(exit_code,excluded.exit_code)",
          params![project,event.session,call,event.client,event.program,event.pre_ms,event.post_ms,event.exit_code])?;
        tx.execute(
            "DELETE FROM tool_events WHERE COALESCE(post_ms,pre_ms) < ?1",
            [now_ms() - 30 * 86_400_000],
        )?;
        tx.execute("DELETE FROM tool_events WHERE rowid IN
          (SELECT rowid FROM tool_events ORDER BY COALESCE(post_ms,pre_ms) DESC,rowid DESC LIMIT -1 OFFSET 10000)",[])?;
        tx.commit()?;
        Ok(())
    }

    pub fn sessions(&self, project: &str) -> Result<Vec<AgentSession>> {
        Ok(self
            .session_rows(Some(project))?
            .into_iter()
            .map(|row| row.summary)
            .collect())
    }

    pub fn all_sessions(&self) -> Result<Vec<ProjectSession>> {
        self.session_rows(None)
    }

    fn session_rows(&self, project: Option<&str>) -> Result<Vec<ProjectSession>> {
        // Global results are bounded by the tool event retention cap.
        let mut stmt = self.conn.prepare(
            "SELECT session,client,MIN(COALESCE(pre_ms,post_ms)),
             MAX(COALESCE(post_ms,pre_ms)) AS latest,COUNT(*),
             SUM(pre_ms IS NOT NULL AND post_ms IS NOT NULL),
             COUNT(exit_code),COUNT(CASE WHEN exit_code<>0 THEN 1 END),project
             FROM tool_events WHERE ?1 IS NULL OR project=?1 GROUP BY project,session,client
             ORDER BY latest DESC,session,client,project LIMIT ?2",
        )?;
        Ok(stmt
            .query_map(
                params![project, if project.is_some() { 50 } else { -1 }],
                |r| {
                    Ok(ProjectSession {
                        project: r.get(8)?,
                        summary: AgentSession {
                            session: r.get(0)?,
                            client: r.get(1)?,
                            first_seen_ms: r.get(2)?,
                            last_seen_ms: r.get(3)?,
                            calls: r.get(4)?,
                            paired: r.get(5)?,
                            known_exits: r.get(6)?,
                            failed: r.get(7)?,
                        },
                    })
                },
            )?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn events(&self, project: &str, session: &str) -> Result<Vec<ToolEvent>> {
        let mut stmt=self.conn.prepare("SELECT session,client,program,pre_ms,post_ms,exit_code
          FROM tool_events WHERE project=?1 AND session=?2 ORDER BY COALESCE(pre_ms,post_ms) DESC,rowid DESC LIMIT 100")?;
        Ok(stmt
            .query_map([project, session], |r| {
                Ok(ToolEvent {
                    session: r.get(0)?,
                    client: r.get(1)?,
                    program: r.get(2)?,
                    pre_ms: r.get(3)?,
                    post_ms: r.get(4)?,
                    exit_code: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn session_runs(&self, project: &str, session: &str) -> Result<Vec<(i64, Option<i64>)>> {
        let mut stmt=self.conn.prepare("SELECT run_id,baseline FROM checkpoints WHERE project=?1 AND session=?2 ORDER BY run_id DESC LIMIT 100")?;
        Ok(stmt
            .query_map([project, session], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn baseline(
        &self,
        project: &str,
        id: i64,
    ) -> Result<Option<(Option<String>, Option<String>)>> {
        Ok(self.conn.query_row("SELECT session,git_summary FROM checkpoints WHERE project=?1 AND run_id=?2 AND baseline IS NULL",
           params![project,id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?)
    }

    pub fn checkpoint(
        &self,
        project: &str,
        session: Option<&str>,
        baseline: Option<i64>,
        git: Option<&str>,
        report: &Report,
        opts: &RecordOptions,
    ) -> Result<i64> {
        let tx = self.conn.unchecked_transaction()?;
        let id = self.record(report, opts)?;
        tx.execute("INSERT INTO checkpoints(run_id,project,session,baseline,git_summary) VALUES(?1,?2,?3,?4,?5)",
          params![id,project,session,baseline,git])?;
        tx.commit()?;
        Ok(id)
    }
}

#[test]
fn global_sessions_keep_projects_separate_and_exceed_local_limit() {
    let mut store = HistoryStore::open_in_memory().unwrap();
    let start = now_ms() - 52;
    for time in 0..52 {
        let event = ToolEvent {
            session: (time % 51).to_string(),
            client: "codex".into(),
            program: None,
            pre_ms: Some(start + time),
            post_ms: None,
            exit_code: None,
        };
        store
            .observe_tool(if time == 51 { "b" } else { "a" }, "call", &event)
            .unwrap();
    }
    assert_eq!(store.sessions("a").unwrap().len(), 50);
    let rows = store.all_sessions().unwrap();
    assert_eq!(rows.len(), 52);
    assert_eq!(rows[0].project, "b");
    assert_eq!(rows[51].project, "a");
    assert_eq!(rows[0].summary.session, rows[51].summary.session);
}

#[test]
fn v1_upgrade_preserves_runs_and_checkpoint_deletion() {
    let store = HistoryStore::open_in_memory().unwrap();
    let report = Report {
        exit_code: 0,
        signal: None,
        elapsed_ns: 12,
        usage: Default::default(),
        resources: Default::default(),
        files: None,
        processes: None,
    };
    let opts = RecordOptions::default();
    let original = store.record(&report, &opts).unwrap();
    store.conn.execute_batch("DROP TRIGGER cleanup_checkpoint; DROP TABLE checkpoints; DROP TABLE tool_events; PRAGMA user_version=1;").unwrap();
    store.configure_and_migrate().unwrap();
    assert_eq!(store.get(original).unwrap().unwrap().elapsed_ns, 12);
    let id = store
        .checkpoint("project", None, None, None, &report, &opts)
        .unwrap();
    assert!(store.baseline("project", id).unwrap().is_some());
    assert!(store.delete(id).unwrap());
    assert!(store.baseline("project", id).unwrap().is_none());
}
