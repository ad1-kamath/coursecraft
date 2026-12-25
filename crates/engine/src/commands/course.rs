//! Course-level, view/guides, resources, glossary, variable, and undo/redo commands.

use std::collections::{BTreeMap, HashSet};

use coursecraft_course::{
    ALL_THEME_COLOR_SLOTS, Autofit, BackgroundAudio, Color, Course, FontFace, FontStyle, Guide,
    Location, MAX_FONT_FACES, MAX_FONT_FAMILY_CHARS, MAX_PLAYER_PRESET_BYTES, Object, ObjectKind,
    PLAYER_PRESET_VERSION, Paragraph, PlayerPreset, QuizSettings, QuizTracking, Rect, Slide,
    SlidesViewedTracking, StateExtraKind, StringTarget, TextRun, TextStyle, Theme, Value,
    VariableDef, course_string_locations, find_in_course, normalize_hex, replace_in_target,
    string_mut,
};
use serde_json::{Value as Json, json};

use super::{
    MAX_TEXT, add_finish_button, bad, fresh_id, keep_valid, move_to, obj, opt, req, slide_mut,
    text, validate_color, validate_id,
};
use crate::{EngineError, Result, Session};

pub(super) fn course_info(s: &mut Session, _p: &Json) -> Result<Json> {
    Ok(json!({
        "title": s.course.title,
        "scenes": s.course.scenes.len(),
        "slides": s.course.slides().count(),
        "revision": s.revision,
        "can_undo": s.can_undo(),
        "can_redo": s.can_redo(),
    }))
}

pub(super) fn course_map(s: &mut Session, _p: &Json) -> Result<Json> {
    serde_json::to_value(coursecraft_course::course_map(&s.course))
        .map_err(|e| EngineError::Invalid(e.to_string()))
}

pub(super) fn course_validate(s: &mut Session, _p: &Json) -> Result<Json> {
    serde_json::to_value(s.validation_issues()).map_err(|e| EngineError::Invalid(e.to_string()))
}

pub(super) fn course_audit(s: &mut Session, _p: &Json) -> Result<Json> {
    serde_json::to_value(s.course.audit()).map_err(|e| EngineError::Invalid(e.to_string()))
}

pub(super) fn course_update(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.update";
    let was_valid = s.is_playable();
    let map = obj(C, p)?;
    if let Some(title) = opt::<String>(C, p, "title")? {
        let title = text(C, title, "title")?;
        if title.trim().is_empty() {
            return Err(bad(C, "title is empty"));
        }
        s.course.title = title;
    }
    if let Some(id) = opt::<String>(C, p, "id")? {
        validate_id(C, &id)?;
        s.course.id = id;
    }
    if let Some(v) = map.get("start_slide") {
        match v {
            Json::Null => s.course.start_slide = None,
            Json::String(id) => {
                if id.trim().is_empty() {
                    return Err(bad(C, "start_slide cannot be empty"));
                }
                s.course.start_slide = Some(id.clone());
            }
            _ => return Err(bad(C, "`start_slide`: expected string or null")),
        }
    }
    if let Some(v) = map.get("language") {
        match v {
            Json::Null => s.course.language = None,
            Json::String(tag) => {
                let tag = tag.trim();
                if tag.is_empty() {
                    s.course.language = None;
                } else if coursecraft_course::is_language_tag_valid(tag) {
                    s.course.language = Some(tag.to_owned());
                } else {
                    return Err(bad(C, "language is not a simple BCP 47 tag"));
                }
            }
            _ => return Err(bad(C, "`language`: expected string or null")),
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn course_set_default_shape(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.set_default_shape";
    let was_valid = s.is_playable();
    let sid: Option<String> = opt(C, p, "slide")?;
    let oid: Option<String> = opt(C, p, "object")?;
    let next_style: Option<coursecraft_course::DefaultShapeStyle> = match (sid, oid) {
        (Some(sid), Some(oid)) => {
            let slide = slide_mut(s, &sid)?;
            let (obj, _) = slide
                .object(&oid)
                .ok_or_else(|| EngineError::NotFound(format!("object {oid:?}")))?;
            let captured = coursecraft_course::DefaultShapeStyle::from_object(obj)
                .ok_or_else(|| EngineError::Invalid(format!("object {oid:?} is not a shape")))?;
            Some(captured)
        }
        (Some(_), None) | (None, Some(_)) => {
            return Err(bad(
                C,
                "both `slide` and `object` are required when capturing from an object",
            ));
        }
        (None, None) => opt(C, p, "style")?,
    };
    if s.course.editor.default_shape == next_style {
        s.skip_undo = true;
    } else {
        s.course.editor.default_shape = next_style;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "default_shape": s.course.editor.default_shape }))
}

pub(super) fn course_set_slide_size(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.set_slide_size";
    let was_valid = s.is_playable();
    let w: u32 = req(C, p, "w")?;
    let h: u32 = req(C, p, "h")?;
    let mode: String = req(C, p, "mode")?;
    let mode = match mode.as_str() {
        "scale" => crate::slide_size::ResizeMode::Scale,
        "fill" => crate::slide_size::ResizeMode::Fill,
        "keep" => crate::slide_size::ResizeMode::Keep,
        _ => return Err(bad(C, "`mode` must be \"scale\", \"fill\", or \"keep\"")),
    };
    if !crate::slide_size::size_in_bounds(w, h) {
        return Err(bad(C, "size must be 100..=7680 wide and 100..=4320 high"));
    }
    if !crate::slide_size::set_slide_size(&mut s.course, w, h, mode) {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "w": w, "h": h }))
}

pub(super) fn course_set_title(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.set_title";
    let was_valid = s.is_playable();
    let title = text(C, req(C, p, "title")?, "title")?;
    if title.trim().is_empty() {
        return Err(bad(C, "title is empty"));
    }
    s.course.title = title;
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn course_set_player(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.set_player";
    let was_valid = s.is_playable();
    if let Some(v) = opt::<bool>(C, p, "show_bar")? {
        s.course.player.show_bar = v;
    }
    if let Some(v) = opt::<bool>(C, p, "show_nav")? {
        s.course.player.show_nav = v;
    }
    if let Some(v) = opt::<bool>(C, p, "show_submit")? {
        s.course.player.show_submit = v;
    }
    if let Some(v) = opt::<bool>(C, p, "show_menu")? {
        s.course.player.show_menu = v;
    }
    if let Some(v) = opt::<bool>(C, p, "show_seekbar")? {
        s.course.player.show_seekbar = v;
    }
    if let Some(v) = opt::<bool>(C, p, "show_speed")? {
        s.course.player.show_speed = v;
    }
    if let Some(v) = opt::<bool>(C, p, "show_fullscreen")? {
        s.course.player.show_fullscreen = v;
    }
    if let Some(v) = opt::<bool>(C, p, "show_transcript")? {
        s.course.player.show_transcript = v;
    }
    if let Some(v) = opt::<bool>(C, p, "show_title")? {
        s.course.player.show_title = v;
    }
    if let Some(v) = opt::<bool>(C, p, "show_volume")? {
        s.course.player.show_volume = v;
    }
    if let Some(v) = opt::<bool>(C, p, "show_captions")? {
        s.course.player.show_captions = v;
    }
    // The course-wide "Swipe to navigate" switch sets both directions; the
    // per-direction keys set one (course settings and presets use either).
    if let Some(v) = opt::<bool>(C, p, "swipe_to_navigate")? {
        s.course.player.swipe_prev = v;
        s.course.player.swipe_next = v;
    }
    if let Some(v) = opt::<bool>(C, p, "swipe_prev")? {
        s.course.player.swipe_prev = v;
    }
    if let Some(v) = opt::<bool>(C, p, "swipe_next")? {
        s.course.player.swipe_next = v;
    }
    match obj(C, p)?.get("logo") {
        None => {}
        Some(Json::Null) => s.course.player.logo = None,
        Some(Json::String(src)) => {
            let src = text(C, src.clone(), "logo")?;
            if !coursecraft_course::is_image_src(&src) {
                return Err(bad(C, "`logo` must be a safe path to an image file"));
            }
            s.course.player.logo = Some(src);
        }
        Some(_) => return Err(bad(C, "`logo`: expected string or null")),
    }
    match obj(C, p)?.get("cover") {
        None => {}
        Some(Json::Null) => s.course.player.cover = None,
        Some(Json::String(src)) => {
            let src = text(C, src.clone(), "cover")?;
            if !coursecraft_course::is_image_src(&src) {
                return Err(bad(C, "`cover` must be a safe path to an image file"));
            }
            s.course.player.cover = Some(src);
        }
        Some(_) => return Err(bad(C, "`cover`: expected string or null")),
    }
    if let Some(v) = opt::<coursecraft_course::PlayerLayout>(C, p, "layout")? {
        s.course.player.layout = v;
    }
    if let Some(v) = opt::<coursecraft_course::NavMode>(C, p, "navigation")? {
        s.course.player.navigation = v;
    }
    if let Some(v) = opt::<coursecraft_course::NextRequirement>(C, p, "next_requires")? {
        check_next_requirement(s, C, &v)?;
        s.course.player.next_requires = v;
    }
    if let Some(v) = opt::<coursecraft_course::SeekbarBehaviour>(C, p, "seekbar")? {
        s.course.player.seekbar = v;
    }
    match obj(C, p)?.get("caption_style") {
        None => {}
        Some(Json::Null) => {
            s.course.player.caption_style = coursecraft_course::CaptionStyle::default()
        }
        Some(Json::Object(patch)) => {
            s.course.player.caption_style =
                patch_caption_style(C, &s.course.player.caption_style, patch)?;
        }
        Some(_) => return Err(bad(C, "`caption_style`: expected object or null")),
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// Apply a partial `caption_style` object over the current one. Numbers clamp
/// and colours that are not `#RRGGBB` are refused, so a typo is not saved.
fn patch_caption_style(
    c: &str,
    current: &coursecraft_course::CaptionStyle,
    patch: &serde_json::Map<String, Json>,
) -> Result<coursecraft_course::CaptionStyle> {
    const KEYS: [&str; 6] = [
        "font",
        "size_permille",
        "text_color",
        "background_color",
        "background_opacity",
        "position",
    ];
    if let Some(key) = patch.keys().find(|k| !KEYS.contains(&k.as_str())) {
        return Err(bad(
            c,
            format!("`caption_style.{key}` is not a caption setting"),
        ));
    }
    let number = |key: &str, fallback: i64| -> Result<i64> {
        match patch.get(key) {
            None => Ok(fallback),
            Some(v) => v
                .as_i64()
                .ok_or_else(|| bad(c, format!("`caption_style.{key}`: expected a whole number"))),
        }
    };
    let colour = |key: &str, fallback: &str| -> Result<String> {
        match patch.get(key) {
            None => Ok(fallback.to_owned()),
            Some(Json::String(v))
                if coursecraft_course::caption_style::parse_rgb(v.trim()).is_some() =>
            {
                Ok(v.trim().to_owned())
            }
            Some(_) => Err(bad(
                c,
                format!("`caption_style.{key}` must be a colour like #RRGGBB"),
            )),
        }
    };
    let font = match patch.get("font") {
        None => current.font.clone(),
        Some(Json::Null) => None,
        Some(Json::String(v)) => Some(v.clone()),
        Some(_) => return Err(bad(c, "`caption_style.font`: expected string or null")),
    };
    let position = match patch.get("position") {
        None => current.position,
        Some(v) => serde_json::from_value(v.clone())
            .map_err(|_| bad(c, "`caption_style.position` must be \"bottom\" or \"top\""))?,
    };
    Ok(coursecraft_course::CaptionStyle::sanitized(
        font,
        number("size_permille", i64::from(current.size_permille))?,
        &colour("text_color", &current.text_color)?,
        &colour("background_color", &current.background_color)?,
        number("background_opacity", i64::from(current.background_opacity))?,
        position,
    ))
}

/// Clear one per-slide player override (or all of them) on every slide, so the
/// course setting applies everywhere. Returns `{cleared}`, the slides changed.
pub(super) fn course_clear_slide_player_overrides(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.clear_slide_player_overrides";
    let was_valid = s.is_playable();
    let field: Option<String> = opt(C, p, "field")?;
    let fields: Vec<coursecraft_course::PlayerOverrideField> =
        match field {
            None => coursecraft_course::PlayerOverrideField::ALL.to_vec(),
            Some(key) => vec![coursecraft_course::PlayerOverrideField::from_key(&key).ok_or_else(
            || {
                bad(
                    C,
                    "`field` must be next_requires, show_bar, show_nav, show_submit, show_seekbar, show_menu, swipe_prev or swipe_next",
                )
            },
        )?],
        };
    let mut cleared = 0usize;
    for slide in s
        .course
        .scenes
        .iter_mut()
        .flat_map(|scene| scene.slides.iter_mut())
    {
        let Some(overrides) = slide.player.as_mut() else {
            continue;
        };
        let before = overrides.clone();
        for field in &fields {
            overrides.clear(*field);
        }
        if *overrides != before {
            cleared = cleared.saturating_add(1);
        }
        if overrides.is_empty() {
            slide.player = None;
        }
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "cleared": cleared }))
}

pub(super) fn course_set_strings(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.set_strings";
    const MAX_STRING_BYTES: usize = 2_000;
    let was_valid = s.is_playable();
    let map: serde_json::Map<String, Json> = req(C, p, "strings")?;
    let max_entries = coursecraft_course::CHROME_STRINGS.len().saturating_mul(2);
    if map.len() > max_entries {
        return Err(bad(
            C,
            format!("too many string entries (max {max_entries})"),
        ));
    }
    let mut updates = Vec::with_capacity(map.len());
    for (key, val) in &map {
        let default = coursecraft_course::chrome_string_default(key)
            .ok_or_else(|| bad(C, format!("unknown player string key {key:?}")))?;
        let next = match val {
            Json::Null => None,
            Json::String(v) => {
                if v.len() > MAX_STRING_BYTES {
                    return Err(bad(
                        C,
                        format!("string {key:?} exceeds {MAX_STRING_BYTES} bytes"),
                    ));
                }
                if v.trim().is_empty() || v == default {
                    None
                } else {
                    Some(v.clone())
                }
            }
            _ => return Err(bad(C, format!("`strings.{key}`: expected string or null"))),
        };
        updates.push((key.as_str(), next));
    }
    for (key, next) in updates {
        match next {
            None => {
                s.course.strings.remove(key);
            }
            Some(value) => {
                s.course.strings.insert(key.to_owned(), value);
            }
        }
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "strings": s.course.strings }))
}

pub(super) fn course_export_player(s: &mut Session, _p: &Json) -> Result<Json> {
    let preset = PlayerPreset::from_course(&s.course);
    serde_json::to_value(&preset).map_err(|e| bad("course.export_player", e.to_string()))
}

pub(super) fn course_import_player(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.import_player";
    const MAX_STRING_BYTES: usize = 2_000;
    let was_valid = s.is_playable();

    let raw_json = obj(C, p)?
        .get("json")
        .ok_or_else(|| bad(C, "missing `json`"))?;
    let preset: PlayerPreset = match raw_json {
        Json::String(raw) => {
            if raw.len() > MAX_PLAYER_PRESET_BYTES {
                return Err(bad(
                    C,
                    format!("player preset exceeds {MAX_PLAYER_PRESET_BYTES} bytes"),
                ));
            }
            serde_json::from_str(raw)
                .map_err(|e| bad(C, format!("invalid player preset JSON: {e}")))?
        }
        val @ Json::Object(_) => {
            let serialized = serde_json::to_string(val)
                .map_err(|e| bad(C, format!("invalid player preset JSON: {e}")))?;
            if serialized.len() > MAX_PLAYER_PRESET_BYTES {
                return Err(bad(
                    C,
                    format!("player preset exceeds {MAX_PLAYER_PRESET_BYTES} bytes"),
                ));
            }
            serde_json::from_value(val.clone())
                .map_err(|e| bad(C, format!("invalid player preset JSON: {e}")))?
        }
        _ => return Err(bad(C, "`json` must be a JSON string or object")),
    };

    if preset.version != PLAYER_PRESET_VERSION {
        return Err(bad(
            C,
            format!(
                "unsupported player preset version {} (expected {PLAYER_PRESET_VERSION})",
                preset.version
            ),
        ));
    }

    validate_color(C, &preset.theme.bar)?;
    validate_color(C, &preset.theme.bar_text)?;

    if let Some(ref src) = preset.player.logo {
        let _ = text(C, src.clone(), "logo")?;
        if !coursecraft_course::is_image_src(src) {
            return Err(bad(C, "`player.logo` must be a safe path to an image file"));
        }
    }
    if let Some(ref src) = preset.player.cover {
        let _ = text(C, src.clone(), "cover")?;
        if !coursecraft_course::is_image_src(src) {
            return Err(bad(
                C,
                "`player.cover` must be a safe path to an image file",
            ));
        }
    }

    let mut cleaned_strings = BTreeMap::new();
    for (key, val) in &preset.strings {
        let default = coursecraft_course::chrome_string_default(key)
            .ok_or_else(|| bad(C, format!("unknown player string key {key:?}")))?;
        if val.len() > MAX_STRING_BYTES {
            return Err(bad(
                C,
                format!("string {key:?} exceeds {MAX_STRING_BYTES} bytes"),
            ));
        }
        if !val.trim().is_empty() && val != default {
            cleaned_strings.insert(key.clone(), val.clone());
        }
    }

    let available_media: Option<HashSet<String>> = opt(C, p, "available_media")?;

    let mut next_player = preset.player;
    let mut skipped: Vec<String> = Vec::new();

    if let Some(ref media) = available_media {
        if let Some(ref src) = next_player.cover
            && !media.contains(src)
        {
            skipped.push(format!("cover ({src}): file not in this course"));
            next_player.cover = s.course.player.cover.clone();
        }
        if let Some(ref src) = next_player.logo
            && !media.contains(src)
        {
            skipped.push(format!("logo ({src}): file not in this course"));
            next_player.logo = s.course.player.logo.clone();
        }
    }

    if let coursecraft_course::NextRequirement::Variable { ref name } = next_player.next_requires
        && check_next_requirement(s, C, &next_player.next_requires).is_err()
    {
        skipped.push(format!(
            "next_requires ({name}): variable not in this course"
        ));
        next_player.next_requires = s.course.player.next_requires.clone();
    }

    s.course.player = next_player;
    s.course.theme.player = preset.theme;
    s.course.strings = cleaned_strings;

    let applied = vec![
        "player".to_owned(),
        "theme".to_owned(),
        "strings".to_owned(),
    ];

    keep_valid(s, was_valid)?;
    Ok(json!({ "applied": applied, "skipped": skipped }))
}

/// A variable rule must name an existing true/false variable.
pub(super) fn check_next_requirement(
    s: &Session,
    cmd: &str,
    rule: &coursecraft_course::NextRequirement,
) -> Result<()> {
    let coursecraft_course::NextRequirement::Variable { name } = rule else {
        return Ok(());
    };
    let kind = coursecraft_course::builtin_variable_kind(name)
        .or_else(|| s.course.variable(name).map(|def| def.value.kind()));
    match kind {
        None => Err(bad(cmd, format!("variable {name:?} does not exist"))),
        Some(coursecraft_course::ValueKind::Bool) => Ok(()),
        Some(_) => Err(bad(cmd, format!("variable {name:?} is not true/false"))),
    }
}

pub(super) fn course_set_quiz(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.set_quiz";
    let was_valid = s.is_playable();
    let map = obj(C, p)?;
    match map.get("passing_percent") {
        None => return Err(bad(C, "missing `passing_percent`")),
        Some(Json::Null) => {
            s.course.quiz = None;
        }
        Some(Json::Number(n)) => {
            let Some(val) = n.as_u64() else {
                return Err(bad(C, "`passing_percent` must be an integer 0..=100"));
            };
            if val > 100 {
                return Err(bad(C, "`passing_percent` must be 0..=100"));
            }
            #[allow(clippy::cast_possible_truncation)]
            let passing_percent = val as u8;
            s.course.quiz = Some(QuizSettings { passing_percent });
        }
        _ => return Err(bad(C, "`passing_percent`: expected integer or null")),
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn course_set_publish_settings(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.set_publish_settings";
    const MAX_LRS_FIELD_BYTES: usize = 2_000;
    let was_valid = s.is_playable();
    let map = obj(C, p)?;
    let standard: Option<String> = opt(C, p, "standard")?;
    let lms_status: Option<coursecraft_course::LmsStatus> = opt(C, p, "lms_status")?;
    let output = match map.get("output") {
        None => None,
        Some(Json::Null) => Some(None),
        Some(v) => {
            let q: coursecraft_codecs::OutputQuality =
                serde_json::from_value(v.clone()).map_err(|e| bad(C, format!("`output`: {e}")))?;
            check_output_quality(C, &q)?;
            Some(Some(q))
        }
    };
    let external_lrs = match map.get("external_lrs") {
        None => None,
        Some(Json::Null) => Some(None),
        Some(v) => {
            let lrs: coursecraft_course::ExternalLrsSettings = serde_json::from_value(v.clone())
                .map_err(|e| bad(C, format!("`external_lrs`: {e}")))?;
            if lrs.endpoint.len() > MAX_LRS_FIELD_BYTES
                || lrs.key.len() > MAX_LRS_FIELD_BYTES
                || lrs.secret.len() > MAX_LRS_FIELD_BYTES
                || lrs.activity_id_base.len() > MAX_LRS_FIELD_BYTES
            {
                return Err(bad(
                    C,
                    format!("`external_lrs` fields must be at most {MAX_LRS_FIELD_BYTES} bytes"),
                ));
            }
            if lrs.is_default() {
                Some(None)
            } else {
                Some(Some(lrs))
            }
        }
    };
    if standard.is_none() && lms_status.is_none() && output.is_none() && external_lrs.is_none() {
        return Err(bad(
            C,
            "provide `standard`, `lms_status`, `output` and/or `external_lrs`",
        ));
    }
    let mut settings = s.course.editor.last_publish.clone().unwrap_or_else(|| {
        coursecraft_course::PublishSettings {
            standard: "scorm12".to_string(),
            ..Default::default()
        }
    });
    if let Some(std) = standard {
        settings.standard = std;
    }
    if let Some(status) = lms_status {
        settings.lms_status = status;
    }
    if let Some(output) = output {
        settings.set_output(output);
    }
    if let Some(lrs) = external_lrs {
        settings.external_lrs = lrs;
    }
    s.course.editor.last_publish = Some(settings.clone());
    keep_valid(s, was_valid)?;
    Ok(json!({ "last_publish": settings }))
}

/// Refuses output settings publish cannot honour: a lossy picture quality outside
/// 1..=100, an audio bit rate outside 8..=512 kbit/s, a sample rate outside
/// 8000..=192000 Hz, a video height outside 1..=4320, or a slide multiple of 0.
fn check_output_quality(cmd: &str, q: &coursecraft_codecs::OutputQuality) -> Result<()> {
    if !(1..=100).contains(&q.pictures.quality) {
        return Err(bad(cmd, "`output.pictures.quality` must be 1..=100"));
    }
    if q.pictures.max_side == coursecraft_codecs::MaxSide::SlideTimes(0) {
        return Err(bad(
            cmd,
            "`output.pictures.max_side.slide_times` must be 1 or more",
        ));
    }
    if !(8..=512).contains(&q.audio.bitrate_kbps) {
        return Err(bad(cmd, "`output.audio.bitrate_kbps` must be 8..=512"));
    }
    if q.audio
        .sample_rate
        .is_some_and(|r| !(8_000..=192_000).contains(&r))
    {
        return Err(bad(
            cmd,
            "`output.audio.sample_rate` must be 8000..=192000 or null",
        ));
    }
    if q.video.max_height.is_some_and(|h| !(1..=4320).contains(&h)) {
        return Err(bad(
            cmd,
            "`output.video.max_height` must be 1..=4320 or null",
        ));
    }
    Ok(())
}

pub(super) fn course_set_tracking(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.set_tracking";
    let was_valid = s.is_playable();
    let map = obj(C, p)?;
    for key in map.keys() {
        if key != "slides_viewed" && key != "quiz" {
            return Err(bad(C, format!("unknown parameter `{key}`")));
        }
    }
    let has_slides = map.contains_key("slides_viewed");
    let has_quiz = map.contains_key("quiz");
    if !has_slides && !has_quiz {
        return Err(bad(C, "provide `slides_viewed` and/or `quiz`"));
    }
    if let Some(val) = map.get("slides_viewed") {
        if val.is_null() {
            s.course.tracking.slides_viewed = None;
        } else {
            let sv: SlidesViewedTracking = serde_json::from_value(val.clone())
                .map_err(|e| bad(C, format!("`slides_viewed`: {e}")))?;
            if matches!(sv, SlidesViewedTracking::All)
                && let Some(sv_map) = val.as_object()
                && let Some(extra) = sv_map.keys().find(|k| k.as_str() != "mode")
            {
                return Err(bad(
                    C,
                    format!("`slides_viewed`: unknown field `{extra}` for mode `all`"),
                ));
            }
            if matches!(sv, SlidesViewedTracking::AtLeast { count: 0 }) {
                return Err(bad(C, "`slides_viewed.count` must be at least 1"));
            }
            s.course.tracking.slides_viewed = Some(sv);
        }
    }
    if let Some(val) = map.get("quiz") {
        if val.is_null() {
            s.course.tracking.quiz = None;
        } else {
            let qz: QuizTracking =
                serde_json::from_value(val.clone()).map_err(|e| bad(C, format!("`quiz`: {e}")))?;
            if let Some(ref id) = qz.slide {
                validate_id(C, id)?;
            }
            s.course.tracking.quiz = Some(qz);
        }
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "tracking": s.course.tracking }))
}

pub(super) fn course_set_background_audio(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.set_background_audio";
    let was_valid = s.is_playable();
    let map = obj(C, p)?;
    let volume: Option<f32> = opt(C, p, "volume")?;
    if let Some(volume) = volume
        && (!volume.is_finite() || !(0.0..=1.0).contains(&volume))
    {
        return Err(bad(C, "`volume` must be finite and within 0..=1"));
    }
    let looping: Option<bool> = opt(C, p, "loop")?;

    match map.get("src") {
        Some(Json::Null) => {
            s.course.background_audio = None;
            // Triggers that play, pause or stop the background audio have
            // nothing left to act on, so they go with it.
            if was_valid {
                let needles = vec!["the course has no background audio".to_owned()];
                let slide_ids: Vec<String> = s
                    .course
                    .slides()
                    .chain(s.course.banks.iter().flat_map(|b| b.slides.iter()))
                    .filter(|sl| {
                        !sl.triggers.is_empty() || sl.layers.iter().any(|l| !l.triggers.is_empty())
                    })
                    .map(|sl| sl.id.clone())
                    .collect();
                for slide_id in &slide_ids {
                    super::remove_dangling_triggers(s, slide_id, &needles);
                }
            }
        }
        Some(Json::String(src)) => {
            let src = text(C, src.clone(), "src")?;
            let audio = s
                .course
                .background_audio
                .get_or_insert_with(|| BackgroundAudio {
                    src: String::new(),
                    volume: 0.5,
                    looping: true,
                });
            audio.src = src;
        }
        Some(_) => return Err(bad(C, "`src`: expected string or null")),
        None => {
            if s.course.background_audio.is_none() && (volume.is_some() || looping.is_some()) {
                return Err(EngineError::NotFound(
                    "course has no background audio".to_string(),
                ));
            }
        }
    }

    if let Some(audio) = &mut s.course.background_audio {
        if let Some(volume) = volume {
            audio.volume = volume;
        }
        if let Some(looping) = looping {
            audio.looping = looping;
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn course_add_finish_button(s: &mut Session, _p: &Json) -> Result<Json> {
    let was_valid = s.is_playable();
    let last_slide_id = s
        .course
        .scenes
        .iter()
        .rev()
        .find_map(|scene| scene.slides.last())
        .map(|slide| slide.id.clone())
        .ok_or_else(|| EngineError::Invalid("course has no slides".into()))?;
    let theme = s.course.theme.clone();
    let slide_size = s.course.slide_size;
    let slide = slide_mut(s, &last_slide_id)?;
    let button = add_finish_button(slide, &theme, slide_size);
    keep_valid(s, was_valid)?;
    Ok(json!({ "button": button }))
}

/// Lay the theme values in `p` over `theme`, for `course.set_theme` and
/// `theme.apply`.
#[allow(non_snake_case)]
fn read_theme(C: &'static str, p: &Json, theme: &mut Theme) -> Result<()> {
    for (key, target) in [
        ("font_weight", &mut theme.font_weight),
        ("heading_font_weight", &mut theme.heading_font_weight),
    ] {
        if let Some(value) = p.get(key) {
            *target = if value.is_null() {
                None
            } else {
                let weight = value
                    .as_f64()
                    .filter(|w| (100.0..=900.0).contains(w))
                    .ok_or_else(|| {
                        EngineError::Invalid(format!(
                            "{C}: {key} must be a number from 100 to 900 or null"
                        ))
                    })?;
                coursecraft_course::normalize_weight(weight)
            };
        }
    }
    if let Some(accent) = opt::<String>(C, p, "accent")? {
        let col = Color(accent);
        validate_color(C, &col)?;
        theme.accent = col;
    }
    if let Some(bg) = opt::<String>(C, p, "background")? {
        let col = Color(bg);
        validate_color(C, &col)?;
        theme.background = col;
    }
    if let Some(text_col) = opt::<String>(C, p, "text")? {
        let col = Color(text_col);
        validate_color(C, &col)?;
        theme.text = col;
    }
    if let Some(font) = opt::<String>(C, p, "font")? {
        let f = text(C, font, "font")?;
        theme.font = f;
    }
    // `heading_font` is a string, or null / empty to clear it (headings use `font`).
    if let Some(value) = p.get("heading_font") {
        theme.heading_font = match value {
            Json::Null => None,
            Json::String(raw) if raw.trim().is_empty() => None,
            Json::String(raw) => Some(text(C, raw.clone(), "heading_font")?),
            _ => {
                return Err(EngineError::Invalid(format!(
                    "{C}: heading_font must be a string or null"
                )));
            }
        };
    }
    if let Some(bar) = opt::<String>(C, p, "bar")? {
        let col = Color(bar);
        validate_color(C, &col)?;
        theme.player.bar = col;
    }
    if let Some(bar_text) = opt::<String>(C, p, "bar_text")? {
        let col = Color(bar_text);
        validate_color(C, &col)?;
        theme.player.bar_text = col;
    }
    if let Some(mode) = p.get("player_mode") {
        theme.player.mode = serde_json::from_value(mode.clone()).map_err(|_| {
            EngineError::Invalid(format!("{C}: player_mode must be \"dark\" or \"light\""))
        })?;
    }
    for slot in coursecraft_course::OPTIONAL_THEME_COLOR_SLOTS {
        if let Some(value) = p.get(slot.key()) {
            let color = match value {
                Json::Null => None,
                Json::String(raw) => {
                    let normal = coursecraft_course::normalize_hex(raw).ok_or_else(|| {
                        EngineError::Invalid(format!(
                            "{C}: {} {raw:?} is not a colour such as #2F6FEB",
                            slot.key()
                        ))
                    })?;
                    Some(Color(normal))
                }
                _ => {
                    return Err(EngineError::Invalid(format!(
                        "{C}: {} must be a colour or null",
                        slot.key()
                    )));
                }
            };
            theme.set_slot(slot, color);
        }
    }
    Ok(())
}

pub(super) fn course_set_theme(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.set_theme";
    let was_valid = s.is_playable();
    // Written straight to the course: a failed value rolls the whole step back.
    let mut theme = s.course.theme.clone();
    read_theme(C, p, &mut theme)?;
    s.course.theme = theme;
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// The theme `theme.apply` would give `course` for the parameters `p`.
pub(crate) fn theme_from_params(course: &Course, p: &Json) -> Result<Theme> {
    let mut theme = course.theme.clone();
    read_theme("theme.apply", p, &mut theme)?;
    // The same colour written another way is not a change.
    for slot in ALL_THEME_COLOR_SLOTS {
        if let (Some(old), Some(new)) = (course.theme.slot(slot), theme.slot(slot))
            && normalize_hex(&old.0).is_some_and(|o| normalize_hex(&new.0) == Some(o))
        {
            let old = old.clone();
            theme.set_slot(slot, Some(old));
        }
    }
    Ok(theme)
}

/// Set theme values and move every use of the old ones in the course.
pub(super) fn theme_apply(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "theme.apply";
    obj(C, p)?;
    let was_valid = s.is_playable();
    let theme = theme_from_params(&s.course, p)?;
    let (course, report) = super::builtin_designs::apply_theme(&s.course, &theme)
        .map_err(|e| EngineError::Invalid(format!("{C}: {e}")))?;
    s.course = course;
    keep_valid(s, was_valid)?;
    Ok(json!({
        "changed": report.changed,
        "fonts": report.fonts,
        "contrast_fixes": report.contrast_fixes,
    }))
}

/// Trim and strip control characters from a font family name.
fn clean_font_family(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_FONT_FAMILY_CHARS)
        .collect::<String>()
        .trim()
        .to_string()
}

fn font_src_is_valid(src: &str) -> bool {
    let lower = src.to_ascii_lowercase();
    !src.is_empty()
        && src.starts_with("fonts/")
        && !src.starts_with('/')
        && !src.contains('\\')
        && !src.contains(':')
        && !src.chars().any(char::is_control)
        && src
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
        && [".ttf", ".otf", ".ttc", ".otc"]
            .iter()
            .any(|ext| lower.ends_with(ext))
}

pub(super) fn course_add_font(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.add_font";
    let was_valid = s.is_playable();
    let raw_family: String = req(C, p, "family")?;
    let family = clean_font_family(&raw_family);
    if family.is_empty() {
        return Err(bad(C, "`family` is empty"));
    }
    let style: FontStyle = req(C, p, "style")?;
    // The face's weight from the file; the style's own (400 or 700) is not stored.
    let weight = match opt::<f64>(C, p, "weight")? {
        None => None,
        Some(w) => Some(
            coursecraft_course::normalize_weight(w)
                .ok_or_else(|| bad(C, "`weight` must be a number from 100 to 900"))?,
        ),
    }
    .filter(|w| *w != if style.is_bold() { 700 } else { 400 });
    let src: String = req(C, p, "src")?;
    if !font_src_is_valid(&src) {
        return Err(bad(
            C,
            "`src` must be a .ttf, .otf, .ttc or .otc media path under fonts/",
        ));
    }
    if s.course.fonts.len() >= MAX_FONT_FACES {
        return Err(bad(
            C,
            format!("a course may register at most {MAX_FONT_FACES} font faces"),
        ));
    }
    let candidate = FontFace {
        weight,
        family: family.clone(),
        style,
        src: src.clone(),
        fallback: false,
    };
    if s.course.fonts.iter().any(|face| {
        face.family.trim().eq_ignore_ascii_case(&family)
            && face.style == style
            && face.weight_value() == candidate.weight_value()
    }) {
        return Err(bad(
            C,
            format!(
                "font face for {family:?} {style:?} weight {} already exists",
                candidate.weight_value()
            ),
        ));
    }
    let face = candidate;
    // An author-registered font at `src` owns that path, even if a pack brought it earlier.
    s.course.editor.pack_fonts.remove(&face.src);
    s.course.fonts.push(face.clone());
    keep_valid(s, was_valid)?;
    Ok(json!({ "font": face }))
}

pub(super) fn course_remove_font(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.remove_font";
    let was_valid = s.is_playable();
    let family = opt::<String>(C, p, "family")?.map(|f| clean_font_family(&f));
    let style = opt::<FontStyle>(C, p, "style")?;
    let src = opt::<String>(C, p, "src")?;
    if family.as_deref().unwrap_or_default().is_empty() && src.is_none() {
        return Err(bad(C, "pass `family` or `src`"));
    }
    let before = s.course.fonts.len();
    s.course.fonts.retain(|face| {
        let family_matches = family
            .as_deref()
            .is_some_and(|name| face.family.trim().eq_ignore_ascii_case(name));
        let style_matches = style.is_none_or(|wanted| face.style == wanted);
        let src_matches = src.as_deref().is_some_and(|path| face.src == path);
        if family.is_some() {
            !(family_matches && style_matches)
        } else {
            !src_matches
        }
    });
    let removed = before.saturating_sub(s.course.fonts.len());
    if removed == 0 {
        return Err(EngineError::NotFound("font face not found".to_string()));
    }
    s.course
        .editor
        .pack_fonts
        .retain(|path| s.course.fonts.iter().any(|face| face.src == *path));
    keep_valid(s, was_valid)?;
    Ok(json!({ "removed": removed }))
}

pub(super) fn course_export_xliff(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.export_xliff";
    let target_language = req::<String>(C, p, "target_language")?;
    if !coursecraft_course::is_language_tag_valid(&target_language) {
        return Err(bad(C, "target_language is not a simple BCP 47 tag"));
    }
    let xliff = coursecraft_format::xliff::export_xliff(&s.course, &target_language)
        .map_err(|e| EngineError::Invalid(e.to_string()))?;
    Ok(Json::String(xliff))
}

pub(super) fn course_import_xliff(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.import_xliff";
    let xliff = req::<String>(C, p, "xliff")?;
    let doc = coursecraft_format::xliff::parse_xliff(xliff.as_bytes())
        .map_err(|e| EngineError::Invalid(e.to_string()))?;
    let (mut course, report) = coursecraft_format::xliff::apply_xliff(&s.course, &doc);
    for id in s.course.all_slide_ids() {
        let (Some(old), Some(new)) = (s.course.slide(id), course.slide_mut(id)) else {
            continue;
        };
        for (before, after) in std::iter::once((&old.objects, &mut new.objects)).chain(
            old.layers
                .iter()
                .zip(&mut new.layers)
                .map(|(old, new)| (&old.objects, &mut new.objects)),
        ) {
            // XLIFF replaces strings in place and preserves object order.
            for (before, after) in before.iter().zip(after) {
                if before
                    .entrance
                    .as_ref()
                    .is_some_and(|anim| anim.paragraph_starts_ms.is_some())
                    && let Some(old_plain) = before.kind.paragraph_animation_text()
                {
                    super::text::align_object_paragraph_starts(after, &old_plain);
                }
            }
        }
    }
    if let Some(issue) = course
        .validate()
        .into_iter()
        .find(|i| i.severity == coursecraft_course::Severity::Error)
    {
        let place = coursecraft_format::xliff::unit_id_for_issue_path(&course, &issue.path)
            .map_or_else(|| issue.path.clone(), |unit| format!("unit {unit}"));
        return Err(EngineError::Invalid(format!(
            "translated course is invalid: {} ({place})",
            issue.message
        )));
    }
    s.course = course;
    Ok(json!({
        "applied": report.applied,
        "missing_target": report.missing_target,
        "source_changed": report.source_changed,
        "unknown_ids": report.unknown_ids,
        "placeholder_mismatch": report.placeholder_mismatch,
        "unsupported_script": report.unsupported_script,
    }))
}

/// Read-only search over every author-visible string.
pub(super) fn course_find(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.find";
    let query = text(C, req::<String>(C, p, "query")?, "query")?;
    let case_sensitive = opt::<bool>(C, p, "case")?.unwrap_or(false);
    let whole_word = opt::<bool>(C, p, "whole_word")?.unwrap_or(false);
    let (hits, truncated) = find_in_course(&s.course, &query, case_sensitive, whole_word);
    let hits = serde_json::to_value(&hits).map_err(|e| EngineError::Invalid(e.to_string()))?;
    Ok(json!({ "hits": hits, "truncated": truncated }))
}

/// Replace in every author-visible string, or only in the `only` locations.
/// One undo step. Matches that overlap a `%name%` reference are skipped and
/// counted. A replace that changes nothing makes no undo step.
pub(super) fn course_replace(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "course.replace";
    let was_valid = s.is_playable();
    let query = text(C, req::<String>(C, p, "query")?, "query")?;
    let replacement = text(C, req::<String>(C, p, "replacement")?, "replacement")?;
    let case_sensitive = opt::<bool>(C, p, "case")?.unwrap_or(false);
    let whole_word = opt::<bool>(C, p, "whole_word")?.unwrap_or(false);
    let only: Option<HashSet<Location>> =
        opt::<Vec<Location>>(C, p, "only")?.map(|list| list.into_iter().collect());

    let mut replaced = 0usize;
    let mut skipped = 0usize;
    let mut skipped_empty = 0usize;
    // Looking up a string can fill in a state's `text` from its runs, so keep
    // the course as it was to restore it when nothing matches.
    let before = s.course.clone();
    if !query.is_empty() {
        let locations: Vec<Location> = course_string_locations(&s.course)
            .into_iter()
            .filter(|location| {
                only.as_ref().map_or_else(
                    || !location.is_question_title_copy(&before),
                    |set| set.contains(location),
                )
            })
            .collect();
        let mut follow_snapshots: std::collections::BTreeMap<
            (String, String),
            super::slide::TitleFollowBefore,
        > = std::collections::BTreeMap::new();
        for location in &locations {
            if location.layer.is_none()
                && location.field == "text"
                && let (Some(sid), Some(oid)) = (&location.slide, &location.object)
                && !follow_snapshots.contains_key(&(sid.clone(), oid.clone()))
                && let Some(follow) = super::slide::TitleFollowBefore::capture(&before, sid)
                && follow.watches(oid)
            {
                follow_snapshots.insert((sid.clone(), oid.clone()), follow);
            }
        }
        for location in &locations {
            let Some(target) = string_mut(&mut s.course, location) else {
                continue;
            };
            let old_plain = target_plain(&target);
            let outcome = replace_in_target(
                target,
                &query,
                &replacement,
                case_sensitive,
                whole_word,
                MAX_TEXT,
            );
            if outcome.too_long {
                return Err(bad(
                    C,
                    format!("the replacement would make a text longer than {MAX_TEXT} bytes"),
                ));
            }
            skipped = skipped.saturating_add(outcome.skipped);
            if outcome.replaced > 0 && !keeps_required_text(&mut s.course, location, &old_plain) {
                // The replacement would blank a text that validation needs.
                skipped_empty = skipped_empty.saturating_add(1);
                continue;
            }
            if outcome.replaced > 0 {
                post_replace_update(&mut s.course, location, &old_plain);
                if location.field == "question/prompt"
                    && let Some(sid) = &location.slide
                    && let Some(follow) = super::slide::TitleFollowBefore::capture(&before, sid)
                {
                    follow.apply_source(&mut s.course, sid);
                }
                if location.layer.is_none()
                    && location.field == "text"
                    && let (Some(sid), Some(oid)) = (&location.slide, &location.object)
                    && let Some(follow) = follow_snapshots.remove(&(sid.clone(), oid.clone()))
                {
                    follow.apply(&mut s.course, sid, oid);
                }
            }
            replaced = replaced.saturating_add(outcome.replaced);
        }
    }
    if replaced == 0 {
        s.course = before;
        s.skip_undo = true;
        return Ok(json!({
            "replaced": 0,
            "skipped_variable_refs": skipped,
            "skipped_empty": skipped_empty,
        }));
    }
    keep_valid(s, was_valid)?;
    Ok(json!({
        "replaced": replaced,
        "skipped_variable_refs": skipped,
        "skipped_empty": skipped_empty,
    }))
}

/// True for a string that validation rejects when it is blank: the course
/// title, a glossary term, a resource title, a fill-in accepted answer and a
/// matching pair side.
fn is_required_non_empty(location: &Location) -> bool {
    if location.object.is_some() || location.layer.is_some() {
        return false;
    }
    let field = location.field.as_str();
    if location.slide.is_none() {
        return field == "course/title"
            || (field.starts_with("glossary/") && field.ends_with("/term"))
            || (field.starts_with("resource/") && field.ends_with("/title"));
    }
    field.starts_with("question/accepted/")
        || (field.starts_with("question/pair/")
            && (field.ends_with("/left") || field.ends_with("/right")))
}

/// After a replacement, check that a required text is not blank. When it is,
/// put the old text back and return false.
fn keeps_required_text(course: &mut Course, location: &Location, old_plain: &str) -> bool {
    if !is_required_non_empty(location) {
        return true;
    }
    let Some(StringTarget::Plain(text)) = string_mut(course, location) else {
        return true;
    };
    if text.trim().is_empty() {
        old_plain.clone_into(text);
        return false;
    }
    true
}

fn target_plain(target: &StringTarget<'_>) -> String {
    match target {
        StringTarget::Plain(text) => (*text).clone(),
        StringTarget::Optional(slot) => slot.as_deref().unwrap_or_default().to_owned(),
        StringTarget::Runs { text, runs } => {
            if runs.is_empty() {
                (*text).clone()
            } else {
                runs.iter().map(|r| r.text.as_str()).collect()
            }
        }
    }
}

fn sync_paragraphs(old_plain: &str, new_plain: &str, paragraphs: &mut Vec<Paragraph>) {
    let old_newlines = old_plain.bytes().filter(|&b| b == b'\n').count();
    let new_newlines = new_plain.bytes().filter(|&b| b == b'\n').count();
    if old_newlines != new_newlines || new_plain.is_empty() {
        *paragraphs = coursecraft_course::align_paragraphs(old_plain, paragraphs, new_plain);
    }
}

fn refit_text_frame(
    frame: &mut Rect,
    text: &str,
    runs: &[TextRun],
    style: &TextStyle,
    paragraphs: &[Paragraph],
    point_text: bool,
    autofit: Autofit,
) {
    if point_text {
        super::text::fit_point_text_frame(frame, text, runs, style, paragraphs, None, false);
    } else if autofit == Autofit::Grow {
        super::text::fit_grow_text_frame(frame, text, runs, style, paragraphs, None, false);
    }
}

fn object_mut_in_slide<'a>(
    slide: &'a mut Slide,
    layer: Option<&str>,
    object_id: &str,
) -> Option<&'a mut Object> {
    match layer {
        None => slide.objects.iter_mut().find(|o| o.id == object_id),
        Some(layer_id) => slide
            .layers
            .iter_mut()
            .find(|l| l.id == layer_id)?
            .objects
            .iter_mut()
            .find(|o| o.id == object_id),
    }
}

fn post_replace_state_update(object: &mut Object, rest: &str, old_plain: &str) {
    let Some(before_text) = rest.strip_suffix("/text") else {
        return;
    };
    if let Some((state_name, extra_id)) = before_text.rsplit_once("/extra/")
        && let Some((si, ei)) = object.states.iter().enumerate().find_map(|(si, s)| {
            (s.name == state_name)
                .then(|| {
                    s.extras
                        .iter()
                        .position(|e| e.id == extra_id)
                        .map(|ei| (si, ei))
                })
                .flatten()
        })
        && let Some(extra) = object.states.get_mut(si).and_then(|s| s.extras.get_mut(ei))
    {
        match &mut extra.kind {
            StateExtraKind::Text {
                text,
                style,
                runs,
                paragraphs,
                autofit,
                point_text,
                ..
            } => {
                sync_paragraphs(old_plain, text, paragraphs);
                refit_text_frame(
                    &mut extra.frame,
                    text,
                    runs,
                    style,
                    paragraphs,
                    *point_text,
                    *autofit,
                );
            }
            StateExtraKind::Shape {
                text: Some(shape_text),
                ..
            } => sync_paragraphs(old_plain, &shape_text.text, &mut shape_text.paragraphs),
            StateExtraKind::Path { path } => {
                if let Some(shape_text) = &mut path.text {
                    sync_paragraphs(old_plain, &shape_text.text, &mut shape_text.paragraphs);
                }
            }
            StateExtraKind::Image { .. } | StateExtraKind::Shape { text: None, .. } => {}
        }
        return;
    }
    if let Some(state) = object.states.iter_mut().find(|s| s.name == before_text)
        && let Some(paragraphs) = &mut state.paragraphs
    {
        let new_plain = state.text.as_deref().unwrap_or_default();
        sync_paragraphs(old_plain, new_plain, paragraphs);
    }
}

fn post_replace_update(course: &mut Course, location: &Location, old_plain: &str) {
    let (Some(slide_id), Some(object_id)) = (location.slide.as_deref(), location.object.as_deref())
    else {
        return;
    };
    let Some(slide) = course.slide_mut(slide_id) else {
        return;
    };
    let Some(object) = object_mut_in_slide(slide, location.layer.as_deref(), object_id) else {
        return;
    };
    let field = location.field.as_str();
    if field == "text" {
        super::text::align_object_paragraph_starts(object, old_plain);
    }
    if let Some(rest) = field.strip_prefix("state/") {
        post_replace_state_update(object, rest, old_plain);
        return;
    }
    if let Some(rest) = field
        .strip_prefix("table/")
        .and_then(|r| r.strip_suffix("/text"))
        && let Some((row_str, col_str)) = rest.split_once('/')
        && let (Ok(row), Ok(col)) = (row_str.parse::<usize>(), col_str.parse::<usize>())
        && let ObjectKind::Table { rows, .. } = &mut object.kind
        && let Some(cell) = rows.get_mut(row).and_then(|r| r.cells.get_mut(col))
    {
        sync_paragraphs(old_plain, &cell.text, &mut cell.paragraphs);
        return;
    }
    match field {
        "text" => match &mut object.kind {
            ObjectKind::Text {
                text,
                style,
                runs,
                paragraphs,
                autofit,
                point_text,
                ..
            } => {
                sync_paragraphs(old_plain, text, paragraphs);
                let mut frame = object.frame;
                refit_text_frame(
                    &mut frame,
                    text,
                    runs,
                    style,
                    paragraphs,
                    *point_text,
                    *autofit,
                );
                object.set_frame_moving_states(frame);
            }
            ObjectKind::Shape {
                text: Some(shape_text),
                ..
            } => sync_paragraphs(old_plain, &shape_text.text, &mut shape_text.paragraphs),
            ObjectKind::Path { path } => {
                if let Some(shape_text) = &mut path.text {
                    sync_paragraphs(old_plain, &shape_text.text, &mut shape_text.paragraphs);
                }
            }
            _ => {}
        },
        "body" => {
            if let ObjectKind::Marker {
                body, paragraphs, ..
            } = &mut object.kind
            {
                sync_paragraphs(old_plain, body, paragraphs);
            }
        }
        _ => {}
    }
}

pub(super) fn edit_undo(s: &mut Session, _p: &Json) -> Result<Json> {
    s.undo().map(|()| Json::Null)
}

pub(super) fn edit_redo(s: &mut Session, _p: &Json) -> Result<Json> {
    s.redo().map(|()| Json::Null)
}

pub(super) fn edit_history(s: &mut Session, _p: &Json) -> Result<Json> {
    Ok(json!({
        "undo": s.undo_names(),
        "redo": s.redo_names(),
    }))
}

const MAX_GUIDES: usize = 256;

fn check_guide_pos(cmd: &'static str, at: f32) -> Result<f32> {
    if !at.is_finite() || !(-100_000.0..=100_000.0).contains(&at) {
        return Err(bad(cmd, "`at` must be a finite coordinate"));
    }
    Ok(at)
}

pub(super) fn view_set(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "view.set";
    let was_valid = s.is_playable();
    let mut before = s.course.editor.clone();
    if let Some(v) = opt::<bool>(C, p, "show_rulers")? {
        s.course.editor.show_rulers = v;
    }
    if let Some(v) = opt::<bool>(C, p, "show_grid")? {
        s.course.editor.show_grid = v;
    }
    if let Some(v) = opt::<bool>(C, p, "snap_to_grid")? {
        s.course.editor.snap_to_grid = v;
    }
    if let Some(v) = opt::<bool>(C, p, "show_guides")? {
        s.course.editor.show_guides = v;
    }
    if let Some(v) = opt::<f32>(C, p, "grid_spacing")? {
        if !v.is_finite() || !coursecraft_course::EditorSettings::GRID_SPACING_RANGE.contains(&v) {
            return Err(bad(
                C,
                "`grid_spacing` must be between 2 and 400 slide pixels",
            ));
        }
        // The default spacing is stored as none, so the file stays as it was.
        s.course.editor.grid_spacing =
            ((v - coursecraft_course::EditorSettings::DEFAULT_GRID_SPACING).abs() > f32::EPSILON)
                .then_some(v);
    }
    if let Some(v) = opt::<coursecraft_course::BaseSlideView>(C, p, "base_slide_view")? {
        s.course.editor.base_slide_view = v;
    }
    if let Some(lp) = p.get("last_publish").filter(|v| !v.is_null()) {
        // `view.set` only remembers the standard and LMS status the Publish button used.
        // The output quality is set (validated, with undo) by `course.set_publish_settings`;
        // keys left out keep their stored value.
        let Some(m) = lp.as_object() else {
            return Err(bad(C, "`last_publish` must be an object"));
        };
        if let Some(key) = m
            .keys()
            .find(|k| !matches!(k.as_str(), "standard" | "lms_status"))
        {
            let hint = if matches!(key.as_str(), "output" | "image_quality") {
                "; set the output quality with course.set_publish_settings"
            } else {
                ""
            };
            return Err(bad(
                C,
                format!("`last_publish` takes only `standard` and `lms_status`, not `{key}`{hint}"),
            ));
        }
        if m.is_empty() {
            return Err(bad(C, "`last_publish` needs `standard` or `lms_status`"));
        }
        // A course without saved settings starts from SCORM 1.2, as set_publish_settings does.
        let mut v = s.course.editor.last_publish.clone().unwrap_or_else(|| {
            coursecraft_course::PublishSettings {
                standard: "scorm12".to_owned(),
                ..Default::default()
            }
        });
        if let Some(standard) = m.get("standard") {
            v.standard = serde_json::from_value(standard.clone())
                .map_err(|e| bad(C, format!("`last_publish.standard`: {e}")))?;
        }
        if let Some(status) = m.get("lms_status") {
            v.lms_status = serde_json::from_value(status.clone())
                .map_err(|e| bad(C, format!("`last_publish.lms_status`: {e}")))?;
        }
        s.course.editor.last_publish = Some(v);
    }
    // Remembering the last publish standard is not an author edit; skip undo
    // when nothing else in `editor` changed.
    before.last_publish = s.course.editor.last_publish.clone();
    if s.course.editor == before {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "editor": s.course.editor }))
}

pub(super) fn view_guides_add(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "view.guides.add";
    let was_valid = s.is_playable();
    let vertical: bool = req(C, p, "vertical")?;
    let at = check_guide_pos(C, req::<f32>(C, p, "at")?)?;
    if s.course.editor.guides.len() >= MAX_GUIDES {
        return Err(bad(C, "too many guides"));
    }
    s.course.editor.guides.push(Guide { vertical, at });
    s.course.editor.show_guides = true;
    let index = s.course.editor.guides.len().saturating_sub(1);
    keep_valid(s, was_valid)?;
    Ok(json!({ "index": index }))
}

pub(super) fn view_guides_move(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "view.guides.move";
    let was_valid = s.is_playable();
    let index: usize = req(C, p, "index")?;
    let at = check_guide_pos(C, req::<f32>(C, p, "at")?)?;
    let Some(guide) = s.course.editor.guides.get_mut(index) else {
        return Err(bad(C, "guide index out of range"));
    };
    if (guide.at - at).abs() <= f32::EPSILON {
        s.skip_undo = true;
    } else {
        guide.at = at;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "index": index, "at": at }))
}

pub(super) fn view_guides_remove(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "view.guides.remove";
    let was_valid = s.is_playable();
    let index: usize = req(C, p, "index")?;
    if index >= s.course.editor.guides.len() {
        return Err(bad(C, "guide index out of range"));
    }
    s.course.editor.guides.remove(index);
    keep_valid(s, was_valid)?;
    Ok(json!({ "removed": index }))
}

// ---------------------------------------------------------------- resources and glossary

fn resource_index(s: &Session, cmd: &str, id: &str) -> Result<usize> {
    let _ = cmd;
    s.course
        .resources
        .iter()
        .position(|r| r.id == id)
        .ok_or_else(|| EngineError::NotFound(format!("resource {id:?} does not exist")))
}

fn glossary_index(s: &Session, id: &str) -> Result<usize> {
    s.course
        .glossary
        .iter()
        .position(|g| g.id == id)
        .ok_or_else(|| EngineError::NotFound(format!("glossary entry {id:?} does not exist")))
}

pub(super) fn resource_add(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "resource.add";
    let was_valid = s.is_playable();
    let title = text(C, req(C, p, "title")?, "title")?;
    let target: coursecraft_course::ResourceTarget = req(C, p, "target")?;
    let id = fresh_id("resource", s.course.resources.iter().map(|r| r.id.as_str()));
    s.course.resources.push(coursecraft_course::Resource {
        id: id.clone(),
        title,
        target,
    });
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

pub(super) fn resource_update(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "resource.update";
    let was_valid = s.is_playable();
    let id: String = req(C, p, "id")?;
    let title: Option<String> = opt(C, p, "title")?;
    let target: Option<coursecraft_course::ResourceTarget> = opt(C, p, "target")?;
    let index = resource_index(s, C, &id)?;
    if let Some(resource) = s.course.resources.get_mut(index) {
        if let Some(title) = title {
            resource.title = text(C, title, "title")?;
        }
        if let Some(target) = target {
            resource.target = target;
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn resource_remove(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "resource.remove";
    let id: String = req(C, p, "id")?;
    let index = resource_index(s, C, &id)?;
    s.course.resources.remove(index);
    Ok(Json::Null)
}

pub(super) fn resource_move(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "resource.move";
    let id: String = req(C, p, "id")?;
    let to: usize = req(C, p, "to")?;
    let index = resource_index(s, C, &id)?;
    if to >= s.course.resources.len() {
        return Err(bad(C, "`to` is past the end of the list"));
    }
    move_to(&mut s.course.resources, index, to);
    Ok(Json::Null)
}

pub(super) fn glossary_add(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "glossary.add";
    let was_valid = s.is_playable();
    let term = text(C, req(C, p, "term")?, "term")?;
    let definition: Option<String> = opt(C, p, "definition")?;
    let definition = text(C, definition.unwrap_or_default(), "definition")?;
    let id = fresh_id("term", s.course.glossary.iter().map(|g| g.id.as_str()));
    s.course.glossary.push(coursecraft_course::GlossaryEntry {
        id: id.clone(),
        term,
        definition,
    });
    keep_valid(s, was_valid)?;
    Ok(json!({ "id": id }))
}

pub(super) fn glossary_update(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "glossary.update";
    let was_valid = s.is_playable();
    let id: String = req(C, p, "id")?;
    let term: Option<String> = opt(C, p, "term")?;
    let definition: Option<String> = opt(C, p, "definition")?;
    let index = glossary_index(s, &id)?;
    if let Some(entry) = s.course.glossary.get_mut(index) {
        if let Some(term) = term {
            entry.term = text(C, term, "term")?;
        }
        if let Some(definition) = definition {
            entry.definition = text(C, definition, "definition")?;
        }
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn glossary_remove(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "glossary.remove";
    let id: String = req(C, p, "id")?;
    let index = glossary_index(s, &id)?;
    s.course.glossary.remove(index);
    Ok(Json::Null)
}

pub(super) fn glossary_move(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "glossary.move";
    let id: String = req(C, p, "id")?;
    let to: usize = req(C, p, "to")?;
    let index = glossary_index(s, &id)?;
    if to >= s.course.glossary.len() {
        return Err(bad(C, "`to` is past the end of the list"));
    }
    move_to(&mut s.course.glossary, index, to);
    Ok(Json::Null)
}

fn glossary_cmp(
    a: &coursecraft_course::GlossaryEntry,
    b: &coursecraft_course::GlossaryEntry,
) -> std::cmp::Ordering {
    a.term
        .to_lowercase()
        .cmp(&b.term.to_lowercase())
        .then_with(|| a.term.cmp(&b.term))
        .then_with(|| a.id.cmp(&b.id))
}

pub(super) fn glossary_sort(s: &mut Session, _p: &Json) -> Result<Json> {
    let already_sorted = s
        .course
        .glossary
        .windows(2)
        .all(|w| glossary_cmp(&w[0], &w[1]) != std::cmp::Ordering::Greater);
    if already_sorted {
        s.skip_undo = true;
        return Ok(Json::Null);
    }
    s.course.glossary.sort_by(glossary_cmp);
    Ok(Json::Null)
}

pub(super) fn variable_add(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "variable.add";
    let was_valid = s.is_playable();
    let name: String = req(C, p, "name")?;
    let value: Value = req(C, p, "value")?;
    if let Value::Text(s) = &value
        && s.len() > MAX_TEXT
    {
        return Err(bad(
            C,
            format!("variable value is longer than {MAX_TEXT} bytes"),
        ));
    }
    if s.course.variable(&name).is_some() {
        return Err(EngineError::Invalid(format!(
            "variable {name:?} already exists"
        )));
    }
    s.course.variables.push(VariableDef { name, value });
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

pub(super) fn variable_set_value(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "variable.set_value";
    let was_valid = s.is_playable();
    let name: String = req(C, p, "name")?;
    let value: Value = req(C, p, "value")?;

    if let Value::Number(n) = &value
        && !n.is_finite()
    {
        return Err(bad(C, "variable value must be finite"));
    }
    if let Value::Text(s) = &value
        && s.len() > MAX_TEXT
    {
        return Err(bad(
            C,
            format!("variable value is longer than {MAX_TEXT} bytes"),
        ));
    }

    let var = s
        .course
        .variables
        .iter_mut()
        .find(|v| v.name == name)
        .ok_or_else(|| EngineError::NotFound(format!("variable {name:?} does not exist")))?;

    if var.value.kind() != value.kind() {
        return Err(EngineError::Invalid(format!(
            "cannot change variable type from {:?} to {:?}",
            var.value.kind(),
            value.kind()
        )));
    }
    var.value = value;
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// How many model fields (triggers, conditions, inputs, Next rules, freeform
/// grading) name variable `name`. `%name%` text references are not counted.
fn field_uses(course: &coursecraft_course::Course, name: &str) -> usize {
    let mut n = 0usize;
    coursecraft_course::visit_variable_fields(course, &mut |v| {
        if v == name {
            n = n.saturating_add(1);
        }
    });
    n
}

fn require_variable(s: &Session, c: &str, name: &str) -> Result<()> {
    if s.course.variable(name).is_none() {
        return Err(EngineError::NotFound(format!(
            "{c}: variable {name:?} does not exist"
        )));
    }
    Ok(())
}

fn require_free_name(s: &Session, c: &str, name: &str) -> Result<()> {
    if s.course.variable(name).is_some() {
        return Err(EngineError::Invalid(format!(
            "{c}: variable {name:?} already exists"
        )));
    }
    if coursecraft_course::builtin_variable_kind(name).is_some() {
        return Err(EngineError::Invalid(format!(
            "{c}: {name:?} is a built-in variable"
        )));
    }
    Ok(())
}

/// `variable.rename`: rename the variable and every use of it, in triggers,
/// conditions, inputs, Next rules and `%name%` text references.
pub(super) fn variable_rename(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "variable.rename";
    let was_valid = s.is_playable();
    let name: String = req(C, p, "name")?;
    let new_name: String = req(C, p, "new_name")?;
    let new_name = new_name.trim().to_owned();
    require_variable(s, C, &name)?;
    if new_name == name {
        s.skip_undo = true;
        return Ok(serde_json::json!({ "uses": 0 }));
    }
    require_free_name(s, C, &new_name)?;
    let uses = coursecraft_course::rename_variable(&mut s.course, &name, &new_name);
    if let Some(v) = s.course.variables.iter_mut().find(|v| v.name == name) {
        v.name = new_name;
    }
    keep_valid(s, was_valid)?;
    Ok(serde_json::json!({ "uses": uses }))
}

/// `variable.change_type`: give the variable a value of another kind. Refused
/// while a trigger, condition, input or Next rule uses it, since those depend
/// on its kind.
pub(super) fn variable_change_type(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "variable.change_type";
    let was_valid = s.is_playable();
    let name: String = req(C, p, "name")?;
    let value: Value = req(C, p, "value")?;
    if let Value::Number(n) = &value
        && !n.is_finite()
    {
        return Err(bad(C, "variable value must be finite"));
    }
    if let Value::Text(s) = &value
        && s.len() > MAX_TEXT
    {
        return Err(bad(
            C,
            format!("variable value is longer than {MAX_TEXT} bytes"),
        ));
    }
    require_variable(s, C, &name)?;
    let uses = field_uses(&s.course, &name);
    let var = s
        .course
        .variables
        .iter_mut()
        .find(|v| v.name == name)
        .ok_or_else(|| EngineError::NotFound(format!("variable {name:?} does not exist")))?;
    if var.value.kind() == value.kind() {
        var.value = value;
    } else if uses > 0 {
        return Err(EngineError::Invalid(format!(
            "variable {name:?} is used {uses} time(s); remove those uses before changing its type"
        )));
    } else {
        var.value = value;
    }
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

/// `variable.duplicate`: add a copy of the variable with its default value,
/// named `new_name` or `<name>_copy` (then `_copy2`, ...). Returns the name.
pub(super) fn variable_duplicate(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "variable.duplicate";
    let was_valid = s.is_playable();
    let name: String = req(C, p, "name")?;
    let wanted: Option<String> = p
        .get("new_name")
        .and_then(Json::as_str)
        .map(|n| n.trim().to_owned());
    let value = s
        .course
        .variable(&name)
        .map(|v| v.value.clone())
        .ok_or_else(|| EngineError::NotFound(format!("variable {name:?} does not exist")))?;
    let new_name = match wanted {
        Some(n) => {
            require_free_name(s, C, &n)?;
            n
        }
        None => {
            let base: String = format!("{name}_copy").chars().take(120).collect();
            let mut n = base.clone();
            let mut i = 1u32;
            while s.course.variable(&n).is_some() {
                i = i.saturating_add(1);
                n = format!("{base}{i}");
            }
            n
        }
    };
    s.course.variables.push(VariableDef {
        name: new_name.clone(),
        value,
    });
    keep_valid(s, was_valid)?;
    Ok(serde_json::json!({ "name": new_name }))
}

pub(super) fn variable_delete(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "variable.delete";
    let was_valid = s.is_playable();
    let name: String = req(C, p, "name")?;

    let pos = s
        .course
        .variables
        .iter()
        .position(|v| v.name == name)
        .ok_or_else(|| EngineError::NotFound(format!("variable {name:?} does not exist")))?;

    let uses = field_uses(&s.course, &name);
    if uses > 0 {
        return Err(EngineError::Invalid(format!(
            "variable {name:?} is used {uses} time(s) by triggers, conditions or objects; remove those uses first"
        )));
    }

    s.course.variables.remove(pos);
    keep_valid(s, was_valid)?;
    Ok(Json::Null)
}

#[cfg(test)]
mod tests {
    use coursecraft_course::ListKind;
    use serde_json::json;

    use super::*;

    #[test]
    fn m53_b40_post_replace_state_update_falls_through_slash_extra_state_name() {
        let mut s = Session::blank("Slash Extra State");
        s.execute(
            "object.add",
            &json!({
                "slide": "slide1",
                "id": "box1",
                "kind": { "type": "text", "text": "base" },
                "frame": { "x": 10.0, "y": 10.0, "w": 120.0, "h": 40.0 }
            }),
        )
        .expect("object.add");
        s.execute(
            "object.add_state",
            &json!({
                "slide": "slide1",
                "object": "box1",
                "state": {
                    "name": "Hover/extra/v2",
                    "text": "hello\nsecond\nthird",
                    "paragraphs": [{ "list": "bullet" }]
                }
            }),
        )
        .expect("object.add_state");

        let obj = s
            .course
            .slide_mut("slide1")
            .and_then(|sl| sl.objects.iter_mut().find(|o| o.id == "box1"))
            .expect("box1");
        post_replace_state_update(obj, "Hover/extra/v2/text", "hello");

        let state = obj
            .states
            .iter()
            .find(|st| st.name == "Hover/extra/v2")
            .expect("state");
        let paragraphs = state.paragraphs.as_ref().expect("paragraphs");
        assert_eq!(paragraphs.len(), 3);
        assert!(paragraphs.iter().all(|p| p.list == ListKind::Bullet));
    }
}
