//! The system short time format and locale week settings.

use std::ptr::null;

use core_foundation::{
    base::{CFType, CFTypeRef, TCFType},
    date::CFDate,
    string::{CFString, CFStringRef},
    timezone::{CFTimeZone, CFTimeZoneResetSystem},
};

use super::reading_types::Clock;

const UNIX_EPOCH_OFFSET: f64 = 978_307_200.0;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFLocaleCopyCurrent() -> CFTypeRef;
    fn CFCalendarCopyCurrent() -> CFTypeRef;
    fn CFCalendarGetFirstWeekday(calendar: CFTypeRef) -> isize;
    fn CFDateFormatterCreate(
        allocator: CFTypeRef,
        locale: CFTypeRef,
        date_style: isize,
        time_style: isize,
    ) -> CFTypeRef;
    static kCFDateFormatterTimeZone: CFStringRef;
    fn CFDateFormatterSetProperty(formatter: CFTypeRef, key: CFStringRef, value: CFTypeRef);
    fn CFDateFormatterCreateStringWithAbsoluteTime(
        allocator: CFTypeRef,
        formatter: CFTypeRef,
        time: f64,
    ) -> CFStringRef;
}

pub(super) fn read(now: f64) -> Option<Clock> {
    // SAFETY: Reset releases the cache, not references held by any callers.
    let reset_system = || unsafe { CFTimeZoneResetSystem() };
    read_system(now, reset_system, CFTimeZone::system)
}

fn read_system(
    now: f64,
    reset_system: impl FnOnce(),
    copy_system: impl FnOnce() -> CFTimeZone,
) -> Option<Clock> {
    // CopySystem caches the zone until explicitly reset. This runs only
    // on the minute or on show, not on battery or sound notifications.
    reset_system();
    read_in_zone(now, &copy_system())
}

fn read_in_zone(now: f64, zone: &CFTimeZone) -> Option<Clock> {
    // SAFETY: Both Copy calls return owned CF objects. A null locale selects the
    // current locale, including the system's 12-/24-hour override.
    let locale = owned(unsafe { CFLocaleCopyCurrent() });
    // kCFDateFormatterNoStyle (0) and kCFDateFormatterShortStyle (1).
    let formatter = owned(unsafe {
        CFDateFormatterCreate(
            null(),
            locale.as_ref().map_or(null(), TCFType::as_CFTypeRef),
            0,
            1,
        )
    })?;
    let minute = (now / 60.0).floor() * 60.0;
    // SAFETY: The format property expects a CFTimeZone and retains it. Use the
    // same zone for the UTC offset rather than relying on the webview's zone.
    unsafe {
        CFDateFormatterSetProperty(
            formatter.as_CFTypeRef(),
            kCFDateFormatterTimeZone,
            zone.as_CFTypeRef(),
        )
    };
    // SAFETY: The formatter stays alive and the returned string is owned.
    let time = unsafe {
        CFDateFormatterCreateStringWithAbsoluteTime(null(), formatter.as_CFTypeRef(), minute)
    };
    if time.is_null() {
        return None;
    }
    let time = unsafe { CFString::wrap_under_create_rule(time) }.to_string();
    let calendar = owned(unsafe { CFCalendarCopyCurrent() });
    let first_weekday = calendar.map_or(1, |calendar| {
        // SAFETY: This is the live calendar returned by CFCalendarCopyCurrent.
        unsafe { CFCalendarGetFirstWeekday(calendar.as_CFTypeRef()) }
    });
    Some(Clock {
        time,
        minute_ms: ((minute + UNIX_EPOCH_OFFSET) * 1000.0) as i64,
        offset_seconds: zone.seconds_from_gmt(CFDate::new(minute)) as i32,
        first_weekday: (first_weekday - 1).rem_euclid(7) as u8,
    })
}

fn owned(value: CFTypeRef) -> Option<CFType> {
    // SAFETY: Only used for the owned results of CF Copy/Create calls above.
    (!value.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(value) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_zone_change_moves_native_time_and_offset_together_across_midnight() {
        // Simulate CoreFoundation's cached system lookup without changing this Mac.
        let system_offset = Cell::new(0.0);
        let cached_offset = Cell::new(None);
        let reset = || cached_offset.set(None);
        let copy = || {
            let offset = cached_offset.get().unwrap_or_else(|| system_offset.get());
            cached_offset.set(Some(offset));
            CFTimeZone::new(offset)
        };
        // 23:30 UTC, with two successive local zones and no change to the instant.
        let now = 23.5 * 3600.0;
        let before = read_system(now, reset, copy).unwrap();
        system_offset.set(3600.0);
        let after = read_system(now, reset, copy).unwrap();
        // 00:30 in the new zone, whatever the current locale's time format.
        let next_hour = read_in_zone(now + 3600.0, &CFTimeZone::new(0.0)).unwrap();
        assert_eq!(after.time, next_hour.time);
        assert_ne!(before.time, after.time);
        assert_eq!(before.minute_ms, after.minute_ms);
        assert_eq!(before.offset_seconds, 0);
        assert_eq!(after.offset_seconds, 3600);
        let day =
            |clock: Clock| (clock.minute_ms / 1000 + i64::from(clock.offset_seconds)) / 86_400;
        assert_eq!(day(after), day(before) + 1);
    }
}
