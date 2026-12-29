//! One compact baseline for command metadata comparisons. The second
//! traversal consumes matches without allocating a second file index.
use super::{Scope, Snapshot, file_change};
use std::{ffi::OsStr, path::Path, time::SystemTime};
use whatdid_core::FileImpact;

struct Row {
    end: usize,
    size: u64,
    state: State,
}

// Once a name matches, its timestamp is no longer needed. Reuse the
// space for a changed size instead of retaining another owned path.
enum State {
    Original(SystemTime),
    Unchanged,
    Modified(u64),
}

// Grow without copying or briefly retaining two large row allocations.
const BLOCK: usize = 4096;

#[derive(Default)]
struct Rows {
    blocks: Vec<Vec<Row>>,
    len: usize,
}

impl Rows {
    fn push(&mut self, row: Row) {
        if self.len.is_multiple_of(BLOCK) {
            self.blocks.push(Vec::with_capacity(BLOCK));
        }
        self.blocks[self.len / BLOCK].push(row);
        self.len += 1;
    }

    fn get(&self, i: usize) -> &Row {
        &self.blocks[i / BLOCK][i % BLOCK]
    }

    fn get_mut(&mut self, i: usize) -> &mut Row {
        &mut self.blocks[i / BLOCK][i % BLOCK]
    }
}

pub(super) struct Index {
    names: Vec<u8>,
    rows: Rows,
    scan: Snapshot,
}

fn key_at<'a>(names: &'a [u8], rows: &Rows, index: usize) -> &'a [u8] {
    let start = if index == 0 {
        0
    } else {
        rows.get(index - 1).end
    };
    &names[start..rows.get(index).end]
}

#[derive(Default)]
struct Lookup {
    next: usize,
    sorted: Option<Vec<usize>>,
}

impl Lookup {
    fn find(&mut self, names: &[u8], rows: &Rows, key: &[u8]) -> Option<usize> {
        // Directory order is never assumed. Identical prefixes need only a
        // byte comparison. On divergence index the entire baseline once.
        if self.sorted.is_none() && self.next < rows.len && key_at(names, rows, self.next) == key {
            let current = self.next;
            self.next += 1;
            return Some(current);
        }
        let order = self.sorted.get_or_insert_with(|| {
            let mut order: Vec<_> = (0..rows.len).collect();
            order.sort_unstable_by_key(|&i| key_at(names, rows, i));
            order
        });
        order
            .binary_search_by_key(&key, |&i| key_at(names, rows, i))
            .ok()
            .map(|i| order[i])
    }
}

impl Index {
    pub fn capture(scope: &Scope) -> Self {
        let mut names = Vec::new();
        let mut rows = Rows::default();
        let scan = scope.visit(
            || false,
            |path, entry| {
                if let Some(modified) = entry.modified {
                    names.extend_from_slice(path.as_os_str().as_encoded_bytes());
                    rows.push(Row {
                        end: names.len(),
                        size: entry.size,
                        state: State::Original(modified),
                    });
                }
            },
        );
        Self { names, rows, scan }
    }

    pub fn compare(
        self,
        scope: &Scope,
        mut report: FileImpact,
        cancelled: fn() -> bool,
    ) -> FileImpact {
        let Self {
            names,
            mut rows,
            scan,
        } = self;
        let mut additions = Vec::new();
        let mut unchanged = 0;
        let mut lookup = Lookup::default();
        let after = scope.visit(cancelled, |path, new| {
            let key = path.as_os_str().as_encoded_bytes();
            match lookup.find(&names, &rows, key) {
                Some(i) => {
                    let row = rows.get_mut(i);
                    if let State::Original(old) = row.state {
                        row.state = if row.size == new.size && Some(old) == new.modified {
                            unchanged += 1;
                            State::Unchanged
                        } else {
                            State::Modified(new.size)
                        };
                    }
                }
                None if !path.ancestors().any(|p| scan.skipped.contains(p)) => {
                    additions.push((path, new.size));
                }
                None => {}
            }
        });
        report.scan_errors = scan.errors + after.errors;
        if cancelled() {
            report.scan_errors += 1;
            return report;
        }
        drop(lookup);
        if after.skipped.is_empty() {
            report
                .changes
                .reserve_exact(rows.len - unchanged + additions.len());
        }
        let mut start = 0;
        // Consume and free each block as the report grows.
        for row in rows.blocks.into_iter().flatten() {
            let key = &names[start..row.end];
            start = row.end;
            if matches!(row.state, State::Unchanged) {
                continue;
            }
            if cancelled() {
                report.scan_errors += 1;
                return report;
            }
            // SAFETY: capture stored each complete OsStr encoding and its
            // end offset in this process. Only separate indices are sorted,
            // so neighboring offsets still delimit the original whole path.
            let name = unsafe { OsStr::from_encoded_bytes_unchecked(key) };
            let path = Path::new(name);
            let new = match row.state {
                State::Modified(size) => Some(size),
                _ if path.ancestors().any(|p| after.skipped.contains(p)) => continue,
                _ => None,
            };
            let change = file_change(&mut report, path, Some(row.size), new);
            report.changes.push(change);
        }
        drop(names);
        for (path, size) in additions {
            if cancelled() {
                report.scan_errors += 1;
                break;
            }
            let change = file_change(&mut report, &path, None, Some(size));
            report.changes.push(change);
        }
        report.changes.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_prefix_and_reordered_tail_use_exact_boundaries() {
        let mut lookup = Lookup::default();
        let names = b"zzaaaaab";
        let mut rows = Rows::default();
        for end in [2, 5, 6, 8] {
            rows.push(Row {
                end,
                size: 0,
                state: State::Original(SystemTime::UNIX_EPOCH),
            });
        }
        assert_eq!(lookup.find(names, &rows, b"zz"), Some(0));
        assert!(lookup.sorted.is_none());
        assert_eq!(lookup.find(names, &rows, b"ab"), Some(3));
        assert_eq!(lookup.find(names, &rows, b"aa"), None);
        assert_eq!(lookup.find(names, &rows, b"a"), Some(2));
        assert_eq!(lookup.find(names, &rows, b"aaa"), Some(1));
        assert_eq!(lookup.find(names, &rows, b"zz"), Some(0));
    }

    #[test]
    fn names_cross_block_boundaries() {
        let mut rows = Rows::default();
        let mut names = Vec::new();
        for i in 0..=BLOCK {
            names.extend_from_slice(i.to_string().as_bytes());
            rows.push(Row {
                end: names.len(),
                size: i as u64,
                state: State::Original(SystemTime::UNIX_EPOCH),
            });
        }
        let last = BLOCK.to_string();
        assert_eq!(key_at(&names, &rows, BLOCK), last.as_bytes());
        assert_eq!(
            Lookup::default().find(&names, &rows, last.as_bytes()),
            Some(BLOCK)
        );
        rows.get_mut(BLOCK).state = State::Unchanged;
        assert!(matches!(rows.get(BLOCK - 1).state, State::Original(_)));
    }
}
