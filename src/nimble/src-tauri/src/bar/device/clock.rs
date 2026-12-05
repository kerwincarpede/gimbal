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
    let reset_system = || unsafe { CFTimeZoneResetSystem() };
    read_system(now, reset_system, CFTimeZone::system)
}

fn read_system(
    now: f64,
    reset_system: impl FnOnce(),
    copy_system: impl FnOnce() -> CFTimeZone,
) -> Option<Clock> {
    reset_system();
    read_in_zone(now, &copy_system())
}

fn read_in_zone(now: f64, zone: &CFTimeZone) -> Option<Clock> {
    let locale = owned(unsafe { CFLocaleCopyCurrent() });
    let formatter = owned(unsafe {
        CFDateFormatterCreate(
            null(),
            locale.as_ref().map_or(null(), TCFType::as_CFTypeRef),
            0,
            1,
        )
    })?;
    let minute = (now / 60.0).floor() * 60.0;
    unsafe {
        CFDateFormatterSetProperty(
            formatter.as_CFTypeRef(),
            kCFDateFormatterTimeZone,
            zone.as_CFTypeRef(),
        )
    };
    let time = unsafe {
        CFDateFormatterCreateStringWithAbsoluteTime(null(), formatter.as_CFTypeRef(), minute)
    };
    if time.is_null() {
        return None;
    }
    let time = unsafe { CFString::wrap_under_create_rule(time) }.to_string();
    let calendar = owned(unsafe { CFCalendarCopyCurrent() });
    let first_weekday = calendar.map_or(1, |calendar| unsafe {
        CFCalendarGetFirstWeekday(calendar.as_CFTypeRef())
    });
    Some(Clock {
        time,
        minute_ms: ((minute + UNIX_EPOCH_OFFSET) * 1000.0) as i64,
        offset_seconds: zone.seconds_from_gmt(CFDate::new(minute)) as i32,
        first_weekday: (first_weekday - 1).rem_euclid(7) as u8,
    })
}

fn owned(value: CFTypeRef) -> Option<CFType> {
    (!value.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(value) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_zone_change_moves_native_time_and_offset_together_across_midnight() {
        let system_offset = Cell::new(0.0);
        let cached_offset = Cell::new(None);
        let reset = || cached_offset.set(None);
        let copy = || {
            let offset = cached_offset.get().unwrap_or_else(|| system_offset.get());
            cached_offset.set(Some(offset));
            CFTimeZone::new(offset)
        };
        let now = 23.5 * 3600.0;
        let before = read_system(now, reset, copy).unwrap();
        system_offset.set(3600.0);
        let after = read_system(now, reset, copy).unwrap();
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
