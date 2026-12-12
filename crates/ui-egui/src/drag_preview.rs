//! Live canvas preview for property `DragValue` and `Slider` controls.
//!
//! While a drag field is being dragged or edited, it submits its exact engine
//! command(s) for single-slide scratch evaluation via
//! [`coursecraft_engine::Session::preview_slide_commands`]. The real `Course`,
//! `revision`, dirty flag, and undo history stay untouched until the user
//! commits on release / Enter / blur; pressing Escape cancels and restores the
//! original value.

use coursecraft_course::Slide;
use serde_json::Value as Json;

fn pending_id() -> egui::Id {
    egui::Id::unique("coursecraft_drag_preview_pending")
}

fn cancelled_id() -> egui::Id {
    egui::Id::unique("coursecraft_drag_preview_cancelled")
}

#[derive(Clone, Debug)]
struct PendingSubmission {
    widget_id: egui::Id,
    slide_id: String,
    commands: Vec<(&'static str, Json)>,
    pass: u64,
}

#[derive(Clone, Copy, Debug)]
struct CancelledDrag {
    widget_id: egui::Id,
    pass: u64,
}

#[derive(Clone, Copy, Debug)]
struct ActiveDrag<N> {
    origin: N,
    cancelled: bool,
    dirty: bool,
}

/// Phase of a live-previewable drag or numeric edit interaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DragPhase {
    Idle,
    Preview,
    Commit,
    Cancelled,
}

#[derive(Debug)]
struct ActivePreview {
    revision: u64,
    widget_id: egui::Id,
    slide_id: String,
    commands: Vec<(&'static str, Json)>,
    slide: Slide,
    seq: u64,
}

/// Editor state for live drag previews on the authoring canvas.
#[derive(Debug, Default)]
pub(crate) struct DragPreviewState {
    active: Option<ActivePreview>,
    next_seq: u64,
    last_canvas_pass: Option<u64>,
    #[allow(dead_code)]
    after_canvas: bool,
    shown_on_canvas: bool,
}

impl DragPreviewState {
    pub(crate) fn clear(&mut self) {
        self.active = None;
        self.after_canvas = false;
        self.shown_on_canvas = false;
    }

    pub(crate) fn is_active(&self) -> bool {
        self.active.is_some()
    }

    pub(crate) fn seq_for(&self, revision: u64, slide_id: &str) -> Option<u64> {
        self.active
            .as_ref()
            .filter(|a| a.revision == revision && a.slide_id == slide_id)
            .map(|a| a.seq)
    }

    pub(crate) fn slide_for(&self, revision: u64, slide_id: &str) -> Option<&Slide> {
        self.active
            .as_ref()
            .filter(|a| a.revision == revision && a.slide_id == slide_id)
            .map(|a| &a.slide)
    }

    pub(crate) fn note_canvas_pass(&mut self, pass: u64, shown: bool) {
        self.last_canvas_pass = Some(pass);
        self.shown_on_canvas = shown;
    }

    pub(crate) fn sync(
        &mut self,
        ctx: &egui::Context,
        session: &mut coursecraft_engine::Session,
        active_slide: &str,
    ) {
        let pass = ctx.cumulative_pass_nr();
        if cancelled_this_pass(ctx, pass) {
            let needs_repaint = self.shown_on_canvas;
            self.clear();
            if needs_repaint {
                ctx.request_repaint();
            }
            return;
        }

        let pending = ctx.data(|d| d.get_temp::<PendingSubmission>(pending_id()));
        let Some(sub) = pending else {
            if self.active.is_some() {
                let needs_repaint = self.shown_on_canvas;
                self.clear();
                if needs_repaint {
                    ctx.request_repaint();
                }
            }
            return;
        };

        let from_prev_after_canvas =
            self.last_canvas_pass == Some(sub.pass) && sub.pass + 1 == pass;
        if sub.pass != pass && !from_prev_after_canvas {
            ctx.data_mut(|d| d.remove::<PendingSubmission>(pending_id()));
            let needs_repaint = self.shown_on_canvas;
            self.clear();
            if needs_repaint {
                ctx.request_repaint();
            }
            return;
        }

        self.after_canvas = self.last_canvas_pass == Some(sub.pass);

        if sub.slide_id != active_slide || sub.commands.is_empty() {
            self.clear();
            return;
        }

        let already_cached = self.active.as_ref().is_some_and(|a| {
            a.revision == session.revision
                && a.widget_id == sub.widget_id
                && a.slide_id == sub.slide_id
                && a.commands == sub.commands
        });
        if already_cached {
            return;
        }

        let Some(slide) = session.preview_slide_commands(&sub.slide_id, &sub.commands) else {
            self.active = None;
            return;
        };
        self.next_seq = self.next_seq.wrapping_add(1).max(1);
        self.active = Some(ActivePreview {
            revision: session.revision,
            widget_id: sub.widget_id,
            slide_id: sub.slide_id,
            commands: sub.commands,
            slide,
            seq: self.next_seq,
        });
    }
}

pub(crate) fn submit_preview(
    ctx: &egui::Context,
    widget_id: egui::Id,
    slide_id: &str,
    commands: Vec<(&'static str, Json)>,
) {
    if commands.is_empty() {
        clear_preview_for(ctx, widget_id);
        return;
    }
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        d.insert_temp(
            pending_id(),
            PendingSubmission {
                widget_id,
                slide_id: slide_id.to_owned(),
                commands,
                pass,
            },
        );
    });
}

pub(crate) fn clear_preview_for(ctx: &egui::Context, widget_id: egui::Id) {
    ctx.data_mut(|d| {
        let belongs = d
            .get_temp::<PendingSubmission>(pending_id())
            .is_some_and(|sub| sub.widget_id == widget_id);
        if belongs {
            d.remove::<PendingSubmission>(pending_id());
        }
    });
}

fn mark_cancelled(ctx: &egui::Context, widget_id: egui::Id) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        d.insert_temp(cancelled_id(), CancelledDrag { widget_id, pass });
    });
}

fn is_widget_cancelled(ctx: &egui::Context, widget_id: egui::Id) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| {
        d.get_temp::<CancelledDrag>(cancelled_id())
            .is_some_and(|c| c.widget_id == widget_id && (c.pass == pass || c.pass + 1 == pass))
    })
}

fn clear_cancelled_for(ctx: &egui::Context, widget_id: egui::Id) {
    ctx.data_mut(|d| {
        let belongs = d
            .get_temp::<CancelledDrag>(cancelled_id())
            .is_some_and(|c| c.widget_id == widget_id);
        if belongs {
            d.remove::<CancelledDrag>(cancelled_id());
        }
    });
}

pub(crate) fn cancel_active_drag(ctx: &egui::Context) -> bool {
    let target = ctx.data_mut(|d| {
        let sub = d.get_temp::<PendingSubmission>(pending_id());
        if let Some(sub) = sub {
            d.remove::<PendingSubmission>(pending_id());
            return Some(sub.widget_id);
        }
        None
    });
    let widget_id = target.or_else(|| ctx.dragged_id());
    if let Some(id) = widget_id {
        mark_cancelled(ctx, id);
        true
    } else {
        false
    }
}

pub(crate) fn cancelled_this_pass(ctx: &egui::Context, pass: u64) -> bool {
    ctx.data(|d| {
        d.get_temp::<CancelledDrag>(cancelled_id())
            .is_some_and(|c| c.pass == pass)
    })
}

/// Track a `DragValue` or `Slider` across a drag or focused keyboard edit.
pub(crate) fn track_drag_value<N: Copy + PartialEq + Send + Sync + 'static>(
    ui: &egui::Ui,
    resp: &egui::Response,
    value: &mut N,
    original: N,
) -> DragPhase {
    let state_id = resp.id.with("live_drag_state");
    let ctx = ui.ctx();

    if resp.drag_started() || resp.gained_focus() {
        clear_cancelled_for(ctx, resp.id);
        ctx.data_mut(|d| {
            d.insert_temp(
                state_id,
                ActiveDrag {
                    origin: original,
                    cancelled: false,
                    dirty: resp.changed(),
                },
            );
        });
    } else if resp.dragged() {
        ctx.data_mut(|d| {
            d.get_temp_mut_or(
                state_id,
                ActiveDrag {
                    origin: original,
                    cancelled: false,
                    dirty: resp.changed(),
                },
            );
        });
    }

    let esc = ui.input(|i| i.key_pressed(egui::Key::Escape)) || is_widget_cancelled(ctx, resp.id);

    if resp.dragged() {
        let mut state = ctx
            .data(|d| d.get_temp::<ActiveDrag<N>>(state_id))
            .unwrap_or(ActiveDrag {
                origin: original,
                cancelled: false,
                dirty: resp.changed(),
            });
        if esc || state.cancelled {
            state.cancelled = true;
            *value = state.origin;
            ctx.data_mut(|d| d.insert_temp(state_id, state));
            mark_cancelled(ctx, resp.id);
            clear_preview_for(ctx, resp.id);
            return DragPhase::Cancelled;
        }
        if resp.changed() {
            state.dirty = true;
            ctx.data_mut(|d| d.insert_temp(state_id, state));
        }
        return DragPhase::Preview;
    }

    if resp.drag_stopped() {
        let state = ctx.data(|d| d.get_temp::<ActiveDrag<N>>(state_id));
        ctx.data_mut(|d| d.remove::<ActiveDrag<N>>(state_id));
        clear_preview_for(ctx, resp.id);
        clear_cancelled_for(ctx, resp.id);
        let cancelled = state.as_ref().is_some_and(|s| s.cancelled) || esc;
        if cancelled {
            if let Some(s) = state {
                *value = s.origin;
            } else {
                *value = original;
            }
            return DragPhase::Cancelled;
        }
        return DragPhase::Commit;
    }

    let enter = resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if resp.lost_focus() || enter {
        let state = ctx.data(|d| d.get_temp::<ActiveDrag<N>>(state_id));
        ctx.data_mut(|d| d.remove::<ActiveDrag<N>>(state_id));
        clear_preview_for(ctx, resp.id);
        clear_cancelled_for(ctx, resp.id);
        let cancelled = state.as_ref().is_some_and(|s| s.cancelled) || esc;
        if cancelled {
            if let Some(s) = state {
                *value = s.origin;
            } else {
                *value = original;
            }
            return DragPhase::Cancelled;
        }
        return DragPhase::Commit;
    }

    if resp.has_focus() {
        let mut state = ctx
            .data(|d| d.get_temp::<ActiveDrag<N>>(state_id))
            .unwrap_or(ActiveDrag {
                origin: original,
                cancelled: false,
                dirty: resp.changed(),
            });
        if esc || state.cancelled {
            state.cancelled = true;
            *value = state.origin;
            ctx.data_mut(|d| d.insert_temp(state_id, state));
            mark_cancelled(ctx, resp.id);
            clear_preview_for(ctx, resp.id);
            return DragPhase::Cancelled;
        }
        if resp.changed() {
            state.dirty = true;
            ctx.data_mut(|d| d.insert_temp(state_id, state));
        }
        return if state.dirty {
            DragPhase::Preview
        } else {
            DragPhase::Idle
        };
    }

    ctx.data_mut(|d| d.remove::<ActiveDrag<N>>(state_id));
    clear_preview_for(ctx, resp.id);
    DragPhase::Idle
}

/// Drive a single-command live preview for a `DragValue` or `Slider`.
#[allow(dead_code, clippy::too_many_arguments)]
pub(crate) fn handle_drag<N: Copy + PartialEq + Send + Sync + 'static>(
    ui: &egui::Ui,
    resp: &egui::Response,
    value: &mut N,
    original: N,
    valid_and_changed: bool,
    slide_id: &str,
    build_cmd: impl FnOnce(N) -> (&'static str, Json),
    commit_out: &mut Option<(&'static str, Json)>,
) -> DragPhase {
    let phase = track_drag_value(ui, resp, value, original);
    match phase {
        DragPhase::Preview => {
            if valid_and_changed {
                submit_preview(ui.ctx(), resp.id, slide_id, vec![build_cmd(*value)]);
            } else {
                clear_preview_for(ui.ctx(), resp.id);
            }
        }
        DragPhase::Commit => {
            if valid_and_changed {
                *commit_out = Some(build_cmd(*value));
            }
        }
        DragPhase::Cancelled | DragPhase::Idle => {}
    }
    phase
}

/// Drive a multi-command live preview for a `DragValue` or `Slider`.
#[allow(dead_code, clippy::too_many_arguments)]
pub(crate) fn handle_drag_many<N: Copy + PartialEq + Send + Sync + 'static>(
    ui: &egui::Ui,
    resp: &egui::Response,
    value: &mut N,
    original: N,
    valid_and_changed: bool,
    slide_id: &str,
    build_cmds: impl FnOnce(N) -> Vec<(&'static str, Json)>,
    commit_out: &mut Vec<(&'static str, Json)>,
) -> DragPhase {
    let phase = track_drag_value(ui, resp, value, original);
    match phase {
        DragPhase::Preview => {
            if valid_and_changed {
                let cmds = build_cmds(*value);
                if cmds.is_empty() {
                    clear_preview_for(ui.ctx(), resp.id);
                } else {
                    submit_preview(ui.ctx(), resp.id, slide_id, cmds);
                }
            } else {
                clear_preview_for(ui.ctx(), resp.id);
            }
        }
        DragPhase::Commit => {
            if valid_and_changed {
                commit_out.extend(build_cmds(*value));
            }
        }
        DragPhase::Cancelled | DragPhase::Idle => {}
    }
    phase
}

/// Like [`crate::grid_panel::committed_drag`], with live canvas preview during
/// the drag and Escape-to-restore.
#[allow(dead_code, clippy::type_complexity)]
pub(crate) fn live_committed_drag<N>(
    ui: &mut egui::Ui,
    id: egui::Id,
    current: N,
    configure: impl for<'a> FnOnce(egui::DragValue<'a>) -> egui::DragValue<'a>,
    slide_id: &str,
    build_cmd: impl FnOnce(N) -> (&'static str, Json),
) -> (egui::Response, Option<(N, (&'static str, Json))>)
where
    N: egui::emath::Numeric + Copy + PartialEq + Send + Sync + 'static,
{
    let mut value = ui.data(|d| d.get_temp::<N>(id)).unwrap_or(current);
    let resp = ui.add(configure(egui::DragValue::new(&mut value)));
    let phase = track_drag_value(ui, &resp, &mut value, current);
    match phase {
        DragPhase::Preview => {
            ui.data_mut(|d| d.insert_temp(id, value));
            if value != current {
                submit_preview(ui.ctx(), resp.id, slide_id, vec![build_cmd(value)]);
            } else {
                clear_preview_for(ui.ctx(), resp.id);
            }
            (resp, None)
        }
        DragPhase::Commit => {
            ui.data_mut(|d| d.remove::<N>(id));
            let out = (value != current).then(|| (value, build_cmd(value)));
            (resp, out)
        }
        DragPhase::Cancelled | DragPhase::Idle => {
            ui.data_mut(|d| d.remove::<N>(id));
            (resp, None)
        }
    }
}

/// Live-previewing [`crate::grid_panel::committed_number`].
#[allow(dead_code)]
pub(crate) fn live_committed_number(
    ui: &mut egui::Ui,
    id: egui::Id,
    current: f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    slide_id: &str,
    build_cmd: impl FnOnce(f32) -> (&'static str, Json),
) -> Option<(&'static str, Json)> {
    let clamped = current.clamp(*range.start(), *range.end());
    let (_, out) = live_committed_drag(
        ui,
        id,
        clamped,
        |d| d.range(range).speed(1.0).max_decimals(1).suffix(suffix),
        slide_id,
        build_cmd,
    );
    out.map(|(_, cmd)| cmd)
}

/// Live-previewing [`crate::grid_panel::committed_value`] (`" px"` suffix).
#[allow(dead_code)]
pub(crate) fn live_committed_value(
    ui: &mut egui::Ui,
    id: egui::Id,
    current: f32,
    range: std::ops::RangeInclusive<f32>,
    slide_id: &str,
    build_cmd: impl FnOnce(f32) -> (&'static str, Json),
) -> Option<(&'static str, Json)> {
    live_committed_number(ui, id, current, range, " px", slide_id, build_cmd)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use coursecraft_engine::Session;
    use serde_json::json;

    fn run_drag_frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        value: &mut f32,
        original: f32,
        rect_out: &mut Option<egui::Rect>,
    ) -> DragPhase {
        let mut phase = DragPhase::Idle;
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 200.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let resp = ui.add(egui::DragValue::new(value).speed(1.0));
                *rect_out = Some(resp.rect);
                phase = track_drag_value(ui, &resp, value, original);
            });
        });
        out.textures_delta.clear();
        phase
    }

    #[test]
    fn m90c_s1_track_drag_value_preview_commit_and_escape_restore() {
        let ctx = egui::Context::default();
        let mut value = 10.0_f32;
        let original = 10.0_f32;
        let mut rect = None;

        // Initial frame to lay out widget.
        let p0 = run_drag_frame(&ctx, vec![], &mut value, original, &mut rect);
        assert_eq!(p0, DragPhase::Idle);
        let center = rect.expect("widget rect").center();

        // Press at center, then drag right by 20px -> Preview.
        let _ = run_drag_frame(
            &ctx,
            vec![
                egui::Event::PointerMoved(center),
                egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            &mut value,
            original,
            &mut rect,
        );
        let p1 = run_drag_frame(
            &ctx,
            vec![egui::Event::PointerMoved(center + egui::vec2(20.0, 0.0))],
            &mut value,
            original,
            &mut rect,
        );
        assert_eq!(p1, DragPhase::Preview);
        assert!(value > original);

        // Release -> Commit.
        let p2 = run_drag_frame(
            &ctx,
            vec![egui::Event::PointerButton {
                pos: center + egui::vec2(20.0, 0.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            &mut value,
            original,
            &mut rect,
        );
        assert_eq!(p2, DragPhase::Commit);

        // Second drag: drag, press Escape -> Cancelled + restored origin, then release -> still Cancelled.
        let mut value2 = 10.0_f32;
        let _ = run_drag_frame(
            &ctx,
            vec![
                egui::Event::PointerMoved(center),
                egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            &mut value2,
            original,
            &mut rect,
        );
        let p3 = run_drag_frame(
            &ctx,
            vec![egui::Event::PointerMoved(center + egui::vec2(25.0, 0.0))],
            &mut value2,
            original,
            &mut rect,
        );
        assert_eq!(p3, DragPhase::Preview);
        assert!(value2 > original);

        let p4 = run_drag_frame(
            &ctx,
            vec![
                egui::Event::PointerMoved(center + egui::vec2(30.0, 0.0)),
                egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            &mut value2,
            original,
            &mut rect,
        );
        assert_eq!(p4, DragPhase::Cancelled);
        assert!((value2 - original).abs() < 1e-4);

        let p5 = run_drag_frame(
            &ctx,
            vec![egui::Event::PointerButton {
                pos: center + egui::vec2(30.0, 0.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            &mut value2,
            original,
            &mut rect,
        );
        assert!(matches!(p5, DragPhase::Cancelled | DragPhase::Idle));
        assert!((value2 - original).abs() < 1e-4);
    }

    #[test]
    fn m90c_s1_drag_preview_cache_reuses_unchanged_submission() {
        let mut session = Session::blank("PreviewCache");
        let slide_id = session.course.slides().next().expect("slide1").id.clone();
        let shp_id = session
            .execute(
                "object.add",
                &json!({
                    "slide": slide_id,
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                    "frame": { "x": 10.0, "y": 20.0, "w": 100.0, "h": 50.0 },
                }),
            )
            .expect("add shape")["id"]
            .as_str()
            .expect("shp id")
            .to_owned();

        let ctx = egui::Context::default();
        let mut state = DragPreviewState::default();
        let widget_id = egui::Id::unique("w-x");
        let rev = session.revision;

        // Pass 1: submit x=75 -> computes seq 1.
        let mut out = ctx.run_ui(egui::RawInput::default(), |_ui| {
            submit_preview(
                &ctx,
                widget_id,
                &slide_id,
                vec![(
                    "object.set_frame",
                    json!({
                        "slide": slide_id,
                        "object": shp_id,
                        "frame": { "x": 75.0, "y": 20.0, "w": 100.0, "h": 50.0 },
                    }),
                )],
            );
            state.sync(&ctx, &mut session, &slide_id);
        });
        out.textures_delta.clear();
        let seq1 = state.seq_for(rev, &slide_id).expect("seq1");
        let obj1 = state
            .slide_for(rev, &slide_id)
            .expect("slide1")
            .object(&shp_id)
            .expect("shp")
            .0;
        assert!((obj1.frame.x - 75.0).abs() < 1e-4);

        // Pass 2: submit identical params -> reuses seq1 without bumping seq.
        let mut out = ctx.run_ui(egui::RawInput::default(), |_ui| {
            submit_preview(
                &ctx,
                widget_id,
                &slide_id,
                vec![(
                    "object.set_frame",
                    json!({
                        "slide": slide_id,
                        "object": shp_id,
                        "frame": { "x": 75.0, "y": 20.0, "w": 100.0, "h": 50.0 },
                    }),
                )],
            );
            state.sync(&ctx, &mut session, &slide_id);
        });
        out.textures_delta.clear();
        assert_eq!(state.seq_for(rev, &slide_id), Some(seq1));

        // Pass 3: submit x=95 -> bumps seq.
        let mut out = ctx.run_ui(egui::RawInput::default(), |_ui| {
            submit_preview(
                &ctx,
                widget_id,
                &slide_id,
                vec![(
                    "object.set_frame",
                    json!({
                        "slide": slide_id,
                        "object": shp_id,
                        "frame": { "x": 95.0, "y": 20.0, "w": 100.0, "h": 50.0 },
                    }),
                )],
            );
            state.sync(&ctx, &mut session, &slide_id);
        });
        out.textures_delta.clear();
        let seq2 = state.seq_for(rev, &slide_id).expect("seq2");
        assert!(seq2 > seq1);

        // Pass 4: no submission -> clears cleanly.
        let mut out = ctx.run_ui(egui::RawInput::default(), |_ui| {
            state.sync(&ctx, &mut session, &slide_id);
        });
        out.textures_delta.clear();
        assert!(!state.is_active());
    }
}
