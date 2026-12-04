//! Sample bookkeeping shared by the macOS worker and tests.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use super::processes::ProcessSample;
use super::{CoreCounts, Detail, MemoryBreakdown, MemoryReading, Pressure, Reading, Swap};

const HISTORY_LENGTH: usize = 30;
const INTERVAL: Duration = Duration::from_secs(2);
const HISTORY_WINDOW: Duration = Duration::from_secs(60);
// Allow one extra interval for a fresh CPU delta after the baseline resets.
const HEADLINE_LIFETIME: Duration = INTERVAL.saturating_mul(2);

#[derive(Clone, Copy)]
pub(super) struct CpuTicks {
    pub busy: u32,
    pub idle: u32,
}

#[derive(Clone, Copy)]
pub(super) struct MemoryPages {
    pub internal: u32,
    pub purgeable: u32,
    pub external: u32,
    pub wired: u32,
    pub compressed: u32,
    pub page_size: u64,
    pub total_bytes: u64,
}

#[derive(Default)]
pub(super) struct Sample {
    pub cpu: Option<Vec<CpuTicks>>,
    pub memory: Option<MemoryPages>,
    pub detail: Option<DetailSample>,
}

#[derive(Default)]
pub(super) struct DetailSample {
    pub core_counts: Option<CoreCounts>,
    pub pressure: Option<Pressure>,
    pub processes: Option<ProcessSample>,
    pub swap: Option<Swap>,
}

/// Changed bar percentages and updates only shown in an open System panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::bar) struct Changes {
    pub cpu: bool,
    pub memory: bool,
    pub detail: bool,
}

#[derive(Default)]
struct State {
    visible: bool,
    /// Separates visible runs even if a hide and show happen during one read.
    session: u64,
    next_sample: Duration,
    detail_open: bool,
    detail_session: u64,
    previous_cpu: Option<Vec<CpuTicks>>,
    previous_processes: Option<ProcessSample>,
    revision: u64,
    cpu_percent: Option<u8>,
    memory: Option<(Duration, MemoryReading)>,
    cpu_history: VecDeque<(Duration, u8)>,
    memory_history: VecDeque<(Duration, u8)>,
    detail: Option<Detail>,
    // Carry expiry notifications from a cache read forward to other bars.
    expired_on_read: Changes,
}

impl State {
    fn sample_delay(&self, now: Duration) -> Option<Duration> {
        self.visible.then(|| self.next_sample.saturating_sub(now))
    }

    fn percentages(&self) -> (Option<u8>, Option<u8>) {
        (
            self.cpu_percent,
            self.memory.map(|(_, reading)| reading.used_percent),
        )
    }

    fn expire(&mut self, now: Duration) {
        while self
            .cpu_history
            .front()
            .is_some_and(|(at, _)| now.saturating_sub(*at) >= HISTORY_WINDOW)
        {
            self.cpu_history.pop_front();
        }
        while self
            .memory_history
            .front()
            .is_some_and(|(at, _)| now.saturating_sub(*at) >= HISTORY_WINDOW)
        {
            self.memory_history.pop_front();
        }
        if self
            .cpu_history
            .back()
            .is_none_or(|(at, _)| now.saturating_sub(*at) >= HEADLINE_LIFETIME)
        {
            self.cpu_percent = None;
        }
        if self
            .memory
            .is_some_and(|(at, _)| now.saturating_sub(at) >= HEADLINE_LIFETIME)
        {
            self.memory = None;
        }
    }

    fn history(&self) -> impl Iterator<Item = u8> + '_ {
        self.cpu_history.iter().map(|(_, percent)| *percent)
    }

    fn record(&mut self, at: Duration, sample: Sample) -> Changes {
        let before = self.percentages();
        let memory_before = self.memory.map(|(_, reading)| reading);
        let history_before = self.detail_open.then(|| self.history().collect::<Vec<_>>());
        self.expire(at);
        let comparable_ticks = self.previous_cpu.as_deref().zip(sample.cpu.as_deref());
        let cpu_percent = comparable_ticks.and_then(|(before, after)| cpu_load(before, after));
        let detail = sample.detail.map(|extra| {
            let cores = sample.cpu.as_ref().map_or(0, Vec::len);
            let busiest_apps = extra
                .processes
                .as_ref()
                .zip(self.previous_processes.as_ref())
                .and_then(|(after, before)| after.busiest(before, cores));
            let largest_apps = extra.processes.as_ref().map(ProcessSample::largest);
            self.previous_processes = extra.processes;
            Detail {
                core_load: comparable_ticks
                    .filter(|(before, after)| before.len() == after.len())
                    .map(|(before, after)| {
                        before
                            .iter()
                            .zip(after)
                            .map(|(old, new)| old.load(*new))
                            .collect()
                    })
                    .unwrap_or_default(),
                core_counts: extra.core_counts,
                memory: sample.memory.map(MemoryPages::breakdown),
                pressure: extra.pressure,
                busiest_apps,
                largest_apps,
                swap: extra.swap,
            }
        });
        self.previous_cpu = sample.cpu;

        self.memory = sample
            .memory
            .and_then(MemoryPages::reading)
            .map(|reading| (at, reading));
        if let Some((_, reading)) = self.memory {
            if self.memory_history.len() == HISTORY_LENGTH {
                self.memory_history.pop_front();
            }
            self.memory_history.push_back((at, reading.used_percent));
        }
        if let Some(percent) = cpu_percent {
            self.cpu_percent = Some(percent);
            if self.cpu_history.len() == HISTORY_LENGTH {
                self.cpu_history.pop_front();
            }
            self.cpu_history.push_back((at, percent));
        }

        self.revision += 1;
        let after = self.percentages();
        let expired = std::mem::take(&mut self.expired_on_read);
        let detail_changed = history_before.is_some_and(|history| {
            expired.detail
                || self.detail != detail
                || memory_before != self.memory.map(|(_, reading)| reading)
                || self.history().ne(history)
        });
        self.detail = detail;
        Changes {
            cpu: expired.cpu || before.0 != after.0,
            memory: expired.memory || before.1 != after.1,
            detail: detail_changed,
        }
    }
}

impl MemoryPages {
    fn reading(self) -> Option<MemoryReading> {
        let used_pages = self.app_pages() + u64::from(self.wired) + u64::from(self.compressed);
        let used_bytes = used_pages * self.page_size;
        Some(MemoryReading {
            used_bytes,
            total_bytes: self.total_bytes,
            used_percent: rounded_percent(used_bytes, self.total_bytes)?,
        })
    }

    fn app_pages(self) -> u64 {
        u64::from(self.internal.saturating_sub(self.purgeable))
    }

    fn breakdown(self) -> MemoryBreakdown {
        MemoryBreakdown {
            apps_bytes: self.app_pages() * self.page_size,
            wired_bytes: u64::from(self.wired) * self.page_size,
            compressed_bytes: u64::from(self.compressed) * self.page_size,
            cached_bytes: (u64::from(self.external) + u64::from(self.purgeable)) * self.page_size,
        }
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
            let (core_busy, core_idle) = old.delta(*new);
            (busy + core_busy, idle + core_idle)
        });
    rounded_percent(busy, busy + idle)
}

impl CpuTicks {
    fn delta(self, next: Self) -> (u64, u64) {
        (
            u64::from(next.busy.wrapping_sub(self.busy)),
            u64::from(next.idle.wrapping_sub(self.idle)),
        )
    }

    fn load(self, next: Self) -> Option<u8> {
        let (busy, idle) = self.delta(next);
        rounded_percent(busy, busy + idle)
    }
}

pub(super) fn pressure_level(level: u32) -> Option<Pressure> {
    match level {
        1 => Some(Pressure::Normal),
        2 => Some(Pressure::Warning),
        4 => Some(Pressure::Critical),
        _ => None,
    }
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
    pub(super) fn current(&self, now: Duration) -> Reading {
        let mut state = self.state.lock().unwrap();
        let before = state.percentages();
        let history_len = state.cpu_history.len();
        state.expire(now);
        let after = state.percentages();
        state.expired_on_read.cpu |= before.0 != after.0;
        state.expired_on_read.memory |= before.1 != after.1;
        let history_expired = history_len != state.cpu_history.len();
        state.expired_on_read.detail |= state.detail_open && history_expired;
        if before != after || history_expired {
            state.revision += 1;
        }
        Reading {
            revision: state.revision,
            cpu_percent: state.cpu_percent,
            cpu_history: state.history().collect(),
            memory: state.memory.map(|(_, reading)| reading),
            memory_history: state
                .memory_history
                .iter()
                .map(|(_, percent)| *percent)
                .collect(),
            detail: state.detail.clone(),
        }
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
        }
        self.wake.notify_one();
    }

    pub(super) fn set_detail_open(&self, open: bool) {
        let mut state = self.state.lock().unwrap();
        if state.detail_open != open {
            state.detail_open = open;
            state.detail_session += 1;
            state.previous_processes = None;
            state.revision += 1;
            state.detail = None;
            state.expired_on_read.detail = false;
        }
    }

    fn sample(&self, now: Duration, read: impl FnOnce(bool) -> Sample) -> Option<Changes> {
        let (session, detail_session, detail_open) = {
            let mut state = self.state.lock().unwrap();
            if !state.sample_delay(now)?.is_zero() {
                return None;
            }
            state.next_sample = now + INTERVAL;
            (state.session, state.detail_session, state.detail_open)
        };
        // Keep the native read off the main thread and outside the state lock.
        let mut sample = read(detail_open);
        let mut state = self.state.lock().unwrap();
        if state.session != session {
            return None;
        }
        if state.detail_session != detail_session {
            sample.detail = None;
        }
        let changes = state.record(now, sample);
        (changes.cpu || changes.memory || changes.detail).then_some(changes)
    }

    #[cfg(target_os = "macos")]
    fn wait_until_due(&self) {
        let mut state = self.state.lock().unwrap();
        loop {
            state = match state.sample_delay(super::macos::now()) {
                None => self.wake.wait(state).unwrap(),
                Some(delay) if delay.is_zero() => return,
                Some(delay) => self.wake.wait_timeout(state, delay).unwrap().0,
            };
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn run(&self, mut read: impl FnMut(bool) -> Sample, publish: impl Fn(Changes)) {
        loop {
            self.wait_until_due();
            if let Some(changes) = self.sample(super::macos::now(), &mut read) {
                publish(changes);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn ticks(busy: u32, idle: u32) -> CpuTicks {
        CpuTicks { busy, idle }
    }

    fn cpu(counters: Vec<CpuTicks>) -> Sample {
        Sample {
            cpu: Some(counters),
            ..Sample::default()
        }
    }

    fn with_memory(busy: u32, idle: u32) -> Sample {
        Sample {
            cpu: Some(vec![ticks(busy, idle)]),
            memory: Some(MemoryPages {
                internal: 50,
                purgeable: 0,
                external: 0,
                wired: 0,
                compressed: 0,
                page_size: 1,
                total_bytes: 100,
            }),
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
        let mut read = |_| samples.next().unwrap();

        assert!(sampler.sample(at(0), &mut read).is_none());
        assert_eq!(sampler.current(at(0)).cpu_percent, None);

        // One core advanced 20 ticks and the other 80, with 20 busy ticks total.
        let changes = sampler.sample(at(2), &mut read).unwrap();
        let reading = sampler.current(at(2));
        assert_eq!(reading.cpu_percent, Some(20));
        assert_eq!(reading.cpu_history, [20]);
        assert_eq!(
            changes,
            Changes {
                cpu: true,
                ..Changes::default()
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
            external: 50,
            wired: 36,
            compressed: 33,
            page_size: 16_384,
            total_bytes: 320 * 16_384,
        };
        let read = |memory| Sample {
            memory: Some(memory),
            ..Sample::default()
        };

        let changes = sampler.sample(at(0), |_| read(memory)).unwrap();
        let reading = sampler.current(at(0));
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
                memory: true,
                ..Changes::default()
            }
        );

        assert!(
            sampler
                .sample(at(2), |_| read(MemoryPages {
                    wired: 37,
                    ..memory
                }))
                .is_none()
        );
        assert_eq!(
            sampler.current(at(2)).memory.unwrap().used_bytes,
            190 * 16_384
        );

        assert!(
            sampler
                .sample(at(4), |_| {
                    read(MemoryPages {
                        wired: 42,
                        ..memory
                    })
                })
                .is_some()
        );
        assert_eq!(sampler.current(at(4)).memory.unwrap().used_percent, 61);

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
    fn breaks_used_memory_down_and_shows_cached_files_separately() {
        let pages = MemoryPages {
            internal: 140,
            external: 55,
            purgeable: 20,
            wired: 36,
            compressed: 33,
            page_size: 4096,
            total_bytes: 320 * 4096,
        };
        let memory = pages.breakdown();
        assert_eq!(memory.apps_bytes, 120 * 4096);
        assert_eq!(memory.wired_bytes, 36 * 4096);
        assert_eq!(memory.compressed_bytes, 33 * 4096);
        assert_eq!(memory.cached_bytes, 75 * 4096);
        assert_eq!(
            pages.reading().unwrap().used_bytes,
            memory.apps_bytes + memory.wired_bytes + memory.compressed_bytes,
        );
    }

    #[test]
    fn maps_only_known_kernel_pressure_levels() {
        assert_eq!(pressure_level(1), Some(Pressure::Normal));
        assert_eq!(pressure_level(2), Some(Pressure::Warning));
        assert_eq!(pressure_level(4), Some(Pressure::Critical));
        assert_eq!(pressure_level(0), None);
        assert_eq!(pressure_level(3), None);
    }

    #[test]
    fn samples_per_core_and_updates_panel_history_when_headlines_stay_the_same() {
        let sampler = Sampler::default();
        sampler.set_visible(true);
        assert!(
            sampler
                .sample(at(0), |open| {
                    assert!(!open);
                    cpu(vec![ticks(10, 10), ticks(10, 10)])
                })
                .is_none()
        );

        sampler.set_detail_open(true);
        let read = |step: u32| {
            sampler
                .sample(at(2 * u64::from(step)), |open| {
                    assert!(open);
                    Sample {
                        detail: Some(DetailSample::default()),
                        ..cpu(vec![
                            ticks(10 + step * 90, 10 + step * 10),
                            ticks(10 + step * 10, 10 + step * 90),
                        ])
                    }
                })
                .unwrap()
        };
        read(1);
        let reading = sampler.current(at(2));
        assert_eq!(reading.cpu_percent, Some(50));
        assert_eq!(reading.detail.unwrap().core_load, [Some(90), Some(10)]);

        let changes = read(2);
        assert_eq!(sampler.current(at(4)).cpu_history, [50, 50]);
        assert_eq!(
            changes,
            Changes {
                detail: true,
                ..Changes::default()
            }
        );
    }

    #[test]
    fn closing_detail_ignores_in_flight_work_and_clears_the_detail_cache() {
        let sampler = Sampler::default();
        sampler.set_visible(true);
        let detail = |open: bool| {
            assert!(open);
            Sample {
                detail: Some(DetailSample::default()),
                ..Sample::default()
            }
        };
        sampler.set_detail_open(true);
        assert!(sampler.sample(at(0), detail).is_some());
        assert!(sampler.current(at(0)).detail.is_some());

        let changes = sampler.sample(at(2), |open| {
            sampler.set_detail_open(false);
            sampler.set_detail_open(true);
            detail(open)
        });
        assert!(changes.is_none());
        assert!(sampler.current(at(2)).detail.is_none());

        sampler.set_detail_open(false);
        assert!(
            sampler
                .sample(at(4), |open| {
                    assert!(!open);
                    Sample::default()
                })
                .is_none()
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
        assert!(sampler.sample(at(0), |_| read(0)).is_none());
        for percent in 1..=30 {
            assert!(
                sampler
                    .sample(INTERVAL * percent, |_| read(percent))
                    .is_some()
            );
        }

        assert!(sampler.sample(at(62), |_| read(30)).is_none());
        let reading = sampler.current(at(62));
        assert_eq!(reading.cpu_percent, Some(30));
        assert_eq!(reading.cpu_history.len(), 30);
        assert_eq!(reading.cpu_history.front(), Some(&2));
        assert_eq!(reading.cpu_history.back(), Some(&30));
        assert_eq!(reading.revision, 32);
    }

    #[test]
    fn a_read_in_flight_cannot_publish_into_a_new_visible_session() {
        let sampler = Sampler::default();
        assert!(
            sampler
                .sample(at(0), |_| panic!("sampler is hidden"))
                .is_none()
        );
        sampler.set_visible(true);
        assert!(
            sampler
                .sample(at(0), |_| cpu(vec![ticks(10, 10)]))
                .is_none()
        );
        assert!(
            sampler
                .sample(at(2), |_| cpu(vec![ticks(30, 70)]))
                .is_some()
        );
        let before = sampler.current(at(2));

        assert!(
            sampler
                .sample(at(4), |_| {
                    sampler.set_visible(false);
                    sampler.set_visible(true);
                    with_memory(40, 90)
                })
                .is_none()
        );
        let reading = sampler.current(at(4));
        assert_eq!(reading.revision, before.revision);
        assert_eq!(reading.cpu_history, [25]);
        assert!(reading.memory.is_none());
        assert!(
            sampler
                .sample(at(5), |_| panic!(
                    "the discarded read still counts toward the interval"
                ))
                .is_none()
        );
    }

    #[test]
    fn a_short_hide_keeps_fresh_readings_and_the_next_tick() {
        let sampler = Sampler::default();
        sampler.set_visible(true);
        assert!(sampler.sample(at(0), |_| with_memory(10, 10)).is_some());
        assert!(sampler.sample(at(2), |_| with_memory(30, 70)).is_some());

        sampler.set_visible(false);
        assert!(
            sampler
                .sample(at(3), |_| panic!("sampler is hidden"))
                .is_none()
        );
        sampler.set_visible(true);
        assert!(
            sampler
                .sample(at(3), |_| panic!("next tick is still due at four seconds"))
                .is_none()
        );
        let returned = sampler.current(at(3));
        assert_eq!(returned.cpu_history, [25]);
        assert_eq!(returned.cpu_percent, Some(25));
        assert_eq!(returned.memory.unwrap().used_percent, 50);

        // The first tick after showing only establishes a baseline. The next
        // delta counts the ticks since that baseline.
        assert!(sampler.sample(at(4), |_| with_memory(80, 120)).is_none());
        assert_eq!(sampler.current(at(4)).cpu_history, [25]);
        assert_eq!(sampler.current(at(4)).cpu_percent, Some(25));
        assert!(sampler.sample(at(6), |_| with_memory(100, 140)).is_some());
        assert_eq!(sampler.current(at(6)).cpu_history, [25, 50]);
    }

    #[test]
    fn a_missed_cpu_read_preserves_each_history_sample_for_one_minute() {
        let sampler = Sampler::default();
        sampler.set_visible(true);
        sampler.sample(at(0), |_| cpu(vec![ticks(10, 10)]));
        sampler.sample(at(2), |_| cpu(vec![ticks(30, 70)]));
        sampler.sample(at(4), |_| Sample::default());
        sampler.sample(at(6), |_| cpu(vec![ticks(50, 100)]));
        assert_eq!(sampler.current(at(6)).cpu_history, [25]);
        sampler.sample(at(8), |_| cpu(vec![ticks(80, 130)]));
        assert_eq!(sampler.current(at(8)).cpu_history, [25, 50]);

        sampler.set_visible(false);
        assert_eq!(sampler.current(at(61)).cpu_history, [25, 50]);
        assert_eq!(sampler.current(at(62)).cpu_history, [50]);
        assert!(sampler.current(at(68)).cpu_history.is_empty());
    }

    #[test]
    fn a_long_hide_expires_headlines_and_the_same_values_can_be_reported_again() {
        let sampler = Sampler::default();
        sampler.set_visible(true);
        sampler.sample(at(0), |_| with_memory(10, 10));
        sampler.sample(at(2), |_| with_memory(30, 70));
        let before = sampler.current(at(2));

        sampler.set_visible(false);
        assert!(
            sampler
                .sample(at(8), |_| panic!("sampler is hidden after its deadline"))
                .is_none()
        );
        sampler.set_visible(true);
        let expired = sampler.current(at(8));
        assert!(expired.revision > before.revision);
        assert!(expired.cpu_percent.is_none());
        assert!(expired.memory.is_none());
        assert_eq!(expired.cpu_history, [25]);

        let changes = sampler.sample(at(8), |_| with_memory(35, 100)).unwrap();
        assert!(changes.cpu);
        assert!(changes.memory);
        let baseline = sampler.current(at(8));
        assert!(baseline.revision > expired.revision);
        assert_eq!(baseline.memory, before.memory);
        assert!(baseline.cpu_percent.is_none());
        let changes = sampler.sample(at(10), |_| with_memory(45, 130)).unwrap();
        assert!(changes.cpu);
        assert_eq!(sampler.current(at(10)).cpu_percent, before.cpu_percent);
    }

    #[test]
    fn keeps_a_minute_of_memory_history_and_carries_swap_into_the_panel() {
        let sampler = Sampler::default();
        sampler.set_visible(true);
        sampler.set_detail_open(true);
        let memory = |internal| MemoryPages {
            internal,
            purgeable: 0,
            external: 0,
            wired: 0,
            compressed: 0,
            page_size: 1,
            total_bytes: 100,
        };
        let swap = Swap {
            used_bytes: 1 << 30,
            total_bytes: 2 << 30,
        };
        let read = |internal| {
            move |_| Sample {
                memory: Some(memory(internal)),
                detail: Some(DetailSample {
                    swap: Some(swap),
                    ..DetailSample::default()
                }),
                ..Sample::default()
            }
        };
        sampler.sample(at(0), read(40));
        sampler.sample(at(2), read(55));
        let reading = sampler.current(at(2));
        assert_eq!(reading.memory_history, [40, 55]);
        assert_eq!(reading.detail.unwrap().swap, Some(swap));
        assert_eq!(sampler.current(at(61)).memory_history, [55]);
        assert!(sampler.current(at(63)).memory_history.is_empty());
    }
}
