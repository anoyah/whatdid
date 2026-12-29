use super::Child;
use mach2::mach_time::{mach_timebase_info, mach_timebase_info_data_t};
use whatdid_core::Counters;

pub const IO_SOURCE: &str = "macos_diskio";

pub fn sample(child: &Child) -> Counters {
    let mut data = std::mem::MaybeUninit::<libc::rusage_info_v2>::uninit();
    // SAFETY: V2 selects exactly this buffer type. The child remains unreaped
    // until all samples finish. Only a successful call initializes the buffer.
    let info = unsafe {
        if libc::proc_pid_rusage(
            child.0.as_raw(),
            libc::RUSAGE_INFO_V2,
            data.as_mut_ptr().cast(),
        ) != 0
        {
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
