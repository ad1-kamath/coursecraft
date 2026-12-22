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
            self.last_canvas_pass == Some(sub.pass) && sub.pass.saturating_add(1) == pass;
        if sub.pass != pass && !from_prev_after_canvas {
            ctx.data_mut(|d| d.remove::<PendingSubmission>(pending_id()));
            let needs_repaint = self.shown_on_canvas;
            self.clear();
            if needs_repaint {
                ctx.request_repaint();
            }
            return;
        }

        self.after_canvas = self.last_canvas_pass == Some(pass);

        if sub.slide_id != active_slide || sub.commands.is_empty() {
            let needs_repaint = self.shown_on_canvas;
            self.clear();
            if needs_repaint {
                ctx.request_repaint();
            }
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
            let needs_repaint = self.shown_on_canvas;
            self.clear();
            if needs_repaint {
                ctx.request_repaint();
            }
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
        if self.after_canvas {
            ctx.request_repaint();
        }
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
            .is_some_and(|c| {
                c.widget_id == widget_id && (c.pass == pass || c.pass.saturating_add(1) == pass)
            })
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

    // Typing into a focused numeric box (e.g. entering the first object's value
    // on a mixed multi-selection) may parse to the same number as `original`, so
    // egui leaves `resp.changed()` false even though the user explicitly edited.
    let typed = ui.input(|i| {
        i.events.iter().any(|e| {
            matches!(
                e,
                egui::Event::Text(_)
                    | egui::Event::Paste(_)
                    | egui::Event::Key {
                        key: egui::Key::Backspace | egui::Key::Delete,
                        pressed: true,
                        ..
                    }
            )
        })
    });

    if resp.drag_started() || resp.gained_focus() {
        clear_cancelled_for(ctx, resp.id);
        let initial_dirty = resp.changed() || (resp.has_focus() && typed);
        ctx.data_mut(|d| {
            d.insert_temp(
                state_id,
                ActiveDrag {
                    origin: original,
                    cancelled: false,
                    dirty: initial_dirty,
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
        let cancelled = state.as_ref().is_some_and(|s| s.cancelled) || esc;
        if esc {
            mark_cancelled(ctx, resp.id);
        } else {
            clear_cancelled_for(ctx, resp.id);
        }
        if cancelled {
            if let Some(s) = state {
                *value = s.origin;
            } else {
                *value = original;
            }
            return DragPhase::Cancelled;
        }
        // Releasing without moving or changing anything is not an edit.
        // A changed value commits even when it lands back on the numeric
        // origin (a mixed field's placeholder), because typing into the
        // field is the change; callers still gate on the real old value.
        let changed = state.as_ref().is_some_and(|s| s.dirty)
            || *value != state.as_ref().map_or(original, |s| s.origin);
        return if changed {
            DragPhase::Commit
        } else {
            DragPhase::Idle
        };
    }

    let enter = resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if resp.lost_focus() || enter {
        let state = ctx.data(|d| d.get_temp::<ActiveDrag<N>>(state_id));
        ctx.data_mut(|d| d.remove::<ActiveDrag<N>>(state_id));
        clear_preview_for(ctx, resp.id);
        let cancelled = state.as_ref().is_some_and(|s| s.cancelled) || esc;
        if esc {
            mark_cancelled(ctx, resp.id);
        } else {
            clear_cancelled_for(ctx, resp.id);
        }
        if cancelled {
            if let Some(s) = state {
                *value = s.origin;
            } else {
                *value = original;
            }
            return DragPhase::Cancelled;
        }
        // Enter or blur without changing the value is not an edit (see the
        // drag-stopped case above for why `dirty` counts as a change).
        let changed = state.as_ref().is_some_and(|s| s.dirty)
            || resp.changed()
            || (enter && typed)
            || *value != state.as_ref().map_or(original, |s| s.origin);
        return if changed {
            DragPhase::Commit
        } else {
            DragPhase::Idle
        };
    }

    if resp.has_focus() {
        let mut state = ctx
            .data(|d| d.get_temp::<ActiveDrag<N>>(state_id))
            .unwrap_or(ActiveDrag {
                origin: original,
                cancelled: false,
                dirty: resp.changed() || typed,
            });
        if esc || state.cancelled {
            state.cancelled = true;
            *value = state.origin;
            ctx.data_mut(|d| d.insert_temp(state_id, state));
            mark_cancelled(ctx, resp.id);
            clear_preview_for(ctx, resp.id);
            return DragPhase::Cancelled;
        }
        if resp.changed() || typed {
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
    let valid_and_changed = value.to_f64().is_finite() && value != current;
    match phase {
        DragPhase::Preview => {
            ui.data_mut(|d| d.insert_temp(id, value));
            if valid_and_changed {
                submit_preview(ui.ctx(), resp.id, slide_id, vec![build_cmd(value)]);
            } else {
                clear_preview_for(ui.ctx(), resp.id);
            }
            (resp, None)
        }
        DragPhase::Commit => {
            ui.data_mut(|d| d.remove::<N>(id));
            let out = valid_and_changed.then(|| (value, build_cmd(value)));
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
    let lo = *range.start();
    let hi = *range.end();
    let clamped = if current.is_finite() && lo.is_finite() && hi.is_finite() && lo <= hi {
        current.clamp(lo, hi)
    } else if lo.is_finite() {
        lo
    } else {
        0.0
    };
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

    #[test]
    fn m90c_s1_sync_requests_repaint_when_submitted_after_canvas() {
        let mut session = Session::blank("DockedRepaint");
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
        let widget_id = egui::Id::unique("docked-w-x");

        // Pass 1 (docked order): canvas runs first without preview, then Inspector submits, then sync runs.
        let mut out = ctx.run_ui(egui::RawInput::default(), |_ui| {
            let pass = ctx.cumulative_pass_nr();
            state.note_canvas_pass(pass, false);
            submit_preview(
                &ctx,
                widget_id,
                &slide_id,
                vec![(
                    "object.set_frame",
                    json!({
                        "slide": slide_id,
                        "object": shp_id,
                        "frame": { "x": 80.0, "y": 20.0, "w": 100.0, "h": 50.0 },
                    }),
                )],
            );
            state.sync(&ctx, &mut session, &slide_id);
        });
        out.textures_delta.clear();
        assert!(state.is_active());
        assert_eq!(
            out.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
            std::time::Duration::ZERO,
            "new preview submitted after canvas must schedule an immediate repaint"
        );

        // Pass 2 (docked order): canvas paints pass-1 preview, then Inspector updates x -> must repaint again.
        let mut out = ctx.run_ui(egui::RawInput::default(), |_ui| {
            let pass = ctx.cumulative_pass_nr();
            state.note_canvas_pass(pass, true);
            submit_preview(
                &ctx,
                widget_id,
                &slide_id,
                vec![(
                    "object.set_frame",
                    json!({
                        "slide": slide_id,
                        "object": shp_id,
                        "frame": { "x": 120.0, "y": 20.0, "w": 100.0, "h": 50.0 },
                    }),
                )],
            );
            state.sync(&ctx, &mut session, &slide_id);
        });
        out.textures_delta.clear();
        assert!(state.is_active());
        assert_eq!(
            out.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
            std::time::Duration::ZERO,
            "updated preview submitted after canvas must schedule an immediate repaint"
        );

        // Pass 3 (docked order): canvas painted previous preview, then preview evaluation fails -> clears and repaints.
        let mut out = ctx.run_ui(egui::RawInput::default(), |_ui| {
            let pass = ctx.cumulative_pass_nr();
            state.note_canvas_pass(pass, true);
            submit_preview(
                &ctx,
                widget_id,
                &slide_id,
                vec![("unknown.command", json!({ "slide": slide_id }))],
            );
            state.sync(&ctx, &mut session, &slide_id);
        });
        out.textures_delta.clear();
        assert!(!state.is_active());
        assert_eq!(
            out.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
            std::time::Duration::ZERO,
            "failed preview after an on-canvas preview must repaint to restore the real slide"
        );

        // Pass 4: reinstall preview, then mismatch slide_id while shown_on_canvas is true -> clears and repaints.
        let mut out = ctx.run_ui(egui::RawInput::default(), |_ui| {
            let pass = ctx.cumulative_pass_nr();
            state.note_canvas_pass(pass, false);
            submit_preview(
                &ctx,
                widget_id,
                &slide_id,
                vec![(
                    "object.set_frame",
                    json!({
                        "slide": slide_id,
                        "object": shp_id,
                        "frame": { "x": 90.0, "y": 20.0, "w": 100.0, "h": 50.0 },
                    }),
                )],
            );
            state.sync(&ctx, &mut session, &slide_id);
        });
        out.textures_delta.clear();
        assert!(state.is_active());

        let mut out = ctx.run_ui(egui::RawInput::default(), |_ui| {
            let pass = ctx.cumulative_pass_nr();
            state.note_canvas_pass(pass, true);
            submit_preview(
                &ctx,
                widget_id,
                "other-slide",
                vec![(
                    "object.set_frame",
                    json!({
                        "slide": "other-slide",
                        "object": shp_id,
                        "frame": { "x": 90.0, "y": 20.0, "w": 100.0, "h": 50.0 },
                    }),
                )],
            );
            state.sync(&ctx, &mut session, &slide_id);
        });
        out.textures_delta.clear();
        assert!(!state.is_active());
        assert_eq!(
            out.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
            std::time::Duration::ZERO,
            "mismatched slide_id after an on-canvas preview must repaint"
        );
    }

    #[test]
    fn m90c_s1_canvas_escape_requests_repaint_and_preserves_selection() {
        let mut session = Session::blank("EscapeRepaint");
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

        let mut h = crate::test_harness::TestHarness::new(session.course);
        h.editor.selection.object = Some(shp_id.clone());
        // Warm up until an idle frame settles without requesting an immediate repaint.
        for _ in 0..10 {
            let _ = h.idle_frame();
        }
        let raw_idle = egui::RawInput {
            screen_rect: Some(h.screen_rect),
            ..Default::default()
        };
        let mut idle_out = h.ctx.run_ui(raw_idle, |ui| {
            let _ = h.editor.show(ui);
        });
        idle_out.textures_delta.clear();
        assert!(
            idle_out.viewport_output[&egui::ViewportId::ROOT].repaint_delay
                > std::time::Duration::ZERO,
            "idle editor frame should not request an immediate repaint"
        );

        // Submit an active preview as if a docked Inspector submitted it at the end of the previous pass.
        let widget_id = egui::Id::unique("docked-escape-x");
        let raw = h.next_raw_input(vec![]);
        let mut out = h.ctx.run_ui(raw, |ui| {
            let _ = h.editor.show(ui);
            submit_preview(
                ui.ctx(),
                widget_id,
                &slide_id,
                vec![(
                    "object.set_frame",
                    json!({
                        "slide": slide_id,
                        "object": shp_id,
                        "frame": { "x": 220.0, "y": 20.0, "w": 100.0, "h": 50.0 },
                    }),
                )],
            );
            h.editor.sync_drag_preview(ui.ctx());
        });
        out.textures_delta.clear();
        assert!(h.editor.ui.drag_preview.is_active());

        // Press Escape on the next pass: canvas sees active preview, cancels it, preserves selection,
        // and must request an immediate repaint so the next pass draws the original slide.
        let raw = h.next_raw_input(vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        let mut out = h.ctx.run_ui(raw, |ui| {
            let _ = h.editor.show(ui);
        });
        out.textures_delta.clear();

        assert!(
            !h.editor.ui.drag_preview.is_active(),
            "Escape should clear drag preview"
        );
        assert_eq!(
            h.editor.selection.object.as_deref(),
            Some(shp_id.as_str()),
            "Escape cancelling drag preview must not deselect the object"
        );
        assert_eq!(
            out.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
            std::time::Duration::ZERO,
            "Escape cancelling an on-canvas preview must schedule an immediate repaint"
        );

        // Next pass repaints the original slide (x = 10.0, not 220.0).
        let _ = h.frame(vec![]);
        let shape_x = h
            .editor
            .ui
            .canvas_compose_cache
            .items()
            .iter()
            .find_map(|item| match &item.hit {
                coursecraft_render::Hit::Object(id) if *id == shp_id => Some(item.rect.min.x),
                _ => None,
            })
            .expect("shape draw item");
        assert!(
            (shape_x - 10.0).abs() < 1e-3,
            "expected original x=10.0 after Escape repaint, got {shape_x}"
        );
    }

    #[test]
    fn m90c_s1_keyboard_escape_cancel_marks_cancelled_this_pass() {
        let ctx = egui::Context::default();
        let mut value = 10.0_f32;
        let original = 10.0_f32;
        let mut rect = None;

        let p0 = run_drag_frame(&ctx, vec![], &mut value, original, &mut rect);
        assert_eq!(p0, DragPhase::Idle);
        let center = rect.expect("widget rect").center();

        // Click to focus the DragValue for keyboard editing.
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
                egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            &mut value,
            original,
            &mut rect,
        );

        // Type a new number while focused -> Preview.
        let p_edit = run_drag_frame(
            &ctx,
            vec![egui::Event::Text("42".to_owned())],
            &mut value,
            original,
            &mut rect,
        );
        assert_eq!(p_edit, DragPhase::Preview);

        // Press Escape -> loses focus, restores original, returns Cancelled, and marks cancelled_this_pass.
        let mut cancelled_flag = false;
        let mut saw_lost_focus = false;
        let mut phase = DragPhase::Idle;
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 200.0),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let resp = ui.add(egui::DragValue::new(&mut value).speed(1.0));
                saw_lost_focus = resp.lost_focus();
                phase = track_drag_value(ui, &resp, &mut value, original);
                cancelled_flag = cancelled_this_pass(ui.ctx(), ui.ctx().cumulative_pass_nr());
            });
        });
        out.textures_delta.clear();

        assert!(saw_lost_focus, "DragValue should lose focus on Escape");
        assert_eq!(phase, DragPhase::Cancelled);
        assert!((value - original).abs() < 1e-4);
        assert!(
            cancelled_flag,
            "Escape cancelling a focused DragValue must keep cancelled_this_pass true for canvas"
        );

        // Also verify same-frame drag_stopped() + Escape marks cancelled_this_pass.
        let mut value2 = original;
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
        let p_drag = run_drag_frame(
            &ctx,
            vec![egui::Event::PointerMoved(center + egui::vec2(20.0, 0.0))],
            &mut value2,
            original,
            &mut rect,
        );
        assert_eq!(p_drag, DragPhase::Preview);

        let mut cancelled_flag2 = false;
        let mut saw_drag_stopped = false;
        let mut phase2 = DragPhase::Idle;
        let raw2 = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 200.0),
            )),
            events: vec![
                egui::Event::PointerButton {
                    pos: center + egui::vec2(20.0, 0.0),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let mut out2 = ctx.run_ui(raw2, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let resp = ui.add(egui::DragValue::new(&mut value2).speed(1.0));
                saw_drag_stopped = resp.drag_stopped();
                phase2 = track_drag_value(ui, &resp, &mut value2, original);
                cancelled_flag2 = cancelled_this_pass(ui.ctx(), ui.ctx().cumulative_pass_nr());
            });
        });
        out2.textures_delta.clear();

        assert!(saw_drag_stopped, "DragValue should report drag_stopped");
        assert_eq!(phase2, DragPhase::Cancelled);
        assert!((value2 - original).abs() < 1e-4);
        assert!(
            cancelled_flag2,
            "same-frame drag_stopped + Escape must keep cancelled_this_pass true for canvas"
        );
    }

    #[test]
    fn m90c_s1_live_committed_number_rejects_non_finite_values() {
        let ctx = egui::Context::default();
        let slide_id = "s1";

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut built_non_finite = false;
            let mut rect = None;
            let id = egui::Id::unique(("bad-num", bad.to_bits()));

            // Layout + press + drag + release with non-finite current in live_committed_number.
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 200.0),
                )),
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let cmd =
                        live_committed_number(ui, id, bad, 0.0..=100.0, " px", slide_id, |v| {
                            if !v.is_finite() {
                                built_non_finite = true;
                            }
                            ("object.set_frame", json!({ "x": v }))
                        });
                    assert!(cmd.is_none());
                    rect = Some(ui.min_rect());
                });
            });
            out.textures_delta.clear();
            assert!(!built_non_finite);
            assert!(
                ctx.data(|d| d.get_temp::<PendingSubmission>(pending_id()))
                    .is_none(),
                "non-finite input must not submit a preview"
            );

            // Also verify live_committed_drag directly with non-finite current and drag interaction.
            let drag_id = egui::Id::unique(("bad-drag", bad.to_bits()));
            let mut widget_rect = None;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400.0, 200.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        let (resp, cmd) = live_committed_drag(
                            ui,
                            drag_id,
                            bad,
                            |d| d.speed(1.0),
                            slide_id,
                            |v| {
                                if !v.is_finite() {
                                    built_non_finite = true;
                                }
                                ("object.set_frame", json!({ "x": v }))
                            },
                        );
                        widget_rect = Some(resp.rect);
                        assert!(cmd.is_none());
                    });
                },
            );
            out.textures_delta.clear();
            let center = widget_rect.expect("drag rect").center();

            for events in [
                vec![
                    egui::Event::PointerMoved(center),
                    egui::Event::PointerButton {
                        pos: center,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                vec![egui::Event::PointerMoved(center + egui::vec2(15.0, 0.0))],
                vec![egui::Event::PointerButton {
                    pos: center + egui::vec2(15.0, 0.0),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            ] {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(400.0, 200.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        egui::CentralPanel::default().show(ui, |ui| {
                            let (_, cmd) = live_committed_drag(
                                ui,
                                drag_id,
                                bad,
                                |d| d.speed(1.0),
                                slide_id,
                                |v| {
                                    if !v.is_finite() {
                                        built_non_finite = true;
                                    }
                                    ("object.set_frame", json!({ "x": v }))
                                },
                            );
                            if let Some((v, _)) = cmd {
                                assert!(v.is_finite());
                            }
                        });
                    },
                );
                out.textures_delta.clear();
            }
            assert!(!built_non_finite);
        }
    }
}
