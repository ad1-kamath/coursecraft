//! Fixes and navigation targets for automated accessibility findings.
//!
//! [`suggest_audit_fix`] inspects the real [`Course`] (never the `at_start`
//! copy used by [`Course::audit`]) and the structured fields of a finding
//! (`check`, `slide`, `object`, `objects`). [`fix_accessibility`] applies
//! either all safe fixes or a caller-chosen list of safe and one-at-a-time
//! fixes directly to the real course.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::audit::{
    Frame, has_description, has_label, has_pause_or_stop, hidden_groups, in_groups, is_interactive,
    needs_keyboard_access,
};
use crate::{
    Course, Event, MIN_TARGET_PX, MIN_TEXT_PX, Object, ObjectKind, QuestionKind, Slide,
    normalize_slide_title_from_text, object_text_plain, phone_bad_orders,
};

/// Whether an [`AuditFix`] runs in "Fix all", only one at a time, or just navigates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditFixKind {
    Safe,
    OneAtATime,
    GoTo,
}

/// Where a "go there" fix sends the author.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditTarget {
    /// Open the Suggest alt text dialog for this slide (and object, if any).
    AltText {
        slide: String,
        object: Option<String>,
    },
    /// Open the captions editor for this video or audio clip.
    Captions { slide: String, object: String },
    /// Select the object and focus its description field in Properties.
    ControlName { slide: String, object: String },
    /// Open the "Fix hard-to-read colours" dialog.
    Contrast {
        slide: String,
        object: Option<String>,
    },
    /// Go to the slide so the author can write a title.
    SlideTitle { slide: String },
    /// Open the Question panel of this slide.
    Question { slide: String },
}

/// A concrete repair that modifies the course.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditRepair {
    /// Renumber `focus_order` values on `slide` so none repeat while keeping
    /// the exact Tab order a learner gets today.
    FocusOrder { slide: String },
    /// Clear invalid `phone.order` values (`0` or `> MAX_PHONE_ORDER`) on `slide`.
    PhoneOrder { slide: String, objects: Vec<String> },
    /// Clear `decorative` on `object` (only when it already has a label or description).
    ClearDecorative { slide: String, object: String },
    /// Fill an empty `slide.title` from the slide's title object, question prompt,
    /// or first text in reading order.
    SlideTitle { slide: String, title: String },
    /// Raise every text run below 16 px on `object` to 16 px.
    TextSize { slide: String, object: String },
    /// Grow `object`'s frame to at least 24 by 24 around its middle, inside the slide.
    TargetSize { slide: String, object: String },
    /// Turn off `autoplay` on a video or audio object.
    TurnOffAutoplay { slide: String, object: String },
    /// Clear `phone.hide` on each `(owner_slide_id, object_id)` target.
    ShowOnPhones { targets: Vec<(String, String)> },
}

/// How one accessibility finding can be handled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditFix {
    /// Safe automatic repair (included in "Fix all").
    Safe(AuditRepair),
    /// One-at-a-time repair (never included in "Fix all").
    OneAtATime(AuditRepair),
    /// No automatic edit; navigate to where the author fixes it.
    GoTo(AuditTarget),
}

impl AuditFix {
    #[must_use]
    pub const fn kind(&self) -> AuditFixKind {
        match self {
            Self::Safe(_) => AuditFixKind::Safe,
            Self::OneAtATime(_) => AuditFixKind::OneAtATime,
            Self::GoTo(_) => AuditFixKind::GoTo,
        }
    }

    #[must_use]
    pub const fn repair(&self) -> Option<&AuditRepair> {
        match self {
            Self::Safe(repair) | Self::OneAtATime(repair) => Some(repair),
            Self::GoTo(_) => None,
        }
    }

    #[must_use]
    pub const fn is_safe(&self) -> bool {
        matches!(self, Self::Safe(_))
    }
}

/// Request selecting one finding for `course.fix_accessibility`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AuditFixRequest {
    pub check: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slide: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
}

/// One requested finding that could not be fixed automatically, with a reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuditSkip {
    pub check: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slide: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
    pub reason: String,
}

/// Result of [`fix_accessibility`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AuditFixOutcome {
    /// How many repairs changed the course.
    pub fixed: usize,
    /// Requested findings that were left alone, with a reason each.
    pub skipped: Vec<AuditSkip>,
}

/// Suggest a fix or navigation target for an [`crate::AuditFinding`].
#[must_use]
pub fn suggest_audit_fix(course: &Course, finding: &crate::AuditFinding) -> Option<AuditFix> {
    suggest_audit_fix_for(
        course,
        finding.check,
        finding.slide.as_deref(),
        finding.object.as_deref(),
        &finding.objects,
    )
}

/// Suggest a fix or navigation target from a finding's structured fields.
#[must_use]
pub fn suggest_audit_fix_for(
    course: &Course,
    check: &str,
    slide_id: Option<&str>,
    object_id: Option<&str>,
    objects: &[String],
) -> Option<AuditFix> {
    let slide_id = slide_id?;
    let slide = course.slide(slide_id)?;
    let contrast_known = if check == "contrast" {
        Some(contrast_places(course))
    } else {
        None
    };
    suggest_with_contrast(
        course,
        slide,
        check,
        object_id,
        objects,
        contrast_known.as_ref(),
    )
}

/// Like [`suggest_audit_fix_for`], reusing a precomputed set of known-background
/// contrast places (`(slide_id, object_id)`) so callers rendering a whole list
/// only measure contrast once.
#[must_use]
pub fn suggest_audit_fix_with_contrast(
    course: &Course,
    check: &str,
    slide_id: Option<&str>,
    object_id: Option<&str>,
    objects: &[String],
    known_contrast: &BTreeSet<(String, Option<String>)>,
) -> Option<AuditFix> {
    let slide_id = slide_id?;
    let slide = course.slide(slide_id)?;
    suggest_with_contrast(
        course,
        slide,
        check,
        object_id,
        objects,
        Some(known_contrast),
    )
}

/// Collect the `(slide_id, object_id)` places that have a known-background
/// contrast finding fixable by `course.fix_contrast`.
#[must_use]
pub fn contrast_places(course: &Course) -> BTreeSet<(String, Option<String>)> {
    course
        .contrast_pairs()
        .into_iter()
        .flat_map(|pair| pair.places)
        .map(|place| (place.slide, place.object))
        .collect()
}

fn suggest_with_contrast(
    course: &Course,
    slide: &Slide,
    check: &str,
    object_id: Option<&str>,
    objects: &[String],
    known_contrast: Option<&BTreeSet<(String, Option<String>)>>,
) -> Option<AuditFix> {
    match check {
        "focus-order" => has_duplicate_focus_order(slide).then(|| {
            AuditFix::Safe(AuditRepair::FocusOrder {
                slide: slide.id.clone(),
            })
        }),
        "phone-order" => {
            let bad = phone_bad_orders(slide);
            let objects: Vec<String> = match object_id {
                Some(id) => bad.into_iter().filter(|b| b == id).collect(),
                None => bad,
            };
            (!objects.is_empty()).then(|| {
                AuditFix::Safe(AuditRepair::PhoneOrder {
                    slide: slide.id.clone(),
                    objects,
                })
            })
        }
        "decorative-interactive" => {
            let obj_id = object_id?;
            let (object, _) = slide.object(obj_id)?;
            if object.is_placeholder()
                || !object.decorative
                || !needs_keyboard_access(slide, object)
            {
                return None;
            }
            if has_label(object) || has_description(object) {
                Some(AuditFix::Safe(AuditRepair::ClearDecorative {
                    slide: slide.id.clone(),
                    object: object.id.clone(),
                }))
            } else {
                Some(AuditFix::GoTo(AuditTarget::ControlName {
                    slide: slide.id.clone(),
                    object: object.id.clone(),
                }))
            }
        }
        "slide-title" => {
            if !slide.title.trim().is_empty() {
                return None;
            }
            match first_slide_text(course, slide) {
                Some(title) => Some(AuditFix::Safe(AuditRepair::SlideTitle {
                    slide: slide.id.clone(),
                    title,
                })),
                None => Some(AuditFix::GoTo(AuditTarget::SlideTitle {
                    slide: slide.id.clone(),
                })),
            }
        }
        "text-size" => {
            let obj_id = object_id?;
            let (object, _) = slide.object(obj_id)?;
            if object.is_placeholder() || object.decorative {
                return None;
            }
            has_small_text(object).then(|| {
                AuditFix::OneAtATime(AuditRepair::TextSize {
                    slide: slide.id.clone(),
                    object: object.id.clone(),
                })
            })
        }
        "target-size" => {
            let obj_id = object_id?;
            let (object, _) = slide.object(obj_id)?;
            if object.locked
                || object.is_placeholder()
                || object.decorative
                || !is_interactive(slide, object)
            {
                return None;
            }
            let frame = Frame::from_rect(&object.frame)?;
            needs_target_resize(course, frame).then(|| {
                AuditFix::OneAtATime(AuditRepair::TargetSize {
                    slide: slide.id.clone(),
                    object: object.id.clone(),
                })
            })
        }
        "autoplay-control" => {
            let obj_id = object_id?;
            let (object, _) = slide.object(obj_id)?;
            if object.is_placeholder()
                || object.decorative
                || !is_autoplay_media(object)
                || starts_hidden(slide, object)
                || has_pause_or_stop(slide, &object.id)
            {
                return None;
            }
            Some(AuditFix::OneAtATime(AuditRepair::TurnOffAutoplay {
                slide: slide.id.clone(),
                object: object.id.clone(),
            }))
        }
        "phone-hidden-video" => suggest_phone_hidden_video(course, slide, object_id, objects),
        "phone-hidden-way-on" => suggest_phone_hidden_way_on(slide, object_id, objects),
        "alt-text" => suggest_alt_text(slide, object_id),
        "hotspot-alternative" => slide.question.is_some().then(|| {
            AuditFix::GoTo(AuditTarget::Question {
                slide: slide.id.clone(),
            })
        }),
        "video-captions" | "audio-captions" => {
            let obj_id = object_id?;
            let (object, _) = slide.object(obj_id)?;
            matches!(
                object.kind,
                ObjectKind::Video { .. } | ObjectKind::Audio { .. }
            )
            .then(|| {
                AuditFix::GoTo(AuditTarget::Captions {
                    slide: slide.id.clone(),
                    object: object.id.clone(),
                })
            })
        }
        "control-name" => {
            let obj_id = object_id?;
            let (object, _) = slide.object(obj_id)?;
            Some(AuditFix::GoTo(AuditTarget::ControlName {
                slide: slide.id.clone(),
                object: object.id.clone(),
            }))
        }
        "contrast" => {
            let known = known_contrast?;
            let key = (slide.id.clone(), object_id.map(str::to_owned));
            known.contains(&key).then(|| {
                AuditFix::GoTo(AuditTarget::Contrast {
                    slide: slide.id.clone(),
                    object: object_id.map(str::to_owned),
                })
            })
        }
        _ => None,
    }
}

fn push_unique_target(targets: &mut Vec<(String, String)>, slide_id: &str, obj_id: &str) {
    if !targets.iter().any(|(s, o)| s == slide_id && o == obj_id) {
        targets.push((slide_id.to_owned(), obj_id.to_owned()));
    }
}

fn is_hidden_phone_video(object: &Object) -> bool {
    matches!(object.kind, ObjectKind::Video { .. })
        && !object.editor_hidden
        && object.phone.is_some_and(|phone| phone.hide)
}

fn suggest_phone_hidden_video(
    course: &Course,
    slide: &Slide,
    object_id: Option<&str>,
    objects: &[String],
) -> Option<AuditFix> {
    let mut targets = Vec::new();
    for id in target_object_ids(object_id, objects) {
        if let Some((obj, _)) = slide.object(&id)
            && is_hidden_phone_video(obj)
        {
            push_unique_target(&mut targets, &slide.id, &obj.id);
            continue;
        }
        for (master, hidden) in course.master_layers(slide) {
            if !hidden
                && let Some((obj, _)) = master.object(&id)
                && is_hidden_phone_video(obj)
            {
                push_unique_target(&mut targets, &master.id, &obj.id);
                break;
            }
        }
    }
    (!targets.is_empty()).then_some(AuditFix::OneAtATime(AuditRepair::ShowOnPhones { targets }))
}

fn suggest_phone_hidden_way_on(
    slide: &Slide,
    object_id: Option<&str>,
    objects: &[String],
) -> Option<AuditFix> {
    let mut targets = Vec::new();
    for id in target_object_ids(object_id, objects) {
        if let Some((obj, _)) = slide.object(&id) {
            if obj.phone.is_some_and(|phone| phone.hide) {
                push_unique_target(&mut targets, &slide.id, &obj.id);
            }
        } else if slide.group(&id).is_some() {
            for member in slide.group_members(&id) {
                if member.phone.is_some_and(|phone| phone.hide) {
                    push_unique_target(&mut targets, &slide.id, &member.id);
                }
            }
        }
    }
    (!targets.is_empty()).then_some(AuditFix::OneAtATime(AuditRepair::ShowOnPhones { targets }))
}

fn suggest_alt_text(slide: &Slide, object_id: Option<&str>) -> Option<AuditFix> {
    match object_id {
        Some(obj_id) => {
            let (object, _) = slide.object(obj_id)?;
            if object.is_placeholder() || object.decorative {
                return None;
            }
            matches!(object.kind, ObjectKind::Image { .. }).then(|| {
                AuditFix::GoTo(AuditTarget::AltText {
                    slide: slide.id.clone(),
                    object: Some(object.id.clone()),
                })
            })
        }
        None => slide
            .question
            .as_ref()
            .is_some_and(|q| {
                q.choices.iter().any(|c| {
                    c.object.is_none()
                        && c.picture.as_ref().is_some_and(|p| p.alt.trim().is_empty())
                })
            })
            .then(|| {
                AuditFix::GoTo(AuditTarget::AltText {
                    slide: slide.id.clone(),
                    object: None,
                })
            }),
    }
}

fn safe_repair_key(repair: &AuditRepair) -> Option<(u8, String, Option<String>)> {
    match repair {
        AuditRepair::FocusOrder { slide } => Some((0, slide.clone(), None)),
        AuditRepair::PhoneOrder { slide, .. } => Some((1, slide.clone(), None)),
        AuditRepair::SlideTitle { slide, .. } => Some((2, slide.clone(), None)),
        AuditRepair::ClearDecorative { slide, object } => {
            Some((3, slide.clone(), Some(object.clone())))
        }
        _ => None,
    }
}

/// Count unique safe repairs in a list of per-finding suggestions, matching
/// [`safe_audit_fixes`] deduplication without re-running [`Course::audit`].
#[must_use]
pub fn count_safe_audit_fixes(fixes: &[Option<AuditFix>]) -> usize {
    let mut seen: BTreeSet<(u8, String, Option<String>)> = BTreeSet::new();
    for fix in fixes.iter().flatten() {
        if let AuditFix::Safe(repair) = fix
            && let Some(key) = safe_repair_key(repair)
        {
            seen.insert(key);
        }
    }
    seen.len()
}

/// Every unique safe repair available on `course`, in audit order.
/// Multiple `focus-order` findings on the same slide collapse into one repair.
#[must_use]
pub fn safe_audit_fixes(course: &Course) -> Vec<(AuditFixRequest, AuditRepair)> {
    let report = course.audit();
    let mut out = Vec::new();
    let mut seen: BTreeSet<(u8, String, Option<String>)> = BTreeSet::new();
    for finding in &report.findings {
        let Some(AuditFix::Safe(repair)) = suggest_audit_fix(course, finding) else {
            continue;
        };
        if let Some(key) = safe_repair_key(&repair)
            && seen.insert(key)
        {
            out.push((
                AuditFixRequest {
                    check: finding.check.to_owned(),
                    slide: finding.slide.clone(),
                    object: finding.object.clone(),
                },
                repair,
            ));
        }
    }
    out
}

/// Apply all safe fixes (`fixes == None`) or exactly the requested fixes
/// (`fixes == Some(_)`), both safe and one-at-a-time, directly to `course`.
pub fn fix_accessibility(
    course: &mut Course,
    fixes: Option<&[AuditFixRequest]>,
) -> AuditFixOutcome {
    let mut outcome = AuditFixOutcome::default();
    let Some(requests) = fixes else {
        const MAX_SAFE_PASSES: usize = 8;
        for _ in 0..MAX_SAFE_PASSES {
            let safe = safe_audit_fixes(course);
            if safe.is_empty() {
                break;
            }
            let mut pass_fixed = 0usize;
            for (_, repair) in safe {
                if apply_repair(course, &repair) {
                    pass_fixed = pass_fixed.saturating_add(1);
                }
            }
            outcome.fixed = outcome.fixed.saturating_add(pass_fixed);
            if pass_fixed == 0 {
                break;
            }
        }
        return outcome;
    };

    for req in requests {
        let skip = |reason: &str| AuditSkip {
            check: req.check.clone(),
            slide: req.slide.clone(),
            object: req.object.clone(),
            reason: reason.to_owned(),
        };
        let Some(slide_id) = req.slide.as_deref() else {
            outcome
                .skipped
                .push(skip("This finding has no automatic fix."));
            continue;
        };
        let Some(slide) = course.slide(slide_id) else {
            outcome.skipped.push(skip("The slide was not found."));
            continue;
        };
        let finding_objects = match req.check.as_str() {
            "phone-hidden-video" | "phone-hidden-way-on" if req.object.is_none() => {
                objects_from_audit(course, &req.check, slide_id)
            }
            _ => Vec::new(),
        };
        let Some(fix) = suggest_audit_fix_for(
            course,
            &req.check,
            Some(slide_id),
            req.object.as_deref(),
            &finding_objects,
        ) else {
            outcome
                .skipped
                .push(skip(skip_reason_for(course, slide, req)));
            continue;
        };
        match fix {
            AuditFix::Safe(repair) | AuditFix::OneAtATime(repair) => {
                if apply_repair(course, &repair) {
                    outcome.fixed = outcome.fixed.saturating_add(1);
                } else {
                    outcome.skipped.push(skip("Nothing needed to change."));
                }
            }
            AuditFix::GoTo(_) => {
                outcome
                    .skipped
                    .push(skip("This finding needs a person to fix it."));
            }
        }
    }
    outcome
}

fn objects_from_audit(course: &Course, check: &str, slide_id: &str) -> Vec<String> {
    course
        .audit()
        .findings
        .into_iter()
        .filter(|f| f.check == check && f.slide.as_deref() == Some(slide_id))
        .flat_map(|f| f.objects)
        .collect()
}

fn skip_reason_for(course: &Course, slide: &Slide, req: &AuditFixRequest) -> &'static str {
    match req.check.as_str() {
        "target-size" => {
            if let Some(id) = req.object.as_deref() {
                match slide.object(id) {
                    None => "The object was not found.",
                    Some((obj, _)) if obj.locked => "The object is locked.",
                    Some((obj, _)) if obj.decorative => "The object is decorative.",
                    Some((obj, _)) if !is_interactive(slide, obj) => {
                        "The object is not interactive."
                    }
                    Some(_) => "The object is already large enough.",
                }
            } else {
                "No object was named."
            }
        }
        "text-size" => {
            if let Some(id) = req.object.as_deref() {
                match slide.object(id) {
                    None => "The object was not found.",
                    Some((obj, _)) if obj.decorative => "The object is decorative.",
                    Some(_) => "The text is already at least 16 px.",
                }
            } else {
                "No object was named."
            }
        }
        "autoplay-control" => {
            if let Some(id) = req.object.as_deref() {
                match slide.object(id) {
                    None => "The object was not found.",
                    Some((obj, _)) if !is_autoplay_media(obj) => "Autoplay is already off.",
                    Some((obj, _)) if starts_hidden(slide, obj) => "The object starts hidden.",
                    Some((obj, _)) if has_pause_or_stop(slide, &obj.id) => {
                        "A trigger already pauses or stops this clip."
                    }
                    Some(_) => "Nothing needed to change.",
                }
            } else {
                "No object was named."
            }
        }
        "focus-order" => "No repeated tab stops were found on this slide.",
        "phone-order" => {
            if req.object.is_some() {
                "The object does not have an invalid phone place."
            } else {
                "No invalid phone places were found on this slide."
            }
        }
        "slide-title" => {
            if !slide.title.trim().is_empty() {
                "The slide already has a title."
            } else if first_slide_text(course, slide).is_none() {
                "The slide has no text to use as its title."
            } else {
                "Nothing needed to change."
            }
        }
        "decorative-interactive" => {
            if let Some(id) = req.object.as_deref() {
                match slide.object(id) {
                    None => "The object was not found.",
                    Some((obj, _)) if !obj.decorative => "The object is not decorative.",
                    Some((obj, _)) if !needs_keyboard_access(slide, obj) => {
                        "The object is not interactive."
                    }
                    Some(_) => "The object needs a label or description first.",
                }
            } else {
                "No object was named."
            }
        }
        "phone-hidden-video" => "No matching hidden videos were found.",
        "phone-hidden-way-on" => "No matching hidden objects were found.",
        "alt-text"
        | "video-captions"
        | "audio-captions"
        | "control-name"
        | "contrast"
        | "hotspot-alternative" => "This finding needs a person to fix it.",
        _ => "This finding has no automatic fix.",
    }
}

fn starts_hidden(slide: &Slide, object: &Object) -> bool {
    object.start_state() == "hidden" || in_groups(object, &hidden_groups(slide))
}

fn target_object_ids(object_id: Option<&str>, objects: &[String]) -> Vec<String> {
    if !objects.is_empty() {
        objects.to_vec()
    } else if let Some(id) = object_id {
        vec![id.to_owned()]
    } else {
        Vec::new()
    }
}

fn find_object_mut<'a>(slide: &'a mut Slide, id: &str) -> Option<&'a mut Object> {
    slide
        .objects
        .iter_mut()
        .chain(slide.layers.iter_mut().flat_map(|l| l.objects.iter_mut()))
        .find(|o| o.id == id)
}

fn apply_repair(course: &mut Course, repair: &AuditRepair) -> bool {
    let slide_w = course.slide_size.w as f32;
    let slide_h = course.slide_size.h as f32;
    match repair {
        AuditRepair::FocusOrder { slide: slide_id } => {
            course.slide_mut(slide_id).is_some_and(repair_focus_order)
        }
        AuditRepair::PhoneOrder {
            slide: slide_id,
            objects,
        } => {
            let Some(slide) = course.slide_mut(slide_id) else {
                return false;
            };
            let mut changed = false;
            for id in objects {
                if let Some(object) = find_object_mut(slide, id)
                    && let Some(mut phone) = object.phone
                    && phone
                        .order
                        .is_some_and(|order| order == 0 || order > crate::MAX_PHONE_ORDER)
                {
                    phone.order = None;
                    object.phone = (!phone.is_empty()).then_some(phone);
                    changed = true;
                }
            }
            changed
        }
        AuditRepair::ClearDecorative {
            slide: slide_id,
            object: obj_id,
        } => {
            let Some(slide) = course.slide_mut(slide_id) else {
                return false;
            };
            let Some(object) = find_object_mut(slide, obj_id) else {
                return false;
            };
            if !object.decorative || (!has_label(object) && !has_description(object)) {
                return false;
            }
            object.decorative = false;
            true
        }
        AuditRepair::SlideTitle {
            slide: slide_id,
            title,
        } => {
            let Some(slide) = course.slide_mut(slide_id) else {
                return false;
            };
            if !slide.title.trim().is_empty() || title.trim().is_empty() {
                return false;
            }
            slide.title = title.clone();
            true
        }
        AuditRepair::TextSize {
            slide: slide_id,
            object: obj_id,
        } => course
            .slide_mut(slide_id)
            .and_then(|slide| find_object_mut(slide, obj_id))
            .is_some_and(raise_small_text),
        AuditRepair::TargetSize {
            slide: slide_id,
            object: obj_id,
        } => {
            let Some(slide) = course.slide_mut(slide_id) else {
                return false;
            };
            let Some(object) = find_object_mut(slide, obj_id) else {
                return false;
            };
            grow_target_size(object, slide_w, slide_h)
        }
        AuditRepair::TurnOffAutoplay {
            slide: slide_id,
            object: obj_id,
        } => {
            let Some(slide) = course.slide_mut(slide_id) else {
                return false;
            };
            let Some(object) = find_object_mut(slide, obj_id) else {
                return false;
            };
            match &mut object.kind {
                ObjectKind::Audio { autoplay, .. } | ObjectKind::Video { autoplay, .. }
                    if *autoplay =>
                {
                    *autoplay = false;
                    true
                }
                _ => false,
            }
        }
        AuditRepair::ShowOnPhones { targets } => {
            let mut changed = false;
            for (owner_slide_id, obj_id) in targets {
                if let Some(slide) = course.slide_mut(owner_slide_id)
                    && let Some(object) = find_object_mut(slide, obj_id)
                    && let Some(mut phone) = object.phone
                    && phone.hide
                {
                    phone.hide = false;
                    object.phone = (!phone.is_empty()).then_some(phone);
                    changed = true;
                }
            }
            changed
        }
    }
}

// ------------------------------------------------------------------ focus order

fn has_duplicate_focus_order(slide: &Slide) -> bool {
    let mut seen = BTreeSet::new();
    for object in slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
    {
        if object.decorative {
            continue;
        }
        if let Some(order) = object.focus_order
            && !seen.insert(order)
        {
            return true;
        }
    }
    for group in slide
        .groups
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.groups.iter()))
    {
        if let Some(order) = group.focus_order
            && !seen.insert(order)
        {
            return true;
        }
    }
    false
}

#[derive(Clone, Copy)]
enum FocusEntryKind {
    Object { layer: Option<usize>, index: usize },
    Group { layer: Option<usize>, index: usize },
}

struct FocusEntry {
    kind: FocusEntryKind,
    order: u32,
    /// `0` for items visited by `keyboard_objects()` (matching
    /// `focus_order_candidates` and the first loop of
    /// `build_list_with_visibility`), `1` for link-only / non-candidate items
    /// (which follow after all keyboard objects on ties).
    tier: u8,
    /// `0` for base slide, `li + 1` for `slide.layers[li]`.
    layer_rank: usize,
    /// First appearance index inside the layer's `objects` vector.
    /// For an interactive group this is its earliest member's index, matching
    /// `keyboard_objects()` and `focus_order_candidates()`.
    obj_pos: usize,
    /// Tie-breaker for groups with no members on their layer.
    group_pos: usize,
}

fn pointer_trigger_objects(slide: &Slide) -> BTreeSet<&str> {
    let mut out = BTreeSet::new();
    for trigger in slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| layer.triggers.iter()))
    {
        if trigger.disabled {
            continue;
        }
        match &trigger.when {
            Event::Click { object }
            | Event::DoubleClick { object }
            | Event::RightClick { object }
            | Event::HoverStart { object, .. }
            | Event::HoverEnd { object } => {
                out.insert(object.as_str());
            }
            _ => {}
        }
    }
    out
}

fn is_choice_or_control(slide: &Slide, id: &str) -> bool {
    let Some(q) = slide.question.as_ref() else {
        return false;
    };
    if q.choices.iter().any(|c| c.object.as_deref() == Some(id)) {
        return true;
    }
    match q.kind {
        QuestionKind::Hotspot => q.hotspot_image.as_deref() == Some(id),
        QuestionKind::DragDrop => q.drag_items.iter().any(|d| d.item == id),
        _ => false,
    }
}

fn is_keyboard_candidate(slide: &Slide, object: &Object, pointer: &BTreeSet<&str>) -> bool {
    if object.decorative
        || slide.interactive_group_of_object(&object.id).is_some()
        || is_choice_or_control(slide, &object.id)
    {
        return false;
    }
    let changes_state = object
        .states
        .iter()
        .any(|s| s.name == "selected" || s.name == "visited");
    object.kind.input_kind().is_some()
        || matches!(
            object.kind,
            ObjectKind::Image { zoomable: true, .. }
                | ObjectKind::Video { .. }
                | ObjectKind::Hotspot { .. }
                | ObjectKind::Button { .. }
                | ObjectKind::Marker { .. }
                | ObjectKind::ScrollPanel { .. }
        )
        || object.drag.is_some()
        || object.scrolls_text()
        || pointer.contains(object.id.as_str())
        || changes_state
}

fn repair_focus_order(slide: &mut Slide) -> bool {
    if !has_duplicate_focus_order(slide) {
        return false;
    }
    let pointer = pointer_trigger_objects(slide);
    // Earliest member position for each group id, scoped per layer rank.
    let mut group_first_pos: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (index, object) in slide.objects.iter().enumerate() {
        if let Some((group, _)) = slide.interactive_group_of_object(&object.id) {
            group_first_pos
                .entry(group.id.clone())
                .or_insert((0, index));
        }
    }
    for (li, layer) in slide.layers.iter().enumerate() {
        for (index, object) in layer.objects.iter().enumerate() {
            if let Some((group, _)) = slide.interactive_group_of_object(&object.id) {
                group_first_pos
                    .entry(group.id.clone())
                    .or_insert((li + 1, index));
            }
        }
    }

    let mut entries: Vec<FocusEntry> = Vec::new();
    for (index, object) in slide.objects.iter().enumerate() {
        if object.decorative {
            continue;
        }
        if let Some(order) = object.focus_order {
            let tier = u8::from(!is_keyboard_candidate(slide, object, &pointer));
            entries.push(FocusEntry {
                kind: FocusEntryKind::Object { layer: None, index },
                order,
                tier,
                layer_rank: 0,
                obj_pos: index,
                group_pos: 0,
            });
        }
    }
    for (li, layer) in slide.layers.iter().enumerate() {
        for (index, object) in layer.objects.iter().enumerate() {
            if object.decorative {
                continue;
            }
            if let Some(order) = object.focus_order {
                let tier = u8::from(!is_keyboard_candidate(slide, object, &pointer));
                entries.push(FocusEntry {
                    kind: FocusEntryKind::Object {
                        layer: Some(li),
                        index,
                    },
                    order,
                    tier,
                    layer_rank: li + 1,
                    obj_pos: index,
                    group_pos: 0,
                });
            }
        }
    }
    for (gi, group) in slide.groups.iter().enumerate() {
        if let Some(order) = group.focus_order {
            let (layer_rank, obj_pos) = group_first_pos
                .get(&group.id)
                .copied()
                .unwrap_or((0, usize::MAX));
            let tier = u8::from(!(group.interactive && obj_pos != usize::MAX));
            entries.push(FocusEntry {
                kind: FocusEntryKind::Group {
                    layer: None,
                    index: gi,
                },
                order,
                tier,
                layer_rank,
                obj_pos,
                group_pos: gi,
            });
        }
    }
    for (li, layer) in slide.layers.iter().enumerate() {
        for (gi, group) in layer.groups.iter().enumerate() {
            if let Some(order) = group.focus_order {
                let (layer_rank, obj_pos) = group_first_pos
                    .get(&group.id)
                    .copied()
                    .unwrap_or((li + 1, usize::MAX));
                let tier = u8::from(!(group.interactive && obj_pos != usize::MAX));
                entries.push(FocusEntry {
                    kind: FocusEntryKind::Group {
                        layer: Some(li),
                        index: gi,
                    },
                    order,
                    tier,
                    layer_rank,
                    obj_pos,
                    group_pos: gi,
                });
            }
        }
    }

    entries.sort_by_key(|entry| {
        (
            entry.order,
            entry.tier,
            entry.layer_rank,
            entry.obj_pos,
            entry.group_pos,
        )
    });

    for (rank, entry) in entries.into_iter().enumerate() {
        let Ok(next_order) = u32::try_from(rank.saturating_add(1)) else {
            break;
        };
        match entry.kind {
            FocusEntryKind::Object { layer: None, index } => {
                if let Some(object) = slide.objects.get_mut(index) {
                    object.focus_order = Some(next_order);
                }
            }
            FocusEntryKind::Object {
                layer: Some(li),
                index,
            } => {
                if let Some(object) = slide
                    .layers
                    .get_mut(li)
                    .and_then(|l| l.objects.get_mut(index))
                {
                    object.focus_order = Some(next_order);
                }
            }
            FocusEntryKind::Group { layer: None, index } => {
                if let Some(group) = slide.groups.get_mut(index) {
                    group.focus_order = Some(next_order);
                }
            }
            FocusEntryKind::Group {
                layer: Some(li),
                index,
            } => {
                if let Some(group) = slide
                    .layers
                    .get_mut(li)
                    .and_then(|l| l.groups.get_mut(index))
                {
                    group.focus_order = Some(next_order);
                }
            }
        }
    }
    true
}

// ------------------------------------------------------------------ slide title

fn object_title_candidate(object: &Object) -> Option<String> {
    let raw = match &object.kind {
        ObjectKind::Text { .. } => object_text_plain(&object.kind),
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => {
            if shape_text.runs.is_empty() {
                Some(shape_text.text.clone())
            } else {
                Some(shape_text.runs.iter().map(|r| r.text.as_str()).collect())
            }
        }
        _ => None,
    }?;
    normalize_slide_title_from_text(&raw)
}

fn first_slide_text(course: &Course, slide: &Slide) -> Option<String> {
    let hidden = hidden_groups(slide);
    if let Some(obj) = course.slide_title_object(slide)
        && !obj.editor_hidden
        && !obj.decorative
        && obj.start_state() != "hidden"
        && !in_groups(obj, &hidden)
        && let Some(title) = object_title_candidate(obj)
    {
        return Some(title);
    }
    if let Some(question) = slide.question.as_ref()
        && let Some(prompt) = normalize_slide_title_from_text(&question.prompt)
    {
        return Some(prompt);
    }
    for object in &slide.objects {
        if object.is_placeholder()
            || object.editor_hidden
            || object.decorative
            || object.start_state() == "hidden"
            || in_groups(object, &hidden)
        {
            continue;
        }
        if let Some(title) = object_title_candidate(object) {
            return Some(title);
        }
    }
    None
}

// ------------------------------------------------------------------ text size

fn has_small_text(object: &Object) -> bool {
    let (text, style, runs) = match &object.kind {
        ObjectKind::Text {
            text, style, runs, ..
        } => (text.as_str(), style, runs.as_slice()),
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => (
            shape_text.text.as_str(),
            &shape_text.style,
            shape_text.runs.as_slice(),
        ),
        _ => return false,
    };
    let base = if style.size.is_finite() && style.size > 0.0 {
        style.size
    } else {
        20.0
    };
    if runs.is_empty() {
        return !text.trim().is_empty() && base < MIN_TEXT_PX;
    }
    runs.iter().any(|run| {
        if run.text.trim().is_empty() {
            return false;
        }
        let size = run.size.unwrap_or(base);
        size.is_finite() && size > 0.0 && size < MIN_TEXT_PX
    })
}

fn raise_small_text(object: &mut Object) -> bool {
    let (text, style, runs) = match &mut object.kind {
        ObjectKind::Text {
            text, style, runs, ..
        } => (text.as_str(), style, runs.as_mut_slice()),
        ObjectKind::Shape {
            text: Some(shape_text),
            ..
        } => (
            shape_text.text.as_str(),
            &mut shape_text.style,
            shape_text.runs.as_mut_slice(),
        ),
        _ => return false,
    };
    let base = if style.size.is_finite() && style.size > 0.0 {
        style.size
    } else {
        20.0
    };
    if runs.is_empty() {
        if !text.trim().is_empty() && base < MIN_TEXT_PX {
            style.size = MIN_TEXT_PX;
            return true;
        }
        return false;
    }
    let mut changed = false;
    let inherits_small = base < MIN_TEXT_PX
        && runs
            .iter()
            .any(|run| !run.text.trim().is_empty() && run.size.is_none());
    if inherits_small {
        style.size = MIN_TEXT_PX;
        changed = true;
    }
    for run in runs {
        if let Some(size) = run.size
            && size.is_finite()
            && size > 0.0
            && size < MIN_TEXT_PX
        {
            run.size = Some(MIN_TEXT_PX);
            changed = true;
        }
    }
    changed
}

// ------------------------------------------------------------------ target size

fn needs_target_resize(course: &Course, frame: Frame) -> bool {
    let slide_w = course.slide_size.w as f32;
    let slide_h = course.slide_size.h as f32;
    (frame.w < MIN_TARGET_PX && slide_w.is_finite() && frame.w < slide_w)
        || (frame.h < MIN_TARGET_PX && slide_h.is_finite() && frame.h < slide_h)
}

fn grow_target_size(object: &mut Object, slide_w: f32, slide_h: f32) -> bool {
    if object.locked {
        return false;
    }
    if Frame::from_rect(&object.frame).is_none() {
        return false;
    }
    let mut changed = false;
    if object.frame.w < MIN_TARGET_PX && slide_w.is_finite() && slide_w > 0.0 {
        let new_w = MIN_TARGET_PX.min(slide_w).max(object.frame.w);
        let cx = object.frame.x + object.frame.w * 0.5;
        let max_x = (slide_w - new_w).max(0.0);
        let new_x = (cx - new_w * 0.5).clamp(0.0, max_x);
        if (new_w - object.frame.w).abs() > f32::EPSILON
            || (new_x - object.frame.x).abs() > f32::EPSILON
        {
            object.frame.x = new_x;
            object.frame.w = new_w;
            changed = true;
        }
    }
    if object.frame.h < MIN_TARGET_PX && slide_h.is_finite() && slide_h > 0.0 {
        let new_h = MIN_TARGET_PX.min(slide_h).max(object.frame.h);
        let cy = object.frame.y + object.frame.h * 0.5;
        let max_y = (slide_h - new_h).max(0.0);
        let new_y = (cy - new_h * 0.5).clamp(0.0, max_y);
        if (new_h - object.frame.h).abs() > f32::EPSILON
            || (new_y - object.frame.y).abs() > f32::EPSILON
        {
            object.frame.y = new_y;
            object.frame.h = new_h;
            changed = true;
        }
    }
    changed
}

// ------------------------------------------------------------------ media

fn is_autoplay_media(object: &Object) -> bool {
    matches!(
        object.kind,
        ObjectKind::Audio { autoplay: true, .. } | ObjectKind::Video { autoplay: true, .. }
    )
}
