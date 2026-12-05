//! The last 12 hours of battery charge for the Battery panel, kept in memory.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::collections::VecDeque;

use serde::Serialize;

/// How often the history keeps a sample, in seconds.
pub(super) const INTERVAL: i64 = 30 * 60;
/// How far back the history reaches, in seconds.
pub(super) const SPAN: i64 = 12 * 60 * 60;

/// One kept charge reading. Mirrored by `DeviceBatterySample`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BatterySample {
    /// Unix seconds.
    pub at: i64,
    pub percent: u8,
    pub charging: bool,
}

/// Charge samples at most every 30 minutes over the last 12 hours.
#[derive(Debug, Default)]
pub(super) struct BatteryHistory {
    samples: VecDeque<BatterySample>,
}

impl BatteryHistory {
    /// Keeps a reading if 30 minutes have passed since the last kept one,
    /// and drops samples older than 12 hours.
    pub(super) fn record(&mut self, sample: BatterySample) {
        if self
            .samples
            .back()
            .is_none_or(|last| sample.at - last.at >= INTERVAL || sample.at < last.at)
        {
            if self.samples.back().is_some_and(|last| sample.at < last.at) {
                // The clock went back: start again rather than draw out of order.
                self.samples.clear();
            }
            self.samples.push_back(sample);
        }
        while self
            .samples
            .front()
            .is_some_and(|first| sample.at - first.at > SPAN)
        {
            self.samples.pop_front();
        }
    }

    /// The kept samples, oldest first, ending with the live reading, which
    /// is shown but not kept.
    pub(super) fn with_current(&self, current: Option<BatterySample>) -> Vec<BatterySample> {
        let mut samples: Vec<_> = self.samples.iter().copied().collect();
        if let Some(current) = current {
            if samples.last().is_some_and(|last| last.at >= current.at) {
                samples.pop();
            }
            samples.retain(|sample| current.at - sample.at <= SPAN);
            samples.push(current);
        }
        samples
    }

    /// The kept samples, oldest first.
    #[cfg(test)]
    fn samples(&self) -> Vec<BatterySample> {
        self.with_current(None)
    }
}

#[cfg(test)]
mod tests {
    use super::{BatteryHistory, BatterySample, INTERVAL, SPAN};

    fn at(at: i64, percent: u8) -> BatterySample {
        BatterySample {
            at,
            percent,
            charging: false,
        }
    }

    #[test]
    fn keeps_one_sample_each_half_hour() {
        let mut history = BatteryHistory::default();
        history.record(at(0, 90));
        history.record(at(INTERVAL - 1, 89));
        history.record(at(INTERVAL, 88));
        assert_eq!(history.samples(), [at(0, 90), at(INTERVAL, 88)]);
    }

    #[test]
    fn forgets_samples_older_than_twelve_hours() {
        let mut history = BatteryHistory::default();
        for step in 0..=30 {
            history.record(at(step * INTERVAL, 100 - step as u8));
        }
        let samples = history.samples();
        assert_eq!(samples.len() as i64, SPAN / INTERVAL + 1);
        assert_eq!(samples[0].at, 30 * INTERVAL - SPAN);
        assert_eq!(samples.last().unwrap().percent, 70);
    }

    #[test]
    fn ends_with_the_live_charge_without_keeping_it() {
        let mut history = BatteryHistory::default();
        history.record(at(0, 15));
        let live = BatterySample {
            at: 10 * 60,
            percent: 40,
            charging: true,
        };
        let shown = history.with_current(Some(live));
        assert_eq!(shown, [at(0, 15), live]);
        assert_eq!(history.samples(), [at(0, 15)]);
        // A live reading at the same moment replaces the kept one.
        assert_eq!(history.with_current(Some(at(0, 16))), [at(0, 16)]);
    }

    #[test]
    fn starts_again_when_the_clock_goes_back() {
        let mut history = BatteryHistory::default();
        history.record(at(10 * INTERVAL, 50));
        history.record(at(INTERVAL, 40));
        assert_eq!(history.samples(), [at(INTERVAL, 40)]);
    }
}
