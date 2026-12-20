//! Media on a question slide, added from the question form view (M41 task 12): a picture
//! per answer, and pictures, videos and audio clips on the question's base layer or on a
//! feedback layer.
//!
//! Nothing here is new model or runtime. An answer picture is `Choice.picture`
//! (`question.set_choice_picture`); the rest are ordinary image, video and audio objects
//! added with `object.add` (`layer` set for a feedback layer), updated with `object.update`
//! and removed with `object.delete`. An audio object autoplays, so a clip on a feedback
//! layer plays when the layer shows.

use coursecraft_course::{Course, ObjectKind, Rect, Slide};
use serde_json::json;

use crate::{Editor, EditorRequest, PendingImagePick};

/// What the form adds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FormMediaKind {
    /// A picture with its natural size in pixels.
    Picture {
        natural: (f32, f32),
    },
    Video,
    Audio,
}

/// The kind of a listed media object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListedKind {
    Picture,
    Video,
    Audio,
}

/// One picture, video or audio object of a layer, as the form lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedMedia {
    pub id: String,
    pub kind: ListedKind,
    /// The media file name.
    pub src: String,
    /// The picture's alt text; `None` for video and audio.
    pub alt: Option<String>,
}

/// Which kind of file a menu entry asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickKind {
    Picture,
    Video,
    Audio,
}

/// Ask for a picture for one answer.
pub(crate) fn pick_choice_picture(editor: &mut Editor, slide: &str, choice: &str) {
    editor.pending_image_pick = Some(PendingImagePick::ChoicePicture {
        slide: slide.to_owned(),
        choice: choice.to_owned(),
    });
    editor.request(EditorRequest::PickImage);
}

/// Ask for a picture, video or audio clip to add to `layer` (`None`: the base layer).
pub(crate) fn pick_media(editor: &mut Editor, slide: &str, layer: Option<&str>, kind: PickKind) {
    editor.pending_image_pick = Some(PendingImagePick::FormMedia {
        slide: slide.to_owned(),
        layer: layer.map(str::to_owned),
        kind,
    });
    editor.request(match kind {
        PickKind::Picture => EditorRequest::PickImage,
        PickKind::Video => EditorRequest::PickVideo,
        PickKind::Audio => EditorRequest::PickAudio,
    });
}

/// The alt text an answer's picture keeps when another file replaces it: the current one,
/// else empty.
pub(crate) fn choice_alt(course: &Course, slide: &str, choice: &str) -> String {
    course
        .slide(slide)
        .and_then(|s| s.question.as_ref())
        .and_then(|q| q.choices.iter().find(|c| c.id == choice))
        .and_then(|c| c.picture.as_ref())
        .map(|p| p.alt.clone())
        .unwrap_or_default()
}

/// The pictures, videos and audio clips on the base layer (`layer: None`) or on a feedback
/// layer, in stacking order. A hotspot question's own image is not listed: it is the
/// question's picture, not an extra.
#[must_use]
pub fn listed_media(slide: &Slide, layer: Option<&str>) -> Vec<ListedMedia> {
    let objects = match layer {
        None => &slide.objects,
        Some(id) => match slide.layers.iter().find(|l| l.id == id) {
            Some(l) => &l.objects,
            None => return Vec::new(),
        },
    };
    let hotspot = slide
        .question
        .as_ref()
        .and_then(|q| q.hotspot_image.as_deref())
        .filter(|_| layer.is_none());
    objects
        .iter()
        .filter(|o| hotspot != Some(o.id.as_str()))
        .filter_map(|o| match &o.kind {
            ObjectKind::Image { src, alt, .. } => Some(ListedMedia {
                id: o.id.clone(),
                kind: ListedKind::Picture,
                src: src.clone(),
                alt: Some(alt.clone()),
            }),
            ObjectKind::Video { src, .. } => Some(ListedMedia {
                id: o.id.clone(),
                kind: ListedKind::Video,
                src: src.clone(),
                alt: None,
            }),
            ObjectKind::Audio { src, .. } => Some(ListedMedia {
                id: o.id.clone(),
                kind: ListedKind::Audio,
                src: src.clone(),
                alt: None,
            }),
            _ => None,
        })
        .collect()
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// The rects already taken on `layer` of `slide`: its objects, plus on the base layer the
/// question's own text and answer rows.
fn taken(slide: &Slide, layer: Option<&str>, size: (f32, f32)) -> Vec<Rect> {
    let mut rects: Vec<Rect> = match layer {
        None => slide.objects.iter().map(|o| o.frame).collect(),
        Some(id) => slide
            .layers
            .iter()
            .find(|l| l.id == id)
            .map(|l| l.objects.iter().map(|o| o.frame).collect())
            .unwrap_or_default(),
    };
    if layer.is_none() && slide.question.is_some() {
        let order: Vec<String> = slide
            .question
            .as_ref()
            .map(|q| q.choices.iter().map(|c| c.id.clone()).collect())
            .unwrap_or_default();
        if let Some(layout) =
            coursecraft_course::question_layout::question_layout(slide, size.0, size.1, &order)
        {
            rects.push(layout.prompt);
            rects.extend(layout.choices.iter().map(|c| c.rect));
        }
    }
    rects
}

/// A frame of at most `want` that touches nothing in `taken`, searched from the right
/// edge down and then leftwards; the bottom-right corner when the slide has no free spot.
fn free_frame(slide_size: (f32, f32), want: (f32, f32), taken: &[Rect]) -> Rect {
    free_frame_inner(slide_size, want, taken)
}

/// Test seam for [`free_frame`].
#[cfg(test)]
pub(crate) fn free_frame_for_test(
    slide_size: (f32, f32),
    want: (f32, f32),
    taken: &[Rect],
) -> Rect {
    free_frame(slide_size, want, taken)
}

fn free_frame_inner(slide_size: (f32, f32), want: (f32, f32), taken: &[Rect]) -> Rect {
    const MARGIN: f32 = 24.0;
    const STEP: f32 = 24.0;
    const MAX_SLIDE: f32 = 8192.0;
    // An unvalidated course can carry a huge or non-finite slide size: at
    // 2^29 slide px the f32 ULP exceeds STEP and `x -= STEP` never moves.
    let clamped = |v: f32| {
        if v.is_finite() {
            v.clamp(1.0, MAX_SLIDE)
        } else {
            1.0
        }
    };
    let slide_w = clamped(slide_size.0);
    let slide_h = clamped(slide_size.1);
    let finite_want = |v: f32| {
        if v.is_finite() && v > 0.0 { v } else { 1.0 }
    };
    let mut size = (finite_want(want.0), finite_want(want.1));
    for _ in 0..3 {
        let (w, h) = (size.0.round().max(1.0), size.1.round().max(1.0));
        if w + 2.0 * MARGIN <= slide_w && h + 2.0 * MARGIN <= slide_h {
            let mut y = MARGIN;
            while y + h + MARGIN <= slide_h {
                let mut x = slide_w - MARGIN - w;
                while x >= MARGIN {
                    let candidate = Rect { x, y, w, h };
                    if !taken.iter().any(|r| overlaps(&candidate, r)) {
                        return candidate;
                    }
                    x -= STEP;
                }
                y += STEP;
            }
        }
        size = (size.0 * 0.6, size.1 * 0.6);
    }
    let (w, h) = (size.0.round().max(1.0), size.1.round().max(1.0));
    Rect {
        x: (slide_w - MARGIN - w).max(0.0),
        y: (slide_h - MARGIN - h).max(0.0),
        w,
        h,
    }
}

/// Add the media file `src` to `layer` of question slide `slide_id` as a normal object.
/// Returns whether the command ran.
pub(crate) fn place(
    editor: &mut Editor,
    slide_id: &str,
    layer: Option<&str>,
    kind: FormMediaKind,
    src: &str,
) -> bool {
    let size = editor.session.course.slide_size;
    let slide_size = (size.w as f32, size.h as f32);
    let Some(slide) = editor.session.course.slide(slide_id) else {
        return false;
    };
    if let Some(id) = layer
        && !slide.layers.iter().any(|l| l.id == id)
    {
        return false;
    }
    let cap = if layer.is_some() {
        (240.0, 160.0)
    } else {
        (320.0, 200.0)
    };
    let (object_kind, want) = match kind {
        FormMediaKind::Picture { natural } => {
            let (w, h) = crate::placed_picture_size(natural, cap);
            (json!({ "type": "image", "src": src, "alt": "" }), (w, h))
        }
        FormMediaKind::Video => (
            json!({ "type": "video", "src": src, "autoplay": true }),
            (cap.0, cap.0 * 9.0 / 16.0),
        ),
        FormMediaKind::Audio => (
            json!({ "type": "audio", "src": src, "autoplay": true }),
            (48.0, 48.0),
        ),
    };
    let rects = taken(slide, layer, slide_size);
    let frame = free_frame(slide_size, want, &rects);
    let mut params = json!({
        "slide": slide_id,
        "kind": object_kind,
        "frame": { "x": frame.x, "y": frame.y, "w": frame.w, "h": frame.h },
    });
    if let Some(id) = layer {
        params["layer"] = json!(id);
    }
    // A slide (or the layer the media goes on) shorter than its sound or
    // video grows to fit it, in the same undo step.
    let media = match kind {
        FormMediaKind::Audio => Some(coursecraft_playback::MediaKind::Audio),
        FormMediaKind::Video => Some(coursecraft_playback::MediaKind::Video),
        FormMediaKind::Picture { .. } => None,
    };
    if let Some(media_kind) = media {
        let fit = editor.media_fit_step(slide_id, layer, media_kind, src);
        let mut steps = vec![("object.add".to_owned(), params)];
        if let Some((step, _)) = &fit {
            steps.push(step.clone());
        }
        if editor.run_batch(&steps).is_none() {
            return false;
        }
        if let Some((_, duration_ms)) = fit {
            editor.note_timeline_fitted(layer.is_some(), media_kind, duration_ms);
        }
        return true;
    }
    editor.run("object.add", params).is_some()
}
