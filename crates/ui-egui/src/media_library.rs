//! Media Library window: every file in the project's media store in one place.
//!
//! The list lives outside `course.json`, so Import, Replace and Delete change
//! only the editor's media store. They are not undoable; the window says so.

use crate::dialog::Dialog;
use coursecraft_course::{MediaReference, media_references};
use coursecraft_render::{Icon, MediaView, RADIUS_SM, SIZE_SMALL, icon, palette};
use egui::{
    Align, Align2, Button, Color32, Context, FontFamily, FontId, Grid, Label, Layout, Rect,
    RichText, ScrollArea, Sense, TextEdit, Ui, pos2, vec2,
};

use crate::{Editor, EditorRequest, MemoryMediaSource};

/// The kind filter in the Media Library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaKindFilter {
    #[default]
    All,
    Images,
    Audio,
    Video,
    Lottie,
    Fonts,
    Captions,
    Web,
    Documents,
    Other,
}

impl MediaKindFilter {
    /// Every filter, in combo order.
    pub const ALL: &'static [Self] = &[
        Self::All,
        Self::Images,
        Self::Audio,
        Self::Video,
        Self::Lottie,
        Self::Fonts,
        Self::Captions,
        Self::Web,
        Self::Documents,
        Self::Other,
    ];

    /// The combo label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Images => "Images",
            Self::Audio => "Audio",
            Self::Video => "Video",
            Self::Lottie => "Lottie",
            Self::Fonts => "Fonts",
            Self::Captions => "Captions",
            Self::Web => "Web",
            Self::Documents => "Documents",
            Self::Other => "Other",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::All | Self::Other | Self::Documents => Icon::Article,
            Self::Images => Icon::Image,
            Self::Audio => Icon::Headphones,
            Self::Video => Icon::VideoCamera,
            Self::Lottie => Icon::Sparkle,
            Self::Fonts => Icon::TextAa,
            Self::Captions => Icon::Subtitles,
            Self::Web => Icon::Link,
        }
    }
}

/// A pending Delete command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DeleteTarget {
    Selected(String),
    Unused,
}

/// Media Library filter and selection state, held in `UiState`.
#[derive(Debug, Clone, Default)]
pub struct MediaLibraryState {
    pub filter: String,
    pub kind: MediaKindFilter,
    pub selected: Option<String>,
    pub scroll_to_selected: bool,
    pub(crate) confirm: Option<DeleteTarget>,
}

/// Open the Media Library window, clear active filters, and reveal `src`.
pub fn reveal(editor: &mut Editor, src: &str) {
    editor.ui.show_media_library = true;
    editor.ui.media_library.filter.clear();
    editor.ui.media_library.kind = MediaKindFilter::All;
    editor.ui.media_library.selected = Some(src.to_owned());
    editor.ui.media_library.scroll_to_selected = true;
    editor.ui.media_library.confirm = None;
}

enum Action {
    Import,
    Insert(String),
    Replace(String),
    Export(String),
    DeleteSelected(String),
    DeleteUnused,
}

/// Draw the Media Library window when it is open.
pub fn show_media_library(editor: &mut Editor, ctx: &Context) {
    if !editor.ui.show_media_library {
        return;
    }
    let mut open = true;
    let mut close = false;
    let mut action = None;
    let has_confirm = editor.ui.media_library.confirm.is_some();
    Dialog::new(tl!("Media library"))
        .id(egui::Id::unique("media_library_window"))
        .open(&mut open)
        .close_on_escape(!has_confirm)
        .default_size(vec2(720.0, 560.0))
        .resizable(true)
        .show_with_footer(ctx, |dialog| {
            dialog.body_unscrolled(|ui| {
                action = window_body(editor, ui);
            });
            dialog.footer(|ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if crate::primary_button(ui, crate::tl!("Close")).clicked() {
                            close = true;
                        }
                    });
                });
            });
        });
    editor.ui.show_media_library = open && !close;
    if !open || close {
        editor.ui.media_library.confirm = None;
        return;
    }
    apply(editor, action);
    show_confirm(editor, ctx);
}

fn window_body(editor: &mut Editor, ui: &mut Ui) -> Option<Action> {
    let p = palette(ui.ctx());
    editor
        .ui
        .media_refs_cache
        .ensure(editor.session.revision, &editor.session.course);
    let references = std::sync::Arc::clone(&editor.ui.media_refs_cache.references);
    let licences = protected_sidecars(editor);
    let mut action = None;
    let has_slide = !editor.ui.master_view
        && editor
            .session
            .course
            .slide(&editor.selection.slide)
            .is_some();

    let desktop_file_ops = editor.file_ops_available && !cfg!(target_arch = "wasm32");

    ui.horizontal(|ui| {
        let import = ui.add_enabled(desktop_file_ops, Button::new(tl!("Import…")));
        let import = if desktop_file_ops {
            import
        } else {
            import.on_disabled_hover_text(tl!("Available in the desktop app"))
        };
        if import.clicked() {
            action = Some(Action::Import);
        }

        let selected = editor.ui.media_library.selected.clone();
        let insertable = selected
            .as_deref()
            .is_some_and(|src| insert_kind(kind_for(src)));
        let insert = ui.add_enabled(insertable && has_slide, Button::new(tl!("Insert on slide")));
        let insert = if editor.ui.master_view {
            insert.on_disabled_hover_text(tl!("Not available in slide masters"))
        } else if !has_slide {
            insert.on_disabled_hover_text(tl!("Select a slide first"))
        } else if !insertable {
            insert.on_disabled_hover_text(tl!("Select an image, audio, video or Lottie file"))
        } else {
            insert
        };
        if insert.clicked()
            && let Some(src) = selected.clone()
        {
            action = Some(Action::Insert(src));
        }

        let replace = ui.add_enabled(
            selected.is_some() && desktop_file_ops,
            Button::new(tl!("Replace file…")),
        );
        let replace = if !desktop_file_ops {
            replace.on_disabled_hover_text(tl!("Available in the desktop app"))
        } else if selected.is_none() {
            replace.on_disabled_hover_text(tl!("Select a file to replace"))
        } else {
            replace
        };
        if replace.clicked()
            && let Some(src) = selected.clone()
        {
            action = Some(Action::Replace(src));
        }

        let exportable = selected
            .as_deref()
            .is_some_and(|src| editor.media.contains(src) && !src.ends_with('/'));
        let export = ui.add_enabled(exportable, Button::new(tl!("Save to disk…")));
        let export = if selected.is_none() {
            export.on_disabled_hover_text(tl!("Select a file to save"))
        } else if !exportable {
            export.on_disabled_hover_text(tl!("This entry has no file to save"))
        } else {
            export.on_hover_text(tl!("Save a copy of this file to your computer"))
        };
        if export.clicked()
            && let Some(src) = selected.clone()
        {
            action = Some(Action::Export(src));
        }

        let selected_unused = selected.as_deref().is_some_and(|src| {
            editor.media.contains(src) && used_count(&references, &licences, src) == 0
        });
        let delete_reason = if selected.is_none() {
            tl!("Select an unused file to delete")
        } else {
            tl!("Delete is only available for files nothing uses")
        };
        let delete = crate::quiet_button_enabled(
            ui,
            tl!("Delete"),
            crate::QuietTone::Danger,
            selected_unused,
            delete_reason,
        );
        if delete.clicked()
            && let Some(src) = selected.clone()
        {
            action = Some(Action::DeleteSelected(src));
        }

        let has_unused = editor
            .media
            .iter()
            .any(|(src, _)| used_count(&references, &licences, src) == 0);
        if crate::quiet_button_enabled(
            ui,
            tl!("Delete unused"),
            crate::QuietTone::Danger,
            has_unused,
            tl!("Every file is used"),
        )
        .clicked()
        {
            action = Some(Action::DeleteUnused);
        }
    });

    ui.horizontal(|ui| {
        ui.label(tl!("Filter"));
        ui.add(
            TextEdit::singleline(&mut editor.ui.media_library.filter)
                .hint_text(tl!("File name"))
                .desired_width(240.0),
        );
        ui.label(tl!("Kind"));
        crate::widgets::styled_combo(ui, "media_library_kind", 120.0)
            .selected_text(crate::tl!(editor.ui.media_library.kind.label()))
            .show_ui(ui, |ui| {
                for kind in MediaKindFilter::ALL {
                    ui.selectable_value(
                        &mut editor.ui.media_library.kind,
                        *kind,
                        crate::tl!(kind.label()),
                    );
                }
            });
    });

    let filter = editor.ui.media_library.filter.trim().to_ascii_lowercase();
    let kind_filter = editor.ui.media_library.kind;
    let mut selected = editor.ui.media_library.selected.clone();
    let rows: Vec<(String, usize, MediaKindFilter)> = editor
        .media
        .iter()
        .map(|(src, bytes)| (src.clone(), bytes.len(), kind_for(src)))
        .collect();

    let selected_places: Vec<MediaReference> = editor
        .ui
        .media_library
        .selected
        .as_deref()
        .map(|src| {
            references
                .iter()
                .filter(|reference| {
                    reference_matches(&reference.src, src)
                        || (licences.contains(src)
                            && src.strip_suffix(coursecraft_course::TRANSCRIPT_SIDECAR_SUFFIX)
                                == Some(reference.src.as_str()))
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let places_reserve = if editor.media.is_empty() { 0.0 } else { 148.0 };
    let footer_reserve = 58.0;
    let table_height = (ui.available_height() - places_reserve - footer_reserve).max(120.0);

    ui.add_space(4.0);
    if rows.is_empty() {
        let empty_msg = if desktop_file_ops {
            tl!(
                "No media files in this course yet. Use Import… to add images, audio, video, or fonts."
            )
        } else {
            tl!(
                "No media files in this course yet. Insert images, audio, or video on a slide to add them here."
            )
        };
        ui.label(RichText::new(empty_msg).color(p.text_secondary));
        ui.add_space(4.0);
    } else {
        ScrollArea::vertical()
            .id_salt("media_library_table")
            .auto_shrink([false, false])
            .min_scrolled_height(table_height)
            .max_height(table_height)
            .show(ui, |ui| {
                #[cfg(test)]
                crate::scroll_audit::record_scroll(
                    ui.ctx(),
                    ui.layer_id(),
                    ui.clip_rect(),
                    true,
                    false,
                );
                let name_max_w = (ui.available_width() - 260.0).max(160.0);
                let mut visible_count = 0usize;
                Grid::new("media_library_rows")
                    .num_columns(5)
                    .striped(true)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("");
                        ui.strong(tl!("Name"));
                        ui.strong(tl!("Kind"));
                        ui.strong(tl!("Size"));
                        ui.strong(tl!("Used by"));
                        ui.end_row();
                        for (src, size, kind) in &rows {
                            if kind_filter != MediaKindFilter::All && *kind != kind_filter {
                                continue;
                            }
                            if !filter.is_empty() && !src.to_ascii_lowercase().contains(&filter) {
                                continue;
                            }
                            visible_count += 1;
                            let is_selected = selected.as_deref() == Some(src.as_str());
                            let row_bg_idx = ui.painter().add(egui::Shape::Noop);
                            let thumb_resp = paint_thumbnail(editor, ui, src, *kind, is_selected);
                            let name_resp = ui
                                .scope(|ui| {
                                    ui.set_max_width(name_max_w);
                                    ui.add(Button::selectable(is_selected, src.as_str()).truncate())
                                        .on_hover_text(src.as_str())
                                })
                                .inner;
                            if is_selected && editor.ui.media_library.scroll_to_selected {
                                name_resp.scroll_to_me(Some(egui::Align::Center));
                                editor.ui.media_library.scroll_to_selected = false;
                            }
                            let kind_resp =
                                ui.add(Label::new(crate::tl!(kind.label())).sense(Sense::click()));
                            let size_resp =
                                ui.add(Label::new(format_size(*size)).sense(Sense::click()));
                            let used_resp = ui.add(
                                Label::new(crate::i18n::translate_with(
                                    "Used by {count}",
                                    &[(
                                        "count",
                                        &crate::i18n::format_integer(used_count(
                                            &references,
                                            &licences,
                                            src,
                                        )),
                                    )],
                                ))
                                .sense(Sense::click()),
                            );
                            let row_hovered = thumb_resp.hovered()
                                || name_resp.hovered()
                                || kind_resp.hovered()
                                || size_resp.hovered()
                                || used_resp.hovered();
                            let row_pressed = thumb_resp.is_pointer_button_down_on()
                                || name_resp.is_pointer_button_down_on()
                                || kind_resp.is_pointer_button_down_on()
                                || size_resp.is_pointer_button_down_on()
                                || used_resp.is_pointer_button_down_on();
                            if row_hovered {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let p = palette(ui.ctx());
                            let row_bg = if row_pressed {
                                Some(p.pressed)
                            } else if is_selected {
                                Some(p.accent_subtle)
                            } else if row_hovered {
                                Some(p.hover_raised)
                            } else {
                                None
                            };
                            if let Some(bg) = row_bg {
                                let row_rect = thumb_resp
                                    .rect
                                    .union(name_resp.rect)
                                    .union(kind_resp.rect)
                                    .union(size_resp.rect)
                                    .union(used_resp.rect);
                                ui.painter().set(
                                    row_bg_idx,
                                    egui::Shape::rect_filled(
                                        row_rect,
                                        egui::CornerRadius::same(RADIUS_SM as u8),
                                        bg,
                                    ),
                                );
                            }
                            if is_selected || row_hovered {
                                let thumb_border = if is_selected {
                                    p.accent
                                } else {
                                    p.border_strong
                                };
                                ui.painter().rect_stroke(
                                    thumb_resp.rect,
                                    egui::CornerRadius::same(RADIUS_SM as u8),
                                    egui::Stroke::new(1.0, thumb_border),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            let row_clicked = thumb_resp.clicked()
                                || name_resp.clicked()
                                || kind_resp.clicked()
                                || size_resp.clicked()
                                || used_resp.clicked();
                            let row_double_clicked = thumb_resp.double_clicked()
                                || name_resp.double_clicked()
                                || kind_resp.double_clicked()
                                || size_resp.double_clicked()
                                || used_resp.double_clicked();
                            if row_clicked {
                                editor.ui.media_library.selected = Some(src.clone());
                                selected = Some(src.clone());
                            }
                            if row_double_clicked && insert_kind(*kind) && has_slide {
                                editor.ui.media_library.selected = Some(src.clone());
                                selected = Some(src.clone());
                                action = Some(Action::Insert(src.clone()));
                            }
                            ui.end_row();
                        }
                    });
                if visible_count == 0 && !rows.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(tl!("No media files match the filter."))
                            .color(p.text_secondary),
                    );
                }
            });
    }

    ui.add_space(4.0);
    if editor.ui.media_library.selected.is_some() {
        if selected_places.is_empty() {
            let label = if editor
                .ui
                .media_library
                .selected
                .as_ref()
                .is_some_and(|src| licences.contains(src))
            {
                tl!("This file is kept with its media asset.")
            } else {
                tl!("Nothing uses this file yet.")
            };
            ui.label(RichText::new(label).color(p.text_secondary));
        } else {
            ui.label(RichText::new(tl!("Places using this file")).strong());
            ScrollArea::vertical()
                .id_salt("media_library_places")
                .max_height(120.0)
                .show(ui, |ui| {
                    #[cfg(test)]
                    crate::scroll_audit::record_scroll(
                        ui.ctx(),
                        ui.layer_id(),
                        ui.clip_rect(),
                        true,
                        false,
                    );
                    for reference in selected_places {
                        if ui.button(&reference.place).clicked() {
                            go_to_place(editor, &reference);
                        }
                    }
                });
        }
    }

    ui.separator();
    let total: u64 = editor
        .media
        .iter()
        .map(|(_, bytes)| u64::try_from(bytes.len()).unwrap_or(u64::MAX))
        .fold(0u64, u64::saturating_add);
    ui.horizontal(|ui| {
        ui.label(crate::i18n::trn_count(
            editor.media.len(),
            "{n} file",
            "{n} files",
        ));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(crate::i18n::translate_with(
                "Total {size}",
                &[("size", &format_size_usize(total))],
            ));
        });
    });
    ui.label(
        RichText::new(tl!("File operations are not undoable."))
            .size(SIZE_SMALL)
            .color(p.text_tertiary),
    );

    action
}

fn apply(editor: &mut Editor, action: Option<Action>) {
    let Some(action) = action else {
        return;
    };
    match action {
        Action::Import => editor.request(EditorRequest::PickMediaFiles),
        Action::Insert(src) => insert_on_slide(editor, &src),
        Action::Replace(src) => editor.request(EditorRequest::ReplaceMediaFile { src }),
        Action::Export(src) => editor.request(EditorRequest::ExportMedia { src }),
        Action::DeleteSelected(src) => {
            let references = media_references(&editor.session.course);
            let licences = protected_sidecars(editor);
            if editor.media.contains(&src) && used_count(&references, &licences, &src) == 0 {
                editor.ui.media_library.confirm = Some(DeleteTarget::Selected(src));
            } else {
                editor.set_status(tl!("That file is used; remove its references first."));
            }
        }
        Action::DeleteUnused => {
            if unused_srcs(editor).is_empty() {
                editor.set_status(tl!("Every file is used."));
            } else {
                editor.ui.media_library.confirm = Some(DeleteTarget::Unused);
            }
        }
    }
}

fn show_confirm(editor: &mut Editor, ctx: &Context) {
    let Some(target) = editor.ui.media_library.confirm.clone() else {
        return;
    };
    let to_delete = match &target {
        DeleteTarget::Selected(src) => {
            let references = media_references(&editor.session.course);
            let licences = protected_sidecars(editor);
            if editor.media.contains(src) && used_count(&references, &licences, src) == 0 {
                vec![src.clone()]
            } else {
                Vec::new()
            }
        }
        DeleteTarget::Unused => unused_srcs(editor),
    };
    if to_delete.is_empty() {
        editor.ui.media_library.confirm = None;
        return;
    }
    let count = to_delete.len();
    let mut open = true;
    let mut confirmed = false;
    let mut cancel = false;
    Dialog::new(tl!("Delete files"))
        .id(egui::Id::unique("media_library_delete_confirm"))
        .open(&mut open)
        .width(340.0)
        .show(ctx, |ui| {
            ui.label(crate::i18n::I18N.trn(
                crate::i18n::current(),
                u64::try_from(count).unwrap_or(u64::MAX),
                "Delete {n} file? This cannot be undone.",
                "Delete {n} files? This cannot be undone.",
            ));
            ui.horizontal(|ui| {
                if crate::destructive_action_button(ui, tl!("Delete")).clicked() {
                    confirmed = true;
                }
                if ui.button(tl!("Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
    if confirmed {
        editor
            .media
            .retain(|(src, _)| !to_delete.iter().any(|deleted| deleted == src));
        editor.media_cache = coursecraft_render::MediaCache::new();
        editor.clear_transcript_cache();
        if editor
            .ui
            .media_library
            .selected
            .as_ref()
            .is_some_and(|selected| to_delete.contains(selected))
        {
            editor.ui.media_library.selected = None;
        }
        editor.mark_media_changed();
        let count_u64 = u64::try_from(count).unwrap_or(u64::MAX);
        editor.set_status(crate::i18n::I18N.trn(
            crate::i18n::current(),
            count_u64,
            "Deleted {n} file. File operations are not undoable.",
            "Deleted {n} files. File operations are not undoable.",
        ));
        editor.ui.media_library.confirm = None;
    } else if cancel || !open {
        editor.ui.media_library.confirm = None;
    }
}

fn insert_on_slide(editor: &mut Editor, src: &str) {
    if editor.ui.master_view {
        return;
    }
    let slide_id = editor.selection.slide.clone();
    if slide_id.is_empty() || editor.session.course.slide(&slide_id).is_none() {
        return;
    }
    let kind = kind_for(src);
    let (kind_json, (mut width, mut height)) = match kind {
        MediaKindFilter::Images => {
            let (width, height) = editor.natural_image_size(src).unwrap_or((320.0, 180.0));
            (
                serde_json::json!({ "type": "image", "src": src, "alt": "" }),
                (width, height),
            )
        }
        MediaKindFilter::Audio => (
            serde_json::json!({ "type": "audio", "src": src, "autoplay": false }),
            (48.0, 48.0),
        ),
        MediaKindFilter::Video => (
            serde_json::json!({ "type": "video", "src": src, "autoplay": false }),
            (640.0, 360.0),
        ),
        MediaKindFilter::Lottie => {
            let size = editor
                .media
                .iter()
                .find(|(name, _)| name == src)
                .and_then(|(_, bytes)| coursecraft_render::parse_info(bytes).ok())
                .map_or((320.0, 180.0), |info| {
                    (info.width as f32, info.height as f32)
                });
            (serde_json::json!({ "type": "lottie", "src": src }), size)
        }
        _ => return,
    };
    let slide_size = editor.session.course.slide_size;
    let slide_w = slide_size.w.max(1) as f32;
    let slide_h = slide_size.h.max(1) as f32;
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        width = 320.0;
        height = 180.0;
    }
    if (width > slide_w || height > slide_h) && slide_w > 0.0 && slide_h > 0.0 {
        let scale = (slide_w / width).min(slide_h / height);
        width = (width * scale).round().max(1.0);
        height = (height * scale).round().max(1.0);
    }
    let x = ((slide_w - width) * 0.5).max(0.0).round();
    let y = ((slide_h - height) * 0.5).max(0.0).round();
    let mut params = serde_json::json!({
        "slide": slide_id,
        "kind": kind_json,
        "frame": {
            "x": x,
            "y": y,
            "w": width.round().max(1.0),
            "h": height.round().max(1.0),
        },
    });
    if let Some(layer) = &editor.selection.layer {
        params["layer"] = serde_json::json!(layer);
    }
    let fit_media_kind = match kind {
        MediaKindFilter::Audio => Some(coursecraft_playback::MediaKind::Audio),
        MediaKindFilter::Video => Some(coursecraft_playback::MediaKind::Video),
        _ => None,
    };
    let fitted = fit_media_kind.and_then(|mk| {
        editor
            .media_fit_step(&slide_id, editor.selection.layer.as_deref(), mk, src)
            .map(|(step, ms)| (mk, step, ms))
    });
    let result = if let Some((_, fit_step, _)) = &fitted {
        editor
            .run_batch(&[("object.add".to_owned(), params), fit_step.clone()])
            .and_then(|mut results| results.drain(..).next())
    } else {
        editor.run("object.add", params)
    };
    if let Some(id) = result
        .as_ref()
        .and_then(|value| value.get("id"))
        .and_then(serde_json::Value::as_str)
    {
        editor.selection.set_many([id.to_owned()]);
    }
    if result.is_some() {
        if let Some((mk, _, duration_ms)) = fitted {
            editor.note_timeline_fitted(editor.selection.layer.is_some(), mk, duration_ms);
        } else {
            editor.set_status(crate::i18n::translate_with(
                "Inserted “{src}”.",
                &[("src", &crate::i18n::ltr(src))],
            ));
        }
    }
}

fn go_to_place(editor: &mut Editor, reference: &MediaReference) {
    let Some(slide) = reference.slide.as_deref() else {
        return;
    };
    editor.ui.story_view = false;
    if editor.session.course.master(slide).is_some() {
        editor.enter_master_view();
    } else {
        editor.leave_master_view();
    }
    crate::status::navigate_to_audit_finding(
        &editor.session.course,
        &mut editor.selection,
        Some(slide),
        reference.object.as_deref(),
    );
    if !editor.ui.master_view
        && let Some(state_name) = crate::status::state_name_from_place(&reference.place)
    {
        editor.preview_navigated_state(state_name);
    }
}

fn paint_thumbnail(
    editor: &mut Editor,
    ui: &mut Ui,
    src: &str,
    kind: MediaKindFilter,
    selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            craft_i18n::fmt(crate::tl!("Select media {name}"), &[("name", src)]),
        )
    });
    let p = palette(ui.ctx());
    let fill = if selected {
        p.accent_subtle
    } else if response.hovered() {
        p.hover_raised
    } else {
        p.hover
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(RADIUS_SM as u8), fill);
    if kind == MediaKindFilter::Images {
        let source = MemoryMediaSource::from_store(&editor.media);
        if let MediaView::Ready { texture, size } =
            editor
                .media_cache
                .texture_for(ui.ctx(), src, &source, (40, 40))
        {
            let dest = coursecraft_render::paint::image_dest_rect(
                rect,
                (size[0] as f32, size[1] as f32),
                None,
            )
            .unwrap_or(rect);
            ui.painter().image(
                texture.id(),
                dest,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            return response;
        }
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon(kind.icon(), 22.0).text().to_owned(),
        FontId::new(22.0, FontFamily::Name("phosphor".into())),
        p.text_secondary,
    );
    response
}

pub(crate) fn kind_for(src: &str) -> MediaKindFilter {
    let extension = src
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "svgz" => MediaKindFilter::Images,
        "mp3" | "wav" | "ogg" | "m4a" | "aac" | "flac" => MediaKindFilter::Audio,
        "mp4" | "webm" | "mov" | "m4v" => MediaKindFilter::Video,
        "json" | "lottie" => MediaKindFilter::Lottie,
        "ttf" | "otf" | "woff" | "woff2" | "ttc" | "otc" => MediaKindFilter::Fonts,
        "vtt" => MediaKindFilter::Captions,
        "html" | "htm" | "css" | "js" | "mjs" => MediaKindFilter::Web,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "rtf" | "odt"
        | "csv" | "zip" => MediaKindFilter::Documents,
        _ => MediaKindFilter::Other,
    }
}

fn insert_kind(kind: MediaKindFilter) -> bool {
    matches!(
        kind,
        MediaKindFilter::Images
            | MediaKindFilter::Audio
            | MediaKindFilter::Video
            | MediaKindFilter::Lottie
    )
}

fn reference_matches(reference: &str, src: &str) -> bool {
    reference == src || (reference.ends_with('/') && src.starts_with(reference))
}

/// Optional font licences and transcripts belong to referenced media.
fn protected_sidecars(editor: &Editor) -> std::collections::BTreeSet<String> {
    let course = &editor.session.course;
    let mut keys = coursecraft_course::font_licence_keys(course);
    keys.extend(coursecraft_course::transcript_sidecar_keys(course));
    keys
}

fn used_count(
    references: &[MediaReference],
    licences: &std::collections::BTreeSet<String>,
    src: &str,
) -> usize {
    let refs = references
        .iter()
        .filter(|reference| reference_matches(&reference.src, src))
        .count();
    refs.saturating_add(usize::from(licences.contains(src)))
}

pub(crate) fn unused_srcs(editor: &Editor) -> Vec<String> {
    let references = media_references(&editor.session.course);
    let licences = protected_sidecars(editor);
    editor
        .media
        .iter()
        .filter(|(src, _)| used_count(&references, &licences, src) == 0)
        .map(|(src, _)| src.clone())
        .collect()
}

fn format_size(bytes: usize) -> String {
    format_size_usize(u64::try_from(bytes).unwrap_or(u64::MAX))
}

fn format_size_usize(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let bytes = bytes as f64;
    if bytes < MB {
        format!("{:.1} KB", bytes / KB)
    } else {
        format!("{:.1} MB", bytes / MB)
    }
}
