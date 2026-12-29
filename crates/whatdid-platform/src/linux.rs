use super::Child;
use whatdid_core::Counters;

pub const IO_SOURCE: &str = "linux_proc_io";

pub fn sample(child: &Child) -> Counters {
    counters(&format!("/proc/{}", child.0.as_raw()))
}

pub fn sample_pid(pid: u32) -> Counters {
    counters(&format!("/proc/{pid}"))
}

pub fn process_alive(pid: u32) -> bool {
    let stat = format!("/proc/{pid}/stat");
    std::fs::read(stat)
        .ok()
        .and_then(|bytes| identity(&bytes))
        .is_some()
}

pub fn process_name(pid: u32) -> Option<String> {
    let stat = format!("/proc/{pid}/stat");
    let (_, _, name) = identity(&std::fs::read(stat).ok()?)?;
    Some(name)
}

pub fn processes_by_pid(pid: u32) -> whatdid_core::ProcessScan {
    let mut fallback = std::cell::OnceCell::new();
    crate::descendants(pid, read, |current| {
        if fallback.get().is_none()
            && let Some(ids) = children(current)
        {
            return Some(ids);
        }
        fallback.get_or_init(parents);
        Some(
            fallback
                .get_mut()?
                .as_mut()?
                .remove(&current)
                .unwrap_or_default(),
        )
    })
}

fn counters(base: &str) -> Counters {
    let mut counters = Counters::default();
    // SAFETY: sysconf takes scalar constants and no pointers.
    let (ticks, page) = unsafe {
        (
            libc::sysconf(libc::_SC_CLK_TCK),
            libc::sysconf(libc::_SC_PAGESIZE),
        )
    };
    if let Ok(bytes) = std::fs::read(format!("{base}/stat")) {
        // The comm field may contain spaces, ')' and non-UTF-8 bytes.
        if let Some(end) = bytes.iter().rposition(|&b| b == b')')
            && let Ok(fields) = std::str::from_utf8(&bytes[end + 1..])
        {
            let mut fields = fields.split_ascii_whitespace();
            let user = fields.nth(11).and_then(|v| v.parse::<u64>().ok());
            let system = fields.next().and_then(|v| v.parse::<u64>().ok());
            let rss = fields.nth(8).and_then(|v| v.parse::<u64>().ok());
            if ticks > 0 {
                counters.cpu_ns = user
                    .zip(system)
                    .and_then(|(u, s)| u.checked_add(s))
                    .and_then(|n| {
                        u64::try_from(u128::from(n) * 1_000_000_000 / ticks as u128).ok()
                    });
            }
            if page > 0 {
                counters.rss_bytes = rss.and_then(|n| n.checked_mul(page as u64));
            }
        }
    }
    if let Ok(io) = std::fs::read_to_string(format!("{base}/io")) {
        for line in io.lines() {
            if let Some(v) = line.strip_prefix("read_bytes:") {
                counters.read_bytes = v.trim().parse().ok();
            }
            if let Some(v) = line.strip_prefix("write_bytes:") {
                counters.write_bytes = v.trim().parse().ok();
            }
        }
    }
    counters
}

fn identity(bytes: &[u8]) -> Option<(u32, u64, String)> {
    let start = bytes.iter().position(|&b| b == b'(')? + 1;
    let end = bytes.iter().rposition(|&b| b == b')')?;
    let name = String::from_utf8_lossy(bytes.get(start..end)?).into_owned();
    let mut fields = std::str::from_utf8(&bytes[end + 1..])
        .ok()?
        .split_ascii_whitespace();
    let parent = fields.nth(1)?.parse().ok()?;
    let birth = fields.nth(17)?.parse().ok()?;
    Some((parent, birth, name))
}

fn read(pid: u32) -> Option<whatdid_core::ProcessReading> {
    let base = format!("/proc/{pid}");
    let stat = format!("{base}/stat");
    let (parent, birth, name) = identity(&std::fs::read(&stat).ok()?)?;
    let counters = counters(&base);
    let check = identity(&std::fs::read(stat).ok()?)?;
    if (parent, birth) != (check.0, check.1) {
        return None;
    }
    Some(whatdid_core::ProcessReading {
        pid,
        parent,
        birth,
        name,
        counters,
    })
}

fn children(pid: u32) -> Option<Vec<u32>> {
    // A child can be forked by any thread, not only the thread-group leader.
    let mut ids = Vec::new();
    for task in std::fs::read_dir(format!("/proc/{pid}/task")).ok()? {
        let names = std::fs::read_to_string(task.ok()?.path().join("children")).ok()?;
        for id in names.split_ascii_whitespace() {
            ids.push(id.parse().ok()?);
        }
    }
    Some(ids)
}

// Some kernels omit CONFIG_PROC_CHILDREN. Index visible parent relationships
// once per scan and only open resource counters for reachable descendants.
fn parents() -> Option<std::collections::HashMap<u32, Vec<u32>>> {
    let mut map = std::collections::HashMap::<u32, Vec<u32>>::new();
    for entry in std::fs::read_dir("/proc").ok()?.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(stat) = std::fs::read(entry.path().join("stat")) else {
            continue;
        };
        if let Some((parent, _, _)) = identity(&stat) {
            map.entry(parent).or_default().push(pid);
        }
    }
    Some(map)
}

pub fn processes(child: &Child) -> whatdid_core::ProcessScan {
    let mut fallback = std::cell::OnceCell::new();
    crate::descendants(super::child_id(child), read, |pid| {
        if fallback.get().is_none()
            && let Some(ids) = children(pid)
        {
            return Some(ids);
        }
        fallback.get_or_init(parents);
        Some(
            fallback
                .get_mut()?
                .as_mut()?
                .remove(&pid)
                .unwrap_or_default(),
        )
    })
}

#[cfg(test)]
#[test]
fn stat_name_and_start_ticks() {
    let bytes = b"44 (worker (x) name) S 7 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 912 256 2048";
    assert_eq!(identity(bytes), Some((7, 912, "worker (x) name".into())));
}
