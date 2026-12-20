//! Sync to narration dialog (M101 t9): match slide text and bullets to a
//! transcribed clip's word timings, edit the proposed times, and apply them
//! to the course in one `slide.sync_to_transcript` undo step.

use coursecraft_course::{
    MAX_PARAGRAPH_STARTS, Object, ObjectKind, Sequence, SyncTarget, Transcript, TranscriptWord,
    Trim, bullet_paragraph_texts, plan_sync,
};
use egui::{RichText, TextEdit};
use serde_json::{Value as Json, json};

use crate::Editor;
use crate::dialog::Dialog;

use crate::properties::parse_clip_time;

/// One proposed start time (object-level, or one bullet) in the dialog.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncNarrationRow {
    pub object_id: String,
    pub object_name: String,
    pub part: Option<usize>,
    pub item_text: String,
    pub matched_phrase: String,
    pub proposed_ms: Option<u32>,
    pub time_input: String,
    pub include: bool,
    pub score: f32,
    pub flagged: bool,
    pub enable_by_paragraph: bool,
}

/// Modal state for the Sync to narration dialog.
#[derive(Debug, Clone, Default)]
pub struct SyncNarrationState {
    pub open: bool,
    pub slide_id: String,
    pub layer_id: Option<String>,
    pub clip_object_id: String,
    pub available_clips: Vec<(String, String)>,
    pub rows: Vec<SyncNarrationRow>,
    pub error: Option<String>,
}

fn clip_src(obj: &Object) -> Option<&str> {
    match &obj.kind {
        ObjectKind::Audio { src, .. } | ObjectKind::Video { src, .. } if !src.trim().is_empty() => {
            Some(src.as_str())
        }
        _ => None,
    }
}

fn clip_trim(obj: &Object) -> Option<Trim> {
    match &obj.kind {
        ObjectKind::Audio { trim, .. } | ObjectKind::Video { trim, .. } => *trim,
        _ => None,
    }
}

/// Filter `transcript` to words audible inside `clip`'s trim and timeline
/// window, shifting each kept word's timestamps by `trim.start_ms` so
/// `plan_sync(..., clip.timing.start_ms)` maps them to slide timeline time.
fn visible_clip_transcript(transcript: &Transcript, clip: &Object) -> Transcript {
    let trim = clip_trim(clip);
    let trim_start = trim.map_or(0, |t| t.start_ms);
    let trim_end = trim.and_then(|t| t.end_ms);
    let clip_start = u64::from(clip.timing.start_ms);
    let clip_end = clip.timing.end_ms;
    let words = if clip_end.is_some_and(|end| end < clip.timing.start_ms) {
        Vec::new()
    } else {
        transcript
            .words
            .iter()
            .filter_map(|w| {
                if w.start_ms < trim_start {
                    return None;
                }
                if trim_end.is_some_and(|e| w.start_ms >= e) {
                    return None;
                }
                let shifted_start = w.start_ms - trim_start;
                if clip_end
                    .is_some_and(|end| clip_start.saturating_add(shifted_start) > u64::from(end))
                {
                    return None;
                }
                let effective_end = trim_end.map_or(w.end_ms, |e| w.end_ms.min(e));
                let shifted_end = effective_end.saturating_sub(trim_start).max(shifted_start);
                Some(TranscriptWord {
                    text: w.text.clone(),
                    start_ms: shifted_start,
                    end_ms: shifted_end,
                    confidence: w.confidence,
                })
            })
            .collect()
    };
    Transcript {
        schema_version: transcript.schema_version,
        model: transcript.model.clone(),
        aligner: transcript.aligner.clone(),
        language: transcript.language.clone(),
        duration_ms: transcript.duration_ms.saturating_sub(trim_start),
        words,
    }
}

fn owner_objects(editor: &Editor, slide_id: &str, layer_id: Option<&str>) -> Vec<Object> {
    let Some(slide) = editor.session.course.slide(slide_id) else {
        return Vec::new();
    };
    match layer_id {
        Some(lid) => slide
            .layer(lid)
            .map_or_else(Vec::new, |layer| layer.objects.clone()),
        None => slide.objects.clone(),
    }
}

/// Transcribed Audio/Video clips on the editor's current slide/layer owner,
/// as `(object_id, display_name)`.
pub(crate) fn transcribed_clips(
    editor: &mut Editor,
    slide_id: &str,
    layer_id: Option<&str>,
) -> Vec<(String, String)> {
    let objects = owner_objects(editor, slide_id, layer_id);
    let mut out = Vec::new();
    for obj in &objects {
        let Some(src) = clip_src(obj) else { continue };
        if editor.transcript_for(src).is_some() {
            let name = if obj.name.trim().is_empty() {
                src.to_owned()
            } else {
                obj.name.clone()
            };
            out.push((obj.id.clone(), name));
        }
    }
    out
}

/// Whether the editor's current slide/layer owner has a transcribed clip.
pub(crate) fn slide_has_transcribed_clip(editor: &mut Editor) -> bool {
    let slide_id = editor.selection.slide.clone();
    let layer_id = editor.selection.layer.clone();
    !transcribed_clips(editor, &slide_id, layer_id.as_deref()).is_empty()
}

fn format_sync_time(ms: u64) -> String {
    let minutes = ms / 60_000;
    let seconds = (ms / 1000) % 60;
    let millis = ms % 1000;
    if millis.is_multiple_of(100) {
        format!("{minutes}:{seconds:02}.{}", millis / 100)
    } else {
        format!("{minutes}:{seconds:02}.{millis:03}")
    }
}

impl SyncNarrationRow {
    /// Commit the typed time text (on blur/Enter, never mid-keystroke) into
    /// `proposed_ms`. Returns `false` when the text is not a valid time.
    pub fn commit_time_input(&mut self) -> bool {
        if self.time_input.trim().is_empty() {
            return self.proposed_ms.is_some();
        }
        match parse_clip_time(&self.time_input) {
            Some(ms) => {
                self.proposed_ms = Some(u32::try_from(ms).unwrap_or(u32::MAX));
                true
            }
            None => false,
        }
    }

    /// The effective start time for Apply: a freshly typed value wins over the
    /// proposal, so clicking Apply right after typing still works.
    #[must_use]
    pub fn effective_ms(&self) -> Option<u32> {
        if self.time_input.trim().is_empty() {
            return self.proposed_ms;
        }
        parse_clip_time(&self.time_input).map(|ms| u32::try_from(ms).unwrap_or(u32::MAX))
    }
}

impl Editor {
    /// Open Sync to narration for the current slide/layer, matching its text
    /// against `preferred_clip_id` (or the first transcribed clip).
    pub fn open_sync_to_narration(&mut self, preferred_clip_id: Option<&str>) {
        let slide_id = self.selection.slide.clone();
        let layer_id = self.selection.layer.clone();
        let available_clips = transcribed_clips(self, &slide_id, layer_id.as_deref());
        let clip_object_id = preferred_clip_id
            .filter(|id| available_clips.iter().any(|(cid, _)| cid == id))
            .map(ToOwned::to_owned)
            .or_else(|| available_clips.first().map(|(id, _)| id.clone()))
            .unwrap_or_default();
        let mut state = SyncNarrationState {
            open: true,
            slide_id,
            layer_id,
            clip_object_id,
            available_clips,
            rows: Vec::new(),
            error: None,
        };
        if state.clip_object_id.is_empty() {
            state.error =
                Some(tl!("Transcribe an audio or video clip on this slide first.").to_owned());
        } else {
            self.recompute_sync_rows(&mut state);
        }
        self.ui.sync_narration = state;
    }

    /// (Re)build the proposal rows for `state.clip_object_id`.
    pub(crate) fn recompute_sync_rows(&mut self, state: &mut SyncNarrationState) {
        let objects = owner_objects(self, &state.slide_id, state.layer_id.as_deref());
        let Some(clip) = objects.iter().find(|o| o.id == state.clip_object_id) else {
            state.error = Some(tl!("The selected clip is no longer on this slide.").to_owned());
            state.rows.clear();
            return;
        };
        let Some(src) = clip_src(clip).map(ToOwned::to_owned) else {
            state.error = Some(tl!("The selected clip has no media file.").to_owned());
            state.rows.clear();
            return;
        };
        let Some(transcript) = self.transcript_for(&src) else {
            state.error = Some(tl!("No transcript is available for this clip.").to_owned());
            state.rows.clear();
            return;
        };
        let visible_transcript = visible_clip_transcript(&transcript, clip);
        let clip_start = clip.timing.start_ms;
        let selected = self.selection.ids();
        let is_text_bearing = |obj: &Object| {
            obj.kind
                .paragraph_animation_text()
                .is_some_and(|t| !t.trim().is_empty())
        };
        let selected_text: Vec<&Object> = objects
            .iter()
            .filter(|obj| selected.contains(&obj.id) && is_text_bearing(obj))
            .collect();
        let candidates: Vec<&Object> = if selected_text.is_empty() {
            objects.iter().filter(|obj| is_text_bearing(obj)).collect()
        } else {
            selected_text
        };

        // Expand candidates into per-bullet or object-level targets, mirroring
        // the engine's `object_targets` expansion.
        struct Expanded {
            object_id: String,
            object_name: String,
            part: Option<usize>,
            text: String,
            enable_by_paragraph: bool,
            locked: bool,
        }
        let mut expanded: Vec<Expanded> = Vec::new();
        for obj in &candidates {
            let Some(text) = obj.kind.paragraph_animation_text() else {
                continue;
            };
            let by_paragraph = obj
                .entrance
                .as_ref()
                .is_some_and(|a| a.sequence == Sequence::ByParagraph);
            let paras = bullet_paragraph_texts(&text);
            let bulleted = paras.iter().filter(|p| !p.trim().is_empty()).count() > 1;
            if by_paragraph || bulleted {
                let enable = bulleted && !by_paragraph;
                let mut part = 0usize;
                for para in &paras {
                    if para.trim().is_empty() {
                        continue;
                    }
                    expanded.push(Expanded {
                        object_id: obj.id.clone(),
                        object_name: obj.name.clone(),
                        part: Some(part),
                        text: para.clone(),
                        enable_by_paragraph: enable,
                        locked: obj.locked,
                    });
                    part += 1;
                }
            } else {
                expanded.push(Expanded {
                    object_id: obj.id.clone(),
                    object_name: obj.name.clone(),
                    part: None,
                    text: text.into_owned(),
                    enable_by_paragraph: false,
                    locked: obj.locked,
                });
            }
        }

        let targets: Vec<SyncTarget> = expanded
            .iter()
            .map(|e| SyncTarget {
                object_id: e.object_id.clone(),
                part: e.part,
                text: e.text.clone(),
            })
            .collect();
        let proposals = plan_sync(&targets, &visible_transcript, clip_start);
        state.rows = proposals
            .into_iter()
            .zip(&expanded)
            .map(|(proposal, e)| SyncNarrationRow {
                object_id: e.object_id.clone(),
                object_name: e.object_name.clone(),
                part: e.part,
                item_text: e.text.clone(),
                matched_phrase: proposal.matched_phrase.clone(),
                proposed_ms: proposal.start_ms,
                time_input: proposal
                    .start_ms
                    .map_or_else(String::new, |ms| format_sync_time(u64::from(ms))),
                include: !e.locked && !proposal.flagged && proposal.start_ms.is_some(),
                score: proposal.score,
                flagged: proposal.flagged,
                enable_by_paragraph: e.enable_by_paragraph,
            })
            .collect();
        if state.rows.is_empty() {
            state.error = Some(tl!("No text on this slide to sync.").to_owned());
        } else {
            state.error = None;
        }
    }

    /// Build the `slide.sync_to_transcript` entries from the included rows,
    /// grouping bullets per object with monotonic paragraph starts.
    pub fn sync_entries(&self) -> Result<Vec<Json>, String> {
        let state = &self.ui.sync_narration;
        let owner_obj = |object_id: &str| -> Option<&Object> {
            let slide = self.session.course.slide(&state.slide_id)?;
            let list = match state.layer_id.as_deref() {
                Some(lid) => &slide.layer(lid)?.objects,
                None => &slide.objects,
            };
            list.iter().find(|o| o.id == object_id)
        };
        // Preserve first-seen object order. Locked objects are skipped even
        // if a row somehow carries include=true.
        let mut order: Vec<String> = Vec::new();
        for row in &state.rows {
            let locked = owner_obj(&row.object_id).is_some_and(|obj| obj.locked);
            if row.include && !locked && !order.contains(&row.object_id) {
                order.push(row.object_id.clone());
            }
        }
        let mut entries = Vec::new();
        for object_id in &order {
            let rows: Vec<&SyncNarrationRow> = state
                .rows
                .iter()
                .filter(|r| &r.object_id == object_id && r.include)
                .collect();
            if rows.is_empty() {
                continue;
            }
            let mut times: Vec<(Option<usize>, u32, bool)> = Vec::new();
            for row in &rows {
                let Some(ms) = row.effective_ms() else {
                    return Err(tl!("Enter a valid start time for every included item.").to_owned());
                };
                times.push((row.part, ms, row.enable_by_paragraph));
            }
            if rows.iter().all(|r| r.part.is_none()) {
                let (_, ms, _) = times[0];
                entries.push(json!({ "object": object_id, "start_ms": ms }));
            } else {
                let mut by_part: std::collections::BTreeMap<usize, u32> =
                    std::collections::BTreeMap::new();
                for (part, ms, _) in &times {
                    if let Some(p) = *part {
                        by_part.insert(p, *ms);
                    }
                }
                let Some((&first_part, &first_included_ms)) = by_part.first_key_value() else {
                    continue;
                };
                let Some((&max_part, _)) = by_part.last_key_value() else {
                    continue;
                };
                if max_part >= MAX_PARAGRAPH_STARTS {
                    return Err(tl!("Too many bullets to sync.").to_owned());
                }
                let target_obj = owner_obj(object_id).ok_or_else(|| {
                    tl!("The selected object is no longer on this slide.").to_owned()
                })?;
                let existing_obj_start = target_obj.timing.start_ms;
                let total_parts = target_obj
                    .kind
                    .paragraph_animation_text()
                    .map_or(0, |text| coursecraft_course::bullet_paragraph_count(&text));
                if max_part >= total_parts || total_parts > MAX_PARAGRAPH_STARTS {
                    return Err(tl!("Too many bullets to sync.").to_owned());
                }
                let anim = target_obj.entrance.as_ref();
                let duration = anim.map_or(500, |a| a.duration_ms);
                let mut absolute =
                    if let Some(starts) = anim.and_then(|a| a.custom_paragraph_starts()) {
                        let mut sorted = starts.to_vec();
                        sorted.sort_unstable();
                        (0..total_parts)
                            .map(|i| {
                                coursecraft_course::resolve_paragraph_start_ms(&sorted, i, duration)
                            })
                            .collect()
                    } else {
                        coursecraft_course::even_paragraph_starts_ms(total_parts, duration)
                    };
                for (part, start) in absolute.iter_mut().enumerate() {
                    *start = by_part
                        .get(&part)
                        .copied()
                        .unwrap_or_else(|| existing_obj_start.saturating_add(*start));
                }
                let obj_start = if first_part == 0 {
                    first_included_ms
                } else {
                    existing_obj_start
                };
                if !absolute.is_sorted() || absolute.first().is_some_and(|ms| *ms < obj_start) {
                    return Err(tl!("Bullet starts must be in order. Adjust the selected times or include the conflicting bullets.").to_owned());
                }
                let starts: Vec<u32> = absolute.into_iter().map(|ms| ms - obj_start).collect();
                let enable = rows.iter().any(|r| r.enable_by_paragraph);
                let mut entry = json!({
                    "object": object_id,
                    "start_ms": obj_start,
                    "paragraph_starts_ms": starts,
                });
                if enable {
                    entry["enable_by_paragraph"] = json!(true);
                }
                entries.push(entry);
            }
        }
        Ok(entries)
    }

    /// Apply the included rows as ONE `slide.sync_to_transcript` command.
    pub fn apply_sync_to_narration(&mut self) -> bool {
        let locked_ids: std::collections::HashSet<String> = {
            let state = &self.ui.sync_narration;
            let slide = self.session.course.slide(&state.slide_id);
            let objects = match (slide, state.layer_id.as_deref()) {
                (Some(slide), Some(lid)) => slide
                    .layer(lid)
                    .map_or_else(Vec::new, |layer| layer.objects.clone()),
                (Some(slide), None) => slide.objects.clone(),
                (None, _) => Vec::new(),
            };
            objects
                .iter()
                .filter(|obj| obj.locked)
                .map(|obj| obj.id.clone())
                .collect()
        };
        for row in &mut self.ui.sync_narration.rows {
            // Validate typed times without rewriting the buffer mid-edit; a
            // typed value is read by `effective_ms` at apply time. Locked
            // rows are skipped, so their times are not required.
            if row.include && !locked_ids.contains(&row.object_id) && row.effective_ms().is_none() {
                self.ui.sync_narration.error =
                    Some(tl!("Enter a valid start time for every included item.").to_owned());
                return false;
            }
        }
        let entries = match self.sync_entries() {
            Ok(entries) => entries,
            Err(msg) => {
                self.ui.sync_narration.error = Some(msg);
                return false;
            }
        };
        if entries.is_empty() {
            self.ui.sync_narration.error =
                Some(tl!("Select at least one matched item to sync.").to_owned());
            return false;
        }
        let slide_id = self.ui.sync_narration.slide_id.clone();
        let layer_id = self.ui.sync_narration.layer_id.clone();
        let mut params = json!({ "slide": slide_id, "entries": entries });
        if let Some(layer) = &layer_id {
            params["layer"] = json!(layer);
        }
        if self.run("slide.sync_to_transcript", params).is_none() {
            let msg = self
                .ui
                .last_error
                .as_ref()
                .map(|(m, _)| m.clone())
                .unwrap_or_else(|| tl!("Could not sync to narration.").to_owned());
            self.ui.sync_narration.error = Some(msg);
            return false;
        }
        self.ui.sync_narration = SyncNarrationState::default();
        self.set_status(tl!("Synced to narration"));
        true
    }
}

/// Close the Sync to narration dialog without applying anything.
pub fn close_sync_narration(editor: &mut Editor) {
    editor.ui.sync_narration = SyncNarrationState::default();
}

/// Draw the Sync to narration modal window when open.
pub fn show_sync_narration_window(editor: &mut Editor, ctx: &egui::Context) {
    if !editor.ui.sync_narration.open {
        return;
    }
    let mut open = true;
    let mut apply = false;
    let mut cancel = false;
    let mut switch_clip: Option<String> = None;
    let locked_ids: std::collections::HashSet<String> = {
        let state = &editor.ui.sync_narration;
        let slide = editor.session.course.slide(&state.slide_id);
        let objects = match (slide, state.layer_id.as_deref()) {
            (Some(slide), Some(lid)) => slide
                .layer(lid)
                .map_or_else(Vec::new, |layer| layer.objects.clone()),
            (Some(slide), None) => slide.objects.clone(),
            (None, _) => Vec::new(),
        };
        objects
            .iter()
            .filter(|obj| obj.locked)
            .map(|obj| obj.id.clone())
            .collect()
    };

    Dialog::new(tl!("Sync to narration"))
        .id(egui::Id::unique("sync_to_narration_dialog"))
        .width(600.0)
        .open(&mut open)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                let state = &mut editor.ui.sync_narration;
                let p = coursecraft_render::palette(ctx);

                if state.available_clips.len() > 1 {
                    let clips = state.available_clips.clone();
                    let current = state.clip_object_id.clone();
                    let selected_name = clips
                        .iter()
                        .find(|(id, _)| id == &current)
                        .map_or_else(|| current.clone(), |(_, name)| name.clone());
                    ui.horizontal(|ui| {
                        ui.label(tl!("Clip"));
                        egui::ComboBox::from_id_salt("sync_narration_clip_picker")
                            .selected_text(selected_name)
                            .show_ui(ui, |ui| {
                                for (id, name) in &clips {
                                    if ui.selectable_label(id == &current, name).clicked()
                                        && id != &current
                                    {
                                        switch_clip = Some(id.clone());
                                    }
                                }
                            });
                    });
                    ui.add_space(coursecraft_render::SPACE_SM);
                }

                if state.rows.is_empty() {
                    if state.error.is_none() {
                        ui.weak(tl!("No text on this slide to sync."));
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [24.0, 18.0],
                            egui::Label::new(RichText::new(tl!("Use")).strong()),
                        );
                        ui.label(RichText::new(tl!("Text")).strong());
                    });
                    ui.separator();
                    // The body scrolls as a whole, so rows just stack inside it.
                    for (idx, row) in state.rows.iter_mut().enumerate() {
                        let locked = locked_ids.contains(&row.object_id);
                        row_card(ui, row, idx, &p, locked);
                    }
                }

                if let Some(error) = state.error.as_deref() {
                    ui.add_space(coursecraft_render::SPACE_SM);
                    ui.colored_label(p.danger, error);
                }
            });

            dialog.footer(|ui| {
                ui.horizontal(|ui| {
                    if crate::primary_button(ui, tl!("Apply")).clicked() {
                        apply = true;
                    }
                    if ui.button(tl!("Cancel")).clicked() {
                        cancel = true;
                    }
                });
            });
        });

    if let Some(clip_id) = switch_clip {
        let mut state = std::mem::take(&mut editor.ui.sync_narration);
        state.clip_object_id = clip_id;
        editor.recompute_sync_rows(&mut state);
        editor.ui.sync_narration = state;
    }
    if apply {
        let _ = editor.apply_sync_to_narration();
    } else if !open || cancel {
        close_sync_narration(editor);
    }
}

fn row_card(
    ui: &mut egui::Ui,
    row: &mut SyncNarrationRow,
    idx: usize,
    p: &coursecraft_render::Palette,
    locked: bool,
) {
    let name = if row.object_name.trim().is_empty() {
        row.object_id.as_str()
    } else {
        row.object_name.as_str()
    };
    let label = match row.part {
        Some(part) => craft_i18n::fmt(
            tl!("{name} — bullet {number}"),
            &[
                ("name", name),
                ("number", &part.saturating_add(1).to_string()),
            ],
        ),
        None => name.to_owned(),
    };
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(4))
        .inner_margin(6.0)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add_enabled(
                    !locked,
                    egui::Checkbox::new(&mut row.include, RichText::new(&label).strong()),
                )
                .on_disabled_hover_text(tl!(
                    "Locked objects cannot be synced. Unlock the object to change it."
                ));
                if locked {
                    ui.weak(tl!("Locked"));
                }
            });
            ui.label(RichText::new(&row.item_text).color(p.text_secondary));
            ui.horizontal(|ui| {
                if row.flagged {
                    ui.label(
                        RichText::new(if row.score >= 0.55 && row.proposed_ms.is_some() {
                            tl!("Check word timing")
                        } else {
                            tl!("Not matched")
                        })
                        .background_color(p.warning)
                        .color(egui::Color32::BLACK),
                    );
                }
                if !row.matched_phrase.is_empty() && (!row.flagged || row.score >= 0.55) {
                    ui.label(RichText::new(&row.matched_phrase).color(p.text_secondary));
                }
                ui.label(tl!("Start"));
                // Plain string buffer validated on commit (blur/Enter via
                // `lost_focus`, or at Apply): typing is never rewritten
                // mid-keystroke. This is the string-buffer equivalent of a
                // numeric field's `.update_while_editing(false)`.
                let response = ui
                    .add_enabled(
                        !locked,
                        TextEdit::singleline(&mut row.time_input)
                            .desired_width(90.0)
                            .hint_text("0:00.0")
                            .id_salt(("sync_narration_start", idx, row.object_id.clone())),
                    )
                    .on_disabled_hover_text(tl!(
                        "Locked objects cannot be synced. Unlock the object to change it."
                    ));
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_label(craft_i18n::fmt(
                        tl!("Start time for {name}"),
                        &[("name", &label)],
                    ));
                });
                let committed = response.lost_focus()
                    || (response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                if committed {
                    let prev_ms = row.proposed_ms;
                    if row.commit_time_input() {
                        if let Some(ms) = row.proposed_ms {
                            row.time_input = format_sync_time(u64::from(ms));
                        }
                        if !locked && row.proposed_ms != prev_ms && row.proposed_ms.is_some() {
                            row.include = true;
                        }
                    }
                }
            });
        });
    ui.add_space(4.0);
}
