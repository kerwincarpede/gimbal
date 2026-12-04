//! The cheap CPU and VM counters used while the Workspace bar is visible.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::mem::{MaybeUninit, offset_of, size_of};
use std::time::Duration;
use std::{ptr, slice};

use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSApplicationActivationPolicy, NSWorkspace};

use super::processes::{Pid, Process, ProcessSample};
use super::sampler::{CpuTicks, DetailSample, MemoryPages, Sample, pressure_level};
use super::{CoreCounts, Swap};

/// Monotonic time that includes system sleep, so old readings expire on wake.
pub(super) fn now() -> Duration {
    let mut time = MaybeUninit::<libc::timespec>::uninit();
    // SAFETY: CLOCK_MONOTONIC_RAW is a valid Darwin clock and time is writable.
    let result = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC_RAW, time.as_mut_ptr()) };
    assert_eq!(result, 0, "Could not read the monotonic clock");
    // SAFETY: A successful call initialises the timespec.
    let time = unsafe { time.assume_init() };
    Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
}

#[derive(Default)]
pub(super) struct Reader {
    host: Option<Host>,
    core_counts: OnceCell<Option<CoreCounts>>,
}

impl Reader {
    pub(super) fn read(&mut self, detail_open: bool) -> Sample {
        let host = self.host.get_or_insert_with(Host::new);
        Sample {
            cpu: host.cpu_ticks(),
            memory: host.memory_pages(),
            detail: detail_open.then(|| DetailSample {
                core_counts: *self.core_counts.get_or_init(core_counts),
                pressure: sysctl_u32(c"kern.memorystatus_vm_pressure_level")
                    .and_then(pressure_level),
                processes: process_sample(),
                swap: swap(),
            }),
        }
    }
}

struct Host {
    port: libc::mach_port_t,
    page_size: u64,
    total_bytes: Option<u64>,
}

impl Host {
    fn new() -> Self {
        // SAFETY: These take no pointers. The sampler keeps one host send right
        // and reuses it for its lifetime.
        #[allow(deprecated)]
        let port = unsafe { libc::mach_host_self() };
        // SAFETY: _SC_PAGESIZE is a valid selector with no other arguments.
        let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        Self {
            port,
            page_size: u64::try_from(page_size).unwrap_or_default(),
            total_bytes: None,
        }
    }

    fn cpu_ticks(&self) -> Option<Vec<CpuTicks>> {
        const STATES: usize = libc::CPU_STATE_MAX as usize;
        let mut processors = 0;
        let mut counters = ptr::null_mut();
        let mut count = 0;
        // SAFETY: All outputs point to the expected types. On success Mach
        // allocates the returned array in this task's address space.
        let result = unsafe {
            libc::host_processor_info(
                self.port,
                libc::PROCESSOR_CPU_LOAD_INFO,
                &mut processors,
                &mut counters,
                &mut count,
            )
        };
        if result != libc::KERN_SUCCESS || counters.is_null() {
            return None;
        }

        let len = count as usize;
        let ticks = (processors > 0 && len == processors as usize * STATES).then(|| {
            // SAFETY: The successful call returned `count` initialised words.
            // Only the copied ticks survive releasing the Mach allocation.
            unsafe { slice::from_raw_parts(counters, len) }
                .as_chunks::<STATES>()
                .0
                .iter()
                .map(|core| CpuTicks {
                    busy: (core[libc::CPU_STATE_USER as usize] as u32)
                        .wrapping_add(core[libc::CPU_STATE_SYSTEM as usize] as u32)
                        .wrapping_add(core[libc::CPU_STATE_NICE as usize] as u32),
                    idle: core[libc::CPU_STATE_IDLE as usize] as u32,
                })
                .collect()
        });
        // SAFETY: This is the buffer (and byte length) Mach allocated above.
        #[allow(deprecated)]
        unsafe {
            libc::vm_deallocate(
                libc::mach_task_self(),
                counters.addr(),
                len * size_of::<libc::integer_t>(),
            );
        }
        ticks
    }

    fn memory_pages(&mut self) -> Option<MemoryPages> {
        self.total_bytes = self.total_bytes.or_else(total_memory);
        let total_bytes = self.total_bytes?;
        if self.page_size == 0 {
            return None;
        }

        let mut count = libc::HOST_VM_INFO64_COUNT;
        // SAFETY: The statistics struct contains only integers. Zeroing also
        // initialises the tail when an older kernel returns a shorter revision.
        let mut stats: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
        // SAFETY: The buffer is aligned for the statistics struct and large
        // enough for the number of integer words passed in `count`.
        let result = unsafe {
            libc::host_statistics64(
                self.port,
                libc::HOST_VM_INFO64,
                ptr::from_mut(&mut stats).cast(),
                &mut count,
            )
        };
        const MIN_WORDS: usize = (offset_of!(libc::vm_statistics64, internal_page_count)
            + size_of::<libc::natural_t>())
            / size_of::<libc::integer_t>();
        (result == libc::KERN_SUCCESS && count as usize >= MIN_WORDS).then_some(MemoryPages {
            internal: stats.internal_page_count,
            purgeable: stats.purgeable_count,
            external: stats.external_page_count,
            wired: stats.wire_count,
            compressed: stats.compressor_page_count,
            page_size: self.page_size,
            total_bytes,
        })
    }
}

fn process_sample() -> Option<ProcessSample> {
    // SAFETY: libproc accepts a null buffer to report the required PID count.
    let count = unsafe { libc::proc_listallpids(ptr::null_mut(), 0) };
    let count = usize::try_from(count).ok().filter(|&count| count > 0)?;
    // New processes may appear between the two calls.
    let mut pids = vec![0; count + 64];
    let bytes = i32::try_from(pids.len() * size_of::<Pid>()).ok()?;
    // SAFETY: The buffer holds exactly `bytes` bytes of pid_t storage.
    let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
    let count = usize::try_from(count).ok().filter(|&count| count > 0)?;
    pids.truncate(count);

    // SAFETY: The clock takes no arguments. libproc task CPU times use the
    // same absolute ticks, so the ratio needs no timebase conversion.
    #[allow(deprecated)]
    let time = unsafe { libc::mach_absolute_time() };
    let processes = pids
        .into_iter()
        .filter_map(|pid| Some((pid, process(pid)?)))
        .collect();
    Some(ProcessSample {
        time,
        processes,
        apps: regular_apps(),
    })
}

fn process(pid: Pid) -> Option<Process> {
    if pid <= 0 {
        return None;
    }
    let mut info = MaybeUninit::<libc::proc_taskallinfo>::uninit();
    let size = size_of::<libc::proc_taskallinfo>() as i32;
    // SAFETY: The buffer is sized for PROC_PIDTASKALLINFO's output.
    let count = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTASKALLINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if count != size {
        return None;
    }
    // SAFETY: libproc filled the complete structure.
    let info = unsafe { info.assume_init() };
    Some(Process {
        parent: info.pbsd.pbi_ppid as Pid,
        started: (info.pbsd.pbi_start_tvsec, info.pbsd.pbi_start_tvusec),
        cpu_time: info
            .ptinfo
            .pti_total_user
            .saturating_add(info.ptinfo.pti_total_system),
        memory_bytes: footprint(pid).unwrap_or(0),
    })
}

/// The memory footprint Activity Monitor shows for a process.
fn footprint(pid: Pid) -> Option<u64> {
    let mut usage = MaybeUninit::<libc::rusage_info_v2>::uninit();
    // SAFETY: The buffer is sized for RUSAGE_INFO_V2, which libproc fills on success.
    let result =
        unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, usage.as_mut_ptr().cast()) };
    // SAFETY: A successful call initialises the structure.
    (result == 0).then(|| unsafe { usage.assume_init() }.ri_phys_footprint)
}

fn regular_apps() -> HashMap<Pid, String> {
    autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .filter(|app| {
                !app.isTerminated()
                    && app.activationPolicy() == NSApplicationActivationPolicy::Regular
            })
            .filter_map(|app| Some((app.processIdentifier(), app.localizedName()?.to_string())))
            .collect()
    })
}

/// Swap in use from `vm.swapusage`: a `struct xsw_usage` of total, available
/// and used bytes, then the page size and whether it is encrypted.
fn swap() -> Option<Swap> {
    let mut usage = [0; 32];
    if sysctl(c"vm.swapusage", &mut usage)? < 24 {
        return None;
    }
    let field = |at: usize| Some(u64::from_ne_bytes(usage.get(at..at + 8)?.try_into().ok()?));
    Some(Swap {
        total_bytes: field(0)?,
        used_bytes: field(16)?,
    })
}

fn total_memory() -> Option<u64> {
    let mut bytes = [0; size_of::<u64>()];
    (sysctl(c"hw.memsize", &mut bytes)? == bytes.len())
        .then(|| u64::from_ne_bytes(bytes))
        .filter(|&bytes| bytes > 0)
}

fn core_counts() -> Option<CoreCounts> {
    let levels = sysctl_u32(c"hw.nperflevels").filter(|&levels| levels > 0)?;
    let mut counts = CoreCounts {
        performance: 0,
        efficiency: 0,
    };
    for level in 0..levels {
        let name_key = CString::new(format!("hw.perflevel{level}.name")).ok()?;
        let count_key = CString::new(format!("hw.perflevel{level}.logicalcpu")).ok()?;
        let count = sysctl_u32(&count_key)?;
        let mut name = [0; 64];
        let len = sysctl(&name_key, &mut name)?;
        let name = CStr::from_bytes_with_nul(&name[..len]).ok()?;
        match name.to_bytes() {
            b"Efficiency" => counts.efficiency += count,
            b"Performance" | b"Super" => counts.performance += count,
            _ => return None,
        }
    }
    Some(counts)
}

fn sysctl_u32(name: &CStr) -> Option<u32> {
    let mut value = [0; size_of::<u32>()];
    (sysctl(name, &mut value)? == value.len()).then(|| u32::from_ne_bytes(value))
}

fn sysctl(name: &CStr, output: &mut [u8]) -> Option<usize> {
    let mut len = output.len();
    // SAFETY: The name is terminated and the writable buffer is `len`
    // bytes long. Nothing is written to the sysctl.
    let result = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            output.as_mut_ptr().cast(),
            &mut len,
            ptr::null_mut(),
            0,
        )
    };
    (result == 0 && len <= output.len()).then_some(len)
}
