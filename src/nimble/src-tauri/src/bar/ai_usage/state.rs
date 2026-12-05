//! The shared AI usage state, and what changed in it.

use serde::Serialize;

use super::AiUsageDisplay;
use super::model::Readings;
use super::view::{self, ProviderView, Summary, View};
#[cfg(any(target_os = "macos", test))]
use super::{
    AiUsageSettings, ProviderId,
    model::Provider,
    providers::{Error, Reading},
};

/// Whether Refresh can run or is currently checking. Mirrors `AiRefresh` in `src/bar/ai-usage/api.ts`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Refresh {
    configured: bool,
    running: bool,
}

/// What a bar receives. Mirrors `AiUsage` in `src/bar/ai-usage/api.ts`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Usage {
    revision: u64,
    summary: Summary,
    /// Only for a bar with the panel open.
    providers: Option<Vec<ProviderView>>,
    refresh: Refresh,
    display: AiUsageDisplay,
}

/// Which parts changed since the last time they were announced.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Changes {
    /// The ring on the bar.
    pub summary: bool,
    /// The panel: providers, limits, ages and the footer.
    pub detail: bool,
}

impl Changes {
    pub(crate) fn any(self) -> bool {
        self.summary || self.detail
    }

    pub(super) fn include(&mut self, other: Self) {
        self.summary |= other.summary;
        self.detail |= other.detail;
    }
}

#[derive(Default)]
pub(super) struct State {
    readings: Readings,
    interval_minutes: u8,
    running: bool,
    display: AiUsageDisplay,
    view: View,
    revision: u64,
}

impl State {
    /// Updates the selection without dropping readings for providers that are still selected.
    #[cfg(any(target_os = "macos", test))]
    pub(super) fn configure(&mut self, settings: &AiUsageSettings, now: i64) -> Changes {
        self.interval_minutes = settings.interval_minutes;
        self.readings.retain(|id, _| {
            settings
                .providers
                .iter()
                .any(|provider| provider.id() == id)
        });
        for &provider in &settings.providers {
            self.readings
                .entry(provider.id().to_owned())
                .or_insert_with(|| Provider {
                    name: Some(provider.name().to_owned()),
                    ..Provider::default()
                });
        }
        let display_changed = settings.display != self.display;
        self.display = settings.display;
        let mut changes = self.recompute(now);
        if display_changed && !changes.summary {
            changes.summary = true;
            self.revision += 1;
        }
        changes
    }

    /// Keeps the last good limits on failure, but marks them stale immediately.
    #[cfg(any(target_os = "macos", test))]
    pub(super) fn checked(
        &mut self,
        id: ProviderId,
        result: Result<Reading, Error>,
        now: i64,
    ) -> Changes {
        let Some(provider) = self.readings.get_mut(id.id()) else {
            return Changes::default();
        };
        match result {
            Ok(reading) => {
                provider.detail = reading.detail;
                provider.limits = reading.limits;
                provider.resets = reading.resets;
                provider.checked_at = Some(now);
                provider.error = None;
            }
            Err(error) => provider.error = Some(error.message(id)),
        }
        self.recompute(now)
    }

    /// Starts from readings saved before Nimble last quit. Called once, before
    /// `configure`, which drops any provider no longer selected.
    pub(super) fn restore(&mut self, saved: Readings) {
        for (id, provider) in saved {
            if provider.checked_at.is_some() && !provider.limits.is_empty() {
                self.readings.entry(id).or_insert(provider);
            }
        }
    }

    /// The readings worth saving: every provider's last good check.
    pub(super) fn saved(&self) -> Readings {
        self.readings
            .iter()
            .filter(|(_, provider)| provider.checked_at.is_some() && !provider.limits.is_empty())
            .map(|(id, provider)| (id.clone(), provider.clone()))
            .collect()
    }

    /// When a provider was last checked successfully, in Unix seconds.
    pub(super) fn checked_at(&self, id: &str) -> Option<i64> {
        self.readings.get(id)?.checked_at
    }

    /// Records when a provider that is limiting checks will be tried again.
    #[cfg(any(target_os = "macos", test))]
    pub(super) fn set_retry(&mut self, id: ProviderId, at: Option<i64>, now: i64) -> Changes {
        let Some(provider) = self.readings.get_mut(id.id()) else {
            return Changes::default();
        };
        if provider.retry_at == at {
            return Changes::default();
        }
        provider.retry_at = at;
        self.recompute(now)
    }

    /// Ages and pace move with time, even between checks.
    pub(super) fn recompute(&mut self, now: i64) -> Changes {
        // Slow schedules should not make healthy readings look stale between checks.
        let stale_after = view::STALE_AFTER.max((i64::from(self.interval_minutes) + 1) * 60);
        let next = view::build(&self.readings, now, stale_after);
        let changes = Changes {
            summary: next.summary != self.view.summary,
            detail: next.providers != self.view.providers,
        };
        self.view = next;
        self.bump(changes)
    }

    pub(super) fn set_running(&mut self, running: bool) -> Changes {
        let changed = running != self.running;
        self.running = running;
        self.bump(Changes {
            summary: false,
            detail: changed,
        })
    }

    fn bump(&mut self, changes: Changes) -> Changes {
        if changes.any() {
            self.revision += 1;
        }
        changes
    }

    /// Only a bar with its panel open gets the detailed provider readings.
    pub(super) fn usage(&self, detail: bool) -> Usage {
        Usage {
            revision: self.revision,
            summary: self.view.summary.clone(),
            providers: detail.then(|| self.view.providers.clone()),
            refresh: Refresh {
                configured: !self.readings.is_empty(),
                running: self.running,
            },
            display: self.display,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::Limit;
    use super::*;
    use ProviderId::Claude;

    fn reading(remaining: f64) -> Reading {
        Reading {
            detail: None,
            resets: None,
            limits: vec![Limit {
                name: "Daily".into(),
                group: None,
                remaining,
                resets_at: None,
                window_seconds: None,
            }],
        }
    }

    fn configured(interval_minutes: u8) -> State {
        let mut state = State::default();
        state.configure(
            &AiUsageSettings {
                providers: vec![Claude],
                interval_minutes,
                ..Default::default()
            },
            1000,
        );
        state
    }

    #[test]
    fn good_readings_are_saved_without_errors_and_come_back_after_a_restart() {
        let mut state = configured(5);
        assert!(state.saved().is_empty(), "nothing checked yet");
        state.checked(Claude, Ok(reading(50.0)), 1000);
        state.checked(Claude, Err(Error::RateLimited), 1100);
        let json = serde_json::to_string(&state.saved()).unwrap();
        assert!(!json.contains("limiting"), "errors are never saved: {json}");

        let mut restarted = State::default();
        restarted.restore(serde_json::from_str(&json).unwrap());
        restarted.configure(
            &AiUsageSettings {
                providers: vec![Claude],
                interval_minutes: 5,
                ..Default::default()
            },
            1200,
        );
        assert_eq!(restarted.checked_at("claude"), Some(1000));
        assert_eq!(restarted.usage(true).summary.percent, Some(50));
    }

    #[test]
    fn a_provider_limiting_checks_says_when_it_is_tried_again() {
        let mut state = configured(5);
        state.checked(Claude, Err(Error::RateLimited), 1000);
        assert!(state.set_retry(Claude, Some(1600), 1000).any());
        assert!(!state.set_retry(Claude, Some(1600), 1000).any());
        let providers = state.usage(true).providers.unwrap();
        assert_eq!(providers[0].retry_at, Some(1600));
    }

    #[test]
    fn an_unchanged_reading_announces_nothing_and_new_balance_reaches_both_views() {
        let mut state = configured(5);
        let first = state.checked(Claude, Ok(reading(50.0)), 1000);
        assert!(first.summary && first.detail);
        let revision = state.usage(false).revision;
        assert_eq!(
            state.checked(Claude, Ok(reading(50.0)), 1000),
            Changes::default()
        );
        assert_eq!(state.recompute(1030), Changes::default());
        assert_eq!(state.usage(false).revision, revision);
        let changes = state.checked(Claude, Ok(reading(49.0)), 1030);
        assert!(changes.summary && changes.detail);
    }

    #[test]
    fn a_failed_check_keeps_the_reading_and_can_recover() {
        let mut state = configured(5);
        state.checked(Claude, Ok(reading(50.0)), 1000);
        let changes = state.checked(Claude, Err(Error::SignIn), 1010);
        assert!(changes.summary && changes.detail);
        let last = state.usage(true);
        assert!(last.summary.stale);
        assert_eq!(last.summary.percent, Some(50));
        assert_eq!(
            last.providers.unwrap()[0].message.as_deref(),
            Some("Sign in with Claude Code to check limits.")
        );
        state.checked(Claude, Err(Error::RateLimited), 1020);
        assert_eq!(
            state.usage(true).providers.unwrap()[0].message.as_deref(),
            Some("Claude is limiting usage checks, so Nimble is waiting.")
        );
        state.checked(Claude, Ok(reading(60.0)), 1030);
        assert!(!state.usage(false).summary.stale);
        assert_eq!(state.usage(true).providers.unwrap()[0].message, None);
    }

    #[test]
    fn ageing_changes_the_panel_each_minute_and_the_ring_only_when_stale() {
        let mut state = configured(30);
        state.checked(Claude, Ok(reading(50.0)), 1000);
        assert_eq!(
            state.recompute(1060),
            Changes {
                summary: false,
                detail: true
            }
        );
        assert!(!state.recompute(1000 + 1800).summary);
        let stale = state.recompute(1000 + 1861);
        assert!(stale.summary && stale.detail);
        assert!(state.recompute(1000 + 1921).summary);
        assert_eq!(state.usage(false).summary.age_minutes, Some(32));
    }

    #[test]
    fn only_a_bar_with_the_panel_open_gets_providers_and_removal_drops_cached_limits() {
        let mut state = configured(5);
        state.checked(Claude, Ok(reading(50.0)), 1000);
        assert!(state.usage(false).providers.is_none());
        assert_eq!(state.usage(true).providers.unwrap().len(), 1);
        let changes = state.configure(&AiUsageSettings::default(), 1001);
        assert!(changes.summary && changes.detail);
        assert!(!state.usage(true).refresh.configured);
        assert!(state.usage(true).providers.unwrap().is_empty());
    }

    #[test]
    fn a_refresh_status_reaches_only_the_panel_and_display_changes_the_ring() {
        let mut state = State::default();
        assert_eq!(
            state.set_running(true),
            Changes {
                summary: false,
                detail: true
            }
        );
        assert!(state.usage(true).refresh.running);
        assert!(!state.set_running(true).any());
        let settings = AiUsageSettings {
            display: AiUsageDisplay::Lowest,
            ..Default::default()
        };
        assert_eq!(
            state.configure(&settings, 1000),
            Changes {
                summary: true,
                detail: false
            }
        );
        assert_eq!(state.usage(false).display, AiUsageDisplay::Lowest);
        assert!(!state.configure(&settings, 1000).any());
    }
}
