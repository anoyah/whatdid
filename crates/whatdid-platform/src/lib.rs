use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

// Keep the first interrupt across sequential children, even if a child handles it.
static INTERRUPT: AtomicI32 = AtomicI32::new(0);

fn record_interrupt(code: i32) {
    let _ = INTERRUPT.compare_exchange(0, code, Ordering::Relaxed, Ordering::Relaxed);
}

pub fn interrupt_exit_code() -> Option<i32> {
    let code = INTERRUPT.load(Ordering::Relaxed);
    (code != 0).then_some(code)
}

// Single-use wrapper. Once the child has exited, interrupts can stop
// post-processing without replacing the child's exit status.
static POST_RUN: AtomicBool = AtomicBool::new(false);
static CANCELLED: AtomicBool = AtomicBool::new(false);

/// Traverse only descendants of the owned command. Validate each edge again
/// when opening a child, since a snapshot can race with reparenting or PID reuse.
fn descendants(
    root: u32,
    mut read: impl FnMut(u32) -> Option<whatdid_core::ProcessReading>,
    mut children: impl FnMut(u32) -> Option<Vec<u32>>,
) -> whatdid_core::ProcessScan {
    use std::collections::{HashSet, VecDeque};
    let mut scan = whatdid_core::ProcessScan::default();
    let mut pending = VecDeque::from([(root, None)]);
    let mut seen = HashSet::from([root]);
    while let Some((pid, edge)) = pending.pop_front() {
        let Some(p) = read(pid) else {
            scan.incomplete = true;
            continue;
        };
        if let Some((parent, birth)) = edge
            && (p.parent != parent || p.birth < birth)
        {
            scan.incomplete = true;
            continue;
        }
        let birth = p.birth;
        scan.readings.push(p);
        let Some(mut ids) = children(pid) else {
            scan.incomplete = true;
            continue;
        };
        ids.sort_unstable();
        for id in ids {
            if seen.len() >= whatdid_core::PROCESS_LIMIT {
                scan.incomplete = true;
                scan.truncated = true;
                break;
            }
            if id != 0 && seen.insert(id) {
                pending.push_back((id, Some((pid, birth))));
            }
        }
    }
    scan
}

pub fn start_post_run() {
    POST_RUN.store(true, Ordering::Relaxed);
}

pub fn cancelled() -> bool {
    CANCELLED.load(Ordering::Relaxed)
}

fn cancel_post_run() -> bool {
    if !POST_RUN.load(Ordering::Relaxed) {
        return false;
    }
    CANCELLED.store(true, Ordering::Relaxed);
    true
}

#[cfg(test)]
#[test]
fn traversal_checks_parent_identity_and_deduplicates() {
    let scan = descendants(
        10,
        |pid| {
            Some(whatdid_core::ProcessReading {
                pid,
                parent: if pid == 13 { 99 } else { 10 },
                birth: if pid == 12 { 2 } else { pid as u64 },
                name: String::new(),
                counters: Default::default(),
            })
        },
        |pid| {
            Some(if pid == 10 {
                vec![10, 11, 12, 13, 11]
            } else {
                vec![]
            })
        },
    );
    assert!(scan.incomplete);
    assert_eq!(
        scan.readings.iter().map(|p| p.pid).collect::<Vec<_>>(),
        [10, 11]
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Quit,
    Interrupt,
    Pause,
    NextTab,
    Tab(usize),
    Up,
    Down,
}

fn decode_key(bytes: &[u8]) -> Option<crate::Key> {
    match bytes {
        [b'q'] | [b'Q'] => Some(crate::Key::Quit),
        [3] => Some(crate::Key::Interrupt),
        [b' '] | [b'p'] | [b'P'] => Some(crate::Key::Pause),
        [b'\t'] => Some(crate::Key::NextTab),
        [b'1'] => Some(crate::Key::Tab(0)),
        [b'2'] => Some(crate::Key::Tab(1)),
        [b'3'] => Some(crate::Key::Tab(2)),
        [b'4'] => Some(crate::Key::Tab(3)),
        [b'k'] | [b'K'] | [0x1b, b'[', b'A'] => Some(crate::Key::Up),
        [b'j'] | [b'J'] | [0x1b, b'[', b'B'] => Some(crate::Key::Down),
        _ => None,
    }
}

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;
