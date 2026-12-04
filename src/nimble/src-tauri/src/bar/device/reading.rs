use super::reading_types::{Audio, Battery, Clock, DisplayAwake, Power, Snapshot};

pub(super) trait Reader {
    fn clock(&self) -> Option<Clock>;
    fn battery(&self) -> Option<Battery>;
    fn audio(&self) -> Option<Audio>;
    fn write_volume(&self, scalar: f32) -> Result<(), DeviceError>;
    fn set_muted(&self, muted: bool) -> Result<(), DeviceError>;
}

#[derive(Clone, Copy)]
pub(super) enum Refresh {
    All,
    Clock,
    Battery,
    Audio,
}

/// Visibility of the three summaries on a display, independent of its open detail.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::bar) struct Interests {
    pub clock: bool,
    pub battery: bool,
    pub volume: bool,
}

#[cfg(target_os = "macos")]
impl Interests {
    pub fn from_display(display: &crate::bar::Display) -> Self {
        let enabled = |id| {
            display
                .widgets
                .iter()
                .find(|widget| widget.id == id)
                .is_none_or(|widget| widget.enabled)
        };
        Self {
            clock: enabled("clock"),
            battery: enabled("battery"),
            volume: enabled("volume"),
        }
    }

    pub fn newly_visible(self, previous: Self) -> bool {
        (self.clock && !previous.clock)
            || (self.battery && !previous.battery)
            || (self.volume && !previous.volume)
    }
}

#[derive(Default)]
pub(in crate::bar) struct Changes {
    clock: bool,
    battery: bool,
    volume: bool,
    detail: bool,
    display_awake: bool,
}

impl Changes {
    #[cfg(all(test, target_os = "macos"))]
    pub fn battery_only() -> Self {
        Self {
            battery: true,
            detail: true,
            ..Self::default()
        }
    }

    pub fn display_awake() -> Self {
        Self {
            display_awake: true,
            ..Self::default()
        }
    }

    pub fn any(&self) -> bool {
        self.clock || self.battery || self.volume || self.detail || self.display_awake
    }

    pub fn affects(&self, interests: Interests, panel_open: bool) -> bool {
        // The cup is independent of which device widgets are configured.
        self.display_awake
            || (panel_open && self.any())
            || (interests.clock && self.clock)
            || (interests.battery && self.battery)
            || (interests.volume && self.volume)
    }
}

fn clock_summary(clock: &Clock) -> (&str, i64, i32) {
    (&clock.time, clock.minute_ms, clock.offset_seconds)
}

fn volume_summary(audio: Option<&Audio>) -> (Option<u8>, bool) {
    (
        audio.and_then(|audio| audio.volume),
        audio.is_some_and(|audio| audio.muted == Some(true)),
    )
}

impl Snapshot {
    /// Advance the revision only when something a bar or panel could show changed.
    pub(super) fn refresh(&mut self, reader: &impl Reader, change: Refresh) -> Changes {
        let mut next = self.sample.clone();
        if matches!(change, Refresh::All | Refresh::Clock) {
            next.clock = reader.clock();
        }
        if matches!(change, Refresh::All | Refresh::Battery) {
            next.battery = reader.battery();
        }
        if matches!(change, Refresh::All | Refresh::Audio) {
            next.audio = reader.audio();
        }
        let changes = Changes {
            clock: self.sample.clock.as_ref().map(clock_summary)
                != next.clock.as_ref().map(clock_summary),
            battery: self.sample.battery != next.battery,
            // The initial device sample mounts the unavailable-volume trigger too,
            // even if an assertion already advanced the revision.
            volume: (self.sample.clock.is_none() && next.clock.is_some())
                || volume_summary(self.sample.audio.as_ref())
                    != volume_summary(next.audio.as_ref()),
            detail: self.sample != next,
            display_awake: false,
        };
        if changes.any() {
            self.sample = next;
            self.revision += 1;
        }
        changes
    }

    /// Publish a change to display awake without sampling the other sources.
    pub(super) fn set_display_awake(&mut self, awake: Option<DisplayAwake>) -> Changes {
        if self.sample.display_awake == awake {
            return Changes::default();
        }
        self.sample.display_awake = awake;
        self.revision += 1;
        Changes::display_awake()
    }
}

/// Interprets IOPS's signed estimates, which use negative values for no estimate.
pub(super) fn power_status(
    on_ac: bool,
    charging: bool,
    charged: bool,
    until_full: Option<i64>,
    remaining_seconds: f64,
) -> Power {
    if !on_ac {
        return Power::Discharging {
            minutes: (remaining_seconds.is_finite() && remaining_seconds >= 0.0)
                .then(|| (remaining_seconds / 60.0).ceil() as u32),
        };
    }
    if charging {
        Power::Charging {
            minutes: until_full.and_then(|minutes| u32::try_from(minutes).ok()),
        }
    } else if charged {
        Power::Charged
    } else {
        Power::PluggedIn
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeviceError {
    InvalidVolume,
    NoOutput,
    OutputChanged,
    NoControl(&'static str),
    WriteFailed(&'static str),
}

impl std::fmt::Display for DeviceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidVolume => formatter.write_str("Volume must be between 0 and 100."),
            Self::NoOutput => formatter.write_str("There is no default sound output."),
            Self::OutputChanged => formatter.write_str("The default sound output has changed."),
            Self::NoControl(name) => write!(formatter, "This output has no {name} control."),
            Self::WriteFailed(name) => {
                write!(formatter, "Could not change {name} for this output.")
            }
        }
    }
}

/// Prevents a queued command from being redirected to another output.
pub(super) fn require_output(current: u32, expected: u32) -> Result<(), DeviceError> {
    if current == expected {
        Ok(())
    } else {
        Err(DeviceError::OutputChanged)
    }
}

/// Validates IPC input before writing the native volume scalar.
pub(super) fn set_volume(reader: &impl Reader, percent: u8) -> Result<(), DeviceError> {
    if percent > 100 {
        return Err(DeviceError::InvalidVolume);
    }
    reader.write_volume(f32::from(percent) / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct FakeReader {
        minute_ms: i64,
        battery: Option<Battery>,
        calls: Cell<u8>,
        volume: Cell<Option<f32>>,
        muted: Cell<bool>,
        error: Option<DeviceError>,
    }

    impl Reader for FakeReader {
        fn clock(&self) -> Option<Clock> {
            self.calls.set(self.calls.get() | 1);
            Some(Clock {
                time: "09:30".into(),
                minute_ms: self.minute_ms,
                offset_seconds: 0,
                first_weekday: 1,
            })
        }

        fn battery(&self) -> Option<Battery> {
            self.calls.set(self.calls.get() | 2);
            self.battery.clone()
        }

        fn audio(&self) -> Option<Audio> {
            self.calls.set(self.calls.get() | 4);
            Some(Audio {
                output_id: 2,
                name: Some("Speakers".into()),
                volume: self.volume.get().map(|value| (value * 100.0).round() as u8),
                volume_settable: true,
                muted: Some(self.muted.get()),
                mute_settable: true,
            })
        }

        fn write_volume(&self, scalar: f32) -> Result<(), DeviceError> {
            if let Some(error) = self.error {
                return Err(error);
            }
            self.volume.set(Some(scalar));
            Ok(())
        }

        fn set_muted(&self, muted: bool) -> Result<(), DeviceError> {
            if let Some(error) = self.error {
                return Err(error);
            }
            self.muted.set(muted);
            Ok(())
        }
    }

    #[test]
    fn refreshes_only_the_source_that_changed_and_skips_duplicates() {
        let mut snapshot = Snapshot::default();
        let mut reader = FakeReader::default();
        assert!(snapshot.refresh(&reader, Refresh::All).any());
        assert_eq!(reader.calls.replace(0), 7);
        assert_eq!(snapshot.sample.battery, None);
        assert_eq!(snapshot.revision, 1);
        assert!(!snapshot.refresh(&reader, Refresh::Battery).any());
        assert_eq!(reader.calls.replace(0), 2);
        reader.battery = Some(Battery {
            percent: 99,
            power: Power::Charged,
        });
        let changes = snapshot.refresh(&reader, Refresh::Battery);
        assert!(changes.affects(
            Interests {
                battery: true,
                ..Interests::default()
            },
            false
        ));
        assert!(!changes.affects(
            Interests {
                volume: true,
                ..Interests::default()
            },
            false
        ));
        assert!(changes.affects(Interests::default(), true));
        assert_eq!(reader.calls.replace(0), 2);
        reader.minute_ms = 60_000;
        assert!(snapshot.refresh(&reader, Refresh::Clock).any());
        assert_eq!(reader.calls.replace(0), 1);
        reader.muted.set(true);
        assert!(snapshot.refresh(&reader, Refresh::Audio).any());
        assert_eq!(reader.calls.replace(0), 4);
        assert!(!snapshot.refresh(&reader, Refresh::Audio).any());
        assert_eq!(snapshot.revision, 4);
    }

    #[test]
    fn publishes_display_awake_on_change_and_keeps_it_across_device_refreshes() {
        let mut snapshot = Snapshot::default();
        let reader = FakeReader::default();
        let awake = Some(DisplayAwake {
            since_ms: 123,
            stop_chord: Some("alt+KeyC".into()),
        });
        assert!(!snapshot.set_display_awake(None).any());
        assert!(
            snapshot
                .set_display_awake(awake.clone())
                .affects(Interests::default(), false)
        );
        assert!(!snapshot.set_display_awake(awake.clone()).any());
        assert_eq!(snapshot.revision, 1);
        let changes = snapshot.refresh(&reader, Refresh::All);
        assert!(changes.affects(
            Interests {
                volume: true,
                ..Interests::default()
            },
            false
        ));
        assert!(!changes.affects(Interests::default(), false));
        assert_eq!(snapshot.sample.display_awake, awake);
        assert_eq!(
            serde_json::to_value(&snapshot).unwrap()["displayAwake"],
            serde_json::json!({ "sinceMs": 123, "stopChord": "alt+KeyC" })
        );
        assert!(
            snapshot
                .set_display_awake(None)
                .affects(Interests::default(), false)
        );
        assert_eq!(snapshot.revision, 3);
        assert!(serde_json::to_value(&snapshot).unwrap()["displayAwake"].is_null());
    }

    #[test]
    fn interprets_estimates_only_for_the_current_power_state() {
        assert_eq!(
            power_status(false, false, false, Some(5), 61.0),
            Power::Discharging { minutes: Some(2) }
        );
        assert_eq!(
            power_status(false, false, false, None, -1.0),
            Power::Discharging { minutes: None }
        );
        assert_eq!(
            power_status(true, true, false, Some(12), -2.0),
            Power::Charging { minutes: Some(12) }
        );
        assert_eq!(
            power_status(true, true, false, Some(-1), -2.0),
            Power::Charging { minutes: None }
        );
        assert_eq!(power_status(true, false, true, None, -2.0), Power::Charged);
        assert_eq!(
            power_status(true, false, false, None, -2.0),
            Power::PluggedIn
        );
    }

    #[test]
    fn a_power_source_change_at_the_same_charge_is_shown() {
        let mut snapshot = Snapshot::default();
        let mut reader = FakeReader::default();
        let interests = Interests {
            battery: true,
            ..Interests::default()
        };
        let states = [
            power_status(false, false, false, None, 3_600.0),
            power_status(true, false, false, None, -2.0),
            power_status(true, false, true, None, -2.0),
            power_status(false, false, true, None, -1.0),
        ];
        assert_eq!(
            states,
            [
                Power::Discharging { minutes: Some(60) },
                Power::PluggedIn,
                Power::Charged,
                Power::Discharging { minutes: None },
            ]
        );
        for power in states {
            reader.battery = Some(Battery {
                percent: 100,
                power,
            });
            assert!(
                snapshot
                    .refresh(&reader, Refresh::Battery)
                    .affects(interests, false)
            );
            assert_eq!(snapshot.sample.battery, reader.battery);
        }
        assert!(
            !snapshot
                .refresh(&reader, Refresh::Battery)
                .affects(interests, false)
        );
    }

    #[test]
    fn rejects_writes_intended_for_a_different_output() {
        assert_eq!(require_output(2, 2), Ok(()));
        assert_eq!(require_output(3, 2), Err(DeviceError::OutputChanged));
    }

    #[test]
    fn sets_volume_and_mute_and_propagates_unavailable_controls() {
        let reader = FakeReader::default();
        assert_eq!(set_volume(&reader, 101), Err(DeviceError::InvalidVolume));
        assert_eq!(reader.volume.get(), None);
        assert_eq!(set_volume(&reader, 47), Ok(()));
        assert_eq!(reader.volume.get(), Some(0.47));
        assert_eq!(reader.set_muted(true), Ok(()));
        assert!(reader.muted.get());
        for error in [
            DeviceError::NoOutput,
            DeviceError::NoControl("volume"),
            DeviceError::WriteFailed("volume"),
        ] {
            let reader = FakeReader {
                error: Some(error),
                ..FakeReader::default()
            };
            assert_eq!(set_volume(&reader, 100), Err(error));
            assert_eq!(reader.set_muted(true), Err(error));
        }
    }
}
