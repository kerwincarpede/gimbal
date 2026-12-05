//! A monotonic schedule for the shared provider worker, independent of wall-clock reset times.
//!
//! Providers are checked sparingly. Claude's usage endpoint rate limits
//! clients that ask often, and keeps answering 429 for minutes once it does,
//! so Claude has a longer floor between checks, a short wait between manual
//! refreshes, and every provider backs off after a 429.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use super::ProviderId;

const MINUTE: Duration = Duration::from_secs(60);

/// The shortest time between scheduled checks of a provider, whatever the
/// interval: Claude's endpoint rate limits frequent checks.
fn floor(id: ProviderId) -> Duration {
    match id {
        ProviderId::Claude => 10 * MINUTE,
        _ => Duration::ZERO,
    }
}

/// The shortest time between a check and a manual refresh of a provider.
fn refresh_gap(id: ProviderId) -> Duration {
    match id {
        ProviderId::Claude => 2 * MINUTE,
        _ => Duration::ZERO,
    }
}

/// How long a provider rests after its `strikes`-th 429 in a row: 10, 20,
/// then 30 minutes. A 429's own retry-after is often 0, so it is not used.
fn backoff(strikes: u32) -> Duration {
    10 * MINUTE * strikes.clamp(1, 3)
}

#[derive(Clone, Copy)]
pub(super) enum Trigger {
    Interval,
    /// A panel opened: only checks that are already due run, so opening the
    /// panel, often by hovering, never adds checks of its own.
    Panel,
    Refresh,
}

#[derive(Default)]
struct Entry {
    checked: Option<Instant>,
    running: Option<u64>,
    refresh_queued: bool,
    /// 429s in a row, and when the provider may be checked again.
    strikes: u32,
    resting_until: Option<Instant>,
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

    /// Remembers a check from before Nimble started, so a restart does not
    /// check again until the reading is due.
    pub fn checked_before(&mut self, id: ProviderId, at: Instant) {
        if let Some(entry) = self.entries.get_mut(&id)
            && entry.checked.is_none()
        {
            entry.checked = Some(at);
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
        for (&id, entry) in &mut self.entries {
            if entry.running.is_some() {
                entry.refresh_queued |= matches!(trigger, Trigger::Refresh);
                continue;
            }
            if entry.resting_until.is_some_and(|until| now < until) {
                continue;
            }
            let due = interval.max(floor(id));
            let cooldown = match trigger {
                Trigger::Interval => visible.then_some(due),
                Trigger::Panel => Some(due),
                Trigger::Refresh => Some(refresh_gap(id)),
            };
            let queued = entry.refresh_queued
                && entry
                    .checked
                    .is_none_or(|checked| now.duration_since(checked) >= refresh_gap(id));
            if queued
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

    /// Only the same job may update the reading, even if a provider was removed
    /// and re-added. A 429 rests the provider for longer each time in a row.
    pub fn finish(&mut self, (id, serial): Job, rate_limited: bool, now: Instant) -> bool {
        let Some(entry) = self.entries.get_mut(&id) else {
            return false;
        };
        if entry.running != Some(serial) {
            return false;
        }
        entry.running = None;
        entry.checked = Some(now);
        if rate_limited {
            entry.strikes += 1;
            entry.resting_until = Some(now + backoff(entry.strikes));
        } else {
            entry.strikes = 0;
            entry.resting_until = None;
        }
        true
    }

    /// When a rate-limited provider will be checked again.
    pub fn resting_until(&self, id: ProviderId) -> Option<Instant> {
        self.entries.get(&id)?.resting_until
    }

    pub fn running(&self) -> bool {
        self.entries.values().any(|entry| entry.running.is_some())
    }

    pub fn next(&self, interval: Duration, now: Instant) -> Option<Instant> {
        self.entries
            .iter()
            .filter(|(_, entry)| entry.running.is_none())
            .map(|(&id, entry)| {
                let due = entry.checked.map_or(now, |at| at + interval.max(floor(id)));
                entry.resting_until.map_or(due, |until| due.max(until))
            })
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ProviderId::{Claude, Codex};
    use Trigger::{Interval, Panel, Refresh};

    const FIVE_MINUTES: Duration = Duration::from_secs(300);

    fn at(now: Instant, secs: u64) -> Instant {
        now + Duration::from_secs(secs)
    }

    #[test]
    fn checks_only_configured_providers_while_visible_and_respects_the_interval() {
        let mut schedule = Schedule::default();
        let now = Instant::now();
        let start = |schedule: &mut Schedule, visible, secs| {
            schedule.start(Interval, visible, FIVE_MINUTES, at(now, secs))
        };
        assert!(start(&mut schedule, true, 0).is_empty());
        schedule.configure(&[Codex, Codex]);
        assert!(start(&mut schedule, false, 0).is_empty());
        let jobs = start(&mut schedule, true, 0);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].0, Codex);
        assert!(start(&mut schedule, true, 1).is_empty());
        assert_eq!(schedule.next(FIVE_MINUTES, now), None);
        assert!(schedule.finish(jobs[0], false, now));
        assert_eq!(schedule.next(FIVE_MINUTES, now), Some(at(now, 300)));
        assert!(start(&mut schedule, true, 299).is_empty());
        assert!(start(&mut schedule, false, 300).is_empty());
        assert_eq!(start(&mut schedule, true, 300).len(), 1);
    }

    #[test]
    fn claude_is_checked_at_most_every_ten_minutes() {
        let now = Instant::now();
        let mut schedule = Schedule::default();
        schedule.configure(&[Claude, Codex]);
        let jobs = schedule.start(Interval, true, FIVE_MINUTES, now);
        for job in jobs {
            assert!(schedule.finish(job, false, now));
        }
        let five = schedule.start(Interval, true, FIVE_MINUTES, at(now, 300));
        assert_eq!(five.iter().map(|job| job.0).collect::<Vec<_>>(), [Codex]);
        assert!(schedule.finish(five[0], false, at(now, 300)));
        assert_eq!(
            schedule.next(FIVE_MINUTES, at(now, 300)),
            Some(at(now, 600))
        );
        let ten = schedule.start(Interval, true, FIVE_MINUTES, at(now, 600));
        assert_eq!(ten.len(), 2);
    }

    #[test]
    fn opening_the_panel_only_runs_checks_that_are_due() {
        let now = Instant::now();
        let mut schedule = Schedule::default();
        schedule.configure(&[Codex]);
        let jobs = schedule.start(Panel, true, FIVE_MINUTES, now);
        assert_eq!(jobs.len(), 1, "a provider never checked is due");
        assert!(schedule.finish(jobs[0], false, now));
        assert!(
            schedule
                .start(Panel, true, FIVE_MINUTES, at(now, 120))
                .is_empty()
        );
        // A hidden widget's timer is parked, so the panel catches up then.
        assert_eq!(
            schedule
                .start(Panel, false, FIVE_MINUTES, at(now, 300))
                .len(),
            1
        );
    }

    #[test]
    fn refresh_waits_two_minutes_after_a_claude_check_but_not_for_others() {
        let now = Instant::now();
        let mut schedule = Schedule::default();
        schedule.configure(&[Claude, Codex]);
        for job in schedule.start(Interval, true, FIVE_MINUTES, now) {
            assert!(schedule.finish(job, false, now));
        }
        let early = schedule.start(Refresh, true, FIVE_MINUTES, at(now, 60));
        assert_eq!(early.iter().map(|job| job.0).collect::<Vec<_>>(), [Codex]);
        assert!(schedule.finish(early[0], false, at(now, 60)));
        let later = schedule.start(Refresh, true, FIVE_MINUTES, at(now, 120));
        assert_eq!(later.len(), 2);
    }

    #[test]
    fn a_rate_limited_provider_rests_longer_each_time_until_a_check_succeeds() {
        let now = Instant::now();
        let mut schedule = Schedule::default();
        schedule.configure(&[Codex]);
        let mut clock = 0;
        for rest in [600, 1200, 1800, 1800] {
            let jobs = schedule.start(Refresh, true, FIVE_MINUTES, at(now, clock));
            assert_eq!(jobs.len(), 1);
            assert!(schedule.finish(jobs[0], true, at(now, clock)));
            assert_eq!(schedule.resting_until(Codex), Some(at(now, clock + rest)));
            assert!(
                schedule
                    .start(Refresh, true, FIVE_MINUTES, at(now, clock + rest - 1))
                    .is_empty()
            );
            assert_eq!(
                schedule.next(FIVE_MINUTES, at(now, clock)),
                Some(at(now, clock + rest))
            );
            clock += rest;
        }
        let jobs = schedule.start(Refresh, true, FIVE_MINUTES, at(now, clock));
        assert!(schedule.finish(jobs[0], false, at(now, clock)));
        assert_eq!(schedule.resting_until(Codex), None);
    }

    #[test]
    fn a_check_from_before_a_restart_is_not_repeated_until_due() {
        let now = Instant::now();
        let mut schedule = Schedule::default();
        schedule.configure(&[Codex]);
        schedule.checked_before(Codex, now);
        assert!(
            schedule
                .start(Interval, true, FIVE_MINUTES, at(now, 60))
                .is_empty()
        );
        assert_eq!(
            schedule
                .start(Interval, true, FIVE_MINUTES, at(now, 300))
                .len(),
            1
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
        assert!(schedule.finish(jobs[0], false, now));
        assert!(!schedule.finish(jobs[1], false, now));
        // Claude's queued refresh waits out its two minutes.
        assert!(
            schedule
                .start(Interval, false, FIVE_MINUTES, now)
                .is_empty()
        );
        let next = schedule.start(Interval, false, FIVE_MINUTES, at(now, 120));
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].0, Claude);
        assert_ne!(next[0], jobs[0]);
    }
}
