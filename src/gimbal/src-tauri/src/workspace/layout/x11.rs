//! X11 work areas and EWMH placement. Wayland never uses the XWayland root.

use std::{env, thread, time::Duration};

use gio::glib::{KeyFile, KeyFileFlags};
use tauri::AppHandle;
use x11rb::{
    CURRENT_TIME,
    connection::Connection,
    protocol::{
        randr::ConnectionExt as _,
        xproto::{Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask},
    },
    rust_connection::RustConnection,
};

use crate::runtime::action::AppId;

use super::{Display, Rect, Window, WindowAccess};

x11rb::atom_manager! {
    Atoms: AtomCookies {
        _NET_SUPPORTED,
        _NET_CLIENT_LIST,
        _NET_CURRENT_DESKTOP,
        _NET_WORKAREA,
        _NET_WM_DESKTOP,
        _NET_WM_PID,
        _NET_WM_NAME,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_NORMAL,
        _NET_WM_WINDOW_TYPE_DIALOG,
        _NET_WM_STATE,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_FRAME_EXTENTS,
        _NET_MOVERESIZE_WINDOW,
        _GTK_APPLICATION_ID,
        UTF8_STRING,
    }
}

pub(in crate::workspace) struct Desktop {
    conn: RustConnection,
    root: u32,
    atoms: Atoms,
}

fn error(error: impl std::fmt::Display) -> String {
    format!("Could not query or move an X11 window. {error}")
}

impl Desktop {
    pub(in crate::workspace) fn open(_: &AppHandle) -> Result<Self, String> {
        // Avoid remote X servers and XWayland. The workspace operates only
        // within the user's local desktop.
        let display = env::var("DISPLAY").unwrap_or_default();
        if super::wayland() || !display.starts_with(':') {
            return Err("Native placement needs a local X11 display.".into());
        }
        let (conn, screen) = RustConnection::connect(Some(&display)).map_err(error)?;
        let root = conn.setup().roots[screen].root;
        let atoms = Atoms::new(&conn).map_err(error)?.reply().map_err(error)?;
        Ok(Self { conn, root, atoms })
    }

    pub(in crate::workspace) fn check_access(&self) -> Result<(), String> {
        let supported = self.values(self.root, self.atoms._NET_SUPPORTED, AtomEnum::ATOM)?;
        let required = [
            self.atoms._NET_CLIENT_LIST,
            self.atoms._NET_MOVERESIZE_WINDOW,
            self.atoms._NET_WORKAREA,
        ];
        if required.iter().all(|atom| supported.contains(atom)) {
            Ok(())
        } else {
            Err("This X11 window manager does not expose window placement and work areas.".into())
        }
    }

    fn values(&self, window: u32, property: Atom, kind: AtomEnum) -> Result<Vec<u32>, String> {
        let reply = self
            .conn
            .get_property(false, window, property, kind, 0, 65_536)
            .map_err(error)?
            .reply()
            .map_err(error)?;
        Ok(reply.value32().into_iter().flatten().collect())
    }

    fn text(&self, window: u32, property: u32, kind: Atom) -> Vec<u8> {
        self.conn
            .get_property(false, window, property, kind, 0, 1024)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map_or_else(Vec::new, |reply| reply.value)
    }

    fn desktop_index(&self) -> Result<Option<u32>, String> {
        Ok(self
            .values(
                self.root,
                self.atoms._NET_CURRENT_DESKTOP,
                AtomEnum::CARDINAL,
            )?
            .first()
            .copied())
    }

    pub(in crate::workspace) fn displays(&self) -> Result<Vec<Display>, String> {
        let desktop = self.desktop_index()?.unwrap_or(0) as usize;
        let areas = self.values(self.root, self.atoms._NET_WORKAREA, AtomEnum::CARDINAL)?;
        let (chunks, _) = areas.as_chunks::<4>();
        let area = chunks
            .get(desktop)
            .or_else(|| chunks.first())
            .and_then(|values| xywh(values.as_slice()))
            .ok_or("No X11 work area could be read for the current desktop.")?;
        let resources = self
            .conn
            .randr_get_screen_resources_current(self.root)
            .map_err(error)?
            .reply()
            .map_err(error)?;
        let primary = self
            .conn
            .randr_get_output_primary(self.root)
            .map_err(error)?
            .reply()
            .map_err(error)?
            .output;
        let mut displays = Vec::new();
        for output in resources.outputs {
            let info = self
                .conn
                .randr_get_output_info(output, CURRENT_TIME)
                .map_err(error)?
                .reply()
                .map_err(error)?;
            if info.crtc == 0 {
                continue;
            }
            let crtc = self
                .conn
                .randr_get_crtc_info(info.crtc, CURRENT_TIME)
                .map_err(error)?
                .reply()
                .map_err(error)?;
            let bounds = Rect {
                x: i32::from(crtc.x),
                y: i32::from(crtc.y),
                width: i32::from(crtc.width),
                height: i32::from(crtc.height),
            };
            let Some(work_area) = bounds.intersection(area) else {
                continue;
            };
            let name = String::from_utf8_lossy(&info.name).into_owned();
            displays.push(Display {
                id: name.clone(),
                name,
                work_area,
                primary: output == primary,
            });
        }
        if displays.is_empty() {
            return Err("No active X11 displays with usable work areas were found.".into());
        }
        if !displays.iter().any(|display| display.primary) {
            displays[0].primary = true;
        }
        Ok(displays)
    }

    fn frame_extents(&self, window: u32) -> [i32; 4] {
        self.values(window, self.atoms._NET_FRAME_EXTENTS, AtomEnum::CARDINAL)
            .ok()
            .and_then(|values| <[u32; 4]>::try_from(values).ok())
            .map(|values| values.map(|value| value.min(4096) as i32))
            .unwrap_or_default()
    }

    fn frame(&self, window: u32) -> Result<Rect, String> {
        let geo = self
            .conn
            .get_geometry(window)
            .map_err(error)?
            .reply()
            .map_err(error)?;
        let pos = self
            .conn
            .translate_coordinates(window, self.root, 0, 0)
            .map_err(error)?
            .reply()
            .map_err(error)?;
        let [left, right, top, bottom] = self.frame_extents(window);
        Ok(Rect {
            x: i32::from(pos.dst_x) - left,
            y: i32::from(pos.dst_y) - top,
            width: i32::from(geo.width) + left + right,
            height: i32::from(geo.height) + top + bottom,
        })
    }

    fn owned_by(&self, window: u32, id: &str, class: Option<&str>) -> bool {
        let pid = self
            .values(window, self.atoms._NET_WM_PID, AtomEnum::CARDINAL)
            .ok()
            .and_then(|pids| pids.first().copied());
        if pid == Some(std::process::id()) {
            return false;
        }
        if pid.is_some_and(|pid| super::super::apps::linux::owns_pid(id, pid)) {
            return true;
        }
        let gtk_id = self.text(
            window,
            self.atoms._GTK_APPLICATION_ID,
            self.atoms.UTF8_STRING,
        );
        if !gtk_id.is_empty() && gtk_id.split(|byte| *byte == 0).next() == Some(id.as_bytes()) {
            return true;
        }
        class.is_some_and(|class| {
            let values = self.text(window, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into());
            // The second WM_CLASS string is the class, the first the instance.
            values.split(|byte| *byte == 0).nth(1) == Some(class.as_bytes())
        })
    }

    fn title(&self, window: u32) -> String {
        let name = self.text(window, self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING);
        if name.is_empty() {
            self.text(window, AtomEnum::WM_NAME.into(), AtomEnum::STRING.into())
                .into_iter()
                .map(char::from)
                .collect()
        } else {
            String::from_utf8_lossy(&name).into_owned()
        }
    }
}

fn xywh(values: &[u32]) -> Option<Rect> {
    let &[x, y, width, height] = values else {
        return None;
    };
    Some(Rect {
        x: x as i32,
        y: y as i32,
        width: i32::try_from(width).ok()?,
        height: i32::try_from(height).ok()?,
    })
}

fn desktop_id(app: &AppId) -> Result<&str, String> {
    let AppId::DesktopId { id } = app else {
        return Err("An X11 window needs a desktop entry ID.".into());
    };
    Ok(id.strip_suffix(".desktop").unwrap_or(id))
}

fn startup_class(id: &str) -> Option<String> {
    let entry = KeyFile::new();
    entry
        .load_from_data_dirs(format!("applications/{id}.desktop"), KeyFileFlags::NONE)
        .ok()?;
    entry
        .string("Desktop Entry", "StartupWMClass")
        .ok()
        .map(|class| class.to_string())
        .filter(|class| !class.is_empty())
}

impl WindowAccess for Desktop {
    type Handle = (u32, String);

    fn windows(&self, app: &AppId) -> Result<Vec<Window<Self::Handle>>, String> {
        let id = desktop_id(app)?;
        let class = startup_class(id);
        let current = self.desktop_index()?;
        let clients = self.values(self.root, self.atoms._NET_CLIENT_LIST, AtomEnum::WINDOW)?;
        let mut windows = Vec::new();
        for window in clients {
            if let Some(current) = current {
                let workspace = self.values(window, self.atoms._NET_WM_DESKTOP, AtomEnum::CARDINAL);
                if !workspace.is_ok_and(|values| {
                    values
                        .first()
                        .is_some_and(|index| *index == current || *index == u32::MAX)
                }) {
                    continue;
                }
            }
            let kinds = self
                .values(window, self.atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM)
                .unwrap_or_default();
            if !kinds.is_empty()
                && !kinds.contains(&self.atoms._NET_WM_WINDOW_TYPE_NORMAL)
                && !kinds.contains(&self.atoms._NET_WM_WINDOW_TYPE_DIALOG)
            {
                continue;
            }
            if self.owned_by(window, id, class.as_deref())
                && let Ok(frame) = self.frame(window)
            {
                let title = self.title(window);
                windows.push(Window {
                    handle: (window, title.clone()),
                    title,
                    frame,
                });
            }
        }
        Ok(windows)
    }

    fn place(&self, (window, title): &Self::Handle, app: &AppId, rect: Rect) -> Result<(), String> {
        let id = desktop_id(app)?;
        if !self.owned_by(*window, id, startup_class(id).as_deref())
            || self.title(*window) != *title
        {
            return Err("The window changed before it could be moved.".into());
        }
        let states = self
            .values(*window, self.atoms._NET_WM_STATE, AtomEnum::ATOM)
            .unwrap_or_default();
        if states.contains(&self.atoms._NET_WM_STATE_FULLSCREEN)
            || states.contains(&self.atoms._NET_WM_STATE_HIDDEN)
            || states.contains(&self.atoms._NET_WM_STATE_MAXIMIZED_HORZ)
            || states.contains(&self.atoms._NET_WM_STATE_MAXIMIZED_VERT)
        {
            return Err(
                "Leave full screen or restore the minimised or maximised window, then try again."
                    .into(),
            );
        }
        let [left, right, top, bottom] = self.frame_extents(*window);
        let message = ClientMessageEvent::new(
            32,
            *window,
            self.atoms._NET_MOVERESIZE_WINDOW,
            [
                // Static gravity, all rectangle fields, pager/utility source.
                10 | (0b1111 << 8) | (2 << 12),
                (rect.x + left) as u32,
                (rect.y + top) as u32,
                (rect.width - left - right).max(1) as u32,
                (rect.height - top - bottom).max(1) as u32,
            ],
        );
        self.conn
            .send_event(
                false,
                self.root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                message,
            )
            .map_err(error)?
            .check()
            .map_err(error)?;
        for _ in 0..5 {
            let frame = self.frame(*window)?;
            // Some clients (such as terminals) size to a grid and round down.
            if frame.near(rect, 2)
                || (frame.x.abs_diff(rect.x) <= 2
                    && frame.y.abs_diff(rect.y) <= 2
                    && frame.width <= rect.width
                    && frame.height <= rect.height
                    && frame.width.abs_diff(rect.width) <= 24
                    && frame.height.abs_diff(rect.height) <= 24)
            {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(60));
        }
        Err("The X11 window manager or application did not accept the requested placement. Leave full screen and check its minimum window size.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_x11_workarea_quads_and_desktop_ids() {
        assert_eq!(
            xywh(&[0, 32, 1920, 1048]),
            Some(Rect {
                x: 0,
                y: 32,
                width: 1920,
                height: 1048,
            })
        );
        assert_eq!(xywh(&[0, 0, 100]), None);
        assert_eq!(xywh(&[0, 0, u32::MAX, 100]), None);
        assert_eq!(
            desktop_id(&AppId::DesktopId {
                id: "org.example.App.desktop".into()
            }),
            Ok("org.example.App")
        );
        assert_eq!(
            desktop_id(&AppId::DesktopId {
                id: "org.example.App".into()
            }),
            Ok("org.example.App")
        );
        assert!(
            desktop_id(&AppId::BundleId {
                id: "com.example.App".into()
            })
            .is_err()
        );
        assert!(error("disconnected").contains("X11 window"));
    }
}
