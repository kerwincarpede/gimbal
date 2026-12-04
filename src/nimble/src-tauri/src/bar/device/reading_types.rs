use serde::Serialize;

/// The latest shared reading, with its ordering token. Mirrors `DeviceReading`
/// in `src/bar/device/api.ts`.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Snapshot {
    pub(in crate::bar) revision: u64,
    #[serde(flatten)]
    pub(super) sample: Sample,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Sample {
    pub clock: Option<Clock>,
    pub battery: Option<Battery>,
    pub audio: Option<Audio>,
    pub display_awake: Option<DisplayAwake>,
}

/// The active display-sleep assertion, mirrored by `DeviceDisplayAwake`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DisplayAwake {
    pub since_ms: u64,
    pub stop_chord: Option<String>,
}

/// The system-formatted clock, mirrored by `DeviceClock`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Clock {
    pub time: String,
    pub minute_ms: i64,
    /// UTC offset at this minute, used for all local calendar labels.
    pub offset_seconds: i32,
    /// Sunday = 0, as in JavaScript's Date.
    pub first_weekday: u8,
}

/// The internal battery, mirrored by `DeviceBattery`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Battery {
    pub percent: u8,
    pub power: Power,
}

/// What the battery is doing, mirrored by `DevicePower`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
#[serde(rename_all = "camelCase", tag = "kind")]
pub(super) enum Power {
    Discharging { minutes: Option<u32> },
    Charging { minutes: Option<u32> },
    Charged,
    PluggedIn,
}

/// The default output device, mirrored by `DeviceAudio`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Audio {
    pub output_id: u32,
    pub name: Option<String>,
    pub volume: Option<u8>,
    pub volume_settable: bool,
    pub muted: Option<bool>,
    pub mute_settable: bool,
}
