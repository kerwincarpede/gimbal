//! Sample bookkeeping shared by the macOS worker and tests.

use std::sync::{Condvar, Mutex};
#[cfg(target_os = "macos")]
use std::time::{Duration, Instant};

use super::{MemoryReading, Reading};

const HISTORY_LENGTH: usize = 30;
#[cfg(target_os = "macos")]
const INTERVAL: Duration = Duration::from_secs(2);

#[derive(Clone, Copy)]
pub(super) struct CpuTicks {
    pub busy: u32,
    pub idle: u32,
}

#[derive(Clone, Copy)]
pub(super) struct MemoryPages {
    pub internal: u32,
    pub purgeable: u32,
    pub wired: u32,
    pub compressed: u32,
    pub page_size: u64,
    pub total_bytes: u64,
}

#[derive(Default)]
pub(super) struct Sample {
    pub cpu: Option<Vec<CpuTicks>>,
    pub memory: Option<MemoryPages>,
}

/// The whole percentages that actually appear on the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::bar) struct Changes {
    pub cpu: bool,
    pub memory: bool,
}

#[derive(Default)]
struct State {
    visible: bool,
    /// Separates visible runs even if a hide and show happen during one read.
    session: u64,
    previous_cpu: Option<Vec<CpuTicks>>,
    reading: Reading,
}

impl State {
    fn record(&mut self, sample: Sample) -> Changes {
        let cpu_percent = self
            .previous_cpu
            .as_deref()
            .zip(sample.cpu.as_deref())
            .and_then(|(before, after)| cpu_load(before, after));
        self.previous_cpu = sample.cpu;

        let memory = sample.memory.and_then(MemoryPages::reading);
        let changes = Changes {
            cpu: self.reading.cpu_percent != cpu_percent,
            memory: self.reading.memory.map(|reading| reading.used_percent)
                != memory.map(|reading| reading.used_percent),
        };
        self.reading.revision += 1;
        self.reading.cpu_percent = cpu_percent;
        self.reading.memory = memory;
        if let Some(percent) = cpu_percent {
            if self.reading.cpu_history.len() == HISTORY_LENGTH {
                self.reading.cpu_history.pop_front();
            }
            self.reading.cpu_history.push_back(percent);
        } else {
            // Start a new contiguous history after a missed interval.
            self.reading.cpu_history.clear();
        }
        changes
    }
}

impl MemoryPages {
    fn reading(self) -> Option<MemoryReading> {
        let apps = self.internal.saturating_sub(self.purgeable);
        let used_pages = u64::from(apps) + u64::from(self.wired) + u64::from(self.compressed);
        let used_bytes = used_pages * self.page_size;
        Some(MemoryReading {
            used_bytes,
            total_bytes: self.total_bytes,
            used_percent: rounded_percent(used_bytes, self.total_bytes)?,
        })
    }
}

fn cpu_load(before: &[CpuTicks], after: &[CpuTicks]) -> Option<u8> {
    if before.len() != after.len() {
        return None;
    }
    let (busy, idle) = before
        .iter()
        .zip(after)
        .fold((0, 0), |(busy, idle), (old, new)| {
            (
                busy + u64::from(new.busy.wrapping_sub(old.busy)),
                idle + u64::from(new.idle.wrapping_sub(old.idle)),
            )
        });
    rounded_percent(busy, busy + idle)
}

fn rounded_percent(used: u64, total: u64) -> Option<u8> {
    let used = u128::from(used.min(total));
    let total = u128::from(total);
    (total > 0).then(|| ((100 * used + total / 2) / total) as u8)
}

#[derive(Default)]
pub(super) struct Sampler {
    state: Mutex<State>,
    wake: Condvar,
}

impl Sampler {
    pub(super) fn current(&self) -> Reading {
        self.state.lock().unwrap().reading.clone()
    }

    pub(super) fn set_visible(&self, visible: bool) {
        let mut state = self.state.lock().unwrap();
        if state.visible == visible {
            return;
        }
        state.visible = visible;
        if !visible {
            state.session += 1;
            state.previous_cpu = None;
            state.reading = Reading {
                revision: state.reading.revision + 1,
                ..Reading::default()
            };
        }
        self.wake.notify_one();
    }

    fn sample(&self, read: impl FnOnce() -> Sample) -> Option<(Reading, Changes)> {
        let session = {
            let state = self.state.lock().unwrap();
            state.visible.then_some(state.session)?
        };
        // Keep the native read off the main thread and outside the state lock.
        let sample = read();
        let mut state = self.state.lock().unwrap();
        if state.session != session {
            return None;
        }
        let changes = state.record(sample);
        (changes.cpu || changes.memory).then(|| (state.reading.clone(), changes))
    }

    #[cfg(target_os = "macos")]
    pub(super) fn run(&self, mut read: impl FnMut() -> Sample, publish: impl Fn(Reading, Changes)) {
        let mut next = Instant::now();
        loop {
            let state = self
                .wake
                .wait_while(self.state.lock().unwrap(), |state| !state.visible)
                .unwrap();
            let remaining = next.saturating_duration_since(Instant::now());
            let (state, _) = self
                .wake
                .wait_timeout_while(state, remaining, |state| state.visible)
                .unwrap();
            if !state.visible {
                continue;
            }
            drop(state);

            next = Instant::now() + INTERVAL;
            if let Some((reading, changes)) = self.sample(&mut read) {
                publish(reading, changes);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticks(busy: u32, idle: u32) -> CpuTicks {
        CpuTicks { busy, idle }
    }

    fn cpu(counters: Vec<CpuTicks>) -> Sample {
        Sample {
            cpu: Some(counters),
            ..Sample::default()
        }
    }

    #[test]
    fn cpu_uses_deltas_across_cores_and_handles_counter_wrap() {
        let sampler = Sampler::default();
        sampler.set_visible(true);
        let mut samples = [
            cpu(vec![ticks(u32::MAX - 4, 500), ticks(200, 900)]),
            cpu(vec![ticks(5, 510), ticks(210, 970)]),
        ]
        .into_iter();
        let mut read = || samples.next().unwrap();

        assert!(sampler.sample(&mut read).is_none());
        assert_eq!(sampler.current().cpu_percent, None);

        // One core advanced 20 ticks and the other 80, with 20 busy ticks total.
        let (reading, changes) = sampler.sample(&mut read).unwrap();
        assert_eq!(reading.cpu_percent, Some(20));
        assert_eq!(reading.cpu_history, [20]);
        assert_eq!(
            changes,
            Changes {
                cpu: true,
                memory: false,
            }
        );
    }

    #[test]
    fn cpu_skips_a_delta_without_comparable_ticks() {
        assert_eq!(cpu_load(&[ticks(1, 2)], &[ticks(1, 2)]), None);
        assert_eq!(cpu_load(&[], &[ticks(1, 2)]), None);
    }

    #[test]
    fn memory_excludes_purgeable_pages_and_only_publishes_visible_precision() {
        let sampler = Sampler::default();
        sampler.set_visible(true);
        let memory = MemoryPages {
            internal: 140,
            purgeable: 20,
            wired: 36,
            compressed: 33,
            page_size: 16_384,
            total_bytes: 320 * 16_384,
        };
        let read = |memory| Sample {
            memory: Some(memory),
            ..Sample::default()
        };

        let (reading, changes) = sampler.sample(|| read(memory)).unwrap();
        assert_eq!(
            reading.memory,
            Some(MemoryReading {
                used_bytes: 189 * 16_384,
                total_bytes: 320 * 16_384,
                used_percent: 59,
            })
        );
        assert_eq!(
            changes,
            Changes {
                cpu: false,
                memory: true,
            }
        );

        assert!(
            sampler
                .sample(|| read(MemoryPages {
                    wired: 37,
                    ..memory
                }))
                .is_none()
        );
        assert_eq!(sampler.current().memory.unwrap().used_bytes, 190 * 16_384);

        let (reading, _) = sampler
            .sample(|| {
                read(MemoryPages {
                    wired: 42,
                    ..memory
                })
            })
            .unwrap();
        assert_eq!(reading.memory.unwrap().used_percent, 61);

        assert_eq!(
            MemoryPages {
                internal: 10,
                ..memory
            }
            .reading()
            .unwrap()
            .used_bytes,
            69 * 16_384
        );
    }

    #[test]
    fn keeps_thirty_cpu_samples_even_when_the_headline_does_not_change() {
        let sampler = Sampler::default();
        sampler.set_visible(true);
        let mut busy = 0;
        let mut idle = 0;
        let mut read = |percent| {
            busy += percent;
            idle += 100 - percent;
            cpu(vec![ticks(busy, idle)])
        };
        assert!(sampler.sample(|| read(0)).is_none());
        for percent in 1..=30 {
            assert!(sampler.sample(|| read(percent)).is_some());
        }

        assert!(sampler.sample(|| read(30)).is_none());
        let reading = sampler.current();
        assert_eq!(reading.cpu_percent, Some(30));
        assert_eq!(reading.cpu_history.len(), 30);
        assert_eq!(reading.cpu_history.front(), Some(&2));
        assert_eq!(reading.cpu_history.back(), Some(&30));
        assert_eq!(reading.revision, 32);
    }

    #[test]
    fn hidden_bars_do_no_reads_and_a_reopened_bar_starts_a_new_interval() {
        let sampler = Sampler::default();
        assert!(sampler.sample(|| panic!("sampler is hidden")).is_none());

        sampler.set_visible(true);
        assert!(sampler.sample(|| cpu(vec![ticks(10, 10)])).is_none());
        assert!(sampler.sample(|| cpu(vec![ticks(30, 70)])).is_some());
        assert_eq!(sampler.current().cpu_history, [25]);

        // A read already in progress cannot write into the next visible run.
        assert!(
            sampler
                .sample(|| {
                    sampler.set_visible(false);
                    sampler.set_visible(true);
                    cpu(vec![ticks(40, 90)])
                })
                .is_none()
        );
        let reading = sampler.current();
        assert!(reading.cpu_history.is_empty());
        assert!(reading.cpu_percent.is_none());
        assert!(sampler.sample(|| cpu(vec![ticks(60, 200)])).is_none());
        let (updated, _) = sampler.sample(|| cpu(vec![ticks(75, 215)])).unwrap();
        assert_eq!(updated.cpu_history, [50]);
        assert!(updated.revision > reading.revision);
    }
}
