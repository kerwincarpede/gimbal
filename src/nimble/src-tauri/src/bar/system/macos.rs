//! The cheap CPU and VM counters used while the Workspace bar is visible.

use std::mem::{MaybeUninit, offset_of, size_of};
use std::time::Duration;
use std::{ptr, slice};

use super::sampler::{CpuTicks, MemoryPages, Sample};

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
pub(super) struct Reader(Option<Host>);

impl Reader {
    pub(super) fn read(&mut self) -> Sample {
        let host = self.0.get_or_insert_with(Host::new);
        Sample {
            cpu: host.cpu_ticks(),
            memory: host.memory_pages(),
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
            wired: stats.wire_count,
            compressed: stats.compressor_page_count,
            page_size: self.page_size,
            total_bytes,
        })
    }
}

fn total_memory() -> Option<u64> {
    let mut bytes = 0u64;
    let mut len = size_of::<u64>();
    // SAFETY: The name is terminated and the read-only output buffer is `len`
    // bytes long. Nothing is written to the sysctl.
    let result = unsafe {
        libc::sysctlbyname(
            c"hw.memsize".as_ptr(),
            ptr::from_mut(&mut bytes).cast(),
            &mut len,
            ptr::null_mut(),
            0,
        )
    };
    (result == 0 && len == size_of::<u64>() && bytes > 0).then_some(bytes)
}
