//! The one AI usage state every display shares, and what changed in it.

use serde::Serialize;

use super::AiUsageDisplay;
use super::file::File;
use super::view::{self, ProviderView, Summary, View};

/// Whether Refresh can run, is running, or failed to start. Mirrors
/// `AiRefresh` in `src/bar/ai-usage/api.ts`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Refresh {
    pub configured: bool,
    pub running: bool,
    pub error: Option<String>,
}

/// What a bar receives. Mirrors `AiUsage` in `src/bar/ai-usage/api.ts`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Usage {
    revision: u64,
    summary: Summary,
    /// Only for a bar with the panel open.
    providers: Option<Vec<ProviderView>>,
    path: Option<String>,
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
}

#[derive(Default)]
pub(super) struct State {
    file: Option<File>,
    path: Option<String>,
    refresh: Refresh,
    display: AiUsageDisplay,
    view: View,
    revision: u64,
}

impl State {
    pub(super) fn new(path: Option<String>) -> Self {
        Self {
            path,
            ..Self::default()
        }
    }

    /// Takes the file as just read (`None` is no reading), and reports what
    /// the new reading changes at `now`.
    pub(super) fn set_file(&mut self, file: Option<File>, now: i64) -> Changes {
        self.file = file;
        self.recompute(now)
    }

    /// Works the view out again at `now`, as ages and pace move with time.
    pub(super) fn recompute(&mut self, now: i64) -> Changes {
        let next = view::build(self.file.as_ref(), now);
        let changes = Changes {
            summary: next.summary != self.view.summary,
            detail: next.providers != self.view.providers,
        };
        self.view = next;
        self.bump(changes)
    }

    pub(super) fn set_refresh(&mut self, refresh: Refresh) -> Changes {
        let changed = self.refresh != refresh;
        self.refresh = refresh;
        self.bump(Changes {
            summary: false,
            detail: changed,
        })
    }

    /// Changes what the bar's widget shows, which is part of the summary.
    pub(super) fn set_display(&mut self, display: AiUsageDisplay) -> Changes {
        let changed = self.display != display;
        self.display = display;
        self.bump(Changes {
            summary: changed,
            detail: false,
        })
    }

    pub(super) fn refresh(&self) -> &Refresh {
        &self.refresh
    }

    fn bump(&mut self, changes: Changes) -> Changes {
        if changes.any() {
            self.revision += 1;
        }
        changes
    }

    /// The state as a bar gets it. Only a bar with its panel open gets the providers.
    pub(super) fn usage(&self, detail: bool) -> Usage {
        Usage {
            revision: self.revision,
            summary: self.view.summary.clone(),
            providers: detail.then(|| self.view.providers.clone()),
            path: self.path.clone(),
            refresh: self.refresh.clone(),
            display: self.display,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::file::{Limit, Provider};
    use super::*;

    fn file(remaining: f64, checked_at: i64) -> File {
        let mut file = File::new();
        file.insert(
            "p".into(),
            Provider {
                checked_at: Some(checked_at),
                limits: vec![Limit {
                    name: "Daily".into(),
                    group: None,
                    remaining,
                    resets_at: None,
                    window_seconds: None,
                }],
                ..Provider::default()
            },
        );
        file
    }

    #[test]
    fn an_unchanged_reading_announces_nothing() {
        let mut state = State::new(None);
        let first = state.set_file(Some(file(50.0, 1000)), 1000);
        assert!(first.summary && first.detail);
        let revision = state.usage(false).revision;
        assert_eq!(
            state.set_file(Some(file(50.0, 1000)), 1000),
            Changes::default()
        );
        assert_eq!(state.recompute(1030), Changes::default());
        assert_eq!(state.usage(false).revision, revision);
    }

    #[test]
    fn a_new_balance_changes_the_ring_and_the_panel() {
        let mut state = State::new(None);
        state.set_file(Some(file(50.0, 1000)), 1000);
        let changes = state.set_file(Some(file(49.0, 1000)), 1000);
        assert!(changes.summary && changes.detail);
    }

    #[test]
    fn ageing_changes_the_panel_each_minute_and_the_ring_only_once_stale() {
        let mut state = State::new(None);
        state.set_file(Some(file(50.0, 1000)), 1000);
        // A fresh reading shows no age on the ring, but the panel counts minutes.
        assert_eq!(
            state.recompute(1060),
            Changes {
                summary: false,
                detail: true
            }
        );
        let stale = state.recompute(1000 + 901);
        assert!(stale.summary && stale.detail);
        // The ring shows the age in minutes, so it changes again a minute later.
        let later = state.recompute(1000 + 901 + 60);
        assert!(later.summary);
        assert_eq!(state.usage(false).summary.age_minutes, Some(16));
    }

    #[test]
    fn only_a_bar_with_the_panel_open_gets_providers() {
        let mut state = State::new(Some("/p".into()));
        state.set_file(Some(file(50.0, 1000)), 1000);
        assert!(state.usage(false).providers.is_none());
        assert_eq!(state.usage(true).providers.unwrap().len(), 1);
    }

    #[test]
    fn a_refresh_change_reaches_only_the_panel() {
        let mut state = State::new(None);
        let started = state.set_refresh(Refresh {
            configured: true,
            running: true,
            error: None,
        });
        assert_eq!(
            started,
            Changes {
                summary: false,
                detail: true
            }
        );
        assert!(state.refresh().running);
        let same = state.set_refresh(state.refresh().clone());
        assert!(!same.any());
    }

    #[test]
    fn a_display_change_reaches_every_ring() {
        let mut state = State::new(None);
        assert_eq!(state.usage(false).display, AiUsageDisplay::Lowest);
        let revision = state.usage(false).revision;
        assert_eq!(
            state.set_display(AiUsageDisplay::ByProvider),
            Changes {
                summary: true,
                detail: false
            }
        );
        assert_eq!(state.usage(false).display, AiUsageDisplay::ByProvider);
        assert!(state.usage(false).revision > revision);
        assert!(!state.set_display(AiUsageDisplay::ByProvider).any());
    }
}
