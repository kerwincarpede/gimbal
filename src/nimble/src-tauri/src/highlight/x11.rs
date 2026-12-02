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
    time::Duration,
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

use super::{Focused, Rect};

x11rb::atom_manager! {
    Atoms: AtomCookies {
        _NET_ACTIVE_WINDOW,
        _NET_FRAME_EXTENTS,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_HIDDEN,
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

/// Cuts the overlay window to the mark's ring, or to nothing, and always
/// leaves it no input region so clicks pass through.
pub(super) fn shape_overlay<R: Runtime>(
    window: &tauri::WebviewWindow<R>,
    ring: Option<(Rect, f64)>,
) {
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
    let rectangles: Vec<Rectangle> = ring
        .map(|(rect, thickness)| ring_rectangles(rect, thickness))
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

/// A physical rectangle in logical points, by the scale of the monitor
/// that holds its centre.
pub(crate) fn to_logical(rect: (i32, i32, i32, i32), scale: f64) -> Rect {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let (x, y, width, height) = rect;
    Rect {
        x: f64::from(x) / scale,
        y: f64::from(y) / scale,
        width: f64::from(width) / scale,
        height: f64::from(height) / scale,
    }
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
    /// Each monitor's physical left, top, width, height and scale.
    monitors: Vec<(i32, i32, i32, i32, f64)>,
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
        monitors: Vec::new(),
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
        thread::sleep(Duration::from_millis(12));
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
            self.monitors = monitors(app);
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
            rect: to_logical(physical, scale_at(&self.monitors, physical)),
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
        if self.last.as_ref() != Some(&focused) {
            self.last = Some(focused.clone());
            super::report(app, focused);
        }
    }
}

fn monitors<R: Runtime>(app: &AppHandle<R>) -> Vec<(i32, i32, i32, i32, f64)> {
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|monitor| {
            let position = monitor.position();
            let size = monitor.size();
            (
                position.x,
                position.y,
                size.width as i32,
                size.height as i32,
                monitor.scale_factor(),
            )
        })
        .collect()
}

/// The scale of the monitor holding the rectangle's centre, else 1.
pub(crate) fn scale_at(monitors: &[(i32, i32, i32, i32, f64)], rect: (i32, i32, i32, i32)) -> f64 {
    let (x, y, width, height) = rect;
    let (cx, cy) = (x + width / 2, y + height / 2);
    monitors
        .iter()
        .find(|(mx, my, mw, mh, _)| cx >= *mx && cx < mx + mw && cy >= *my && cy < my + mh)
        .map_or(1.0, |monitor| monitor.4)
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

    #[test]
    fn physical_pixels_become_points_by_the_monitor_s_scale() {
        assert_eq!(
            to_logical((200, 100, 800, 600), 2.0),
            rect(100.0, 50.0, 400.0, 300.0)
        );
        assert_eq!(
            to_logical((10, 10, 10, 10), 0.0),
            rect(10.0, 10.0, 10.0, 10.0)
        );
        let monitors = [(0, 0, 1920, 1080, 1.0), (1920, 0, 3840, 2160, 2.0)];
        assert_eq!(scale_at(&monitors, (2000, 100, 400, 300)), 2.0);
        assert_eq!(scale_at(&monitors, (100, 100, 400, 300)), 1.0);
        assert_eq!(scale_at(&monitors, (-900, 100, 400, 300)), 1.0);
    }

    #[test]
    fn the_app_is_the_class_half_of_wm_class() {
        assert_eq!(wm_class(b"navigator\0firefox\0"), "firefox");
        assert_eq!(wm_class(b"xterm\0"), "xterm");
        assert_eq!(wm_class(b""), "");
    }
}
