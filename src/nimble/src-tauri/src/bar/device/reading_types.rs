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

/// A sound output the Volume panel can switch to, mirrored by `DeviceOutputChoice`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[serde(rename_all = "camelCase")]
pub(crate) struct OutputChoice {
    pub id: u32,
    pub name: String,
}

/// The battery's wear, read only when the Battery panel opens. Mirrored by
/// `DeviceBatteryHealth`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[serde(rename_all = "camelCase")]
pub(crate) struct BatteryHealth {
    pub cycle_count: Option<u32>,
    /// Full charge capacity as a percentage of the design capacity.
    pub max_capacity: Option<u8>,
    pub condition: Option<Condition>,
    /// The battery's temperature in whole degrees Celsius.
    pub temperature: Option<u8>,
}

/// What macOS says about the battery, mirrored by `DeviceBatteryCondition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[serde(rename_all = "camelCase")]
pub(crate) enum Condition {
    Normal,
    ServiceRecommended,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
impl BatteryHealth {
    /// Reads the registry's numbers from the top level, then from the nested
    /// `BatteryData` dictionary where newer macOS keeps them.
    pub(super) fn from_registry(
        top: impl Fn(&str) -> Option<i64>,
        nested: impl Fn(&str) -> Option<i64>,
        health: Option<&str>,
        health_condition: Option<&str>,
    ) -> Option<Self> {
        let number = |key: &str| top(key).or_else(|| nested(key));
        Self::from_readings(
            number("CycleCount"),
            number("NominalChargeCapacity").or_else(|| number("AppleRawMaxCapacity")),
            number("DesignCapacity"),
            health,
            health_condition,
            number("Temperature").or_else(|| number("VirtualTemperature")),
        )
    }

    /// Works the panel's figures out from IOKit's raw values. `health` is
    /// the power source's `BatteryHealth` and `health_condition` its
    /// `BatteryHealthCondition`, which macOS sets only when service is due.
    pub(super) fn from_readings(
        cycle_count: Option<i64>,
        full_mah: Option<i64>,
        design_mah: Option<i64>,
        health: Option<&str>,
        health_condition: Option<&str>,
        temperature_centi_c: Option<i64>,
    ) -> Option<Self> {
        let cycle_count = cycle_count.and_then(|count| u32::try_from(count).ok());
        let max_capacity = full_mah
            .zip(design_mah.filter(|&design| design > 0))
            .filter(|&(full, _)| full >= 0)
            .map(|(full, design)| (100.0 * full as f64 / design as f64).round().min(100.0) as u8);
        // The smart battery reports hundredths of a degree.
        let temperature = temperature_centi_c
            .filter(|centi| (0..=10_000).contains(centi))
            .map(|centi| (centi as f64 / 100.0).round() as u8);
        let condition = if health_condition.is_some_and(|text| !text.trim().is_empty()) {
            Some(Condition::ServiceRecommended)
        } else {
            match health {
                Some("Good") => Some(Condition::Normal),
                Some(_) => Some(Condition::ServiceRecommended),
                None => None,
            }
        };
        (cycle_count.is_some() || max_capacity.is_some() || condition.is_some()).then_some(Self {
            cycle_count,
            max_capacity,
            condition,
            temperature,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_health_reads_the_top_level_or_the_nested_battery_data() {
        use std::collections::HashMap;
        let lookup = |pairs: &[(&'static str, i64)]| {
            let map: HashMap<&'static str, i64> = pairs.iter().copied().collect();
            move |key: &str| map.get(key).copied()
        };
        // Older shape: everything at the top level.
        let flat = BatteryHealth::from_registry(
            lookup(&[
                ("CycleCount", 100),
                ("NominalChargeCapacity", 4_500),
                ("DesignCapacity", 5_000),
                ("Temperature", 3_050),
            ]),
            lookup(&[]),
            Some("Good"),
            None,
        )
        .unwrap();
        assert_eq!(
            (flat.cycle_count, flat.max_capacity, flat.temperature),
            (Some(100), Some(90), Some(31))
        );
        // Newer shape: the cycle count is on top, the capacities are nested,
        // and the temperature is absent.
        let nested = BatteryHealth::from_registry(
            lookup(&[("CycleCount", 214)]),
            lookup(&[("AppleRawMaxCapacity", 4_550), ("DesignCapacity", 5_000)]),
            Some("Good"),
            None,
        )
        .unwrap();
        assert_eq!(
            (nested.cycle_count, nested.max_capacity, nested.temperature),
            (Some(214), Some(91), None)
        );
        assert_eq!(nested.condition, Some(Condition::Normal));
    }

    #[test]
    fn battery_health_reads_cycles_capacity_and_condition() {
        assert_eq!(
            BatteryHealth::from_readings(
                Some(312),
                Some(4_380),
                Some(5_000),
                Some("Good"),
                None,
                Some(3_149)
            ),
            Some(BatteryHealth {
                cycle_count: Some(312),
                max_capacity: Some(88),
                condition: Some(Condition::Normal),
                temperature: Some(31),
            })
        );
        let worn = BatteryHealth::from_readings(
            Some(-1),
            Some(5_200),
            Some(5_000),
            Some("Good"),
            Some("Check Battery"),
            Some(-5),
        )
        .unwrap();
        assert_eq!(worn.temperature, None);
        assert_eq!(worn.cycle_count, None);
        assert_eq!(worn.max_capacity, Some(100));
        assert_eq!(worn.condition, Some(Condition::ServiceRecommended));
        assert_eq!(
            BatteryHealth::from_readings(None, Some(10), Some(0), Some("Fair"), Some(" "), None)
                .unwrap()
                .condition,
            Some(Condition::ServiceRecommended)
        );
        assert_eq!(
            BatteryHealth::from_readings(None, None, Some(5_000), None, None, None),
            None
        );
    }
}
