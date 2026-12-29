//! Bounded live filesystem event observer built on scoped metadata snapshots.
use super::{
    Mode, display,
    snapshot::{Scope, Snapshot},
};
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
        Self::start_interruptible(root, exclusions, gitignore, || false)
    }

    pub fn start_interruptible(
        root: &Path,
        exclusions: &[String],
        gitignore: bool,
        cancelled: fn() -> bool,
    ) -> io::Result<Self> {
        let root_label = display(root);
        let scope = Scope::new(root, exclusions, gitignore, Mode::Metadata)?;
        let previous = scope.scan(cancelled);
        let scan_errors = previous.errors;
        Ok(Self {
            scope,
            previous,
            root_label,
            scan_errors,
        })
    }

    pub fn poll(&mut self, elapsed_ns: u128, cancelled: fn() -> bool) -> Vec<FileEvent> {
        let next = self.scope.scan(cancelled);
        self.scan_errors += next.errors;
        if cancelled() {
            self.scan_errors += 1;
            return Vec::new();
        }
        let mut events = Vec::new();
        for (key, old) in &self.previous.entries {
            let path = Path::new(key);
            match next.entries.get(key) {
                None if path.ancestors().any(|p| next.skipped.contains(p)) => continue,
                None => events.push(FileEvent {
                    path_bytes_hex: super::path_hex(path),
                    elapsed_ns,
                    path: display(path),
                    kind: FileEventKind::Deleted,
                    bytes: None,
                    delta_bytes: -i128::from(old.size),
                }),
                Some(new) if old.size != new.size || old.modified != new.modified => {
                    events.push(FileEvent {
                        path_bytes_hex: super::path_hex(path),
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
        for (key, new) in &next.entries {
            let path = Path::new(key);
            if !self.previous.entries.contains_key(key)
                && !path.ancestors().any(|p| self.previous.skipped.contains(p))
            {
                events.push(FileEvent {
                    path_bytes_hex: super::path_hex(path),
                    elapsed_ns,
                    path: display(path),
                    kind: FileEventKind::Created,
                    bytes: Some(new.size),
                    delta_bytes: i128::from(new.size),
                });
            }
        }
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
        let mut iter = incoming.into_iter();
        let count = iter.size_hint().0;
        if count >= EVENT_LIMIT {
            self.dropped += self.events.len() + (count - EVENT_LIMIT);
            self.events.clear();
            if count > EVENT_LIMIT {
                iter.nth(count - EVENT_LIMIT - 1);
            }
        }
        for event in iter {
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
    fn large_batch_retains_tail_and_counts_previous_events() {
        let make = |i: usize| FileEvent {
            elapsed_ns: i as u128,
            path: i.to_string(),
            path_bytes_hex: None,
            kind: FileEventKind::Created,
            bytes: Some(0),
            delta_bytes: 0,
        };
        let mut log = EventLog::default();
        log.push_all([make(0)]);
        log.push_all((1..EVENT_LIMIT + 20).map(make));
        assert_eq!(log.events.len(), EVENT_LIMIT);
        assert_eq!(log.dropped, 20);
        assert_eq!(log.events[0].path, "20");
    }

    #[cfg(unix)]
    #[test]
    fn broken_link_replacement_respects_previous_skip() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("link");
        symlink("missing", &link).unwrap();
        let mut stream = EventStream::start(dir.path(), &[], true).unwrap();
        assert!(stream.poll(1, || false).is_empty());
        fs::remove_file(&link).unwrap();
        fs::write(link, "ignored transition").unwrap();
        assert!(stream.poll(2, || false).is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn non_utf8_events() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        let dir = tempfile::tempdir().unwrap();
        let mut stream = EventStream::start(dir.path(), &[], true).unwrap();
        fs::write(dir.path().join(OsStr::from_bytes(b"\xff")), "data").unwrap();
        let events = stream.poll(2, || false);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].path_bytes_hex.as_deref(), Some("ff"));
    }

    #[test]
    fn event_log_stays_bounded() {
        let mut log = EventLog::default();
        for i in 0..(EVENT_LIMIT + 10) {
            log.push_all([FileEvent {
                path_bytes_hex: None,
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
