//! X11 focus tracking for the highlight: the active window from
//! `_NET_ACTIVE_WINDOW`, its frame from `ConfigureNotify`, and an XShape
//! cut of the overlay for desktops without a compositor. Wayland sessions
//! never use the XWayland root.

use std::{
    env,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tauri::{AppHandle, Runtime};
use x11rb::{
    NONE,
    connection::Connection,
    protocol::{
        Event,
        shape::{ConnectionExt as _, SK, SO},
        xproto::{
            Atom, AtomEnum, ChangeWindowAttributesAux, ClipOrdering, ConnectionExt as _, EventMask,
            Rectangle, Window,
        },
    },
    rust_connection::RustConnection,
};

use super::{Focused, HighlightSettings, HighlightState, Mark, Placement, Rect};

x11rb::atom_manager! {
    Atoms: AtomCookies {
        _NET_ACTIVE_WINDOW,
        _NET_FRAME_EXTENTS,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DIALOG,
        UTF8_STRING,
    }
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// The running tracker's stop flag; `None` while stopped.
static RUNNING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
/// The connection `shape_overlay` reuses.
static SHAPE: Mutex<Option<RustConnection>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A local X11 display outside a Wayland session.
fn display() -> Option<String> {
    let wayland = env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty())
        || env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind.eq_ignore_ascii_case("wayland"));
    let display = env::var("DISPLAY").unwrap_or_default();
    (!wayland && display.starts_with(':')).then_some(display)
}

pub(super) fn supported() -> bool {
    display().is_some()
}

/// Whether a compositing manager owns `_NET_WM_CM_S<screen>`, so the
/// overlay's transparent page shows through.
pub(super) fn composited() -> bool {
    let Some(display) = display() else {
        return false;
    };
    let Ok((conn, screen)) = RustConnection::connect(Some(&display)) else {
        return false;
    };
    let name = format!("_NET_WM_CM_S{screen}");
    conn.intern_atom(false, name.as_bytes())
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .and_then(|atom| conn.get_selection_owner(atom.atom).ok())
        .and_then(|cookie| cookie.reply().ok())
        .is_some_and(|reply| reply.owner != NONE)
}

pub(super) fn start<R: Runtime>(app: AppHandle<R>) {
    let Some(display) = display() else {
        return;
    };
    let mut running = lock(&RUNNING);
    if running.is_some() {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    *running = Some(stop.clone());
    drop(running);
    thread::spawn(move || {
        if let Err(error) = track(&app, &display, &stop) {
            eprintln!("The focus highlight stopped following X11 focus: {error}");
        }
        super::report(&app, None);
        let mut running = lock(&RUNNING);
        if running
            .as_ref()
            .is_some_and(|flag| Arc::ptr_eq(flag, &stop))
        {
            *running = None;
        }
    });
}

pub(super) fn stop() {
    if let Some(flag) = lock(&RUNNING).take() {
        flag.store(true, Ordering::SeqCst);
    }
}

/// Cuts the overlay window to the mark it draws, or to nothing, and always
/// leaves it no input region so clicks pass through.
pub(super) fn shape_overlay<R: Runtime>(window: &tauri::WebviewWindow<R>, state: &HighlightState) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let xid = match handle.as_raw() {
        RawWindowHandle::Xlib(handle) => handle.window as Window,
        RawWindowHandle::Xcb(handle) => handle.window.get(),
        _ => return,
    };
    let Some(display) = display() else {
        return;
    };
    let mut shared = lock(&SHAPE);
    if shared.is_none() {
        *shared = RustConnection::connect(Some(&display))
            .ok()
            .map(|(conn, _)| conn);
    }
    let Some(conn) = shared.as_ref() else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0);
    let rectangles: Vec<Rectangle> = state
        .rect
        .filter(|_| state.visible)
        .map(|rect| mark_rectangles(rect, &state.settings, scale))
        .unwrap_or_default()
        .into_iter()
        .map(|(x, y, width, height)| Rectangle {
            x: clamp_i16(x),
            y: clamp_i16(y),
            width: clamp_u16(width),
            height: clamp_u16(height),
        })
        .collect();
    let sent = conn
        .shape_rectangles(
            SO::SET,
            SK::BOUNDING,
            ClipOrdering::UNSORTED,
            xid,
            0,
            0,
            &rectangles,
        )
        .and_then(|_| {
            conn.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, xid, 0, 0, &[])
        })
        .and_then(|_| conn.flush());
    if sent.is_err() {
        // A broken connection is opened again on the next call.
        *shared = None;
    }
}

fn clamp_i16(value: i32) -> i16 {
    value.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
}

fn clamp_u16(value: u32) -> u16 {
    value.min(u32::from(u16::MAX)) as u16
}

/// The four bands of a ring `thickness` wide inside `rect`, as
/// `(x, y, width, height)` in whole pixels. A ring that would fill the
/// rectangle is the rectangle itself; an empty one is nothing.
pub(crate) fn ring_rectangles(rect: Rect, thickness: f64) -> Vec<(i32, i32, u32, u32)> {
    let x = rect.x.floor() as i32;
    let y = rect.y.floor() as i32;
    let width = rect.width.ceil().max(0.0) as u32;
    let height = rect.height.ceil().max(0.0) as u32;
    let band = thickness.ceil().max(0.0) as u32;
    if width == 0 || height == 0 || band == 0 {
        return Vec::new();
    }
    if band * 2 >= width || band * 2 >= height {
        return vec![(x, y, width, height)];
    }
    let side = height - band * 2;
    let inset = band as i32;
    vec![
        (x, y, width, band),
        (x, y + height as i32 - inset, width, band),
        (x, y + inset, band, side),
        (x + width as i32 - inset, y + inset, band, side),
    ]
}

/// The tab the Tag mark draws above the window, in CSS pixels: its gap from
/// the box's left edge inside the border, its width and its height
/// (`.hl-tab` in `focus.css`).
const TAB_LEFT: f64 = 14.0;
const TAB_WIDTH: f64 = 34.0;
const TAB_HEIGHT: f64 = 6.0;

/// How far the mark's box sits outside the window's edge, as `Mark.tsx`'s
/// `offset` places it.
fn offset(settings: &HighlightSettings) -> f64 {
    let width = f64::from(settings.width);
    match settings.placement {
        Placement::Outside => width,
        Placement::Center => width / 2.0,
        Placement::Inside => 0.0,
    }
}

/// The physical rectangles a solid (uncomposited) mark paints around
/// `rect`, given in the overlay's CSS pixels: the same box and border
/// `Mark.tsx` draws, scaled by `scale`. Without a compositor there is no
/// glow or dimming, so Aura is its solid border too.
pub(crate) fn mark_rectangles(
    rect: Rect,
    settings: &HighlightSettings,
    scale: f64,
) -> Vec<(i32, i32, u32, u32)> {
    if settings.mark == Mark::None {
        return Vec::new();
    }
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let out = offset(settings);
    let width = f64::from(settings.width);
    let boxed = Rect {
        x: (rect.x - out) * scale,
        y: (rect.y - out) * scale,
        width: (rect.width + out * 2.0) * scale,
        height: (rect.height + out * 2.0) * scale,
    };
    if settings.mark == Mark::Corners {
        return corner_rectangles(boxed, width * scale, scale);
    }
    let mut rectangles = ring_rectangles(boxed, width * scale);
    if settings.mark == Mark::Tag && !rectangles.is_empty() {
        let x = (rect.x - out + width + TAB_LEFT) * scale;
        let y = (rect.y - out - TAB_HEIGHT) * scale;
        rectangles.push((
            x.floor() as i32,
            y.floor() as i32,
            (TAB_WIDTH * scale).ceil() as u32,
            (TAB_HEIGHT * scale).ceil() as u32,
        ));
    }
    rectangles
}

/// The Corners mark's four brackets in physical pixels: each arm is
/// `clamp(12px, 14%, 28px)` of the box side long, as `.hl-c` draws it.
pub(crate) fn corner_rectangles(
    boxed: Rect,
    thickness: f64,
    scale: f64,
) -> Vec<(i32, i32, u32, u32)> {
    let arm = |side: f64| (side * 0.14).clamp(12.0 * scale, 28.0 * scale).min(side);
    let (across, down) = (arm(boxed.width).ceil(), arm(boxed.height).ceil());
    let band = thickness.ceil().max(0.0);
    if boxed.width <= 0.0 || boxed.height <= 0.0 || band == 0.0 {
        return Vec::new();
    }
    let (left, top) = (boxed.x.floor(), boxed.y.floor());
    let right = (boxed.x + boxed.width).ceil();
    let bottom = (boxed.y + boxed.height).ceil();
    let r = |x: f64, y: f64, w: f64, h: f64| (x as i32, y as i32, w as u32, h as u32);
    vec![
        // Top left, top right, bottom left, bottom right: an arm along the
        // top or bottom edge, then one down or up the side.
        r(left, top, across, band),
        r(left, top, band, down),
        r(right - across, top, across, band),
        r(right - band, top, band, down),
        r(left, bottom - band, across, band),
        r(left, bottom - down, band, down),
        r(right - across, bottom - band, across, band),
        r(right - band, bottom - down, band, down),
    ]
}

/// When a move or resize of the focused window counts as a drag: from the
/// first change until [`Drag::QUIET`] passes without one.
#[derive(Debug, Default)]
pub(crate) struct Drag {
    last: Option<Instant>,
}

impl Drag {
    const QUIET: Duration = Duration::from_millis(250);

    /// The window moved or resized; `Some(true)` when a drag starts.
    pub(crate) fn moved(&mut self, now: Instant) -> Option<bool> {
        let started = self.last.is_none();
        self.last = Some(now);
        started.then_some(true)
    }

    /// Checked often; `Some(false)` once the window has been still long
    /// enough to end the drag.
    pub(crate) fn tick(&mut self, now: Instant) -> Option<bool> {
        let last = self.last?;
        (now.duration_since(last) >= Self::QUIET).then(|| {
            self.last = None;
            false
        })
    }

    /// Focus moved to another window: any drag is over at once.
    pub(crate) fn reset(&mut self) -> Option<bool> {
        self.last.take().map(|_| false)
    }
}

/// Whether a window's `_NET_WM_WINDOW_TYPE` makes it a dialog, such as a
/// prompt or a file picker: those get no mark.
pub(crate) fn dialog(types: &[u32], dialog: u32) -> bool {
    types.contains(&dialog)
}

/// The application class in `WM_CLASS`, which holds the instance and the
/// class, each nul-terminated.
pub(crate) fn wm_class(value: &[u8]) -> String {
    let mut parts = value
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty());
    let instance = parts.next();
    let class = parts.next().or(instance).unwrap_or_default();
    String::from_utf8_lossy(class).into_owned()
}

struct Tracker {
    conn: RustConnection,
    root: Window,
    atoms: Atoms,
    /// The active client window and the top-level frame that holds it.
    active: Option<(Window, Window)>,
    last: Option<Option<Focused>>,
    drag: Drag,
}

fn track<R: Runtime>(app: &AppHandle<R>, display: &str, stop: &AtomicBool) -> Result<()> {
    let (conn, screen) = RustConnection::connect(Some(display))?;
    let root = conn.setup().roots[screen].root;
    let atoms = Atoms::new(&conn)?.reply()?;
    conn.change_window_attributes(
        root,
        &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE),
    )?
    .check()?;
    let mut tracker = Tracker {
        conn,
        root,
        atoms,
        active: None,
        last: None,
        drag: Drag::default(),
    };
    tracker.follow_active(app)?;
    while !stop.load(Ordering::SeqCst) {
        let mut changed = false;
        let mut refocus = false;
        while let Some(event) = tracker.conn.poll_for_event()? {
            match event {
                Event::PropertyNotify(event)
                    if event.window == tracker.root
                        && event.atom == tracker.atoms._NET_ACTIVE_WINDOW =>
                {
                    refocus = true;
                }
                Event::PropertyNotify(event)
                    if tracker
                        .active
                        .is_some_and(|(client, _)| client == event.window)
                        && event.atom == tracker.atoms._NET_WM_STATE =>
                {
                    changed = true;
                }
                Event::ConfigureNotify(_) | Event::MapNotify(_) => changed = true,
                Event::UnmapNotify(_) | Event::DestroyNotify(_) | Event::ReparentNotify(_) => {
                    refocus = true;
                }
                _ => {}
            }
        }
        if refocus {
            tracker.follow_active(app)?;
        } else if changed {
            tracker.send(app);
        }
        if let Some(dragging) = tracker.drag.tick(Instant::now()) {
            super::report_drag(app, dragging);
        }
        thread::sleep(Duration::from_millis(12));
    }
    if tracker.drag.reset().is_some() {
        super::report_drag(app, false);
    }
    tracker.unwatch();
    Ok(())
}

impl Tracker {
    fn values(&self, window: Window, property: Atom, kind: AtomEnum) -> Vec<u32> {
        self.conn
            .get_property(false, window, property, kind, 0, 1024)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| reply.value32().into_iter().flatten().collect())
            .unwrap_or_default()
    }

    fn text(&self, window: Window, property: Atom, kind: Atom) -> Vec<u8> {
        self.conn
            .get_property(false, window, property, kind, 0, 1024)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map_or_else(Vec::new, |reply| reply.value)
    }

    /// The child of the root that holds `window`: the window manager's frame.
    fn frame_of(&self, window: Window) -> Window {
        let mut current = window;
        for _ in 0..16 {
            let Some(tree) = self
                .conn
                .query_tree(current)
                .ok()
                .and_then(|cookie| cookie.reply().ok())
            else {
                break;
            };
            if tree.parent == self.root || tree.parent == NONE {
                return current;
            }
            current = tree.parent;
        }
        current
    }

    fn unwatch(&self) {
        if let Some((client, frame)) = self.active {
            let none = ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT);
            let _ = self.conn.change_window_attributes(client, &none);
            if frame != client {
                let _ = self.conn.change_window_attributes(frame, &none);
            }
            let _ = self.conn.flush();
        }
    }

    fn follow_active<R: Runtime>(&mut self, app: &AppHandle<R>) -> Result<()> {
        let client = self
            .values(self.root, self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW)
            .first()
            .copied()
            .filter(|window| *window != NONE);
        let next = client.map(|client| (client, self.frame_of(client)));
        if next != self.active {
            self.unwatch();
            if let Some((client, frame)) = next {
                // A window that closed between the read and here is skipped.
                let _ = self.conn.change_window_attributes(
                    client,
                    &ChangeWindowAttributesAux::new()
                        .event_mask(EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY),
                );
                if frame != client {
                    let _ = self.conn.change_window_attributes(
                        frame,
                        &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
                    );
                }
                self.conn.flush()?;
            }
            self.active = next;
            if let Some(dragging) = self.drag.reset() {
                super::report_drag(app, dragging);
            }
        }
        self.send(app);
        Ok(())
    }

    fn focused(&self) -> Option<Focused> {
        let (client, _) = self.active?;
        let state = self.values(client, self.atoms._NET_WM_STATE, AtomEnum::ATOM);
        if state.contains(&self.atoms._NET_WM_STATE_HIDDEN) {
            return None;
        }
        let types = self.values(client, self.atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM);
        if dialog(&types, self.atoms._NET_WM_WINDOW_TYPE_DIALOG) {
            return None;
        }
        let geometry = self.conn.get_geometry(client).ok()?.reply().ok()?;
        let origin = self
            .conn
            .translate_coordinates(client, self.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        let [left, right, top, bottom] = <[u32; 4]>::try_from(self.values(
            client,
            self.atoms._NET_FRAME_EXTENTS,
            AtomEnum::CARDINAL,
        ))
        .map(|values| values.map(|value| value.min(4096) as i32))
        .unwrap_or_default();
        let physical = (
            i32::from(origin.dst_x) - left,
            i32::from(origin.dst_y) - top,
            i32::from(geometry.width) + left + right,
            i32::from(geometry.height) + top + bottom,
        );
        let mut name = self.text(client, self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING);
        if name.is_empty() {
            name = self.text(client, AtomEnum::WM_NAME.into(), AtomEnum::STRING.into());
        }
        let class = self.text(client, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into());
        Some(Focused {
            // Physical root pixels; the highlight converts them per display.
            rect: Rect {
                x: f64::from(physical.0),
                y: f64::from(physical.1),
                width: f64::from(physical.2),
                height: f64::from(physical.3),
            },
            app: wm_class(&class),
            title: String::from_utf8_lossy(&name).into_owned(),
            full_screen: state.contains(&self.atoms._NET_WM_STATE_FULLSCREEN),
            pid: self
                .values(client, self.atoms._NET_WM_PID, AtomEnum::CARDINAL)
                .first()
                .copied()
                .unwrap_or_default(),
            window: u64::from(client),
        })
    }

    fn send<R: Runtime>(&mut self, app: &AppHandle<R>) {
        let focused = self.focused();
        // The same window at a new place or size is being moved or resized.
        if let (Some(Some(before)), Some(now)) = (self.last.as_ref(), focused.as_ref())
            && before.window == now.window
            && before.rect != now.rect
            && let Some(dragging) = self.drag.moved(Instant::now())
        {
            super::report_drag(app, dragging);
        }
        if self.last.as_ref() != Some(&focused) {
            self.last = Some(focused.clone());
            super::report(app, focused);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_ring_is_four_bands_inside_its_rectangle() {
        assert_eq!(
            ring_rectangles(rect(10.0, 20.0, 100.0, 50.0), 4.0),
            vec![
                (10, 20, 100, 4),
                (10, 66, 100, 4),
                (10, 24, 4, 42),
                (106, 24, 4, 42),
            ]
        );
    }

    #[test]
    fn a_ring_that_fills_or_has_no_width_is_one_or_no_rectangle() {
        assert_eq!(
            ring_rectangles(rect(0.0, 0.0, 6.0, 40.0), 3.0),
            vec![(0, 0, 6, 40)]
        );
        assert!(ring_rectangles(rect(0.0, 0.0, 6.0, 40.0), 0.0).is_empty());
        assert!(ring_rectangles(rect(0.0, 0.0, 0.0, 40.0), 2.0).is_empty());
    }

    fn frame(placement: Placement, mark: Mark) -> HighlightSettings {
        HighlightSettings {
            enabled: true,
            mark,
            width: 4,
            placement,
            ..HighlightSettings::default()
        }
    }

    #[test]
    fn an_outside_frame_is_cut_around_the_window_at_its_scale() {
        let window = rect(100.0, 50.0, 400.0, 300.0);
        assert_eq!(
            mark_rectangles(window, &frame(Placement::Outside, Mark::Frame), 2.0),
            vec![
                (192, 92, 816, 8),
                (192, 700, 816, 8),
                (192, 100, 8, 600),
                (1000, 100, 8, 600),
            ]
        );
        // Inside sits on the window's own edge; centre straddles it.
        assert_eq!(
            mark_rectangles(window, &frame(Placement::Inside, Mark::Frame), 1.0)[0],
            (100, 50, 400, 4)
        );
        assert_eq!(
            mark_rectangles(window, &frame(Placement::Center, Mark::Frame), 1.0)[0],
            (98, 48, 404, 4)
        );
    }

    #[test]
    fn a_tag_adds_its_tab_and_none_cuts_everything() {
        let window = rect(100.0, 50.0, 400.0, 300.0);
        let tag = mark_rectangles(window, &frame(Placement::Outside, Mark::Tag), 1.0);
        assert_eq!(tag.len(), 5);
        assert_eq!(tag[4], (114, 40, 34, 6));
        assert!(mark_rectangles(window, &frame(Placement::Outside, Mark::None), 1.0).is_empty());
        // Corners cut only the brackets, never the ring between them.
        let corners = mark_rectangles(window, &frame(Placement::Outside, Mark::Corners), 1.0);
        assert_eq!(corners.len(), 8);
        let ring = mark_rectangles(window, &frame(Placement::Outside, Mark::Frame), 1.0);
        let area = |rects: &[(i32, i32, u32, u32)]| -> u64 {
            rects.iter().map(|r| u64::from(r.2) * u64::from(r.3)).sum()
        };
        assert!(area(&corners) < area(&ring) / 4);
        assert!(corners.iter().all(|r| r.2 <= 28 && r.3 <= 28));
        assert_eq!(
            mark_rectangles(window, &frame(Placement::Outside, Mark::Aura), 1.0).len(),
            4
        );
    }

    #[test]
    fn dialogs_get_no_mark() {
        assert!(dialog(&[5, 9], 9));
        assert!(!dialog(&[5], 9));
        assert!(!dialog(&[], 9));
    }

    #[test]
    fn a_drag_starts_on_the_first_move_and_ends_after_a_quiet_spell() {
        let start = Instant::now();
        let mut drag = Drag::default();
        assert_eq!(drag.tick(start), None);
        assert_eq!(drag.moved(start), Some(true));
        assert_eq!(drag.moved(start + Duration::from_millis(100)), None);
        assert_eq!(drag.tick(start + Duration::from_millis(300)), None);
        assert_eq!(drag.tick(start + Duration::from_millis(350)), Some(false));
        assert_eq!(drag.tick(start + Duration::from_millis(900)), None);
        assert_eq!(drag.moved(start + Duration::from_secs(1)), Some(true));
        assert_eq!(drag.reset(), Some(false));
        assert_eq!(drag.reset(), None);
    }

    #[test]
    fn the_app_is_the_class_half_of_wm_class() {
        assert_eq!(wm_class(b"navigator\0firefox\0"), "firefox");
        assert_eq!(wm_class(b"xterm\0"), "xterm");
        assert_eq!(wm_class(b""), "");
    }
}
