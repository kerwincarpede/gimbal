//! What the bar and its panel show: balances, pace, age and warnings.

use serde::Serialize;

use super::model::{Limit, Provider, Readings};

/// Minimum time before a reading without a failed check becomes stale.
pub(super) const STALE_AFTER: i64 = 900;

/// How a balance or a pace is shown. Mirrors `AiTone` in `src/bar/ai-usage/api.ts`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Tone {
    /// A healthy balance.
    #[default]
    Ok,
    /// Below 30%. Being behind pace shows as the pace mark and a warning,
    /// so a full balance never reads as low.
    Warn,
    /// Below 10%.
    Bad,
}

/// The bar's ring. Mirrors `AiSummary` in `src/bar/ai-usage/api.ts`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Summary {
    /// The lowest provider balance (see `Balance`). `None` is no reading.
    pub percent: Option<u8>,
    pub tone: Tone,
    pub stale: bool,
    /// Whole minutes since the lowest balance's provider was checked, when stale.
    pub age_minutes: Option<u64>,
    pub provider: Option<String>,
    pub limit: Option<String>,
    /// Each provider's lowest balance, in provider-id order, for By provider.
    pub balances: Vec<Balance>,
}

/// What one provider has left to use now: its session window, or 0 once any
/// of its limits has run out. Mirrors `AiBalance` in `src/bar/ai-usage/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Balance {
    pub id: String,
    pub name: String,
    /// `None` when the provider has no reading.
    pub percent: Option<u8>,
    pub tone: Tone,
    pub stale: bool,
    /// Whole minutes since the provider was checked, when stale.
    pub age_minutes: Option<u64>,
    /// The limiting window's name.
    pub limit: Option<String>,
}

/// Whether a limit is a provider's short session window, such as "5-hour".
fn is_session(name: &str) -> bool {
    name == "Session"
        || name
            .strip_suffix("-hour")
            .is_some_and(|hours| !hours.is_empty() && hours.bytes().all(|b| b.is_ascii_digit()))
}

/// The limit a provider's balance shows: one that has run out, since nothing
/// is left to use then; else its lowest session window; else its lowest limit.
fn shown_limit(limits: &[LimitView]) -> Option<&LimitView> {
    limits
        .iter()
        .find(|limit| limit.remaining == 0)
        .or_else(|| {
            limits
                .iter()
                .filter(|limit| is_session(&limit.name))
                .min_by_key(|limit| limit.remaining)
        })
        .or_else(|| limits.iter().min_by_key(|limit| limit.remaining))
}

fn balance(provider: &ProviderView) -> Balance {
    let shown = shown_limit(&provider.limits);
    let stale = provider.status == "stale";
    Balance {
        id: provider.id.clone(),
        name: provider.name.clone(),
        percent: shown.map(|limit| limit.remaining),
        tone: shown.map(|limit| limit.tone).unwrap_or_default(),
        stale,
        age_minutes: stale.then_some(provider.age_minutes).flatten(),
        limit: shown.map(|limit| qualified(&limit.name, limit.group.as_deref())),
    }
}

/// Mirrors `AiProvider` in `src/bar/ai-usage/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ProviderView {
    pub id: String,
    pub name: String,
    pub detail: Option<String>,
    /// `fresh`, `stale` or `none` for a provider without a reading.
    pub status: &'static str,
    pub age_minutes: Option<u64>,
    /// The provider's own error, if it reported one.
    pub message: Option<String>,
    pub limits: Vec<LimitView>,
    /// The limit furthest behind pace.
    pub warning: Option<Warning>,
    /// Resets the provider reports; `None` hides the resets chip.
    pub resets: Option<u32>,
    /// Unix seconds when a provider that is limiting checks is next checked.
    pub retry_at: Option<i64>,
}

/// Mirrors `AiLimit` in `src/bar/ai-usage/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LimitView {
    pub name: String,
    pub group: Option<String>,
    pub remaining: u8,
    pub tone: Tone,
    /// Unix seconds.
    pub resets_at: Option<i64>,
    pub resets_in_minutes: Option<u64>,
    /// The balance left if used evenly until the reset.
    pub pace: Option<u8>,
    /// How far the balance is under the pace line, in points, when it is.
    pub behind: Option<u8>,
}

/// Mirrors `AiWarning` in `src/bar/ai-usage/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Warning {
    pub limit: String,
    pub behind: u8,
    /// Unix seconds, when the balance runs out at the rate used so far.
    pub runs_out_at: Option<i64>,
}

/// Everything shown, at one moment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct View {
    pub summary: Summary,
    pub providers: Vec<ProviderView>,
}

/// A limit with its pace worked out.
struct Paced {
    remaining: f64,
    pace: Option<f64>,
    behind: Option<f64>,
    runs_out_at: Option<i64>,
}

fn pace(limit: &Limit, now: i64) -> Paced {
    let (Some(resets_at), Some(window)) = (limit.resets_at, limit.window_seconds) else {
        return Paced {
            remaining: limit.remaining,
            pace: None,
            behind: None,
            runs_out_at: None,
        };
    };
    let left = (resets_at - now).clamp(0, window);
    let pace = 100.0 * left as f64 / window as f64;
    let behind = pace - limit.remaining;
    // Only a limit under its line runs out early. What was used so far,
    // spread over the time gone, projects the rest.
    let elapsed = window - left;
    let used = 100.0 - limit.remaining;
    let runs_out_at = (behind >= 0.5 && elapsed > 0 && used > 0.0)
        .then(|| now + (limit.remaining * elapsed as f64 / used) as i64)
        .filter(|at| *at < resets_at);
    Paced {
        remaining: limit.remaining,
        pace: Some(pace),
        behind: (behind >= 0.5).then_some(behind),
        runs_out_at,
    }
}

fn tone(remaining: u8) -> Tone {
    if remaining < 10 {
        Tone::Bad
    } else if remaining < 30 {
        Tone::Warn
    } else {
        Tone::Ok
    }
}

fn percent(value: f64) -> u8 {
    value.round().clamp(0.0, 100.0) as u8
}

fn age(checked_at: Option<i64>, now: i64, stale_after: i64) -> (bool, Option<u64>) {
    match checked_at {
        None => (true, None),
        Some(at) => {
            let seconds = (now - at).max(0);
            (seconds > stale_after, Some(seconds as u64 / 60))
        }
    }
}

fn qualified(name: &str, group: Option<&str>) -> String {
    group.map_or_else(|| name.to_owned(), |group| format!("{group} · {name}"))
}

fn provider_view(id: &str, provider: &Provider, now: i64, stale_after: i64) -> ProviderView {
    let (aged, age_minutes) = age(provider.checked_at, now, stale_after);
    let stale = aged || provider.error.is_some();
    let mut warning: Option<(f64, Warning)> = None;
    let limits = provider
        .limits
        .iter()
        .map(|limit| {
            let paced = pace(limit, now);
            let remaining = percent(paced.remaining);
            let behind = paced.behind.map(percent).filter(|behind| *behind > 0);
            if let Some(points) = behind
                && warning
                    .as_ref()
                    .is_none_or(|(worst, _)| paced.behind.unwrap_or(0.0) > *worst)
            {
                warning = Some((
                    paced.behind.unwrap_or(0.0),
                    Warning {
                        limit: qualified(&limit.name, limit.group.as_deref()),
                        behind: points,
                        runs_out_at: paced.runs_out_at,
                    },
                ));
            }
            LimitView {
                name: limit.name.clone(),
                group: limit.group.clone(),
                remaining,
                tone: tone(remaining),
                resets_at: limit.resets_at,
                resets_in_minutes: limit
                    .resets_at
                    .map(|at| (at - now).max(0) as u64)
                    .map(|seconds| seconds.div_ceil(60)),
                pace: paced.pace.map(percent),
                behind,
            }
        })
        .collect::<Vec<_>>();
    let status = if limits.is_empty() {
        "none"
    } else if stale {
        "stale"
    } else {
        "fresh"
    };
    ProviderView {
        id: id.to_owned(),
        name: provider.name.clone().unwrap_or_else(|| id.to_owned()),
        detail: provider.detail.clone(),
        status,
        age_minutes: if limits.is_empty() { None } else { age_minutes },
        message: provider.error.clone(),
        limits,
        warning: warning.map(|(_, warning)| warning),
        resets: provider.resets,
        retry_at: provider.retry_at.filter(|at| *at > now),
    }
}

fn summary(providers: &[ProviderView]) -> Summary {
    let balances: Vec<Balance> = providers.iter().map(balance).collect();
    let Some(lowest) = balances
        .iter()
        .filter(|balance| balance.percent.is_some())
        .min_by_key(|balance| balance.percent)
        .cloned()
    else {
        return Summary {
            balances,
            ..Summary::default()
        };
    };
    Summary {
        percent: lowest.percent,
        tone: lowest.tone,
        stale: lowest.stale,
        age_minutes: lowest.age_minutes,
        provider: Some(lowest.name),
        limit: lowest.limit,
        balances,
    }
}

/// Works out the view of the latest readings at `now`, in Unix seconds.
pub(super) fn build(readings: &Readings, now: i64, stale_after: i64) -> View {
    let providers: Vec<ProviderView> = readings
        .iter()
        .map(|(id, provider)| provider_view(id, provider, now, stale_after))
        .collect();
    View {
        summary: summary(&providers),
        providers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEEK: i64 = 604_800;
    const NOW: i64 = 1_000_000;

    fn limit(name: &str, remaining: f64, resets_in: Option<i64>) -> Limit {
        Limit {
            name: name.into(),
            group: None,
            remaining,
            resets_at: resets_in.map(|left| NOW + left),
            window_seconds: resets_in.map(|_| WEEK),
        }
    }

    fn provider(checked_ago: i64, limits: Vec<Limit>) -> Provider {
        Provider {
            checked_at: Some(NOW - checked_ago),
            limits,
            ..Provider::default()
        }
    }

    fn one(limit: Limit) -> ProviderView {
        provider_view("p", &provider(0, vec![limit]), NOW, STALE_AFTER)
    }

    #[test]
    fn pace_is_the_balance_left_if_used_evenly() {
        // Half the week left, so an even pace has half the balance left.
        let on_pace = one(limit("Weekly", 50.0, Some(WEEK / 2)));
        assert_eq!(on_pace.limits[0].pace, Some(50));
        assert_eq!(on_pace.limits[0].behind, None);
        assert_eq!(on_pace.limits[0].tone, Tone::Ok);
        assert!(on_pace.warning.is_none());
        // Ahead of the line: more left than an even pace.
        assert_eq!(
            one(limit("Weekly", 70.0, Some(WEEK / 2))).limits[0].behind,
            None
        );
    }

    #[test]
    fn a_limit_under_its_line_is_behind_and_projects_its_run_out() {
        // 40% left with half the week gone: 18 points behind a 58% line.
        let left = WEEK * 58 / 100;
        let view = one(limit("Weekly", 40.0, Some(left)));
        let limit = &view.limits[0];
        assert_eq!(limit.pace, Some(58));
        assert_eq!(limit.behind, Some(18));
        assert_eq!(limit.tone, Tone::Ok);
        let warning = view.warning.unwrap();
        assert_eq!(warning.limit, "Weekly");
        assert_eq!(warning.behind, 18);
        // 60% used in 42% of the week: 40% more lasts 28% of the week.
        let elapsed = WEEK - left;
        let expected = NOW + (40.0 * elapsed as f64 / 60.0) as i64;
        assert_eq!(warning.runs_out_at, Some(expected));
        assert!(expected < NOW + left);
    }

    #[test]
    fn a_limit_without_a_reset_or_window_has_no_pace_line() {
        let view = one(limit("Daily", 12.0, None));
        let limit = &view.limits[0];
        assert_eq!(
            (limit.pace, limit.behind, limit.resets_at),
            (None, None, None)
        );
        assert!(view.warning.is_none());
        let mut no_window = limit_with_reset_only();
        no_window.window_seconds = None;
        assert_eq!(one(no_window).limits[0].pace, None);
    }

    fn limit_with_reset_only() -> Limit {
        limit("Daily", 50.0, Some(3600))
    }

    #[test]
    fn tones_follow_the_thresholds() {
        assert_eq!(tone(80), Tone::Ok);
        assert_eq!(tone(29), Tone::Warn);
        assert_eq!(tone(30), Tone::Ok);
        assert_eq!(tone(9), Tone::Bad);
        assert_eq!(tone(10), Tone::Warn);
    }

    #[test]
    fn a_window_that_has_reset_is_not_behind() {
        let view = one(limit("Weekly", 5.0, Some(-100)));
        assert_eq!(view.limits[0].pace, Some(0));
        assert_eq!(view.limits[0].behind, None);
        assert_eq!(view.limits[0].resets_in_minutes, Some(0));
    }

    #[test]
    fn a_reading_is_stale_after_fifteen_minutes() {
        let limits = vec![limit("Weekly", 60.0, Some(WEEK / 2))];
        let fresh = provider_view("p", &provider(900, limits.clone()), NOW, STALE_AFTER);
        assert_eq!(fresh.status, "fresh");
        let stale = provider_view("p", &provider(901, limits.clone()), NOW, STALE_AFTER);
        assert_eq!(stale.status, "stale");
        assert_eq!(stale.age_minutes, Some(15));
        let unknown = provider_view(
            "p",
            &Provider {
                checked_at: None,
                limits,
                ..Provider::default()
            },
            NOW,
            STALE_AFTER,
        );
        assert_eq!((unknown.status, unknown.age_minutes), ("stale", None));
    }

    #[test]
    fn resets_pass_through_only_when_a_check_reports_them() {
        assert_eq!(one(limit("Weekly", 50.0, None)).resets, None);
        let reported = provider_view(
            "claude",
            &Provider {
                resets: Some(2),
                ..provider(0, Vec::new())
            },
            NOW,
            STALE_AFTER,
        );
        assert_eq!(reported.resets, Some(2));
    }

    #[test]
    fn a_provider_without_limits_has_no_reading_and_shows_its_error() {
        let view = provider_view(
            "codex",
            &Provider {
                error: Some("Signed out".into()),
                checked_at: Some(NOW),
                ..Provider::default()
            },
            NOW,
            STALE_AFTER,
        );
        assert_eq!(view.status, "none");
        assert_eq!(view.name, "codex");
        assert_eq!(view.message.as_deref(), Some("Signed out"));
        assert_eq!(view.age_minutes, None);
    }

    #[test]
    fn the_ring_shows_the_lowest_balance_and_matches_the_panel() {
        let mut file = Readings::new();
        file.insert(
            "claude".into(),
            Provider {
                name: Some("Claude".into()),
                ..provider(
                    60,
                    vec![
                        limit("Weekly", 64.0, Some(WEEK / 2)),
                        limit("Session", 80.0, None),
                    ],
                )
            },
        );
        file.insert(
            "gemini".into(),
            provider(2000, vec![limit("Daily", 35.0, None)]),
        );
        file.insert("codex".into(), Provider::default());
        let view = build(&file, NOW, STALE_AFTER);
        assert_eq!(view.summary.percent, Some(35));
        assert_eq!(view.summary.provider.as_deref(), Some("gemini"));
        assert_eq!(view.summary.limit.as_deref(), Some("Daily"));
        // The lowest reading is stale, so the ring dims and shows its age.
        assert!(view.summary.stale);
        assert_eq!(view.summary.age_minutes, Some(33));
        // By provider: each provider's session window in provider-id order,
        // or its lowest limit when it has no session window.
        let balances = &view.summary.balances;
        assert_eq!(
            balances
                .iter()
                .map(|balance| (balance.id.as_str(), balance.percent))
                .collect::<Vec<_>>(),
            [("claude", Some(80)), ("codex", None), ("gemini", Some(35))]
        );
        assert_eq!(balances[0].name, "Claude");
        assert_eq!(balances[0].limit.as_deref(), Some("Session"));
        assert!(!balances[0].stale);
        assert_eq!(balances[1].limit, None);
        assert!(balances[2].stale);
        assert_eq!(balances[2].age_minutes, Some(33));
    }

    #[test]
    fn a_balance_is_the_session_window_until_any_limit_runs_out() {
        let shown = |limits: Vec<Limit>| {
            let view = one_balance(limits);
            (view.percent, view.limit)
        };
        assert_eq!(
            shown(vec![
                limit("5-hour", 76.0, None),
                limit("Weekly", 21.0, None)
            ]),
            (Some(76), Some("5-hour".into()))
        );
        assert_eq!(
            shown(vec![
                limit("5-hour", 76.0, None),
                limit("Weekly", 0.2, None)
            ]),
            (Some(0), Some("Weekly".into()))
        );
        assert!(is_session("Session") && is_session("5-hour"));
        assert!(!is_session("Weekly") && !is_session("-hour") && !is_session("x-hour"));
    }

    fn one_balance(limits: Vec<Limit>) -> Balance {
        let mut file = Readings::new();
        file.insert("a".into(), provider(0, limits));
        build(&file, NOW, STALE_AFTER).summary.balances.remove(0)
    }

    #[test]
    fn the_ring_is_amber_below_thirty_and_red_below_ten_but_not_for_pace() {
        let mut file = Readings::new();
        file.insert(
            "a".into(),
            provider(0, vec![limit("Weekly", 60.0, Some(WEEK * 90 / 100))]),
        );
        let view = build(&file, NOW, STALE_AFTER);
        assert_eq!(view.summary.percent, Some(60));
        assert_eq!(view.summary.tone, Tone::Ok);
        file.insert("c".into(), provider(0, vec![limit("Weekly", 25.0, None)]));
        assert_eq!(build(&file, NOW, STALE_AFTER).summary.tone, Tone::Warn);
        file.insert("b".into(), provider(0, vec![limit("Daily", 8.0, None)]));
        assert_eq!(build(&file, NOW, STALE_AFTER).summary.tone, Tone::Bad);
    }

    #[test]
    fn no_providers_or_no_limits_is_no_reading() {
        let mut file = Readings::new();
        assert_eq!(build(&file, NOW, STALE_AFTER), View::default());
        file.insert("a".into(), Provider::default());
        let view = build(&file, NOW, STALE_AFTER);
        assert_eq!(view.summary.percent, None);
        assert_eq!(view.providers.len(), 1);
        assert_eq!(view.summary.balances.len(), 1);
        assert_eq!(view.summary.balances[0].percent, None);
    }
}
