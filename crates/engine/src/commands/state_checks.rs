//! Explicit input checks for state commands. They run before the course is
//! changed, so a bad state or extra is refused even when the course is already
//! invalid (where `keep_valid` does not check).

use std::collections::BTreeSet;

use coursecraft_course::{StateDef, StateExtra, StateExtraKind, is_safe_media_path};

use super::bad;
use crate::Result;

const LIMIT: f32 = 100_000.0;

fn check_unit_opacity(cmd: &str, v: f32) -> Result<()> {
    if !v.is_finite() || !(0.0..=1.0).contains(&v) {
        return Err(bad(cmd, "opacity must be a finite number in 0..=1"));
    }
    Ok(())
}

fn check_rotation(cmd: &str, v: f32) -> Result<()> {
    if !v.is_finite() || !(0.0..360.0).contains(&v) {
        return Err(bad(cmd, "rotation must be a finite number in 0..360"));
    }
    Ok(())
}

fn check_color(cmd: &str, c: &coursecraft_course::Color) -> Result<()> {
    if !c.is_valid() {
        return Err(bad(
            cmd,
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", c.0),
        ));
    }
    Ok(())
}

/// Check one state extra: id, frame, opacity, rotation, colors and image path.
/// An empty id is allowed only when `allow_empty_id` is set (the command will
/// give it a new id).
pub(super) fn validate_state_extra(
    cmd: &str,
    extra: &StateExtra,
    allow_empty_id: bool,
) -> Result<()> {
    if !(allow_empty_id && extra.id.trim().is_empty()) {
        // The same rule `validate` uses for extra ids: 1..=128 of [A-Za-z0-9_-].
        let ok = !extra.id.is_empty()
            && extra.id.len() <= 128
            && extra
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !ok {
            return Err(bad(
                cmd,
                format!(
                    "extra id {:?} must be 1-128 chars of [A-Za-z0-9_-]",
                    extra.id
                ),
            ));
        }
    }
    let f = &extra.frame;
    let coord = |v: f32| v.is_finite() && v.abs() <= LIMIT;
    let extent = |v: f32| v.is_finite() && v > 0.0 && v <= LIMIT;
    if !coord(f.x) || !coord(f.y) || !extent(f.w) || !extent(f.h) {
        return Err(bad(
            cmd,
            "extra frame must be finite, x and y within ±100000, w and h in (0, 100000]",
        ));
    }
    check_unit_opacity(cmd, extra.opacity)?;
    check_rotation(cmd, extra.rotation)?;
    match &extra.kind {
        StateExtraKind::Shape { fill, .. } => check_color(cmd, fill)?,
        StateExtraKind::Text { style, .. } => check_color(cmd, &style.color)?,
        StateExtraKind::Image { src, .. } => {
            if src.trim().is_empty() || !is_safe_media_path(src) {
                return Err(bad(
                    cmd,
                    format!("extra image src {src:?} must be a safe relative path"),
                ));
            }
        }
        StateExtraKind::Path { .. } => {}
    }
    Ok(())
}

fn check_exclusive_pairs(cmd: &str, s: &StateDef) -> Result<()> {
    for (field, set, clear) in [
        ("fill_style", s.fill_style.is_some(), s.clear_fill_style),
        ("outline", s.outline.is_some(), s.clear_outline),
        ("shadow", s.shadow.is_some(), s.clear_shadow),
        ("glow", s.glow.is_some(), s.clear_glow),
        ("crop", s.crop.is_some(), s.clear_crop),
        ("image_shape", s.image_shape.is_some(), s.clear_image_shape),
    ] {
        if set && clear {
            return Err(bad(
                cmd,
                format!("state cannot both set {field} and clear_{field}"),
            ));
        }
    }
    Ok(())
}

/// Check a whole state definition before it replaces an existing one.
pub(crate) fn validate_state_def(cmd: &str, s: &StateDef) -> Result<()> {
    // `validate` errors only on `normal`; `hidden` is a warning, so it is allowed.
    if s.name == "normal" {
        return Err(bad(cmd, "`normal` is built in and cannot be redefined"));
    }
    check_exclusive_pairs(cmd, s)?;
    if let Some(c) = &s.fill {
        check_color(cmd, c)?;
    }
    if let Some(ts) = &s.text_style {
        check_color(cmd, &ts.color)?;
    }
    if let Some(o) = s.opacity {
        check_unit_opacity(cmd, o)?;
    }
    if let Some(r) = s.rotation {
        check_rotation(cmd, r)?;
    }
    if let Some(f) = s.frame {
        let coord = |v: f32| v.is_finite() && v.abs() <= LIMIT;
        let extent = |v: f32| {
            v.is_finite() && (coursecraft_course::MIN_STATE_FRAME_SIZE..=LIMIT).contains(&v)
        };
        if !coord(f.x) || !coord(f.y) || !extent(f.w) || !extent(f.h) {
            return Err(bad(
                cmd,
                "state frame must be finite, x and y within ±100000, w and h in 1..=100000",
            ));
        }
    }
    if s.extras.len() > coursecraft_course::MAX_STATE_EXTRAS {
        return Err(bad(
            cmd,
            format!(
                "a state may have at most {} extras",
                coursecraft_course::MAX_STATE_EXTRAS
            ),
        ));
    }
    let mut seen = BTreeSet::new();
    for extra in &s.extras {
        validate_state_extra(cmd, extra, false)?;
        if !seen.insert(extra.id.as_str()) {
            return Err(bad(cmd, format!("duplicate extra id {:?}", extra.id)));
        }
    }
    Ok(())
}
