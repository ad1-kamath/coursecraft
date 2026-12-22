//! The `cc2:` suspend format: positional like `cc1:`, plus what it takes to carry
//! progress over to another build of the course.
//!
//! # Binary format (`cc2:`)
//!
//! Unpadded base64url after the prefix. Integers are unsigned LEB128 varints
//! unless a fixed width is given.
//!
//! 1. `build`: 16 bytes, the course's `build_id` (all zero when it has none).
//! 2. `draw_seed`: varint. Always written, unlike `cc1:`, so a course that gains
//!    or loses banks or a quiz between builds still reads.
//! 3. `quiz_attempts`: varint. Always written.
//! 4. `slide_count`: varint, the length `n` of the play order at save time.
//! 5. `slide_keys`: `n` × u16 little-endian, [`slide_key`] of each slide in play order.
//! 6. `current`: varint, play-order index of the current slide (the base slide
//!    under an open lightbox).
//! 7. `visited`: `ceil(n / 8)` bytes, bit `i % 8` of byte `i / 8` set when slide `i`
//!    was visited.
//! 8. `object_states`: varint count of slides, then for each: slide index (varint),
//!    [`layout_key`] (u16 LE), varint count of entries, then per entry the object
//!    index and state index (varints, numbered exactly as in `cc1:`).
//! 9. `variables`: varint count, then per modified variable: [`name_key`] of its
//!    name (u32 LE), a type tag (0 Bool, 1 Number, 2 Text) and the value as in `cc1:`.
//! 10. `answers`: varint count, then per answer: slide index (varint),
//!     [`question_key`] (u16 LE), `correct` (1 byte), `attempts` and `points` (varints).
//!
//! # Reading
//!
//! Saved slides are matched to the current play order by key (in order, so equal
//! keys pair up front to back). Every entry is then checked against what it
//! points at: object states need an identical [`layout_key`], variables the same
//! name and type, answers the same [`question_key`].
//!
//! - Same build: everything must match. Anything that does not is corrupt data and
//!   the decode fails, as for `cc1:`.
//! - Another build: the progress is imported. Entries whose slide, layout,
//!   variable or question no longer match are dropped, so they start fresh, and
//!   the rest is kept. [`SuspendImport`] says what was dropped.

use std::collections::BTreeMap;

use coursecraft_course::{Course, Question, Slide, Value};

use super::{
    Cursor, SUSPEND_PREFIX, SuspendError, decode_base64url, drag_over_override,
    durable_object_state, encode_base64url, encode_varint, group_state_list, group_state_to_index,
    index_to_group_state, index_to_state, rebuild_initial_states, slide_interactive_groups,
    slide_objects, state_to_index,
};
use crate::{Answer, PlayerState};

/// What importing progress saved by another build kept and dropped.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SuspendImport {
    /// Saved slides found in this build.
    pub slides_kept: usize,
    /// Saved slides this build no longer has (or no longer plays).
    pub slides_dropped: usize,
    /// The saved current slide is gone; the learner resumes on the nearest
    /// earlier saved slide that remains, or the first slide.
    pub moved_current: bool,
    /// Slides whose object states were reset because their objects changed.
    pub object_slides_reset: usize,
    /// Saved variable values dropped: the variable is gone or changed type.
    pub variables_dropped: usize,
    /// Saved answers dropped: the question is gone or was changed.
    pub answers_dropped: usize,
}

impl SuspendImport {
    /// True when the import kept everything.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.slides_dropped == 0
            && !self.moved_current
            && self.object_slides_reset == 0
            && self.variables_dropped == 0
            && self.answers_dropped == 0
    }
}

impl std::fmt::Display for SuspendImport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "saved progress came from another build of the course and was imported: \
             {} slides kept, {} dropped; object states reset on {} slides; \
             {} variables and {} answers dropped",
            self.slides_kept,
            self.slides_dropped,
            self.object_slides_reset,
            self.variables_dropped,
            self.answers_dropped
        )?;
        if self.moved_current {
            write!(f, "; the saved slide is gone, resuming on an earlier one")?;
        }
        Ok(())
    }
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(FNV_OFFSET)
    }

    fn bytes(&mut self, bytes: &[u8]) -> &mut Self {
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
        // Separator so consecutive fields cannot run together.
        self.0 ^= 0xff;
        self.0 = self.0.wrapping_mul(FNV_PRIME);
        self
    }

    fn u16(&self) -> u16 {
        let h = self.0;
        ((h ^ (h >> 16) ^ (h >> 32) ^ (h >> 48)) & 0xffff) as u16
    }

    fn u32(&self) -> u32 {
        ((self.0 ^ (self.0 >> 32)) & 0xffff_ffff) as u32
    }
}

/// Key of a slide's identity: its effective uid.
fn slide_key(course: &Course, slide: &Slide) -> u16 {
    Fnv::new()
        .bytes(slide.effective_uid(&course.id).as_bytes())
        .u16()
}

/// Key of everything `cc1:`-style object and state indices depend on: the
/// objects (base then layers) with their custom states, and the interactive
/// groups with their state lists. Equal keys mean the saved indices still name
/// the same objects and states.
fn layout_key(slide: &Slide) -> u16 {
    let mut h = Fnv::new();
    for obj in slide_objects(slide) {
        h.bytes(b"o").bytes(obj.id.as_bytes());
        for st in &obj.states {
            if !coursecraft_course::BUILTIN_STATES.contains(&st.name.as_str()) {
                h.bytes(st.name.as_bytes());
            }
        }
    }
    for group in slide_interactive_groups(slide) {
        h.bytes(b"g").bytes(group.id.as_bytes());
        for st in group_state_list(slide, &group.id) {
            h.bytes(st.as_bytes());
        }
    }
    h.u16()
}

/// Key of a variable name.
fn name_key(name: &str) -> u32 {
    Fnv::new().bytes(name.as_bytes()).u32()
}

/// Key of how a question is graded: kind, scoring, points, attempts, which choices
/// (by id) are correct and the like. Wording, layout and feedback layers are left
/// out, so rewording a question keeps a learner's saved answer.
fn question_key(q: &Question) -> u16 {
    let mut h = Fnv::new();
    h.bytes(format!("{:?}|{:?}", q.kind, q.scoring).as_bytes())
        .bytes(&q.points.to_le_bytes())
        .bytes(&q.attempts.to_le_bytes())
        .bytes(&[u8::from(q.practice), u8::from(q.case_sensitive)])
        .bytes(&q.markers.to_le_bytes())
        .bytes(&[u8::from(q.require_all_regions)]);
    for c in &q.choices {
        h.bytes(b"c")
            .bytes(c.id.as_bytes())
            .bytes(&[u8::from(c.correct)])
            .bytes(&c.points.to_le_bytes());
    }
    for a in &q.accepted {
        h.bytes(b"a").bytes(a.as_bytes());
    }
    for p in &q.pairs {
        h.bytes(b"p").bytes(p.id.as_bytes());
    }
    for r in &q.regions {
        h.bytes(b"r")
            .bytes(r.id.as_bytes())
            .bytes(&[u8::from(r.correct)]);
    }
    for d in &q.drag_items {
        h.bytes(b"d")
            .bytes(d.item.as_bytes())
            .bytes(d.target.as_deref().unwrap_or_default().as_bytes());
    }
    for t in &q.drop_targets {
        h.bytes(b"t").bytes(t.as_bytes());
    }
    if let Some(cond) = &q.correct_when {
        h.bytes(format!("{cond:?}").as_bytes());
    }
    h.u16()
}

/// The course's build id as 16 bytes; all zero when it has none. A build id that
/// is not UUID text is hashed into 16 bytes.
fn build_bytes(course: &Course) -> [u8; 16] {
    let mut out = [0u8; 16];
    let Some(id) = course.build_id.as_deref().map(str::trim) else {
        return out;
    };
    if id.is_empty() {
        return out;
    }
    let hex: Vec<u8> = id.bytes().filter(|b| *b != b'-').collect();
    let parsed = hex.len() == 32
        && hex
            .as_chunks::<2>()
            .0
            .iter()
            .zip(out.iter_mut())
            .all(|(pair, slot)| {
                let text = std::str::from_utf8(pair).unwrap_or("");
                match u8::from_str_radix(text, 16) {
                    Ok(byte) => {
                        *slot = byte;
                        true
                    }
                    Err(_) => false,
                }
            });
    if !parsed {
        let lo = Fnv::new().bytes(b"lo").bytes(id.as_bytes()).0;
        let hi = Fnv::new().bytes(b"hi").bytes(id.as_bytes()).0;
        out[..8].copy_from_slice(&lo.to_le_bytes());
        out[8..].copy_from_slice(&hi.to_le_bytes());
    }
    out
}

fn push_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_value(buf: &mut Vec<u8>, val: &Value) {
    match val {
        Value::Bool(b) => {
            buf.push(0);
            buf.push(u8::from(*b));
        }
        Value::Number(n) => {
            buf.push(1);
            buf.extend_from_slice(&n.to_le_bytes());
        }
        Value::Text(s) => {
            buf.push(2);
            encode_varint(s.len() as u64, buf);
            buf.extend_from_slice(s.as_bytes());
        }
    }
}

/// Encode durable player state as a `cc2:` string.
pub(super) fn encode(course: &Course, st: &PlayerState) -> String {
    let slides = crate::draw::play_order(course, st.draw_seed);
    let mut buf = Vec::new();

    buf.extend_from_slice(&build_bytes(course));
    encode_varint(u64::from(st.draw_seed), &mut buf);
    encode_varint(u64::from(st.quiz_attempts), &mut buf);

    encode_varint(slides.len() as u64, &mut buf);
    for slide in &slides {
        push_u16(&mut buf, slide_key(course, slide));
    }

    let current = st.lightbox.as_ref().map_or(st.slide, |lb| lb.base_slide);
    encode_varint(current as u64, &mut buf);

    let mut bitmap = vec![0u8; slides.len().div_ceil(8)];
    for (i, slide) in slides.iter().enumerate() {
        if st.visited.contains(&slide.id)
            && let Some(byte) = bitmap.get_mut(i / 8)
        {
            *byte |= 1 << (i % 8);
        }
    }
    buf.extend_from_slice(&bitmap);

    // Object states, numbered as in cc1.
    let mut modified = Vec::new();
    for (slide_idx, slide) in slides.iter().enumerate() {
        let Some(slide_states) = st.object_states.get(&slide.id) else {
            continue;
        };
        let drag_override = drag_over_override(slide, slide_idx, st);
        let mut diffs = Vec::new();
        let mut obj_len: usize = 0;
        for (obj_idx, obj) in slide_objects(slide).enumerate() {
            obj_len = obj_idx.saturating_add(1);
            if let Some(cur) = durable_object_state(slide_states, &obj.id, drag_override)
                && cur != obj.start_state()
                && !super::is_unsaved_drop_state(slide, &obj.id, cur)
                && let Some(state_idx) = state_to_index(obj, cur)
            {
                diffs.push((obj_idx as u64, state_idx));
            }
        }
        for (g_idx, group) in slide_interactive_groups(slide).into_iter().enumerate() {
            if let Some(cur) = durable_object_state(slide_states, &group.id, drag_override)
                && cur != slide.group_start_state(group)
                && let Some(state_idx) = group_state_to_index(slide, &group.id, cur)
                && let Some(slot) = obj_len.checked_add(g_idx)
            {
                diffs.push((slot as u64, state_idx));
            }
        }
        if !diffs.is_empty() {
            modified.push((slide_idx as u64, layout_key(slide), diffs));
        }
    }
    encode_varint(modified.len() as u64, &mut buf);
    for (slide_idx, layout, diffs) in modified {
        encode_varint(slide_idx, &mut buf);
        push_u16(&mut buf, layout);
        encode_varint(diffs.len() as u64, &mut buf);
        for (o, s) in diffs {
            encode_varint(o, &mut buf);
            encode_varint(s, &mut buf);
        }
    }

    // Variables that differ from their initial value, by name.
    let vars: Vec<(&str, &Value)> = course
        .variables
        .iter()
        .filter_map(|def| {
            st.variables
                .get(&def.name)
                .filter(|cur| **cur != def.value)
                .map(|cur| (def.name.as_str(), cur))
        })
        .collect();
    encode_varint(vars.len() as u64, &mut buf);
    for (name, val) in vars {
        buf.extend_from_slice(&name_key(name).to_le_bytes());
        push_value(&mut buf, val);
    }

    // Answers.
    let answers: Vec<(usize, u16, &Answer)> = slides
        .iter()
        .enumerate()
        .filter_map(|(i, slide)| {
            let answer = st.answers.get(&slide.id)?;
            let key = slide.question.as_ref().map_or(0, question_key);
            Some((i, key, answer))
        })
        .collect();
    encode_varint(answers.len() as u64, &mut buf);
    for (i, key, answer) in answers {
        encode_varint(i as u64, &mut buf);
        push_u16(&mut buf, key);
        buf.push(u8::from(answer.correct));
        encode_varint(u64::from(answer.attempts), &mut buf);
        encode_varint(u64::from(answer.points), &mut buf);
    }

    format!("{SUSPEND_PREFIX}{}", encode_base64url(&buf))
}

/// One saved slide's object states: slide index, layout key, (object, state) indices.
type SavedObjects = (usize, u16, Vec<(u64, u64)>);

/// The saved data, read but not yet applied to a course.
struct Saved {
    build: [u8; 16],
    draw_seed: u32,
    quiz_attempts: u32,
    keys: Vec<u16>,
    current: usize,
    visited: Vec<bool>,
    objects: Vec<SavedObjects>,
    variables: Vec<(u32, Value)>,
    answers: Vec<(usize, u16, Answer)>,
}

impl Cursor<'_> {
    fn read_u16(&mut self) -> Result<u16, SuspendError> {
        let b = self.read_exact(2)?;
        let arr: [u8; 2] = b.try_into().map_err(|_| SuspendError::Truncated)?;
        Ok(u16::from_le_bytes(arr))
    }

    fn read_u32(&mut self) -> Result<u32, SuspendError> {
        let b = self.read_exact(4)?;
        let arr: [u8; 4] = b.try_into().map_err(|_| SuspendError::Truncated)?;
        Ok(u32::from_le_bytes(arr))
    }

    fn read_u32_varint(&mut self) -> Result<u32, SuspendError> {
        u32::try_from(self.read_varint()?).map_err(|_| SuspendError::ValueOutOfRange)
    }

    fn read_index(&mut self, len: usize) -> Result<usize, SuspendError> {
        let idx =
            usize::try_from(self.read_varint()?).map_err(|_| SuspendError::InvalidSlideIndex)?;
        if idx >= len {
            return Err(SuspendError::InvalidSlideIndex);
        }
        Ok(idx)
    }

    fn read_value(&mut self) -> Result<Value, SuspendError> {
        match self.read_byte()? {
            0 => match self.read_byte()? {
                0 => Ok(Value::Bool(false)),
                1 => Ok(Value::Bool(true)),
                _ => Err(SuspendError::CorruptData),
            },
            1 => {
                let bytes = self.read_exact(8)?;
                let arr: [u8; 8] = bytes.try_into().map_err(|_| SuspendError::CorruptData)?;
                let n = f64::from_le_bytes(arr);
                if n.is_finite() {
                    Ok(Value::Number(n))
                } else {
                    Err(SuspendError::CorruptData)
                }
            }
            2 => {
                let len = self.read_bounded_count()?;
                let bytes = self.read_exact(len)?;
                let s = std::str::from_utf8(bytes).map_err(|_| SuspendError::CorruptData)?;
                Ok(Value::Text(s.to_owned()))
            }
            _ => Err(SuspendError::CorruptData),
        }
    }
}

fn read_saved(raw: &[u8]) -> Result<Saved, SuspendError> {
    let mut c = Cursor::new(raw);
    let build: [u8; 16] = c
        .read_exact(16)?
        .try_into()
        .map_err(|_| SuspendError::Truncated)?;
    let draw_seed = c.read_u32_varint()?;
    let quiz_attempts = c.read_u32_varint()?;

    // Each key takes two bytes, so a count larger than half the rest is truncated data.
    let n = usize::try_from(c.read_varint()?).map_err(|_| SuspendError::ValueOutOfRange)?;
    if n > c.remaining() / 2 {
        return Err(SuspendError::Truncated);
    }
    let mut keys = Vec::with_capacity(n);
    for _ in 0..n {
        keys.push(c.read_u16()?);
    }
    let current = c.read_index(n.max(1))?;
    if n == 0 && current != 0 {
        return Err(SuspendError::InvalidSlideIndex);
    }
    let bitmap = c.read_exact(n.div_ceil(8))?;
    let visited: Vec<bool> = (0..n)
        .map(|i| bitmap.get(i / 8).is_some_and(|b| b & (1 << (i % 8)) != 0))
        .collect();

    let count = c.read_bounded_count()?;
    let mut objects = Vec::with_capacity(count);
    for _ in 0..count {
        let slide = c.read_index(n)?;
        let layout = c.read_u16()?;
        let entries = c.read_bounded_count()?;
        let mut list = Vec::with_capacity(entries);
        for _ in 0..entries {
            let o = c.read_varint()?;
            let s = c.read_varint()?;
            list.push((o, s));
        }
        objects.push((slide, layout, list));
    }

    let count = c.read_bounded_count()?;
    let mut variables = Vec::with_capacity(count);
    for _ in 0..count {
        let key = c.read_u32()?;
        variables.push((key, c.read_value()?));
    }

    let count = c.read_bounded_count()?;
    let mut answers = Vec::with_capacity(count);
    for _ in 0..count {
        let slide = c.read_index(n)?;
        let key = c.read_u16()?;
        let correct = match c.read_byte()? {
            0 => false,
            1 => true,
            _ => return Err(SuspendError::CorruptData),
        };
        let attempts = c.read_u32_varint()?;
        let points = c.read_u32_varint()?;
        answers.push((
            slide,
            key,
            Answer {
                correct,
                attempts,
                points,
            },
        ));
    }

    if !c.is_empty() {
        return Err(SuspendError::TrailingBytes);
    }
    Ok(Saved {
        build,
        draw_seed,
        quiz_attempts,
        keys,
        current,
        visited,
        objects,
        variables,
        answers,
    })
}

/// Pair saved slide keys with the current play order: each saved slide takes the
/// first unused current slide with its key after the previous match, else the
/// first unused one anywhere. `None` when the slide is gone.
fn align(saved: &[u16], current: &[u16]) -> Vec<Option<usize>> {
    let mut by_key: BTreeMap<u16, Vec<usize>> = BTreeMap::new();
    for (j, key) in current.iter().enumerate() {
        by_key.entry(*key).or_default().push(j);
    }
    let mut used = vec![false; current.len()];
    let mut last: Option<usize> = None;
    let mut out = Vec::with_capacity(saved.len());
    for key in saved {
        let pick = by_key.get(key).and_then(|cands| {
            let free = |j: &&usize| !used.get(**j).copied().unwrap_or(true);
            cands
                .iter()
                .filter(free)
                .find(|j| last.is_none_or(|l| **j > l))
                .or_else(|| cands.iter().find(free))
                .copied()
        });
        if let Some(j) = pick {
            if let Some(slot) = used.get_mut(j) {
                *slot = true;
            }
            last = Some(j);
        }
        out.push(pick);
    }
    out
}

/// Decode a `cc2:` payload (after the prefix) for `course`.
pub(super) fn decode(
    course: &Course,
    payload: &str,
) -> Result<(PlayerState, Option<SuspendImport>), SuspendError> {
    let raw = decode_base64url(payload)?;
    let saved = read_saved(&raw)?;
    let this_build = build_bytes(course);
    let same_build = saved.build == this_build;
    // Same published build: the data must fit exactly. Without a build id (preview,
    // tests) the course may have been edited since, so import leniently there too.
    let strict = same_build && this_build != [0u8; 16];

    let slides = crate::draw::play_order(course, saved.draw_seed);
    if slides.is_empty() {
        return Err(SuspendError::InvalidSlideIndex);
    }
    let keys: Vec<u16> = slides.iter().map(|s| slide_key(course, s)).collect();
    let map = align(&saved.keys, &keys);
    let mut report = SuspendImport::default();
    report.slides_kept = map.iter().filter(|m| m.is_some()).count();
    report.slides_dropped = map.len().saturating_sub(report.slides_kept);
    if strict && (report.slides_dropped > 0 || saved.keys.len() != keys.len()) {
        return Err(SuspendError::InvalidSlideIndex);
    }
    let mapped = |i: usize| map.get(i).copied().flatten();

    // Current slide: the saved one, else the nearest earlier saved slide that remains.
    let slide = match mapped(saved.current) {
        Some(j) => j,
        None => {
            report.moved_current = true;
            (0..saved.current).rev().find_map(mapped).unwrap_or(0)
        }
    };

    let mut st = PlayerState {
        slide,
        draw_seed: saved.draw_seed,
        quiz_attempts: saved.quiz_attempts,
        variables: course
            .variables
            .iter()
            .map(|v| (v.name.clone(), v.value.clone()))
            .collect(),
        ..PlayerState::default()
    };

    for (i, was) in saved.visited.iter().enumerate() {
        if *was && let Some(slide) = mapped(i).and_then(|j| slides.get(j)) {
            st.visited.insert(slide.id.clone());
        }
    }
    for slide_id in &st.visited {
        if let Some(slide) = course.play_slide(slide_id) {
            st.object_states
                .insert(slide.id.clone(), rebuild_initial_states(slide));
        }
    }

    for (i, layout, entries) in &saved.objects {
        let Some(slide) = mapped(*i).and_then(|j| slides.get(j)) else {
            continue;
        };
        if layout_key(slide) != *layout {
            if strict {
                return Err(SuspendError::InvalidObjectIndex);
            }
            report.object_slides_reset = report.object_slides_reset.saturating_add(1);
            continue;
        }
        match apply_object_states(slide, entries) {
            Ok(states) => {
                let slide_map = st
                    .object_states
                    .entry(slide.id.clone())
                    .or_insert_with(|| rebuild_initial_states(slide));
                slide_map.extend(states);
            }
            Err(e) if strict => return Err(e),
            Err(_) => {
                report.object_slides_reset = report.object_slides_reset.saturating_add(1);
            }
        }
    }

    super::normalize_button_sets(&slides, &mut st);

    for (key, val) in saved.variables {
        let def = course
            .variables
            .iter()
            .find(|def| name_key(&def.name) == key && def.value.kind() == val.kind());
        match def {
            Some(def) => {
                st.variables.insert(def.name.clone(), val);
            }
            None if strict => return Err(SuspendError::InvalidVariableIndex),
            None => report.variables_dropped = report.variables_dropped.saturating_add(1),
        }
    }

    for (i, key, answer) in saved.answers {
        let slide = mapped(i).and_then(|j| slides.get(j));
        let fits = slide.is_some_and(|s| s.question.as_ref().map_or(0, question_key) == key);
        match slide {
            Some(slide) if fits => {
                st.answers.insert(slide.id.clone(), answer);
            }
            _ if strict => return Err(SuspendError::CorruptData),
            _ => report.answers_dropped = report.answers_dropped.saturating_add(1),
        }
    }

    super::clean_resumed_drop_states(&slides, &mut st);
    super::restore_freeform_feedback(&slides, &mut st);

    let report = (!same_build).then_some(report);
    Ok((st, report))
}

/// The states a saved entry list sets on `slide`, or an error for an index that
/// does not exist (cc1 numbering).
fn apply_object_states(
    slide: &Slide,
    entries: &[(u64, u64)],
) -> Result<Vec<(String, String)>, SuspendError> {
    let objects: Vec<_> = slide_objects(slide).collect();
    let groups = slide_interactive_groups(slide);
    let mut out = Vec::with_capacity(entries.len());
    for &(o, s) in entries {
        let o = usize::try_from(o).map_err(|_| SuspendError::InvalidObjectIndex)?;
        if let Some(obj) = objects.get(o) {
            out.push((obj.id.clone(), index_to_state(obj, s)?.to_owned()));
        } else {
            let g = o
                .checked_sub(objects.len())
                .and_then(|g| groups.get(g))
                .ok_or(SuspendError::InvalidObjectIndex)?;
            out.push((g.id.clone(), index_to_group_state(slide, &g.id, s)?));
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "v2_tests.rs"]
mod tests;
