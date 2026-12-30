//! CourseCraft player runtime (L2).
//!
//! A pure state machine: the renderer feeds it [`Input`]s (clicks, clock
//! ticks, media ends, key presses) and draws whatever [`Effect`]s come back.
//! The same code runs inside the editor preview and inside published packages,
//! so preview and LMS behaviour cannot drift apart.
//!
//! Semantics are specified in `docs/spec/triggers.md`. Problems at run time
//! (a type mismatch the validator missed, a runaway trigger loop) become
//! [`Effect::Warning`]s; the runtime never panics and the learner can keep going.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

pub mod animation;
mod builtins;
mod draw;
pub mod effects;
mod learner_look;
mod number_format;
mod run;
pub mod spotlight;
mod start_values;
pub mod state_tween;
pub mod suspend;
pub mod timeline_paths;
pub mod trace;

pub use animation::{
    AnimationPhase, ClipFrac, ConvexPoly, MAX_MASK_POLYS, MAX_POLY_POINTS, Mask, ObjectSample,
    PathPose, SlideLook, Tint, TransitionSample, ease, resting_pose, sample_animation,
    sample_motion_path, sample_motion_pose, sample_return_pose, sample_transition,
    timeline_path_from, timeline_path_pose,
};
pub use builtins::TimeSpent;
pub use run::watches_media_time;
pub use run::{MenuRow, MenuTarget, ReportedQuestion, ResultsReport, parse_numeric_entry};
pub use spotlight::{
    AT_REST as SPOTLIGHT_AT_REST, HoleOutline, SpotlightEffectSample, SpotlightHoleSample,
    SpotlightPhase, SpotlightSample, TargetedHole, hole_scale_to_cover, sample_spotlight_effect,
    spotlight_preview_sample, spotlight_rest_holes, spotlight_rest_sample, spotlight_timed_sample,
};
pub use suspend::{
    SUSPEND_PREFIX, SUSPEND_PREFIX_V1, SUSPEND_PREFIX_V3, SUSPEND_PREFIX_V4, SuspendError,
    SuspendImport, decode_suspend, decode_suspend_report, encode_suspend, encode_suspend_within,
};
pub use timeline_paths::timeline_triggered_paths;
pub use trace::{
    BlockReason, MAX_TRACE_ENTRIES_PER_INPUT, SkipReason, Trace, TraceEntry, TraceOutcome,
    TriggerStatus, TriggerTrace,
};

/// Entrance and exit animation of `obj` at `clock_ms` on a timeline of
/// `duration_ms` (the slide's or the object's layer's).
///
/// `None` when the object is not on screen: before `start_ms`, at or after
/// a stored `end_ms`, or after its exit animation has finished. Motion
/// paths, drags and states are not included; the player adds those. The
/// editor's timeline Play uses this alone, so it previews the same
/// entrances and exits the learner sees.
#[must_use]
pub fn sample_timed_animation(
    obj: &coursecraft_course::Object,
    clock_ms: u32,
    duration_ms: u32,
    slide_size: coursecraft_course::Size,
) -> Option<ObjectSample> {
    sample_timed_animation_reduced(obj, clock_ms, duration_ms, slide_size, false)
}

/// [`sample_timed_animation`] for a learner who may prefer reduced motion. With `reduced` on,
/// an entrance or exit other than Fade (and Appear, which does not move) plays as a Fade of the
/// same duration and timing; an emphasis plays one pass only, and only if it changes colour or
/// opacity alone (spin, shake, blink, jump and the other moving effects stay at rest). Motion
/// paths are not touched (they carry meaning).
#[must_use]
pub fn sample_timed_animation_reduced(
    obj: &coursecraft_course::Object,
    clock_ms: u32,
    duration_ms: u32,
    slide_size: coursecraft_course::Size,
    reduced: bool,
) -> Option<ObjectSample> {
    sample_timed_part(
        obj,
        obj.frame,
        clock_ms,
        duration_ms,
        slide_size,
        (0, 1),
        reduced,
    )
}

/// Whether `obj`'s entrance or exit plays its text in parts (by paragraph or letter).
#[must_use]
pub fn plays_in_parts(obj: &coursecraft_course::Object) -> Option<coursecraft_course::Sequence> {
    [&obj.entrance, &obj.exit]
        .into_iter()
        .flatten()
        .map(|a| a.sequence)
        .find(|s| !s.is_as_one())
}

/// Linear fade-in / fade-out gain multiplier in `0.0..=1.0` at file position `pos_ms`
/// for a kept clip `[trim_start_ms, clip_end_ms)`.
///
/// When `clip_end_ms` is `Some(end)` and `fade_in_ms + fade_out_ms` exceeds the kept clip
/// length, both fade durations are scaled proportionally so they fit without clipping.
/// When `clip_end_ms` is `None` (duration not yet known), only fade-in is applied.
#[must_use]
pub fn media_fade_gain(
    pos_ms: u64,
    trim_start_ms: u64,
    clip_end_ms: Option<u64>,
    fade_in_ms: u64,
    fade_out_ms: u64,
) -> f32 {
    if fade_in_ms == 0 && fade_out_ms == 0 {
        return 1.0;
    }
    let t = pos_ms.saturating_sub(trim_start_ms);
    let Some(end) = clip_end_ms else {
        if fade_in_ms > 0 && t < fade_in_ms {
            return (t as f64 / fade_in_ms as f64).clamp(0.0, 1.0) as f32;
        }
        return 1.0;
    };
    let kept = end.saturating_sub(trim_start_ms);
    if kept == 0 {
        return 0.0;
    }
    let fi = fade_in_ms.min(kept);
    let fo = fade_out_ms.min(kept);
    let (fi_f, fo_f) = if u128::from(fi) + u128::from(fo) > u128::from(kept) {
        let scale = kept as f64 / (fi as f64 + fo as f64);
        (fi as f64 * scale, fo as f64 * scale)
    } else {
        (fi as f64, fo as f64)
    };
    let in_gain = if fi_f > 0.0 && (t as f64) < fi_f {
        (t as f64 / fi_f).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let rem = (kept as f64 - t as f64).max(0.0);
    let out_gain = if fo_f > 0.0 && rem < fo_f {
        (rem / fo_f).clamp(0.0, 1.0)
    } else {
        1.0
    };
    (in_gain.min(out_gain) as f32).clamp(0.0, 1.0)
}

/// [`media_fade_gain`] in clip time: `clip_ms` is measured from the start
/// of the kept clip (trim start is 0, removed parts take no time) and
/// `clip_length_ms` is the kept length. Fades ramp over the kept clip, so
/// a cut shortens the fade-out window exactly as it shortens the clip.
#[must_use]
pub fn media_fade_gain_clip_ms(
    clip_ms: u64,
    clip_length_ms: Option<u64>,
    fade_in_ms: u64,
    fade_out_ms: u64,
) -> f32 {
    media_fade_gain(clip_ms, 0, clip_length_ms, fade_in_ms, fade_out_ms)
}

/// Fade gain at a file-time position of a clip described by `map`.
/// The position is converted with the map (a position inside a removed
/// part snaps forward to the next kept position) and the gain ramps over
/// the kept length, never the whole file.
#[must_use]
pub fn media_fade_gain_with_map(
    map: &coursecraft_course::ClipMap,
    file_ms: u64,
    fade_in_ms: u64,
    fade_out_ms: u64,
) -> f32 {
    let clip_ms = map.file_to_clip_snapped_ms(file_ms).unwrap_or(0);
    media_fade_gain_clip_ms(clip_ms, map.clip_length_ms(), fade_in_ms, fade_out_ms)
}

/// Fade gain at a file-time position of an audio or video object, using
/// its trim and cuts over a file of `file_length_ms` (`None` when the
/// file length is unknown). Non-media objects have no fade.
#[must_use]
pub fn media_fade_gain_for_object(
    obj: &coursecraft_course::Object,
    file_ms: u64,
    file_length_ms: Option<u64>,
) -> f32 {
    use coursecraft_course::ObjectKind;
    let (fade_in_ms, fade_out_ms) = match &obj.kind {
        ObjectKind::Audio {
            fade_in_ms,
            fade_out_ms,
            ..
        }
        | ObjectKind::Video {
            fade_in_ms,
            fade_out_ms,
            ..
        } => (*fade_in_ms, *fade_out_ms),
        _ => return 1.0,
    };
    match obj.clip_map(file_length_ms) {
        Some(map) => media_fade_gain_with_map(&map, file_ms, fade_in_ms, fade_out_ms),
        None => 1.0,
    }
}

/// [`sample_timed_animation`] for each of `parts` parts of the object's text (paragraphs or
/// letters, counted by the renderer): an entrance or exit with a `sequence` gives each part its
/// own window inside the animation's duration. Emphasis applies to every part alike. `None`
/// when the object is not on screen.
#[must_use]
pub fn sample_timed_parts(
    obj: &coursecraft_course::Object,
    clock_ms: u32,
    duration_ms: u32,
    slide_size: coursecraft_course::Size,
    parts: usize,
) -> Option<Vec<ObjectSample>> {
    sample_timed_parts_reduced(obj, clock_ms, duration_ms, slide_size, parts, false)
}

/// [`sample_timed_parts`] with the reduced-motion switch of [`sample_timed_animation_reduced`].
#[must_use]
pub fn sample_timed_parts_reduced(
    obj: &coursecraft_course::Object,
    clock_ms: u32,
    duration_ms: u32,
    slide_size: coursecraft_course::Size,
    parts: usize,
    reduced: bool,
) -> Option<Vec<ObjectSample>> {
    let n = parts.clamp(1, MAX_SEQUENCE_PARTS);
    (0..n)
        .map(|k| {
            sample_timed_part(
                obj,
                obj.frame,
                clock_ms,
                duration_ms,
                slide_size,
                (k, n),
                reduced,
            )
        })
        .collect()
}

/// Most parts a sequenced animation plays; longer text plays in this many groups.
pub const MAX_SEQUENCE_PARTS: usize = coursecraft_course::MAX_BULLET_PARAGRAPHS;

fn paragraph_start_ms(
    anim: &coursecraft_course::Animation,
    starts: &[u32],
    index: usize,
    start_ms: u32,
    end_ms: u32,
) -> u32 {
    start_ms
        .saturating_add(coursecraft_course::resolve_paragraph_start_ms(
            starts,
            index,
            anim.duration_ms,
        ))
        .min(end_ms)
}

/// Sample one custom paragraph entrance on its owning timeline.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn sample_paragraph_entrance(
    anim: &coursecraft_course::Animation,
    starts: &[u32],
    index: usize,
    timing: coursecraft_course::Timing,
    end_ms: u32,
    clock_ms: u32,
    frame: coursecraft_course::Rect,
    slide_size: coursecraft_course::Size,
    reduced: bool,
) -> ObjectSample {
    let start = paragraph_start_ms(anim, starts, index, timing.start_ms, end_ms);
    if clock_ms < start {
        return ObjectSample {
            opacity: 0.0,
            ..ObjectSample::IDENTITY
        };
    }
    let elapsed = clock_ms - start;
    if reduced || elapsed >= anim.duration_ms {
        return ObjectSample::IDENTITY;
    }
    sample_animation(
        anim,
        AnimationPhase::Entering,
        elapsed as f32 / anim.duration_ms as f32,
        frame,
        slide_size,
    )
}

fn entrance_finish_ms(
    obj: &coursecraft_course::Object,
    anim: &coursecraft_course::Animation,
    duration_ms: u32,
    count: usize,
) -> u32 {
    let start = obj.timing.start_ms;
    let Some(starts) = anim.custom_paragraph_starts() else {
        return start.saturating_add(anim.duration_ms);
    };
    let end = obj.timing.end_ms.unwrap_or(duration_ms).min(duration_ms);
    if start > end {
        return start.saturating_add(anim.duration_ms);
    }
    paragraph_start_ms(anim, starts, count.saturating_sub(1), start, end)
        .saturating_add(anim.duration_ms)
        .min(end)
}

/// Linear progress `raw` of a whole animation turned into the progress of part `k` of `n`.
/// By paragraph the parts play one after another; by letter each letter takes a quarter of the
/// time (or its share, if larger) and they overlap.
#[must_use]
pub fn part_progress(seq: coursecraft_course::Sequence, (k, n): (usize, usize), raw: f32) -> f32 {
    use coursecraft_course::Sequence;
    if n <= 1 || seq == Sequence::AsOne || !raw.is_finite() {
        return raw;
    }
    let nf = n as f32;
    let w = match seq {
        Sequence::ByLetter => (1.0 / nf).max(0.25),
        _ => 1.0 / nf,
    };
    let step = (1.0 - w) / (nf - 1.0);
    ((raw - k as f32 * step) / w).clamp(0.0, 1.0)
}

fn sample_timed_part(
    obj: &coursecraft_course::Object,
    frame: coursecraft_course::Rect,
    clock_ms: u32,
    duration_ms: u32,
    slide_size: coursecraft_course::Size,
    part: (usize, usize),
    reduced: bool,
) -> Option<ObjectSample> {
    sample_timed_anim_fields(
        obj.timing,
        frame,
        obj.entrance.as_ref(),
        obj.exit.as_ref(),
        &obj.emphasis,
        clock_ms,
        duration_ms,
        slide_size,
        part,
        reduced,
    )
}

/// Sample a group's entrance, exit, and emphasis animations at `clock_ms` on a
/// timeline of `duration_ms`, using `timing` (its members' union timing window)
/// and `frame` (its members' union bounding box).
#[must_use]
pub fn sample_group_animation(
    group: &coursecraft_course::Group,
    timing: coursecraft_course::Timing,
    frame: coursecraft_course::Rect,
    clock_ms: u32,
    duration_ms: u32,
    slide_size: coursecraft_course::Size,
) -> Option<ObjectSample> {
    sample_group_animation_reduced(
        group,
        timing,
        frame,
        clock_ms,
        duration_ms,
        slide_size,
        false,
    )
}

/// [`sample_group_animation`] with the reduced-motion switch of
/// [`sample_timed_animation_reduced`].
#[must_use]
pub fn sample_group_animation_reduced(
    group: &coursecraft_course::Group,
    timing: coursecraft_course::Timing,
    frame: coursecraft_course::Rect,
    clock_ms: u32,
    duration_ms: u32,
    slide_size: coursecraft_course::Size,
    reduced: bool,
) -> Option<ObjectSample> {
    sample_timed_anim_fields(
        timing,
        frame,
        group.entrance.as_ref(),
        group.exit.as_ref(),
        &group.emphasis,
        clock_ms,
        duration_ms,
        slide_size,
        (0, 1),
        reduced,
    )
}

#[allow(clippy::too_many_arguments)]
fn sample_timed_anim_fields(
    timing: coursecraft_course::Timing,
    frame: coursecraft_course::Rect,
    entrance: Option<&coursecraft_course::Animation>,
    exit: Option<&coursecraft_course::Animation>,
    emphasis: &[coursecraft_course::Emphasis],
    clock_ms: u32,
    duration_ms: u32,
    slide_size: coursecraft_course::Size,
    part: (usize, usize),
    reduced: bool,
) -> Option<ObjectSample> {
    if clock_ms < timing.start_ms {
        return None;
    }

    // A clock clamped at the timeline's duration means the timeline is over: an entrance or
    // exit that did not fit has completed at once (entrance: fully shown, exit: hidden).
    let timeline_over = clock_ms >= duration_ms;
    let end_ms = timing.end_ms.unwrap_or(duration_ms);
    if let Some(end) = timing.end_ms
        && clock_ms >= end
    {
        return None;
    }
    if exit.is_some() && (clock_ms >= end_ms || timeline_over) {
        return None;
    }

    let mut anim_sample = ObjectSample::IDENTITY;

    let exit_running = if let Some(exit_anim) = exit {
        // The exit never starts before the object/group does; a longer exit is squeezed into
        // its window.
        let start = end_ms
            .saturating_sub(exit_anim.duration_ms)
            .max(timing.start_ms);
        if clock_ms >= start && clock_ms < end_ms {
            let window = end_ms.saturating_sub(start);
            let progress = if window == 0 {
                1.0
            } else {
                (clock_ms.saturating_sub(start) as f32 / window as f32).clamp(0.0, 1.0)
            };
            anim_sample = sample_animation(
                &motion_safe(exit_anim, reduced),
                AnimationPhase::Exiting,
                part_progress(exit_anim.sequence, part, progress),
                frame,
                slide_size,
            );
            true
        } else {
            false
        }
    } else {
        false
    };

    if !exit_running
        && !timeline_over
        && let Some(ent_anim) = entrance
    {
        let dur = ent_anim.duration_ms;
        let start = timing.start_ms;
        let end = start.saturating_add(dur);
        if let Some(starts) = ent_anim.custom_paragraph_starts() {
            anim_sample = sample_paragraph_entrance(
                ent_anim, starts, part.0, timing, end_ms, clock_ms, frame, slide_size, reduced,
            );
        } else if clock_ms >= start && clock_ms < end {
            let progress = if dur == 0 {
                1.0
            } else {
                (clock_ms.saturating_sub(start) as f32 / dur as f32).clamp(0.0, 1.0)
            };
            anim_sample = sample_animation(
                &motion_safe(ent_anim, reduced),
                AnimationPhase::Entering,
                part_progress(ent_anim.sequence, part, progress),
                frame,
                slide_size,
            );
        }
    }
    // Emphasis plays over whatever the entrance or exit is doing, while the timeline is active.
    if !timeline_over {
        for e in emphasis {
            let dur = e.duration_ms.max(1);
            let end = if reduced {
                // One pass only, and only effects that change colour or opacity alone.
                if !effects::emphasis_is_motion_free(&e.effect.id) {
                    continue;
                }
                e.start_ms.saturating_add(dur)
            } else {
                e.end_ms()
            };
            if clock_ms < e.start_ms || clock_ms >= end {
                continue;
            }
            let into_pass = clock_ms.saturating_sub(e.start_ms) % dur;
            let raw = into_pass as f32 / dur as f32;
            let over = effects::sample_emphasis_eased(&e.effect, raw, ease(e.easing, raw), frame);
            anim_sample = anim_sample.then(&over);
        }
    }
    Some(anim_sample)
}

/// `anim` as it plays under the learner's motion preference: with `reduced` on, any effect other
/// than Fade and Appear (which does not move) becomes a linear Fade of the same duration.
fn motion_safe(
    anim: &coursecraft_course::Animation,
    reduced: bool,
) -> Cow<'_, coursecraft_course::Animation> {
    if !reduced || matches!(anim.effect.id.as_str(), "fade" | "appear") {
        return Cow::Borrowed(anim);
    }
    Cow::Owned(coursecraft_course::Animation {
        effect: coursecraft_course::AnimEffect::new("fade"),
        easing: coursecraft_course::Easing::Linear,
        ..anim.clone()
    })
}

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};

use coursecraft_course::{
    CompletionStatus, Course, Issue, Link, MotionPath, NextRequirement, ObjectKind, QuestionKind,
    SeekbarBehaviour, Severity, Slide, Value,
};
use serde::{Deserialize, Serialize};

/// Events processed per input before the runtime assumes a trigger loop and
/// stops (e.g. two `variable_changes` triggers that keep setting each other).
pub const MAX_EVENTS_PER_INPUT: usize = 1024;

/// Trigger actions run per input before the runtime assumes a runaway loop and
/// stops. Many triggers can answer one event, so this is a separate cap beside
/// [`MAX_EVENTS_PER_INPUT`].
pub const MAX_ACTIONS_PER_INPUT: usize = 4096;

/// Maximum time in milliseconds between two clicks on the same object to count
/// as a double-click.
pub const DOUBLE_CLICK_MS: u64 = 500;

/// Maximum distance in slide pixels between two clicks on the same object to
/// count as a double-click.
pub const DOUBLE_CLICK_MAX_DISTANCE_PX: f32 = 8.0;

/// Pure detector for double-clicks on slide objects.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DoubleClickTracker {
    last: Option<LastClick>,
}

#[derive(Debug, Clone, PartialEq)]
struct LastClick {
    object: String,
    x: f32,
    y: f32,
    time_ns: u128,
}

impl DoubleClickTracker {
    fn record_click_ns(&mut self, object: &str, x: f32, y: f32, time_ns: u128) -> bool {
        if !x.is_finite() || !y.is_finite() {
            self.last = None;
            return false;
        }
        let window_ns = u128::from(DOUBLE_CLICK_MS) * 1_000_000;
        if let Some(prev) = &self.last
            && prev.object == object
            && time_ns >= prev.time_ns
            && time_ns - prev.time_ns <= window_ns
            && (x - prev.x).hypot(y - prev.y) <= DOUBLE_CLICK_MAX_DISTANCE_PX
        {
            self.last = None;
            return true;
        }
        self.last = Some(LastClick {
            object: object.to_owned(),
            x,
            y,
            time_ns,
        });
        false
    }

    /// Record a primary click on `object` at slide coordinates `(x, y)` and
    /// `time_ms`. Returns `true` when it completes a double-click within
    /// [`DOUBLE_CLICK_MS`] and [`DOUBLE_CLICK_MAX_DISTANCE_PX`].
    pub fn record_click(&mut self, object: &str, x: f32, y: f32, time_ms: u64) -> bool {
        self.record_click_ns(object, x, y, u128::from(time_ms) * 1_000_000)
    }

    /// Record a primary click on `object` at slide coordinates `(x, y)` and
    /// `time_s` (seconds). Returns `true` when it completes a double-click
    /// within [`DOUBLE_CLICK_MS`] and [`DOUBLE_CLICK_MAX_DISTANCE_PX`].
    pub fn record_click_secs(&mut self, object: &str, x: f32, y: f32, time_s: f64) -> bool {
        if !time_s.is_finite() || time_s < 0.0 {
            self.last = None;
            return false;
        }
        let ns_f64 = (time_s * 1_000_000_000.0).round();
        if !ns_f64.is_finite() || ns_f64 < 0.0 || ns_f64 > (u128::MAX as f64) {
            self.last = None;
            return false;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let time_ns = ns_f64 as u128;
        self.record_click_ns(object, x, y, time_ns)
    }

    /// Clear any stored first click.
    pub fn reset(&mut self) {
        self.last = None;
    }
}

/// What the renderer reports.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "input", rename_all = "snake_case")]
pub enum Input {
    /// Open the course on its start slide.
    Start,
    /// Wall-clock time passed.
    Tick {
        ms: u32,
    },
    /// Real time that passed and that no [`Input::Tick`] carries, because the host gave
    /// it no frames (a hidden tab). Only the clocks of time limits run by it.
    TimeAway {
        ms: u32,
    },
    /// The learner opened a resource from the player's Resources tab.
    OpenResource {
        resource: String,
    },
    /// The learner opened a link of the author's own player menu.
    OpenMenuLink {
        entry: String,
    },
    /// The learner pressed one of the author's own player buttons.
    CustomButton {
        button: String,
    },
    /// The learner picked a playback speed. Snapped to an allowed rate.
    SetSpeed {
        rate: f32,
    },
    Click {
        object: String,
    },
    DoubleClick {
        object: String,
    },
    /// The right mouse button, a long press, or Shift+F10 on the focused object.
    RightClick {
        object: String,
    },
    /// The learner let go of a slider or a dial. Sent after the last
    /// [`Input::SetInputValue`] of the drag or key press.
    InputReleased {
        object: String,
    },
    /// A primary click on empty slide space (or a dialog scrim), not on any object.
    SlideBackgroundClick,
    /// The learner clicked a text link inside `object`. Runs the link without
    /// firing the object's own click triggers.
    LinkClicked {
        object: String,
        link: Link,
    },
    HoverStart {
        object: String,
    },
    HoverEnd {
        object: String,
    },
    MediaEnded {
        object: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        since_ms: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
    },
    /// A video's playback position, in milliseconds from the start of the
    /// file. Hosts report it each frame while the video is playing.
    MediaTime {
        object: String,
        at_ms: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
        /// Uncapped real time in ms since the host's last report for this
        /// video while it was playing (so a hidden tab does not look like a
        /// skip).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        since_ms: Option<u64>,
    },
    /// A media element failed to load or decode in the host. A video stops holding
    /// Next (`next_requires: videos_watched`), and the clip no longer lowers the
    /// background audio; no event fires. Not for a play the browser only blocked.
    #[serde(rename = "media_failed")]
    MediaFailed {
        object: String,
    },
    /// Toggle play/pause from a video's per-video control bar.
    VideoPlayPause {
        object: String,
    },
    /// Seek a video from its per-video control bar, in file time (ms).
    VideoSeek {
        object: String,
        ms: u64,
        #[serde(default)]
        duration_ms: Option<u64>,
    },
    /// Toggle runtime-only per-video mute from a video's control bar.
    VideoToggleMute {
        object: String,
    },
    Key {
        key: String,
    },
    KeyPressed {
        key: String,
    },
    /// The focused player control changed. `object: None` means no object has
    /// focus (the canvas or player chrome has it). Used so `key_pressed`
    /// triggers with an object fire only while that object has focus.
    FocusChanged {
        object: Option<String>,
    },
    /// Learner picks (or, for multiple response, toggles) a choice.
    SelectChoice {
        choice: String,
    },
    /// The player's Submit button.
    Submit,
    /// The player's Next / Previous buttons (only when `player.show_nav`).
    Next,
    Previous,
    /// A touch swipe left, acting exactly like the Next button: the same
    /// availability, lock and jump rules, and the same slide-entry triggers.
    /// Refused while swipe-next is off for the course or the slide.
    SwipeNext,
    /// A touch swipe right, acting exactly like the Previous button. See
    /// [`Input::SwipeNext`].
    SwipePrevious,
    /// The player's slide menu (only when `player.show_menu`).
    GoTo {
        slide: String,
    },
    /// Replace the fill-in answer. Capped at 2000 characters on a char boundary.
    TextEntered {
        text: String,
    },
    /// Move `choice` to index `to` in the current sequence (clamped).
    SequenceMoved {
        choice: String,
        to: usize,
    },
    /// Set or clear (`right: None`) the match for a left pair id.
    MatchSelected {
        left: String,
        right: Option<String>,
    },
    /// Put bank word `word` (an index into the question's bank: its correct
    /// words in blank order, then its distractors) into blank `blank`, or
    /// clear the blank (`word: None`), returning its word to the bank.
    WordBankPlaced {
        blank: usize,
        word: Option<usize>,
    },
    /// Place or move a hotspot marker. `x` and `y` are slide coordinates.
    HotspotClicked {
        x: f32,
        y: f32,
    },
    /// Remove a placed hotspot marker by its index in `PlayerState::hotspot_markers`.
    HotspotMarkerRemoved {
        index: usize,
    },
    /// A `CourseCraft.setVar` call from published-course JavaScript. The value
    /// must match the variable's kind; otherwise it is ignored with a warning.
    SetVariable {
        variable: String,
        value: Value,
    },
    /// A committed value from an input object (text entry, slider, dial,
    /// checkbox or radio group). The runtime checks the object, its kind and
    /// its disabled state, then clamps and assigns through the normal
    /// variable path so `variable_changes` fires.
    SetInputValue {
        object: String,
        value: Value,
    },
    /// Open or close a marker's label. Opening one closes the other marker on
    /// the slide. The runtime re-checks the object and its live state.
    MarkerToggled {
        object: String,
    },
    /// Close whichever marker label is open, if any.
    MarkersClosed,
    /// Close the open lightbox, if there is one. The close button and Escape
    /// both send this.
    CloseLightbox,
    /// Close the enlarged picture, if one is open. The close button, a click on
    /// the backdrop and Escape send this.
    CloseZoom,
    /// The learner's answer to "Start the course again?" ([`Player::restart_asked`]).
    /// Escape sends `restart: false`.
    AnswerRestart {
        restart: bool,
    },
    /// Close the modal video window, if one is open. The close button, a click
    /// on the backdrop and Escape send this.
    CloseVideoWindow,
    /// Scroll a scrolling panel. `offset` is in slide pixels and is clamped to
    /// the panel's content.
    PanelScrolled {
        object: String,
        offset: f32,
    },
    /// A `CourseCraft.jump` call from published-course JavaScript.
    Jump {
        slide: String,
    },
    /// The learner released `item`. `x` and `y` are its new top-left in slide coordinates.
    /// `target` is the drop target under the item's centre, or `None` when there is none.
    DragDropped {
        item: String,
        target: Option<String>,
        x: f32,
        y: f32,
    },
    /// A dragged item or freeform draggable object is held over `target` (`None` when
    /// it leaves all targets or the drag is cancelled). Drives the target's built-in
    /// `drag_over` state.
    DragOver {
        item: String,
        target: Option<String>,
    },
    /// A draggable object was dropped. `x` and `y` are its new top-left in slide coordinates.
    ObjectDropped {
        object: String,
        x: f32,
        y: f32,
    },
    /// The learner's pause control (see Learner pause, resume and seek).
    PlayerPause,
    /// The learner's play control. Resumes only media the player paused.
    PlayerResume,
    /// Move the current slide's base clock. Clamped to `0..=duration`.
    PlayerSeek {
        ms: u64,
    },
    /// The review bar's Exit review button. Runs the same code as
    /// `Action::ExitReview`.
    ExitReview,
    /// The learner presses the player's Menu button (or `M`) to open the menu.
    /// Hosts send it only while [`Player::player_button_listens`] says a trigger
    /// waits for it; else they open the menu themselves.
    Menu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaOp {
    Play,
    Pause,
    Stop,
}

/// Runtime playback state of a media object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaPlaybackState {
    Playing,
    Paused,
    PausedByTimeline,
    PausedByPlayer,
    PausedByVideoWindow,
    /// A pausing cue stopped the video; it restarts from the cue.
    PausedAtCue,
}

/// What the renderer (and the LMS bridge) must do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "effect", rename_all = "snake_case")]
pub enum Effect {
    SlideEntered {
        slide: String,
    },
    LayerShown {
        layer: String,
    },
    LayerHidden {
        layer: String,
    },
    StateChanged {
        object: String,
        state: String,
    },
    VariableChanged {
        variable: String,
        value: Value,
    },
    Media {
        object: String,
        op: MediaOp,
    },
    /// A video crossed a cue point going forward.
    CueReached {
        object: String,
        cue: String,
    },
    /// Move one media object's playback position to `ms`. Emitted after any `Play`.
    MediaSeek {
        object: String,
        ms: u64,
    },
    /// Runtime-only per-video mute toggled from a video's control bar.
    MediaMute {
        object: String,
        muted: bool,
    },
    TimelinePaused {
        layer: Option<String>,
    },
    TimelineResumed {
        layer: Option<String>,
    },
    ChoiceSelected {
        choice: String,
        selected: bool,
    },
    /// Fill-in text replaced. Hosts mirror `text`.
    TextEntryChanged {
        text: String,
    },
    /// Sequence order changed. `order` is the choice ids, top to bottom.
    SequenceChanged {
        order: Vec<String>,
    },
    /// One matching row changed. `right` is `None` when the learner cleared it.
    MatchChanged {
        left: String,
        right: Option<String>,
    },
    /// One word bank blank changed. `word` is the bank index now in the
    /// blank, or `None` when the learner cleared it.
    WordBankChanged {
        blank: usize,
        word: Option<usize>,
    },
    /// Hotspot markers replaced. Coordinates are slide coordinates, oldest first.
    HotspotMarked {
        markers: Vec<(f32, f32)>,
    },
    /// A drag item moved. `target` is `None` and `offset` is `(0, 0)` when it returned home.
    ItemDropped {
        item: String,
        target: Option<String>,
        offset: (f32, f32),
    },
    /// A draggable object moved.
    ObjectMoved {
        object: String,
        offset: (f32, f32),
    },
    /// A draggable object hit a target.
    ObjectDropped {
        object: String,
        target: String,
    },
    /// Submit pressed with nothing selected: show the "please answer" prompt.
    AnswerRequired,
    /// A marker's label opened.
    MarkerOpened {
        object: String,
    },
    /// A marker's label closed.
    MarkerClosed {
        object: String,
    },
    /// The learner has now used `object`, which an `object_visited` condition asks about.
    /// Sent once per object until it is forgotten; saved progress holds it.
    ObjectVisited {
        object: String,
    },
    /// An action gives `object` the keyboard focus. The host moves it there when the
    /// object can take it (see [`Player::focus_request`]).
    FocusRequested {
        object: String,
    },
    /// A timer started counting down.
    TimerStarted {
        timer: String,
    },
    /// A timer's countdown was paused.
    TimerPaused {
        timer: String,
    },
    /// A timer's countdown reached zero.
    TimerEnded {
        timer: String,
    },
    /// A timer returned to its full duration, stopped.
    TimerReset {
        timer: String,
    },
    /// A slide opened in a lightbox over the current slide.
    LightboxOpened {
        slide: String,
    },
    /// The lightbox closed and the base slide resumed.
    LightboxClosed {
        slide: String,
    },
    /// A zoomable picture opened enlarged over the slide.
    ZoomOpened {
        object: String,
    },
    /// The enlarged picture closed.
    ZoomClosed {
        object: String,
    },
    /// A video with `new_window: true` opened in its modal overlay window.
    VideoWindowOpened {
        object: String,
    },
    /// The modal video window closed.
    VideoWindowClosed {
        object: String,
    },
    QuestionAnswered {
        slide: String,
        correct: bool,
        points: u32,
        attempts_left: Option<u32>,
    },
    Score {
        raw: u32,
        max: u32,
        percent: u8,
        status: CompletionStatus,
    },
    /// A quiz was submitted, in a course with quizzes that have their own results
    /// slide. `quiz` is `None` for the course-wide quiz. Only the quiz that reports to
    /// the LMS also sends `Score` and `Completion`.
    QuizResult {
        quiz: Option<String>,
        raw: u32,
        max: u32,
        percent: u8,
        passed: bool,
    },
    /// The clock of a quiz started, passed a whole minute or ran out (0).
    QuizTime {
        quiz: Option<String>,
        remaining_s: u64,
    },
    /// Print the result of a quiz (`None` for the course-wide one). Hosts build the page
    /// from [`Player::results_report`].
    PrintResults {
        quiz: Option<String>,
    },
    /// The clock of a question started, passed a whole minute or ran out (0).
    QuestionTime {
        slide: String,
        remaining_s: u64,
    },
    Completion {
        status: CompletionStatus,
    },
    OpenUrl {
        url: String,
        /// Where it opens; `None` is a new tab.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        window: Option<coursecraft_course::UrlWindow>,
    },
    /// Save the packaged file at `url` on the learner's device under `name`.
    DownloadFile {
        url: String,
        name: String,
    },
    /// Run `code` in the published web player or the desktop player. Editor
    /// preview logs that JavaScript runs in the published course and does nothing.
    #[serde(rename = "run_javascript")]
    RunJavaScript {
        code: String,
    },
    Exit,
    /// The learner is asked whether to restart ([`Player::restart_asked`]).
    RestartAsked,
    /// The course restarted from its start slide with fresh progress (`restart_course`).
    /// Emitted after the stops and before the start slide's `SlideEntered`.
    Restarted,
    /// The course is shown in another of its languages ([`Player::change_language`]).
    LanguageChanged {
        language: String,
    },
    /// Answer review started (`true`) or ended (`false`).
    ReviewChanged {
        reviewing: bool,
    },
    /// The host should print the current slide without `exclude`.
    Print {
        slide: String,
        exclude: Vec<String>,
    },
    Warning {
        message: String,
    },
}

/// Per-timeline clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Clock {
    pub ms: u32,
    pub ended: bool,
    pub paused: bool,
}

/// A slide's clock and layers, saved when the learner leaves it so a later
/// visit with `revisit: resume` can continue where they left off.
///
/// Runtime-only: never encoded in `suspend_data`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SavedSlide {
    pub base: Clock,
    pub visible_layers: Vec<String>,
    pub layer_clocks: BTreeMap<String, Clock>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub correct: bool,
    pub attempts: u32,
    pub points: u32,
}

/// The clock of a quiz with a time limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct QuizClock {
    pub remaining_ms: u64,
    /// Off once the quiz is submitted, until an open question of it is entered.
    pub running: bool,
    /// The time ran out: the quiz's questions are closed.
    pub expired: bool,
    /// Runtime-only: the time ran out on this input and the quiz is not submitted yet.
    #[serde(skip)]
    pub pending_submit: bool,
}

/// The clock of a question with a time limit. It runs while the question is on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct QuestionClock {
    pub remaining_ms: u64,
    /// The time ran out: the question is closed.
    pub expired: bool,
}

/// How often a quiz with a limit of attempts was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct QuizTries {
    /// The attempts used: those whose result was submitted.
    pub used: u32,
    /// The result of the current attempt was submitted. Off again once the quiz is cleared.
    pub taken: bool,
}

/// The time left in a quiz or for a question, for the player to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuizTimeLeft {
    /// Whole seconds left, rounded up.
    pub remaining_s: u64,
    pub limit_s: u64,
    /// The time ran out and the quiz was submitted.
    pub up: bool,
}

/// A copy of the answer state as it was when a question was graded, kept so
/// answer review can restore it. Runtime-only; never encoded in suspend data.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AnswerSnapshot {
    pub selected: BTreeSet<String>,
    pub text_entry: String,
    pub sequence: Vec<String>,
    pub matches: BTreeMap<String, String>,
    /// Word bank: the bank index in each blank, or `None` for an empty blank.
    #[serde(default)]
    pub word_bank: Vec<Option<usize>>,
    /// Word bank: the bank indices in display order (shuffled per attempt).
    #[serde(default)]
    pub word_bank_order: Vec<usize>,
    pub hotspot_markers: Vec<(f32, f32)>,
    pub drops: BTreeMap<String, String>,
    /// Where each dropped item rested when the answer was graded (drag offsets).
    #[serde(default)]
    pub drop_offsets: BTreeMap<String, (f32, f32)>,
    /// The `object_feedback` layer shown for a freeform pick when the answer
    /// was graded, if any. Kept so re-entering the slide (where `revisit:
    /// reset` restores the objects' start states) can show the same layer.
    #[serde(default)]
    pub object_feedback_layer: Option<String>,
    /// The states of the objects a freeform question is answered with, when it was graded.
    #[serde(default)]
    pub object_states: BTreeMap<String, String>,
}

/// What the learner submitted for the last graded question.
///
/// Captured before any shuffle or reset so LMS reporting sees the answer the
/// learner actually gave. Runtime-only; never encoded in suspend data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LearnerResponse {
    /// Selected choice ids, in the course's authored choice order.
    Choices(Vec<String>),
    /// Trimmed fill-in text.
    Text(String),
    /// Choice ids in the order the learner submitted.
    Sequence(Vec<String>),
    /// Word bank words the learner put in the blanks, in blank order (an
    /// empty string for a blank left empty).
    Words(Vec<String>),
    /// Left pair id and chosen right pair id, in the course's pair order.
    Pairs(Vec<(String, String)>),
    /// Hotspot region ids containing a marker, in the course's region order.
    Regions(Vec<String>),
}

/// An active motion path being traversed by an object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunningPath {
    pub path: MotionPath,
    pub elapsed_ms: u32,
    pub from: (f32, f32),
    /// The path rotation the object had when the path started (a rested `orient` path).
    #[serde(default)]
    pub from_rotation: f32,
}

/// A `move_to_start` glide returning an object to its resting pose `(0, 0)` and rotation `0`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunningReturn {
    pub elapsed_ms: u32,
    pub duration_ms: u32,
    pub easing: coursecraft_course::Easing,
    pub from: (f32, f32),
    #[serde(default)]
    pub from_rotation: f32,
}

/// An emphasis started by an `emphasize` action, playing on its object's clock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunningEmphasis {
    pub emphasis: coursecraft_course::Emphasis,
    pub elapsed_ms: u32,
}

/// Runtime state of one timer object. Runtime-only; never encoded in
/// `suspend_data`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TimerState {
    /// Milliseconds left before zero.
    pub remaining_ms: u32,
    /// Whether the countdown is currently running.
    pub running: bool,
    /// Whether the countdown reached zero since the last reset.
    pub ended: bool,
    /// Whether autostart may still begin the countdown on this slide visit.
    pub autostart_armed: bool,
}

/// A slide shown in a lightbox over the base slide.
///
/// The base slide's per-slide runtime is saved here while the lightbox is open,
/// so closing can put it back exactly where it was. Runtime-only; never encoded
/// in `suspend_data`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Lightbox {
    /// Play-order index of the slide inside the box.
    pub slide: usize,
    /// Play-order index of the slide underneath.
    pub base_slide: usize,
    /// Base slide entry sequence number, saved while the lightbox is open.
    #[serde(default)]
    pub base_slide_entry_seq: u64,
    /// Base slide clock and layers, saved while the lightbox is open.
    pub base: Clock,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub base_visible_layers: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_layer_clocks: BTreeMap<String, Clock>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_media_playback: BTreeMap<String, MediaPlaybackState>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_media_clocks: BTreeMap<String, u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_media_pending_seek: BTreeMap<String, u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_running_paths: BTreeMap<String, RunningPath>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_running_returns: BTreeMap<String, RunningReturn>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_object_offsets: BTreeMap<String, (f32, f32)>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_object_rotations: BTreeMap<String, f32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_path_homes: BTreeMap<String, BTreeMap<String, PathPose>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_finished_paths: BTreeMap<String, BTreeSet<String>>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub base_selected: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub base_text_entry: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub base_sequence: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_matches: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub base_word_bank: Vec<Option<usize>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub base_word_bank_order: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub base_hotspot_markers: Vec<(f32, f32)>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_drops: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_marker_open: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_panel_offsets: BTreeMap<String, f32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_object_positions: BTreeMap<String, (f32, f32)>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub base_intersecting_pairs: BTreeSet<(String, String)>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_timers: BTreeMap<String, TimerState>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_cue_progress: BTreeMap<String, CueProgress>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_cue_held: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_cue_layers: BTreeMap<String, Vec<String>>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub base_muted_videos: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub base_video_ended_once: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub base_held_media_ends: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base_media_cut_seek: BTreeMap<String, CutSeekState>,
}

/// Runtime-only contiguous playthrough progress for one video on the current slide.
/// Never written to `suspend_data`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VideoWatchProgress {
    pub furthest_clip_ms: f64,
    pub last_clip_ms: Option<f64>,
    pub known_clip_len_ms: Option<f64>,
    pub at_frontier: bool,
    pub wall_since_report_ms: f64,
    /// Unused earned clip-time budget from real elapsed playback.
    pub budget_ms: f64,
    /// Remaining one-time session jitter slack for this video (starts at 1,500 ms).
    pub slack_left_ms: f64,
    /// Highest playback speed active since the last report for this video.
    pub max_speed_since_report: f64,
    /// Timeline clock position when the current eligible pass began (autoplay,
    /// trigger start, or click within 1 s of first clickable). `None` for a
    /// late manual click (which keeps the full-window requirement) or between
    /// passes.
    pub pass_start_timeline_ms: Option<u32>,
    /// Timeline clock position when a video that started disabled/hidden
    /// first became clickable, if recorded.
    pub first_clickable_ms: Option<u32>,
}

/// Why the Next button is currently locked on the slide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextLockedReason {
    TimelineEnds,
    Variable,
    VideosWatched,
    /// The slide's own `next_when` condition does not hold.
    Condition,
}

/// Runtime-only record of the last seek sent to skip a removed part of a
/// clip: which part it was for, in file time, and the file position the
/// host had reported when the seek was sent. Late reports from before
/// that seek landed do not send it again until the position has advanced
/// at least 250 ms inside the part. Never in `suspend_data`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CutSeekState {
    pub cut_start_ms: u64,
    pub cut_end_ms: u64,
    pub sent_at_ms: f64,
}

/// Runtime cue progress for one video object: which cues have fired and the
/// last playback position reported by the host.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CueProgress {
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub fired: BTreeSet<String>,
    #[serde(default)]
    pub last_ms: f64,
    /// Whether `last_ms` is a position the runtime actually knows (a host
    /// report, a seek it sent, or a held cue it resumed from), as opposed
    /// to the seeded default. A natural end with no known position fires
    /// no cues. Runtime-only; never in `suspend_data`.
    #[serde(default)]
    pub reported: bool,
    /// File time the runtime itself started this clip at when it started
    /// part-way through (a long tick or a resumed clock landing past the
    /// clip's start), when no host report has arrived yet. Runtime-only;
    /// never in `suspend_data`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at_ms: Option<f64>,
}

/// Learner name and date supplied by the host for certificates.
///
/// Runtime-only: never written to `suspend_data`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HostInfo {
    /// The learner's name, when the host knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learner_name: Option<String>,
    /// The host's `YYYY-MM-DD` date string, when it set one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

/// Most characters kept from a host learner name.
pub const MAX_HOST_NAME_CHARS: usize = 200;
/// Most characters kept from a host date string.
pub const MAX_HOST_DATE_CHARS: usize = 32;

impl HostInfo {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.learner_name.is_none() && self.date.is_none()
    }
}

/// Runtime playback state of the course's background audio.
///
/// Runtime-only: never encoded in `suspend_data`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackgroundState {
    /// Whether the track is currently playing (or starting).
    pub playing: bool,
    /// The author last paused it with `pause_media`.
    pub paused_by_author: bool,
    /// The track was started but no tick has confirmed the host started it.
    pub started_pending: bool,
    /// The track ended while a hold (the author's pause, or the video
    /// window) kept it from playing; the end applies on the next play.
    /// Runtime-only; never encoded in `suspend_data`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ended_while_held: bool,
}

impl BackgroundState {
    /// Whether nothing is playing or paused: omitted from serialised state.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        !self.playing && !self.paused_by_author && !self.started_pending && !self.ended_while_held
    }
}

/// Everything that changes while a learner plays. Serialisable so it can be
/// stored as SCORM `suspend_data` and resumed.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PlayerState {
    pub started: bool,
    pub exited: bool,
    /// Play-order index of the current slide.
    pub slide: usize,
    /// Random draw seed chosen when the learner starts. Saved with progress so
    /// resuming shows the same drawn questions.
    #[serde(default)]
    pub draw_seed: u32,
    /// How many random values (`set_variable` with a `random` range) were picked
    /// since the player started: with `draw_seed` it fixes the next pick.
    /// Runtime-only; not part of `suspend_data`.
    #[serde(default)]
    pub random_picks: u64,
    /// How many times `submit_results` has run this session. Saved with
    /// progress when the course has a quiz or question banks.
    #[serde(default)]
    pub quiz_attempts: u32,
    /// Runtime-only: answer snapshots taken at grading, for answer review.
    /// Never in suspend data.
    #[serde(default, skip_serializing)]
    pub review_answers: BTreeMap<String, AnswerSnapshot>,
    /// Time left in each quiz with a time limit that was started: quiz id (empty for
    /// the course-wide quiz) to its clock. Saved in suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub quiz_clocks: BTreeMap<String, QuizClock>,
    /// Time left in each question with a time limit that was seen: slide id to its clock.
    /// Saved in suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub question_clocks: BTreeMap<String, QuestionClock>,
    /// The attempts used of each quiz with a limit of them that was taken: quiz id (empty
    /// for the course-wide quiz) to its count. Starting the course over keeps it. Saved in
    /// suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub quiz_tries: BTreeMap<String, QuizTries>,
    /// In a course with several quizzes, whether the current attempt of each was
    /// submitted: quiz id (empty for the course-wide quiz). A quiz without an entry is
    /// not known. Saved in suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub quiz_submissions: BTreeMap<String, bool>,
    /// Runtime-only: slide id review started from, while reviewing. Never in
    /// suspend data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewing_from: Option<String>,
    /// Runtime-only: whether an empty Submit triggered `answer_required` on the
    /// current slide. Never serialized into suspend data.
    #[serde(skip)]
    pub answer_required: bool,
    /// Runtime-only: whether `retry_quiz` was refused on the current slide, because
    /// another time limit that ran out keeps the questions closed.
    #[serde(skip)]
    pub retry_refused: bool,
    /// Runtime-only: whether a `restart_course` action with `confirm` waits for the
    /// learner's answer.
    #[serde(skip)]
    pub restart_asked: bool,
    /// Bumped on every slide entry; queued events from an older slide are dropped.
    pub epoch: u64,
    /// Bumped on every base slide entry (restored when a lightbox closes).
    #[serde(default)]
    pub slide_entry_seq: u64,
    pub base: Clock,
    /// Visible layers, bottom to top.
    pub visible_layers: Vec<String>,
    pub layer_clocks: BTreeMap<String, Clock>,
    /// Runtime-only: clocks and visible layers saved when leaving a slide.
    /// Used by `revisit: resume`; never encoded in `suspend_data`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub saved_slides: BTreeMap<String, SavedSlide>,
    /// slide id -> object (or interactive group) id -> state. Kept across visits ("resume saved state").
    pub object_states: BTreeMap<String, BTreeMap<String, String>>,
    pub visited: BTreeSet<String>,
    /// slide id -> objects (or interactive groups) the learner has used, only those an
    /// `object_visited` condition on the slide names.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub visited_objects: BTreeMap<String, BTreeSet<String>>,
    /// Runtime-only: playback speed in quarters (`2..=8`); `0` means 1x. Never in
    /// suspend data; it stays across slide changes.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub speed_quarters: u8,
    /// Runtime-only: leftover quarter-milliseconds (`0..4`) carried between ticks.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub speed_carry: u8,
    /// Runtime-only: slides whose base timeline has reached its end on some
    /// visit. Never in suspend data; [`Player::resume`] seeds it from `visited`.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub timeline_completed: BTreeSet<String>,
    pub variables: BTreeMap<String, Value>,
    pub selected: BTreeSet<String>,
    /// slide id -> graded answer.
    pub answers: BTreeMap<String, Answer>,
    /// Runtime-only: tracking playing and paused media objects.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub media_playback: BTreeMap<String, MediaPlaybackState>,
    /// Runtime-only: elapsed playback position of each Lottie object, in
    /// milliseconds. Audio and video positions live in their backend.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub media_clocks: BTreeMap<String, u64>,
    /// Runtime-only: where audio or video that started while held (by the
    /// learner's pause or the timeline pause) must begin once released, in
    /// milliseconds of file time. Never in suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub media_pending_seek: BTreeMap<String, u64>,
    /// Runtime-only: cue progress for each video object. Never in suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cue_progress: BTreeMap<String, CueProgress>,
    /// Runtime-only: the cue each held video is paused at. Never in suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cue_held: BTreeMap<String, String>,
    /// Runtime-only: layers that were open when a cue paused its video, so the
    /// layer keeps control of playback until it closes. Never in suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cue_layers: BTreeMap<String, Vec<String>>,
    /// Runtime-only: videos muted by the learner via per-video controls.
    /// Cleared on slide/lightbox change and restart; never in suspend data.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub muted_videos: BTreeSet<String>,
    /// Runtime-only: videos that already fired `media_ends` from a seek to `clip_end`.
    /// Cleared on play, stop, seek before `clip_end`, slide/lightbox change, and restart;
    /// never in suspend data.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub video_ended_once: BTreeSet<String>,
    /// Runtime-only: media objects whose natural end arrived while a hold
    /// (the learner's pause, a timeline hold, the video window, or the
    /// author's `pause_media`) kept them from playing. The end applies when
    /// the hold releases instead of the resume replaying the clip. Never in
    /// suspend data.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub held_media_ends: BTreeSet<String>,
    /// Runtime-only: the last seek sent to skip a removed part of a clip,
    /// per object. Cleared by stop, end, seek, slide change and replay;
    /// never in `suspend_data`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub media_cut_seek: BTreeMap<String, CutSeekState>,
    /// Runtime-only: the learner's pause flag. Never in suspend data.
    #[serde(default, skip_serializing_if = "is_false")]
    pub player_paused: bool,
    /// Runtime-only: active motion paths.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub running_paths: BTreeMap<String, RunningPath>,
    /// Runtime-only: active `move_to_start` glides. Never in suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub running_returns: BTreeMap<String, RunningReturn>,
    /// Runtime-only: emphasis effects started by `emphasize` actions, by object.
    /// Cleared on slide entry and when a lightbox opens or closes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub running_emphasis: BTreeMap<String, RunningEmphasis>,
    /// Runtime-only: resting offsets of moved objects.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub object_offsets: BTreeMap<String, (f32, f32)>,
    /// Runtime-only: `(target_id, prior_state)` while a drag holds a drop target in its
    /// built-in `drag_over` state. Never written to `suspend_data`.
    #[serde(default, skip_serializing)]
    pub drag_over: Option<(String, String)>,
    /// Runtime-only: rotation (degrees) a finished `orient` motion path left on an object.
    /// Cleared on slide entry, saved with the base slide while a lightbox is open, never in
    /// suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub object_rotations: BTreeMap<String, f32>,
    /// Runtime-only: per-object, per-path home pose (where the object was when that path first
    /// started on this slide visit). Cleared on slide entry, saved with the base slide while a
    /// lightbox is open, never in suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub path_homes: BTreeMap<String, BTreeMap<String, PathPose>>,
    /// Runtime-only: per-object set of non-auto-reverse motion paths that have finished on this
    /// slide visit (and have not been cleared by `move_to_start`). Cleared on slide entry, saved
    /// with the base slide while a lightbox is open, never in suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub finished_paths: BTreeMap<String, BTreeSet<String>>,
    /// Runtime-only: freeform draggable object positions (offsets). Reset on slide entry. Not in suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub object_positions: BTreeMap<String, (f32, f32)>,
    /// Runtime-only: pairs of objects currently intersecting `(a, b)` with `a < b`. Reset on slide entry. Not in suspend data.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub intersecting_pairs: BTreeSet<(String, String)>,
    /// Runtime-only: fill-in text. Cleared on slide entry. Not in suspend data.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text_entry: String,
    /// Runtime-only: the object that currently has keyboard focus, if any.
    /// Reset on slide entry and never written to suspend data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focused_object: Option<String>,
    /// Runtime-only: current sequence order (choice ids). Not in suspend data.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sequence: Vec<String>,
    /// Runtime-only: matching left pair id → chosen right pair id. Not in suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub matches: BTreeMap<String, String>,
    /// Runtime-only: word bank blank → bank index in it (`None` = empty).
    /// Seeded on slide entry. Not in suspend data.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub word_bank: Vec<Option<usize>>,
    /// Runtime-only: word bank display order (bank indices, shuffled per
    /// attempt). Not in suspend data.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub word_bank_order: Vec<usize>,
    /// Runtime-only: hotspot markers in slide coordinates. Not in suspend data.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hotspot_markers: Vec<(f32, f32)>,
    /// Runtime-only: drag item id → drop target id. Positions live in `object_offsets`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub drops: BTreeMap<String, String>,
    /// Runtime-only: the last submitted answer, kept for LMS question reporting.
    /// Not in suspend data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_response: Option<LearnerResponse>,
    /// Runtime-only: the marker whose label is open on this slide, if any.
    /// Reset on slide entry and never in suspend data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marker_open: Option<String>,
    /// Runtime-only: the zoomable picture shown enlarged over the slide, if any.
    /// Cleared on slide entry, lightbox open or close, restart and when the
    /// picture stops being live. Never in suspend data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom: Option<String>,
    /// Runtime-only: the video shown in a modal overlay window, if any.
    /// Cleared on slide entry, lightbox open or close, restart and when the
    /// video stops being clickable. Never in suspend data.
    #[serde(skip)]
    pub video_window: Option<String>,
    /// Runtime-only: whether course background audio was playing when
    /// `video_window` opened, so closing it resumes the background track.
    #[serde(skip)]
    pub video_window_paused_bg: bool,
    /// Runtime-only: scrolling panel id → scroll offset in slide pixels.
    /// Reset on slide entry and never in suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub panel_offsets: BTreeMap<String, f32>,
    /// Runtime-only: timer id → countdown state for the current slide.
    /// Reset on slide entry and never in suspend data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub timers: BTreeMap<String, TimerState>,
    /// Runtime-only: the open lightbox, with the base slide's saved state.
    /// Never in suspend data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lightbox: Option<Lightbox>,
    /// Runtime-only: learner name and date set by the host. Never in suspend
    /// data.
    #[serde(default, skip_serializing_if = "HostInfo::is_empty")]
    pub host: HostInfo,
    /// Runtime-only: time spent in the course, per scene and per slide, for the
    /// `*.TimeSpentMs` built-ins. Never in suspend data.
    #[serde(default, skip_serializing_if = "TimeSpent::is_empty")]
    pub time_spent: TimeSpent,
    /// Runtime-only: the course-wide background track. Never in suspend data.
    #[serde(default, skip_serializing_if = "BackgroundState::is_idle")]
    pub background: BackgroundState,
    /// Runtime-only: recently visited slide IDs in visit order (at most 50).
    /// Never in suspend data; after a resume this starts empty and
    /// `SlideTarget::LastVisited` falls back to `Previous`.
    #[serde(default, skip_serializing)]
    pub visit_history: Vec<String>,
    /// Runtime-only: links the learner opened in this session, for visited-link
    /// styling. Never written to suspend data; cleared by a course restart.
    #[serde(skip)]
    pub visited_links: std::collections::HashSet<Link>,
    /// The language shown, when it is not the main one. In suspend data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Runtime-only: whether automatic `slides_viewed` tracking has already reported completion.
    /// Written to suspend data only in `cc3:` (section 11 flag bit 4).
    #[serde(default, skip_serializing)]
    pub slides_tracking_reported: bool,
    /// Runtime-only: whether automatic `tracking.variable` tracking has already reported completion.
    /// Never written to suspend data.
    #[serde(default, skip_serializing)]
    pub variable_tracking_reported: bool,
    /// Durable: quiz outcome held until all other rules under `tracking.mode = all` are met.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_quiz: Option<HeldQuiz>,
    /// Durable: whether `tracking.mode = all` has already reported completion/result.
    #[serde(default, skip_serializing_if = "is_false")]
    pub all_tracking_reported: bool,
    /// Runtime-only: last reported quiz status (`results()` or released held quiz),
    /// kept so `tracking_status()` does not change while a learner answers again
    /// after a retry. Never written to suspend data; rebuilt on resume.
    #[serde(default, skip_serializing)]
    pub last_reported_quiz_status: Option<CompletionStatus>,
    /// Runtime-only: `(dialog_layer_id, object_id)` from the click input that
    /// showed the active dialog layer. Kept on `PlayerState` so hosts that
    /// rebuild `Player` each frame (`into_state` / `resume_trusted`) preserve
    /// it until focus rebuilds; never written to suspend data.
    #[serde(skip)]
    pub dialog_click: Option<(String, String)>,
    /// Durable: `slide_id -> set of watched video object ids` (persisted in `cc3:` section 12).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub videos_watched: BTreeMap<String, BTreeSet<String>>,
    /// Runtime-only: contiguous watch progress per `slide_id -> video_id`,
    /// kept for the whole session and cleared by restart.
    #[serde(skip)]
    pub video_watch_progress: BTreeMap<String, BTreeMap<String, VideoWatchProgress>>,
    /// Runtime-only: `slide_id -> set of video object ids that failed to load/decode`.
    #[serde(skip)]
    pub video_guard_failed: BTreeMap<String, BTreeSet<String>>,
    /// Runtime-only: slide and object ids of the sounds and videos that could not be loaded
    /// in this visit and have not played since. They do not lower the background audio.
    #[serde(skip)]
    pub media_failures: BTreeSet<(String, String)>,
    /// Runtime-only: true when this state was decoded by importing suspend data
    /// from another build of the course (different `build_id`). Never serialized.
    #[serde(skip)]
    pub suspend_imported: bool,
    /// Runtime-only: true when this state was decoded from `cc3:` suspend data
    /// carrying section 11 tracking flags. Never serialized.
    #[serde(skip)]
    pub suspend_has_tracking_flags: bool,
}

/// A quiz result waiting for other `tracking.mode = all` rules to be met.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldQuiz {
    pub raw: u32,
    pub max: u32,
    pub percent: u8,
    pub status: CompletionStatus,
}

/// Status of the quiz completion rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuizRuleStatus {
    Pending,
    Held(CompletionStatus),
    Reported(CompletionStatus),
}

/// Read-only status of each configured course-level completion rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackingRuleStatus {
    /// `(visited, required, met)` when `tracking.slides_viewed` is enabled.
    pub slides_viewed: Option<(usize, usize, bool)>,
    /// True when `tracking.slides_viewed` is enabled in a partial-slide preview
    /// where the slides rule is not counted.
    pub slides_viewed_excluded: bool,
    /// Quiz status when `tracking.quiz` is enabled.
    pub quiz: Option<QuizRuleStatus>,
    /// Whether `tracking.variable` is currently met when enabled.
    pub variable: Option<bool>,
    /// How enabled rules are combined (`Any` or `All`).
    pub mode: coursecraft_course::TrackingMode,
}

/// Read-only view of the current slide's player-clock state for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeekInfo {
    /// Current slide base clock in milliseconds.
    pub elapsed_ms: u32,
    /// Current slide duration in milliseconds.
    pub duration_ms: u32,
    /// Whether the learner's pause flag is set.
    pub paused: bool,
    /// Whether a seek is allowed right now.
    pub seek_allowed: bool,
}

/// Host capabilities that govern how often [`Player::next_wake_ms_with`] wakes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WakeOptions {
    /// True when the host paints video frames onto the canvas (desktop player /
    /// editor preview); false when a DOM `<video>` paints itself.
    pub video_painted_on_canvas: bool,
    /// True when the host's `MediaDriver` schedules caption cue wakes itself;
    /// false when `Player::next_wake_ms` should wake immediately for captioned audio.
    pub captions_on: bool,
    /// True when the host's `MediaCache` schedules Lottie frame-rate wakes itself;
    /// false when `Player::next_wake_ms` should wake immediately for playing Lottie.
    pub lottie_handles_own_wake: bool,
}

impl Default for WakeOptions {
    fn default() -> Self {
        Self {
            video_painted_on_canvas: true,
            captions_on: false,
            lottie_handles_own_wake: false,
        }
    }
}

/// What `player_seek` and `seek_info` act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SeekTarget {
    Base,
    Layer(String),
    Refused,
}

/// Per-slide trigger metadata cached while the active slide is unchanged.
#[derive(Default)]
pub(crate) struct SlideCache<'c> {
    pub(crate) watched_intersections: Vec<(&'c str, &'c str)>,
    pub(crate) pointer_trigger_objects: std::collections::HashSet<&'c str>,
    pub(crate) has_double_click_triggers: bool,
    pub(crate) has_click_outside_triggers: bool,
    /// Built-ins a `variable_changes` trigger on this slide listens to, with the
    /// value last seen (`None` until the first look after entry).
    pub(crate) builtins: Vec<(coursecraft_course::Builtin, Option<Value>)>,
    /// The current slide's scene index (course order); drawn bank questions
    /// belong to the scene they are drawn into.
    pub(crate) scene: Option<usize>,
}

/// Precomputed play order for a validated course and draw seed, stored without
/// borrowing [`Course`] so hosts like the editor preview can cache it across frames.
#[derive(Clone, Debug)]
pub struct PlayPlan {
    draw_seed: u32,
    drawn: draw::Drawn,
    slides: Vec<SlideLoc>,
    preview_subset: Option<Vec<String>>,
    preview_start_slide: Option<String>,
}

#[derive(Clone, Copy, Debug)]
enum SlideLoc {
    Scene(usize, usize),
    Bank(usize, usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HoverRestore {
    pub(crate) target: String,
    pub(crate) before: String,
    pub(crate) after: String,
}

/// Target of the seekbar computed for an explicit list of visible layers.
pub(crate) enum SeekTargetRef<'a> {
    Base,
    Layer(&'a str),
    Refused,
}

/// A running course.
pub struct Player<'c> {
    course: &'c Course,
    /// The course in its main language: `course` unless the learner picked
    /// another one.
    report: &'c Course,
    slides: Vec<&'c Slide>,
    /// Which draw slide drew each drawn question, for `st.draw_seed`.
    drawn: draw::Drawn,
    st: PlayerState,
    /// Whether `st` currently belongs to an entered slide. Not serialised; used
    /// to avoid saving a slide state that was never played.
    entered: bool,
    slide_cache: SlideCache<'c>,
    reach_buf: Vec<(u32, Option<&'c str>)>,
    /// Preview-only slide subset: when `Some`, navigation is restricted to these
    /// slide IDs and leaving them sets `preview_boundary_hit` instead of moving.
    preview_subset: Option<Vec<String>>,
    /// The slide a partial preview starts (and restarts) on, when the host
    /// named one inside the subset; a draw slide id resolves to its first
    /// drawn question. `None` starts at the subset's first slide.
    preview_start_slide: Option<String>,
    /// Set to `true` when a navigation, jump, or completion action in a partial
    /// preview attempts to leave the previewed subset.
    preview_boundary_hit: bool,
    /// The learner prefers reduced motion (see "Reduced motion" in `docs/spec/triggers.md`).
    /// Presentation only: set by the host, never saved, and it changes no timing or event.
    reduced_motion: AtomicBool,
    /// The learner's text size and contrast (see "Learner settings" in the same file).
    /// Presentation only, like `reduced_motion`.
    learner_look: learner_look::LearnerLook,
    /// Trigger actions this input may still run (see [`MAX_ACTIONS_PER_INPUT`]).
    /// Not serialised; refilled when an input starts.
    actions_left: usize,
    /// Whether the action cap already warned for the current input.
    actions_warned: bool,
    /// Trigger events this input may still run (see [`MAX_EVENTS_PER_INPUT`]).
    /// Shared across the main queue, follow-up rounds and seeks; refilled per input.
    events_left: usize,
    /// Whether the event cap already warned for the current input.
    events_warned: bool,
    /// Whether `Input::Click` actually reached its target on the current input.
    click_reached: bool,
    /// The current input is something the learner did (a click, a key, a seek), not
    /// time passing or media playing. Decides how a video start is credited.
    input_by_learner: bool,
    /// A timeline seek, the learner's or an action's, is being applied.
    seeking_timeline: bool,
    /// Pending state restores for `HoverStart { restore_on_end: true }` triggers,
    /// keyed by the hovered object/group id. Cleared on slide change and restart.
    hover_restores: BTreeMap<String, Vec<HoverRestore>>,
    /// Suppresses the immediately following `Input::DoubleClick` for this object
    /// when its preceding `Input::Click` in the same frame triggered a slide jump,
    /// lightbox transition, or course exit.
    suppress_next_double_click: Option<String>,
    /// Set while the `slide_left` triggers run: the learner is already on the
    /// way to another slide, so no action may leave the slide again.
    leaving: bool,
    /// The media that play (`Course.BackgroundAudio` too), as far as `media_starts` and
    /// `media_pauses` have followed them. Set again at every input.
    media_running: BTreeSet<String>,
    /// Timeline seeks asked for by actions, run when the input's own events are done.
    pending_seeks: Vec<run::PendingSeek>,
    /// The last object an action gave the focus to, with a count that tells two
    /// requests for the same object apart.
    focus_request: Option<(u64, String)>,
    /// Set when a trigger with `replace` answers the player button being pressed.
    player_button_replaced: bool,
    /// While a press of Submit is handled: the epoch and how often the question had
    /// been graded when it began. A press grades once.
    graded_press: Option<(u64, u32)>,
    /// The slide entry (`slide_entry_seq`) that `auto_advance_waits` speaks of.
    auto_advance_entry: Option<u64>,
    /// The learner came back to a slide that had ended, so it does not go on by itself.
    auto_advance_waits: bool,
    /// How often the runtime asked the host to open the slide menu.
    menu_requests: u64,
    /// Whether the end of a time limit, or of the attempts of a quiz, closed an open
    /// graded question on this input.
    rule_closed_question: bool,
    /// The quiz that reports to the LMS was submitted on this input.
    reporting_quiz_submitted: bool,
    /// The share of its volume the background audio plays at now (see `run/duck.rs`).
    background_level: f32,
}

impl<'c> Player<'c> {
    /// Tell the player whether the learner prefers reduced motion. Sampling then swaps
    /// entrances and exits for fades and drops or shortens emphasis (see
    /// [`sample_timed_animation_reduced`]). Timing, events and triggers do not change. The hosts
    /// set it from the platform preference; it is not saved.
    pub fn set_reduced_motion(&self, reduced: bool) {
        self.reduced_motion.store(reduced, Ordering::Relaxed);
    }

    /// Tell the player the text size and contrast the learner chose. The hosts set it; it is
    /// presentation only and never saved with the progress.
    pub fn set_learner_look(&self, prefs: coursecraft_course::LearnerPrefs) {
        self.learner_look.set(prefs);
    }

    /// The text size and contrast the learner chose, and the motion in effect.
    #[must_use]
    pub fn learner_look(&self) -> coursecraft_course::LearnerPrefs {
        coursecraft_course::LearnerPrefs {
            less_motion: Some(self.reduced_motion()),
            ..self.learner_look.get()
        }
    }

    /// Whether the current slide has an active `answer_required` notice from an empty Submit.
    #[must_use]
    pub fn answer_required(&self) -> bool {
        self.st.answer_required
    }

    /// Whether the learner is asked to confirm a restart. The question is modal: until it is
    /// answered with [`Input::AnswerRestart`] the learner can do nothing else.
    #[must_use]
    pub fn restart_asked(&self) -> bool {
        self.st.restart_asked && !self.st.exited
    }

    /// Whether a retry was refused on the current slide (see "Time limit" in
    /// `docs/spec/triggers.md`), until the learner leaves it.
    #[must_use]
    pub fn retry_refused(&self) -> bool {
        self.st.retry_refused
    }

    /// Whether reduced motion is on.
    #[must_use]
    pub fn reduced_motion(&self) -> bool {
        self.reduced_motion.load(Ordering::Relaxed)
    }

    /// Create a player for a validated course.
    ///
    /// # Errors
    /// Returns the validation errors if the course is not playable.
    pub fn new(course: &'c Course) -> Result<Self, Vec<Issue>> {
        Self::with_draw_seed(course, 0)
    }

    /// Create a player for a validated course with an explicit draw seed.
    ///
    /// # Errors
    /// Returns the validation errors if the course is not playable.
    pub fn with_draw_seed(course: &'c Course, seed: u32) -> Result<Self, Vec<Issue>> {
        Self::init_with_subset(course, seed, None, None)
    }

    /// Create a player for a learner who starts over the course they played in `before`: a
    /// new one with the draw of `seed`, except that a quiz with no attempts left stays as
    /// it is there, and the other quizzes keep the attempts used. When such a quiz has
    /// questions drawn from a bank, the draw stays too.
    ///
    /// # Errors
    /// Returns the validation errors if the course is not playable.
    pub fn start_over_from(
        course: &'c Course,
        seed: u32,
        before: &Player<'_>,
    ) -> Result<Self, Vec<Issue>> {
        let kept = before.kept_quizzes();
        let seed = if before.keeps_drawn_question(&kept) {
            before.st.draw_seed
        } else {
            seed
        };
        let mut player = Self::with_draw_seed(course, seed)?;
        player.take_over_quizzes(before.st.clone(), &kept);
        Ok(player)
    }

    /// Create a player for a validated course restricted to a preview slide subset.
    ///
    /// Only slides in `subset` are included in the play order (in course order),
    /// starting at the first slide of the subset. A draw slide in `subset`
    /// contributes the bank questions it drew for `seed`. Attempts to navigate
    /// outside the subset set [`Player::take_preview_boundary`] instead of
    /// changing slides.
    ///
    /// # Errors
    /// Returns the validation errors if the course is not playable.
    pub fn with_preview_subset(
        course: &'c Course,
        seed: u32,
        subset: &[String],
    ) -> Result<Self, Vec<Issue>> {
        Self::init_with_subset(course, seed, Some(subset), None)
    }

    /// Like [`Player::with_preview_subset`], but the preview starts on
    /// `start_slide` when it is in the subset (a draw slide id lands on its
    /// first drawn question), and a restart returns there. When `start_slide`
    /// is not in the subset, the preview starts at the subset's first slide.
    ///
    /// # Errors
    /// Returns the validation errors if the course is not playable.
    pub fn with_preview_subset_from(
        course: &'c Course,
        seed: u32,
        subset: &[String],
        start_slide: &str,
    ) -> Result<Self, Vec<Issue>> {
        Self::init_with_subset(course, seed, Some(subset), Some(start_slide))
    }

    /// Refuse a course whose masters still carry triggers or playing objects: hosts play
    /// [`Course::for_play`], never the authored course (`docs/spec/triggers.md`, Slide masters).
    fn refuse_unresolved_masters(course: &Course) -> Result<(), Vec<Issue>> {
        if course.masters_need_play() {
            return Err(vec![Issue {
                severity: Severity::Error,
                path: "/masters".into(),
                message: "course masters must be resolved with Course::for_play before playing"
                    .into(),
                font: None,
                objects: Vec::new(),
            }]);
        }
        Ok(())
    }

    fn init_with_subset(
        course: &'c Course,
        seed: u32,
        subset: Option<&[String]>,
        start: Option<&str>,
    ) -> Result<Self, Vec<Issue>> {
        Self::refuse_unresolved_masters(course)?;
        let errors: Vec<Issue> = course
            .validate()
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .collect();
        if !errors.is_empty() {
            return Err(errors);
        }
        let full_slides = draw::play_order(course, seed);
        let (slides, preview_subset, preview_start_slide, start_slide) = if let Some(ids) = subset {
            let filtered_with_origin = draw::filter_subset(course, seed, ids);
            let filtered: Vec<&'c Slide> = filtered_with_origin
                .iter()
                .map(|(slide, _)| *slide)
                .collect();
            if filtered.is_empty() {
                let start_pos = draw::expanded_start(course, &full_slides, seed);
                (full_slides, None, None, start_pos)
            } else {
                let start_pos = start
                    .and_then(|id| {
                        filtered_with_origin.iter().position(|(slide, origin)| {
                            slide.id == id || origin.is_some_and(|o| o.id == id)
                        })
                    })
                    .unwrap_or(0);
                (
                    filtered,
                    Some(ids.to_vec()),
                    start.map(ToOwned::to_owned),
                    start_pos,
                )
            }
        } else {
            let start_pos = draw::expanded_start(course, &full_slides, seed);
            (full_slides, None, None, start_pos)
        };
        let st = PlayerState {
            slide: start_slide,
            draw_seed: seed,
            variables: start_values::start_values(course, seed),
            ..PlayerState::default()
        };
        let mut p = Self {
            course,
            report: course,
            slides,
            drawn: draw::drawn_by(course, seed),
            st,
            entered: false,
            slide_cache: SlideCache::default(),
            reach_buf: Vec::new(),
            preview_subset,
            preview_start_slide,
            preview_boundary_hit: false,
            reduced_motion: AtomicBool::new(false),
            learner_look: learner_look::LearnerLook::default(),
            actions_left: MAX_ACTIONS_PER_INPUT,
            actions_warned: false,
            events_left: MAX_EVENTS_PER_INPUT,
            events_warned: false,
            click_reached: false,
            input_by_learner: false,
            seeking_timeline: false,
            hover_restores: BTreeMap::new(),
            suppress_next_double_click: None,
            leaving: false,
            media_running: BTreeSet::new(),
            pending_seeks: Vec::new(),
            focus_request: None,
            player_button_replaced: false,
            graded_press: None,
            auto_advance_entry: None,
            auto_advance_waits: false,
            menu_requests: 0,
            rule_closed_question: false,
            reporting_quiz_submitted: false,
            background_level: 1.0,
        };
        p.refresh_slide_cache();
        Ok(p)
    }

    /// A player showing `slide` at rest, with the first state of everything and only
    /// `layers` open, for authoring views such as Phone view. It has no learner progress,
    /// does not validate the course or build the play order, and is not meant for play.
    #[must_use]
    pub fn at_rest(course: &'c Course, slide: &'c Slide, layers: &[String]) -> Self {
        let visible_layers: Vec<String> = slide
            .layers
            .iter()
            .filter(|layer| layers.iter().any(|id| id == &layer.id))
            .map(|layer| layer.id.clone())
            .collect();
        let layer_clocks = visible_layers
            .iter()
            .map(|id| (id.clone(), Clock::default()))
            .collect();
        let mut object_states = BTreeMap::new();
        let mut slide_states = BTreeMap::new();
        run::seed_slide_states(slide, &mut slide_states);
        object_states.insert(slide.id.clone(), slide_states);
        let st = PlayerState {
            slide: 0,
            variables: start_values::start_values(course, 0),
            object_states,
            visible_layers,
            layer_clocks,
            ..PlayerState::default()
        };
        let mut p = Self {
            course,
            report: course,
            slides: vec![slide],
            drawn: draw::Drawn::default(),
            st,
            entered: false,
            slide_cache: SlideCache::default(),
            reach_buf: Vec::new(),
            preview_subset: None,
            preview_start_slide: None,
            preview_boundary_hit: false,
            reduced_motion: AtomicBool::new(false),
            learner_look: learner_look::LearnerLook::default(),
            actions_left: MAX_ACTIONS_PER_INPUT,
            actions_warned: false,
            events_left: MAX_EVENTS_PER_INPUT,
            events_warned: false,
            click_reached: false,
            input_by_learner: false,
            seeking_timeline: false,
            hover_restores: BTreeMap::new(),
            suppress_next_double_click: None,
            leaving: false,
            media_running: BTreeSet::new(),
            pending_seeks: Vec::new(),
            focus_request: None,
            player_button_replaced: false,
            graded_press: None,
            auto_advance_entry: None,
            auto_advance_waits: false,
            menu_requests: 0,
            rule_closed_question: false,
            reporting_quiz_submitted: false,
            background_level: 1.0,
        };
        p.refresh_slide_cache();
        p
    }

    /// Test helper to create a player without running course validation.
    #[cfg(test)]
    #[must_use]
    pub fn new_unvalidated(course: &'c Course) -> Self {
        let slides = draw::play_order(course, 0);
        let st = PlayerState {
            slide: draw::expanded_start(course, &slides, 0),
            variables: start_values::start_values(course, 0),
            ..PlayerState::default()
        };
        let mut p = Self {
            course,
            report: course,
            slides,
            drawn: draw::drawn_by(course, 0),
            st,
            entered: false,
            slide_cache: SlideCache::default(),
            reach_buf: Vec::new(),
            preview_subset: None,
            preview_start_slide: None,
            preview_boundary_hit: false,
            reduced_motion: AtomicBool::new(false),
            learner_look: learner_look::LearnerLook::default(),
            actions_left: MAX_ACTIONS_PER_INPUT,
            actions_warned: false,
            events_left: MAX_EVENTS_PER_INPUT,
            events_warned: false,
            click_reached: false,
            input_by_learner: false,
            seeking_timeline: false,
            hover_restores: BTreeMap::new(),
            suppress_next_double_click: None,
            leaving: false,
            media_running: BTreeSet::new(),
            pending_seeks: Vec::new(),
            focus_request: None,
            player_button_replaced: false,
            graded_press: None,
            auto_advance_entry: None,
            auto_advance_waits: false,
            menu_requests: 0,
            rule_closed_question: false,
            reporting_quiz_submitted: false,
            background_level: 1.0,
        };
        p.refresh_slide_cache();
        p
    }

    /// Snapshot the validated play order for use with [`Player::resume_trusted`].
    #[must_use]
    pub fn play_plan(&self) -> PlayPlan {
        let mut by_ptr: std::collections::HashMap<*const Slide, SlideLoc> =
            std::collections::HashMap::new();
        for (si, scene) in self.course.scenes.iter().enumerate() {
            for (li, slide) in scene.slides.iter().enumerate() {
                by_ptr.insert(std::ptr::from_ref(slide), SlideLoc::Scene(si, li));
            }
        }
        for (bi, bank) in self.course.banks.iter().enumerate() {
            for (li, slide) in bank.slides.iter().enumerate() {
                by_ptr.insert(std::ptr::from_ref(slide), SlideLoc::Bank(bi, li));
            }
        }
        let slides = self
            .slides
            .iter()
            .filter_map(|slide| by_ptr.get(&std::ptr::from_ref(*slide)).copied())
            .collect();
        PlayPlan {
            draw_seed: self.st.draw_seed,
            drawn: self.drawn.clone(),
            slides,
            preview_subset: self.preview_subset.clone(),
            preview_start_slide: self.preview_start_slide.clone(),
        }
    }

    /// Restore a player from saved state (SCORM resume).
    ///
    /// # Errors
    /// Validation errors, or a state that does not fit this course.
    pub fn resume(course: &'c Course, state: PlayerState) -> Result<Self, Vec<Issue>> {
        Self::resume_with_subset(course, state, None, None)
    }

    fn resume_with_subset(
        course: &'c Course,
        state: PlayerState,
        subset: Option<&[String]>,
        preview_start_slide: Option<String>,
    ) -> Result<Self, Vec<Issue>> {
        let errors: Vec<Issue> = course
            .validate()
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .collect();
        if !errors.is_empty() {
            return Err(errors);
        }
        let mut slides = draw::play_order(course, state.draw_seed);
        let (preview_subset, preview_start_slide) = if let Some(ids) = subset {
            let filtered: Vec<&'c Slide> = draw::filter_subset(course, state.draw_seed, ids)
                .into_iter()
                .map(|(slide, _)| slide)
                .collect();
            if filtered.is_empty() {
                (None, None)
            } else {
                slides = filtered;
                (Some(ids.to_vec()), preview_start_slide)
            }
        } else {
            (None, None)
        };
        let drawn = draw::drawn_by(course, state.draw_seed);
        Self::finish_resume(
            course,
            slides,
            drawn,
            state,
            preview_subset,
            preview_start_slide,
        )
    }

    /// Restore a player from a state produced by this same validated course
    /// and [`PlayPlan`], skipping full course validation and draw expansion.
    ///
    /// Falls back to [`Player::resume`] if the draw seed changed (for example
    /// after `RetryQuiz`) or if the plan no longer matches `course`.
    ///
    /// # Errors
    /// Validation errors, or a state that does not fit this course.
    pub fn resume_trusted(
        course: &'c Course,
        state: PlayerState,
        plan: &PlayPlan,
    ) -> Result<Self, Vec<Issue>> {
        if plan.draw_seed != state.draw_seed {
            return Self::resume_with_subset(
                course,
                state,
                plan.preview_subset.as_deref(),
                plan.preview_start_slide.clone(),
            );
        }
        let mut slides: Vec<&'c Slide> = Vec::with_capacity(plan.slides.len());
        for loc in &plan.slides {
            let resolved = match *loc {
                SlideLoc::Scene(si, li) => course.scenes.get(si).and_then(|s| s.slides.get(li)),
                SlideLoc::Bank(bi, li) => course.banks.get(bi).and_then(|b| b.slides.get(li)),
            };
            let Some(slide) = resolved else {
                return Self::resume_with_subset(
                    course,
                    state,
                    plan.preview_subset.as_deref(),
                    plan.preview_start_slide.clone(),
                );
            };
            slides.push(slide);
        }
        Self::finish_resume(
            course,
            slides,
            plan.drawn.clone(),
            state,
            plan.preview_subset.clone(),
            plan.preview_start_slide.clone(),
        )
    }

    fn finish_resume(
        course: &'c Course,
        slides: Vec<&'c Slide>,
        drawn: draw::Drawn,
        state: PlayerState,
        preview_subset: Option<Vec<String>>,
        preview_start_slide: Option<String>,
    ) -> Result<Self, Vec<Issue>> {
        Self::refuse_unresolved_masters(course)?;
        if state.slide >= slides.len() {
            return Err(vec![Issue {
                severity: Severity::Error,
                path: "/slide".into(),
                message: "saved slide index is outside this course".into(),
                font: None,
                objects: Vec::new(),
            }]);
        }
        // Hosts rebuild a `Player` from its state every frame, so the learner's pause must
        // survive this. Suspend data never carries it, so a saved session still starts playing.
        let entered = state.started;
        let mut p = Self {
            course,
            report: course,
            slides,
            drawn,
            st: state,
            entered,
            slide_cache: SlideCache::default(),
            reach_buf: Vec::new(),
            preview_subset,
            preview_start_slide,
            preview_boundary_hit: false,
            reduced_motion: AtomicBool::new(false),
            learner_look: learner_look::LearnerLook::default(),
            actions_left: MAX_ACTIONS_PER_INPUT,
            actions_warned: false,
            events_left: MAX_EVENTS_PER_INPUT,
            events_warned: false,
            click_reached: false,
            input_by_learner: false,
            seeking_timeline: false,
            hover_restores: BTreeMap::new(),
            suppress_next_double_click: None,
            leaving: false,
            media_running: BTreeSet::new(),
            pending_seeks: Vec::new(),
            focus_request: None,
            player_button_replaced: false,
            graded_press: None,
            auto_advance_entry: None,
            auto_advance_waits: false,
            menu_requests: 0,
            rule_closed_question: false,
            reporting_quiz_submitted: false,
            background_level: 1.0,
        };
        // Saved states can list visible layers in a different order. Put them back
        // into `slide.layers` order (back to front), dropping nothing.
        let authored: Vec<String> = p
            .current_slide()
            .map(|slide| slide.layers.iter().map(|layer| layer.id.clone()).collect())
            .unwrap_or_default();
        p.st.visible_layers.sort_by_key(|id| {
            authored
                .iter()
                .position(|layer| layer == id)
                .unwrap_or(usize::MAX)
        });
        // Suspend data does not record which timelines finished. A slide the learner has
        // already left counts as completed, so it stays unlocked on a return visit.
        if p.st.timeline_completed.is_empty() {
            let current = p.slides.get(p.st.slide).map(|slide| slide.id.clone());
            // With a lightbox open the current slide is the box's; the slide under it has
            // not been left either.
            let base =
                p.st.lightbox
                    .as_ref()
                    .and_then(|lb| p.slides.get(lb.base_slide))
                    .map(|slide| slide.id.clone());
            let earlier: Vec<String> =
                p.st.visited
                    .iter()
                    .filter(|id| Some(*id) != current.as_ref() && Some(*id) != base.as_ref())
                    .cloned()
                    .collect();
            p.st.timeline_completed.extend(earlier);
        }
        // Progress saved without saying which quizzes were submitted: judge it now, before
        // play changes what it is judged from.
        if p.st.quiz_attempts != 0 {
            p.record_submissions();
        }
        if !p.st.started && p.st.reviewing_from.is_none() && !p.st.visited.is_empty() {
            if !p.st.suspend_has_tracking_flags
                && !p.st.suspend_imported
                && p.course.tracking.mode == coursecraft_course::TrackingMode::Any
            {
                if let Some(threshold) = p.slides_viewed_threshold()
                    && p.visited_play_slides() >= threshold
                {
                    p.st.slides_tracking_reported = true;
                }
                if p.course.tracking.variable.is_some() && p.tracking_variable_met() {
                    p.st.variable_tracking_reported = true;
                }
            }
            let reporting = p.course.reporting_quiz_set();
            if p.st.held_quiz.is_none()
                && p.quiz_was_submitted(reporting)
                && p.st.last_reported_quiz_status.is_none()
                && (p.course.tracking.mode != coursecraft_course::TrackingMode::All
                    || p.st.all_tracking_reported)
            {
                p.st.last_reported_quiz_status = Some(p.quiz_result(reporting).status);
            }
        }
        p.refresh_slide_cache();
        Ok(p)
    }

    /// Whether a restored learner has got anywhere: past the slide the course
    /// starts on, on to a second slide, or to an answer. False for a new player.
    #[must_use]
    pub fn has_progress(&self) -> bool {
        !self.st.visited.is_empty()
            && (self.st.visited.len() > 1
                || !self.st.answers.is_empty()
                || self.st.slide
                    != crate::draw::expanded_start(self.course, &self.slides, self.st.draw_seed))
    }

    fn slides_viewed_threshold_for_total(&self, total: usize) -> Option<usize> {
        if total == 0 {
            return None;
        }
        match self.course.tracking.slides_viewed? {
            coursecraft_course::SlidesViewedTracking::All => Some(total),
            coursecraft_course::SlidesViewedTracking::AtLeast { count } => {
                Some(usize::try_from(count).unwrap_or(usize::MAX).clamp(1, total))
            }
            coursecraft_course::SlidesViewedTracking::Percent { percent } => Some(
                total
                    .saturating_mul(usize::from(percent))
                    .div_ceil(100)
                    .clamp(1, total),
            ),
        }
    }

    pub(crate) fn slides_viewed_threshold(&self) -> Option<usize> {
        if self.preview_subset.is_some() {
            return None;
        }
        self.slides_viewed_threshold_for_total(self.slides.len())
    }

    fn is_valid_course_condition(cond: &coursecraft_course::Condition, depth: usize) -> bool {
        if depth > coursecraft_course::MAX_CONDITION_DEPTH {
            return false;
        }
        match cond {
            coursecraft_course::Condition::All(list) | coursecraft_course::Condition::Any(list) => {
                !list.is_empty()
                    && list
                        .iter()
                        .all(|item| Self::is_valid_course_condition(item, depth + 1))
            }
            coursecraft_course::Condition::Not(inner) => {
                Self::is_valid_course_condition(inner, depth + 1)
            }
            coursecraft_course::Condition::Compare {
                variable, value, ..
            } => {
                if coursecraft_course::timer_id_for_remaining_variable(variable).is_some() {
                    return false;
                }
                match value {
                    coursecraft_course::ValueSource::Constant(_) => true,
                    coursecraft_course::ValueSource::Variable { variable: rhs } => {
                        coursecraft_course::timer_id_for_remaining_variable(rhs).is_none()
                    }
                    coursecraft_course::ValueSource::Random { .. } => false,
                }
            }
            coursecraft_course::Condition::ObjectState { .. }
            | coursecraft_course::Condition::ObjectVisited { .. } => false,
        }
    }

    pub(crate) fn tracking_variable_met(&self) -> bool {
        if self.preview_subset.is_some() {
            return false;
        }
        let Some(cond) = &self.course.tracking.variable else {
            return false;
        };
        if !Self::is_valid_course_condition(cond, 1) {
            return false;
        }
        self.eval(cond, 1)
    }

    pub(crate) fn non_quiz_all_rules_met(&self) -> bool {
        if self.course.tracking.slides_viewed.is_some()
            && !self
                .slides_viewed_threshold()
                .is_some_and(|t| self.visited_play_slides() >= t)
        {
            return false;
        }
        if self.course.tracking.variable.is_some() && !self.tracking_variable_met() {
            return false;
        }
        true
    }

    /// Read-only status of each configured course-level completion rule.
    #[must_use]
    pub fn tracking_status(&self) -> TrackingRuleStatus {
        let (slides_viewed, slides_viewed_excluded) =
            if self.course.tracking.slides_viewed.is_some() {
                let visited = self.visited_play_slides();
                if self.preview_subset.is_some() {
                    let required = self
                        .slides_viewed_threshold_for_total(self.course.play_slide_count())
                        .unwrap_or(0);
                    (Some((visited, required, false)), true)
                } else {
                    let required = self.slides_viewed_threshold().unwrap_or(0);
                    let met = required > 0 && visited >= required;
                    (Some((visited, required, met)), false)
                }
            } else {
                (None, false)
            };
        let quiz = if self.course.tracking.quiz.is_some() {
            if let Some(held) = self.st.held_quiz {
                Some(QuizRuleStatus::Held(held.status))
            } else if let Some(status) = self.st.last_reported_quiz_status {
                Some(QuizRuleStatus::Reported(status))
            } else {
                Some(QuizRuleStatus::Pending)
            }
        } else {
            None
        };
        let variable = self
            .course
            .tracking
            .variable
            .is_some()
            .then(|| self.tracking_variable_met());
        TrackingRuleStatus {
            slides_viewed,
            slides_viewed_excluded,
            quiz,
            variable,
            mode: self.course.tracking.mode,
        }
    }

    pub(crate) fn visited_play_slides(&self) -> usize {
        self.slides
            .iter()
            .filter(|s| self.st.visited.contains(&s.id))
            .count()
    }

    #[must_use]
    pub fn state(&self) -> &PlayerState {
        &self.st
    }

    /// Whether the learner has opened `link` in this session.
    #[must_use]
    pub fn is_link_visited(&self, link: &Link) -> bool {
        self.st.visited_links.contains(link)
    }

    /// Monotonic counter bumped on every base slide entry (and restored when a
    /// lightbox closes onto its base slide).
    #[must_use]
    pub fn slide_entry_seq(&self) -> u64 {
        self.st.slide_entry_seq
    }

    /// Consume the player and return its owned [`PlayerState`].
    #[must_use]
    pub fn into_state(self) -> PlayerState {
        self.st
    }

    /// Shared by wake scheduling and motion updates. Borrow only the clock
    /// fields so motion can be updated in place while checking its owner.
    fn running_layer_clock(
        slide: &Slide,
        id: &str,
        player_paused: bool,
        visible: &[String],
        clocks: &BTreeMap<String, Clock>,
    ) -> Option<Clock> {
        if (player_paused && !slide.layer(id).is_some_and(|layer| layer.is_dialog()))
            || !visible.iter().any(|layer| layer == id)
        {
            return None;
        }
        clocks.get(id).copied().filter(|clock| !clock.paused)
    }

    /// Wall-clock milliseconds until the next time-driven change (animation
    /// frame, object/question appearance or disappearance, cue point,
    /// `timeline_reaches`, `timeline_ends`, running timer, motion path,
    /// watched clock built-in crossing, playing media, or seekbar update),
    /// preserving desktop semantics.
    #[must_use]
    pub fn next_wake_ms(&self) -> Option<u32> {
        self.next_wake_ms_with(WakeOptions::default())
    }

    /// Wall-clock milliseconds until the next time-driven change, tailored to
    /// host capabilities in `opts`.
    ///
    /// Returns `Some(0)` when smooth visual motion needs the next display
    /// frame immediately, `Some(ms)` (`ms >= 1`) when the host may sleep for
    /// `ms` milliseconds before waking, or `None` when nothing time-driven is
    /// pending and the host can stay idle until user input arrives.
    #[must_use]
    pub fn next_wake_ms_with(&self, opts: WakeOptions) -> Option<u32> {
        let course = self.next_course_wake_ms(opts);
        match self.background_level_wake_ms() {
            Some(level) => Some(course.map_or(level, |ms| ms.min(level))),
            None => course,
        }
    }

    /// [`Self::next_wake_ms_with`] for everything but the background audio's level.
    fn next_course_wake_ms(&self, opts: WakeOptions) -> Option<u32> {
        if !self.st.started
            || self.st.exited
            || (self.st.player_paused && !self.dialog_layer_open())
            || self.st.reviewing_from.is_some()
        {
            return None;
        }
        let slide = self.current_slide()?;
        let base_held = self.base_held_by_layer();
        let base_paused = self.st.base.paused || base_held;

        // a. Active motion paths and triggered emphasis on an unpaused, visible timeline
        //    need immediate frames.
        for obj_id in self
            .st
            .running_paths
            .keys()
            .chain(self.st.running_returns.keys())
            .chain(self.st.running_emphasis.keys())
        {
            let Some((_, layer_id)) = slide.object(obj_id) else {
                continue;
            };
            let is_paused = match layer_id {
                None => base_paused,
                Some(lid) => Self::running_layer_clock(
                    slide,
                    lid,
                    self.st.player_paused,
                    &self.st.visible_layers,
                    &self.st.layer_clocks,
                )
                .is_none(),
            };
            if !is_paused {
                return Some(0);
            }
        }

        let mut best: Option<u32> = None;
        let mut record_wall = |ms: u32| {
            best = Some(best.map_or(ms, |cur| cur.min(ms)));
        };

        // b. Playing media: visual media (Lottie / Video) and captioned audio need
        //    immediate frames; non-captioned audio polls periodically for end/trim.
        for (id, state) in &self.st.media_playback {
            if *state != MediaPlaybackState::Playing {
                continue;
            }
            let Some((obj, layer_id)) = slide.object(id) else {
                continue;
            };
            let visible =
                layer_id.is_none_or(|lid| self.st.visible_layers.iter().any(|vl| vl == lid));
            if !visible {
                continue;
            }
            if let Some(ms) = Self::media_object_wake_ms(&obj.kind, opts) {
                if ms == 0 {
                    return Some(0);
                }
                record_wall(ms);
            }
        }
        if self.st.background.playing {
            record_wall(100);
        }

        let speed_quarters = if self.course.player.show_speed && self.st.speed_quarters != 0 {
            self.st.speed_quarters
        } else {
            4
        };

        // The time shown for a quiz changes every second of real time.
        if let Some(ms) = self.quiz_clock_next_wake() {
            record_wall(ms);
        }

        // c. Running (or due-to-autostart) countdown timers whose owning timeline can advance.
        if let Some(ms) = self.timers_next_wake(slide, base_paused, speed_quarters) {
            if ms == 0 {
                return Some(0);
            }
            record_wall(ms);
        }

        // d. Base slide clock and visible layer clocks.
        let show_seekbar = self.course.player_for(slide).seekbar_available();
        let seek_target = self.seek_target();

        if !base_held {
            let base_has_seekbar = show_seekbar && matches!(seek_target, SeekTarget::Base);
            let masters = self.course.slide_masters(slide);
            if let Some(delta) = clock_next_wake(
                self.st.base,
                slide.duration_ms,
                &slide.objects,
                slide,
                &masters,
                &slide.cue_points,
                None,
                base_has_seekbar,
                self,
            ) {
                if delta == 0 {
                    return Some(0);
                }
                record_wall(scale_wake_delta_ms(delta, speed_quarters));
            }
        }

        for lid in &self.st.visible_layers {
            let (Some(layer), Some(&clock)) = (slide.layer(lid), self.st.layer_clocks.get(lid))
            else {
                continue;
            };
            if self.st.player_paused && !layer.is_dialog() {
                continue;
            }
            let layer_has_seekbar =
                show_seekbar && matches!(&seek_target, SeekTarget::Layer(target) if target == lid);
            if let Some(delta) = clock_next_wake(
                clock,
                layer.duration_ms,
                &layer.objects,
                slide,
                &[],
                &layer.cue_points,
                Some(lid.as_str()),
                layer_has_seekbar,
                self,
            ) {
                if delta == 0 {
                    return Some(0);
                }
                record_wall(scale_wake_delta_ms(delta, speed_quarters));
            }
        }

        // e. Watched clock built-ins (`Slide.ElapsedMs`, `*.TimeSpentMs`) fire on
        //    whole-second crossings; all four advance with `scale_tick`.
        if let Some(ms) = self.clock_builtins_next_wake(slide, base_paused, speed_quarters) {
            record_wall(ms);
        }

        best
    }

    fn clock_builtins_next_wake(
        &self,
        slide: &Slide,
        base_paused: bool,
        speed_quarters: u8,
    ) -> Option<u32> {
        if self.slide_cache.builtins.is_empty() {
            return None;
        }
        let mut best: Option<u32> = None;
        for &(builtin, _) in &self.slide_cache.builtins {
            if !builtin.is_clock() {
                continue;
            }
            let delta = match builtin {
                coursecraft_course::Builtin::SlideElapsedMs => {
                    if base_paused || self.st.base.ended || self.st.base.ms >= slide.duration_ms {
                        continue;
                    }
                    let rem_to_sec = 1000 - (self.st.base.ms % 1000);
                    rem_to_sec.min(slide.duration_ms - self.st.base.ms)
                }
                coursecraft_course::Builtin::CourseTimeSpentMs
                | coursecraft_course::Builtin::SceneTimeSpentMs
                | coursecraft_course::Builtin::SlideTimeSpentMs => {
                    if self.st.player_paused {
                        continue;
                    }
                    let cur_ms = self.clock_builtin_ms(builtin);
                    (1000 - (cur_ms % 1000)) as u32
                }
                _ => continue,
            };
            if delta == 0 {
                continue;
            }
            let wall = scale_wake_delta_ms(delta, speed_quarters);
            best = Some(best.map_or(wall, |cur| cur.min(wall)));
        }
        best
    }

    fn media_object_wake_ms(kind: &ObjectKind, opts: WakeOptions) -> Option<u32> {
        match kind {
            ObjectKind::Lottie { .. } => Some(if opts.lottie_handles_own_wake { 150 } else { 0 }),
            ObjectKind::Video {
                fade_in_ms,
                fade_out_ms,
                ..
            } => {
                if opts.video_painted_on_canvas {
                    Some(0)
                } else if *fade_in_ms > 0 || *fade_out_ms > 0 {
                    Some(16)
                } else {
                    Some(150)
                }
            }
            ObjectKind::Audio {
                captions,
                caption_tracks,
                fade_in_ms,
                fade_out_ms,
                ..
            } => {
                let has_fade = *fade_in_ms > 0 || *fade_out_ms > 0;
                if captions.is_some() || !caption_tracks.is_empty() {
                    if !opts.captions_on {
                        Some(0)
                    } else if has_fade {
                        Some(16)
                    } else {
                        Some(150)
                    }
                } else if has_fade {
                    Some(16)
                } else {
                    Some(50)
                }
            }
            _ => None,
        }
    }

    fn timers_next_wake(
        &self,
        slide: &Slide,
        base_paused: bool,
        speed_quarters: u8,
    ) -> Option<u32> {
        let mut best: Option<u32> = None;
        for (id, timer) in &self.st.timers {
            if timer.ended {
                continue;
            }
            let Some((obj, layer_id)) = slide.object(id) else {
                continue;
            };
            let owner_clock_ms = match layer_id {
                None => (!base_paused && !self.st.base.ended).then_some(self.st.base.ms),
                Some(lid) => Self::running_layer_clock(
                    slide,
                    lid,
                    self.st.player_paused,
                    &self.st.visible_layers,
                    &self.st.layer_clocks,
                )
                .filter(|c| !c.ended)
                .map(|c| c.ms),
            };
            let Some(clock_ms) = owner_clock_ms else {
                continue;
            };
            let autostart_due = timer.autostart_armed
                && matches!(
                    obj.kind,
                    ObjectKind::Timer {
                        autostart: true,
                        ..
                    }
                )
                && clock_ms >= obj.timing.start_ms;
            if !timer.running && !autostart_due {
                continue;
            }
            if timer.remaining_ms == 0 {
                return Some(0);
            }
            let wall = scale_wake_delta_ms(timer.remaining_ms.min(100), speed_quarters);
            best = Some(best.map_or(wall, |cur| cur.min(wall)));
        }
        best
    }

    /// Replace the learner name and date supplied by the host.
    ///
    /// Names are capped at [`MAX_HOST_NAME_CHARS`] characters and dates at
    /// [`MAX_HOST_DATE_CHARS`], cut on a character boundary.
    pub fn set_host_info(&mut self, info: HostInfo) {
        self.st.host = HostInfo {
            learner_name: info
                .learner_name
                .map(|name| name.chars().take(MAX_HOST_NAME_CHARS).collect()),
            date: info
                .date
                .map(|date| date.chars().take(MAX_HOST_DATE_CHARS).collect()),
        };
    }

    /// The learner name and date the host supplied, for a host that replaces the
    /// player and must hand them on.
    #[must_use]
    pub fn host_info(&self) -> &HostInfo {
        &self.st.host
    }

    /// Current fill-in text. Empty when the slide is not a fill-in question.
    #[must_use]
    pub fn text_entry(&self) -> &str {
        &self.st.text_entry
    }

    /// The marker whose label is open on the current slide, if any.
    #[must_use]
    pub fn marker_open(&self) -> Option<&str> {
        self.st.marker_open.as_deref()
    }

    /// The id of the zoomable picture shown enlarged, if one is open and still live.
    #[must_use]
    pub fn zoomed_object(&self) -> Option<&str> {
        let id = self.st.zoom.as_deref()?;
        self.zoom_target_ok(id).then_some(id)
    }

    /// The id of the video shown in a modal overlay window, if one is open and still live.
    #[must_use]
    pub fn video_window_object(&self) -> Option<&str> {
        let id = self.st.video_window.as_deref()?;
        self.video_window_target_ok(id).then_some(id)
    }

    /// The current scroll offset of a scrolling panel, in slide pixels.
    #[must_use]
    pub fn panel_offset(&self, object: &str) -> f32 {
        self.st.panel_offsets.get(object).copied().unwrap_or(0.0)
    }

    /// Whether a trigger of the current slide listens to the pointer on `object`.
    #[must_use]
    pub fn listens_for_pointer(&self, object: &str) -> bool {
        self.slide_cache.pointer_trigger_objects.contains(object)
    }

    /// Whether a lightbox is open. While it is, [`Player::current_slide`] is
    /// the slide inside the box.
    #[must_use]
    pub fn lightbox_open(&self) -> bool {
        self.st.lightbox.is_some()
    }

    /// Whether this player is running a partial preview subset of slides.
    #[must_use]
    pub fn is_partial_preview(&self) -> bool {
        self.preview_subset.is_some()
    }

    /// Returns and clears whether a navigation, jump, or course-end action hit
    /// the boundary of a partial preview subset.
    pub fn take_preview_boundary(&mut self) -> bool {
        std::mem::take(&mut self.preview_boundary_hit)
    }

    /// The slide inside the open lightbox, if any.
    #[must_use]
    pub fn lightbox_slide(&self) -> Option<&'c Slide> {
        let lb = self.st.lightbox.as_ref()?;
        self.slides.get(lb.slide).copied()
    }

    /// The id of the slide inside the open lightbox, if any.
    #[must_use]
    pub fn lightbox_slide_id(&self) -> Option<&str> {
        self.lightbox_slide().map(|slide| slide.id.as_str())
    }

    /// The slide underneath the open lightbox, if any.
    #[must_use]
    pub fn lightbox_base_slide(&self) -> Option<&'c Slide> {
        let lb = self.st.lightbox.as_ref()?;
        self.slides.get(lb.base_slide).copied()
    }

    /// Whether an object in a scrolling panel at least partly intersects its
    /// panel's viewport. Objects outside every panel are always visible.
    #[must_use]
    pub fn object_in_panel_viewport(&self, object: &str) -> bool {
        let Some(slide) = self.current_slide() else {
            return false;
        };
        let Some((obj, _)) = slide.object(object) else {
            return false;
        };
        let Some(panel_id) = obj.panel.as_deref() else {
            return true;
        };
        let Some((panel, _)) = slide.object(panel_id) else {
            return true;
        };
        let offset = self.panel_offset(panel_id);
        let frame = self.effective_object_frame(obj);
        let panel_frame = self.effective_object_frame(panel);
        let top = frame.y - offset;
        let bottom = top + frame.h;
        let panel_bottom = panel_frame.y + panel_frame.h;
        bottom > panel_frame.y && top < panel_bottom
    }

    /// Current sequence order (choice ids). Empty until a sequence slide is entered.
    #[must_use]
    pub fn sequence_order(&self) -> &[String] {
        &self.st.sequence
    }

    /// Display order of the current question's choice rows (choice ids).
    ///
    /// The authored order, except for a multiple choice, multiple response or
    /// true/false question with `shuffle` on: then the ids are shuffled once per
    /// learner session, seeded by the slide id and the session's draw seed, so
    /// the order holds across attempts, re-entry and resume. Empty when the
    /// current slide has no question.
    #[must_use]
    pub fn choice_order(&self) -> Vec<String> {
        let Some(slide) = self.current_slide() else {
            return Vec::new();
        };
        let Some(question) = &slide.question else {
            return Vec::new();
        };
        choice_order_for(&slide.id, question, self.st.draw_seed)
    }

    /// Shuffled right-hand pair ids for the current matching question, computed from the
    /// slide id and the attempt count. For a sequence with drop-downs, the places from
    /// first to last, each named by the item that belongs there. Empty for any other kind.
    #[must_use]
    pub fn matching_options(&self) -> Vec<String> {
        let Some(slide) = self.current_slide() else {
            return Vec::new();
        };
        let Some(question) = &slide.question else {
            return Vec::new();
        };
        let ids: Vec<String> = question.list_rows().iter().map(|p| p.id.clone()).collect();
        if question.kind != QuestionKind::Matching {
            // The places of a sequence with drop-downs are listed from first to last.
            return ids;
        }
        let attempt = self
            .st
            .answers
            .get(&slide.id)
            .map(|a| a.attempts)
            .unwrap_or(0);
        run::shuffled_ids(&ids, run::seed_for(&slide.id, attempt))
    }

    /// Chosen right pair id for a matching left, if the learner has picked one.
    #[must_use]
    pub fn match_for(&self, left: &str) -> Option<&str> {
        self.st.matches.get(left).map(String::as_str)
    }

    /// Word bank: the bank index in `blank`, if the learner has filled it.
    #[must_use]
    pub fn word_bank_fill(&self, blank: usize) -> Option<usize> {
        self.st.word_bank.get(blank).copied().flatten()
    }

    /// Word bank: the fills, one entry per blank (`None` = empty). Empty
    /// until a word bank slide is entered.
    #[must_use]
    pub fn word_bank_fills(&self) -> &[Option<usize>] {
        &self.st.word_bank
    }

    /// Word bank: the bank indices in display order for this attempt. Empty
    /// for any other kind; hosts fall back to the authored bank order.
    #[must_use]
    pub fn word_bank_order(&self) -> &[usize] {
        &self.st.word_bank_order
    }

    #[must_use]
    pub fn course(&self) -> &Course {
        self.course
    }

    /// The slides in play order, with every draw slide expanded.
    #[must_use]
    pub fn play_order(&self) -> &[&'c Slide] {
        &self.slides
    }

    /// The position of `id` in the expanded play order. A draw slide resolves
    /// to the position of its first drawn question. A bank slide that was not
    /// drawn, or any unknown id, has no position.
    #[must_use]
    pub fn slide_position(&self, id: &str) -> Option<usize> {
        self.slides.iter().position(|s| s.id == id).or_else(|| {
            self.slides
                .iter()
                .position(|s| self.drawn.get(&s.id).is_some_and(|draw| draw == id))
        })
    }

    /// Current slide. Valid after construction even before [`Input::Start`].
    #[must_use]
    pub fn current_slide(&self) -> Option<&'c Slide> {
        self.slides.get(self.st.slide).copied()
    }

    /// Whether answer review is currently showing.
    #[must_use]
    pub fn is_reviewing(&self) -> bool {
        self.st.reviewing_from.is_some()
    }

    /// The player settings in effect on the current slide: the course settings
    /// with the slide's `show_bar`, `show_nav`, `show_submit`, `show_seekbar`, `show_menu`,
    /// `swipe_prev` and `swipe_next` overrides applied. A question drawn from a bank takes its draw slide's
    /// overrides first, then its own. Every host and the runtime read this, never
    /// `course.player` directly, for those flags.
    #[must_use]
    pub fn effective_player(&self) -> coursecraft_course::PlayerSettings {
        let slide = self.current_slide();
        // A drawn question takes its draw slide's overrides first, then its own.
        let origin = slide
            .filter(|s| self.course.bank_slide(&s.id).is_some())
            .and_then(|s| self.drawn.get(&s.id))
            .and_then(|draw| self.course.slides().find(|s| s.id == *draw));
        let mut settings = match origin {
            Some(draw) => self.course.player.for_slide(Some(draw)).for_slide(slide),
            None => self.course.player.for_slide(slide),
        };
        // Submit belongs to a question: it takes the place of Previous / Next
        // until the question is locked, then hands it back.
        let Some(slide) = slide.filter(|s| s.question.is_some()) else {
            settings.show_submit = false;
            return settings;
        };
        if settings.show_submit {
            let own_nav = [Some(slide), origin]
                .into_iter()
                .flatten()
                .find_map(|s| s.player.as_ref().and_then(|overrides| overrides.show_nav));
            let locked = self.question_locked_on(slide);
            // The slide's own Submit button does the same work: one is enough while it is there.
            settings.show_submit = !locked && !self.own_submit_there(slide);
            settings.show_nav = own_nav == Some(true) || (locked && self.course.player.show_nav);
        }
        self.give_way_on(slide, &mut settings);
        settings
    }

    /// Whether the player bar's Submit button works right now: it is on the bar
    /// (see [`Player::effective_player`]) and nothing sits over the question, be
    /// it a dialog, a lightbox, a feedback layer or a layer that blocks clicks on
    /// the slide.
    #[must_use]
    pub fn can_submit(&self) -> bool {
        if !self.st.started
            || self.st.exited
            || self.st.lightbox.is_some()
            || self.dialog_layer_open()
            || self.base_clicks_prevented()
            || !self.effective_player().submit_available()
        {
            return false;
        }
        self.current_slide().is_some_and(|s| s.question.is_some()) && !self.feedback_layer_open()
    }

    /// Whether a feedback layer of the current question is open.
    pub(crate) fn feedback_layer_open(&self) -> bool {
        let Some(question) = self.current_slide().and_then(|s| s.question.as_ref()) else {
            return false;
        };
        let by_choice = question
            .choices
            .iter()
            .filter_map(|c| c.feedback_layer.as_ref())
            .chain(question.object_feedback.iter().map(|f| &f.layer));
        let mut feedback = [&question.correct_layer, &question.incorrect_layer]
            .into_iter()
            .flatten()
            .chain(by_choice)
            .chain(question.try_again_layer.iter());
        feedback.any(|layer| self.st.visible_layers.contains(layer))
    }

    /// Set the playback speed. Snaps to the nearest of 0.5, 0.75, 1, 1.25, 1.5
    /// and 2; NaN and infinity become 1. Ignored while `show_speed` is off.
    pub fn set_speed(&mut self, rate: f32) {
        if !self.course.player.show_speed {
            return;
        }
        let old_speed = f64::from(self.speed());
        let quarters: u8 = if rate.is_finite() {
            let mut best = 4u8;
            let mut best_gap = f32::MAX;
            for allowed in PLAYBACK_RATES {
                let gap = (allowed - rate).abs();
                if gap < best_gap {
                    best_gap = gap;
                    best = (allowed * 4.0).round() as u8;
                }
            }
            best
        } else {
            4
        };
        self.st.speed_quarters = if quarters == 4 { 0 } else { quarters };
        self.st.speed_carry = 0;
        let peak_speed = old_speed.max(f64::from(self.speed()));
        if let Some(slide_id) = self.current_slide().map(|s| s.id.clone())
            && let Some(progress) = self.st.video_watch_progress.get_mut(&slide_id)
        {
            for (id, state) in &self.st.media_playback {
                if *state == MediaPlaybackState::Playing
                    && let Some(entry) = progress.get_mut(id)
                {
                    entry.max_speed_since_report = entry.max_speed_since_report.max(peak_speed);
                }
            }
        }
    }

    /// The playback speed in effect (always 1 when `show_speed` is off).
    #[must_use]
    pub fn speed(&self) -> f32 {
        if !self.course.player.show_speed || self.st.speed_quarters == 0 {
            1.0
        } else {
            f32::from(self.st.speed_quarters) / 4.0
        }
    }

    /// Wall-clock milliseconds scaled by the speed, carrying the remainder.
    pub(crate) fn scale_tick(&mut self, ms: u32) -> u32 {
        let quarters = if self.course.player.show_speed && self.st.speed_quarters != 0 {
            u64::from(self.st.speed_quarters)
        } else {
            4
        };
        let total = u64::from(ms)
            .saturating_mul(quarters)
            .saturating_add(u64::from(self.st.speed_carry));
        self.st.speed_carry = (total % 4) as u8;
        u32::try_from(total / 4).unwrap_or(u32::MAX)
    }

    /// Record that the current slide's base timeline reached its end, if it did.
    pub(crate) fn note_timeline_completed(&mut self) {
        if let Some(slide) = self.slides.get(self.st.slide).copied()
            && self.st.started
            && self.st.base.ms >= slide.duration_ms
        {
            self.st.timeline_completed.insert(slide.id.clone());
        }
    }

    /// The rule that decides when Next unlocks on the current slide.
    #[must_use]
    pub fn next_rule(&self) -> NextRequirement {
        self.effective_player().next_requires
    }

    /// Why the Next button is locked right now, or `None` when it works.
    #[must_use]
    pub fn next_locked_reason(&self) -> Option<NextLockedReason> {
        let slide = self.current_slide()?;
        if !self.st.started || self.st.reviewing_from.is_some() {
            return None;
        }
        if self.quiz_attempts_over_on(slide) {
            return None;
        }
        if !self.lock_is_open(|rules| rules.next_when.as_ref()) {
            return Some(NextLockedReason::Condition);
        }
        match self.next_rule() {
            NextRequirement::Nothing => None,
            NextRequirement::TimelineEnds => {
                if self.st.timeline_completed.contains(&slide.id)
                    || self.st.base.ms >= slide.duration_ms
                {
                    None
                } else {
                    Some(NextLockedReason::TimelineEnds)
                }
            }
            NextRequirement::Variable { name } => {
                if self.value(&name) == Some(Value::Bool(true)) || self.question_over_on(slide) {
                    None
                } else {
                    Some(NextLockedReason::Variable)
                }
            }
            NextRequirement::VideosWatched => {
                if self.unwatched_guard_video(slide).is_some() {
                    Some(NextLockedReason::VideosWatched)
                } else {
                    None
                }
            }
        }
    }

    /// Whether the Next button works right now. False while the slide's "Next
    /// unlocks" rule is unmet or its `next_when` condition does not hold. Author
    /// navigation (jump actions) is never gated.
    #[must_use]
    pub fn can_next(&self) -> bool {
        self.next_locked_reason().is_none()
    }

    fn timeline_clock(&self, layer: Option<&str>) -> Clock {
        match layer {
            None => self.st.base,
            Some(lid) => self.st.layer_clocks.get(lid).copied().unwrap_or_default(),
        }
    }

    fn timeline_duration(&self, slide: &Slide, layer: Option<&str>) -> u32 {
        match layer {
            None => slide.duration_ms,
            Some(lid) => slide.layer(lid).map_or(0, |l| l.duration_ms),
        }
    }

    pub(crate) fn seek_target_in<'a>(slide: &Slide, visible: &[&'a str]) -> SeekTargetRef<'a> {
        if visible
            .iter()
            .any(|id| slide.layer(id).is_some_and(|l| l.is_dialog()))
        {
            return SeekTargetRef::Refused;
        }
        for id in visible.iter().rev() {
            let Some(layer) = slide.layer(id) else {
                continue;
            };
            match layer.allow_seek {
                coursecraft_course::SeekMode::No => return SeekTargetRef::Refused,
                coursecraft_course::SeekMode::Yes => return SeekTargetRef::Layer(id),
                coursecraft_course::SeekMode::Auto if layer.pause_base_timeline => {
                    return SeekTargetRef::Layer(id);
                }
                coursecraft_course::SeekMode::Auto => {}
            }
        }
        SeekTargetRef::Base
    }

    pub(crate) fn base_held_in(slide: &Slide, visible: &[&str]) -> bool {
        visible
            .iter()
            .any(|id| slide.layer(id).is_some_and(|l| l.pauses_base_timeline()))
    }

    fn can_seek_timeline_in(slide: &Slide, visible: &[&str], wanted: Option<&str>) -> bool {
        match (Self::seek_target_in(slide, visible), wanted) {
            (SeekTargetRef::Base, None) => !Self::base_held_in(slide, visible),
            (SeekTargetRef::Layer(id), Some(w)) => id == w,
            _ => false,
        }
    }

    fn layer_blocks_base_seeking(layer: &coursecraft_course::Layer) -> bool {
        layer.is_dialog()
            || layer.pause_base_timeline
            || layer.allow_seek != coursecraft_course::SeekMode::Auto
    }

    fn object_can_click_in(&self, slide: &Slide, visible: &[&str], object_id: &str) -> bool {
        let Some((obj, obj_layer)) = slide.object(object_id) else {
            return false;
        };
        if obj.editor_hidden {
            return false;
        }
        if matches!(
            self.object_state(&obj.id),
            Some("hidden") | Some("disabled")
        ) {
            return false;
        }
        if let Some(lid) = obj_layer
            && !visible.contains(&lid)
        {
            return false;
        }
        let active_dialog = visible
            .iter()
            .rev()
            .copied()
            .find(|lid| slide.layer(lid).is_some_and(|l| l.is_dialog()));
        if let Some(dialog_id) = active_dialog
            && obj_layer != Some(dialog_id)
        {
            return false;
        }
        if obj_layer.is_none()
            && visible.iter().any(|lid| {
                slide
                    .layer(lid)
                    .is_some_and(|l| l.hides_base_object(&obj.id) || l.prevents_base_clicks())
            })
        {
            return false;
        }
        let clock = self.timeline_clock(obj_layer);
        let duration = self.timeline_duration(slide, obj_layer);
        if obj
            .timing
            .end_ms
            .is_some_and(|end| end <= obj.timing.start_ms)
            || obj.timing.start_ms > duration
        {
            return false;
        }
        let end_ms = obj.timing.end_ms.unwrap_or(duration);
        let exited = obj.exit.is_some() && (clock.ms >= end_ms || clock.ms >= duration);
        let group_exited = slide
            .group_of_object(&obj.id)
            .is_some_and(|(g, gl)| run::group_finished_exit(slide, g, gl, clock.ms, duration));
        if obj.timing.end_ms.is_some_and(|end| clock.ms >= end) || exited || group_exited {
            return false;
        }
        if clock.ms < obj.timing.start_ms {
            let base_held = obj_layer.is_none() && Self::base_held_in(slide, visible);
            return !clock.paused && !clock.ended && !base_held;
        }
        true
    }

    fn trigger_hides_layer_in(
        &self,
        slide: &Slide,
        visible: &[&str],
        trigger: &coursecraft_course::Trigger,
        owner_layer: Option<&str>,
        target_layer_id: &str,
    ) -> bool {
        if trigger.disabled {
            return false;
        }
        let hides_target = matches!(
            &trigger.action,
            coursecraft_course::Action::HideLayer { layer: target }
                if target.as_deref() == Some(target_layer_id)
                    || (target.is_none() && owner_layer == Some(target_layer_id))
        );
        if !hides_target {
            return false;
        }
        if let Some(cond) = &trigger.condition
            && !self.eval(cond, 0)
        {
            return false;
        }
        matches!(
            &trigger.when,
            coursecraft_course::Event::Click { object }
                if self.object_can_click_in(slide, visible, object)
        )
    }

    fn trigger_shows_clear_layer_in<'t>(
        &self,
        slide: &Slide,
        visible: &[&str],
        trigger: &'t coursecraft_course::Trigger,
    ) -> Option<&'t str> {
        if trigger.disabled {
            return None;
        }
        let coursecraft_course::Action::ShowLayer {
            layer: other_id,
            others,
        } = &trigger.action
        else {
            return None;
        };
        if self.st.visible_layers.iter().any(|v| v == other_id) {
            return None;
        }
        let other = slide.layer(other_id)?;
        if !coursecraft_course::OtherLayers::hidden_by(*others, other)
            || Self::layer_blocks_base_seeking(other)
        {
            return None;
        }
        if let Some(cond) = &trigger.condition
            && !self.eval(cond, 0)
        {
            return None;
        }
        let coursecraft_course::Event::Click { object } = &trigger.when else {
            return None;
        };
        self.object_can_click_in(slide, visible, object)
            .then_some(other_id.as_str())
    }

    /// Whether the learner can get the seekbar back to `wanted` (the base slide
    /// when `None`, or a visible layer when `Some`) by peeling layers that can
    /// close now. At most one round per visible layer; no recursion.
    fn can_seek_back_to_timeline(&self, slide: &Slide, wanted: Option<&str>) -> bool {
        let seek_bar_ok = !self.seekbar_locked()
            && !self.is_reviewing()
            && self.effective_player().seekbar_available();
        if !seek_bar_ok {
            return false;
        }
        if let Some(target_lid) = wanted
            && !self.st.visible_layers.iter().any(|lid| lid == target_lid)
        {
            return false;
        }
        self.peel_layers_until(slide, wanted, |visible| {
            Self::can_seek_timeline_in(slide, visible, wanted)
        })
    }

    /// Whether a base video can still be started: it plays or starts by itself, an author
    /// trigger can start it, or the learner can click it once layers that can close now
    /// are out of the way.
    fn base_video_can_start(&self, slide: &Slide, obj: &coursecraft_course::Object) -> bool {
        if self.st.media_playback.get(&obj.id) == Some(&MediaPlaybackState::Playing)
            || matches!(
                obj.kind,
                ObjectKind::Video {
                    autoplay: true,
                    new_window: false,
                    ..
                }
            )
        {
            return true;
        }
        let shown: Vec<&str> = self.st.visible_layers.iter().map(String::as_str).collect();
        let starts_it = |t: &coursecraft_course::Trigger| {
            !t.disabled
                && matches!(
                    &t.action,
                    coursecraft_course::Action::PlayMedia { object }
                        | coursecraft_course::Action::ToggleMedia { object } if *object == obj.id
                )
                && match &t.when {
                    coursecraft_course::Event::Click { object } => {
                        self.object_can_click_in(slide, &shown, object)
                    }
                    _ => true,
                }
        };
        slide
            .triggers
            .iter()
            .chain(
                shown
                    .iter()
                    .filter_map(|lid| slide.layer(lid))
                    .flat_map(|l| l.triggers.iter()),
            )
            .any(starts_it)
            || self.peel_layers_until(slide, None, |visible| {
                !visible
                    .iter()
                    .any(|lid| slide.layer(lid).is_some_and(|l| l.prevents_base_clicks()))
            })
    }

    /// Take layers that can close now out of the visible ones, one a round, until `done`
    /// holds for what is left. `false` when nothing more can close.
    fn peel_layers_until(
        &self,
        slide: &Slide,
        wanted: Option<&str>,
        done: impl Fn(&[&str]) -> bool,
    ) -> bool {
        let mut visible: Vec<&str> = self.st.visible_layers.iter().map(String::as_str).collect();
        // One round per layer, and one more for a layer shown in place of the others.
        let max_rounds = visible.len().saturating_add(1);
        for _ in 0..=max_rounds {
            if done(&visible) {
                return true;
            }
            let peel_idx = visible.iter().position(|&lid| {
                if wanted == Some(lid) {
                    return false;
                }
                let Some(layer) = slide.layer(lid) else {
                    return false;
                };
                let clock = self.st.layer_clocks.get(lid).copied().unwrap_or_default();
                if layer.hide_when_timeline_ends && !clock.paused && !clock.ended {
                    return true;
                }
                slide
                    .triggers
                    .iter()
                    .any(|t| self.trigger_hides_layer_in(slide, &visible, t, None, lid))
                    || visible.iter().any(|&owner| {
                        slide.layer(owner).is_some_and(|ol| {
                            ol.triggers.iter().any(|t| {
                                self.trigger_hides_layer_in(slide, &visible, t, Some(owner), lid)
                            })
                        })
                    })
            });
            if let Some(idx) = peel_idx {
                visible.remove(idx);
                continue;
            }
            if wanted.is_none() {
                let shown_instead = slide
                    .triggers
                    .iter()
                    .chain(
                        visible
                            .iter()
                            .filter_map(|owner| slide.layer(owner))
                            .flat_map(|l| l.triggers.iter()),
                    )
                    .find_map(|t| self.trigger_shows_clear_layer_in(slide, &visible, t));
                if let Some(other) = shown_instead {
                    visible = vec![other];
                    continue;
                }
            }
            return false;
        }
        false
    }

    /// The first reachable, non-hidden, unwatched, non-failed `ObjectKind::Video`
    /// on the current slide's base layer or currently visible layers that holds Next.
    fn unwatched_guard_video(&self, slide: &'c Slide) -> Option<&'c coursecraft_course::Object> {
        let watched = self.st.videos_watched.get(&slide.id);
        let failed = self.st.video_guard_failed.get(&slide.id);
        let base_can_seek_back = self.can_seek_back_to_timeline(slide, None);
        let holds = |obj: &coursecraft_course::Object,
                     clock_ms: u32,
                     duration_ms: u32,
                     is_base: bool,
                     can_seek_back: bool| {
            if !matches!(obj.kind, ObjectKind::Video { .. }) {
                return false;
            }
            if obj.is_placeholder() || obj.editor_hidden {
                return false;
            }
            if watched.is_some_and(|set| set.contains(&obj.id))
                || failed.is_some_and(|set| set.contains(&obj.id))
            {
                return false;
            }
            if self.object_state(&obj.id) == Some("hidden") {
                return false;
            }
            // A video currently open in the modal video window is drawn and reachable.
            if self.st.video_window.as_deref() == Some(obj.id.as_str()) {
                return true;
            }
            // A base video hidden by a visible layer is not drawn or reachable.
            if is_base && self.base_object_hidden(&obj.id) {
                return false;
            }
            // A base video nobody can start any more never holds Next.
            if is_base && !self.base_video_can_start(slide, obj) {
                return false;
            }
            // Empty timing windows or windows starting past the timeline end never hold Next.
            if obj
                .timing
                .end_ms
                .is_some_and(|end| end <= obj.timing.start_ms)
                || obj.timing.start_ms > duration_ms
            {
                return false;
            }
            // A passed timing window or finished exit releases Next only when
            // the learner cannot seek back to the video.
            if !can_seek_back {
                if obj.timing.end_ms.is_some_and(|end| clock_ms >= end) {
                    return false;
                }
                let end_ms = obj.timing.end_ms.unwrap_or(duration_ms);
                if obj.exit.is_some() && (clock_ms >= end_ms || clock_ms >= duration_ms) {
                    return false;
                }
                if let Some((group, group_layer)) = slide.group_of_object(&obj.id)
                    && run::group_finished_exit(slide, group, group_layer, clock_ms, duration_ms)
                {
                    return false;
                }
            }
            true
        };
        let on_base = slide.objects.iter().find(|obj| {
            holds(
                obj,
                self.st.base.ms,
                slide.duration_ms,
                true,
                base_can_seek_back,
            )
        });
        if on_base.is_some() {
            return on_base;
        }
        for lid in &self.st.visible_layers {
            let Some(layer) = slide.layer(lid) else {
                continue;
            };
            let clock_ms = self.st.layer_clocks.get(lid).map_or(0, |c| c.ms);
            let layer_can_seek_back = self.can_seek_back_to_timeline(slide, Some(lid.as_str()));
            let on_layer = layer
                .objects
                .iter()
                .find(|obj| holds(obj, clock_ms, layer.duration_ms, false, layer_can_seek_back));
            if on_layer.is_some() {
                return on_layer;
            }
        }
        None
    }

    /// Whether a swipe to the next slide works right now: the course has
    /// started, has not exited and has no lightbox open (the states where
    /// `handle` refuses the input outright), swipe-next is on for the
    /// course and this slide, the Next button is available, and
    /// `can_next()` holds. While reviewing, only the swipe switch gates it,
    /// as with the button. Hosts use this to decide whether a detected swipe
    /// is worth sending; the runtime re-checks every gate on the input.
    #[must_use]
    pub fn can_swipe_next(&self) -> bool {
        if !self.st.started
            || self.st.exited
            || self.st.lightbox.is_some()
            || self.dialog_layer_open()
        {
            return false;
        }
        let settings = self.effective_player();
        if self.st.reviewing_from.is_some() {
            return settings.swipe_next;
        }
        settings.swipe_next_available() && self.can_next()
    }

    /// Whether a swipe to the previous slide works right now. See
    /// [`Player::can_swipe_next`]; [`Player::can_previous`] is its gate.
    #[must_use]
    pub fn can_swipe_previous(&self) -> bool {
        if !self.st.started
            || self.st.exited
            || self.st.lightbox.is_some()
            || self.dialog_layer_open()
        {
            return false;
        }
        let settings = self.effective_player();
        if self.st.reviewing_from.is_some() {
            return settings.swipe_prev;
        }
        settings.swipe_prev_available() && self.can_previous()
    }

    /// Whether the learner can open `slide` from the slide menu: by the access of an
    /// entry of the author's own menu that names it, else by the course's navigation
    /// mode. Author navigation (jump actions) is never gated.
    #[must_use]
    pub fn can_go_to(&self, slide: &str) -> bool {
        if self.st.reviewing_from.is_some() {
            return true;
        }
        self.menu_modes_of(slide)
            .into_iter()
            .any(|mode| self.menu_mode_opens(mode, slide))
    }

    /// What the learner submitted in the text box `object`, while answers are reviewed and a
    /// fill-in is typed there. Its variable may hold something else by then.
    #[must_use]
    pub fn reviewed_input_text(&self, object: &str) -> Option<&str> {
        let slide = self.current_slide()?;
        let question = slide.question.as_ref()?;
        (self.is_reviewing()
            && question.kind == QuestionKind::FillIn
            && question.input_object.as_deref() == Some(object)
            && self.st.review_answers.contains_key(&slide.id))
        .then_some(self.st.text_entry.as_str())
    }

    /// Whether the text box `object` is where a fill-in that is final is typed.
    #[must_use]
    pub fn input_locked(&self, object: &str) -> bool {
        self.question_locked()
            && self
                .current_slide()
                .and_then(|slide| slide.question.as_ref())
                .is_some_and(|q| {
                    q.kind == QuestionKind::FillIn && q.input_object.as_deref() == Some(object)
                })
    }

    /// Whether the current slide's question takes no more answers: it is answered, out of
    /// attempts, out of time, or its quiz can not be taken again.
    #[must_use]
    pub fn question_locked(&self) -> bool {
        self.current_slide()
            .is_some_and(|slide| self.question_locked_on(slide))
    }

    pub(crate) fn question_locked_on(&self, slide: &Slide) -> bool {
        if self.st.reviewing_from.is_some() && slide.question.is_some() {
            return true;
        }
        if self.quiz_time_over_on(slide)
            || self.question_time_over_on(slide)
            || self.quiz_attempts_over_on(slide)
        {
            return true;
        }
        let (Some(q), Some(a)) = (&slide.question, self.st.answers.get(&slide.id)) else {
            return false;
        };
        a.correct || (q.attempts != 0 && a.attempts >= q.attempts)
    }

    /// If `object_id` belongs to an interactive group on the current slide,
    /// returns that group's id.
    #[must_use]
    pub fn interactive_group_of(&self, object_id: &str) -> Option<&'c str> {
        let slide = self.current_slide()?;
        slide
            .interactive_group_of_object(object_id)
            .map(|(g, _)| g.id.as_str())
    }

    /// Whether `id` names an interactive group on the current slide.
    #[must_use]
    pub fn is_interactive_group(&self, id: &str) -> bool {
        self.current_slide()
            .is_some_and(|slide| slide.interactive_group(id).is_some())
    }

    /// Member objects of `group_id` on the current slide.
    #[must_use]
    pub fn group_members(&self, group_id: &str) -> Vec<&'c coursecraft_course::Object> {
        self.current_slide()
            .map(|slide| slide.group_members(group_id))
            .unwrap_or_default()
    }

    pub(crate) fn invalidate_hover_restore(&mut self, target: &str) {
        self.hover_restores.retain(|_, entries| {
            entries.retain(|entry| entry.target != target);
            !entries.is_empty()
        });
    }

    /// Whether `object` is an answer picked on the slide and shows it by its own `selected`
    /// state. A state a trigger gave it (`stored`), such as `hidden`, stays.
    fn is_picked_on_slide(&self, slide: &Slide, object: &str, stored: Option<&String>) -> bool {
        let Some(question) = slide.question.as_ref().filter(|q| q.pick_on_slide) else {
            return false;
        };
        question
            .choice_of_object(object)
            .is_some_and(|choice| self.st.selected.contains(&choice.id))
            && slide.object(object).is_some_and(|(object, _)| {
                object.has_state("selected")
                    && stored.is_none_or(|state| state.as_str() == object.start_state())
            })
    }

    #[must_use]
    pub fn object_state(&self, object: &str) -> Option<&str> {
        let slide = self.current_slide()?;
        let states = self.st.object_states.get(&slide.id)?;
        if self.is_picked_on_slide(slide, object, states.get(object)) {
            return Some("selected");
        }
        if let Some((group, _)) = slide
            .interactive_group(object)
            .or_else(|| slide.interactive_group_of_object(object))
        {
            return states
                .get(&group.id)
                .map(String::as_str)
                .or(Some(slide.group_start_state(group)));
        }
        states.get(object).map(String::as_str)
    }

    #[must_use]
    pub fn variable(&self, name: &str) -> Option<&Value> {
        self.st.variables.get(name)
    }

    pub(crate) fn score_points_and_max(&self) -> (u64, u64) {
        self.points_and_max(&self.slides)
    }

    /// The points earned on the questions of `slides` and the most they give. A wrong
    /// answer that earned nothing takes its question's penalty off, and the total never
    /// goes below zero.
    pub(crate) fn points_and_max(&self, slides: &[&Slide]) -> (u64, u64) {
        let mut raw: u64 = 0;
        let mut off: u64 = 0;
        let mut max: u64 = 0;
        for s in slides {
            if let Some(q) = s.question.as_ref().filter(|q| !q.practice) {
                max += u64::from(q.max_points());
                if let Some(answer) = self.st.answers.get(&s.id) {
                    raw += u64::from(answer.points);
                    if !answer.correct && answer.points == 0 {
                        off += u64::from(q.penalty);
                    }
                }
            }
        }
        (raw.saturating_sub(off), max)
    }

    /// `(correct, total)` over graded questions in play order: every
    /// non-practice, non-survey question counts once, correct when its
    /// recorded answer is correct. Practice and survey questions are not
    /// graded, so they never enter the fallback share in
    /// [`Self::score_percent`] (BH-B5). Bank questions not drawn into play
    /// order do not count, matching [`Self::score_points_and_max`].
    pub(crate) fn graded_correct_and_total(&self, slides: &[&Slide]) -> (u64, u64) {
        let mut correct: u64 = 0;
        let mut total: u64 = 0;
        for slide in slides {
            if slide
                .question
                .as_ref()
                .is_some_and(|q| !q.practice && !q.is_survey())
            {
                total += 1;
                if self
                    .st
                    .answers
                    .get(&slide.id)
                    .is_some_and(|answer| answer.correct)
                {
                    correct += 1;
                }
            }
        }
        (correct, total)
    }

    /// Read a variable value, resolving built-in variables or user variables.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<Value> {
        if let Some(b) = coursecraft_course::Builtin::from_name(name) {
            return Some(self.builtin_value(b));
        }
        if let Some(id) = coursecraft_course::timer_id_for_remaining_variable(name) {
            return self
                .timer_remaining_seconds(id)
                .map(|s| Value::Number(s as f64));
        }
        self.st.variables.get(name).cloned()
    }

    /// Whole seconds remaining on timer `object`, rounded up. `None` when the
    /// object is not a timer on the current slide.
    #[must_use]
    pub fn timer_remaining_seconds(&self, object: &str) -> Option<u64> {
        let slide = self.current_slide()?;
        let (obj, _) = slide.object(object)?;
        let ObjectKind::Timer { duration_ms, .. } = obj.kind else {
            return None;
        };
        let remaining = self
            .st
            .timers
            .get(object)
            .map_or(duration_ms, |t| t.remaining_ms);
        Some(coursecraft_course::timer_remaining_seconds(remaining))
    }

    /// Milliseconds remaining on timer `object`. `None` when the object is not
    /// a timer on the current slide; before the slide is entered the full
    /// duration is reported.
    #[must_use]
    pub fn timer_remaining_ms(&self, object: &str) -> Option<u32> {
        let slide = self.current_slide()?;
        let (obj, _) = slide.object(object)?;
        let ObjectKind::Timer { duration_ms, .. } = obj.kind else {
            return None;
        };
        Some(
            self.st
                .timers
                .get(object)
                .map_or(duration_ms, |t| t.remaining_ms),
        )
    }

    /// Whether timer `object` is currently counting down.
    #[must_use]
    pub fn timer_running(&self, object: &str) -> bool {
        self.st.timers.get(object).is_some_and(|t| t.running)
    }

    /// Whether timer `object` reached zero since its last reset.
    #[must_use]
    pub fn timer_ended(&self, object: &str) -> bool {
        self.st.timers.get(object).is_some_and(|t| t.ended)
    }

    /// Replaces `%Name%` with the current value of the referenced user or built-in variable,
    /// formatted when the reference carries a number format (`%Name:0.00%`).
    #[must_use]
    pub fn display_text(&self, text: &str) -> String {
        const MAX_LEN: usize = 65536;
        let mut out = String::with_capacity(text.len().min(MAX_LEN));
        let mut i = 0;
        let bytes = text.as_bytes();

        while i < bytes.len() {
            if out.len() >= MAX_LEN {
                break;
            }
            if bytes.get(i) == Some(&b'%') {
                if bytes.get(i + 1) == Some(&b'%') {
                    if !push_str_capped(&mut out, "%", MAX_LEN) {
                        break;
                    }
                    i += 2;
                    continue;
                }

                if let Some((name, format, next)) =
                    coursecraft_course::parse_formatted_reference_at(text, i)
                    && let Some(val) = self.value(name)
                {
                    let blank = matches!(val, Value::Number(n) if n == 0.0)
                        && self
                            .course
                            .variable(name)
                            .is_some_and(|v| v.empty_when_zero);
                    let formatted = if blank {
                        String::new()
                    } else {
                        format
                            .and_then(|format| number_format::format_number(&val, format))
                            .unwrap_or_else(|| format_display_value(&val))
                    };
                    if !push_str_capped(&mut out, &formatted, MAX_LEN) {
                        break;
                    }
                    i = next;
                    continue;
                }

                if !push_str_capped(&mut out, "%", MAX_LEN) {
                    break;
                }
                i += 1;
            } else {
                let start = i;
                i += 1;
                while i < bytes.len() && bytes.get(i) != Some(&b'%') {
                    i += 1;
                }
                if text
                    .get(start..i)
                    .is_some_and(|slice| !push_str_capped(&mut out, slice, MAX_LEN))
                {
                    break;
                }
            }
        }

        out
    }

    #[must_use]
    pub fn media_state(&self, object: &str) -> Option<MediaPlaybackState> {
        self.st.media_playback.get(object).copied()
    }

    /// Elapsed playback position of a Lottie object, in milliseconds.
    ///
    /// `None` before it has ever played or after a stop. A paused animation keeps
    /// its position, and a finished one keeps the position where it stopped so
    /// the renderer can hold its last frame.
    #[must_use]
    pub fn media_clock_ms(&self, object: &str) -> Option<u64> {
        self.st.media_clocks.get(object).copied()
    }

    #[must_use]
    pub fn is_media_playing(&self, object: &str) -> bool {
        if object == coursecraft_course::BACKGROUND_AUDIO_ID {
            return self.st.background.playing;
        }
        matches!(
            self.st.media_playback.get(object),
            Some(MediaPlaybackState::Playing)
        )
    }

    /// Whether `object` is currently muted via its per-video control bar.
    #[must_use]
    pub fn is_video_muted(&self, object: &str) -> bool {
        self.st.muted_videos.contains(object)
    }

    #[must_use]
    pub fn is_media_paused(&self, object: &str) -> bool {
        matches!(
            self.st.media_playback.get(object),
            Some(
                MediaPlaybackState::Paused
                    | MediaPlaybackState::PausedByTimeline
                    | MediaPlaybackState::PausedByPlayer
                    | MediaPlaybackState::PausedByVideoWindow
                    | MediaPlaybackState::PausedAtCue
            )
        )
    }

    /// Whether the learner's pause flag is set.
    #[must_use]
    pub fn player_paused(&self) -> bool {
        self.st.player_paused
    }

    /// Current slide base clock in milliseconds.
    #[must_use]
    pub fn slide_elapsed_ms(&self) -> u32 {
        self.st.base.ms
    }

    /// Current slide duration in milliseconds.
    #[must_use]
    pub fn slide_duration_ms(&self) -> u32 {
        self.current_slide().map_or(0, |slide| slide.duration_ms)
    }

    /// Whether `player.seekbar` keeps the learner from seeking right now.
    #[must_use]
    pub fn seekbar_locked(&self) -> bool {
        match self.course.player.seekbar {
            SeekbarBehaviour::Free => false,
            SeekbarBehaviour::Locked => true,
            SeekbarBehaviour::UntilTimelineEnds => self.current_slide().is_some_and(|slide| {
                !self.st.timeline_completed.contains(&slide.id)
                    && self.st.base.ms < slide.duration_ms
            }),
        }
    }

    /// Whether a seek is allowed right now.
    #[must_use]
    pub fn seek_allowed(&self) -> bool {
        self.current_slide().is_some()
            && !self.is_reviewing()
            && !self.seekbar_locked()
            && match self.seek_target() {
                SeekTarget::Base => !self.base_held_by_layer(),
                SeekTarget::Layer(_) => true,
                SeekTarget::Refused => false,
            }
    }

    /// Read-only clock state for the player's seek bar.
    #[must_use]
    pub fn seek_info(&self) -> SeekInfo {
        let paused = self.st.player_paused;
        let Some(slide) = self.current_slide() else {
            return SeekInfo {
                elapsed_ms: 0,
                duration_ms: 0,
                paused,
                seek_allowed: false,
            };
        };
        // Review shows frozen slides: the clocks do not move, so neither can a seek.
        let unlocked = !self.seekbar_locked() && !self.is_reviewing();
        match self.seek_target() {
            SeekTarget::Layer(id) => {
                let elapsed_ms = self.st.layer_clocks.get(&id).map_or(0, |c| c.ms);
                let duration_ms = slide.layer(&id).map_or(0, |layer| layer.duration_ms);
                SeekInfo {
                    elapsed_ms,
                    duration_ms,
                    paused,
                    seek_allowed: unlocked,
                }
            }
            SeekTarget::Base => SeekInfo {
                elapsed_ms: self.st.base.ms,
                duration_ms: slide.duration_ms,
                paused,
                seek_allowed: unlocked && !self.base_held_by_layer(),
            },
            SeekTarget::Refused => SeekInfo {
                elapsed_ms: self.st.base.ms,
                duration_ms: slide.duration_ms,
                paused,
                seek_allowed: false,
            },
        }
    }

    /// Whether a visible layer hides the base layer's objects.
    #[must_use]
    pub fn base_objects_hidden(&self) -> bool {
        let Some(slide) = self.current_slide() else {
            return false;
        };
        self.st
            .visible_layers
            .iter()
            .any(|id| slide.layer(id).is_some_and(|layer| layer.hide_base_objects))
    }

    /// Whether any visible layer hides the base-slide object `object_id`
    /// (either via `hide_base_objects` or its `hidden_base_objects` list).
    /// Lists from multiple visible layers add up; unknown ids are ignored.
    #[must_use]
    pub fn base_object_hidden(&self, object_id: &str) -> bool {
        let Some(slide) = self.current_slide() else {
            return false;
        };
        if !slide.objects.iter().any(|o| o.id == object_id) {
            return false;
        }
        self.st.visible_layers.iter().any(|id| {
            slide
                .layer(id)
                .is_some_and(|layer| layer.hides_base_object(object_id))
        })
    }

    /// Whether a visible layer with `prevent_base_clicks` blocks the base layer's
    /// clicks, inputs, question controls and drags.
    #[must_use]
    pub fn base_clicks_prevented(&self) -> bool {
        self.current_slide()
            .is_some_and(|slide| self.base_clicks_prevented_on(slide))
    }

    /// The topmost visible dialog layer on the current slide, if any.
    #[must_use]
    pub fn active_dialog_layer(&self) -> Option<&'c coursecraft_course::Layer> {
        let slide = self.current_slide()?;
        self.st
            .visible_layers
            .iter()
            .rev()
            .filter_map(|id| slide.layer(id))
            .find(|layer| layer.is_dialog())
    }

    /// The id of the topmost visible dialog layer on the current slide, if any.
    #[must_use]
    pub fn active_dialog_layer_id(&self) -> Option<&str> {
        self.active_dialog_layer().map(|layer| layer.id.as_str())
    }

    /// Object whose click showed the active dialog, if opened by a click.
    #[must_use]
    pub fn dialog_click_opener(&self) -> Option<&str> {
        let (layer, object) = self.st.dialog_click.as_ref()?;
        (self.active_dialog_layer_id() == Some(layer.as_str())).then_some(object)
    }

    /// Whether a dialog layer is visible on the current slide.
    #[must_use]
    pub fn dialog_layer_open(&self) -> bool {
        self.active_dialog_layer().is_some()
    }

    /// Whether any enabled trigger on the current slide or its layers listens
    /// for [`Event::DoubleClick`].
    #[must_use]
    pub fn has_double_click_triggers(&self) -> bool {
        self.slide_cache.has_double_click_triggers
    }

    /// Whether any enabled trigger on the current slide or its layers listens
    /// for [`Event::ClickOutside`].
    #[must_use]
    pub fn has_click_outside_triggers(&self) -> bool {
        self.slide_cache.has_click_outside_triggers
    }

    /// Whether pointer and object interaction targeting `layer_id` (`None` is
    /// the base layer) is blocked right now. An open dialog layer owns
    /// modality, blocking the base and every other visible layer; otherwise
    /// only `prevent_base_clicks` can block the base.
    #[must_use]
    pub fn layer_input_blocked(&self, layer_id: Option<&str>) -> bool {
        if let Some(dialog) = self.active_dialog_layer() {
            return layer_id != Some(dialog.id.as_str());
        }
        layer_id.is_none() && self.base_clicks_prevented()
    }

    /// Where motion paths put `obj`: the running path's pose, else the offset and rotation the
    /// last finished path left (none when no path has run).
    #[must_use]
    pub fn motion_pose(&self, obj: &coursecraft_course::Object) -> PathPose {
        if let Some(running) = self.st.running_paths.get(&obj.id) {
            return sample_motion_pose(
                &running.path,
                running.elapsed_ms,
                running.from,
                running.from_rotation,
                self.effective_object_frame(obj),
            );
        }
        if let Some(ret) = self.st.running_returns.get(&obj.id) {
            return sample_return_pose(
                ret.from,
                ret.from_rotation,
                ret.elapsed_ms,
                ret.duration_ms,
                ret.easing,
            );
        }
        PathPose {
            offset: self
                .st
                .object_offsets
                .get(&obj.id)
                .copied()
                .unwrap_or((0.0, 0.0)),
            rotation_deg: self
                .st
                .object_rotations
                .get(&obj.id)
                .copied()
                .unwrap_or(0.0),
        }
    }

    /// Where a learner who asked for less motion sees `obj`: a running path or glide shows its
    /// end from the start. [`Player::motion_pose`] stays what the runtime works with.
    #[must_use]
    pub fn still_motion_pose(&self, obj: &coursecraft_course::Object) -> PathPose {
        if let Some(running) = self.st.running_paths.get(&obj.id) {
            return animation::resting_pose(
                &running.path,
                running.from,
                running.from_rotation,
                self.effective_object_frame(obj),
            );
        }
        if self.st.running_returns.contains_key(&obj.id) {
            return PathPose {
                offset: (0.0, 0.0),
                rotation_deg: 0.0,
            };
        }
        self.motion_pose(obj)
    }

    /// Sample the visual transform, opacity and clip for `object_id` at the current clock.
    ///
    /// Combines entrance/exit animation with any active or resting motion path offset.
    /// Returns `None` if the object is off-screen (before `start_ms`, after `end_ms`,
    /// after an exit animation completes, or on a hidden layer).
    #[must_use]
    pub fn sample_object(&self, object_id: &str) -> Option<ObjectSample> {
        self.sample_object_as(object_id, self.reduced_motion())
    }

    fn sample_object_as(&self, object_id: &str, reduced: bool) -> Option<ObjectSample> {
        let slide = self.current_slide()?;
        let (obj, layer_id) = slide.object(object_id)?;

        let (clock_ms, duration_ms) = match layer_id {
            None => {
                if self.base_object_hidden(&obj.id) {
                    return None;
                }
                (self.st.base.ms, slide.duration_ms)
            }
            Some(l) => {
                if !self.st.visible_layers.iter().any(|vl| vl == l) {
                    return None;
                }
                let c = self.st.layer_clocks.get(l)?;
                let layer = slide.layer(l)?;
                (c.ms, layer.duration_ms)
            }
        };

        if slide
            .group_of_object(&obj.id)
            .is_some_and(|(group, group_layer)| {
                crate::run::group_finished_exit(slide, group, group_layer, clock_ms, duration_ms)
            })
        {
            return None;
        }

        let effective_frame = self.effective_object_frame(obj);
        let anim_sample = sample_timed_part(
            obj,
            effective_frame,
            clock_ms,
            duration_ms,
            self.course.slide_size,
            (0, 1),
            reduced,
        )?;

        let motion = if reduced {
            self.still_motion_pose(obj)
        } else {
            self.motion_pose(obj)
        };
        let motion_offset = motion.offset;

        let drag_pos = self
            .st
            .object_positions
            .get(object_id)
            .copied()
            .unwrap_or((0.0, 0.0));

        let moved = ObjectSample {
            offset: (
                anim_sample.offset.0 + motion_offset.0 + drag_pos.0,
                anim_sample.offset.1 + motion_offset.1 + drag_pos.1,
            ),
            rotation_deg: anim_sample.rotation_deg + motion.rotation_deg,
            ..anim_sample
        };
        Some(match self.running_emphasis_as(obj, reduced) {
            Some(over) => moved.then(&over),
            None => moved,
        })
    }

    /// The sample of the emphasis an `emphasize` action is playing on `obj`, if any,
    /// under the learner's motion preference (see Animations in the trigger spec).
    #[must_use]
    pub fn running_emphasis_sample(
        &self,
        obj: &coursecraft_course::Object,
    ) -> Option<ObjectSample> {
        self.running_emphasis_as(obj, self.reduced_motion())
    }

    fn running_emphasis_as(
        &self,
        obj: &coursecraft_course::Object,
        reduced: bool,
    ) -> Option<ObjectSample> {
        let running = self.st.running_emphasis.get(&obj.id)?;
        let e = &running.emphasis;
        let dur = e.duration_ms.max(1);
        let end = if reduced {
            if !effects::emphasis_is_motion_free(&e.effect.id) {
                return None;
            }
            dur
        } else {
            dur.saturating_mul(u32::from(e.repeat.max(1)))
        };
        if running.elapsed_ms >= end {
            return None;
        }
        let into_pass = running.elapsed_ms % dur;
        let raw = into_pass as f32 / dur as f32;
        Some(effects::sample_emphasis_eased(
            &e.effect,
            raw,
            ease(e.easing, raw),
            self.effective_object_frame(obj),
        ))
    }

    /// Sample spotlight `object_id` at the current clock: its veil and one hole per shown
    /// target (or its own shape when standalone), following each target's sample.
    ///
    /// `None` when `object_id` is not a spotlight or the spotlight is not on screen (the
    /// rules of [`Self::sample_object`], plus the `hidden` state). Semantics:
    /// `docs/spec/triggers.md` › Spotlight.
    #[must_use]
    pub fn sample_spotlight(&self, object_id: &str) -> Option<SpotlightSample> {
        self.spotlight_sample(object_id)
    }

    /// Sample a group's own entrance, exit, and emphasis animations at the
    /// current slide or layer clock.
    ///
    /// Returns `None` if the group is unknown, has no members, is on a hidden
    /// layer, or is outside its timing window / after its exit completes.
    #[must_use]
    pub fn sample_group(&self, group_id: &str) -> Option<ObjectSample> {
        let slide = self.current_slide()?;
        let (group, layer_id) = slide.group(group_id)?;
        let (clock_ms, duration_ms) = match layer_id {
            None => {
                if self.base_objects_hidden()
                    || slide
                        .group_members(group_id)
                        .into_iter()
                        .all(|m| self.base_object_hidden(&m.id))
                {
                    return None;
                }
                (self.st.base.ms, slide.duration_ms)
            }
            Some(l) => {
                if !self.st.visible_layers.iter().any(|vl| vl == l) {
                    return None;
                }
                let c = self.st.layer_clocks.get(l)?;
                let layer = slide.layer(l)?;
                (c.ms, layer.duration_ms)
            }
        };
        let timing = slide.group_timing(group_id, layer_id)?;
        let frame = slide.group_frame(group_id, layer_id)?;
        sample_group_animation_reduced(
            group,
            timing,
            frame,
            clock_ms,
            duration_ms,
            self.course.slide_size,
            self.reduced_motion(),
        )
    }

    /// Sample the current slide question's entrance on the base timeline, over its
    /// `frame` (the whole slide when it has none). `None` while the answer rows
    /// are not on screen: before `timing.start_ms`, after `timing.end_ms`, or while
    /// a layer hides base objects.
    #[must_use]
    pub fn sample_question(&self) -> Option<ObjectSample> {
        let slide = self.current_slide()?;
        let question = slide.question.as_ref()?;
        if self.base_objects_hidden() {
            return None;
        }
        let size = self.course.slide_size;
        let frame = question.frame.unwrap_or(coursecraft_course::Rect {
            x: 0.0,
            y: 0.0,
            w: size.w as f32,
            h: size.h as f32,
        });
        sample_timed_anim_fields(
            question.timing,
            frame,
            question.entrance.as_ref(),
            None,
            &[],
            self.st.base.ms,
            slide.duration_ms,
            size,
            (0, 1),
            self.reduced_motion(),
        )
    }

    /// The master (a layout, else its parent) and object `object_id` that draw under `slide`:
    /// none when the slide hides master graphics. A layout's object wins an id both have;
    /// placeholders never play, so they never shadow a playing object of the same id.
    fn find_master_object(
        &self,
        slide: &Slide,
        object_id: &str,
    ) -> Option<(&'c Slide, &'c coursecraft_course::Object)> {
        let course: &'c Course = self.course;
        course.slide_masters(slide).into_iter().rev().find_map(|m| {
            m.objects
                .iter()
                .find(|o| o.id == object_id && !o.is_placeholder())
                .map(|o| (m, o))
        })
    }

    /// Sample a slide master object's entrance, exit, and emphasis animations
    /// on the current slide's base timeline.
    ///
    /// Returns `None` if the current slide has no master, the object is unknown,
    /// or the object is outside its timing window / after its exit completes.
    /// Master objects stay visible even when a layer sets `hide_base_objects`.
    #[must_use]
    pub fn sample_master_object(&self, object_id: &str) -> Option<ObjectSample> {
        let slide = self.current_slide()?;
        let (master, obj) = self.find_master_object(slide, object_id)?;
        // A placeholder never plays on a slide: it is an authoring hint only.
        if obj.is_placeholder() {
            return None;
        }
        if master
            .group_of_object(&obj.id)
            .is_some_and(|(group, group_layer)| {
                crate::run::group_finished_exit(
                    master,
                    group,
                    group_layer,
                    self.st.base.ms,
                    slide.duration_ms,
                )
            })
        {
            return None;
        }
        sample_timed_animation_reduced(
            obj,
            self.st.base.ms,
            slide.duration_ms,
            self.course.slide_size,
            self.reduced_motion(),
        )
    }

    /// [`Self::sample_master_object`] for each of `parts` parts of a master
    /// object's text (see [`sample_timed_parts`]).
    #[must_use]
    pub fn sample_master_object_parts(
        &self,
        object_id: &str,
        parts: usize,
    ) -> Option<Vec<ObjectSample>> {
        let slide = self.current_slide()?;
        let (master, obj) = self.find_master_object(slide, object_id)?;
        if obj.is_placeholder() {
            return None;
        }
        if master
            .group_of_object(&obj.id)
            .is_some_and(|(group, group_layer)| {
                crate::run::group_finished_exit(
                    master,
                    group,
                    group_layer,
                    self.st.base.ms,
                    slide.duration_ms,
                )
            })
        {
            return None;
        }
        sample_timed_parts_reduced(
            obj,
            self.st.base.ms,
            slide.duration_ms,
            self.course.slide_size,
            parts,
            self.reduced_motion(),
        )
    }

    /// Sample a slide master group's entrance, exit, and emphasis animations
    /// on the current slide's base timeline.
    ///
    /// Returns `None` if the current slide has no master, the group is unknown,
    /// has no members, or is outside its timing window / after its exit completes.
    #[must_use]
    pub fn sample_master_group(&self, group_id: &str) -> Option<ObjectSample> {
        let slide = self.current_slide()?;
        let (master, group) = self
            .course
            .slide_masters(slide)
            .into_iter()
            .rev()
            .find_map(|m| m.groups.iter().find(|g| g.id == group_id).map(|g| (m, g)))?;
        let timing = master.group_timing(group_id, None)?;
        let frame = master.group_frame(group_id, None)?;
        sample_group_animation_reduced(
            group,
            timing,
            frame,
            self.st.base.ms,
            slide.duration_ms,
            self.course.slide_size,
            self.reduced_motion(),
        )
    }

    /// [`Self::sample_object`] for each of `parts` parts of the object's text (see
    /// [`sample_timed_parts`]).
    #[must_use]
    pub fn sample_object_parts(&self, object_id: &str, parts: usize) -> Option<Vec<ObjectSample>> {
        let whole = self.sample_object(object_id)?;
        let slide = self.current_slide()?;
        let (obj, layer_id) = slide.object(object_id)?;
        let (clock_ms, duration_ms) = match layer_id {
            None => (self.st.base.ms, slide.duration_ms),
            Some(l) => {
                let c = self.st.layer_clocks.get(l)?;
                (c.ms, slide.layer(l)?.duration_ms)
            }
        };
        let reduced = self.reduced_motion();
        let effective_frame = self.effective_object_frame(obj);
        let own = sample_timed_part(
            obj,
            effective_frame,
            clock_ms,
            duration_ms,
            self.course.slide_size,
            (0, 1),
            reduced,
        )?;
        // Motion paths, drags and triggered emphasis move (and paths turn) every part alike.
        let emph = self.running_emphasis_sample(obj);
        let emph_offset = emph.as_ref().map_or((0.0, 0.0), |e| e.offset);
        let emph_turn = emph.as_ref().map_or(0.0, |e| e.rotation_deg);
        let extra = (
            whole.offset.0 - own.offset.0 - emph_offset.0,
            whole.offset.1 - own.offset.1 - emph_offset.1,
        );
        let turn = whole.rotation_deg - own.rotation_deg - emph_turn;
        let n = parts.clamp(1, MAX_SEQUENCE_PARTS);
        let parts: Vec<ObjectSample> = (0..n)
            .map(|k| {
                sample_timed_part(
                    obj,
                    effective_frame,
                    clock_ms,
                    duration_ms,
                    self.course.slide_size,
                    (k, n),
                    reduced,
                )
            })
            .collect::<Option<Vec<_>>>()?;
        Some(
            parts
                .into_iter()
                .map(|p| {
                    let p = ObjectSample {
                        offset: (p.offset.0 + extra.0, p.offset.1 + extra.1),
                        rotation_deg: p.rotation_deg + turn,
                        ..p
                    };
                    match emph.as_ref() {
                        Some(e) => p.then(e),
                        None => p,
                    }
                })
                .collect(),
        )
    }

    fn animated_paragraph_count(&self, obj: &coursecraft_course::Object) -> usize {
        if !matches!(obj.kind, ObjectKind::Text { .. } | ObjectKind::Shape { .. }) {
            return 1;
        }
        let state = self
            .object_state(&obj.id)
            .unwrap_or_else(|| obj.start_state());
        let state_text = |name: &str| {
            let state = obj.states.iter().find(|state| state.name == name)?;
            if let Some(runs) = state.runs.as_ref().filter(|runs| !runs.is_empty()) {
                return Some(Cow::Owned(
                    runs.iter().map(|run| run.text.as_str()).collect(),
                ));
            }
            state.text.as_deref().map(Cow::Borrowed)
        };
        (state != "normal")
            .then(|| state_text(state))
            .flatten()
            .or_else(|| obj.kind.paragraph_animation_text())
            .map_or(1, |text| {
                coursecraft_course::bullet_paragraph_count(&self.display_text(&text))
            })
    }

    /// Return the current resting position offset for `object_id`.
    #[must_use]
    pub fn object_position(&self, object_id: &str) -> (f32, f32) {
        self.st
            .object_positions
            .get(object_id)
            .copied()
            .unwrap_or((0.0, 0.0))
    }

    /// Effective state `scale` of `object`, clamped to the course model range.
    pub(crate) fn effective_object_state_scale(&self, object: &coursecraft_course::Object) -> f32 {
        let state = self
            .object_state(&object.id)
            .unwrap_or_else(|| object.start_state());
        if state == "normal" {
            return 1.0;
        }
        object
            .states
            .iter()
            .find(|s| s.name == state)
            .and_then(|s| s.scale)
            .map_or(1.0, coursecraft_course::clamp_state_scale)
    }

    /// Effective frame of `object` in slide coordinates, accounting for any active
    /// `StateDef.frame` override.
    pub(crate) fn effective_object_frame(
        &self,
        object: &coursecraft_course::Object,
    ) -> coursecraft_course::Rect {
        let state = self
            .object_state(&object.id)
            .unwrap_or_else(|| object.start_state());
        object.resolved_frame(state)
    }

    /// Return the current visible bounding rectangle of `object_id` in slide coordinates,
    /// taking into account its resolved state frame, state `scale`, motion paths, and drag offset.
    ///
    /// Returns `None` if the object is not on the current slide, or if it is currently hidden.
    #[must_use]
    pub fn object_scaled_bounds(&self, object_id: &str) -> Option<coursecraft_course::Rect> {
        let slide = self.current_slide()?;
        let (obj, _layer) = slide.object(object_id)?;
        let bounds = self.object_current_bounds(object_id)?;
        let scale = self.effective_object_state_scale(obj);
        if (scale - 1.0).abs() <= f32::EPSILON {
            return Some(bounds);
        }
        let cx = bounds.x + bounds.w * 0.5;
        let cy = bounds.y + bounds.h * 0.5;
        let w = bounds.w * scale;
        let h = bounds.h * scale;
        let x = cx - w * 0.5;
        let y = cy - h * 0.5;
        if !cx.is_finite()
            || !cy.is_finite()
            || !w.is_finite()
            || !h.is_finite()
            || !x.is_finite()
            || !y.is_finite()
        {
            return Some(bounds);
        }
        Some(coursecraft_course::Rect { x, y, w, h })
    }

    /// Return the current bounding rectangle of `object_id` in slide coordinates,
    /// taking into account its resolved state frame, motion paths, and drag offset.
    ///
    /// Returns `None` if the object is not on the current slide, or if it is currently hidden.
    #[must_use]
    pub fn object_current_bounds(&self, object_id: &str) -> Option<coursecraft_course::Rect> {
        self.bounds_of(object_id, self.reduced_motion())
    }

    /// Where the author's animations put `object_id`, whatever motion the learner asked for:
    /// what decides when two objects meet.
    pub(crate) fn authored_bounds(&self, object_id: &str) -> Option<coursecraft_course::Rect> {
        self.bounds_of(object_id, false)
    }

    fn bounds_of(&self, object_id: &str, reduced: bool) -> Option<coursecraft_course::Rect> {
        let slide = self.current_slide()?;
        let (obj, _layer) = slide.object(object_id)?;
        if self.object_state(object_id) == Some("hidden") {
            return None;
        }
        let sample = self.sample_object_as(object_id, reduced)?;
        let frame = self.effective_object_frame(obj);
        let cx = frame.x + sample.offset.0 + frame.w * 0.5;
        let cy = frame.y + sample.offset.1 + frame.h * 0.5;
        let w = (frame.w * sample.scale.0).abs();
        let h = (frame.h * sample.scale.1).abs();
        Some(coursecraft_course::Rect {
            x: cx - w * 0.5,
            y: cy - h * 0.5,
            w,
            h,
        })
    }

    /// The listed drag target that currently contains `object_id`'s centre,
    /// after it has been moved. `None` when the object is not draggable, has
    /// not been moved, or is not over one of its targets.
    #[must_use]
    pub fn dropped_target(&self, object_id: &str) -> Option<String> {
        if !self.st.object_positions.contains_key(object_id) {
            return None;
        }
        let slide = self.current_slide()?;
        let (object, _) = slide.object(object_id)?;
        let drag = object.drag.as_ref()?;
        let bounds = self.object_current_bounds(object_id)?;
        let centre_x = bounds.x + bounds.w * 0.5;
        let centre_y = bounds.y + bounds.h * 0.5;
        for target in &drag.targets {
            if target == object_id {
                continue;
            }
            let Some(target_bounds) = self.object_scaled_bounds(target) else {
                continue;
            };
            if centre_x >= target_bounds.x
                && centre_x <= target_bounds.x + target_bounds.w
                && centre_y >= target_bounds.y
                && centre_y <= target_bounds.y + target_bounds.h
            {
                return Some(target.clone());
            }
        }
        None
    }

    /// Feed one input; returns the effects in the order they happened.
    pub fn handle(&mut self, input: &Input) -> Vec<Effect> {
        let mut out = Vec::new();
        self.handle_into(input, &mut out, None);
        out
    }

    /// Feed one input while recording an observe-only execution trace.
    ///
    /// Emits the exact same [`Effect`]s and produces the exact same
    /// [`PlayerState`] as [`Player::handle`].
    pub fn handle_traced(&mut self, input: &Input, trace: &mut Trace) -> Vec<Effect> {
        let mut out = Vec::new();
        self.handle_into(input, &mut out, Some(trace));
        out
    }
}

/// Format Unix seconds as a UTC `YYYY-MM-DD` date.
///
/// Returns an empty string when the date falls outside 1970–9999. Pure
/// arithmetic: no clock, no locale, no panic.
#[must_use]
pub fn civil_date(unix_secs: i64) -> String {
    let days = unix_secs.div_euclid(86_400);
    let Some(z) = days.checked_add(719_468) else {
        return String::new();
    };
    let era = if z >= 0 {
        z / 146_097
    } else {
        (z - 146_096) / 146_097
    };
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    if !(1970..=9999).contains(&year) {
        return String::new();
    }
    format!("{year:04}-{month:02}-{day:02}")
}

fn scale_wake_delta_ms(delta: u32, speed_quarters: u8) -> u32 {
    if delta == 0 {
        return 0;
    }
    let q = u64::from(speed_quarters.max(1));
    let wall = u64::from(delta).saturating_mul(4).saturating_add(q - 1) / q;
    u32::try_from(wall).unwrap_or(u32::MAX).max(1)
}

#[allow(clippy::too_many_arguments)]
fn clock_next_wake(
    clock: Clock,
    duration_ms: u32,
    objects: &[coursecraft_course::Object],
    slide: &Slide,
    masters: &[&Slide],
    cue_points: &[coursecraft_course::SlideCue],
    layer_id: Option<&str>,
    has_seekbar: bool,
    player: &Player<'_>,
) -> Option<u32> {
    if clock.paused || clock.ended {
        return None;
    }
    if clock.ms >= duration_ms {
        return Some(0);
    }

    let mut best = duration_ms - clock.ms;

    let mut inspect_anim = |timing: coursecraft_course::Timing,
                            entrance: Option<&coursecraft_course::Animation>,
                            exit: Option<&coursecraft_course::Animation>,
                            emphasis: &[coursecraft_course::Emphasis],
                            object: Option<&coursecraft_course::Object>|
     -> Option<u32> {
        if let Some(ent) = entrance {
            let start = timing.start_ms;
            let finish = start.saturating_add(ent.duration_ms);
            if let (Some(starts), Some(object)) = (ent.custom_paragraph_starts(), object) {
                let end = timing.end_ms.unwrap_or(duration_ms).min(duration_ms);
                if end > timing.start_ms {
                    let count = player.animated_paragraph_count(object);
                    for index in 0..count {
                        let start = paragraph_start_ms(ent, starts, index, timing.start_ms, end);
                        let finish = start.saturating_add(ent.duration_ms).min(end);
                        if clock.ms < start {
                            best = best.min(start - clock.ms);
                        } else if clock.ms < finish {
                            if !player.reduced_motion() {
                                return Some(0);
                            }
                            best = best.min(finish - clock.ms);
                        }
                    }
                }
            } else if clock.ms >= start && clock.ms < finish {
                return Some(0);
            }
        }
        if let Some(exit) = exit {
            let end_ms = timing.end_ms.unwrap_or(duration_ms);
            let exit_start = end_ms.saturating_sub(exit.duration_ms).max(timing.start_ms);
            if clock.ms >= exit_start && clock.ms < end_ms {
                return Some(0);
            }
            if exit_start > clock.ms {
                best = best.min(exit_start - clock.ms);
            }
            if end_ms > clock.ms {
                best = best.min(end_ms - clock.ms);
            }
        }
        for emph in emphasis {
            let end = if player.reduced_motion() {
                if !effects::emphasis_is_motion_free(&emph.effect.id) {
                    continue;
                }
                emph.start_ms.saturating_add(emph.duration_ms.max(1))
            } else {
                emph.end_ms()
            };
            if clock.ms >= emph.start_ms && clock.ms < end {
                return Some(0);
            }
            if emph.start_ms > clock.ms {
                best = best.min(emph.start_ms - clock.ms);
            }
        }
        if let Some(obj) = object {
            for path in &obj.motion_paths {
                let Some(start) = path.start_ms else {
                    continue;
                };
                if path.restart == coursecraft_course::MotionPathRestart::Stay
                    && !path.auto_reverse
                    && player
                        .st
                        .finished_paths
                        .get(&obj.id)
                        .is_some_and(|s| s.contains(&path.id))
                {
                    continue;
                }
                let end = start.saturating_add(path.run_ms().max(1));
                if clock.ms < start {
                    best = best.min(start - clock.ms);
                } else if clock.ms < end {
                    return Some(0);
                }
            }
        }
        if timing.start_ms > clock.ms {
            best = best.min(timing.start_ms - clock.ms);
        }
        if let Some(end_ms) = timing.end_ms
            && end_ms > clock.ms
        {
            best = best.min(end_ms - clock.ms);
        }
        None
    };

    if layer_id.is_none()
        && !player.base_objects_hidden()
        && let Some(question) = &slide.question
        && let Some(wake) =
            inspect_anim(question.timing, question.entrance.as_ref(), None, &[], None)
    {
        return Some(wake);
    }

    for obj in objects {
        if let Some(wake) = inspect_anim(
            obj.timing,
            obj.entrance.as_ref(),
            obj.exit.as_ref(),
            &obj.emphasis,
            Some(obj),
        ) {
            return Some(wake);
        }
    }

    let groups = match layer_id {
        None => slide.groups.as_slice(),
        Some(id) => slide.layer(id).map_or(&[][..], |l| l.groups.as_slice()),
    };
    for group in groups {
        if !group.has_animation() {
            continue;
        }
        let Some(timing) = slide.group_timing(&group.id, layer_id) else {
            continue;
        };
        if let Some(wake) = inspect_anim(
            timing,
            group.entrance.as_ref(),
            group.exit.as_ref(),
            &group.emphasis,
            None,
        ) {
            return Some(wake);
        }
    }

    if layer_id.is_none() {
        for master in masters.iter().copied() {
            for obj in &master.objects {
                if obj.is_placeholder() || obj.start_state() == "hidden" {
                    continue;
                }
                if let Some(wake) = inspect_anim(
                    obj.timing,
                    obj.entrance.as_ref(),
                    obj.exit.as_ref(),
                    &obj.emphasis,
                    Some(obj),
                ) {
                    return Some(wake);
                }
            }
            for group in &master.groups {
                if !group.has_animation() {
                    continue;
                }
                if !master.objects.iter().any(|o| {
                    !o.is_placeholder()
                        && o.group.as_deref() == Some(group.id.as_str())
                        && o.start_state() != "hidden"
                }) {
                    continue;
                }
                let Some(timing) = master.group_timing(&group.id, None) else {
                    continue;
                };
                if let Some(wake) = inspect_anim(
                    timing,
                    group.entrance.as_ref(),
                    group.exit.as_ref(),
                    &group.emphasis,
                    None,
                ) {
                    return Some(wake);
                }
            }
        }
    }

    for cue in cue_points {
        if cue.at_ms > clock.ms {
            best = best.min(cue.at_ms - clock.ms);
        }
    }

    for trigger in slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
    {
        if trigger.disabled {
            continue;
        }
        if let coursecraft_course::Event::TimelineReaches {
            ms,
            layer,
            cue: None,
        } = &trigger.when
            && layer.as_deref() == layer_id
            && *ms > clock.ms
        {
            best = best.min(*ms - clock.ms);
        }
    }

    if has_seekbar {
        best = best.min(100);
    }

    Some(best)
}

fn is_zero_u8(value: &u8) -> bool {
    *value == 0
}

/// The playback rates a learner can pick.
pub const PLAYBACK_RATES: [f32; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

fn is_false(value: &bool) -> bool {
    !*value
}

#[must_use]
pub fn format_display_value(val: &Value) -> String {
    match val {
        Value::Bool(b) => {
            if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        Value::Text(s) => s.clone(),
        Value::Number(n) => {
            if !n.is_finite() {
                return "0".to_string();
            }
            if *n == 0.0 {
                return "0".to_string();
            }
            let formatted = format!("{:.2}", n);
            let trimmed = if formatted.contains('.') {
                formatted.trim_end_matches('0').trim_end_matches('.')
            } else {
                &formatted
            };
            if trimmed == "-0" || trimmed.is_empty() {
                "0".to_string()
            } else {
                trimmed.to_string()
            }
        }
    }
}

fn push_str_capped(out: &mut String, s: &str, max_len: usize) -> bool {
    if out.len() >= max_len {
        return false;
    }
    let remaining = max_len.saturating_sub(out.len());
    if s.len() <= remaining {
        out.push_str(s);
    } else {
        let mut end = remaining;
        while end > 0 && !s.is_char_boundary(end) {
            end = end.saturating_sub(1);
        }
        if let Some(sub) = s.get(..end) {
            out.push_str(sub);
        }
    }
    out.len() < max_len
}

/// Display order of `question`'s choice rows on slide `slide_id` for a session
/// with `seed` (see [`Player::choice_order`]).
#[must_use]
pub fn choice_order_for(
    slide_id: &str,
    question: &coursecraft_course::Question,
    seed: u32,
) -> Vec<String> {
    let ids: Vec<String> = question.choices.iter().map(|c| c.id.clone()).collect();
    let shuffles = matches!(
        question.kind,
        QuestionKind::MultipleChoice | QuestionKind::MultipleResponse | QuestionKind::TrueFalse
    );
    if question.shuffle && shuffles && ids.len() > 1 {
        run::shuffled_ids(&ids, run::seed_for(slide_id, seed))
    } else {
        ids
    }
}

#[cfg(test)]
mod bh1212_a_tests;
#[cfg(test)]
mod bh1212_b_tests;
#[cfg(test)]
mod bughunt_m26_a3_exit_transitions;
#[cfg(test)]
mod bughunt_r2_motion;
#[cfg(test)]
mod builtin_tests;
#[cfg(test)]
mod completion_rule_tests;
#[cfg(test)]
mod duck_tests;
#[cfg(test)]
mod f23_media_timeline_tests;
#[cfg(test)]
mod hunt0191_d_tests;
#[cfg(test)]
mod language_tests;
#[cfg(test)]
mod m100_52_visited_link_tests;
#[cfg(test)]
mod m100_s17a_tests;
#[cfg(test)]
mod m108_b12_tests;
#[cfg(test)]
mod m109_s3_tests;
#[cfg(test)]
mod m115_content_tests;
#[cfg(test)]
mod m115_player_tests;
#[cfg(test)]
mod m41_swipe_tests;
#[cfg(test)]
mod m51_trace_tests;
#[cfg(test)]
mod m57_action_tests;
#[cfg(test)]
mod m57_event_tests;
#[cfg(test)]
mod m57_follow_up_tests;
#[cfg(test)]
mod m57_start_value_tests;
#[cfg(test)]
mod m57_variable_tests;
#[cfg(test)]
mod m57_visited_tests;
#[cfg(test)]
mod m58_custom_button_tests;
#[cfg(test)]
mod m58_learner_settings_tests;
#[cfg(test)]
mod m58_menu_tests;
#[cfg(test)]
mod m58_player_button_tests;
#[cfg(test)]
mod m58_slide_rules_tests;
#[cfg(test)]
mod m76_master_triggers_tests;
#[cfg(test)]
mod m76_path_tests;
#[cfg(test)]
mod m76_restart_tests;
#[cfg(test)]
mod m78a_tests;
#[cfg(test)]
mod m83c_tests;
#[cfg(test)]
mod m85_video_window_tests;
#[cfg(test)]
mod m88_button_states_tests;
#[cfg(test)]
mod m88_layout_tests;
#[cfg(test)]
mod m89_t3_tests;
#[cfg(test)]
mod m91_hotspot_tests;
#[cfg(test)]
mod m91_t2_tests;
#[cfg(test)]
mod m92_video_controls_tests;
#[cfg(test)]
mod m92b_motion_tests;
#[cfg(test)]
mod m94_t2_hover_restore_tests;
#[cfg(test)]
mod m94_t3_focus_tests;
#[cfg(test)]
mod m94_t3_runtime_tests;
#[cfg(test)]
mod m95_t6_hidden_base_logic_tests;
#[cfg(test)]
mod m96_drag_over_tests;
#[cfg(test)]
mod m96_tests;
#[cfg(test)]
mod m97_dialog_layer_tests;
#[cfg(test)]
mod m98_events_tests;
#[cfg(test)]
mod m98_hidden_base_tests;
#[cfg(test)]
mod m98_runtime_fixes_tests;
#[cfg(test)]
mod motion_repeat_tests;
#[cfg(test)]
mod next_waits_for_videos_tests;
#[cfg(test)]
mod preview_subset_tests;
#[cfg(test)]
mod question_kinds_tests;
#[cfg(test)]
mod question_time_tests;
#[cfg(test)]
mod quiz_draw_tests;
#[cfg(test)]
mod s6_tests;
#[cfg(test)]
mod spotlight_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_scroll_keys_tests;
#[cfg(test)]
mod trigger_action_options_tests;
