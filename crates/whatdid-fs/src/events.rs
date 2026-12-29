//! Bounded live filesystem event observer built on scoped metadata snapshots.
use super::{
    Mode, display,
    snapshot::{Scope, Snapshot},
};
use ignore::gitignore::GitignoreBuilder;
use std::{io, path::Path, time::Duration};
use whatdid_core::{EVENT_LIMIT, FileEvent, FileEventKind};

pub fn event_interval(elapsed: Duration) -> Duration {
    Duration::from_millis(match elapsed.as_secs() {
        0..=9 => 250,
        10..=59 => 500,
        _ => 1000,
    })
}

pub struct EventStream {
    scope: Scope,
    previous: Snapshot,
    pub root_label: String,
    pub scan_errors: usize,
}

impl EventStream {
    pub fn start(root: &Path, exclusions: &[String], gitignore: bool) -> io::Result<Self> {
        let root_label = display(root);
        let root = root.canonicalize()?;
        if !root.is_dir() {
            return Err(io::Error::other("observation root must be a directory"));
        }
        let mut builder = GitignoreBuilder::new(&root);
        for pattern in exclusions {
            if pattern.trim().is_empty() || pattern.starts_with(['#', '!']) {
                return Err(io::Error::other("expected a non-empty exclusion glob"));
            }
            builder.add_line(None, pattern).map_err(io::Error::other)?;
        }
        let scope = Scope {
            root,
            exclude: builder.build().map_err(io::Error::other)?,
            gitignore,
            mode: Mode::Metadata,
        };
        let previous = scope.scan(|| false);
        let scan_errors = previous.errors;
        Ok(Self {
            scope,
            previous,
            root_label,
            scan_errors,
        })
    }

    pub fn poll(&mut self, elapsed_ns: u128, cancelled: fn() -> bool) -> Vec<FileEvent> {
        let mut next = self.scope.scan(cancelled);
        self.scan_errors += next.errors;
        if cancelled() {
            self.scan_errors += 1;
            return Vec::new();
        }
        let mut events = Vec::new();
        for (path, old) in &self.previous.entries {
            if path.ancestors().any(|p| next.skipped.contains(p)) {
                continue;
            }
            match next.entries.get(path) {
                None => events.push(FileEvent {
                    elapsed_ns,
                    path: display(path),
                    kind: FileEventKind::Deleted,
                    bytes: None,
                    delta_bytes: -i128::from(old.size),
                }),
                Some(new) if old.size != new.size || old.modified != new.modified => {
                    events.push(FileEvent {
                        elapsed_ns,
                        path: display(path),
                        kind: FileEventKind::Modified,
                        bytes: Some(new.size),
                        delta_bytes: i128::from(new.size) - i128::from(old.size),
                    });
                }
                Some(_) => {}
            }
        }
        for (path, new) in &next.entries {
            if path.ancestors().any(|p| self.previous.skipped.contains(p)) {
                continue;
            }
            if !self.previous.entries.contains_key(path) {
                events.push(FileEvent {
                    elapsed_ns,
                    path: display(path),
                    kind: FileEventKind::Created,
                    bytes: Some(new.size),
                    delta_bytes: i128::from(new.size),
                });
            }
        }
        // Keep skipped paths consistent only with the newest complete scan.
        next.skipped
            .retain(|p| next.entries.contains_key(p) || self.scope.root.join(p).exists());
        self.previous = next;
        events.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        events
    }
}

#[derive(Default)]
pub struct EventLog {
    pub events: Vec<FileEvent>,
    pub dropped: usize,
    pub scan_errors: usize,
}

impl EventLog {
    pub fn push_all(&mut self, incoming: impl IntoIterator<Item = FileEvent>) {
        for event in incoming {
            if self.events.len() >= EVENT_LIMIT {
                self.events.remove(0);
                self.dropped += 1;
            }
            self.events.push(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn event_stream_tracks_create_modify_delete() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("keep.txt"), "hello").unwrap();
        fs::write(dir.path().join("drop.txt"), "bye").unwrap();
        let mut stream = EventStream::start(dir.path(), &[], true).unwrap();

        fs::write(dir.path().join("added.txt"), "new!").unwrap();
        fs::write(dir.path().join("keep.txt"), "hello world").unwrap();
        fs::remove_file(dir.path().join("drop.txt")).unwrap();

        let events = stream.poll(100_000_000, || false);
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].path, "added.txt");
        assert_eq!(events[0].kind, FileEventKind::Created);
        assert_eq!(events[0].delta_bytes, 4);
        assert_eq!(events[1].path, "drop.txt");
        assert_eq!(events[1].kind, FileEventKind::Deleted);
        assert_eq!(events[1].delta_bytes, -3);
        assert_eq!(events[2].path, "keep.txt");
        assert_eq!(events[2].kind, FileEventKind::Modified);
        assert_eq!(events[2].delta_bytes, 6);

        // No further changes yields no events.
        assert!(stream.poll(200_000_000, || false).is_empty());
    }

    #[test]
    fn event_log_stays_bounded() {
        let mut log = EventLog::default();
        for i in 0..(EVENT_LIMIT + 10) {
            log.push_all([FileEvent {
                elapsed_ns: i as u128,
                path: format!("f{i}"),
                kind: FileEventKind::Created,
                bytes: Some(1),
                delta_bytes: 1,
            }]);
        }
        assert_eq!(log.events.len(), EVENT_LIMIT);
        assert_eq!(log.dropped, 10);
        assert_eq!(log.events.first().unwrap().path, "f10");
        assert_eq!(
            log.events.last().unwrap().path,
            format!("f{}", EVENT_LIMIT + 9)
        );
    }
}
