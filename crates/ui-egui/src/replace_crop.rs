//! Replace Picture with a picture of another shape.
//!
//! When the new picture's aspect ratio differs from the frame's, the author
//! chooses in a dialog: crop the new picture so it fills the same frame (the
//! kept area is dragged and sized on a preview, its shape locked to the
//! frame's), or take the new picture whole and change the frame's shape.
//! Either way the replace is one undo step.

use coursecraft_course::{CropRect, ObjectKind, Rect as ModelRect};
use coursecraft_render::{MediaView, palette};
use egui::{Color32, Context, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::dialog::Dialog;
use crate::{Editor, MemoryMediaSource};

/// Aspect ratios closer than this (relative) count as the same shape.
const SAME_SHAPE: f32 = 0.01;

/// Smallest kept area, as a fraction of the largest one.
const MIN_CROP_SCALE: f32 = 0.1;

/// Largest preview, in points.
const PREVIEW: (f32, f32) = (520.0, 360.0);

/// A Replace Picture waiting for the author's choice of shape.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplaceCrop {
    /// The slide of the picture.
    pub slide: String,
    /// The picture object.
    pub object: String,
    /// The new picture's media key, already in the media store.
    pub src: String,
    /// Whether `src` was added for this replace (and goes again on Cancel).
    pub added: bool,
    /// The new picture's size in pixels.
    pub natural: (f32, f32),
    /// The frame the picture fills, in slide pixels.
    pub frame: ModelRect,
    /// The kept part of the new picture, in fractions, its shape the frame's.
    pub crop: CropRect,
}

/// `width / height`, or `None` for a size that has none.
fn aspect(w: f32, h: f32) -> Option<f32> {
    let a = w / h;
    (a.is_finite() && a > 0.0).then_some(a)
}

/// Whether a picture of `natural` pixels would be stretched in `frame`.
#[must_use]
pub fn shapes_differ(natural: (f32, f32), frame: &ModelRect) -> bool {
    match (aspect(natural.0, natural.1), aspect(frame.w, frame.h)) {
        (Some(picture), Some(frame)) => ((picture - frame) / frame).abs() > SAME_SHAPE,
        _ => false,
    }
}

/// The largest centred part of a `natural`-pixel picture with the frame's
/// aspect ratio, shrunk to `scale` (clamped to `MIN_CROP_SCALE..=1`) of it.
#[must_use]
pub fn centred_crop(natural: (f32, f32), frame_aspect: f32, scale: f32) -> CropRect {
    let (w, h) = largest_crop(natural, frame_aspect);
    let scale = if scale.is_finite() {
        scale.clamp(MIN_CROP_SCALE, 1.0)
    } else {
        1.0
    };
    let (w, h) = (w * scale, h * scale);
    let (w, h) = (w.clamp(1e-4, 1.0), h.clamp(1e-4, 1.0));
    CropRect {
        x: ((1.0 - w) * 0.5).clamp(0.0, 1.0 - w),
        y: ((1.0 - h) * 0.5).clamp(0.0, 1.0 - h),
        w,
        h,
    }
}

/// Width and height, in fractions, of the largest part with `frame_aspect`.
fn largest_crop(natural: (f32, f32), frame_aspect: f32) -> (f32, f32) {
    match aspect(natural.0, natural.1) {
        Some(picture) if frame_aspect.is_finite() && frame_aspect > 0.0 => {
            if picture > frame_aspect {
                (frame_aspect / picture, 1.0)
            } else {
                (1.0, picture / frame_aspect)
            }
        }
        _ => (1.0, 1.0),
    }
}

/// `crop` moved by `(dx, dy)` fractions, kept inside the picture.
#[must_use]
pub fn moved_crop(crop: CropRect, dx: f32, dy: f32) -> CropRect {
    let shift = |pos: f32, d: f32, size: f32| {
        let next = pos + if d.is_finite() { d } else { 0.0 };
        next.clamp(0.0, (1.0 - size).max(0.0))
    };
    CropRect {
        x: shift(crop.x, dx, crop.w),
        y: shift(crop.y, dy, crop.h),
        ..crop
    }
}

/// `crop` resized to `scale` of the largest part, around its centre, kept inside.
#[must_use]
pub fn scaled_crop(crop: CropRect, natural: (f32, f32), frame_aspect: f32, scale: f32) -> CropRect {
    let sized = centred_crop(natural, frame_aspect, scale);
    let (cx, cy) = (crop.x + crop.w * 0.5, crop.y + crop.h * 0.5);
    moved_crop(
        CropRect {
            x: cx - sized.w * 0.5,
            y: cy - sized.h * 0.5,
            ..sized
        },
        0.0,
        0.0,
    )
}

/// The frame of the same width, centred where it was, with the picture's shape.
#[must_use]
pub fn reshaped_frame(frame: &ModelRect, natural: (f32, f32)) -> ModelRect {
    let Some(picture) = aspect(natural.0, natural.1) else {
        return *frame;
    };
    let mut w = frame.w.clamp(1.0, 100_000.0);
    let mut h = w / picture;
    if !h.is_finite() || h > 100_000.0 {
        h = 100_000.0;
        w = (h * picture).clamp(1.0, 100_000.0);
    } else if h < 1.0 {
        h = 1.0;
        w = (h * picture).clamp(1.0, 100_000.0);
    }
    let cx = frame.x + frame.w * 0.5;
    let cy = frame.y + frame.h * 0.5;
    ModelRect {
        x: (cx - w * 0.5).clamp(-100_000.0, 100_000.0),
        y: (cy - h * 0.5).clamp(-100_000.0, 100_000.0),
        w,
        h,
    }
}

impl Editor {
    /// Replace the picture of image `object_id` on the current slide with
    /// media `src` (`natural` pixels). A picture of another shape waits for the
    /// author's choice in the Replace Picture dialog.
    pub(crate) fn replace_picture(
        &mut self,
        object_id: &str,
        src: &str,
        natural: (f32, f32),
        added: bool,
    ) {
        if let Some(old) = self.ui.replace_crop.take() {
            drop_unused(self, &old);
        }
        let slide = self.selection.slide.clone();
        let Some((kind, frame)) = self
            .session
            .course
            .slide(&slide)
            .and_then(|s| s.object(object_id))
            .filter(|(o, _)| matches!(o.kind, ObjectKind::Image { .. }))
            .map(|(o, _)| (o.kind.clone(), o.frame))
        else {
            // Not a picture any more: replace it with a new one, as before.
            self.run(
                "object.update",
                serde_json::json!({
                    "slide": slide,
                    "object": object_id,
                    "kind": { "type": "image", "src": src, "alt": "" },
                }),
            );
            return;
        };
        if shapes_differ(natural, &frame) {
            let frame_aspect = aspect(frame.w, frame.h).unwrap_or(1.0);
            self.ui.replace_crop = Some(ReplaceCrop {
                slide,
                object: object_id.to_owned(),
                src: src.to_owned(),
                added,
                natural,
                frame,
                crop: centred_crop(natural, frame_aspect, 1.0),
            });
            return;
        }
        let kind = crate::properties::patch_object_kind(&kind, |map| {
            map.insert("src".into(), serde_json::json!(src));
            map.remove("crop");
        });
        self.run(
            "object.update",
            serde_json::json!({ "slide": slide, "object": object_id, "kind": kind }),
        );
    }
}

/// What the author chose in the Replace picture dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplaceChoice {
    /// Use the kept area of the new picture; the frame stays.
    CropToFit,
    /// Use the whole new picture; the frame takes its shape.
    KeepPictureShape,
    /// Leave the old picture.
    Cancel,
}

/// Settle the waiting Replace Picture with `choice`, as the dialog's buttons do.
pub fn resolve(editor: &mut Editor, choice: ReplaceChoice) {
    if let Some(pending) = editor.ui.replace_crop.take() {
        finish(editor, &pending, choice);
    }
}

/// Draw the Replace Picture dialog while a replace waits for a choice.
pub fn show_replace_crop(editor: &mut Editor, ctx: &Context) {
    let Some(mut pending) = editor.ui.replace_crop.clone() else {
        return;
    };
    let frame_aspect = aspect(pending.frame.w, pending.frame.h).unwrap_or(1.0);
    let mut open = true;
    let mut choice = None;
    Dialog::new(tl!("Replace picture"))
        .id(egui::Id::unique("replace_picture_crop"))
        .open(&mut open)
        .width(PREVIEW.0 + 32.0)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                ui.label(tl!(
                    "The new picture has another shape. Drag the box to choose the part that fills the frame, or keep the whole picture and change the frame's shape."
                ));
                ui.add_space(8.0);
                preview(editor, ui, &mut pending);
                ui.add_space(8.0);
                let largest = largest_crop(pending.natural, frame_aspect).0;
                let mut scale = if largest > 0.0 {
                    pending.crop.w / largest
                } else {
                    1.0
                };
                let slider = egui::Slider::new(&mut scale, MIN_CROP_SCALE..=1.0)
                    .text(tl!("Crop size"))
                    .show_value(false);
                if ui.add(slider).changed() {
                    pending.crop =
                        scaled_crop(pending.crop, pending.natural, frame_aspect, scale);
                }
            });
            dialog.footer(|ui| {
                ui.horizontal(|ui| {
                    if crate::quiet_primary_button(ui, tl!("Crop to fit")).clicked() {
                        choice = Some(ReplaceChoice::CropToFit);
                    }
                    if ui.button(tl!("Keep picture's shape")).clicked() {
                        choice = Some(ReplaceChoice::KeepPictureShape);
                    }
                    if ui.button(tl!("Cancel")).clicked() {
                        choice = Some(ReplaceChoice::Cancel);
                    }
                });
            });
        });
    if !open {
        choice = Some(ReplaceChoice::Cancel);
    }
    match choice {
        None => editor.ui.replace_crop = Some(pending),
        Some(choice) => {
            editor.ui.replace_crop = None;
            finish(editor, &pending, choice);
        }
    }
}

/// The new picture with the kept area outlined; dragging moves the area.
fn preview(editor: &mut Editor, ui: &mut egui::Ui, pending: &mut ReplaceCrop) {
    let (nw, nh) = pending.natural;
    let scale = (PREVIEW.0 / nw).min(PREVIEW.1 / nh);
    let size = if scale.is_finite() && scale > 0.0 {
        vec2(nw * scale, nh * scale)
    } else {
        vec2(PREVIEW.0, PREVIEW.1)
    };
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let preview_label = tl!("Crop area preview");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, preview_label));
    if response.clicked() {
        response.request_focus();
    }
    let p = palette(ui.ctx());
    let source = MemoryMediaSource::from_store(&editor.media);
    let target = (size.x.ceil() as u32 * 2, size.y.ceil() as u32 * 2);
    match editor
        .media_cache
        .texture_for(ui.ctx(), &pending.src, &source, target)
    {
        MediaView::Ready { texture, .. } => {
            ui.painter().image(
                texture.id(),
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        MediaView::Pending => {
            ui.painter().rect_filled(rect, 0.0, p.hover);
            ui.ctx().request_repaint();
        }
        MediaView::Failed(_) => {
            ui.painter().rect_filled(rect, 0.0, p.hover);
        }
    }
    if response.dragged() && rect.width() > 0.0 && rect.height() > 0.0 {
        let delta = response.drag_delta();
        pending.crop = moved_crop(
            pending.crop,
            delta.x / rect.width(),
            delta.y / rect.height(),
        );
    }
    if response.has_focus() {
        let step = if ui.input(|i| i.modifiers.shift) {
            0.05
        } else {
            0.01
        };
        let (mut dx, mut dy) = (0.0, 0.0);
        ui.input(|i| {
            if i.key_pressed(egui::Key::ArrowLeft) {
                dx -= step;
            }
            if i.key_pressed(egui::Key::ArrowRight) {
                dx += step;
            }
            if i.key_pressed(egui::Key::ArrowUp) {
                dy -= step;
            }
            if i.key_pressed(egui::Key::ArrowDown) {
                dy += step;
            }
        });
        if dx != 0.0 || dy != 0.0 {
            pending.crop = moved_crop(pending.crop, dx, dy);
        }
    }
    let kept = Rect::from_min_size(
        pos2(
            rect.min.x + pending.crop.x * rect.width(),
            rect.min.y + pending.crop.y * rect.height(),
        ),
        vec2(
            pending.crop.w * rect.width(),
            pending.crop.h * rect.height(),
        ),
    );
    // Dim what the crop leaves out.
    let shade = Color32::from_black_alpha(140);
    let painter = ui.painter();
    painter.rect_filled(
        Rect::from_min_max(rect.min, pos2(rect.max.x, kept.min.y)),
        0.0,
        shade,
    );
    painter.rect_filled(
        Rect::from_min_max(pos2(rect.min.x, kept.max.y), rect.max),
        0.0,
        shade,
    );
    painter.rect_filled(
        Rect::from_min_max(pos2(rect.min.x, kept.min.y), pos2(kept.min.x, kept.max.y)),
        0.0,
        shade,
    );
    painter.rect_filled(
        Rect::from_min_max(pos2(kept.max.x, kept.min.y), pos2(rect.max.x, kept.max.y)),
        0.0,
        shade,
    );
    painter.rect_stroke(kept, 0.0, Stroke::new(2.0, p.accent), StrokeKind::Inside);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
}

/// Apply the author's choice.
fn finish(editor: &mut Editor, pending: &ReplaceCrop, choice: ReplaceChoice) {
    let current = editor
        .session
        .course
        .slide(&pending.slide)
        .and_then(|s| s.object(&pending.object))
        .filter(|(o, _)| matches!(o.kind, ObjectKind::Image { .. }))
        .map(|(o, _)| (o.kind.clone(), o.frame));
    let Some((kind, current_frame)) = current else {
        drop_unused(editor, pending);
        editor.set_status(tl!("The picture is gone; nothing was replaced"));
        return;
    };
    let patched = |crop: Option<CropRect>| {
        crate::properties::patch_object_kind(&kind, |map| {
            map.insert("src".into(), serde_json::json!(pending.src));
            match crop {
                Some(crop) => {
                    map.insert("crop".into(), serde_json::json!(crop));
                }
                None => {
                    map.remove("crop");
                }
            }
        })
    };
    match choice {
        ReplaceChoice::CropToFit => {
            if editor
                .run(
                    "object.update",
                    serde_json::json!({
                        "slide": pending.slide,
                        "object": pending.object,
                        "kind": patched(Some(pending.crop)),
                    }),
                )
                .is_none()
            {
                drop_unused(editor, pending);
            }
        }
        ReplaceChoice::KeepPictureShape => {
            let frame = reshaped_frame(&current_frame, pending.natural);
            let steps = vec![
                (
                    "object.update".to_owned(),
                    serde_json::json!({
                        "slide": pending.slide,
                        "object": pending.object,
                        "kind": patched(None),
                    }),
                ),
                (
                    "object.set_frame".to_owned(),
                    serde_json::json!({
                        "slide": pending.slide,
                        "object": pending.object,
                        "frame": frame,
                    }),
                ),
            ];
            if editor.run_batch(&steps).is_none() {
                drop_unused(editor, pending);
            }
        }
        ReplaceChoice::Cancel => {
            drop_unused(editor, pending);
            editor.set_status(tl!("Replace picture cancelled"));
        }
    }
}

/// Take the new picture out of the media store when this replace added it and
/// nothing uses it.
fn drop_unused(editor: &mut Editor, pending: &ReplaceCrop) {
    if pending.added && !crate::referenced_media_srcs(&editor.session.course).contains(&pending.src)
    {
        editor.media.retain(|(name, _)| name != &pending.src);
        editor.discard_transcript_sidecar(&pending.src);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn a_wider_picture_is_cropped_at_the_sides() {
        let crop = centred_crop((200.0, 100.0), 1.0, 1.0);
        assert!(close(crop.w, 0.5) && close(crop.h, 1.0));
        assert!(close(crop.x, 0.25) && close(crop.y, 0.0));
    }

    #[test]
    fn a_taller_picture_is_cropped_top_and_bottom() {
        let crop = centred_crop((100.0, 400.0), 1.0, 1.0);
        assert!(close(crop.w, 1.0) && close(crop.h, 0.25));
        assert!(close(crop.y, 0.375));
    }

    #[test]
    fn the_crop_keeps_the_frame_shape_in_pixels() {
        let natural = (640.0, 480.0);
        let crop = centred_crop(natural, 16.0 / 9.0, 0.6);
        let pixels = (crop.w * natural.0) / (crop.h * natural.1);
        assert!(close(pixels, 16.0 / 9.0), "{pixels}");
    }

    #[test]
    fn moving_and_sizing_stay_inside_the_picture() {
        let crop = centred_crop((200.0, 100.0), 1.0, 1.0);
        let moved = moved_crop(crop, 5.0, -5.0);
        assert!(close(moved.x, 0.5) && close(moved.y, 0.0));
        let smaller = scaled_crop(moved, (200.0, 100.0), 1.0, 0.5);
        assert!(close(smaller.w, 0.25) && smaller.x + smaller.w <= 1.0 + 1e-6);
        let nan = moved_crop(crop, f32::NAN, 0.0);
        assert!(close(nan.x, crop.x));
    }

    #[test]
    fn same_shape_is_not_asked_about() {
        let frame = ModelRect {
            x: 0.0,
            y: 0.0,
            w: 320.0,
            h: 180.0,
        };
        assert!(!shapes_differ((1920.0, 1080.0), &frame));
        assert!(shapes_differ((1000.0, 1000.0), &frame));
        assert!(!shapes_differ((0.0, 0.0), &frame));
    }

    #[test]
    fn new_shape_keeps_width_and_centre() {
        let frame = ModelRect {
            x: 10.0,
            y: 20.0,
            w: 200.0,
            h: 100.0,
        };
        let reshaped = reshaped_frame(&frame, (100.0, 100.0));
        assert!(close(reshaped.w, 200.0) && close(reshaped.h, 200.0));
        assert!(close(reshaped.y + reshaped.h * 0.5, 70.0));
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        coursecraft_media::encode_png_rgba(w, h, &vec![90u8; (w * h * 4) as usize])
            .unwrap_or_else(|e| panic!("png: {e}"))
    }

    /// An editor with picture `img-1` (`old.png`, 320 × 180 frame) selected.
    fn editor() -> Editor {
        let course: coursecraft_course::Course = serde_json::from_value(serde_json::json!({
            "schema_version": 1,
            "id": "replace",
            "title": "Replace",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{ "id": "scene-1", "title": "Scene 1", "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [{
                    "id": "img-1",
                    "name": "Picture",
                    "kind": { "type": "image", "src": "old.png", "alt": "Logo",
                              "crop": { "x": 0.1, "y": 0.1, "w": 0.5, "h": 0.5 } },
                    "frame": { "x": 100.0, "y": 100.0, "w": 320.0, "h": 180.0 }
                }]
            }]}]
        }))
        .unwrap_or_else(|e| panic!("course: {e}"));
        let mut editor = Editor::new(course);
        editor.set_media(vec![("old.png".to_owned(), png(16, 9).into())]);
        editor.selection.slide = "s1".to_owned();
        editor.selection.set_many(vec!["img-1".to_owned()]);
        editor
    }

    fn picture(editor: &Editor) -> (String, Option<CropRect>, ModelRect, String) {
        let (object, _) = editor
            .session
            .course
            .slide("s1")
            .and_then(|s| s.object("img-1"))
            .unwrap_or_else(|| panic!("picture"));
        match &object.kind {
            ObjectKind::Image { src, crop, alt, .. } => {
                (src.clone(), *crop, object.frame, alt.clone())
            }
            _ => panic!("still a picture"),
        }
    }

    fn replace_with_square(editor: &mut Editor) -> ReplaceCrop {
        editor.pending_image_pick =
            Some(crate::PendingImagePick::ReplaceObject("img-1".to_owned()));
        let src = editor
            .import_image("square.png", &png(50, 50))
            .unwrap_or_else(|| panic!("imports"));
        let pending = editor
            .ui
            .replace_crop
            .clone()
            .unwrap_or_else(|| panic!("another shape asks first"));
        assert_eq!(pending.src, src);
        assert_eq!(
            picture(editor).0,
            "old.png",
            "nothing changes before the choice"
        );
        pending
    }

    #[test]
    fn same_shape_replaces_at_once_and_clears_the_old_crop() {
        let mut editor = editor();
        editor.pending_image_pick =
            Some(crate::PendingImagePick::ReplaceObject("img-1".to_owned()));
        let src = editor
            .import_image("wide.png", &png(32, 18))
            .unwrap_or_else(|| panic!("imports"));
        assert!(editor.ui.replace_crop.is_none());
        let (now, crop, _, alt) = picture(&editor);
        assert_eq!((now, crop, alt.as_str()), (src, None, "Logo"));
    }

    #[test]
    fn crop_to_fit_keeps_the_frame_in_one_undo_step() {
        let mut editor = editor();
        let pending = replace_with_square(&mut editor);
        editor.ui.replace_crop = None;
        finish(&mut editor, &pending, ReplaceChoice::CropToFit);
        let (src, crop, frame, _) = picture(&editor);
        assert_eq!(src, pending.src);
        assert_eq!(crop, Some(pending.crop));
        assert_eq!(frame, pending.frame);
        editor
            .session
            .undo()
            .unwrap_or_else(|e| panic!("undo: {e:?}"));
        assert_eq!(picture(&editor).0, "old.png");
    }

    #[test]
    fn keep_shape_changes_the_frame_in_one_undo_step() {
        let mut editor = editor();
        let pending = replace_with_square(&mut editor);
        finish(&mut editor, &pending, ReplaceChoice::KeepPictureShape);
        let (src, crop, frame, _) = picture(&editor);
        assert_eq!((src.as_str(), crop), (pending.src.as_str(), None));
        assert!(close(frame.w, 320.0) && close(frame.h, 320.0));
        editor
            .session
            .undo()
            .unwrap_or_else(|e| panic!("undo: {e:?}"));
        let (src, _, frame, _) = picture(&editor);
        assert_eq!((src.as_str(), frame), ("old.png", pending.frame));
    }

    #[test]
    fn cancel_drops_the_new_file() {
        let mut editor = editor();
        let pending = replace_with_square(&mut editor);
        finish(&mut editor, &pending, ReplaceChoice::Cancel);
        assert_eq!(picture(&editor).0, "old.png");
        assert!(!editor.media_contains(&pending.src));
    }

    #[test]
    fn replace_course_clears_replace_crop_and_modal_blocks_shortcuts() {
        let mut editor = editor();
        let _pending = replace_with_square(&mut editor);
        assert!(editor.modal_dialog_open());
        let other = editor.session.course.clone();
        editor.replace_course(other);
        assert!(editor.ui.replace_crop.is_none());
        assert!(!editor.modal_dialog_open());
    }

    #[test]
    fn starting_second_replace_drops_unused_first_media() {
        let mut editor = editor();
        let first = replace_with_square(&mut editor);
        assert!(editor.media_contains(&first.src));
        let _second = replace_with_square(&mut editor);
        assert!(!editor.media_contains(&first.src));
    }

    #[test]
    fn reshaped_frame_and_centred_crop_stay_within_validation_bounds() {
        let wide = ModelRect {
            x: 0.0,
            y: 0.0,
            w: 800.0,
            h: 100.0,
        };
        let tall_reshaped = reshaped_frame(&wide, (1.0, 8000.0));
        assert!(tall_reshaped.w >= 1.0 && tall_reshaped.w <= 100_000.0);
        assert!(tall_reshaped.h >= 1.0 && tall_reshaped.h <= 100_000.0);
        assert!((-100_000.0..=100_000.0).contains(&tall_reshaped.x));
        assert!((-100_000.0..=100_000.0).contains(&tall_reshaped.y));

        let crop = centred_crop((1e38, 1.0), 1.0, MIN_CROP_SCALE);
        assert!(crop.w > 0.0 && crop.h > 0.0);
        assert!(crop.x + crop.w <= 1.0 && crop.y + crop.h <= 1.0);
    }

    #[test]
    fn finish_uses_current_frame_and_drops_media_on_command_failure() {
        let mut ed = editor();
        let pending = replace_with_square(&mut ed);
        // Move/resize the object while the dialog was open.
        ed.run(
            "object.set_frame",
            serde_json::json!({
                "slide": "s1",
                "object": "img-1",
                "frame": { "x": 50.0, "y": 50.0, "w": 160.0, "h": 90.0 },
            }),
        );
        ed.ui.replace_crop = None;
        finish(&mut ed, &pending, ReplaceChoice::KeepPictureShape);
        let (_, _, frame, _) = picture(&ed);
        assert!(close(frame.w, 160.0) && close(frame.h, 160.0));

        // Command failure (e.g. non-finite crop) drops unused added media.
        let mut ed2 = editor();
        let mut bad = replace_with_square(&mut ed2);
        bad.crop.x = f32::NAN;
        ed2.ui.replace_crop = None;
        finish(&mut ed2, &bad, ReplaceChoice::CropToFit);
        assert!(!ed2.media_contains(&bad.src));
    }
}
