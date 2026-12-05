//! A monotonic schedule for the shared provider worker, independent of wall-clock reset times.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use super::ProviderId;

const PANEL_COOLDOWN: Duration = Duration::from_secs(60);

#[derive(Clone, Copy)]
pub(super) enum Trigger {
    Interval,
    Panel,
    Refresh,
}

#[derive(Default)]
struct Entry {
    checked: Option<Instant>,
    running: Option<u64>,
    refresh_queued: bool,
}

pub(super) type Job = (ProviderId, u64);

#[derive(Default)]
pub(super) struct Schedule {
    entries: BTreeMap<ProviderId, Entry>,
    serial: u64,
}

impl Schedule {
    pub fn configure(&mut self, providers: &[ProviderId]) {
        self.entries.retain(|id, _| providers.contains(id));
        for &id in providers {
            self.entries.entry(id).or_default();
        }
    }

    pub fn start(
        &mut self,
        trigger: Trigger,
        visible: bool,
        interval: Duration,
        now: Instant,
    ) -> Vec<Job> {
        let mut jobs = Vec::new();
        let periodic = visible.then_some(interval);
        let cooldown = match trigger {
            Trigger::Interval => periodic,
            Trigger::Panel => Some(PANEL_COOLDOWN.min(interval)),
            Trigger::Refresh => Some(Duration::ZERO),
        };
        for (&id, entry) in &mut self.entries {
            if entry.running.is_some() {
                entry.refresh_queued |= matches!(trigger, Trigger::Refresh);
                continue;
            }
            if entry.refresh_queued
                || cooldown.is_some_and(|cooldown| {
                    entry
                        .checked
                        .is_none_or(|checked| now.duration_since(checked) >= cooldown)
                })
            {
                self.serial += 1;
                entry.running = Some(self.serial);
                entry.refresh_queued = false;
                jobs.push((id, self.serial));
            }
        }
        jobs
    }

    /// Only the same job may update the reading, even if a provider was removed and re-added.
    pub fn finish(&mut self, (id, serial): Job, now: Instant) -> bool {
        let Some(entry) = self.entries.get_mut(&id) else {
            return false;
        };
        if entry.running != Some(serial) {
            return false;
        }
        entry.running = None;
        entry.checked = Some(now);
        true
    }

    pub fn running(&self) -> bool {
        self.entries.values().any(|entry| entry.running.is_some())
    }

    pub fn next(&self, interval: Duration, now: Instant) -> Option<Instant> {
        self.entries
            .values()
            .filter(|entry| entry.running.is_none())
            .map(|entry| entry.checked.map_or(now, |at| at + interval))
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ProviderId::{Claude, Codex};
    use Trigger::{Interval, Panel, Refresh};

    const FIVE_MINUTES: Duration = Duration::from_secs(300);

    #[test]
    fn checks_only_configured_providers_while_visible_and_respects_the_interval() {
        let mut schedule = Schedule::default();
        let now = Instant::now();
        let start = |schedule: &mut Schedule, visible, secs| {
            schedule.start(
                Interval,
                visible,
                FIVE_MINUTES,
                now + Duration::from_secs(secs),
            )
        };
        assert!(start(&mut schedule, true, 0).is_empty());
        schedule.configure(&[Claude, Claude]);
        assert!(start(&mut schedule, false, 0).is_empty());
        let jobs = start(&mut schedule, true, 0);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].0, Claude);
        assert!(start(&mut schedule, true, 1).is_empty());
        assert_eq!(schedule.next(FIVE_MINUTES, now), None);
        assert!(schedule.finish(jobs[0], now));
        assert_eq!(schedule.next(FIVE_MINUTES, now), Some(now + FIVE_MINUTES));
        assert!(start(&mut schedule, true, 299).is_empty());
        assert!(start(&mut schedule, false, 300).is_empty());
        assert_eq!(start(&mut schedule, true, 300).len(), 1);
    }

    #[test]
    fn panel_open_has_a_per_provider_cooldown_and_refresh_ignores_it() {
        let now = Instant::now();
        let later = |secs| now + Duration::from_secs(secs);
        let mut schedule = Schedule::default();
        schedule.configure(&[Claude]);
        let jobs = schedule.start(Panel, true, FIVE_MINUTES, now);
        assert!(schedule.finish(jobs[0], now));
        schedule.configure(&[Claude, Codex]);
        let jobs = schedule.start(Panel, true, FIVE_MINUTES, later(59));
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].0, Codex);
        assert!(schedule.finish(jobs[0], later(59)));
        let jobs = schedule.start(Panel, true, FIVE_MINUTES, later(60));
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].0, Claude);
        assert!(schedule.finish(jobs[0], later(60)));
        assert_eq!(
            schedule.start(Refresh, true, FIVE_MINUTES, later(61)).len(),
            2
        );
    }

    #[test]
    fn queues_refresh_during_a_check_without_restoring_a_removed_accounts_result() {
        let now = Instant::now();
        let mut schedule = Schedule::default();
        schedule.configure(&[Claude, Codex]);
        let jobs = schedule.start(Interval, true, FIVE_MINUTES, now);
        assert!(schedule.start(Refresh, true, FIVE_MINUTES, now).is_empty());
        schedule.configure(&[Claude]);
        schedule.configure(&[Claude, Codex]);
        assert!(schedule.finish(jobs[0], now));
        assert!(!schedule.finish(jobs[1], now));
        let next = schedule.start(Interval, false, FIVE_MINUTES, now);
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].0, Claude);
        assert_ne!(next[0], jobs[0]);
    }
}
