//! Suspend data encoding and decoding.
//!
//! SCORM 1.2 and modern LMSs persist learner progress across sessions in
//! `cmi.suspend_data`. Because SCORM 1.2 caps this field at 4096 characters,
//! CourseCraft uses a compact binary format encoded as unpadded base64url.
//!
//! [`encode_suspend`] writes the `cc2:` format (see [`v2`]), which records the
//! build it came from and a key per slide, so a relaunch on a newer build of the
//! course imports the progress by slide identity instead of reading it by
//! position. [`decode_suspend`] still reads the older `cc1:` format below, which
//! has neither and is taken as is.
//!
//! # Legacy binary format specification (`cc1:`)
//!
//! The body following the [`SUSPEND_PREFIX_V1`] is unpadded base64url (RFC 4648 §5).
//! The binary payload uses unsigned LEB128 varints for integer fields and counts.
//!
//! Field order (stable storage format):
//!
//! 0. `draw_seed` (only when `course.banks` is not empty): varint (`u32`).
//!    All slide indices below are play-order indices of the expanded order
//!    produced by `play_order(course, draw_seed)`. A course without banks
//!    writes no seed and encodes byte-for-byte as before.
//!
//! 0b. `quiz_attempts` (only when `course.quiz` is set or `course.banks` is
//!    not empty): varint (`u32`), directly after the draw-seed position.
//!    A course with neither writes no attempts and encodes byte-for-byte as
//!    before.
//!
//! 1. `slide`: varint
//!    Play-order index of the current slide.
//!
//! 2. `visited_slides`:
//!    - `count`: varint
//!    - for each visited slide:
//!      - `slide_index`: varint (play-order index)
//!
//! 3. `modified_object_states`:
//!    - `slide_count`: varint (number of slides with modified objects or interactive groups)
//!    - for each slide:
//!      - `slide_index`: varint (play-order index)
//!      - `object_count`: varint (number of modified entries on this slide)
//!      - for each modified entry:
//!        - `object_index`: varint (index in base objects then layer objects in order;
//!          indices `all_objects.len()..` address interactive groups in base then layer order)
//!        - `state_index`: varint (for objects: 0..6 for [`BUILTIN_STATES`], then 7+ for object's
//!          non-builtin states in model order; for interactive groups: index in
//!          `["normal", "hidden", "disabled"]` followed by sorted deduplicated member state names)
//!
//! 4. `variables`:
//!    - `var_count`: varint
//!    - for each modified variable:
//!      - `var_index`: varint (index in `course.variables`)
//!      - `value_tag`: u8 (0 = Bool, 1 = Number, 2 = Text)
//!      - value payload:
//!        - Bool: 1 byte (0 = false, 1 = true)
//!        - Number: 8 bytes little-endian (`f64`)
//!        - Text: varint length followed by UTF-8 bytes
//!
//! 5. `answers`:
//!    - `count`: varint
//!    - for each answer:
//!      - `slide_index`: varint (play-order index)
//!      - `correct`: 1 byte (0 = false, 1 = true)
//!      - `attempts`: varint (`u32`)
//!      - `points`: varint (`u32`)

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use coursecraft_course::{BUILTIN_STATES, Course, Group, Object, Slide, Value};

use crate::{Answer, AnswerSnapshot, PlayerState};

/// Prefix of the legacy (positional only) CourseCraft suspend data strings.
pub const SUSPEND_PREFIX_V1: &str = "cc1:";

/// Prefix of the suspend data strings [`encode_suspend`] writes.
pub const SUSPEND_PREFIX: &str = "cc2:";

mod v2;
pub use v2::SuspendImport;

const BASE64URL_TABLE: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Errors that can occur when decoding suspend data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SuspendError {
    /// String starts with neither [`SUSPEND_PREFIX`] nor [`SUSPEND_PREFIX_V1`].
    InvalidPrefix,
    /// Base64url data is malformed, invalid length, or contains invalid characters.
    InvalidBase64,
    /// Data ended unexpectedly.
    Truncated,
    /// Data contains trailing bytes after all expected fields.
    TrailingBytes,
    /// LEB128 varint is malformed or overflows 64 bits.
    InvalidVarint,
    /// Slide index is out of range for the course.
    InvalidSlideIndex,
    /// Object index is out of range for the slide.
    InvalidObjectIndex,
    /// State index is out of range for the object.
    InvalidStateIndex,
    /// Variable index is out of range for the course.
    InvalidVariableIndex,
    /// Variable type does not match course definition.
    VariableTypeMismatch,
    /// Value exceeds the supported integer or float range.
    ValueOutOfRange,
    /// Corrupt data encountered (e.g. invalid bool or float byte sequence).
    CorruptData,
}

impl fmt::Display for SuspendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPrefix => write!(
                f,
                "suspend data does not start with {SUSPEND_PREFIX} or {SUSPEND_PREFIX_V1}"
            ),
            Self::InvalidBase64 => write!(f, "invalid base64url data in suspend string"),
            Self::Truncated => write!(f, "unexpected end of suspend data"),
            Self::TrailingBytes => write!(f, "trailing bytes in suspend data"),
            Self::InvalidVarint => write!(f, "invalid varint in suspend data"),
            Self::InvalidSlideIndex => write!(f, "slide index out of range for this course"),
            Self::InvalidObjectIndex => write!(f, "object index out of range for this slide"),
            Self::InvalidStateIndex => write!(f, "state index out of range for this object"),
            Self::InvalidVariableIndex => {
                write!(f, "variable index out of range for this course")
            }
            Self::VariableTypeMismatch => {
                write!(f, "variable type does not match course definition")
            }
            Self::ValueOutOfRange => write!(f, "value exceeds supported range"),
            Self::CorruptData => write!(f, "corrupted suspend data payload"),
        }
    }
}

impl std::error::Error for SuspendError {}

fn base64_char(val: u8) -> char {
    let idx = (val & 0x3f) as usize;
    BASE64URL_TABLE
        .get(idx)
        .copied()
        .map(|b| b as char)
        .unwrap_or('A')
}

fn encode_base64url(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(4).div_ceil(3));
    let (chunks, remainder) = bytes.as_chunks::<3>();
    for &[b0, b1, b2] in chunks {
        out.push(base64_char(b0 >> 2));
        out.push(base64_char(((b0 & 0x03) << 4) | (b1 >> 4)));
        out.push(base64_char(((b1 & 0x0f) << 2) | (b2 >> 6)));
        out.push(base64_char(b2 & 0x3f));
    }
    match remainder.len() {
        1 => {
            let b0 = *remainder.first().unwrap_or(&0);
            out.push(base64_char(b0 >> 2));
            out.push(base64_char((b0 & 0x03) << 4));
        }
        2 => {
            let b0 = *remainder.first().unwrap_or(&0);
            let b1 = *remainder.get(1).unwrap_or(&0);
            out.push(base64_char(b0 >> 2));
            out.push(base64_char(((b0 & 0x03) << 4) | (b1 >> 4)));
            out.push(base64_char((b1 & 0x0f) << 2));
        }
        _ => {}
    }
    out
}

fn base64_val(b: u8) -> Result<u8, SuspendError> {
    match b {
        b'A'..=b'Z' => Ok(b - b'A'),
        b'a'..=b'z' => Ok(b - b'a' + 26),
        b'0'..=b'9' => Ok(b - b'0' + 52),
        b'-' => Ok(62),
        b'_' => Ok(63),
        _ => Err(SuspendError::InvalidBase64),
    }
}

fn decode_base64url(s: &str) -> Result<Vec<u8>, SuspendError> {
    if s.len() % 4 == 1 {
        return Err(SuspendError::InvalidBase64);
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity((bytes.len().saturating_mul(3)) / 4);
    let (chunks, rem) = bytes.as_chunks::<4>();
    for &[b0, b1, b2, b3] in chunks {
        let c0 = base64_val(b0)?;
        let c1 = base64_val(b1)?;
        let c2 = base64_val(b2)?;
        let c3 = base64_val(b3)?;
        out.push((c0 << 2) | (c1 >> 4));
        out.push(((c1 & 0x0f) << 4) | (c2 >> 2));
        out.push(((c2 & 0x03) << 6) | c3);
    }
    match rem.len() {
        2 => {
            let c0 = base64_val(*rem.first().unwrap_or(&0))?;
            let c1 = base64_val(*rem.get(1).unwrap_or(&0))?;
            out.push((c0 << 2) | (c1 >> 4));
        }
        3 => {
            let c0 = base64_val(*rem.first().unwrap_or(&0))?;
            let c1 = base64_val(*rem.get(1).unwrap_or(&0))?;
            let c2 = base64_val(*rem.get(2).unwrap_or(&0))?;
            out.push((c0 << 2) | (c1 >> 4));
            out.push(((c1 & 0x0f) << 4) | (c2 >> 2));
        }
        _ => {}
    }
    Ok(out)
}

fn encode_varint(mut val: u64, buf: &mut Vec<u8>) {
    loop {
        let mut byte = (val & 0x7f) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
            buf.push(byte);
        } else {
            buf.push(byte);
            break;
        }
    }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn is_empty(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn read_byte(&mut self) -> Result<u8, SuspendError> {
        let byte = self
            .bytes
            .get(self.pos)
            .copied()
            .ok_or(SuspendError::Truncated)?;
        self.pos = self.pos.saturating_add(1);
        Ok(byte)
    }

    fn read_exact(&mut self, len: usize) -> Result<&'a [u8], SuspendError> {
        if self.remaining() < len {
            return Err(SuspendError::Truncated);
        }
        let end = self.pos.saturating_add(len);
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or(SuspendError::Truncated)?;
        self.pos = end;
        Ok(slice)
    }

    fn read_varint(&mut self) -> Result<u64, SuspendError> {
        let mut result: u64 = 0;
        let mut shift: u32 = 0;
        loop {
            let byte = self.read_byte()?;
            let val = (byte & 0x7f) as u64;
            if shift >= 63 && (shift > 63 || val > 1 || (byte & 0x80) != 0) {
                return Err(SuspendError::InvalidVarint);
            }
            let shifted = val.checked_shl(shift).ok_or(SuspendError::InvalidVarint)?;
            result = result
                .checked_add(shifted)
                .ok_or(SuspendError::InvalidVarint)?;
            if (byte & 0x80) == 0 {
                return Ok(result);
            }
            shift = shift.saturating_add(7);
        }
    }

    fn read_bounded_count(&mut self) -> Result<usize, SuspendError> {
        let count = self.read_varint()?;
        let rem = self.remaining() as u64;
        if count > rem {
            return Err(SuspendError::Truncated);
        }
        usize::try_from(count).map_err(|_| SuspendError::ValueOutOfRange)
    }
}

fn slide_objects(slide: &Slide) -> impl Iterator<Item = &Object> {
    slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
}

fn slide_interactive_groups(slide: &Slide) -> Vec<&Group> {
    slide
        .groups
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.groups.iter()))
        .filter(|g| g.interactive)
        .collect()
}

fn group_state_list(slide: &Slide, group_id: &str) -> Vec<String> {
    let mut states = vec![
        "normal".to_owned(),
        "hidden".to_owned(),
        "disabled".to_owned(),
    ];
    let mut extras: BTreeSet<String> = BTreeSet::new();
    for member in slide.group_members(group_id) {
        for s in &member.states {
            if !matches!(s.name.as_str(), "normal" | "hidden" | "disabled") {
                extras.insert(s.name.clone());
            }
        }
    }
    states.extend(extras);
    states
}

fn group_state_to_index(slide: &Slide, group_id: &str, state: &str) -> Option<u64> {
    let states = group_state_list(slide, group_id);
    let pos = states.iter().position(|s| s == state)?;
    u64::try_from(pos).ok()
}

fn index_to_group_state(slide: &Slide, group_id: &str, idx: u64) -> Result<String, SuspendError> {
    let idx_usize = usize::try_from(idx).map_err(|_| SuspendError::InvalidStateIndex)?;
    let states = group_state_list(slide, group_id);
    states
        .get(idx_usize)
        .cloned()
        .ok_or(SuspendError::InvalidStateIndex)
}

fn state_to_index(obj: &Object, state: &str) -> Option<u64> {
    if let Some(pos) = BUILTIN_STATES.iter().position(|&b| b == state) {
        return Some(pos as u64);
    }
    let custom_pos = obj
        .states
        .iter()
        .filter(|s| !BUILTIN_STATES.contains(&s.name.as_str()))
        .position(|s| s.name == state)?;
    let idx = 7_u64.checked_add(custom_pos as u64)?;
    Some(idx)
}

fn index_to_state(obj: &Object, idx: u64) -> Result<&str, SuspendError> {
    if idx < 7 {
        let idx_usize = usize::try_from(idx).map_err(|_| SuspendError::InvalidStateIndex)?;
        return BUILTIN_STATES
            .get(idx_usize)
            .copied()
            .ok_or(SuspendError::InvalidStateIndex);
    }
    let custom_idx =
        usize::try_from(idx.saturating_sub(7)).map_err(|_| SuspendError::InvalidStateIndex)?;
    obj.states
        .iter()
        .map(|s| s.name.as_str())
        .filter(|name| !BUILTIN_STATES.contains(name))
        .nth(custom_idx)
        .ok_or(SuspendError::InvalidStateIndex)
}

/// A button set keeps one selected unit per layer: of several, the first in authored
/// order stays and the rest go back to normal.
pub(crate) fn normalize_button_sets(slides: &[&Slide], st: &mut PlayerState) {
    for slide in slides.iter().copied() {
        let Some(map) = st.object_states.get_mut(&slide.id) else {
            continue;
        };
        let mut kept: Vec<(String, Option<String>)> = Vec::new();
        for (unit, name, owner) in slide.button_set_units() {
            if map.get(&unit).map(String::as_str) != Some("selected") {
                continue;
            }
            if kept.iter().any(|(n, o)| *n == name && *o == owner) {
                map.insert(unit, "normal".to_owned());
            } else {
                kept.push((name, owner));
            }
        }
    }
}

/// Whether `state` is a drop state (from a drop that suspend data does not
/// keep) on a drag item of `slide`'s drag-and-drop question. Such a state
/// describes a drop, so it is never written to suspend data.
fn is_unsaved_drop_state(slide: &Slide, object: &str, state: &str) -> bool {
    matches!(state, "drop_correct" | "drop_incorrect")
        && slide.question.as_ref().is_some_and(|q| {
            q.kind == coursecraft_course::QuestionKind::DragDrop
                && q.drag_items.iter().any(|d| d.item == object)
        })
}

/// Undo drop states a saved string kept (older builds wrote them even though
/// the drops themselves are not saved): each drag item goes back to its
/// start state, matching its missing drop.
pub(crate) fn clean_resumed_drop_states(slides: &[&Slide], st: &mut PlayerState) {
    for slide in slides.iter().copied() {
        let Some(question) = &slide.question else {
            continue;
        };
        if question.kind != coursecraft_course::QuestionKind::DragDrop {
            continue;
        }
        let Some(states) = st.object_states.get_mut(&slide.id) else {
            continue;
        };
        for drag in &question.drag_items {
            if matches!(
                states.get(&drag.item).map(String::as_str),
                Some("drop_correct" | "drop_incorrect")
            ) {
                let start = slide
                    .object(&drag.item)
                    .map_or("normal", |(obj, _)| obj.start_state())
                    .to_owned();
                states.insert(drag.item.clone(), start);
            }
        }
    }
}

/// Record the feedback layer of each answered freeform question's pick, read
/// from the restored object states. The review snapshot that held it is not
/// part of suspend data, and a `revisit: reset` slide would lose the pick
/// from its live states on entry, so the safe-resume layer is rebuilt here.
pub(crate) fn restore_freeform_feedback(slides: &[&Slide], st: &mut PlayerState) {
    for slide in slides.iter().copied() {
        if !st.answers.contains_key(&slide.id) || st.review_answers.contains_key(&slide.id) {
            continue;
        }
        let Some(question) = &slide.question else {
            continue;
        };
        if question.kind != coursecraft_course::QuestionKind::Freeform {
            continue;
        }
        let Some(states) = st.object_states.get(&slide.id) else {
            continue;
        };
        let layer = question
            .object_feedback
            .iter()
            .find(|entry| states.get(&entry.object).map(String::as_str) == Some("selected"))
            .map(|entry| entry.layer.clone());
        if let Some(layer) = layer {
            st.review_answers.insert(
                slide.id.clone(),
                AnswerSnapshot {
                    object_feedback_layer: Some(layer),
                    ..AnswerSnapshot::default()
                },
            );
        }
    }
}

fn rebuild_initial_states(slide: &Slide) -> BTreeMap<String, String> {
    slide_objects(slide)
        .map(|o| (o.id.clone(), o.start_state().to_owned()))
        .chain(
            slide_interactive_groups(slide)
                .into_iter()
                .map(|g| (g.id.clone(), slide.group_start_state(g).to_owned())),
        )
        .collect()
}

/// Transient `drag_over` state is never written to `suspend_data`: while a drag
/// holds a target in `drag_over` on the active slide, substitute its prior
/// durable state during encoding.
fn drag_over_override<'a>(
    slide: &'a Slide,
    slide_idx: usize,
    st: &'a PlayerState,
) -> Option<(&'a str, &'a str)> {
    if slide_idx != st.slide {
        return None;
    }
    let (tid, prev) = st.drag_over.as_ref()?;
    let key = slide
        .interactive_group_of_object(tid)
        .map_or(tid.as_str(), |(g, _)| g.id.as_str());
    Some((key, prev.as_str()))
}

fn durable_object_state<'a>(
    slide_states: &'a BTreeMap<String, String>,
    key: &str,
    drag_override: Option<(&str, &'a str)>,
) -> Option<&'a str> {
    let cur = slide_states.get(key)?.as_str();
    match drag_override {
        Some((over_key, prev)) if over_key == key && cur == "drag_over" => Some(prev),
        _ => Some(cur),
    }
}

/// Encode durable player state into a compact `cc2:` suspend string.
#[must_use]
pub fn encode_suspend(course: &Course, st: &PlayerState) -> String {
    v2::encode(course, st)
}

/// Encode durable player state in the legacy `cc1:` format. Kept for the
/// compatibility tests that pin how old saves decode.
#[cfg(test)]
#[must_use]
pub(crate) fn encode_suspend_v1(course: &Course, st: &PlayerState) -> String {
    let mut buf = Vec::new();

    let slides = crate::draw::play_order(course, st.draw_seed);

    // 0. Draw seed (courses with banks only).
    if !course.banks.is_empty() {
        encode_varint(u64::from(st.draw_seed), &mut buf);
    }

    // 0b. Quiz attempts (courses with a quiz or with banks only).
    if course.quiz.is_some() || !course.banks.is_empty() {
        encode_varint(u64::from(st.quiz_attempts), &mut buf);
    }

    // 1. Current slide index. A lightbox is not saved: resume shows the base.
    let slide = st.lightbox.as_ref().map_or(st.slide, |lb| lb.base_slide);
    encode_varint(slide as u64, &mut buf);

    // 2. Visited slides (sorted play-order indices)
    let mut visited: Vec<u64> = slides
        .iter()
        .enumerate()
        .filter(|(_, s)| st.visited.contains(&s.id))
        .map(|(i, _)| i as u64)
        .collect();
    visited.sort_unstable();
    encode_varint(visited.len() as u64, &mut buf);
    for idx in visited {
        encode_varint(idx, &mut buf);
    }

    // 3. Modified object states (and interactive group states at indices obj_len..)
    let mut modified_slides = Vec::new();
    for (slide_idx, slide) in slides.iter().enumerate() {
        if let Some(slide_states) = st.object_states.get(&slide.id) {
            let drag_override = drag_over_override(slide, slide_idx, st);
            let mut diffs = Vec::new();
            let mut obj_len: usize = 0;
            for (obj_idx, obj) in slide_objects(slide).enumerate() {
                obj_len = obj_idx.saturating_add(1);
                if let Some(cur_state) = durable_object_state(slide_states, &obj.id, drag_override)
                    && cur_state != obj.start_state()
                    && !is_unsaved_drop_state(slide, &obj.id, cur_state)
                    && let Some(state_idx) = state_to_index(obj, cur_state)
                {
                    diffs.push((obj_idx as u64, state_idx));
                }
            }
            for (g_idx, group) in slide_interactive_groups(slide).into_iter().enumerate() {
                if let Some(cur_state) =
                    durable_object_state(slide_states, &group.id, drag_override)
                    && cur_state != slide.group_start_state(group)
                    && let Some(state_idx) = group_state_to_index(slide, &group.id, cur_state)
                    && let Some(slot) = obj_len.checked_add(g_idx)
                    && let Ok(slot_u64) = u64::try_from(slot)
                {
                    diffs.push((slot_u64, state_idx));
                }
            }
            if !diffs.is_empty() {
                modified_slides.push((slide_idx as u64, diffs));
            }
        }
    }
    encode_varint(modified_slides.len() as u64, &mut buf);
    for (s_idx, diffs) in modified_slides {
        encode_varint(s_idx, &mut buf);
        encode_varint(diffs.len() as u64, &mut buf);
        for (o_idx, st_idx) in diffs {
            encode_varint(o_idx, &mut buf);
            encode_varint(st_idx, &mut buf);
        }
    }

    // 4. Variables (only those differing from course initial definitions)
    let mut modified_vars = Vec::new();
    for (var_idx, var_def) in course.variables.iter().enumerate() {
        if let Some(cur_val) = st.variables.get(&var_def.name)
            && cur_val != &var_def.value
        {
            modified_vars.push((var_idx as u64, cur_val));
        }
    }
    encode_varint(modified_vars.len() as u64, &mut buf);
    for (v_idx, val) in modified_vars {
        encode_varint(v_idx, &mut buf);
        match val {
            Value::Bool(b) => {
                buf.push(0);
                buf.push(if *b { 1 } else { 0 });
            }
            Value::Number(n) => {
                buf.push(1);
                buf.extend_from_slice(&n.to_le_bytes());
            }
            Value::Text(s) => {
                buf.push(2);
                encode_varint(s.len() as u64, &mut buf);
                buf.extend_from_slice(s.as_bytes());
            }
        }
    }

    // 5. Answers
    let mut answers = Vec::new();
    for (slide_idx, slide) in slides.iter().enumerate() {
        if let Some(ans) = st.answers.get(&slide.id) {
            answers.push((slide_idx as u64, ans));
        }
    }
    encode_varint(answers.len() as u64, &mut buf);
    for (s_idx, ans) in answers {
        encode_varint(s_idx, &mut buf);
        buf.push(if ans.correct { 1 } else { 0 });
        encode_varint(u64::from(ans.attempts), &mut buf);
        encode_varint(u64::from(ans.points), &mut buf);
    }

    let b64 = encode_base64url(&buf);
    format!("{SUSPEND_PREFIX_V1}{b64}")
}

/// Decode a suspend string into a player state ready for resume.
///
/// Starts from defaults with variables initialized from the course, then applies
/// decoded slide index, visited slides, object state differences, variables and answers.
/// Returns the state with `started: false`. A `cc2:` string saved by another build
/// of the course is imported (see [`decode_suspend_report`]).
///
/// # Errors
/// Returns [`SuspendError`] if the data has an invalid prefix, malformed
/// base64, corrupted varints or values, out-of-range indices, or trailing bytes.
pub fn decode_suspend(course: &Course, text: &str) -> Result<PlayerState, SuspendError> {
    decode_suspend_report(course, text).map(|(state, _)| state)
}

/// [`decode_suspend`], also saying what an import from another build kept and
/// dropped. The report is `None` when the string came from this same build (or
/// is a legacy `cc1:` string, which records no build).
///
/// # Errors
/// As [`decode_suspend`].
pub fn decode_suspend_report(
    course: &Course,
    text: &str,
) -> Result<(PlayerState, Option<SuspendImport>), SuspendError> {
    if let Some(payload) = text.strip_prefix(SUSPEND_PREFIX) {
        return v2::decode(course, payload);
    }
    let Some(payload) = text.strip_prefix(SUSPEND_PREFIX_V1) else {
        return Err(SuspendError::InvalidPrefix);
    };
    decode_v1(course, payload).map(|state| (state, None))
}

/// Decode the legacy positional `cc1:` payload (after the prefix).
fn decode_v1(course: &Course, payload: &str) -> Result<PlayerState, SuspendError> {
    let raw = decode_base64url(payload)?;
    let mut cursor = Cursor::new(&raw);

    // 0. Draw seed (courses with banks only).
    let draw_seed: u32 = if course.banks.is_empty() {
        0
    } else {
        let seed = cursor.read_varint()?;
        u32::try_from(seed).map_err(|_| SuspendError::ValueOutOfRange)?
    };

    // 0b. Quiz attempts (courses with a quiz or with banks only).
    let quiz_attempts: u32 = if course.quiz.is_some() || !course.banks.is_empty() {
        let attempts = cursor.read_varint()?;
        u32::try_from(attempts).map_err(|_| SuspendError::ValueOutOfRange)?
    } else {
        0
    };

    let slides = crate::draw::play_order(course, draw_seed);

    // 1. Current slide index
    let slide_idx = cursor.read_varint()?;
    let slide_usize = usize::try_from(slide_idx).map_err(|_| SuspendError::InvalidSlideIndex)?;
    if slide_usize >= slides.len() {
        return Err(SuspendError::InvalidSlideIndex);
    }

    let mut st = PlayerState {
        slide: slide_usize,
        draw_seed,
        quiz_attempts,
        variables: course
            .variables
            .iter()
            .map(|v| (v.name.clone(), v.value.clone()))
            .collect(),
        ..PlayerState::default()
    };

    // 2. Visited slides
    let visited_count = cursor.read_bounded_count()?;
    for _ in 0..visited_count {
        let v_idx = cursor.read_varint()?;
        let v_usize = usize::try_from(v_idx).map_err(|_| SuspendError::InvalidSlideIndex)?;
        let v_slide = slides.get(v_usize).ok_or(SuspendError::InvalidSlideIndex)?;
        st.visited.insert(v_slide.id.clone());
    }

    // Rebuild full initial states for every visited slide
    for slide_id in &st.visited {
        if let Some(slide) = course.play_slide(slide_id) {
            st.object_states
                .insert(slide.id.clone(), rebuild_initial_states(slide));
        }
    }

    // 3. Modified object states (and interactive group states at indices all_objects.len()..)
    let mod_slide_count = cursor.read_bounded_count()?;
    for _ in 0..mod_slide_count {
        let s_idx = cursor.read_varint()?;
        let s_usize = usize::try_from(s_idx).map_err(|_| SuspendError::InvalidSlideIndex)?;
        let slide = slides.get(s_usize).ok_or(SuspendError::InvalidSlideIndex)?;
        let all_objects: Vec<&Object> = slide_objects(slide).collect();
        let interactive_groups = slide_interactive_groups(slide);

        let obj_count = cursor.read_bounded_count()?;
        let slide_map = st
            .object_states
            .entry(slide.id.clone())
            .or_insert_with(|| rebuild_initial_states(slide));

        for _ in 0..obj_count {
            let o_idx = cursor.read_varint()?;
            let o_usize = usize::try_from(o_idx).map_err(|_| SuspendError::InvalidObjectIndex)?;
            if let Some(obj) = all_objects.get(o_usize) {
                let st_idx = cursor.read_varint()?;
                let state_name = index_to_state(obj, st_idx)?;
                slide_map.insert(obj.id.clone(), state_name.to_owned());
            } else {
                let g_idx = o_usize
                    .checked_sub(all_objects.len())
                    .ok_or(SuspendError::InvalidObjectIndex)?;
                let group = interactive_groups
                    .get(g_idx)
                    .ok_or(SuspendError::InvalidObjectIndex)?;
                let st_idx = cursor.read_varint()?;
                let state_name = index_to_group_state(slide, &group.id, st_idx)?;
                slide_map.insert(group.id.clone(), state_name);
            }
        }
    }

    normalize_button_sets(&slides, &mut st);

    // 4. Variables
    let var_count = cursor.read_bounded_count()?;
    for _ in 0..var_count {
        let v_idx = cursor.read_varint()?;
        let v_usize = usize::try_from(v_idx).map_err(|_| SuspendError::InvalidVariableIndex)?;
        let var_def = course
            .variables
            .get(v_usize)
            .ok_or(SuspendError::InvalidVariableIndex)?;
        let tag = cursor.read_byte()?;
        let val = match tag {
            0 => {
                let b = cursor.read_byte()?;
                match b {
                    0 => Value::Bool(false),
                    1 => Value::Bool(true),
                    _ => return Err(SuspendError::CorruptData),
                }
            }
            1 => {
                let bytes = cursor.read_exact(8)?;
                let arr: [u8; 8] = match bytes.try_into() {
                    Ok(a) => a,
                    Err(_) => return Err(SuspendError::CorruptData),
                };
                let n = f64::from_le_bytes(arr);
                if !n.is_finite() {
                    return Err(SuspendError::CorruptData);
                }
                Value::Number(n)
            }
            2 => {
                let len = cursor.read_bounded_count()?;
                let bytes = cursor.read_exact(len)?;
                let s = std::str::from_utf8(bytes).map_err(|_| SuspendError::CorruptData)?;
                Value::Text(s.to_owned())
            }
            _ => return Err(SuspendError::CorruptData),
        };

        if val.kind() != var_def.value.kind() {
            return Err(SuspendError::VariableTypeMismatch);
        }
        st.variables.insert(var_def.name.clone(), val);
    }

    // 5. Answers
    let ans_count = cursor.read_bounded_count()?;
    for _ in 0..ans_count {
        let s_idx = cursor.read_varint()?;
        let s_usize = usize::try_from(s_idx).map_err(|_| SuspendError::InvalidSlideIndex)?;
        let slide = slides.get(s_usize).ok_or(SuspendError::InvalidSlideIndex)?;
        let correct_byte = cursor.read_byte()?;
        let correct = match correct_byte {
            0 => false,
            1 => true,
            _ => return Err(SuspendError::CorruptData),
        };
        let attempts = cursor.read_varint()?;
        let attempts_u32 = u32::try_from(attempts).map_err(|_| SuspendError::ValueOutOfRange)?;
        let points = cursor.read_varint()?;
        let points_u32 = u32::try_from(points).map_err(|_| SuspendError::ValueOutOfRange)?;

        st.answers.insert(
            slide.id.clone(),
            Answer {
                correct,
                attempts: attempts_u32,
                points: points_u32,
            },
        );
    }

    if !cursor.is_empty() {
        return Err(SuspendError::TrailingBytes);
    }

    clean_resumed_drop_states(&slides, &mut st);
    restore_freeform_feedback(&slides, &mut st);

    Ok(st)
}
