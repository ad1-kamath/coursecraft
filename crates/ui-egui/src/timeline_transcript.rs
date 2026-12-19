//! Timed word strip shown under transcribed audio/video clips on the Timeline.

use crate::Editor;
use crate::timeline::{CachedTimelineObject, OBJECT_ROW_HEIGHT, format_timeline_ms};
use coursecraft_course::{Transcript, Trim, sentence_spans};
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

/// Build the strip items for one clip.
///
/// A word at media time `word_ms` (with `trim_start_ms` removed) lands at
/// `clip_start_ms + word_ms - trim_start_ms` on the slide timeline. Words
/// whose mapped start falls outside `[clip_start_ms, clip_end_ms]`, or at or
/// after the trim end, are dropped.
#[must_use]
pub fn build_word_strip_items(
    transcript: &Transcript,
    clip_start_ms: u32,
    clip_end_ms: u32,
    trim: Option<Trim>,
    pps: f32,
) -> Vec<WordStripItem> {
    let trim_start = trim.map_or(0, |t| t.start_ms);
    let trim_end = trim.and_then(|t| t.end_ms);
    let clip_end = u64::from(clip_end_ms.max(clip_start_ms));

    let map_start = |word_ms: u64| -> Option<u32> {
        if word_ms < trim_start {
            return None;
        }
        if let Some(end) = trim_end
            && word_ms >= end
        {
            return None;
        }
        let mapped = u64::from(clip_start_ms).saturating_add(word_ms.saturating_sub(trim_start));
        if mapped < u64::from(clip_start_ms) || mapped > clip_end {
            return None;
        }
        Some(to_u32_ms(mapped))
    };
    let map_end = |word_ms: u64, start_ms: u32| -> u32 {
        let mapped = u64::from(clip_start_ms).saturating_add(word_ms.saturating_sub(trim_start));
        to_u32_ms(mapped.min(clip_end)).max(start_ms)
    };

    // Visible words, keeping their index in the full transcript.
    let mut visible: Vec<(usize, coursecraft_course::TranscriptWord, u32)> = Vec::new();
    for (index, word) in transcript.words.iter().enumerate() {
        if let Some(start_ms) = map_start(word.start_ms) {
            visible.push((index, word.clone(), start_ms));
        }
    }

    match zoom_mode(pps) {
        WordStripZoom::Words => visible
            .iter()
            .map(|(index, word, start_ms)| WordStripItem {
                label: word.text.clone(),
                full_text: word.text.clone(),
                start_ms: *start_ms,
                end_ms: map_end(word.end_ms, *start_ms),
                word_index: *index,
            })
            .collect(),
        WordStripZoom::Sentences | WordStripZoom::SentenceStarts => {
            let words_only: Vec<coursecraft_course::TranscriptWord> =
                visible.iter().map(|(_, w, _)| w.clone()).collect();
            let starts_mode = zoom_mode(pps) == WordStripZoom::SentenceStarts;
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
                        end_ms: map_end(last.1.end_ms, first.2),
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
    for object in objects {
        let Some(src) = object.media_src.as_deref() else {
            continue;
        };
        let Some(transcript) = editor.transcript_for(src) else {
            continue;
        };
        let clip_end = object.timing.end_ms.unwrap_or(duration_ms);
        // Words mode (pps 120) so every word start is a snap target.
        for item in build_word_strip_items(
            &transcript,
            object.timing.start_ms,
            clip_end,
            object.media_trim,
            120.0,
        ) {
            out.push(item.start_ms);
            if out.len() >= MAX_WORD_SNAP_TARGETS * 2 {
                break;
            }
        }
        if out.len() >= MAX_WORD_SNAP_TARGETS * 2 {
            break;
        }
    }
    out.sort_unstable();
    out.dedup();
    out.truncate(MAX_WORD_SNAP_TARGETS);
    out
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
    let pps = track_width / (duration_ms as f32 / 1000.0);
    let clip_end = object.timing.end_ms.unwrap_or(duration_ms);
    let items = build_word_strip_items(
        &transcript,
        object.timing.start_ms,
        clip_end,
        object.media_trim,
        pps,
    );
    let playhead_ms = editor.ui.timeline.playhead_ms;
    let ms_to_x =
        |ms: u32| -> f32 { track_rect.min.x + (ms as f32 / duration_ms as f32) * track_width };

    let mut last_label_right = f32::NEG_INFINITY;
    for item in &items {
        let chip_x1 = ms_to_x(item.start_ms);
        let chip_x2 = ms_to_x(item.end_ms).max(chip_x1 + 2.0);
        let chip = Rect::from_min_max(
            pos2(chip_x1, row_y + 4.0),
            pos2(chip_x2, row_y + OBJECT_ROW_HEIGHT - 4.0),
        )
        .intersect(visible_track);
        if !chip.is_positive() || !chip.is_finite() {
            continue;
        }
        // Record every visible chip (clickable markers stay accurate); only
        // the label is skipped when chips would collide.
        editor
            .ui
            .timeline
            .word_chip_rects
            .push((object.id.clone(), item.word_index, chip));
        let response = ui.interact(
            chip,
            ui.scope_id()
                .with("timeline_word_chip")
                .with(&object.id)
                .with(item.word_index),
            Sense::click(),
        );
        let time_text = format_timeline_ms(item.start_ms);
        let a11y_label = format!("{} ({})", item.label, time_text);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, a11y_label.clone())
        });
        let hovered = response.hovered();
        let clicked = response.clicked();
        response.on_hover_text(format!("{} ({})", item.full_text, time_text));

        let at_playhead = playhead_ms >= item.start_ms
            && playhead_ms < item.end_ms.max(item.start_ms.saturating_add(1));
        let fill = if at_playhead || hovered {
            p.accent_subtle
        } else {
            p.hover
        };
        bar_painter.rect_filled(chip.shrink(1.0), CornerRadius::same(3), fill);
        if hovered {
            bar_painter.rect_stroke(
                chip.shrink(1.0),
                CornerRadius::same(3),
                Stroke::new(1.0, p.accent),
                egui::StrokeKind::Inside,
            );
        }
        let show_label =
            chip.width() >= MIN_CHIP_LABEL_WIDTH && chip.min.x >= last_label_right + 2.0;
        if show_label {
            last_label_right = chip.max.x;
            let mut job = egui::text::LayoutJob::simple_singleline(
                item.label.clone(),
                FontId::proportional(11.0),
                p.text,
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width((chip.width() - 4.0).max(0.0));
            let galley = bar_painter.layout_job(job);
            let pos = pos2(chip.min.x + 2.0, chip.center().y - galley.size().y * 0.5);
            bar_painter.galley(pos, galley, p.text);
        }
        if clicked {
            // Seek without touching the selection.
            editor.ui.timeline.playhead_ms = item.start_ms;
            let now_mono = editor.timeline_mono_ms;
            editor
                .timeline_playback
                .seek_to(item.start_ms, duration_ms, now_mono);
            ui.ctx().request_repaint();
        }
    }
}
