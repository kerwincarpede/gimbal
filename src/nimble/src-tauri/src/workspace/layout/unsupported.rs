use crate::runtime::action::AppId;

use super::{Display, Rect, RunningApp, Window, WindowAccess};

const UNAVAILABLE: &str = "Native window placement is unavailable on this platform.";

pub(in crate::workspace) struct Desktop;

impl Desktop {
    pub(in crate::workspace) fn open(_: &tauri::AppHandle) -> Result<Self, String> {
        Err(UNAVAILABLE.into())
    }

    pub(in crate::workspace) fn check_access(&self) -> Result<(), String> {
        Err(UNAVAILABLE.into())
    }

    pub(in crate::workspace) fn displays(&self) -> Result<Vec<Display>, String> {
        Err(UNAVAILABLE.into())
    }

    pub(in crate::workspace) fn running_apps(&self) -> Vec<RunningApp> {
        Vec::new()
    }

    pub(in crate::workspace) fn window_key(&self, _: &()) -> Option<String> {
        None
    }
}

impl WindowAccess for Desktop {
    type Handle = ();

    fn windows(&self, _: &AppId) -> Result<Vec<Window<Self::Handle>>, String> {
        Err(UNAVAILABLE.into())
    }

    fn place(&self, _: &Self::Handle, _: &AppId, _: Rect) -> Result<(), String> {
        Err(UNAVAILABLE.into())
    }
}
