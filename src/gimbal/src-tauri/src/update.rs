//! Checking for, and installing, updates from the channel the user picked.
//!
//! **Stable** reads the `latest.json` of the release GitHub marks as latest:
//! the endpoint in `plugins.updater` in tauri.conf.json, which only
//! promote.yml moves. **Edge** asks the GitHub releases API for the newest
//! published version and reads that release's own `latest.json`. Each
//! manifest's packages are signed with the key in tauri.conf.json, and the
//! updater refuses anything else. Only a newer version counts as an update,
//! so moving from Edge back to Stable keeps this version until Stable passes
//! it.
//!
//! The channel belongs to this computer, not to the configuration folder, so
//! it is kept in the app's config folder as `updates.json`.
//!
//! The page checks at startup, every few hours and when asked. A check never
//! opens anything: the toolbar shows Update available, and the Updates
//! dialog shows what the update brings (the `changes` its `latest.json`
//! lists) and installs it when asked. `install_update` reports the download's
//! progress over a channel; once it returns, the page restarts Gimbal through
//! the process plugin.
//!
//! A debug build run with `GIMBAL_FAKE_UPDATE` set offers a fake update
//! instead, whose install only pretends to download for a few seconds, so
//! the dialog can be seen without a newer release.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use semver::Version;
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Url};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Where Stable's manifest is: the release GitHub marks as latest. The same
/// address as `plugins.updater.endpoints` in tauri.conf.json.
const STABLE_ENDPOINT: &str =
    "https://github.com/kerwincarpede/gimbal/releases/latest/download/latest.json";

/// The releases Edge picks from, newest first, a page at a time.
const RELEASES_API: &str = "https://api.github.com/repos/kerwincarpede/gimbal/releases";
const RELEASE_PAGE_SIZE: usize = 100;
/// Enough pages for years of releases; a bound so a bad answer cannot loop.
const MAX_RELEASE_PAGES: usize = 20;
/// How long finding the newest Edge release may take, per request.
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(30);

/// The file in the app's config folder that keeps the channel.
const CHANNEL_FILE: &str = "updates.json";

/// The longest a change is shown, in characters.
const MAX_CHANGE_CHARS: usize = 100;
/// How often the download's progress is reported.
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

/// What one version brought, as `latest.json` lists it.
///
/// Mirrored by `UpdateChanges` in `src/app/updates.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changes {
    pub version: String,
    #[serde(default)]
    pub items: Vec<String>,
}

/// An update a check found.
///
/// Mirrored by `UpdateInfo` in `src/app/updates.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateInfo {
    /// This copy's version.
    pub current: String,
    /// The update's version.
    pub version: String,
    /// When the update was published, in RFC 3339.
    pub date: Option<String>,
    /// What each version since this one brought, newest first.
    pub changes: Vec<Changes>,
}

/// How far the download has got.
///
/// Mirrored by `InstallProgress` in `src/app/updates.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct InstallProgress {
    /// Bytes downloaded so far.
    pub downloaded: u64,
    /// The download's size, when the server says.
    pub total: Option<u64>,
}

/// Which releases this copy updates to.
///
/// Mirrored by `UpdateChannel` in `src/app/updates.ts`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateChannel {
    /// Releases the owner has promoted after trying them on Edge.
    #[default]
    Stable,
    /// Every merge to main, as soon as it is released.
    Edge,
}

#[derive(Serialize, Deserialize)]
struct ChannelFile {
    channel: UpdateChannel,
}

/// The channel saved in `dir`. A missing or unreadable file is Stable.
pub fn read_channel(dir: &Path) -> UpdateChannel {
    fs::read_to_string(dir.join(CHANNEL_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<ChannelFile>(&text).ok())
        .map(|file| file.channel)
        .unwrap_or_default()
}

/// Saves `channel` in `dir`, creating the folder if needed.
pub fn write_channel(dir: &Path, channel: UpdateChannel) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let text = serde_json::to_string_pretty(&ChannelFile { channel })?;
    fs::write(dir.join(CHANNEL_FILE), text + "\n")
}

/// A release as the GitHub releases API lists it.
#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
}

/// The newest version among `releases` that Edge can update to: published,
/// tagged `v<major>.<minor>.<patch>` and carrying its `latest.json`.
fn edge_candidate(releases: &[GithubRelease]) -> Option<Version> {
    releases
        .iter()
        .filter(|release| {
            !release.draft
                && release
                    .assets
                    .iter()
                    .any(|asset| asset.name == "latest.json")
        })
        .filter_map(|release| release.tag_name.strip_prefix('v'))
        .filter_map(|tag| Version::parse(tag).ok())
        .filter(|version| version.pre.is_empty() && version.build.is_empty())
        .max()
}

/// The manifest address of the release tagged `v<version>`.
fn release_manifest(version: &Version) -> String {
    format!("https://github.com/kerwincarpede/gimbal/releases/download/v{version}/latest.json")
}

/// Finds the newest published release and returns its manifest address.
/// Releases can finish out of order, so every page is read and the highest
/// version wins, rather than the most recent one.
async fn edge_endpoint() -> Result<String, String> {
    let failed = |err: reqwest::Error| format!("Could not find the newest Edge release: {err}");
    // The updater installs the same provider before its own requests.
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    let client = reqwest::Client::builder()
        .user_agent("Gimbal updater")
        .timeout(DISCOVERY_TIMEOUT)
        .build()
        .map_err(failed)?;
    let mut newest = None;
    for page in 1..=MAX_RELEASE_PAGES {
        let text = client
            .get(format!(
                "{RELEASES_API}?per_page={RELEASE_PAGE_SIZE}&page={page}"
            ))
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(failed)?
            .text()
            .await
            .map_err(failed)?;
        let releases: Vec<GithubRelease> = serde_json::from_str(&text)
            .map_err(|err| format!("Could not read the Edge releases: {err}"))?;
        newest = newest.max(edge_candidate(&releases));
        if releases.len() < RELEASE_PAGE_SIZE {
            break;
        }
    }
    let version = newest.ok_or("There is no Edge release yet.")?;
    Ok(release_manifest(&version))
}

/// Where `channel`'s `latest.json` is.
async fn endpoint(channel: UpdateChannel) -> Result<String, String> {
    match channel {
        UpdateChannel::Stable => Ok(STABLE_ENDPOINT.into()),
        UpdateChannel::Edge => edge_endpoint().await,
    }
}

/// The update the last check found, kept until it is installed or a later
/// check replaces it. A channel switch forgets it, and a check that started
/// before the switch keeps nothing.
pub struct Pending<T> {
    update: Mutex<Option<T>>,
    switches: AtomicU64,
}

impl<T> Default for Pending<T> {
    fn default() -> Self {
        Self {
            update: Mutex::new(None),
            switches: AtomicU64::new(0),
        }
    }
}

impl<T> Pending<T> {
    fn lock(&self) -> MutexGuard<'_, Option<T>> {
        // A panic while holding the lock leaves the update as it was.
        self.update
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Marks the start of a check, for [`Pending::keep`].
    fn started(&self) -> u64 {
        self.switches.load(Ordering::SeqCst)
    }

    /// Keeps what a check that began at `started` found, or forgets the last
    /// one. Returns false, keeping nothing, when the channel changed since.
    fn keep(&self, started: u64, found: Option<T>) -> bool {
        let mut pending = self.lock();
        if self.switches.load(Ordering::SeqCst) != started {
            return false;
        }
        *pending = found;
        true
    }

    /// Forgets the update the old channel offered.
    fn forget(&self) {
        let mut pending = self.lock();
        self.switches.fetch_add(1, Ordering::SeqCst);
        *pending = None;
    }

    /// Takes the update to install. Refused when there is none.
    fn take(&self) -> Result<T, String> {
        self.lock()
            .take()
            .ok_or_else(|| "There is no update to install. Check for updates again.".into())
    }

    /// Puts back an update whose install failed, so it can be tried again.
    fn put_back(&self, update: T) {
        let mut pending = self.lock();
        if pending.is_none() {
            *pending = Some(update);
        }
    }
}

/// The pending update as the app manages it.
pub type PendingUpdate = Pending<Update>;

fn config_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path().app_config_dir().map_err(|err| err.to_string())
}

/// The channel this copy updates from.
#[tauri::command]
pub fn update_channel(app: AppHandle) -> UpdateChannel {
    config_dir(&app)
        .map(|dir| read_channel(&dir))
        .unwrap_or_default()
}

/// Saves the channel and forgets the update the old one offered. The page
/// checks the new channel straight after.
#[tauri::command]
pub fn set_update_channel(app: AppHandle, channel: UpdateChannel) -> Result<(), String> {
    write_channel(&config_dir(&app)?, channel)
        .map_err(|err| format!("Could not save the update channel: {err}"))?;
    app.state::<PendingUpdate>().forget();
    Ok(())
}

/// Checks the chosen channel for a version newer than this copy and keeps it
/// as the pending update. Returns what it brings, or `None` when this copy is
/// up to date or the channel changed during the check.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let pending = app.state::<PendingUpdate>();
    let started = pending.started();
    let channel = update_channel(app.clone());
    let failed = |err: tauri_plugin_updater::Error| format!("Could not check for updates: {err}");
    let url = Url::parse(&endpoint(channel).await?).map_err(|err| err.to_string())?;
    let update = app
        .updater_builder()
        .endpoints(vec![url])
        .map_err(failed)?
        .build()
        .map_err(failed)?
        .check()
        .await
        .map_err(failed)?;
    let info = update.as_ref().map(info_of);
    Ok(if pending.keep(started, update) {
        info
    } else {
        None
    })
}

/// Downloads and installs the update the last check found, reporting the
/// download's progress on `on_progress`. The page restarts Gimbal on it once
/// this returns; on Windows the installer closes Gimbal itself. A failed
/// install keeps the update pending. A fake update only pretends to download.
#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    on_progress: Channel<InstallProgress>,
) -> Result<(), String> {
    if fake_update_version_now().is_some() {
        fake_install(&on_progress).await;
        return Ok(());
    }
    let pending = app.state::<PendingUpdate>();
    let update = pending.take()?;
    let mut progress = Progress::default();
    let report = |sent: InstallProgress| {
        let _ = on_progress.send(sent);
    };
    report(progress.now());
    let installed = update
        .download_and_install(
            |chunk, length| {
                if let Some(sent) = progress.chunk(chunk as u64, length, Instant::now()) {
                    report(sent);
                }
            },
            || {},
        )
        .await;
    match installed {
        Ok(()) => Ok(()),
        Err(err) => {
            pending.put_back(update);
            Err(format!("The update could not be installed: {err}"))
        }
    }
}

/// Counts the download and decides when to report it: at most every
/// [`PROGRESS_EVERY`], and always when it completes.
#[derive(Default)]
struct Progress {
    downloaded: u64,
    total: Option<u64>,
    sent_at: Option<Instant>,
}

impl Progress {
    fn now(&self) -> InstallProgress {
        InstallProgress {
            downloaded: self.downloaded,
            total: self.total,
        }
    }

    /// Adds `chunk` bytes and returns the progress to report, if it is time.
    fn chunk(&mut self, chunk: u64, total: Option<u64>, at: Instant) -> Option<InstallProgress> {
        self.downloaded += chunk;
        self.total = total;
        let done = total.is_some_and(|total| self.downloaded >= total);
        let due = self
            .sent_at
            .is_none_or(|sent| at.duration_since(sent) >= PROGRESS_EVERY);
        (done || due).then(|| {
            self.sent_at = Some(at);
            self.now()
        })
    }
}

/// The fake download's size, and how long it takes.
const FAKE_DOWNLOAD_BYTES: u64 = 28_400_000;
const FAKE_DOWNLOAD_STEPS: u64 = 40;
const FAKE_STEP: Duration = Duration::from_millis(100);

/// The progress a fake install reports, one entry per step, ending complete.
fn fake_progress(total: u64, steps: u64) -> Vec<InstallProgress> {
    let steps = steps.max(1);
    (0..=steps)
        .map(|step| InstallProgress {
            downloaded: total * step / steps,
            total: Some(total),
        })
        .collect()
}

/// Pretends to download for a few seconds, so the Updates dialog's progress
/// can be seen. Downloads nothing and installs nothing.
async fn fake_install(on_progress: &Channel<InstallProgress>) {
    for sent in fake_progress(FAKE_DOWNLOAD_BYTES, FAKE_DOWNLOAD_STEPS) {
        let _ = on_progress.send(sent);
        let _ = tauri::async_runtime::spawn_blocking(|| std::thread::sleep(FAKE_STEP)).await;
    }
}

/// What the Updates dialog shows about `update`.
fn info_of(update: &Update) -> UpdateInfo {
    let listed = update
        .raw_json
        .get("changes")
        .cloned()
        .and_then(|changes| serde_json::from_value(changes).ok())
        .unwrap_or_default();
    UpdateInfo {
        current: update.current_version.clone(),
        version: update.version.clone(),
        // As `latest.json` has it (RFC 3339), if the updater could read it.
        date: update
            .date
            .and_then(|_| update.raw_json.get("pub_date")?.as_str())
            .map(str::to_string),
        changes: changes_since(
            listed,
            &update.current_version,
            &update.version,
            update.body.as_deref(),
        ),
    }
}

/// Keeps the versions after `current`, up to and including `available`,
/// newest first, with long items shortened. Without a changelog, the
/// update's notes (a Markdown list) stand in.
fn changes_since(
    listed: Vec<Changes>,
    current: &str,
    available: &str,
    notes: Option<&str>,
) -> Vec<Changes> {
    let (Ok(current), Ok(newest)) = (Version::parse(current), Version::parse(available)) else {
        return Vec::new();
    };
    let mut picked: Vec<(Version, Changes)> = listed
        .into_iter()
        .filter_map(|changes| {
            let version = Version::parse(&changes.version).ok()?;
            (version > current && version <= newest).then_some((version, changes))
        })
        .collect();
    picked.sort_by(|a, b| b.0.cmp(&a.0));
    let mut changes: Vec<Changes> = picked.into_iter().map(|(_, changes)| changes).collect();
    if changes.is_empty()
        && let Some(notes) = notes
    {
        let items: Vec<String> = notes
            .lines()
            .filter_map(|line| line.trim().strip_prefix("- "))
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect();
        if !items.is_empty() {
            changes = vec![Changes {
                version: available.to_string(),
                items,
            }];
        }
    }
    for entry in &mut changes {
        for item in &mut entry.items {
            *item = shorten(item);
        }
    }
    changes
}

/// `item`, cut to [`MAX_CHANGE_CHARS`] with an ellipsis when longer.
fn shorten(item: &str) -> String {
    if item.chars().count() <= MAX_CHANGE_CHARS {
        return item.to_string();
    }
    let cut: String = item.chars().take(MAX_CHANGE_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

/// The environment variable that fakes an update in a debug build.
pub const FAKE_UPDATE_VAR: &str = "GIMBAL_FAKE_UPDATE";

/// The version offered when `GIMBAL_FAKE_UPDATE` is `1` rather than a version.
pub const FAKE_UPDATE_VERSION: &str = "99.0.0";

/// The version a fake update offers, from the variable's value: `None` in a
/// release build or when unset or empty, `99.0.0` for `1`, and the value
/// itself otherwise (`GIMBAL_FAKE_UPDATE=0.2.0`).
pub fn fake_update_version(value: Option<&str>, debug: bool) -> Option<String> {
    if !debug {
        return None;
    }
    match value.map(str::trim) {
        None | Some("") => None,
        Some("1") => Some(FAKE_UPDATE_VERSION.into()),
        Some(version) => Some(version.into()),
    }
}

/// The fake update's version, reading `GIMBAL_FAKE_UPDATE` through `lookup`
/// (an environment lookup by name).
fn fake_update_from(lookup: impl Fn(&str) -> Option<String>, debug: bool) -> Option<String> {
    fake_update_version(lookup(FAKE_UPDATE_VAR).as_deref(), debug)
}

/// The fake update's version, or `None` to check for a real one. Always
/// `None` in a release build, whatever the environment says.
fn fake_update_version_now() -> Option<String> {
    fake_update_from(|name| std::env::var(name).ok(), cfg!(debug_assertions))
}

/// A fake update to `version` with a sample of what it brings, offered to
/// `current`.
pub fn fake_update_info(version: String, current: String) -> UpdateInfo {
    UpdateInfo {
        changes: vec![
            Changes {
                version: version.clone(),
                items: vec![
                    "Choose a text size in Settings".into(),
                    "See an update's progress as it downloads".into(),
                ],
            },
            Changes {
                version: "0.0.1".into(),
                items: vec!["Show older changes too".into()],
            },
        ],
        current,
        version,
        date: Some("2026-11-12T09:00:00Z".into()),
    }
}

/// The fake update, or `None` to check for a real one. Always `None` in a
/// release build, whatever the environment says.
#[tauri::command]
pub fn fake_update(app: AppHandle) -> Option<UpdateInfo> {
    fake_update_version_now()
        .map(|version| fake_update_info(version, crate::app_version(app.package_info())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_build_never_fakes_an_update() {
        assert_eq!(fake_update_version(Some("1"), false), None);
        assert_eq!(fake_update_version(Some("0.2.0"), false), None);
    }

    #[test]
    fn unset_or_empty_checks_for_a_real_update() {
        assert_eq!(fake_update_version(None, true), None);
        assert_eq!(fake_update_version(Some(""), true), None);
        assert_eq!(fake_update_version(Some("  "), true), None);
    }

    #[test]
    fn one_offers_the_fake_version_and_anything_else_is_the_version() {
        assert_eq!(
            fake_update_version(Some("1"), true).as_deref(),
            Some(FAKE_UPDATE_VERSION)
        );
        assert_eq!(
            fake_update_version(Some(" 0.2.0 "), true).as_deref(),
            Some("0.2.0")
        );
    }

    /// An environment holding only `name=value`.
    fn env(name: &'static str, value: &'static str) -> impl Fn(&str) -> Option<String> {
        move |asked| (asked == name).then(|| value.to_string())
    }

    #[test]
    fn the_command_reads_gimbal_fake_update() {
        assert_eq!(
            fake_update_from(env("GIMBAL_FAKE_UPDATE", "1"), true).as_deref(),
            Some(FAKE_UPDATE_VERSION)
        );
    }

    #[test]
    fn other_variables_fake_nothing() {
        assert_eq!(fake_update_from(env("RURU_FAKE_UPDATE", "1"), true), None);
        assert_eq!(fake_update_from(|_| None, true), None);
    }

    fn changes(version: &str, items: &[&str]) -> Changes {
        Changes {
            version: version.into(),
            items: items.iter().map(|item| item.to_string()).collect(),
        }
    }

    #[test]
    fn the_changes_are_those_since_this_version_newest_first() {
        let listed = vec![
            changes("0.4.0", &["Too new"]),
            changes("0.2.0", &["Older"]),
            changes("0.3.0", &["Newest"]),
            changes("0.1.0", &["Already have it"]),
            changes("edge", &["Not a version"]),
        ];
        assert_eq!(
            changes_since(listed, "0.1.0", "0.3.0", None),
            vec![changes("0.3.0", &["Newest"]), changes("0.2.0", &["Older"])]
        );
    }

    #[test]
    fn without_a_changelog_the_notes_stand_in() {
        assert_eq!(
            changes_since(
                Vec::new(),
                "0.1.0",
                "0.2.0",
                Some("- Faster\n\n- Smaller\nplain")
            ),
            vec![changes("0.2.0", &["Faster", "Smaller"])]
        );
        assert!(changes_since(Vec::new(), "0.1.0", "0.2.0", Some("plain")).is_empty());
        assert!(changes_since(Vec::new(), "nope", "0.2.0", None).is_empty());
    }

    #[test]
    fn long_changes_are_shortened() {
        let long = "word ".repeat(40);
        let picked = changes_since(
            vec![changes("0.2.0", &[long.as_str()])],
            "0.1.0",
            "0.2.0",
            None,
        );
        let item = &picked[0].items[0];
        assert!(item.ends_with('…'));
        assert!(item.chars().count() <= MAX_CHANGE_CHARS);
        assert_eq!(shorten("short"), "short");
    }

    #[test]
    fn progress_is_reported_now_and_then_and_always_at_the_end() {
        let start = Instant::now();
        let mut progress = Progress::default();
        assert_eq!(
            progress.chunk(10, Some(100), start),
            Some(InstallProgress {
                downloaded: 10,
                total: Some(100)
            })
        );
        assert_eq!(
            progress.chunk(10, Some(100), start + Duration::from_millis(10)),
            None
        );
        assert_eq!(
            progress
                .chunk(10, Some(100), start + PROGRESS_EVERY)
                .map(|sent| sent.downloaded),
            Some(30)
        );
        assert_eq!(
            progress
                .chunk(70, Some(100), start + PROGRESS_EVERY)
                .map(|sent| sent.downloaded),
            Some(100)
        );
    }

    #[test]
    fn a_fake_install_counts_up_to_the_whole_download() {
        let steps = fake_progress(1000, 4);
        assert_eq!(
            steps.iter().map(|step| step.downloaded).collect::<Vec<_>>(),
            vec![0, 250, 500, 750, 1000]
        );
        assert!(steps.iter().all(|step| step.total == Some(1000)));
        assert_eq!(fake_progress(10, 0).len(), 2);
    }

    #[test]
    fn the_fake_update_lists_what_it_brings() {
        let info = fake_update_info("99.0.0".into(), "0.1.0".into());
        assert_eq!(info.version, "99.0.0");
        assert_eq!(info.current, "0.1.0");
        assert_eq!(info.changes[0].version, "99.0.0");
    }

    #[test]
    fn update_info_and_progress_serialise_as_the_page_expects() {
        let info = UpdateInfo {
            current: "0.1.0".into(),
            version: "0.2.0".into(),
            date: None,
            changes: vec![changes("0.2.0", &["Faster"])],
        };
        assert_eq!(
            serde_json::to_value(info).unwrap(),
            serde_json::json!({
                "current": "0.1.0",
                "version": "0.2.0",
                "date": null,
                "changes": [{ "version": "0.2.0", "items": ["Faster"] }]
            })
        );
        assert_eq!(
            serde_json::to_value(InstallProgress {
                downloaded: 5,
                total: None
            })
            .unwrap(),
            serde_json::json!({ "downloaded": 5, "total": null })
        );
    }

    #[test]
    fn a_pending_update_is_installed_once() {
        let pending = Pending::default();
        pending.keep(pending.started(), Some("0.2.0"));
        assert_eq!(pending.take(), Ok("0.2.0"));
        assert!(pending.take().unwrap_err().contains("no update to install"));
    }

    #[test]
    fn a_later_check_replaces_or_forgets_the_pending_update() {
        let pending = Pending::default();
        pending.keep(pending.started(), Some("0.2.0"));
        pending.keep(pending.started(), Some("0.3.0"));
        assert_eq!(pending.take(), Ok("0.3.0"));
        pending.keep(pending.started(), Some("0.3.0"));
        pending.keep(pending.started(), None);
        assert!(pending.take().is_err());
    }

    #[test]
    fn a_failed_install_puts_the_update_back_unless_a_newer_check_ran() {
        let pending = Pending::default();
        pending.put_back("0.2.0");
        assert_eq!(pending.take(), Ok("0.2.0"));
        pending.keep(pending.started(), Some("0.3.0"));
        pending.put_back("0.2.0");
        assert_eq!(pending.take(), Ok("0.3.0"));
    }

    #[test]
    fn a_channel_switch_forgets_the_update_and_drops_a_check_already_running() {
        let pending = Pending::default();
        pending.keep(pending.started(), Some("0.2.0"));
        let running = pending.started();
        pending.forget();
        assert!(pending.take().is_err());
        assert!(!pending.keep(running, Some("0.3.0")));
        assert!(pending.take().is_err());
        assert!(pending.keep(pending.started(), Some("0.4.0")));
        assert_eq!(pending.take(), Ok("0.4.0"));
    }

    #[test]
    fn the_channel_is_stable_until_edge_is_saved() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_channel(dir.path()), UpdateChannel::Stable);
        let nested = dir.path().join("config");
        write_channel(&nested, UpdateChannel::Edge).unwrap();
        assert_eq!(read_channel(&nested), UpdateChannel::Edge);
        write_channel(&nested, UpdateChannel::Stable).unwrap();
        assert_eq!(read_channel(&nested), UpdateChannel::Stable);
    }

    #[test]
    fn an_unreadable_channel_file_is_stable() {
        let dir = tempfile::tempdir().unwrap();
        for text in ["", "not json", r#"{"channel":"nightly"}"#, r#"{}"#] {
            fs::write(dir.path().join(CHANNEL_FILE), text).unwrap();
            assert_eq!(read_channel(dir.path()), UpdateChannel::Stable, "{text}");
        }
    }

    #[test]
    fn the_channel_serialises_as_the_page_expects() {
        assert_eq!(serde_json::to_value(UpdateChannel::Edge).unwrap(), "edge");
        assert_eq!(
            serde_json::to_value(UpdateChannel::Stable).unwrap(),
            "stable"
        );
        assert_eq!(
            serde_json::from_value::<UpdateChannel>("edge".into()).unwrap(),
            UpdateChannel::Edge
        );
    }

    #[test]
    fn stable_reads_the_endpoint_in_tauri_conf() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(
            config["plugins"]["updater"]["endpoints"][0],
            STABLE_ENDPOINT
        );
    }

    #[test]
    fn edge_takes_the_highest_published_version_with_a_manifest() {
        let releases: Vec<GithubRelease> = serde_json::from_str(
            r#"[
                {"tag_name":"v0.9.2", "draft":true, "assets":[{"name":"latest.json"}]},
                {"tag_name":"v0.9.0", "draft":false, "assets":[{"name":"latest.json"}]},
                {"tag_name":"v0.10.0", "draft":false, "assets":[{"name":"latest.json"}]},
                {"tag_name":"v0.11.0", "draft":false, "assets":[{"name":"Gimbal.dmg"}]},
                {"tag_name":"v1.0.0-rc.1", "draft":false, "assets":[{"name":"latest.json"}]},
                {"tag_name":"edge", "draft":false, "assets":[{"name":"latest.json"}]},
                {"tag_name":"v0.7.1"}
            ]"#,
        )
        .unwrap();
        let newest = edge_candidate(&releases).unwrap();
        assert_eq!(newest, Version::new(0, 10, 0));
        assert_eq!(
            release_manifest(&newest),
            "https://github.com/kerwincarpede/gimbal/releases/download/v0.10.0/latest.json"
        );
        assert_eq!(edge_candidate(&[]), None);
    }
}
