use super::Child;
use whatdid_core::Counters;

pub const IO_SOURCE: &str = "linux_proc_io";

pub fn sample(child: &Child) -> Counters {
    let base = format!("/proc/{}", child.0.as_raw());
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
