use super::Child;
use mach2::mach_time::{mach_timebase_info, mach_timebase_info_data_t};
use whatdid_core::Counters;

pub const IO_SOURCE: &str = "macos_diskio";

pub fn sample(child: &Child) -> Counters {
    counters(child.0.as_raw())
}

pub fn sample_pid(pid: u32) -> Counters {
    counters(pid as i32)
}

pub fn process_alive(pid: u32) -> bool {
    // Darwin's proc_bsdinfo reports SZOMB (5) until the parent reaps it.
    info(pid).is_some_and(|p| p.pbi_status != 5)
}

pub fn process_name(pid: u32) -> Option<String> {
    let p = info(pid)?;
    let bytes = if p.pbi_name[0] != 0 {
        &p.pbi_name[..]
    } else {
        &p.pbi_comm[..]
    };
    let name = bytes
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| b as u8)
        .collect::<Vec<_>>();
    Some(String::from_utf8_lossy(&name).into_owned())
}

pub fn processes_by_pid(pid: u32) -> whatdid_core::ProcessScan {
    crate::descendants(pid, read, children)
}

fn counters(pid: i32) -> Counters {
    let mut data = std::mem::MaybeUninit::<libc::rusage_info_v2>::uninit();
    // SAFETY: V2 selects exactly this buffer type. The child remains unreaped
    // until all samples finish. Only a successful call initializes the buffer.
    let info = unsafe {
        if libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, data.as_mut_ptr().cast()) != 0 {
            return Counters::default();
        }
        data.assume_init()
    };
    let mut base = mach_timebase_info_data_t { numer: 0, denom: 0 };
    // SAFETY: base is a writable timebase structure with the required ABI.
    let cpu_ns = if unsafe { mach_timebase_info(&mut base) } == 0 && base.denom != 0 {
        let ticks = u128::from(info.ri_user_time) + u128::from(info.ri_system_time);
        u64::try_from(ticks * u128::from(base.numer) / u128::from(base.denom)).ok()
    } else {
        None
    };
    Counters {
        cpu_ns,
        rss_bytes: Some(info.ri_resident_size),
        read_bytes: Some(info.ri_diskio_bytesread),
        write_bytes: Some(info.ri_diskio_byteswritten),
    }
}

fn info(pid: u32) -> Option<libc::proc_bsdinfo> {
    let mut data = std::mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let len = size_of::<libc::proc_bsdinfo>() as i32;
    // SAFETY: PROC_PIDTBSDINFO fills exactly proc_bsdinfo. Reject short writes.
    unsafe {
        if libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDTBSDINFO,
            0,
            data.as_mut_ptr().cast(),
            len,
        ) != len
        {
            return None;
        }
        Some(data.assume_init())
    }
}

fn read(pid: u32) -> Option<whatdid_core::ProcessReading> {
    let p = info(pid)?;
    let counters = counters(pid as i32);
    let check = info(pid)?;
    if (p.pbi_start_tvsec, p.pbi_start_tvusec, p.pbi_ppid)
        != (
            check.pbi_start_tvsec,
            check.pbi_start_tvusec,
            check.pbi_ppid,
        )
    {
        return None;
    }
    let bytes = if p.pbi_name[0] != 0 {
        &p.pbi_name[..]
    } else {
        &p.pbi_comm[..]
    };
    let name = bytes
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| b as u8)
        .collect::<Vec<_>>();
    Some(whatdid_core::ProcessReading {
        pid,
        parent: p.pbi_ppid,
        birth: p.pbi_start_tvsec * 1_000_000 + p.pbi_start_tvusec,
        name: String::from_utf8_lossy(&name).into_owned(),
        counters,
    })
}

fn children(pid: u32) -> Option<Vec<u32>> {
    let mut ids = vec![0u32; 32];
    loop {
        // SAFETY: the kernel receives the writable byte length of this pid_t array.
        let count = unsafe {
            libc::proc_listchildpids(
                pid as i32,
                ids.as_mut_ptr().cast(),
                size_of_val(ids.as_slice()) as i32,
            )
        };
        let count = usize::try_from(count).ok()?;
        if count < ids.len() {
            ids.truncate(count);
            return Some(ids);
        }
        if ids.len() >= 8192 {
            return None;
        }
        ids.resize(ids.len() * 2, 0);
    }
}

pub fn processes(child: &Child) -> whatdid_core::ProcessScan {
    crate::descendants(super::child_id(child), read, children)
}
