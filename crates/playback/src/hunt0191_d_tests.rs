//! Break-it hunt M108 Area D: web player trim and seek thresholds.

#![allow(clippy::unwrap_used, clippy::expect_used)]

/// Trim times are stored in milliseconds and parsed to the millisecond. The
/// 0.1 s seek no-op threshold in `apply_seek_to_element` skips the
/// `MediaSeek { ms: trim.start_ms }` the runtime sends for a clip trimmed by
/// 50 ms, so the clip plays from 0 with the trimmed audio/video included (and
/// a seek to 50 ms is silently ignored too).
#[test]
#[ignore = "M108 Part B b1: break-it hunt finding D7"]
fn hunt0191_d_trim_start_under_the_seek_noop_is_ignored() {
    let trim_start_ms = 50u64;
    let seconds = trim_start_ms as f64 / 1000.0;
    assert_eq!(crate::clamped_seek_secs(seconds, Some(10.0)), seconds);
    assert!(
        crate::seek_reachable_clamped(&[(0.0, 10.0)], seconds, Some(10.0)),
        "a normal server can reach 50 ms"
    );
    assert!(
        crate::seek_moves(0.0, seconds),
        "the web player must seek from 0 to a 50 ms trim start, not skip it"
    );
}
