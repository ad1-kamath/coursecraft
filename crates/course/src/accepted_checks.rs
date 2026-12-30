//! Author-accepted accessibility findings ("This is fine").
//!
//! Stored beside `course.json` in `checks.json`, never inside `course.json`, so
//! older versions can still open the project file. Each entry records the
//! check, slide, object(s), and a stable fingerprint over the finding's message
//! and the parts of the course/slide/object that matter to that check, so the
//! finding comes back as soon as what it speaks of changes.

use std::collections::{BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::audit::{
    AuditFinding, Frame, Rgba, has_opaque_ground, master_graphics, resolved_runs, visual_bounds,
};
use crate::{Course, Object, ObjectKind, Slide, TextStyle, Theme};

/// File name of the accepted-checks sidecar beside `course.json`.
pub const CHECKS_FILE: &str = "checks.json";

/// Schema version written to `checks.json`.
pub const CHECKS_SCHEMA_VERSION: u32 = 1;

/// Maximum serialized size of `checks.json` (4 MiB).
pub const MAX_CHECKS_BYTES: usize = 4 * 1024 * 1024;

/// Maximum number of accepted entries read or written.
pub const MAX_ACCEPTED_CHECKS: usize = 50_000;

/// Maximum UTF-8 byte length of a check id.
pub const MAX_CHECK_ID_BYTES: usize = 128;

/// Maximum UTF-8 byte length of a slide or object id reference.
pub const MAX_CHECK_REF_BYTES: usize = 512;

/// Maximum number of object ids inside one entry's `objects` list.
pub const MAX_CHECK_OBJECTS: usize = 10_000;

/// Maximum byte length of a fingerprint string.
pub const MAX_FINGERPRINT_BYTES: usize = 64;

/// One accessibility finding the author chose to accept.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcceptedCheck {
    pub check: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slide: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<String>,
    pub fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChecksFile {
    schema_version: u32,
    #[serde(default)]
    accepted: Vec<AcceptedCheck>,
}

/// Deterministic 128-bit FNV-1a-style hasher with length-prefixed framing.
/// Never depends on `std::collections::hash::DefaultHasher`, platform endianness,
/// or Rust version.
struct StableHasher {
    a: u64,
    b: u64,
}

impl StableHasher {
    fn new() -> Self {
        Self {
            a: 0xcbf2_9ce4_8422_2325,
            b: 0x8422_2325_cbf2_9ce4,
        }
    }

    fn byte(&mut self, value: u8) {
        self.a ^= u64::from(value);
        self.a = self.a.wrapping_mul(0x0000_0100_0000_01b3);
        self.b ^= u64::from(value.rotate_left(3));
        self.b = self.b.wrapping_mul(0x0000_01b3_0000_0101);
    }

    fn bytes(&mut self, data: &[u8]) {
        let len = (data.len() as u64).to_le_bytes();
        for b in len {
            self.byte(b);
        }
        for &b in data {
            self.byte(b);
        }
    }

    fn tag(&mut self, tag: &str) {
        self.bytes(tag.as_bytes());
    }

    fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
    }

    fn opt_str(&mut self, s: Option<&str>) {
        match s {
            Some(v) => {
                self.byte(1);
                self.str(v);
            }
            None => self.byte(0),
        }
    }

    fn bool(&mut self, v: bool) {
        self.byte(u8::from(v));
    }

    fn u32(&mut self, v: u32) {
        for b in v.to_le_bytes() {
            self.byte(b);
        }
    }

    fn u64(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.byte(b);
        }
    }

    fn f32(&mut self, v: f32) {
        let norm = if v == 0.0 { 0.0 } else { v };
        self.u32(norm.to_bits());
    }

    fn rgba(&mut self, c: Rgba) {
        self.byte(c.r);
        self.byte(c.g);
        self.byte(c.b);
        self.byte(c.a);
    }

    fn finish_hex(self) -> String {
        format!("{:016x}{:016x}", self.a, self.b)
    }
}

/// Sorted, deduplicated list of object ids for stable matching and storage.
#[must_use]
pub fn canonical_check_objects(objects: &[String]) -> Vec<String> {
    let set: BTreeSet<&str> = objects.iter().map(String::as_str).collect();
    set.into_iter().map(str::to_owned).collect()
}

/// Build the [`AcceptedCheck`] record for `finding` in `course`.
#[must_use]
pub fn accepted_check_for(course: &Course, finding: &AuditFinding) -> AcceptedCheck {
    AcceptedCheck {
        check: finding.check.to_owned(),
        slide: finding.slide.clone(),
        object: finding.object.clone(),
        objects: canonical_check_objects(&finding.objects),
        fingerprint: finding_fingerprint(course, finding),
    }
}

/// Build a lookup set of accepted entries with canonicalized `objects`.
pub(crate) fn accepted_lookup(entries: &[AcceptedCheck]) -> HashSet<AcceptedCheck> {
    entries
        .iter()
        .map(|e| AcceptedCheck {
            check: e.check.clone(),
            slide: e.slide.clone(),
            object: e.object.clone(),
            objects: canonical_check_objects(&e.objects),
            fingerprint: e.fingerprint.clone(),
        })
        .collect()
}

/// Whether `finding` matches one of the entries in `accepted`.
pub(crate) fn is_finding_in_accepted(
    course: &Course,
    finding: &AuditFinding,
    accepted: &HashSet<AcceptedCheck>,
) -> bool {
    let key = accepted_check_for(course, finding);
    accepted.contains(&key)
}

/// Compute a stable fingerprint over `finding` and the parts of `course` that
/// matter to that check. Moving an object that has nothing to do with the check
/// does not change the fingerprint.
#[must_use]
pub fn finding_fingerprint(course: &Course, finding: &AuditFinding) -> String {
    let mut h = StableHasher::new();
    h.tag("cc-check-v1");
    h.str(finding.check);
    let message_for_hash = finding
        .slide
        .as_deref()
        .and_then(|id| course.master(id))
        .and_then(|master| {
            let prefix = format!("Master {:?}: ", master.title);
            finding.message.strip_prefix(&prefix)
        })
        .unwrap_or(finding.message.as_str());
    h.str(message_for_hash);
    h.opt_str(finding.slide.as_deref());
    h.opt_str(finding.object.as_deref());
    let objects = canonical_check_objects(&finding.objects);
    h.u32(objects.len() as u32);
    for id in &objects {
        h.str(id);
    }

    let slide = finding.slide.as_deref().and_then(|id| course.slide(id));
    let single_obj = slide
        .zip(finding.object.as_deref())
        .and_then(|(sl, id)| find_slide_object(course, sl, id));

    match finding.check {
        "course-title" => {
            h.tag("course-title");
            h.str(&course.title);
        }
        "slide-title" => {
            h.tag("slide-title");
            if let Some(sl) = slide {
                h.str(&sl.title);
            }
        }
        "alt-text" | "contrast" | "contrast-unknown" | "control-name" => {
            hash_content_check(&mut h, course, finding, slide, single_obj);
        }
        "text-size" => {
            h.tag("text-size");
            if let Some(obj) = single_obj {
                hash_text_and_colors(&mut h, obj, &course.theme);
                if let ObjectKind::Text { autofit, style, .. } = &obj.kind {
                    h.str(&style.font);
                    h.str(&format!("{autofit:?}"));
                }
            }
        }
        "target-size" => {
            h.tag("target-size");
            if let Some(obj) = single_obj {
                h.str(crate::object_words::kind_name(&obj.kind));
                h.f32(obj.frame.w);
                h.f32(obj.frame.h);
            }
        }
        "video-captions" | "audio-captions" | "autoplay-control" => {
            hash_media_check(&mut h, finding, slide, single_obj);
        }
        "focus-order"
        | "decorative-interactive"
        | "hotspot-alternative"
        | "timed-advance"
        | "double-click-keyboard"
        | "off-slide-objects" => {
            hash_structure_check(&mut h, course, finding, slide, single_obj);
        }
        "phone-order"
        | "phone-layout"
        | "phone-hidden-way-on"
        | "phone-text-size"
        | "phone-label-room"
        | "phone-hidden-video" => {
            hash_phone_check(&mut h, course, finding, slide);
        }
        _ => {
            h.tag("fallback");
            if let Some(obj) = single_obj {
                h.str(crate::object_words::kind_name(&obj.kind));
                hash_object_alt_source(&mut h, obj);
                hash_text_and_colors(&mut h, obj, &course.theme);
                h.f32(obj.frame.w);
                h.f32(obj.frame.h);
            }
        }
    }

    h.finish_hex()
}

fn hash_content_check(
    h: &mut StableHasher,
    course: &Course,
    finding: &AuditFinding,
    slide: Option<&Slide>,
    single_obj: Option<&Object>,
) {
    match finding.check {
        "alt-text" => {
            h.tag("alt-text");
            if let Some(obj) = single_obj {
                hash_object_alt_source(h, obj);
            } else if let Some(sl) = slide
                && let Some(q) = &sl.question
            {
                h.u32(q.choices.len() as u32);
                for choice in &q.choices {
                    h.str(&choice.id);
                    h.str(&choice.text);
                    h.opt_str(choice.object.as_deref());
                    if let Some(pic) = &choice.picture {
                        h.byte(1);
                        h.str(&pic.src);
                        h.str(&pic.alt);
                    } else {
                        h.byte(0);
                    }
                }
            }
        }
        "control-name" => {
            h.tag("control-name");
            if let Some(obj) = single_obj {
                hash_control_name(h, obj, &course.theme);
            } else if let Some(sl) = slide {
                hash_interactive_groups(h, sl);
            }
        }
        _ => {
            h.tag(finding.check);
            hash_theme_colors(h, &course.theme);
            if let Some(sl) = slide {
                h.str(course.slide_background(sl).0.as_str());
                hash_fill_style(h, course.slide_background_fill(sl));
            }
            if let Some(obj) = single_obj {
                h.f32(obj.opacity);
                hash_text_and_colors(h, obj, &course.theme);
                hash_object_fill_and_outline(h, obj);
                if let Some(sl) = slide {
                    hash_backdrop_objects(h, course, sl, obj);
                }
            } else if let Some(sl) = slide
                && let Some(q) = &sl.question
            {
                h.str(&q.prompt);
                hash_opt_style_summary(h, q.prompt_style.as_ref());
                hash_opt_style_summary(h, q.answer_style.as_ref());
                h.u32(q.choices.len() as u32);
                for choice in &q.choices {
                    h.str(&choice.id);
                    h.str(&choice.text);
                }
                h.u32(q.pairs.len() as u32);
                for pair in &q.pairs {
                    h.str(&pair.left);
                    h.str(&pair.right);
                }
                h.str(&q.word_bank_text);
                let masters: Vec<&Object> = master_graphics(course, sl)
                    .into_iter()
                    .filter(|bg| !bg.editor_hidden)
                    .collect();
                h.u32(masters.len() as u32);
                for bg in masters {
                    hash_backdrop_object(h, bg);
                }
            }
        }
    }
}

fn hash_media_check(
    h: &mut StableHasher,
    finding: &AuditFinding,
    slide: Option<&Slide>,
    single_obj: Option<&Object>,
) {
    h.tag(finding.check);
    if let Some(obj) = single_obj {
        hash_media_source(h, obj);
        if finding.check == "autoplay-control" {
            h.opt_str(Some(obj.start_state()));
        }
    }
    if finding.check == "autoplay-control"
        && let Some(sl) = slide
    {
        hash_slide_triggers(h, sl);
    }
}

fn hash_structure_check(
    h: &mut StableHasher,
    course: &Course,
    finding: &AuditFinding,
    slide: Option<&Slide>,
    single_obj: Option<&Object>,
) {
    match finding.check {
        "focus-order" => {
            h.tag("focus-order");
            if let Some(sl) = slide {
                for obj in sl
                    .objects
                    .iter()
                    .chain(sl.layers.iter().flat_map(|l| l.objects.iter()))
                {
                    if let Some(order) = obj.focus_order {
                        h.str(&obj.id);
                        h.u32(order);
                        h.bool(obj.decorative);
                    }
                }
                for group in sl
                    .groups
                    .iter()
                    .chain(sl.layers.iter().flat_map(|l| l.groups.iter()))
                {
                    if let Some(order) = group.focus_order {
                        h.str(&group.id);
                        h.u32(order);
                    }
                }
            }
        }
        "decorative-interactive" => {
            h.tag("decorative-interactive");
            if let Some(obj) = single_obj {
                h.str(crate::object_words::kind_name(&obj.kind));
                h.bool(obj.decorative);
                h.opt_str(obj.description.as_deref());
            }
            if let Some(sl) = slide {
                hash_slide_triggers(h, sl);
            }
        }
        "hotspot-alternative" => {
            h.tag("hotspot-alternative");
            if let Some(sl) = slide
                && let Some(q) = &sl.question
            {
                h.opt_str(q.hotspot_image.as_deref());
                if let Some(img_id) = q.hotspot_image.as_deref()
                    && let Some((img_obj, _)) = sl.object(img_id)
                {
                    hash_object_alt_source(h, img_obj);
                    h.f32(img_obj.frame.x);
                    h.f32(img_obj.frame.y);
                    h.f32(img_obj.frame.w);
                    h.f32(img_obj.frame.h);
                }
                h.u32(q.regions.len() as u32);
                for r in &q.regions {
                    h.str(&r.id);
                    h.str(&r.label);
                    h.bool(r.correct);
                    h.f32(r.x);
                    h.f32(r.y);
                    h.f32(r.w);
                    h.f32(r.h);
                }
            }
        }
        "timed-advance" => {
            h.tag("timed-advance");
            if let Some(sl) = slide {
                h.u64(sl.duration_ms.into());
                hash_slide_triggers(h, sl);
            }
        }
        "double-click-keyboard" => {
            h.tag("double-click-keyboard");
            if let Some(obj) = single_obj {
                h.str(crate::object_words::kind_name(&obj.kind));
            }
            if let Some(sl) = slide {
                hash_slide_triggers(h, sl);
            }
        }
        _ => {
            h.tag("off-slide-objects");
            h.u32(course.slide_size.w);
            h.u32(course.slide_size.h);
            if let Some(sl) = slide {
                hash_listed_objects(h, course, sl, finding, true, |h, o| {
                    h.f32(o.frame.x);
                    h.f32(o.frame.y);
                    h.f32(o.frame.w);
                    h.f32(o.frame.h);
                    h.bool(o.editor_hidden);
                    h.str(o.start_state());
                });
            }
        }
    }
}

fn hash_phone_check(
    h: &mut StableHasher,
    course: &Course,
    finding: &AuditFinding,
    slide: Option<&Slide>,
) {
    match finding.check {
        "phone-order" => {
            h.tag("phone-order");
            if let Some(sl) = slide {
                hash_listed_objects(h, course, sl, finding, false, |h, o| {
                    match o.phone.as_ref().and_then(|p| p.order) {
                        Some(n) => {
                            h.byte(1);
                            h.u32(u32::from(n));
                        }
                        None => h.byte(0),
                    }
                });
            }
        }
        "phone-layout" => {
            h.tag("phone-layout");
            h.str(&format!("{:?}", course.player.phone_layout));
            if let Some(sl) = slide {
                h.str(&format!(
                    "{:?}",
                    sl.player.as_ref().and_then(|p| p.phone_layout)
                ));
                h.u32(sl.objects.len() as u32);
                for o in &sl.objects {
                    h.str(&o.id);
                    h.str(crate::object_words::kind_name(&o.kind));
                    h.bool(o.phone.as_ref().is_some_and(|p| p.hide));
                }
            }
        }
        "phone-hidden-way-on" => {
            h.tag("phone-hidden-way-on");
            if let Some(sl) = slide {
                hash_listed_objects(h, course, sl, finding, false, |h, o| {
                    h.str(crate::object_words::kind_name(&o.kind));
                    h.bool(o.phone.as_ref().is_some_and(|p| p.hide));
                });
                hash_slide_triggers(h, sl);
            }
        }
        "phone-text-size" | "phone-label-room" => {
            h.tag(finding.check);
            if let Some(sl) = slide {
                hash_listed_objects(h, course, sl, finding, false, |h, o| {
                    h.bool(o.phone.as_ref().is_some_and(|p| p.hide));
                    h.f32(o.frame.w);
                    h.f32(o.frame.h);
                    hash_text_and_colors(h, o, &course.theme);
                });
            }
        }
        _ => {
            h.tag("phone-hidden-video");
            if let Some(sl) = slide {
                hash_listed_objects(h, course, sl, finding, false, |h, o| {
                    h.bool(o.phone.as_ref().is_some_and(|p| p.hide));
                    hash_media_source(h, o);
                });
                h.str(&format!("{:?}", course.player_for(sl)));
            }
        }
    }
}

fn find_slide_object<'a>(course: &'a Course, slide: &'a Slide, id: &str) -> Option<&'a Object> {
    if let Some((obj, _)) = slide.object(id) {
        return Some(obj);
    }
    for (master, hidden) in course.master_layers(slide) {
        if !hidden && let Some((obj, _)) = master.object(id) {
            return Some(obj);
        }
    }
    None
}

fn hash_listed_objects(
    h: &mut StableHasher,
    course: &Course,
    slide: &Slide,
    finding: &AuditFinding,
    include_count: bool,
    mut f: impl FnMut(&mut StableHasher, &Object),
) {
    let ids = if !finding.objects.is_empty() {
        canonical_check_objects(&finding.objects)
    } else if let Some(id) = &finding.object {
        vec![id.clone()]
    } else {
        Vec::new()
    };
    if include_count {
        h.u32(ids.len() as u32);
    }
    for id in ids {
        h.str(&id);
        if let Some(obj) = find_slide_object(course, slide, &id) {
            h.byte(1);
            f(h, obj);
        } else if let Some((group, _)) = slide.group(&id) {
            h.byte(2);
            h.str(&group.id);
            h.str(&group.name);
            h.opt_str(group.description.as_deref());
            h.bool(group.interactive);
            let members = slide.group_members(&id);
            h.u32(members.len() as u32);
            for member in members {
                h.str(&member.id);
                f(h, member);
            }
        } else {
            h.byte(0);
        }
    }
}

fn obj_has_opaque_self_ground(obj: &Object, theme: &Theme) -> bool {
    if !obj.opacity.is_finite() || obj.opacity < 1.0 {
        return false;
    }
    let has_fill_style = matches!(
        &obj.kind,
        ObjectKind::Shape {
            fill_style: Some(_),
            ..
        } | ObjectKind::Button {
            fill_style: Some(_),
            ..
        }
    );
    !has_fill_style && has_opaque_ground(obj, theme)
}

fn hash_backdrop_objects(h: &mut StableHasher, course: &Course, slide: &Slide, obj: &Object) {
    if obj_has_opaque_self_ground(obj, &course.theme) {
        h.byte(0);
        return;
    }
    let Some(frame) = Frame::from_rect(&obj.frame) else {
        h.byte(0);
        return;
    };
    let mut below: Vec<&Object> = master_graphics(course, slide);
    let mut layer_presentation = None;
    if let Some(idx) = slide.objects.iter().position(|o| o.id == obj.id) {
        below.extend(slide.objects.iter().take(idx));
    } else if let Some((layer, idx)) = slide.layers.iter().find_map(|layer| {
        layer
            .objects
            .iter()
            .position(|o| o.id == obj.id)
            .map(|i| (layer, i))
    }) {
        layer_presentation = Some(layer.presentation);
        below.extend(
            slide
                .objects
                .iter()
                .filter(|o| !layer.hides_base_object(&o.id)),
        );
        below.extend(layer.objects.iter().take(idx));
    } else {
        h.byte(0);
        return;
    }
    h.byte(1);
    h.str(&format!("{layer_presentation:?}"));
    let overlapping: Vec<&Object> = below
        .into_iter()
        .filter(|bg| {
            !bg.is_placeholder()
                && !bg.editor_hidden
                && visual_bounds(bg).is_some_and(|bounds| bounds.overlaps(frame))
        })
        .collect();
    h.u32(overlapping.len() as u32);
    for bg in overlapping {
        hash_backdrop_object(h, bg);
    }
}

fn hash_backdrop_object(h: &mut StableHasher, bg: &Object) {
    h.str(&bg.id);
    h.str(crate::object_words::kind_name(&bg.kind));
    h.str(bg.start_state());
    h.f32(bg.opacity);
    h.f32(bg.rotation);
    h.str(&format!("{:?}", bg.backdrop));
    h.f32(bg.frame.x);
    h.f32(bg.frame.y);
    h.f32(bg.frame.w);
    h.f32(bg.frame.h);
    match &bg.kind {
        ObjectKind::Image { src, .. } => h.str(src),
        ObjectKind::Video { src, poster, .. } => {
            h.str(src);
            h.opt_str(poster.as_deref());
        }
        ObjectKind::Shape {
            shape,
            adjust,
            fill,
            fill_style,
            ..
        } => {
            h.str(&format!("{shape:?}"));
            h.u32(adjust.len() as u32);
            for &a in adjust {
                h.f32(a);
            }
            h.str(&fill.0);
            hash_fill_style(h, fill_style.as_ref());
        }
        ObjectKind::Text { fill, .. } => h.opt_str(fill.as_ref().map(|c| c.0.as_str())),
        ObjectKind::Button {
            fill, fill_style, ..
        } => {
            h.str(&fill.0);
            hash_fill_style(h, fill_style.as_ref());
        }
        ObjectKind::Path { path } => {
            h.bool(path.closed);
            h.opt_str(path.fill.as_ref().map(|c| c.0.as_str()));
            hash_fill_style(h, path.fill_style.as_ref());
        }
        ObjectKind::Chart { background, .. } => {
            h.opt_str(background.as_ref().map(|c| c.0.as_str()));
        }
        ObjectKind::Icon { name, fill, .. } => {
            h.str(name);
            h.str(&fill.0);
        }
        _ => {}
    }
}

fn hash_object_alt_source(h: &mut StableHasher, obj: &Object) {
    h.str(crate::object_words::kind_name(&obj.kind));
    h.bool(obj.decorative);
    h.opt_str(obj.description.as_deref());
    match &obj.kind {
        ObjectKind::Image { src, alt, .. } => {
            h.str(src);
            h.str(alt);
        }
        ObjectKind::Video { src, .. } | ObjectKind::Audio { src, .. } => {
            h.str(src);
        }
        ObjectKind::Chart { title, series, .. } => {
            h.opt_str(title.as_deref());
            h.u32(series.len() as u32);
            for s in series {
                h.str(&s.name);
            }
        }
        _ => {}
    }
}

fn hash_media_source(h: &mut StableHasher, obj: &Object) {
    h.str(crate::object_words::kind_name(&obj.kind));
    h.opt_str(obj.description.as_deref());
    match &obj.kind {
        ObjectKind::Video {
            src,
            autoplay,
            captions,
            caption_tracks,
            ..
        }
        | ObjectKind::Audio {
            src,
            autoplay,
            captions,
            caption_tracks,
            ..
        } => {
            h.str(src);
            h.bool(*autoplay);
            h.opt_str(captions.as_deref());
            h.u32(caption_tracks.len() as u32);
            for t in caption_tracks {
                h.str(&t.src);
                h.str(&t.language);
            }
        }
        _ => {}
    }
}

fn hash_control_name(h: &mut StableHasher, obj: &Object, theme: &Theme) {
    h.str(crate::object_words::kind_name(&obj.kind));
    h.bool(obj.decorative);
    h.opt_str(obj.description.as_deref());
    h.str(&obj.name);
    hash_text_and_colors(h, obj, theme);
    match &obj.kind {
        ObjectKind::Image { src, alt, .. } => {
            h.str(src);
            h.str(alt);
        }
        ObjectKind::Checkbox { label, .. } | ObjectKind::Hotspot { label, .. } => {
            h.str(label);
        }
        ObjectKind::TextEntry { placeholder, .. } => {
            h.str(placeholder);
        }
        ObjectKind::Marker { title, body, .. } => {
            h.str(title);
            h.str(body);
        }
        ObjectKind::Video { src, .. } | ObjectKind::Audio { src, .. } => {
            h.str(src);
        }
        _ => {}
    }
}

fn hash_interactive_groups(h: &mut StableHasher, slide: &Slide) {
    let groups: Vec<_> = slide
        .groups
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.groups.iter()))
        .collect();
    h.u32(groups.len() as u32);
    for g in groups {
        h.str(&g.id);
        h.str(&g.name);
        h.opt_str(g.description.as_deref());
        h.bool(g.interactive);
    }
}

fn hash_theme_colors(h: &mut StableHasher, theme: &Theme) {
    h.str(&theme.background.0);
    h.str(&theme.text.0);
    h.str(&theme.accent.0);
    for slot in crate::ALL_THEME_COLOR_SLOTS {
        h.opt_str(theme.slot(slot).map(|c| c.0.as_str()));
    }
}

fn hash_style_summary(h: &mut StableHasher, style: &TextStyle) {
    h.str(&style.font);
    h.f32(style.size);
    h.str(&style.color.0);
    h.bool(style.bold);
    match style.weight {
        Some(w) => {
            h.byte(1);
            h.u32(u32::from(w));
        }
        None => h.byte(0),
    }
    h.bool(style.italic);
}

fn hash_opt_style_summary(h: &mut StableHasher, style: Option<&TextStyle>) {
    match style {
        Some(s) => {
            h.byte(1);
            hash_style_summary(h, s);
        }
        None => h.byte(0),
    }
}

fn hash_fill_style(h: &mut StableHasher, fill: Option<&crate::FillStyle>) {
    let Some(fill) = fill else {
        h.byte(0);
        return;
    };
    h.byte(1);
    match fill {
        crate::FillStyle::Linear { angle, stops } => {
            h.tag("linear");
            h.f32(*angle);
            h.u32(stops.len() as u32);
            for s in stops {
                h.f32(s.position);
                h.str(&s.color.0);
            }
        }
        crate::FillStyle::Radial { center, stops } => {
            h.tag("radial");
            h.f32(center[0]);
            h.f32(center[1]);
            h.u32(stops.len() as u32);
            for s in stops {
                h.f32(s.position);
                h.str(&s.color.0);
            }
        }
        crate::FillStyle::Picture {
            src,
            mode,
            tile_scale,
        } => {
            h.tag("picture");
            h.str(src);
            h.str(&format!("{mode:?}"));
            h.f32(tile_scale[0]);
            h.f32(tile_scale[1]);
        }
        crate::FillStyle::Pattern { preset, fg, bg } => {
            h.tag("pattern");
            h.str(preset);
            h.str(&fg.0);
            h.str(&bg.0);
        }
    }
}

fn hash_text_and_colors(h: &mut StableHasher, obj: &Object, theme: &Theme) {
    let runs = resolved_runs(obj, theme);
    if !runs.is_empty() {
        h.tag("runs");
        h.u32(runs.len() as u32);
        for run in runs {
            h.str(run.text);
            h.f32(run.size);
            h.rgba(run.color);
            h.bool(run.bold);
        }
    }
    match &obj.kind {
        ObjectKind::Text { style, .. } => hash_style_summary(h, style),
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => hash_style_summary(h, &shape_text.style),
        ObjectKind::Button { label, style, .. } => {
            h.str(label);
            if let Some(style) = style {
                h.byte(1);
                hash_style_summary(h, style);
            } else {
                h.byte(0);
            }
        }
        ObjectKind::Chart {
            title,
            text_size,
            text_color,
            background,
            ..
        } => {
            h.opt_str(title.as_deref());
            match text_size {
                Some(s) => {
                    h.byte(1);
                    h.f32(*s);
                }
                None => h.byte(0),
            }
            h.opt_str(text_color.as_ref().map(|c| c.0.as_str()));
            h.opt_str(background.as_ref().map(|c| c.0.as_str()));
        }
        _ => {}
    }
}

fn hash_object_fill_and_outline(h: &mut StableHasher, obj: &Object) {
    match &obj.kind {
        ObjectKind::Text { fill, .. } => h.opt_str(fill.as_ref().map(|c| c.0.as_str())),
        ObjectKind::Shape {
            fill, fill_style, ..
        } => {
            h.str(&fill.0);
            hash_fill_style(h, fill_style.as_ref());
        }
        ObjectKind::Button {
            fill, fill_style, ..
        } => {
            h.str(&fill.0);
            hash_fill_style(h, fill_style.as_ref());
        }
        ObjectKind::Chart { background, .. } => {
            h.opt_str(background.as_ref().map(|c| c.0.as_str()));
        }
        _ => {}
    }
}

fn hash_slide_triggers(h: &mut StableHasher, slide: &Slide) {
    let all: Vec<_> = slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        .collect();
    h.u32(all.len() as u32);
    for t in all {
        h.bool(t.disabled);
        h.str(&format!("{:?}", t.when));
        h.str(&format!("{:?}", t.action));
    }
}

/// Keep only accepted entries that match a current audit finding on `course`,
/// canonicalize `objects`, deduplicate, and cap at [`MAX_ACCEPTED_CHECKS`].
/// Returns immediately without auditing when `course.accepted_checks` is empty.
#[must_use]
pub fn prune_accepted_checks(course: &Course) -> Vec<AcceptedCheck> {
    if course.accepted_checks.is_empty() {
        return Vec::new();
    }
    let report = course.audit();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for finding in &report.accepted {
        if out.len() >= MAX_ACCEPTED_CHECKS {
            break;
        }
        let entry = accepted_check_for(course, finding);
        if seen.insert(entry.clone()) {
            out.push(entry);
        }
    }
    out
}

/// Serialize the course's live accepted checks for `checks.json`.
/// Returns `None` when none remain after pruning, so no `checks.json` file is
/// written. Uses pretty JSON while it fits in [`MAX_CHECKS_BYTES`], and falls
/// back to compact JSON bounded to [`MAX_CHECKS_BYTES`] rather than silently
/// dropping all entries.
#[must_use]
pub fn serialize_accepted_checks(course: &Course) -> Option<Vec<u8>> {
    if course.accepted_checks.is_empty() {
        return None;
    }
    let accepted = prune_accepted_checks(course);
    if accepted.is_empty() {
        return None;
    }
    serialize_accepted_list(&accepted)
}

fn serialize_accepted_list(accepted: &[AcceptedCheck]) -> Option<Vec<u8>> {
    if accepted.is_empty() {
        return None;
    }
    struct Bounded(Vec<u8>);
    impl std::io::Write for Bounded {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() >= MAX_CHECKS_BYTES.saturating_sub(self.0.len()) {
                return Err(std::io::Error::other("checks size limit"));
            }
            self.0.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let file = ChecksFile {
        schema_version: CHECKS_SCHEMA_VERSION,
        accepted: accepted.to_vec(),
    };
    let mut out = Bounded(Vec::new());
    if serde_json::to_writer_pretty(&mut out, &file).is_ok() {
        out.0.push(b'\n');
        return Some(out.0);
    }
    let prefix = format!(r#"{{"schema_version":{CHECKS_SCHEMA_VERSION},"accepted":["#);
    const SUFFIX: &[u8] = b"]}\n";
    let mut buf = Vec::with_capacity(MAX_CHECKS_BYTES.min(64 * 1024));
    buf.extend_from_slice(prefix.as_bytes());
    let mut count = 0usize;
    for entry in accepted {
        let Ok(item) = serde_json::to_vec(entry) else {
            continue;
        };
        let comma = usize::from(count > 0);
        let needed = buf
            .len()
            .saturating_add(comma)
            .saturating_add(item.len())
            .saturating_add(SUFFIX.len());
        if needed > MAX_CHECKS_BYTES {
            if count > 0 {
                break;
            }
            continue;
        }
        if count > 0 {
            buf.push(b',');
        }
        buf.extend_from_slice(&item);
        count = count.saturating_add(1);
    }
    if count == 0 {
        return None;
    }
    buf.extend_from_slice(SUFFIX);
    Some(buf)
}

fn is_safe_ref(s: &str, max_bytes: usize) -> bool {
    !s.is_empty() && s.len() <= max_bytes && !s.chars().any(char::is_control)
}

fn is_valid_fingerprint(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_FINGERPRINT_BYTES && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Parse `checks.json` bytes defensively. Any broken, oversized, unsupported,
/// unknown-field, or hostile payload yields an empty list instead of failing
/// to open the course. Duplicate entries are deduplicated.
#[must_use]
pub fn parse_accepted_checks(bytes: &[u8]) -> Vec<AcceptedCheck> {
    if bytes.len() > MAX_CHECKS_BYTES {
        return Vec::new();
    }
    let Ok(file) = serde_json::from_slice::<ChecksFile>(bytes) else {
        return Vec::new();
    };
    if file.schema_version != CHECKS_SCHEMA_VERSION {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for entry in file.accepted.into_iter().take(MAX_ACCEPTED_CHECKS) {
        if !is_safe_ref(&entry.check, MAX_CHECK_ID_BYTES)
            || !is_valid_fingerprint(&entry.fingerprint)
        {
            continue;
        }
        if entry
            .slide
            .as_deref()
            .is_some_and(|s| !is_safe_ref(s, MAX_CHECK_REF_BYTES))
        {
            continue;
        }
        if entry
            .object
            .as_deref()
            .is_some_and(|s| !is_safe_ref(s, MAX_CHECK_REF_BYTES))
        {
            continue;
        }
        if entry.objects.len() > MAX_CHECK_OBJECTS
            || entry
                .objects
                .iter()
                .any(|s| !is_safe_ref(s, MAX_CHECK_REF_BYTES))
        {
            continue;
        }
        let cleaned = AcceptedCheck {
            check: entry.check,
            slide: entry.slide,
            object: entry.object,
            objects: canonical_check_objects(&entry.objects),
            fingerprint: entry.fingerprint.to_ascii_lowercase(),
        };
        if seen.insert(cleaned.clone()) {
            out.push(cleaned);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hello() -> Course {
        Course::from_json(include_str!("../../../examples/hello-course/course.json"))
            .expect("hello")
    }

    #[test]
    fn course_json_byte_identical_with_and_without_accepted_checks() {
        let mut course = hello();
        let before = course.to_json().expect("json before");
        let compact_before = course.to_json_compact().expect("compact before");
        course.accepted_checks.push(AcceptedCheck {
            check: "alt-text".to_owned(),
            slide: Some("s1".to_owned()),
            object: Some("img1".to_owned()),
            objects: Vec::new(),
            fingerprint: "0123456789abcdef0123456789abcdef".to_owned(),
        });
        assert_eq!(course.to_json().expect("json after"), before);
        assert_eq!(
            course.to_json_compact().expect("compact after"),
            compact_before
        );
    }

    #[test]
    fn image_src_change_brings_back_alt_text_but_move_does_not() {
        let mut course = hello();
        let obj: Object = serde_json::from_str(
            r#"{"id":"img1","kind":{"type":"image","src":"a.png","alt":""},"frame":{"x":10,"y":10,"w":100,"h":100}}"#,
        )
        .expect("image");
        course.scenes[0].slides[0].objects.push(obj);
        let finding = course
            .audit()
            .findings
            .into_iter()
            .find(|f| f.check == "alt-text" && f.object.as_deref() == Some("img1"))
            .expect("alt-text finding");
        let accepted = accepted_check_for(&course, &finding);
        course.accepted_checks.push(accepted.clone());

        // Accepted now.
        let report = course.audit();
        assert!(!report.findings.iter().any(|f| f.check == "alt-text"));
        assert_eq!(report.accepted.len(), 1);

        // Moving the image does NOT bring the finding back.
        course.scenes[0].slides[0]
            .objects
            .iter_mut()
            .find(|o| o.id == "img1")
            .expect("img1")
            .frame
            .x = 250.0;
        let moved = course.audit();
        assert!(!moved.findings.iter().any(|f| f.check == "alt-text"));
        assert_eq!(moved.accepted.len(), 1);

        // Replacing the picture file DOES bring the finding back.
        if let ObjectKind::Image { src, .. } = &mut course.scenes[0].slides[0]
            .objects
            .iter_mut()
            .find(|o| o.id == "img1")
            .expect("img1")
            .kind
        {
            *src = "b.png".to_owned();
        }
        let replaced = course.audit();
        assert!(replaced.findings.iter().any(|f| f.check == "alt-text"));
        assert!(replaced.accepted.is_empty());
    }

    #[test]
    fn two_text_size_findings_on_one_object_are_distinct() {
        let mut course = hello();
        let obj: Object = serde_json::from_str(
            r##"{
                "id":"t1",
                "kind":{
                    "type":"text",
                    "text":"First small\nSecond small",
                    "style":{"font":"Inter","size":12,"color":"#000000"},
                    "runs":[
                        {"text":"First small","size":12},
                        {"text":"Second small","size":11}
                    ]
                },
                "frame":{"x":10,"y":10,"w":200,"h":100}
            }"##,
        )
        .expect("text");
        course.scenes[0].slides[0].objects.push(obj);
        let findings: Vec<_> = course
            .audit()
            .findings
            .into_iter()
            .filter(|f| f.check == "text-size" && f.object.as_deref() == Some("t1"))
            .collect();
        assert_eq!(findings.len(), 2, "{findings:?}");

        let fp0 = finding_fingerprint(&course, &findings[0]);
        let fp1 = finding_fingerprint(&course, &findings[1]);
        assert_ne!(fp0, fp1);

        course
            .accepted_checks
            .push(accepted_check_for(&course, &findings[0]));
        let report = course.audit();
        let left: Vec<_> = report
            .findings
            .iter()
            .filter(|f| f.check == "text-size" && f.object.as_deref() == Some("t1"))
            .collect();
        assert_eq!(left.len(), 1);
        assert_eq!(report.accepted.len(), 1);
        assert_eq!(report.accepted[0].message, findings[0].message);
    }

    #[test]
    fn hostile_and_broken_checks_json_ignored() {
        assert!(parse_accepted_checks(b"").is_empty());
        assert!(parse_accepted_checks(b"not json").is_empty());
        assert!(parse_accepted_checks(br#"{"schema_version":99,"accepted":[]}"#).is_empty());
        assert!(
            parse_accepted_checks(br#"{"schema_version":1,"extra":true,"accepted":[]}"#).is_empty()
        );
        let huge = vec![b' '; MAX_CHECKS_BYTES + 1];
        assert!(parse_accepted_checks(&huge).is_empty());

        // Duplicate entries are deduplicated cleanly.
        let dup = br#"{
            "schema_version": 1,
            "accepted": [
                {"check":"alt-text","slide":"s1","object":"o1","fingerprint":"abcd"},
                {"check":"alt-text","slide":"s1","object":"o1","fingerprint":"ABCD"}
            ]
        }"#;
        let parsed = parse_accepted_checks(dup);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].fingerprint, "abcd");

        // Invalid entries skipped without dropping valid ones.
        let mixed = br#"{
            "schema_version": 1,
            "accepted": [
                {"check":"bad\nname","fingerprint":"abcd"},
                {"check":"alt-text","fingerprint":"not-hex!"},
                {"check":"alt-text","slide":"s1","object":"o1","fingerprint":"0123abcd"}
            ]
        }"#;
        let parsed = parse_accepted_checks(mixed);
        assert_eq!(parsed.len(), 1);
    }

    #[test]
    fn serialize_prunes_dead_entries_and_returns_none_when_empty() {
        let mut course = hello();
        let slide_id = course.scenes[0].slides[0].id.clone();
        assert!(serialize_accepted_checks(&course).is_none());

        course.accepted_checks.push(AcceptedCheck {
            check: "alt-text".to_owned(),
            slide: Some("missing-slide".to_owned()),
            object: Some("img1".to_owned()),
            objects: Vec::new(),
            fingerprint: "abcd".to_owned(),
        });
        course.accepted_checks.push(AcceptedCheck {
            check: "alt-text".to_owned(),
            slide: Some(slide_id.clone()),
            object: Some("missing-obj".to_owned()),
            objects: Vec::new(),
            fingerprint: "abcd".to_owned(),
        });
        assert!(serialize_accepted_checks(&course).is_none());

        course.scenes[0].slides[0].title.clear();
        let finding = course
            .audit()
            .findings
            .into_iter()
            .find(|f| f.check == "slide-title" && f.slide.as_deref() == Some(slide_id.as_str()))
            .expect("slide-title finding");
        course
            .accepted_checks
            .push(accepted_check_for(&course, &finding));
        let bytes = serialize_accepted_checks(&course).expect("some checks");
        let parsed = parse_accepted_checks(&bytes);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].check, "slide-title");
    }

    #[test]
    fn contrast_unknown_comes_back_on_bg_fill_opacity_and_question_style_changes() {
        // 1. Slide background_fill change brings back contrast-unknown on text.
        let mut course: Course = serde_json::from_str(
            r##"{
                "schema_version": 2, "id": "c", "title": "Course",
                "scenes": [{ "id": "sc", "title": "S", "slides": [{
                    "id": "s1", "title": "One",
                    "background_fill": {
                        "type": "linear", "angle": 90.0,
                        "stops": [
                            {"position": 0.0, "color": "#111111"},
                            {"position": 1.0, "color": "#eeeeee"}
                        ]
                    },
                    "objects": [
                        {
                            "id": "t1",
                            "kind": { "type": "text", "text": "Hello", "style": { "font": "Inter", "size": 20, "color": "#333333" } },
                            "frame": { "x": 10, "y": 10, "w": 200, "h": 50 }
                        },
                        {
                            "id": "b1",
                            "opacity": 0.5,
                            "kind": { "type": "button", "label": "Go", "fill": "#2F6FEB" },
                            "frame": { "x": 10, "y": 80, "w": 120, "h": 40 }
                        }
                    ],
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "Pick one",
                        "prompt_style": { "font": "Inter", "size": 24, "color": "#333333" },
                        "choices": [{ "id": "a", "text": "Alpha", "correct": true }]
                    }
                }] }]
            }"##,
        )
        .expect("course");

        let findings = course.audit().findings;
        let text_f = findings
            .iter()
            .find(|f| f.check == "contrast-unknown" && f.object.as_deref() == Some("t1"))
            .expect("t1 contrast-unknown")
            .clone();
        let btn_f = findings
            .iter()
            .find(|f| f.check == "contrast-unknown" && f.object.as_deref() == Some("b1"))
            .expect("b1 contrast-unknown")
            .clone();
        let prompt_f = findings
            .iter()
            .find(|f| {
                f.check == "contrast-unknown"
                    && f.object.is_none()
                    && f.message.contains("Pick one")
            })
            .expect("prompt contrast-unknown")
            .clone();

        course
            .accepted_checks
            .push(accepted_check_for(&course, &text_f));
        course
            .accepted_checks
            .push(accepted_check_for(&course, &btn_f));
        course
            .accepted_checks
            .push(accepted_check_for(&course, &prompt_f));
        assert_eq!(course.audit().accepted.len(), 3);

        // Changing button opacity brings back button contrast-unknown, not text or prompt.
        course.scenes[0].slides[0].objects[1].opacity = 0.6;
        let after_opacity = course.audit();
        assert!(
            after_opacity
                .findings
                .iter()
                .any(|f| f.check == "contrast-unknown" && f.object.as_deref() == Some("b1")),
            "changing button opacity must bring contrast-unknown back"
        );
        assert_eq!(after_opacity.accepted.len(), 2);

        // Changing question prompt_style color brings back prompt contrast-unknown.
        course.scenes[0].slides[0]
            .question
            .as_mut()
            .expect("q")
            .prompt_style
            .as_mut()
            .expect("ps")
            .color = crate::Color("#555555".to_owned());
        let after_prompt_style = course.audit();
        assert!(
            after_prompt_style
                .findings
                .iter()
                .any(|f| f.check == "contrast-unknown"
                    && f.object.is_none()
                    && f.message.contains("Pick one")),
            "changing question prompt_style color must bring contrast-unknown back"
        );
        assert_eq!(after_prompt_style.accepted.len(), 1);

        // Changing slide background_fill gradient brings back text contrast-unknown.
        course.scenes[0].slides[0].background_fill = Some(crate::FillStyle::Linear {
            angle: 180.0,
            stops: vec![
                crate::GradientStop {
                    position: 0.0,
                    color: crate::Color("#222222".to_owned()),
                },
                crate::GradientStop {
                    position: 1.0,
                    color: crate::Color("#dddddd".to_owned()),
                },
            ],
        });
        let after_bg_fill = course.audit();
        assert!(
            after_bg_fill
                .findings
                .iter()
                .any(|f| f.check == "contrast-unknown" && f.object.as_deref() == Some("t1")),
            "changing slide background_fill must bring contrast-unknown back"
        );
        assert!(after_bg_fill.accepted.is_empty());
    }

    #[test]
    fn control_name_and_hotspot_alternative_come_back_when_target_changes() {
        // Interactive image with empty alt gets both alt-text and control-name.
        let mut course: Course = serde_json::from_str(
            r##"{
                "schema_version": 1, "id": "c", "title": "Course",
                "scenes": [{ "id": "sc", "title": "S", "slides": [{
                    "id": "s1", "title": "One",
                    "objects": [
                        { "id": "img1", "kind": { "type": "image", "src": "a.png", "alt": "" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 100 } }
                    ],
                    "triggers": [
                        { "when": { "event": "click", "object": "img1" }, "action": { "action": "jump_to_slide", "target": "next" } }
                    ]
                }] }]
            }"##,
        )
        .expect("course");
        let ctrl_f = course
            .audit()
            .findings
            .into_iter()
            .find(|f| f.check == "control-name" && f.object.as_deref() == Some("img1"))
            .expect("control-name");
        course
            .accepted_checks
            .push(accepted_check_for(&course, &ctrl_f));
        assert!(
            course
                .audit()
                .accepted
                .iter()
                .any(|f| f.check == "control-name" && f.object.as_deref() == Some("img1"))
        );

        // Replacing interactive image file must bring control-name back.
        if let ObjectKind::Image { src, .. } = &mut course.scenes[0].slides[0].objects[0].kind {
            *src = "b.png".to_owned();
        }
        assert!(
            course
                .audit()
                .findings
                .iter()
                .any(|f| f.check == "control-name" && f.object.as_deref() == Some("img1")),
            "replacing an interactive image's file must bring control-name back"
        );

        // Hotspot region outside hotspot image: moving the hotspot image brings it back,
        // while moving an unrelated object does not.
        let mut hs: Course = serde_json::from_str(
            r##"{
                "schema_version": 1, "id": "c", "title": "Course",
                "scenes": [{ "id": "sc", "title": "S", "slides": [{
                    "id": "s1", "title": "One",
                    "objects": [
                        { "id": "map", "kind": { "type": "image", "src": "map.png", "alt": "Map" }, "frame": { "x": 10, "y": 10, "w": 200, "h": 200 } },
                        { "id": "other", "kind": { "type": "shape", "shape": "rectangle", "fill": "#cccccc" }, "frame": { "x": 400, "y": 10, "w": 50, "h": 50 } }
                    ],
                    "question": {
                        "kind": "hotspot",
                        "prompt": "Find the exit",
                        "choices": [],
                        "hotspot_image": "map",
                        "regions": [
                            { "id": "r1", "shape": "rect", "label": "Exit", "correct": true, "x": 500, "y": 500, "w": 40, "h": 40 },
                            { "id": "r2", "shape": "rect", "label": "Wall", "correct": false, "x": 20, "y": 20, "w": 40, "h": 40 }
                        ]
                    }
                }] }]
            }"##,
        )
        .expect("hs");
        let hs_f = hs
            .audit()
            .findings
            .into_iter()
            .find(|f| f.check == "hotspot-alternative" && f.message.contains("outside"))
            .expect("hotspot outside finding");
        hs.accepted_checks.push(accepted_check_for(&hs, &hs_f));
        assert_eq!(hs.audit().accepted.len(), 1);

        // Moving unrelated object does NOT bring it back.
        hs.scenes[0].slides[0].objects[1].frame.x = 450.0;
        assert_eq!(hs.audit().accepted.len(), 1);

        // Moving the hotspot image DOES bring it back.
        hs.scenes[0].slides[0].objects[0].frame.x = 50.0;
        assert!(
            hs.audit()
                .findings
                .iter()
                .any(|f| f.check == "hotspot-alternative" && f.message.contains("outside")),
            "moving the hotspot image must bring hotspot-alternative back"
        );
    }

    #[test]
    fn renaming_a_master_keeps_accepted_findings_on_it() {
        let mut course: Course = serde_json::from_str(
            r#"{
                "schema_version": 1, "id": "c", "title": "Course",
                "masters": [{
                    "id": "m1", "title": "Old Master",
                    "objects": [{
                        "id": "logo",
                        "kind": { "type": "image", "src": "logo.png", "alt": "" },
                        "frame": { "x": 10, "y": 10, "w": 80, "h": 40 }
                    }]
                }],
                "scenes": [{ "id": "sc", "title": "S", "slides": [{
                    "id": "s1", "title": "One", "master": "m1"
                }] }]
            }"#,
        )
        .expect("course");
        let finding = course
            .audit()
            .findings
            .into_iter()
            .find(|f| f.check == "alt-text" && f.slide.as_deref() == Some("m1"))
            .expect("master alt-text finding");
        course
            .accepted_checks
            .push(accepted_check_for(&course, &finding));
        assert_eq!(course.audit().accepted.len(), 1);

        // Retitling the master must NOT reopen the accepted finding.
        course.masters[0].title = "Brand Layout".to_owned();
        let after_rename = course.audit();
        assert_eq!(after_rename.accepted.len(), 1);
        assert!(
            !after_rename
                .findings
                .iter()
                .any(|f| f.check == "alt-text" && f.slide.as_deref() == Some("m1"))
        );

        // Changing the image itself on the master DOES bring the finding back.
        if let ObjectKind::Image { src, .. } = &mut course.masters[0].objects[0].kind {
            *src = "logo2.png".to_owned();
        }
        let after_replace = course.audit();
        assert!(after_replace.accepted.is_empty());
        assert!(
            after_replace
                .findings
                .iter()
                .any(|f| f.check == "alt-text" && f.slide.as_deref() == Some("m1"))
        );
    }

    #[test]
    fn empty_accepted_checks_short_circuits_on_large_course() {
        let mut course = hello();
        let template = course.scenes[0].slides[0].clone();
        for i in 1..2_000usize {
            let mut s = template.clone();
            s.id = format!("s{i}");
            course.scenes[0].slides.push(s);
        }
        assert!(prune_accepted_checks(&course).is_empty());
        assert!(serialize_accepted_checks(&course).is_none());
    }
}
