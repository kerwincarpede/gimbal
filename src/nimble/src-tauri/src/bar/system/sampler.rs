//! Sample bookkeeping shared by the macOS worker and tests.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use super::{MemoryReading, Reading};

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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::bar) struct Changes {
    pub cpu: bool,
    pub memory: bool,
}

#[derive(Default)]
struct State {
    visible: bool,
    /// Separates visible runs even if a hide and show happen during one read.
    session: u64,
    next_sample: Duration,
    previous_cpu: Option<Vec<CpuTicks>>,
    revision: u64,
    cpu_percent: Option<u8>,
    memory: Option<(Duration, MemoryReading)>,
    cpu_history: VecDeque<(Duration, u8)>,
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

    fn record(&mut self, at: Duration, sample: Sample) -> Changes {
        let before = self.percentages();
        self.expire(at);
        let cpu_percent = self
            .previous_cpu
            .as_deref()
            .zip(sample.cpu.as_deref())
            .and_then(|(before, after)| cpu_load(before, after));
        self.previous_cpu = sample.cpu;

        self.memory = sample
            .memory
            .and_then(MemoryPages::reading)
            .map(|reading| (at, reading));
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
        Changes {
            cpu: expired.cpu || before.0 != after.0,
            memory: expired.memory || before.1 != after.1,
        }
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
    pub(super) fn current(&self, now: Duration) -> Reading {
        let mut state = self.state.lock().unwrap();
        let before = state.percentages();
        let history_len = state.cpu_history.len();
        state.expire(now);
        let after = state.percentages();
        state.expired_on_read.cpu |= before.0 != after.0;
        state.expired_on_read.memory |= before.1 != after.1;
        if before != after || history_len != state.cpu_history.len() {
            state.revision += 1;
        }
        Reading {
            revision: state.revision,
            cpu_percent: state.cpu_percent,
            cpu_history: state
                .cpu_history
                .iter()
                .map(|(_, percent)| *percent)
                .collect(),
            memory: state.memory.map(|(_, reading)| reading),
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

    fn sample(&self, now: Duration, read: impl FnOnce() -> Sample) -> Option<Changes> {
        let session = {
            let mut state = self.state.lock().unwrap();
            if !state.sample_delay(now)?.is_zero() {
                return None;
            }
            state.next_sample = now + INTERVAL;
            state.session
        };
        // Keep the native read off the main thread and outside the state lock.
        let sample = read();
        let mut state = self.state.lock().unwrap();
        if state.session != session {
            return None;
        }
        let changes = state.record(now, sample);
        (changes.cpu || changes.memory).then_some(changes)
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
    pub(super) fn run(&self, mut read: impl FnMut() -> Sample, publish: impl Fn(Changes)) {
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
                wired: 0,
                compressed: 0,
                page_size: 1,
                total_bytes: 100,
            }),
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

        let changes = sampler.sample(at(0), || read(memory)).unwrap();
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
                cpu: false,
                memory: true,
            }
        );

        assert!(
            sampler
                .sample(at(2), || read(MemoryPages {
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
                .sample(at(4), || {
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
        assert!(sampler.sample(at(0), || read(0)).is_none());
        for percent in 1..=30 {
            assert!(
                sampler
                    .sample(INTERVAL * percent, || read(percent))
                    .is_some()
            );
        }

        assert!(sampler.sample(at(62), || read(30)).is_none());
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
        sampler.set_visible(true);
        assert!(sampler.sample(at(0), || cpu(vec![ticks(10, 10)])).is_none());
        assert!(sampler.sample(at(2), || cpu(vec![ticks(30, 70)])).is_some());
        let before = sampler.current(at(2));

        assert!(
            sampler
                .sample(at(4), || {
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
                .sample(at(5), || panic!(
                    "the discarded read still counts toward the interval"
                ))
                .is_none()
        );
    }

    #[test]
    fn a_short_hide_keeps_fresh_readings_and_the_next_tick() {
        let sampler = Sampler::default();
        sampler.set_visible(true);
        assert!(sampler.sample(at(0), || with_memory(10, 10)).is_some());
        assert!(sampler.sample(at(2), || with_memory(30, 70)).is_some());

        sampler.set_visible(false);
        assert!(
            sampler
                .sample(at(3), || panic!("sampler is hidden"))
                .is_none()
        );
        sampler.set_visible(true);
        assert!(
            sampler
                .sample(at(3), || panic!("next tick is still due at four seconds"))
                .is_none()
        );
        let returned = sampler.current(at(3));
        assert_eq!(returned.cpu_history, [25]);
        assert_eq!(returned.cpu_percent, Some(25));
        assert_eq!(returned.memory.unwrap().used_percent, 50);

        // The first tick after showing only establishes a baseline. The next
        // delta counts the ticks since that baseline.
        assert!(sampler.sample(at(4), || with_memory(80, 120)).is_none());
        assert_eq!(sampler.current(at(4)).cpu_history, [25]);
        assert_eq!(sampler.current(at(4)).cpu_percent, Some(25));
        assert!(sampler.sample(at(6), || with_memory(100, 140)).is_some());
        assert_eq!(sampler.current(at(6)).cpu_history, [25, 50]);
    }

    #[test]
    fn a_missed_cpu_read_preserves_each_history_sample_for_one_minute() {
        let sampler = Sampler::default();
        sampler.set_visible(true);
        sampler.sample(at(0), || cpu(vec![ticks(10, 10)]));
        sampler.sample(at(2), || cpu(vec![ticks(30, 70)]));
        sampler.sample(at(4), Sample::default);
        sampler.sample(at(6), || cpu(vec![ticks(50, 100)]));
        assert_eq!(sampler.current(at(6)).cpu_history, [25]);
        sampler.sample(at(8), || cpu(vec![ticks(80, 130)]));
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
        sampler.sample(at(0), || with_memory(10, 10));
        sampler.sample(at(2), || with_memory(30, 70));
        let before = sampler.current(at(2));

        sampler.set_visible(false);
        assert!(
            sampler
                .sample(at(8), || panic!("sampler is hidden after its deadline"))
                .is_none()
        );
        sampler.set_visible(true);
        let expired = sampler.current(at(8));
        assert!(expired.revision > before.revision);
        assert!(expired.cpu_percent.is_none());
        assert!(expired.memory.is_none());
        assert_eq!(expired.cpu_history, [25]);

        let changes = sampler.sample(at(8), || with_memory(35, 100)).unwrap();
        assert!(changes.cpu);
        assert!(changes.memory);
        let baseline = sampler.current(at(8));
        assert!(baseline.revision > expired.revision);
        assert_eq!(baseline.memory, before.memory);
        assert!(baseline.cpu_percent.is_none());
        let changes = sampler.sample(at(10), || with_memory(45, 130)).unwrap();
        assert!(changes.cpu);
        assert_eq!(sampler.current(at(10)).cpu_percent, before.cpu_percent);
    }
}
