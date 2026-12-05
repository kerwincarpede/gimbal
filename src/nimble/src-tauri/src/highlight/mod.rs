use std::sync::{LazyLock, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{
    AppHandle, Emitter, Listener, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod skylight;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as platform;
#[cfg(target_os = "linux")]
mod x11;
#[cfg(target_os = "linux")]
use x11 as platform;

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
mod platform {
    pub(super) fn supported() -> bool {
        false
    }
    pub(super) fn start<R: tauri::Runtime>(_app: tauri::AppHandle<R>) {}
    pub(super) fn stop() {}
}

pub const SETTING: &str = "highlight";
pub const STATE_EVENT: &str = "highlight://state";
pub const LABEL_PREFIX: &str = "highlight-";
pub const MARK_LABEL: &str = "highlight-mark";
const SEPARATE_MARK: bool = cfg!(target_os = "macos");
pub const MARK_MARGIN: f64 = 64.0;

pub const MAX_WIDTH: u8 = 12;
pub const MIN_OPACITY: u8 = 10;
pub const MAX_ROUNDNESS: u8 = 24;
pub const MAX_DIM: u8 = 60;

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    #[default]
    Frame,
    Aura,
    Corners,
    Tag,
    None,
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Placement {
    #[default]
    Outside,
    Inside,
    Center,
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Motion {
    #[default]
    Jump,
    Glide,
    Flash,
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Auto {
    #[default]
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum Roundness {
    Auto(Auto),
    Pixels(u8),
}

impl Default for Roundness {
    fn default() -> Self {
        Self::Auto(Auto::Auto)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct HighlightSettings {
    pub enabled: bool,
    pub mark: Mark,
    pub color: String,
    pub blend: u8,
    pub width: u8,
    pub opacity: u8,
    pub roundness: Roundness,
    pub placement: Placement,
    pub dim_others: u8,
    pub motion: Motion,
    pub signals: bool,
    pub hide_in_full_screen: bool,
    pub hide_while_moving: bool,
    pub ignore: Vec<String>,
    pub presets: Vec<Value>,
    pub custom: Option<Value>,
}

impl Default for HighlightSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            mark: Mark::Frame,
            color: "accent".into(),
            blend: 0,
            width: 2,
            opacity: 100,
            roundness: Roundness::Pixels(16),
            placement: Placement::Outside,
            dim_others: 0,
            motion: Motion::Jump,
            signals: true,
            hide_in_full_screen: true,
            hide_while_moving: false,
            ignore: Vec::new(),
            presets: Vec::new(),
            custom: None,
        }
    }
}

impl HighlightSettings {
    pub fn clamped(self) -> Self {
        let color = self.color.trim().to_ascii_lowercase();
        let color = if matches!(color.as_str(), "accent" | "system" | "desk")
            || crate::manager::desk_config::is_hex_color(&color)
        {
            color
        } else {
            "accent".into()
        };
        Self {
            color,
            blend: self.blend.min(100),
            width: self.width.clamp(1, MAX_WIDTH),
            opacity: self.opacity.clamp(MIN_OPACITY, 100),
            roundness: match self.roundness {
                Roundness::Pixels(px) => Roundness::Pixels(px.min(MAX_ROUNDNESS)),
                auto => auto,
            },
            dim_others: self.dim_others.min(MAX_DIM),
            ..self
        }
    }

    pub fn ignores(&self, app: &str) -> bool {
        !app.is_empty()
            && self
                .ignore
                .iter()
                .any(|i| i.trim().eq_ignore_ascii_case(app))
    }

    pub fn from_value(value: Option<Value>) -> Self {
        value
            .and_then(|value| serde_json::from_value::<Self>(value).ok())
            .unwrap_or_default()
            .clamped()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Focused {
    pub rect: Rect,
    pub app: String,
    pub title: String,
    pub full_screen: bool,
    pub pid: u32,
    pub window: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Context {
    pub paused: bool,
    pub desk_color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HighlightState {
    pub visible: bool,
    pub rect: Option<Rect>,
    pub settings: HighlightSettings,
    pub desk_color: Option<String>,
    pub signal: Option<&'static str>,
    pub solid: bool,
    pub dim: bool,
    pub moving: bool,
    pub mark: bool,
    pub fill: Option<f64>,
    pub label: String,
    pub serial: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Display {
    area: Rect,
    css: f64,
}

impl Display {
    fn holds(&self, rect: Rect) -> bool {
        let (cx, cy) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        cx >= self.area.x
            && cx < self.area.x + self.area.width
            && cy >= self.area.y
            && cy < self.area.y + self.area.height
    }

    fn overlaps(&self, rect: Rect) -> bool {
        rect.x < self.area.x + self.area.width
            && rect.x + rect.width > self.area.x
            && rect.y < self.area.y + self.area.height
            && rect.y + rect.height > self.area.y
    }
}

#[derive(Default)]
struct Inner {
    settings: HighlightSettings,
    focused: Option<Focused>,
    context: Context,
    moving: bool,
    overview: bool,
    leader: bool,
    serial: u64,
    running: bool,
    native: bool,
    overlays: Vec<(String, Display)>,
    sent: Vec<(String, HighlightState)>,
    mark_frame: Option<(Option<Rect>, u64)>,
    native_window: Option<u64>,
    #[cfg(target_os = "macos")]
    layout: LayoutTransition,
}

#[cfg(target_os = "macos")]
#[derive(Default)]
struct LayoutTransition {
    active: usize,
    generation: u64,
    hidden: bool,
}

#[cfg(target_os = "macos")]
impl LayoutTransition {
    fn begin(&mut self) -> bool {
        self.active += 1;
        self.generation += 1;
        !std::mem::replace(&mut self.hidden, true)
    }

    fn ready(&self) -> Option<u64> {
        (self.hidden && self.active == 0).then_some(self.generation)
    }

    fn end(&mut self) {
        self.active -= 1;
    }
}

#[cfg(target_os = "macos")]
pub struct LayoutChange {
    _private: (),
}

#[cfg(target_os = "macos")]
impl Drop for LayoutChange {
    fn drop(&mut self) {
        lock().layout.end();
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn begin_layout_change<R: Runtime>(app: &AppHandle<R>) -> LayoutChange {
    let first = lock().layout.begin();
    if first {
        publish(app);
    }
    LayoutChange { _private: () }
}

#[cfg(target_os = "macos")]
fn layout_refresh() -> Option<u64> {
    lock().layout.ready()
}

#[cfg(target_os = "macos")]
fn resume_layout<R: Runtime>(
    app: &AppHandle<R>,
    generation: u64,
    focused: Option<Focused>,
) -> bool {
    if !take_after_layout(
        &mut lock(),
        generation,
        focused,
        crate::manager::highlight_context,
    ) {
        return false;
    }
    publish(app);
    true
}

#[cfg(target_os = "macos")]
fn take_after_layout(
    inner: &mut Inner,
    generation: u64,
    focused: Option<Focused>,
    context: impl Fn(u64) -> Option<Context>,
) -> bool {
    if inner.layout.ready() != Some(generation) {
        return false;
    }
    let native = inner.native_window.take();
    take(inner, focused, context);
    inner.native_window = native;
    inner.layout.hidden = false;
    true
}

static STATE: LazyLock<Mutex<Inner>> = LazyLock::new(Mutex::default);

fn lock() -> MutexGuard<'static, Inner> {
    STATE.lock().unwrap_or_else(|p| p.into_inner())
}

const HELPER_TITLES: [&str; 2] = ["Nimble leader", OVERLAY_TITLE];
const OVERLAY_TITLE: &str = "Nimble focus";

fn helper(focused: &Focused) -> bool {
    focused.pid == std::process::id() && HELPER_TITLES.contains(&focused.title.as_str())
}

fn shows(settings: &HighlightSettings, focused: Option<&Focused>) -> bool {
    let Some(focused) = focused else {
        return false;
    };
    settings.enabled
        && !helper(focused)
        && !(settings.hide_in_full_screen && focused.full_screen)
        && !settings.ignores(&focused.app)
        && focused.rect.width > 0.0
        && focused.rect.height > 0.0
}

fn signal(settings: &HighlightSettings, leader: bool, paused: bool) -> Option<&'static str> {
    if !settings.signals {
        None
    } else if leader {
        Some("leader")
    } else if paused {
        Some("paused")
    } else {
        None
    }
}

fn relative(rect: Rect, display: Display) -> Rect {
    Rect {
        x: (rect.x - display.area.x) * display.css,
        y: (rect.y - display.area.y) * display.css,
        width: rect.width * display.css,
        height: rect.height * display.css,
    }
}

fn marked(inner: &Inner) -> bool {
    #[cfg(target_os = "macos")]
    if inner.layout.hidden {
        return false;
    }
    let signal = signal(&inner.settings, inner.leader, inner.context.paused);
    let native = inner.native && signal.is_none();
    !native
        && !inner.overview
        && !(inner.settings.hide_while_moving && inner.moving)
        && shows(&inner.settings, inner.focused.as_ref())
}

fn state_for(inner: &Inner, display: Display) -> HighlightState {
    state_on(inner, display, !SEPARATE_MARK)
}

fn state_on(inner: &Inner, display: Display, mark: bool) -> HighlightState {
    let signal = signal(&inner.settings, inner.leader, inner.context.paused);
    let visible = marked(inner);
    let dim = inner.settings.dim_others > 0;
    let rect = inner
        .focused
        .as_ref()
        .filter(|f| visible && (mark || dim) && (display.holds(f.rect) || display.overlaps(f.rect)))
        .map(|f| relative(f.rect, display));
    HighlightState {
        visible: visible && ((mark && rect.is_some()) || dim),
        rect,
        settings: HighlightSettings {
            presets: Vec::new(),
            custom: None,
            ignore: Vec::new(),
            ..inner.settings.clone()
        },
        desk_color: inner.context.desk_color.clone(),
        signal,
        solid: solid(),
        dim,
        moving: inner.moving,
        mark,
        fill: None,
        label: String::new(),
        serial: inner.serial,
    }
}

fn mark_state(inner: &Inner) -> HighlightState {
    HighlightState {
        visible: marked(inner),
        rect: None,
        dim: false,
        solid: false,
        mark: true,
        fill: Some(MARK_MARGIN),
        ..state_on(inner, Display::default(), false)
    }
}

fn mark_frame(inner: &Inner) -> Option<Rect> {
    let focused = inner.focused.as_ref().filter(|_| marked(inner))?;
    Some(around(focused.rect))
}

fn around(rect: Rect) -> Rect {
    Rect {
        x: rect.x - MARK_MARGIN,
        y: rect.y - MARK_MARGIN,
        width: rect.width + MARK_MARGIN * 2.0,
        height: rect.height + MARK_MARGIN * 2.0,
    }
}

#[cfg(target_os = "macos")]
fn moved_natively<R: Runtime>(app: &AppHandle<R>, window: u64, rect: Rect) {
    {
        let mut inner = lock();
        let Some(focused) = inner.focused.as_mut().filter(|f| f.window == window) else {
            return;
        };
        if focused.rect == rect {
            return;
        }
        focused.rect = rect;
        inner.moving = true;
    }
    publish(app);
}

#[cfg(target_os = "macos")]
fn native_window(window: Option<u64>) {
    lock().native_window = window;
}

#[cfg(target_os = "linux")]
fn solid() -> bool {
    !x11::composited()
}

#[cfg(not(target_os = "linux"))]
fn solid() -> bool {
    false
}

fn publish<R: Runtime>(app: &AppHandle<R>) {
    let (states, placement) = {
        let mut inner = lock();
        let mut states: Vec<(String, HighlightState)> = inner
            .overlays
            .iter()
            .map(|(label, display)| (label.clone(), state_for(&inner, *display)))
            .collect();
        if SEPARATE_MARK {
            states.push((MARK_LABEL.into(), mark_state(&inner)));
        }
        for (label, state) in &mut states {
            state.label = label.clone();
        }
        states.retain(|(label, state)| {
            !inner
                .sent
                .iter()
                .any(|(sent, before)| sent == label && before == state)
        });
        for (label, state) in &states {
            match inner.sent.iter_mut().find(|(sent, _)| sent == label) {
                Some((_, before)) => *before = state.clone(),
                None => inner.sent.push((label.clone(), state.clone())),
            }
        }
        let frame = mark_frame(&inner);
        let placement = (SEPARATE_MARK
            && inner.mark_frame.map(|(before, _)| before) != Some(frame))
        .then(|| {
            let glide = inner.settings.motion == Motion::Glide
                && !inner.moving
                && inner
                    .mark_frame
                    .is_some_and(|(before, serial)| before.is_some() && serial != inner.serial);
            inner.mark_frame = Some((frame, inner.serial));
            (frame, glide, inner.serial)
        });
        (states, placement)
    };
    #[cfg(target_os = "macos")]
    if let Some((frame, glide, serial)) = placement
        && let Some(window) = app.get_webview_window(MARK_LABEL)
    {
        let place = move || {
            if lock().mark_frame == Some((frame, serial)) {
                macos::place_mark(&window, frame, glide);
            }
        };
        if macos::on_main_thread() {
            place();
        } else {
            let _ = app.run_on_main_thread(place);
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = placement;
    for (label, state) in states {
        if let Some(window) = app.get_webview_window(&label) {
            #[cfg(target_os = "linux")]
            if state.solid {
                x11::shape_overlay(&window, &state);
            }
            let _ = window.emit_to(label.as_str(), STATE_EVENT, &state);
        }
    }
}

pub fn report<R: Runtime>(app: &AppHandle<R>, focused: Option<Focused>) {
    {
        let mut inner = lock();
        if !take(&mut inner, focused, crate::manager::highlight_context) {
            return;
        }
    }
    publish(app);
}

fn take(
    inner: &mut Inner,
    focused: Option<Focused>,
    context: impl Fn(u64) -> Option<Context>,
) -> bool {
    if inner.leader
        && focused
            .as_ref()
            .is_some_and(|f| f.pid == std::process::id())
    {
        return false;
    }
    let changed = inner.focused.as_ref().map(|f| f.window) != focused.as_ref().map(|f| f.window);
    if changed {
        inner.serial += 1;
    }
    let mut focused = focused;
    if !changed
        && let (Some(next), Some(before)) = (focused.as_mut(), inner.focused.as_ref())
        && inner.native_window == Some(next.window)
    {
        next.rect = before.rect;
    }
    match focused.as_ref() {
        Some(f) => match context(f.window) {
            Some(found) => inner.context = found,
            None if changed => inner.context.desk_color = None,
            None => {}
        },
        None => inner.context.desk_color = None,
    }
    inner.focused = focused;
    true
}

fn refresh_context(inner: &mut Inner, context: impl Fn(u64) -> Option<Context>) -> bool {
    let Some(window) = inner.focused.as_ref().map(|f| f.window) else {
        return false;
    };
    match context(window) {
        Some(found) if found != inner.context => {
            inner.context = found;
            true
        }
        _ => false,
    }
}

pub fn report_drag<R: Runtime>(app: &AppHandle<R>, dragging: bool) {
    {
        let mut inner = lock();
        if inner.moving == dragging {
            return;
        }
        inner.moving = dragging;
    }
    publish(app);
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn report_overview<R: Runtime>(app: &AppHandle<R>, open: bool) {
    {
        let mut inner = lock();
        if inner.overview == open {
            return;
        }
        inner.overview = open;
    }
    publish(app);
}

pub fn report_leader<R: Runtime>(app: &AppHandle<R>, open: bool) {
    {
        let mut inner = lock();
        if inner.leader == open || !inner.running {
            inner.leader = open;
            return;
        }
        inner.leader = open;
    }
    publish(app);
}

pub fn current_settings<R: Runtime>(_app: &AppHandle<R>) -> HighlightSettings {
    lock().settings.clone()
}

pub fn native_border<R: Runtime>(_app: &AppHandle<R>, focused: &Focused) -> Option<u32> {
    native_for(&lock(), focused)
}

fn native_for(inner: &Inner, focused: &Focused) -> Option<u32> {
    let quiet = signal(&inner.settings, inner.leader, inner.context.paused).is_none();
    if quiet && shows(&inner.settings, Some(focused)) {
        native_color(&inner.settings)
    } else {
        None
    }
}

pub fn report_native(native: bool) {
    lock().native = native;
}

fn native_color(settings: &HighlightSettings) -> Option<u32> {
    if !(settings.enabled
        && settings.mark == Mark::Frame
        && settings.width == 1
        && settings.opacity == 100
        && settings.blend == 0
        && settings.dim_others == 0)
    {
        return None;
    }
    let hex = settings.color.strip_prefix('#')?;
    let rgb = u32::from_str_radix(hex, 16).ok()?;
    let (r, g, b) = ((rgb >> 16) & 0xff, (rgb >> 8) & 0xff, rgb & 0xff);
    Some((b << 16) | (g << 8) | r)
}

fn apply<R: Runtime>(app: &AppHandle<R>) {
    let settings =
        HighlightSettings::from_value(app.state::<crate::runtime::RuntimeState>().setting(SETTING));
    let enabled = settings.enabled && platform::supported();
    let was = {
        let mut inner = lock();
        let was = inner.running;
        inner.settings = settings;
        inner.running = enabled;
        was
    };
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        sync_windows(&handle, enabled);
        if enabled {
            platform::start(handle.clone());
        } else if was {
            platform::stop();
            lock().focused = None;
        }
        publish(&handle);
    });
}

fn sync_windows<R: Runtime>(app: &AppHandle<R>, enabled: bool) {
    let monitors = if enabled {
        app.available_monitors().unwrap_or_default()
    } else {
        Vec::new()
    };
    let displays: Vec<(
        Display,
        tauri::PhysicalPosition<i32>,
        tauri::PhysicalSize<u32>,
    )> = monitors
        .iter()
        .map(|monitor| {
            let (position, size) = (*monitor.position(), *monitor.size());
            let display = display_in_desktop_units(
                (position.x, position.y, size.width, size.height),
                monitor.scale_factor(),
            );
            (display, position, size)
        })
        .collect();
    let mut overlays = Vec::new();
    for (index, (display, position, size)) in displays.iter().enumerate() {
        let label = format!("{LABEL_PREFIX}{index}");
        let window = match app.get_webview_window(&label) {
            Some(window) => {
                if !window.is_visible().unwrap_or(true) {
                    let _ = window.show();
                }
                Some(window)
            }
            None => create_overlay(app, &label),
        };
        if let Some(window) = window {
            place(&window, display, *position, *size);
            overlays.push((label, *display));
        }
    }
    let mark = SEPARATE_MARK && enabled;
    if mark && app.get_webview_window(MARK_LABEL).is_none() {
        create_overlay(app, MARK_LABEL);
    }
    for (label, window) in app.webview_windows() {
        let kept = overlays.iter().any(|(l, _)| *l == label) || (mark && label == MARK_LABEL);
        if label.starts_with(LABEL_PREFIX) && !kept {
            retire(&window);
        }
    }
    let mut inner = lock();
    inner.overlays = overlays;
    inner.sent.clear();
    inner.mark_frame = None;
}

fn retire<R: Runtime>(window: &WebviewWindow<R>) {
    if cfg!(target_os = "macos") {
        let _ = window.hide();
    } else {
        let _ = window.destroy();
    }
}

fn place<R: Runtime>(
    window: &WebviewWindow<R>,
    display: &Display,
    position: tauri::PhysicalPosition<i32>,
    size: tauri::PhysicalSize<u32>,
) {
    if cfg!(target_os = "macos") {
        let area = display.area;
        let _ = window.set_position(tauri::LogicalPosition::new(area.x, area.y));
        let _ = window.set_size(tauri::LogicalSize::new(area.width, area.height));
    } else {
        let _ = window.set_position(position);
        let _ = window.set_size(size);
    }
}

fn display_in_desktop_units(physical: (i32, i32, u32, u32), scale: f64) -> Display {
    let (x, y, width, height) = physical;
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let area = Rect {
        x: f64::from(x),
        y: f64::from(y),
        width: f64::from(width),
        height: f64::from(height),
    };
    if cfg!(target_os = "macos") {
        Display {
            area: Rect {
                x: area.x / scale,
                y: area.y / scale,
                width: area.width / scale,
                height: area.height / scale,
            },
            css: 1.0,
        }
    } else {
        Display {
            area,
            css: 1.0 / scale,
        }
    }
}

fn monitor_key<R: Runtime>(app: &AppHandle<R>) -> Vec<(i32, i32, u32, u32, u64)> {
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let (p, s) = (m.position(), m.size());
            (p.x, p.y, s.width, s.height, m.scale_factor().to_bits())
        })
        .collect()
}

const REFRESH: std::time::Duration = std::time::Duration::from_millis(400);

fn watch<R: Runtime>(app: AppHandle<R>) {
    std::thread::spawn(move || {
        let mut monitors = monitor_key(&app);
        loop {
            std::thread::sleep(REFRESH);
            if !lock().running {
                monitors.clear();
                continue;
            }
            let now = monitor_key(&app);
            if now != monitors {
                monitors = now;
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    let running = lock().running;
                    sync_windows(&handle, running);
                    publish(&handle);
                });
            }
            if refresh_context(&mut lock(), crate::manager::highlight_context) {
                publish(&app);
            }
        }
    });
}

fn create_overlay<R: Runtime>(app: &AppHandle<R>, label: &str) -> Option<WebviewWindow<R>> {
    create_panel(app, label, "highlight")
}

pub(crate) fn create_panel<R: Runtime>(
    app: &AppHandle<R>,
    label: &str,
    window: &str,
) -> Option<WebviewWindow<R>> {
    let window = WebviewWindowBuilder::new(
        app,
        label,
        WebviewUrl::App(format!("index.html?window={window}&label={label}").into()),
    )
    .title(OVERLAY_TITLE)
    .transparent(true)
    .decorations(false)
    .shadow(false)
    .resizable(false)
    .always_on_top(true)
    .visible_on_all_workspaces(true)
    .skip_taskbar(true)
    .focused(false)
    .focusable(false)
    .visible(false)
    .build()
    .ok()?;
    let _ = window.set_ignore_cursor_events(true);
    #[cfg(target_os = "macos")]
    crate::leader::panel::convert_click_through(&window);
    let _ = window.show();
    Some(window)
}

pub fn start<R: Runtime>(app: &AppHandle<R>) {
    apply(app);
    watch(app.clone());
    let handle = app.clone();
    app.listen_any(crate::runtime::CONFIG_CHANGED_EVENT, move |_| {
        apply(&handle)
    });
}

pub fn stop() {
    platform::stop();
}

fn compositor() -> Option<&'static str> {
    compositor_from(
        |name| std::env::var_os(name).is_some(),
        std::env::var("XDG_CURRENT_DESKTOP").ok(),
    )
}

fn compositor_from(set: impl Fn(&str) -> bool, desktop: Option<String>) -> Option<&'static str> {
    let desktop = desktop.unwrap_or_default().to_ascii_lowercase();
    if set("HYPRLAND_INSTANCE_SIGNATURE") || desktop.contains("hyprland") {
        Some("hyprland")
    } else if set("SWAYSOCK") || desktop.contains("sway") {
        Some("sway")
    } else if set("NIRI_SOCKET") || desktop.contains("niri") {
        Some("niri")
    } else {
        Some("other")
    }
}

fn wayland() -> bool {
    cfg!(target_os = "linux")
        && (std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland"))
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HighlightRequest {
    Support,
    State,
}

#[tauri::command]
pub fn highlight_request<R: Runtime>(
    window: WebviewWindow<R>,
    request: HighlightRequest,
) -> Result<Value, String> {
    match request {
        HighlightRequest::Support => {
            let backend = if wayland() {
                "wayland"
            } else if !platform::supported() {
                "none"
            } else if cfg!(target_os = "macos") {
                "macos"
            } else if cfg!(target_os = "windows") {
                "windows"
            } else {
                "x11"
            };
            Ok(json!({
                "backend": backend,
                "compositor": if backend == "wayland" { compositor() } else { None },
                "composited": !solid(),
            }))
        }
        HighlightRequest::State => {
            let inner = lock();
            if window.label() == MARK_LABEL {
                let state = HighlightState {
                    label: MARK_LABEL.into(),
                    ..mark_state(&inner)
                };
                return serde_json::to_value(state).map_err(|e| e.to_string());
            }
            let display = inner
                .overlays
                .iter()
                .find(|(label, _)| label == window.label())
                .map(|(_, display)| *display)
                .unwrap_or_default();
            serde_json::to_value(state_for(&inner, display)).map_err(|e| e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_for(inner: &Inner, display: Display) -> HighlightState {
        state_on(inner, display, true)
    }

    #[test]
    fn the_mark_can_hide_while_its_window_moves() {
        let mut inner = Inner {
            settings: on(),
            focused: Some(window(100.0)),
            moving: true,
            ..Inner::default()
        };
        assert!(marked(&inner));
        inner.settings.hide_while_moving = true;
        assert!(!marked(&inner));
        assert!(!state_for(&inner, screen(0.0, 1.0)).visible);
        assert_eq!(mark_frame(&inner), None);
        inner.moving = false;
        assert!(marked(&inner));
        let value = serde_json::to_value(HighlightSettings::default()).unwrap();
        assert_eq!(value["hideWhileMoving"], json!(false));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_mark_waits_for_the_last_layout_change_and_a_fresh_frame() {
        let mut inner = Inner {
            settings: on(),
            focused: Some(window(100.0)),
            ..Inner::default()
        };
        inner.native_window = inner.focused.as_ref().map(|window| window.window);
        let context = |_| Some(Context::default());
        assert!(marked(&inner));
        assert!(inner.layout.begin());
        assert!(!inner.layout.begin());
        inner.layout.end();
        assert!(inner.layout.ready().is_none());
        assert!(!marked(&inner));
        inner.layout.end();
        let earlier = inner.layout.ready().unwrap();
        assert!(!inner.layout.begin());
        assert!(!take_after_layout(
            &mut inner,
            earlier,
            Some(window(150.0)),
            context
        ));
        inner.layout.end();
        assert!(!take_after_layout(
            &mut inner,
            earlier,
            Some(window(150.0)),
            context
        ));
        assert_eq!(mark_frame(&inner), None);

        let latest = inner.layout.ready().unwrap();
        let settled = window(200.0);
        assert!(take_after_layout(
            &mut inner,
            latest,
            Some(settled.clone()),
            context
        ));
        assert_eq!(mark_frame(&inner), Some(around(settled.rect)));
        assert_eq!(inner.native_window, Some(settled.window));
    }

    #[test]
    fn the_window_server_s_frame_wins_over_a_late_accessibility_one() {
        let mut inner = Inner {
            settings: on(),
            ..Inner::default()
        };
        let none = |_| Some(Context::default());
        assert!(take(&mut inner, Some(window(100.0)), none));
        inner.native_window = Some(7);
        inner.focused.as_mut().unwrap().rect.x = 400.0;
        take(&mut inner, Some(window(120.0)), none);
        assert_eq!(inner.focused.as_ref().unwrap().rect.x, 400.0);
        let other = Focused {
            window: 8,
            ..window(50.0)
        };
        take(&mut inner, Some(other), none);
        assert_eq!(inner.focused.as_ref().unwrap().rect.x, 50.0);
        inner.native_window = None;
        take(
            &mut inner,
            Some(Focused {
                window: 8,
                ..window(60.0)
            }),
            none,
        );
        assert_eq!(inner.focused.as_ref().unwrap().rect.x, 60.0);
    }

    #[test]
    fn where_the_mark_has_its_own_window_the_display_overlays_only_dim() {
        let mut inner = Inner {
            settings: on(),
            focused: Some(window(100.0)),
            serial: 4,
            ..Inner::default()
        };
        let overlay = state_on(&inner, screen(0.0, 1.0), false);
        assert!(!overlay.visible && !overlay.mark && overlay.rect.is_none());
        let mark = mark_state(&inner);
        assert!(mark.visible && mark.mark && !mark.dim);
        assert_eq!(mark.fill, Some(MARK_MARGIN));
        assert_eq!(mark.serial, 4);
        assert_eq!(
            mark_frame(&inner),
            Some(Rect {
                x: 100.0 - MARK_MARGIN,
                y: 40.0 - MARK_MARGIN,
                width: 800.0 + MARK_MARGIN * 2.0,
                height: 600.0 + MARK_MARGIN * 2.0,
            })
        );
        inner.settings.dim_others = 30;
        let dimming = state_on(&inner, screen(0.0, 1.0), false);
        assert!(dimming.visible && dimming.dim && dimming.rect.is_some());
        inner.overview = true;
        assert!(!mark_state(&inner).visible);
        assert_eq!(mark_frame(&inner), None);
    }

    fn window(x: f64) -> Focused {
        Focused {
            rect: Rect {
                x,
                y: 40.0,
                width: 800.0,
                height: 600.0,
            },
            app: "com.apple.Safari".into(),
            title: "Safari".into(),
            full_screen: false,
            pid: 1,
            window: 7,
        }
    }

    fn on() -> HighlightSettings {
        HighlightSettings {
            enabled: true,
            ..HighlightSettings::default()
        }
    }

    #[test]
    fn missing_keys_take_the_frame_preset_and_off() {
        let settings = HighlightSettings::from_value(Some(json!({})));
        assert_eq!(settings, HighlightSettings::default());
        assert!(!settings.enabled);
        assert_eq!(settings.mark, Mark::Frame);
        assert_eq!(settings.width, 2);
        assert_eq!(settings.roundness, Roundness::Pixels(16));
        assert!(settings.signals && settings.hide_in_full_screen);
        let value = serde_json::to_value(&settings).unwrap();
        assert_eq!(value["roundness"], json!(16));
        assert_eq!(
            HighlightSettings::from_value(Some(json!({"roundness": "auto"}))).roundness,
            Roundness::Auto(Auto::Auto)
        );
        assert_eq!(value["dimOthers"], json!(0));
        assert_eq!(value["hideInFullScreen"], json!(true));
    }

    #[test]
    fn every_key_reads_and_comes_into_range() {
        let settings = HighlightSettings::from_value(Some(json!({
            "enabled": true, "mark": "corners", "color": "#AABBCC", "blend": 250,
            "width": 30, "opacity": 2, "roundness": 90, "placement": "inside",
            "dimOthers": 99, "motion": "flash", "signals": false,
            "hideInFullScreen": false, "ignore": ["com.apple.Finder"]
        })));
        assert_eq!(settings.mark, Mark::Corners);
        assert_eq!(settings.color, "#aabbcc");
        assert_eq!(settings.blend, 100);
        assert_eq!(settings.width, MAX_WIDTH);
        assert_eq!(settings.opacity, MIN_OPACITY);
        assert_eq!(settings.roundness, Roundness::Pixels(MAX_ROUNDNESS));
        assert_eq!(settings.placement, Placement::Inside);
        assert_eq!(settings.dim_others, MAX_DIM);
        assert_eq!(settings.motion, Motion::Flash);
        assert!(!settings.signals && !settings.hide_in_full_screen);
        assert!(settings.ignores("com.apple.finder"));
        let bad = HighlightSettings::from_value(Some(json!({"color": "red", "enabled": true})));
        assert_eq!(bad.color, "accent");
        assert_eq!(
            HighlightSettings::from_value(Some(json!({"mark": "neon"}))),
            HighlightSettings::default()
        );
    }

    #[test]
    fn the_mark_hides_in_full_screen_for_ignored_apps_and_nimble() {
        let settings = on();
        assert!(shows(&settings, Some(&window(0.0))));
        assert!(!shows(&settings, None));
        assert!(!shows(&HighlightSettings::default(), Some(&window(0.0))));
        let full = Focused {
            full_screen: true,
            ..window(0.0)
        };
        assert!(!shows(&settings, Some(&full)));
        let kept = HighlightSettings {
            hide_in_full_screen: false,
            ..on()
        };
        assert!(shows(&kept, Some(&full)));
        let ignoring = HighlightSettings {
            ignore: vec!["COM.APPLE.SAFARI".into()],
            ..on()
        };
        assert!(!shows(&ignoring, Some(&window(0.0))));
        let own = Focused {
            pid: std::process::id(),
            title: "Nimble".into(),
            ..window(0.0)
        };
        assert!(shows(&settings, Some(&own)));
        for title in ["Nimble leader", "Nimble focus"] {
            let helper = Focused {
                title: title.into(),
                ..own.clone()
            };
            assert!(!shows(&settings, Some(&helper)), "{title}");
        }
        let other = Focused {
            title: "Nimble leader".into(),
            ..window(0.0)
        };
        assert!(shows(&settings, Some(&other)));
    }

    #[test]
    fn a_leader_menu_wins_over_a_pause_and_signals_can_be_off() {
        let settings = on();
        assert_eq!(signal(&settings, true, true), Some("leader"));
        assert_eq!(signal(&settings, false, true), Some("paused"));
        assert_eq!(signal(&settings, false, false), None);
        let quiet = HighlightSettings {
            signals: false,
            ..on()
        };
        assert_eq!(signal(&quiet, true, true), None);
    }

    #[test]
    fn each_overlay_gets_the_window_in_its_own_space() {
        let inner = Inner {
            settings: on(),
            focused: Some(window(1940.0)),
            serial: 3,
            ..Inner::default()
        };
        let display = screen(1920.0, 1.0);
        let state = state_for(&inner, display);
        assert!(state.visible);
        assert_eq!(state.rect.unwrap().x, 20.0);
        assert_eq!(state.rect.unwrap().y, 40.0);
        assert_eq!(state.serial, 3);
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json["deskColor"], Value::Null);
        assert_eq!(json["signal"], Value::Null);
        let moving = state_for(
            &Inner {
                moving: true,
                ..Inner {
                    settings: on(),
                    focused: Some(window(1990.0)),
                    ..Inner::default()
                }
            },
            display,
        );
        assert!(moving.visible && moving.moving);
        assert_eq!(moving.rect.unwrap().x, 70.0);
        let hidden = state_for(
            &Inner {
                overview: true,
                ..inner
            },
            display,
        );
        assert!(!hidden.visible && hidden.rect.is_none());
    }

    #[test]
    fn presets_belong_to_focus_and_never_spoil_the_settings() {
        let settings = HighlightSettings::from_value(Some(json!({
            "enabled": true,
            "width": 3,
            "presets": [{"name": "Mine", "mark": "neon"}, "broken"],
            "custom": {"mark": "aura"}
        })));
        assert!(settings.enabled);
        assert_eq!(settings.width, 3);
        assert_eq!(settings.presets.len(), 2);
        let inner = Inner {
            settings,
            focused: Some(window(0.0)),
            ..Inner::default()
        };
        let state = state_for(&inner, screen(0.0, 1.0));
        assert!(state.settings.presets.is_empty() && state.settings.custom.is_none());
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json["settings"]["width"], json!(3));
        assert_eq!(json["moving"], json!(false));
    }

    fn screen(x: f64, css: f64) -> Display {
        Display {
            area: Rect {
                x,
                y: 0.0,
                width: 1920.0,
                height: 1080.0,
            },
            css,
        }
    }

    #[test]
    fn other_displays_dim_all_over_and_draw_no_mark() {
        let spotlight = HighlightSettings {
            dim_others: 45,
            ..on()
        };
        let inner = Inner {
            settings: spotlight,
            focused: Some(window(2600.0)),
            ..Inner::default()
        };
        let first = state_for(&inner, screen(0.0, 1.0));
        assert!(first.visible && first.dim && first.rect.is_none());
        let plain = Inner {
            settings: on(),
            focused: Some(window(2600.0)),
            ..Inner::default()
        };
        assert!(!state_for(&plain, screen(0.0, 1.0)).visible);
    }

    #[test]
    fn mixed_scales_share_one_space_and_convert_per_display() {
        let inner = Inner {
            settings: on(),
            focused: Some(window(2000.0)),
            ..Inner::default()
        };
        assert!(state_for(&inner, screen(0.0, 1.0)).rect.is_none());
        let second = state_for(&inner, screen(1920.0, 1.0 / 1.5));
        let rect = second.rect.unwrap();
        assert!((rect.x - 80.0 / 1.5).abs() < 1e-9);
        assert!((rect.width - 800.0 / 1.5).abs() < 1e-9);
        let display = display_in_desktop_units((1920, 0, 2880, 1620), 1.5);
        if cfg!(target_os = "macos") {
            assert_eq!(display.area.x, 1280.0);
            assert_eq!(display.css, 1.0);
        } else {
            assert_eq!(display.area.x, 1920.0);
            assert!((display.css - 1.0 / 1.5).abs() < 1e-9);
        }
    }

    #[test]
    fn an_open_leader_menu_keeps_the_mark_on_the_window_it_opened_over() {
        let mut inner = Inner {
            settings: on(),
            ..Inner::default()
        };
        let none = |_| Some(Context::default());
        assert!(take(&mut inner, Some(window(0.0)), none));
        inner.leader = true;
        let own = Focused {
            pid: std::process::id(),
            title: "Nimble leader".into(),
            window: 99,
            ..window(0.0)
        };
        assert!(!take(&mut inner, Some(own.clone()), none));
        assert_eq!(inner.focused.as_ref().unwrap().window, 7);
        let state = state_for(&inner, screen(0.0, 1.0));
        assert!(state.visible);
        assert_eq!(state.signal, Some("leader"));
        inner.leader = false;
        assert!(take(&mut inner, Some(own), none));
        assert!(!state_for(&inner, screen(0.0, 1.0)).visible);
    }

    #[test]
    fn a_busy_manager_keeps_the_answer_for_the_same_window_and_is_asked_again() {
        let mut inner = Inner {
            settings: on(),
            ..Inner::default()
        };
        let desk = |_| {
            Some(Context {
                paused: false,
                desk_color: Some("var(--c2)".into()),
            })
        };
        let busy = |_| None;
        take(&mut inner, Some(window(0.0)), desk);
        assert_eq!(inner.context.desk_color.as_deref(), Some("var(--c2)"));
        take(&mut inner, Some(window(10.0)), busy);
        assert_eq!(inner.context.desk_color.as_deref(), Some("var(--c2)"));
        let other = Focused {
            window: 8,
            ..window(0.0)
        };
        take(&mut inner, Some(other), busy);
        assert_eq!(inner.context.desk_color, None);
        assert!(refresh_context(&mut inner, desk));
        assert_eq!(inner.context.desk_color.as_deref(), Some("var(--c2)"));
        assert!(!refresh_context(&mut inner, desk));
        let paused = |_| {
            Some(Context {
                paused: true,
                desk_color: Some("var(--c2)".into()),
            })
        };
        assert!(refresh_context(&mut inner, paused));
        assert_eq!(state_for(&inner, screen(0.0, 1.0)).signal, Some("paused"));
    }

    #[test]
    fn the_native_border_follows_the_marking_rules_and_yields_to_signals() {
        let thin = HighlightSettings {
            width: 1,
            color: "#112233".into(),
            ignore: vec!["Code.exe".into()],
            ..on()
        };
        let mut inner = Inner {
            settings: thin,
            ..Inner::default()
        };
        assert_eq!(native_for(&inner, &window(0.0)), Some(0x0033_2211));
        let code = Focused {
            app: "Code.exe".into(),
            ..window(0.0)
        };
        assert_eq!(native_for(&inner, &code), None);
        let full = Focused {
            full_screen: true,
            ..window(0.0)
        };
        assert_eq!(native_for(&inner, &full), None);
        let own = Focused {
            pid: std::process::id(),
            title: "Nimble leader".into(),
            ..window(0.0)
        };
        assert_eq!(native_for(&inner, &own), None);
        inner.moving = true;
        assert_eq!(native_for(&inner, &window(0.0)), Some(0x0033_2211));
        inner.moving = false;
        inner.context.paused = true;
        assert_eq!(native_for(&inner, &window(0.0)), None);
        inner.native = true;
        inner.focused = Some(window(0.0));
        assert!(state_for(&inner, screen(0.0, 1.0)).visible);
        inner.context.paused = false;
        assert!(!state_for(&inner, screen(0.0, 1.0)).visible);
    }

    #[test]
    fn only_a_thin_solid_custom_frame_uses_the_native_border() {
        let thin = HighlightSettings {
            width: 1,
            color: "#112233".into(),
            ..on()
        };
        assert_eq!(native_color(&thin), Some(0x0033_2211));
        for other in [
            HighlightSettings {
                width: 2,
                ..thin.clone()
            },
            HighlightSettings {
                opacity: 90,
                ..thin.clone()
            },
            HighlightSettings {
                blend: 10,
                ..thin.clone()
            },
            HighlightSettings {
                mark: Mark::Aura,
                ..thin.clone()
            },
            HighlightSettings {
                color: "accent".into(),
                ..thin.clone()
            },
            HighlightSettings {
                enabled: false,
                ..thin.clone()
            },
        ] {
            assert_eq!(native_color(&other), None);
        }
    }

    #[test]
    fn the_wayland_compositor_is_named_from_its_environment() {
        let none = |_: &str| false;
        assert_eq!(compositor_from(|n| n == "SWAYSOCK", None), Some("sway"));
        assert_eq!(
            compositor_from(|n| n == "HYPRLAND_INSTANCE_SIGNATURE", None),
            Some("hyprland")
        );
        assert_eq!(compositor_from(none, Some("niri".into())), Some("niri"));
        assert_eq!(compositor_from(none, Some("GNOME".into())), Some("other"));
    }
}
