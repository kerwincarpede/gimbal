use super::reading_types::{Audio, Battery, Clock, Power, Snapshot};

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

impl Snapshot {
    /// Advance the revision only when something the bar or panel can show changed.
    pub(super) fn refresh(&mut self, reader: &impl Reader, change: Refresh) -> bool {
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
        if self.sample == next {
            return false;
        }
        self.sample = next;
        self.revision += 1;
        true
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
        Power::OnPower
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum DeviceError {
    InvalidVolume,
    NoOutput,
    NoControl(&'static str),
    WriteFailed(&'static str),
}

impl std::fmt::Display for DeviceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidVolume => formatter.write_str("Volume must be between 0 and 100."),
            Self::NoOutput => formatter.write_str("There is no default sound output."),
            Self::NoControl(name) => write!(formatter, "This output has no {name} control."),
            Self::WriteFailed(name) => {
                write!(formatter, "Could not change {name} for this output.")
            }
        }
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
        assert!(snapshot.refresh(&reader, Refresh::All));
        assert_eq!(reader.calls.replace(0), 7);
        assert_eq!(snapshot.sample.battery, None);
        assert_eq!(snapshot.revision, 1);
        assert!(!snapshot.refresh(&reader, Refresh::Battery));
        assert_eq!(reader.calls.replace(0), 2);
        reader.battery = Some(Battery {
            percent: 99,
            power: Power::Charged,
        });
        assert!(snapshot.refresh(&reader, Refresh::Battery));
        assert_eq!(reader.calls.replace(0), 2);
        reader.minute_ms = 60_000;
        assert!(snapshot.refresh(&reader, Refresh::Clock));
        assert_eq!(reader.calls.replace(0), 1);
        reader.muted.set(true);
        assert!(snapshot.refresh(&reader, Refresh::Audio));
        assert_eq!(reader.calls.replace(0), 4);
        assert!(!snapshot.refresh(&reader, Refresh::Audio));
        assert_eq!(snapshot.revision, 4);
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
        assert_eq!(power_status(true, false, false, None, -2.0), Power::OnPower);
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
