//! The energy of the calling process, read from its resource usage in the version 6.

use core::ffi::c_int;

/// Fixed (format): the flavour of `proc_pid_rusage` that asks for the version 6 of the resource
/// usage (the header of the system's development kit, `sys/resource.h`, `RUSAGE_INFO_V6`); `libc`
/// names the flavours up to the version 4 only.
const RUSAGE_INFO_V6: c_int = 6;
/// Fixed (format): the bytes of `ri_uuid`, the identifier of the process's executable.
const UUID_BYTES: usize = 16;
/// Fixed (format): the counters `ri_reserved` holds at the end of the version 6.
const RESERVED_COUNTERS: usize = 6;

/// The resource usage of a process in its version 6, field by field as the header of the system's
/// development kit writes `struct rusage_info_v6` (`MacOSX27.2.sdk`, `usr/include/sys/resource.h`):
/// the system writes the whole structure; the crate reads `ri_energy_nj` only.
#[repr(C)]
#[derive(Default)]
struct ResourceUsageV6 {
    ri_uuid: [u8; UUID_BYTES],
    ri_user_time: u64,
    ri_system_time: u64,
    ri_pkg_idle_wkups: u64,
    ri_interrupt_wkups: u64,
    ri_pageins: u64,
    ri_wired_size: u64,
    ri_resident_size: u64,
    ri_phys_footprint: u64,
    ri_proc_start_abstime: u64,
    ri_proc_exit_abstime: u64,
    ri_child_user_time: u64,
    ri_child_system_time: u64,
    ri_child_pkg_idle_wkups: u64,
    ri_child_interrupt_wkups: u64,
    ri_child_pageins: u64,
    ri_child_elapsed_abstime: u64,
    ri_diskio_bytesread: u64,
    ri_diskio_byteswritten: u64,
    ri_cpu_time_qos_default: u64,
    ri_cpu_time_qos_maintenance: u64,
    ri_cpu_time_qos_background: u64,
    ri_cpu_time_qos_utility: u64,
    ri_cpu_time_qos_legacy: u64,
    ri_cpu_time_qos_user_initiated: u64,
    ri_cpu_time_qos_user_interactive: u64,
    ri_billed_system_time: u64,
    ri_serviced_system_time: u64,
    ri_logical_writes: u64,
    ri_lifetime_max_phys_footprint: u64,
    ri_instructions: u64,
    ri_cycles: u64,
    ri_billed_energy: u64,
    ri_serviced_energy: u64,
    ri_interval_max_phys_footprint: u64,
    ri_runnable_time: u64,
    ri_flags: u64,
    ri_user_ptime: u64,
    ri_system_ptime: u64,
    ri_pinstructions: u64,
    ri_pcycles: u64,
    ri_energy_nj: u64,
    ri_penergy_nj: u64,
    ri_secure_time_in_system: u64,
    ri_secure_ptime_in_system: u64,
    ri_neural_footprint: u64,
    ri_lifetime_max_neural_footprint: u64,
    ri_interval_max_neural_footprint: u64,
    ri_conclave_footprint: u64,
    ri_page_wait_time_mach: u64,
    ri_page_cache_hits: u64,
    ri_reserved: [u64; RESERVED_COUNTERS],
}

/// The energy the calling process has used since it began, in nanojoules, as the system counts
/// it (`ri_energy_nj` of the resource usage in its version 6). No administrator rights. None when
/// the system refuses the version 6, names the process by a number that does not fit, or counts
/// no energy ([`counted`]).
pub fn process_energy_nj() -> Option<u64> {
    let (read, energy_nj) = read_usage()?;
    counted(read, energy_nj)
}

/// One call of `proc_pid_rusage` in the version 6 for the calling process: its answer (zero when
/// the system gives the structure) and `ri_energy_nj`, as written. None when the number of the
/// process does not fit the system's.
fn read_usage() -> Option<(c_int, u64)> {
    let pid = c_int::try_from(std::process::id()).ok()?;
    let mut usage = ResourceUsageV6::default();
    // The system's signature takes the buffer as a pointer to `rusage_info_t`, itself a pointer;
    // it writes the structure at that address (`libproc.h`).
    let buffer = (&raw mut usage).cast::<libc::rusage_info_t>();
    // SAFETY: `proc_pid_rusage` writes, for the flavour `RUSAGE_INFO_V6`, one whole
    // `struct rusage_info_v6` at `buffer`, and touches no other memory. `buffer` points to
    // `usage`, a `ResourceUsageV6` this frame owns and that outlives the call: `repr(C)`, laid
    // out field by field as that structure (464 bytes, aligned on 8, held by the test
    // `the_structure_has_the_layout_of_the_system`), so the whole write lands inside it, aligned.
    // Every bit pattern is a valid value of its fields (integers and arrays of integers). The
    // flavour asked is the version of the buffer. `pid` is the calling process, which exists.
    let read = unsafe { libc::proc_pid_rusage(pid, RUSAGE_INFO_V6, buffer) };
    Some((read, usage.ri_energy_nj))
}

/// The energy of the answer `read` of `proc_pid_rusage`: none when the call failed (not zero), or
/// when the field is zero. A process that calls this has run code, so it has spent energy: a zero
/// says that the system does not count it (a machine without the counter), not a measure.
fn counted(read: c_int, energy_nj: u64) -> Option<u64> {
    (read == 0 && energy_nj > 0).then_some(energy_nj)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::{align_of, offset_of, size_of};

    /// Fixed (test): the size, the alignment and the place of `ri_energy_nj` of
    /// `struct rusage_info_v6`, read on the development kit of the system by a C program
    /// (`sizeof`, `_Alignof`, `offsetof`).
    const SYSTEM_SIZE: usize = 464;
    const SYSTEM_ALIGNMENT: usize = 8;
    const SYSTEM_ENERGY_OFFSET: usize = 336;

    /// The structure has the layout of the system's: the call writes inside it, and the field
    /// read is the energy.
    #[test]
    fn the_structure_has_the_layout_of_the_system() {
        assert_eq!(size_of::<ResourceUsageV6>(), SYSTEM_SIZE);
        assert_eq!(align_of::<ResourceUsageV6>(), SYSTEM_ALIGNMENT);
        assert_eq!(
            offset_of!(ResourceUsageV6, ri_energy_nj),
            SYSTEM_ENERGY_OFFSET
        );
    }

    /// A failed call or an energy the system does not count gives none, never a zero read as a
    /// measure.
    #[test]
    fn an_energy_not_counted_is_none() {
        assert_eq!(counted(0, 1_500), Some(1_500));
        assert_eq!(counted(0, 0), None);
        assert_eq!(counted(-1, 1_500), None);
    }

    /// Fixed (test): the rounds of the computation between the two readings, enough for the
    /// processor to spend energy the system counts.
    const ROUNDS: u64 = 50_000_000;

    /// Two readings around a computation: the energy does not go down. A system that refuses the
    /// version 6 gives an answer that is not zero, and the reading gives none. A machine that does
    /// not count the energy (a virtual one, for example) leaves the field at zero: the call still
    /// succeeds, and the reading gives none.
    #[test]
    fn the_energy_does_not_go_down_across_a_computation() {
        let before = read_usage();
        let mut sum = 0_u64;
        for k in 0..ROUNDS {
            sum = std::hint::black_box(sum.wrapping_mul(31).wrapping_add(k));
        }
        std::hint::black_box(sum);
        let after = read_usage();
        let (Some((read_before, before)), Some((read_after, after))) = (before, after) else {
            panic!("the number of the process fits the system's: {before:?}, {after:?}");
        };
        if read_before != 0 || read_after != 0 {
            // The system refuses the version 6: the reading gives none, never a measure.
            assert_eq!(process_energy_nj(), None, "{read_before}, {read_after}");
            return;
        }
        assert!(
            after >= before,
            "the energy went down: {before} then {after}"
        );
        assert_eq!(process_energy_nj().is_some(), after > 0, "{after}");
    }
}
