//! Timed word strip shown under transcribed audio/video clips on the Timeline.

use crate::Editor;
use crate::timeline::{CachedTimelineObject, OBJECT_ROW_HEIGHT, format_timeline_ms};
use coursecraft_course::{ClipMap, MediaCut, Transcript, TranscriptWord, Trim, sentence_spans};
use egui::{Align2, CornerRadius, FontId, Rect, Sense, Stroke, Ui, pos2};

/// How much of the transcript the word strip shows at the current zoom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordStripZoom {
    Words,
    Sentences,
    SentenceStarts,
}

/// Zoom regime for `pixels_per_second` of track width.
#[must_use]
pub fn zoom_mode(pixels_per_second: f32) -> WordStripZoom {
    if pixels_per_second >= 80.0 {
        WordStripZoom::Words
    } else if pixels_per_second >= 25.0 {
        WordStripZoom::Sentences
    } else {
        WordStripZoom::SentenceStarts
    }
}

/// One chip of the word strip, in slide timeline coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct WordStripItem {
    pub label: String,
    pub full_text: String,
    pub start_ms: u32,
    pub end_ms: u32,
    pub word_index: usize,
}

const MAX_WORD_SNAP_TARGETS: usize = 10_000;
const MIN_CHIP_LABEL_WIDTH: f32 = 24.0;

fn to_u32_ms(ms: u64) -> u32 {
    ms.min(u64::from(u32::MAX)) as u32
}

fn map_word_start_ms(
    word_ms: u64,
    clip_start_ms: u32,
    clip_end_ms: u32,
    map: &ClipMap,
) -> Option<u32> {
    if clip_end_ms < clip_start_ms {
        return None;
    }
    // A word starting at or past the clip's effective end has no
    // position the learner hears (this keeps the old trim-end drop).
    if map.effective_end_ms().is_some_and(|end| word_ms >= end) {
        return None;
    }
    // Words before the trim, inside a removed part, or past the clip
    // have no clip time and are not shown.
    let clip_ms = map.file_to_clip_ms(word_ms)?;
    let mapped = u64::from(clip_start_ms).saturating_add(clip_ms);
    if mapped < u64::from(clip_start_ms) || mapped > u64::from(clip_end_ms) {
        return None;
    }
    Some(to_u32_ms(mapped))
}

fn map_word_end_ms(
    word_ms: u64,
    start_ms: u32,
    clip_start_ms: u32,
    clip_end_ms: u32,
    map: &ClipMap,
) -> u32 {
    let clip_end = u64::from(clip_end_ms.max(clip_start_ms));
    // An end inside a removed part stops at that part's start (the
    // join in clip time); an end past the clip stops at its end.
    let end_file = map.removed_at(word_ms).map_or(word_ms, |cut| cut.start_ms);
    let end_file = map
        .effective_end_ms()
        .map_or(end_file, |end| end_file.min(end));
    let clip_ms = map
        .file_to_clip_ms(end_file)
        .or_else(|| map.file_to_clip_snapped_ms(end_file))
        .unwrap_or(0);
    let mapped = u64::from(clip_start_ms).saturating_add(clip_ms);
    to_u32_ms(mapped.min(clip_end)).max(start_ms)
}

/// Build the strip items for one clip, with no removed parts.
#[must_use]
pub fn build_word_strip_items(
    transcript: &Transcript,
    clip_start_ms: u32,
    clip_end_ms: u32,
    trim: Option<Trim>,
    pps: f32,
) -> Vec<WordStripItem> {
    build_word_strip_items_with_cuts(transcript, clip_start_ms, clip_end_ms, trim, &[], pps)
}

/// Build the strip items for one clip.
///
/// A word at file time `word_ms` lands at clip time through the clip's
/// [`ClipMap`] (trim start removed, removed parts taking no time), then
/// at `clip_start_ms` plus that on the slide timeline. Words with no
/// clip time — before the trim, inside a removed part, or at or past
/// the clip's end — are not shown; their neighbours sit at their clip
/// times, right after each join.
#[must_use]
pub fn build_word_strip_items_with_cuts(
    transcript: &Transcript,
    clip_start_ms: u32,
    clip_end_ms: u32,
    trim: Option<Trim>,
    cuts: &[MediaCut],
    pps: f32,
) -> Vec<WordStripItem> {
    if clip_end_ms < clip_start_ms {
        return Vec::new();
    }
    let map = ClipMap::new(trim, cuts, None);

    // Visible words (borrowed), keeping their index in the full transcript.
    let visible: Vec<(usize, &TranscriptWord, u32)> = transcript
        .words
        .iter()
        .enumerate()
        .filter_map(|(index, word)| {
            let start_ms = map_word_start_ms(word.start_ms, clip_start_ms, clip_end_ms, &map)?;
            Some((index, word, start_ms))
        })
        .collect();

    let mode = zoom_mode(pps);
    match mode {
        WordStripZoom::Words => visible
            .iter()
            .map(|(index, word, start_ms)| WordStripItem {
                label: word.text.clone(),
                full_text: word.text.clone(),
                start_ms: *start_ms,
                end_ms: map_word_end_ms(word.end_ms, *start_ms, clip_start_ms, clip_end_ms, &map),
                word_index: *index,
            })
            .collect(),
        WordStripZoom::Sentences | WordStripZoom::SentenceStarts => {
            let words_only: Vec<TranscriptWord> =
                visible.iter().map(|(_, w, _)| (*w).clone()).collect();
            let starts_mode = mode == WordStripZoom::SentenceStarts;
            sentence_spans(&words_only)
                .iter()
                .filter_map(|span| {
                    let first = visible.get(span.start_word)?;
                    let last = visible.get(span.end_word.checked_sub(1)?)?;
                    Some(WordStripItem {
                        label: if starts_mode {
                            span.preview_words.clone()
                        } else {
                            span.text.clone()
                        },
                        full_text: span.text.clone(),
                        start_ms: first.2,
                        end_ms: map_word_end_ms(
                            last.1.end_ms,
                            first.2,
                            clip_start_ms,
                            clip_end_ms,
                            &map,
                        ),
                        word_index: first.0,
                    })
                })
                .collect()
        }
    }
}

/// Every visible word start (slide timeline ms) of transcribed clips among
/// `objects`, sorted and deduplicated, capped so huge transcripts stay fast.
#[must_use]
pub fn collect_word_snap_ms(
    editor: &mut Editor,
    objects: &[CachedTimelineObject],
    duration_ms: u32,
) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    let raw_cap = MAX_WORD_SNAP_TARGETS * 2;
    for object in objects {
        if object.timing.start_ms > duration_ms {
            continue;
        }
        let Some(src) = object.media_src.as_deref() else {
            continue;
        };
        let Some(transcript) = editor.transcript_for(src) else {
            continue;
        };
        let clip_end = object.timing.end_ms.unwrap_or(duration_ms).min(duration_ms);
        if clip_end < object.timing.start_ms {
            continue;
        }
        let map = ClipMap::new(object.media_trim, &object.media_cuts, None);
        for word in &transcript.words {
            if let Some(start_ms) =
                map_word_start_ms(word.start_ms, object.timing.start_ms, clip_end, &map)
            {
                out.push(start_ms);
                if out.len() >= raw_cap {
                    break;
                }
            }
        }
        if out.len() >= raw_cap {
            break;
        }
    }
    out.sort_unstable();
    out.dedup();
    out.truncate(MAX_WORD_SNAP_TARGETS);
    out
}

struct ChipRenderCtx<'a> {
    ui: &'a mut Ui,
    bar_painter: &'a egui::Painter,
    palette: &'a coursecraft_render::Palette,
    object_id: &'a str,
    duration_ms: u32,
    playhead_ms: u32,
}

#[allow(clippy::too_many_arguments)]
fn render_word_chip(
    editor: &mut Editor,
    ctx: &mut ChipRenderCtx<'_>,
    label: &str,
    full_text: &str,
    start_ms: u32,
    end_ms: u32,
    word_index: usize,
    chip: Rect,
    last_label_right: &mut f32,
) {
    // Record every visible chip (clickable markers stay accurate); only
    // the label is skipped when chips would collide.
    editor
        .ui
        .timeline
        .word_chip_rects
        .push((ctx.object_id.to_owned(), word_index, chip));
    let response = ctx.ui.interact(
        chip,
        ctx.ui
            .scope_id()
            .with("timeline_word_chip")
            .with(ctx.object_id)
            .with(word_index),
        Sense::click(),
    );
    let time_text = format_timeline_ms(start_ms);
    let a11y_label = format!("{label} ({time_text})");
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, a11y_label.clone()));
    // Right-click (and Shift+F10) times the current selection to this word; it must
    // never select this clip or clear the focused bullet, so the menu is attached
    // here and nowhere else on the strip row.
    let item = WordStripItem {
        label: label.to_owned(),
        full_text: full_text.to_owned(),
        start_ms,
        end_ms,
        word_index,
    };
    response.context_menu(|ui| crate::timeline_menu::show_word_menu(editor, ui, &item));
    crate::timeline_menu::keyboard_menu(ctx.ui, &response, false, |ui| {
        crate::timeline_menu::show_word_menu(editor, ui, &item)
    });
    let hovered = response.hovered();
    let clicked = response.clicked();
    let response = response.on_hover_text(format!("{full_text} ({time_text})"));

    let at_playhead =
        ctx.playhead_ms >= start_ms && ctx.playhead_ms < end_ms.max(start_ms.saturating_add(1));
    let fill = if at_playhead || hovered {
        ctx.palette.accent_subtle
    } else {
        ctx.palette.hover
    };
    ctx.bar_painter
        .rect_filled(chip.shrink(1.0), CornerRadius::same(3), fill);
    if hovered {
        ctx.bar_painter.rect_stroke(
            chip.shrink(1.0),
            CornerRadius::same(3),
            Stroke::new(1.0, ctx.palette.accent),
            egui::StrokeKind::Inside,
        );
    }
    let show_label = chip.width() >= MIN_CHIP_LABEL_WIDTH && chip.min.x >= *last_label_right + 2.0;
    if show_label {
        *last_label_right = chip.max.x;
        coursecraft_render::ensure_family_coverage(
            ctx.bar_painter.ctx(),
            &egui::FontFamily::Proportional,
            label,
        );
        let mut job = egui::text::LayoutJob::simple_singleline(
            label.to_owned(),
            FontId::proportional(11.0),
            ctx.palette.text,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width((chip.width() - 4.0).max(0.0));
        let galley = ctx.bar_painter.layout_job(job);
        let pos = pos2(chip.min.x + 2.0, chip.center().y - galley.size().y * 0.5);
        ctx.bar_painter.galley(pos, galley, ctx.palette.text);
    }
    crate::widgets::paint_focus_ring(ctx.ui, chip.shrink(1.0), CornerRadius::same(3), &response);
    if clicked {
        // Seek without touching the selection or trapping egui keyboard focus
        // (which would block Space playback, C cue creation, and editor shortcuts).
        let target_ms = start_ms.min(ctx.duration_ms);
        editor.ui.timeline.playhead_ms = target_ms;
        let now_mono = editor.timeline_mono_ms;
        editor
            .timeline_playback
            .seek_to(target_ms, ctx.duration_ms, now_mono);
        ctx.ui.ctx().request_repaint();
    }
}

/// Render the word strip row directly below a transcribed clip's row.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_word_strip_row(
    editor: &mut Editor,
    ui: &mut Ui,
    painter: &egui::Painter,
    bar_painter: &egui::Painter,
    object: &CachedTimelineObject,
    indented: bool,
    row_y: f32,
    total_area: Rect,
    track_rect: Rect,
    visible_track: Rect,
    duration_ms: u32,
    track_width: f32,
) {
    if row_y + OBJECT_ROW_HEIGHT <= total_area.min.y || row_y >= total_area.max.y {
        return;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let row_rect = Rect::from_min_max(
        pos2(total_area.min.x, row_y),
        pos2(total_area.max.x, row_y + OBJECT_ROW_HEIGHT),
    );
    painter.rect_filled(row_rect, CornerRadius::ZERO, p.panel);
    painter.line_segment(
        [row_rect.left_bottom(), row_rect.right_bottom()],
        Stroke::new(1.0, p.border),
    );

    // Muted sub-label indented under the clip in the name column.
    let name_x = total_area.min.x
        + crate::timeline::GROUP_INDENT
        + if indented {
            crate::timeline::GROUP_INDENT
        } else {
            0.0
        };
    painter.text(
        pos2(name_x, row_rect.center().y),
        Align2::LEFT_CENTER,
        tl!("Transcript"),
        FontId::proportional(12.0),
        p.text_tertiary,
    );

    let Some(src) = object.media_src.clone() else {
        return;
    };
    let Some(transcript) = editor.transcript_for(&src) else {
        return;
    };
    if duration_ms == 0 || !track_width.is_finite() || track_width <= 0.0 {
        return;
    }
    if object.timing.start_ms > duration_ms {
        return;
    }
    let clip_end = object.timing.end_ms.unwrap_or(duration_ms).min(duration_ms);
    if clip_end < object.timing.start_ms {
        return;
    }
    let clip_viewport = visible_track.intersect(total_area);
    if !clip_viewport.is_positive() || !clip_viewport.is_finite() {
        return;
    }

    let pps = track_width / (duration_ms as f32 / 1000.0);
    let playhead_ms = editor.ui.timeline.playhead_ms;
    let ms_to_x =
        |ms: u32| -> f32 { track_rect.min.x + (ms as f32 / duration_ms as f32) * track_width };
    let mut chip_ctx = ChipRenderCtx {
        ui,
        bar_painter,
        palette: &p,
        object_id: &object.id,
        duration_ms,
        playhead_ms,
    };
    let mut last_label_right = f32::NEG_INFINITY;

    if zoom_mode(pps) == WordStripZoom::Words {
        // Cull words against the visible horizontal range before allocating
        // per-chip strings so zoomed-in huge transcripts stay fast.
        let map = ClipMap::new(object.media_trim, &object.media_cuts, None);
        for (word_index, word) in transcript.words.iter().enumerate() {
            let Some(start_ms) =
                map_word_start_ms(word.start_ms, object.timing.start_ms, clip_end, &map)
            else {
                continue;
            };
            let end_ms = map_word_end_ms(
                word.end_ms,
                start_ms,
                object.timing.start_ms,
                clip_end,
                &map,
            );
            let chip_x1 = ms_to_x(start_ms);
            let chip_x2 = ms_to_x(end_ms).max(chip_x1 + 2.0);
            if chip_x2 <= clip_viewport.min.x || chip_x1 >= clip_viewport.max.x {
                continue;
            }
            let chip = Rect::from_min_max(
                pos2(chip_x1, row_y + 4.0),
                pos2(chip_x2, row_y + OBJECT_ROW_HEIGHT - 4.0),
            )
            .intersect(clip_viewport);
            if !chip.is_positive() || !chip.is_finite() {
                continue;
            }
            render_word_chip(
                editor,
                &mut chip_ctx,
                &word.text,
                &word.text,
                start_ms,
                end_ms,
                word_index,
                chip,
                &mut last_label_right,
            );
        }
    } else {
        let items = build_word_strip_items_with_cuts(
            &transcript,
            object.timing.start_ms,
            clip_end,
            object.media_trim,
            &object.media_cuts,
            pps,
        );
        for item in &items {
            let chip_x1 = ms_to_x(item.start_ms);
            let chip_x2 = ms_to_x(item.end_ms).max(chip_x1 + 2.0);
            if chip_x2 <= clip_viewport.min.x || chip_x1 >= clip_viewport.max.x {
                continue;
            }
            let chip = Rect::from_min_max(
                pos2(chip_x1, row_y + 4.0),
                pos2(chip_x2, row_y + OBJECT_ROW_HEIGHT - 4.0),
            )
            .intersect(clip_viewport);
            if !chip.is_positive() || !chip.is_finite() {
                continue;
            }
            render_word_chip(
                editor,
                &mut chip_ctx,
                &item.label,
                &item.full_text,
                item.start_ms,
                item.end_ms,
                item.word_index,
                chip,
                &mut last_label_right,
            );
        }
    }
}
