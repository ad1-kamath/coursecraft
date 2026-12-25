//! Insert ▸ Mouse: the per-slide custom cursor dialog (M41 task 6).
//!
//! Pick a built-in cursor, or a picture from the course media (or import
//! one), and click the picture preview to place its hotspot. Every choice
//! goes through `slide.update {cursor}` in one undo step.

use crate::dialog::Dialog;
use coursecraft_course::{BuiltinCursor, SlideCursor};
use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::{Value as Json, json};

use crate::{Editor, EditorRequest, MemoryMediaSource};

/// State kept while the Mouse window is open.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CursorDialogState {
    /// The slide the dialog is editing.
    pub slide_id: String,
    /// Hotspot being edited, in picture pixels.
    pub hotspot_x: u32,
    /// Hotspot being edited, in picture pixels.
    pub hotspot_y: u32,
    /// Rect the picture preview was painted in (test hook).
    pub preview_rect: Option<Rect>,
    /// Natural pixel size of the previewed picture, once loaded.
    pub preview_texture_size: Option<(u32, u32)>,
}

/// The localized label for a built-in cursor kind.
#[must_use]
pub fn builtin_label(kind: BuiltinCursor) -> String {
    match kind {
        BuiltinCursor::Pointer => crate::tl!("Pointer").to_owned(),
        BuiltinCursor::Hand => crate::tl!("Hand").to_owned(),
        BuiltinCursor::Crosshair => crate::tl!("Crosshair").to_owned(),
        BuiltinCursor::Text => crate::tl!("Text").to_owned(),
        BuiltinCursor::Help => crate::tl!("Help").to_owned(),
        BuiltinCursor::Wait => crate::tl!("Wait").to_owned(),
        BuiltinCursor::NotAllowed => crate::tl!("Not allowed").to_owned(),
        BuiltinCursor::None => crate::tl!("Hidden").to_owned(),
    }
}

/// What a slide's cursor row in Slide Properties shows.
#[must_use]
pub fn cursor_summary(cursor: Option<&SlideCursor>) -> String {
    match cursor {
        None => crate::tl!("Normal arrow").to_owned(),
        Some(SlideCursor::Builtin { kind }) => builtin_label(*kind),
        Some(SlideCursor::Picture { src, .. }) => craft_i18n::fmt(
            crate::tl!("Picture: {src}"),
            &[("src", &craft_i18n::ltr(src))],
        ),
    }
}

/// Open the Mouse window for the selected slide, seeded from its cursor.
pub fn open_cursor_dialog(editor: &mut Editor) {
    let slide_id = editor.selection.slide.clone();
    let current = editor
        .session
        .course
        .play_slide(&slide_id)
        .and_then(|slide| slide.cursor.clone());
    let state = &mut editor.ui.cursor_dialog;
    state.slide_id.clone_from(&slide_id);
    state.preview_rect = None;
    state.preview_texture_size = None;
    match current {
        Some(SlideCursor::Picture {
            hotspot_x,
            hotspot_y,
            ..
        }) => {
            state.hotspot_x = hotspot_x;
            state.hotspot_y = hotspot_y;
        }
        _ => {
            state.hotspot_x = 0;
            state.hotspot_y = 0;
        }
    }
    editor.ui.show_cursor_window = true;
}

fn apply_cursor(editor: &mut Editor, slide_id: &str, cursor: Json) {
    editor.run(
        "slide.update",
        json!({ "slide": slide_id, "cursor": cursor }),
    );
}

/// Whether a media key can be a cursor picture.
fn is_cursor_picture(src: &str) -> bool {
    let ext = src
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "png" | "svg")
}

/// Draw the Mouse window.
pub fn show_cursor_window(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.ui.show_cursor_window {
        return;
    }
    let mut open = true;
    let mut close = false;
    let mut apply: Option<Json> = None;
    let mut import_picture = false;
    let slide_id = editor.ui.cursor_dialog.slide_id.clone();
    let slide_cursor = editor
        .session
        .course
        .play_slide(&slide_id)
        .and_then(|slide| slide.cursor.clone());
    let media_pictures: Vec<String> = editor
        .media
        .iter()
        .map(|(name, _)| name.clone())
        .filter(|name| is_cursor_picture(name))
        .collect();

    Dialog::new(crate::tl!("Mouse cursor"), egui::Id::unique(("coursecraft_dialog", "Mouse cursor")))
        .open(&mut open)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                if editor
                    .session
                    .course
                    .play_slide(&slide_id)
                    .is_none()
                {
                    ui.label(crate::tl!("Select a slide first."));
                    return;
                }

            ui.heading(crate::tl!("Built-in cursor"));
            let builtins: [(Option<BuiltinCursor>, String); 9] = [
                (None, crate::tl!("Default (arrow)").to_owned()),
                (Some(BuiltinCursor::Pointer), builtin_label(BuiltinCursor::Pointer)),
                (Some(BuiltinCursor::Hand), builtin_label(BuiltinCursor::Hand)),
                (
                    Some(BuiltinCursor::Crosshair),
                    builtin_label(BuiltinCursor::Crosshair),
                ),
                (Some(BuiltinCursor::Text), builtin_label(BuiltinCursor::Text)),
                (Some(BuiltinCursor::Help), builtin_label(BuiltinCursor::Help)),
                (Some(BuiltinCursor::Wait), builtin_label(BuiltinCursor::Wait)),
                (
                    Some(BuiltinCursor::NotAllowed),
                    builtin_label(BuiltinCursor::NotAllowed),
                ),
                (Some(BuiltinCursor::None), builtin_label(BuiltinCursor::None)),
            ];
            for row in builtins.chunks(3) {
                ui.horizontal(|ui| {
                    for (kind, label) in row {
                        let selected = match (&slide_cursor, kind) {
                            (None, None) => true,
                            (Some(SlideCursor::Builtin { kind: current }), Some(want)) => {
                                current == want
                            }
                            _ => false,
                        };
                        if ui.selectable_label(selected, label.as_str()).clicked() {
                            apply = Some(match kind {
                                None => Json::Null,
                                Some(k) => json!({ "type": "builtin", "kind": serde_json::to_value(k).unwrap_or(Json::Null) }),
                            });
                            close = true;
                        }
                    }
                });
            }

            ui.separator();
            ui.heading(crate::tl!("Cursor picture"));
            ui.label(crate::tl!(
                "A PNG or SVG picture, drawn at most 64×64 over the slide. Over a clickable object the hand cursor still shows, unless this slide's cursor is Hidden."
            ));
            let current_src = match &slide_cursor {
                Some(SlideCursor::Picture { src, .. }) => Some(src.clone()),
                _ => None,
            };
            if media_pictures.is_empty() {
                ui.label(crate::tl!("No PNG or SVG pictures in the course media yet."));
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("cursor_picture_list")
                    .max_height(80.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for src in &media_pictures {
                            let selected = current_src.as_deref() == Some(src.as_str());
                            if ui
                                .selectable_label(selected, src.as_str())
                                .clicked()
                            {
                                let (hx, hy) = if selected {
                                    (
                                        editor.ui.cursor_dialog.hotspot_x,
                                        editor.ui.cursor_dialog.hotspot_y,
                                    )
                                } else {
                                    editor.ui.cursor_dialog.hotspot_x = 0;
                                    editor.ui.cursor_dialog.hotspot_y = 0;
                                    editor.ui.cursor_dialog.preview_texture_size = None;
                                    (0, 0)
                                };
                                apply = Some(json!({
                                    "type": "picture", "src": src,
                                    "hotspot_x": hx, "hotspot_y": hy,
                                }));
                            }
                        }
                    });
            }
            if ui.button(crate::tl!("Import picture…")).clicked() {
                import_picture = true;
            }

            if let Some(src) = current_src.clone() {
                ui.separator();
                ui.heading(crate::tl!("Hotspot"));
                ui.label(crate::tl!(
                    "Click the picture to place the hotspot, or type its position in pixels."
                ));
                show_hotspot_picker(editor, ui, &src);
                // Numeric hotspot fields, clamped to the loaded picture.
                let max_x = editor
                    .ui
                    .cursor_dialog
                    .preview_texture_size
                    .map_or(8192, |(w, _)| w.saturating_sub(1).min(8192));
                let max_y = editor
                    .ui
                    .cursor_dialog
                    .preview_texture_size
                    .map_or(8192, |(_, h)| h.saturating_sub(1).min(8192));
                ui.horizontal(|ui| {
                    ui.label(crate::tl!("X"));
                    ui.add(egui::DragValue::new(&mut editor.ui.cursor_dialog.hotspot_x).range(0..=max_x));
                    ui.label(crate::tl!("Y"));
                    ui.add(egui::DragValue::new(&mut editor.ui.cursor_dialog.hotspot_y).range(0..=max_y));
                });
                let applied_hotspot = match &slide_cursor {
                    Some(SlideCursor::Picture {
                        hotspot_x,
                        hotspot_y,
                        ..
                    }) => Some((*hotspot_x, *hotspot_y)),
                    _ => None,
                };
                let wanted = (
                    editor.ui.cursor_dialog.hotspot_x,
                    editor.ui.cursor_dialog.hotspot_y,
                );
                if applied_hotspot != Some(wanted)
                    && ui.button(crate::tl!("Apply hotspot")).clicked()
                {
                    apply = Some(json!({
                        "type": "picture", "src": src,
                        "hotspot_x": wanted.0, "hotspot_y": wanted.1,
                    }));
                }
            }

            });
            dialog.footer(|ui| {
                if ui.button(crate::tl!("Close")).clicked() {
                    close = true;
                }
            });
        });

    if let Some(cursor) = apply {
        apply_cursor(editor, &slide_id, cursor);
    }
    if import_picture {
        editor.pending_image_pick = Some(crate::PendingImagePick::SlideCursor { slide: slide_id });
        requests.push(EditorRequest::PickImage);
    }
    if close || !open {
        editor.ui.show_cursor_window = false;
    }
}

/// The hotspot picker: the cursor picture at up to 192×160 points with the
/// hotspot marked; a click moves the (local, unapplied) hotspot there.
fn show_hotspot_picker(editor: &mut Editor, ui: &mut Ui, src: &str) {
    let p = coursecraft_render::palette(ui.ctx());
    let want = Vec2::new(160.0, 120.0);
    let (rect, response) = ui.allocate_exact_size(want, Sense::click());
    editor.ui.cursor_dialog.preview_rect = Some(rect);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(4), p.raised);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );

    let source = MemoryMediaSource::from_store(&editor.media);
    let loaded = match editor
        .media_cache
        .texture_for(ui.ctx(), src, &source, (256, 256))
    {
        coursecraft_render::MediaView::Ready { texture, size } => Some((texture.id(), size)),
        coursecraft_render::MediaView::Pending | coursecraft_render::MediaView::Failed(_) => None,
    };
    // An SVG texture reports its rasterised target box, not its natural
    // size; hotspots are authored in natural picture pixels, so resolve
    // those (the borrow of the texture ended with the match above).
    let loaded = loaded.map(|(texture_id, size)| {
        (
            texture_id,
            coursecraft_render::cursor_natural_size(&editor.media_cache, src, size),
        )
    });
    let mut dest = rect;
    let mut tex_size: Option<(u32, u32)> = None;
    if let Some((texture_id, size)) = loaded {
        editor.ui.cursor_dialog.preview_texture_size = Some(size);
        tex_size = Some(size);
        if let Some(fit) =
            coursecraft_render::paint::image_dest_rect(rect, (size.0 as f32, size.1 as f32), None)
        {
            dest = fit;
            ui.painter().image(
                texture_id,
                dest,
                coursecraft_render::paint::FULL_UV,
                Color32::WHITE,
            );
        }
    }
    editor.ui.cursor_dialog.preview_rect = Some(dest);

    if let Some((tex_w, tex_h)) = tex_size.filter(|(w, h)| *w > 0 && *h > 0) {
        let hx = editor
            .ui
            .cursor_dialog
            .hotspot_x
            .min(tex_w.saturating_sub(1));
        let hy = editor
            .ui
            .cursor_dialog
            .hotspot_y
            .min(tex_h.saturating_sub(1));
        let center = Pos2::new(
            dest.min.x + (hx as f32 + 0.5) / tex_w as f32 * dest.width(),
            dest.min.y + (hy as f32 + 0.5) / tex_h as f32 * dest.height(),
        );
        let accent = crate::cursor_dialog::hotspot_color(ui);
        let painter = ui.painter();
        painter.line_segment(
            [
                Pos2::new(center.x - 8.0, center.y),
                Pos2::new(center.x + 8.0, center.y),
            ],
            Stroke::new(1.5, accent),
        );
        painter.line_segment(
            [
                Pos2::new(center.x, center.y - 8.0),
                Pos2::new(center.x, center.y + 8.0),
            ],
            Stroke::new(1.5, accent),
        );
        painter.circle_stroke(center, 5.0, Stroke::new(1.5, accent));

        if response.clicked()
            && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
            && dest.contains(pos)
        {
            let fx = ((pos.x - dest.min.x) / dest.width().max(1.0)).clamp(0.0, 1.0);
            let fy = ((pos.y - dest.min.y) / dest.height().max(1.0)).clamp(0.0, 1.0);
            editor.ui.cursor_dialog.hotspot_x = (fx * tex_w as f32)
                .floor()
                .min(tex_w.saturating_sub(1) as f32)
                as u32;
            editor.ui.cursor_dialog.hotspot_y = (fy * tex_h as f32)
                .floor()
                .min(tex_h.saturating_sub(1) as f32)
                as u32;
        }
    }
}

fn hotspot_color(ui: &Ui) -> Color32 {
    coursecraft_render::palette(ui.ctx()).accent
}
