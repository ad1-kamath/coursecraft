//! The time of day in every build of the editor: `SystemTime` panics in a browser.

/// Seconds since 1970, UTC.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Seconds since 1970, UTC.
#[cfg(target_arch = "wasm32")]
pub(crate) fn unix_seconds() -> u64 {
    (js_sys::Date::now() / 1000.0).max(0.0) as u64
}

/// How far local time is ahead of UTC at `unix_seconds`, in seconds; 0 when unknown.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn utc_offset_seconds(unix_seconds: i64) -> i64 {
    use chrono::TimeZone as _;
    chrono::Local
        .timestamp_opt(unix_seconds, 0)
        .single()
        .map_or(0, |at| i64::from(at.offset().local_minus_utc()))
}

/// How far local time is ahead of UTC at `unix_seconds`, in seconds; 0 when unknown.
#[cfg(target_arch = "wasm32")]
pub(crate) fn utc_offset_seconds(unix_seconds: i64) -> i64 {
    let at = js_sys::Date::new_0();
    at.set_time(unix_seconds as f64 * 1000.0);
    // UTC minus local time, in minutes; not a number for a date out of range.
    let minutes = at.get_timezone_offset();
    if minutes.is_finite() {
        (-minutes * 60.0) as i64
    } else {
        0
    }
}
