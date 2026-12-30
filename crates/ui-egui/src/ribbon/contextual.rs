//! The contextual tabs (docs/ui/contextual-tabs.md): which ones the selection
//! shows, and the controls that act on the selected object.

use coursecraft_course::{
    MediaCompression, Object, ObjectKind, QuestionKind, Rect, Slide, VideoControls,
};
use egui::{Response, Ui};
use serde_json::json;

use super::spec::{CONTEXT_TABS, Context, ContextOp, ContextTab, FrameField, Item, Motion};
use crate::{Editor, EditorRequest};

/// The contexts the selection needs, in strip order.
#[must_use]
pub fn contexts(editor: &Editor) -> Vec<Context> {
    let mut found = Vec::new();
    if editor.ui.story_view {
        return found;
    }
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return found;
    };
    for id in editor.selection.ids() {
        let Some((object, _)) = slide.object(&id) else {
            continue;
        };
        if let Some(context) = context_of(object) {
            found.push(context);
        }
    }
    if editor.ui.inline_edit.is_some() {
        found.push(Context::Drawing);
    }
    // A button shows Button Tools instead of Drawing Tools.
    if found.contains(&Context::Button) {
        found.retain(|c| *c != Context::Drawing);
    }
    if !editor.ui.master_view && slide.question.is_some() {
        found.push(Context::Question);
    }
    let mut ordered = Vec::new();
    for tab in CONTEXT_TABS {
        if found.contains(&tab.context) && !ordered.contains(&tab.context) {
            ordered.push(tab.context);
        }
    }
    ordered
}

fn context_of(object: &Object) -> Option<Context> {
    Some(match object.kind {
        ObjectKind::Text { .. }
        | ObjectKind::Shape { .. }
        | ObjectKind::Path { .. }
        | ObjectKind::Marker { .. }
        | ObjectKind::Slider { .. }
        | ObjectKind::Dial { .. }
        | ObjectKind::TextEntry { .. }
        | ObjectKind::Checkbox { .. }
        | ObjectKind::RadioGroup { .. } => Context::Drawing,
        ObjectKind::Button { .. } => Context::Button,
        ObjectKind::Image { .. } => Context::Picture,
        ObjectKind::Video { .. } => Context::Video,
        ObjectKind::Audio { .. } => Context::Audio,
        ObjectKind::Table { .. } => Context::Table,
        ObjectKind::Chart { .. } => Context::Chart,
        ObjectKind::Icon { .. } => Context::Icon,
        ObjectKind::Spotlight { .. } => Context::Spotlight,
        ObjectKind::Hotspot { .. } => return None,
        _ => return None,
    })
}

/// The contextual tabs to draw now, in strip order.
#[must_use]
pub fn visible_tabs(editor: &Editor) -> Vec<&'static ContextTab> {
    let contexts = contexts(editor);
    CONTEXT_TABS
        .iter()
        .filter(|t| contexts.contains(&t.context))
        .collect()
}

/// Keep the open tab valid. A contextual tab appears with its object and never opens by
/// itself, so several objects can be inserted in a row from the same tab. When the open
/// contextual tab goes away, the tab the author was on before it comes back.
///
/// Text needs the font controls: starting to edit text from a contextual tab without them
/// opens Home. Any other tab stays.
pub fn follow_selection(editor: &mut Editor) {
    let main: Vec<&'static str> = super::main_tabs(editor).iter().map(|t| t.id).collect();
    let open = editor.ui.ribbon.tab;
    if main.contains(&open) {
        editor.ui.ribbon.last_main_tab = open;
    } else if !visible_tabs(editor).iter().any(|t| t.tab.id == open) {
        let last = editor.ui.ribbon.last_main_tab;
        editor.ui.ribbon.tab = if main.contains(&last) {
            last
        } else {
            main.first().copied().unwrap_or("home")
        };
    }
    let editing = editor.ui.inline_edit.is_some();
    let started = editing && !editor.ui.ribbon.was_editing;
    editor.ui.ribbon.was_editing = editing;
    if started
        && super::spec::context_tab_of(editor.ui.ribbon.tab)
            .is_some_and(|t| !super::spec::tab_has_item(&t.tab, "font.family"))
        && main.contains(&"home")
    {
        editor.ui.ribbon.tab = "home";
    }
}

/// The one selected object of the current slide.
pub(crate) fn one(editor: &Editor) -> Option<(&Slide, &Object)> {
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    match editor.selection.ids().as_slice() {
        [id] => slide.object(id).map(|(o, _)| (slide, o)),
        _ => None,
    }
}

/// Every selected object, when there is at least one and every one is a picture.
fn selected_images(editor: &Editor) -> Option<(&Slide, Vec<&Object>)> {
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let ids = editor.selection.ids();
    if ids.is_empty() {
        return None;
    }
    let mut images = Vec::with_capacity(ids.len());
    for id in &ids {
        let (object, _) = slide.object(id)?;
        if !matches!(object.kind, ObjectKind::Image { .. }) {
            return None;
        }
        images.push(object);
    }
    Some((slide, images))
}

pub(super) const ONE: &str = "Select one object";

/// The media file a picture, video or audio object shows.
fn media_src(object: &coursecraft_course::Object) -> Option<&str> {
    match &object.kind {
        ObjectKind::Image { src, .. }
        | ObjectKind::Video { src, .. }
        | ObjectKind::Audio { src, .. } => Some(src.as_str()).filter(|s| !s.is_empty()),
        _ => None,
    }
}

/// While a state is being edited, only the frame of what it shows and the question panel can
/// change.
fn state_editing_allows(editor: &Editor, op: ContextOp) -> Result<(), &'static str> {
    if let Some(session) = editor.editing_custom_state() {
        if matches!(op, ContextOp::Frame(_)) && session.selected_extra.is_none() {
            if let Some((s, o)) = one(editor)
                && s.id == session.slide_id
                && o.id == session.object_id
            {
                if o.locked {
                    return Err(crate::properties::size::LOCKED_TOOLTIP);
                }
            } else {
                return Err(super::STATE);
            }
        } else if !matches!(op, ContextOp::QuestionPanel) {
            return Err(super::STATE);
        }
    }
    Ok(())
}

/// Whether `op` can run now, with the reason when it cannot.
pub fn available(editor: &Editor, op: ContextOp) -> Result<(), &'static str> {
    state_editing_allows(editor, op)?;
    let kind = one(editor).map(|(_, o)| &o.kind);
    let need = |ok: bool, reason: &'static str| if ok { Ok(()) } else { Err(reason) };
    match op {
        ContextOp::Frame(_) => need(kind.is_some(), ONE),
        ContextOp::EditPoints => match kind {
            Some(ObjectKind::Path { path }) => need(
                crate::canvas::path_points_editable(path),
                "A vector graphic is moved and resized by its frame",
            ),
            _ => Err("Select one freeform shape"),
        },
        ContextOp::ChangeShape => need(
            matches!(kind, Some(ObjectKind::Shape { .. })),
            "Select one shape",
        ),
        ContextOp::Crop | ContextOp::ResetPicture => need(
            matches!(kind, Some(ObjectKind::Image { .. })),
            "Select one picture",
        ),
        ContextOp::PictureBrightness
        | ContextOp::PictureContrast
        | ContextOp::PictureRecolor
        | ContextOp::PictureStyles
        | ContextOp::PictureShape
        | ContextOp::PictureBorder
        | ContextOp::PictureEffects
        | ContextOp::PictureZoom => need(
            selected_images(editor).is_some(),
            "Select one or more pictures",
        ),
        ContextOp::ButtonIconPick => need(
            matches!(kind, Some(ObjectKind::Button { .. })),
            "Select one button",
        ),
        ContextOp::ButtonIconAlign | ContextOp::ButtonIconRemove => need(
            matches!(kind, Some(ObjectKind::Button { icon: Some(_), .. })),
            "Select one button with an icon",
        ),
        ContextOp::ExportMedia => need(
            one(editor)
                .is_some_and(|(_, o)| media_src(o).is_some_and(|src| editor.media_contains(src))),
            "Select one picture, video or audio that has its file",
        ),
        ContextOp::ReplaceMedia => need(
            matches!(
                kind,
                Some(
                    ObjectKind::Image { .. } | ObjectKind::Video { .. } | ObjectKind::Audio { .. }
                )
            ),
            "Select one picture, video or audio",
        ),
        ContextOp::VideoShowMode => need(
            matches!(kind, Some(ObjectKind::Video { .. })),
            "Select one video",
        ),
        ContextOp::VideoControls => video_controls_available(editor),
        ContextOp::MediaVolume => media_volume_available(editor),
        ContextOp::EditCaptions | ContextOp::AudioEditor if editor.audio_window_open() => {
            Err(crate::audio_ai::AUDIO_WINDOW_OPEN)
        }
        ContextOp::EditCaptions | ContextOp::ImportCaptions | ContextOp::MediaCompression => need(
            matches!(
                kind,
                Some(ObjectKind::Video { .. } | ObjectKind::Audio { .. })
            ),
            "Select one video or audio",
        ),
        ContextOp::ExportCaptions => need(
            one(editor).is_some_and(|(_, o)| match &o.kind {
                ObjectKind::Video {
                    captions: Some(src),
                    ..
                }
                | ObjectKind::Audio {
                    captions: Some(src),
                    ..
                } => editor.media_contains(src),
                _ => false,
            }),
            "Select one video or audio that has captions",
        ),
        ContextOp::DeleteCaptions => need(
            one(editor).is_some_and(|(_, o)| {
                matches!(
                    &o.kind,
                    ObjectKind::Video {
                        captions: Some(_),
                        ..
                    } | ObjectKind::Audio {
                        captions: Some(_),
                        ..
                    }
                )
            }),
            "Select one video or audio that has captions",
        ),
        ContextOp::AudioEditor => need(
            one(editor).is_some_and(|(_, o)| {
                matches!(&o.kind, ObjectKind::Audio { src, .. } if editor.media_contains(src))
            }),
            "Select one audio clip that has its file",
        ),
        ContextOp::VideoEditor => {
            if cfg!(target_arch = "wasm32") || !editor.file_ops_available {
                Err("Video editing needs the desktop app")
            } else {
                need(
                    one(editor).is_some_and(|(_, o)| {
                        matches!(&o.kind, ObjectKind::Video { src, .. } if editor.media_contains(src))
                    }),
                    "Select one video that has its file",
                )
            }
        }
        ContextOp::TableHeaderRow
        | ContextOp::TableBandedRows
        | ContextOp::TableShading
        | ContextOp::TableBorders
        | ContextOp::TableValign(_)
        | ContextOp::TableMargins
        | ContextOp::TableRowHeight
        | ContextOp::TableColumnWidth
        | ContextOp::TableDistributeRows
        | ContextOp::TableDistributeColumns
        | ContextOp::TableInsertAbove
        | ContextOp::TableInsertBelow
        | ContextOp::TableInsertLeft
        | ContextOp::TableInsertRight => table(editor).map(|_| ()).ok_or("Select one table"),
        ContextOp::TableDeleteRow | ContextOp::TableDeleteColumn | ContextOp::TableMerge => {
            table_range_op_available(editor, op)
        }
        ContextOp::TableSplit => match table(editor) {
            None => Err("Select one table"),
            Some(t) if !t.merged => Err("Select a merged cell first"),
            Some(_) => Ok(()),
        },
        ContextOp::ChartTypeMenu
        | ContextOp::ChartType(_)
        | ContextOp::ChartEditData
        | ContextOp::ChartLegendMenu
        | ContextOp::ChartLegend(_)
        | ContextOp::ChartShowValues
        | ContextOp::ChartPatterns
        | ContextOp::ChartNumberFormatMenu
        | ContextOp::ChartNumberFormat(_) => {
            if editor.editing_custom_state().is_some() {
                Err(crate::STATE_LOCK_TOOLTIP)
            } else if let Some((_, o)) = one(editor)
                && matches!(o.kind, ObjectKind::Chart { .. })
                && o.locked
            {
                Err("Unlock the object first")
            } else {
                need(selected_chart(editor).is_some(), "Select one chart")
            }
        }
        ContextOp::IconChange => need(
            matches!(kind, Some(ObjectKind::Icon { .. })),
            "Select one icon",
        ),
        ContextOp::IconStyle(style) => match icon_names(editor) {
            names if names.is_empty() => Err("Select an icon"),
            names
                if names.iter().all(|name| {
                    coursecraft_icons::get(name).is_some_and(|icon| {
                        icon.glyph(crate::icon_ui::library_style(style)).is_some()
                    })
                }) =>
            {
                Ok(())
            }
            _ => Err("The selected icon has no such style"),
        },
        ContextOp::IconBackground(_) => need(!icon_names(editor).is_empty(), "Select an icon"),
        ContextOp::QuestionShuffle => {
            let question = selected_question(editor);
            match question.filter(|_| !editor.ui.master_view).map(|q| q.kind) {
                None => Err("This slide has no question"),
                Some(
                    QuestionKind::MultipleChoice
                    | QuestionKind::MultipleResponse
                    | QuestionKind::TrueFalse,
                ) => Ok(()),
                Some(
                    QuestionKind::WordBank | QuestionKind::Sequence | QuestionKind::Matching,
                ) => Err("Shuffled each attempt"),
                Some(_) => Err("This question has no answers to shuffle"),
            }
        }
        ContextOp::QuestionPanel
        | ContextOp::QuestionView(_)
        | ContextOp::QuestionFeedback
        | ContextOp::QuestionResults
        | ContextOp::QuestionScore
        | ContextOp::QuestionAttempts => need(
            !editor.ui.master_view
                && editor
                    .session
                    .course
                    .slide(&editor.selection.slide)
                    .is_some_and(|s| s.question.is_some()),
            "This slide has no question",
        ),
        ContextOp::SpotlightLink
        | ContextOp::SpotlightUnlink
        | ContextOp::SpotlightTargets
        | ContextOp::SpotlightHole(_)
        | ContextOp::SpotlightShape
        | ContextOp::SpotlightPreview(_)
        | ContextOp::SpotlightVeil
        | ContextOp::SpotlightOpacity
        | ContextOp::SpotlightPadding
        | ContextOp::SpotlightDuration(_)
        | ContextOp::SpotlightEasing(_) => spotlight_op_available(editor, op),
    }
}

/// [`available`] for the Spotlight tab's controls.
fn spotlight_op_available(editor: &Editor, op: ContextOp) -> Result<(), &'static str> {
    match op {
        ContextOp::SpotlightLink => {
            let spot = spotlight(editor).ok_or(SPOT)?;
            if spot.others_in_panel {
                Err("An object inside a scrolling panel cannot be linked")
            } else if spot.others.is_empty() {
                Err("Ctrl-click the objects to link as well as the spotlight")
            } else {
                Ok(())
            }
        }
        ContextOp::SpotlightUnlink | ContextOp::SpotlightTargets => match spotlight(editor) {
            None => Err(SPOT),
            Some(s) if s.targets.is_empty() => Err("This spotlight is not linked to any object"),
            Some(_) => Ok(()),
        },
        ContextOp::SpotlightHole(_) => match spotlight(editor) {
            None => Err(SPOT),
            Some(s) if s.targets.is_empty() => Err("A standalone spotlight uses Change Shape"),
            Some(_) => Ok(()),
        },
        ContextOp::SpotlightShape => match spotlight(editor) {
            None => Err(SPOT),
            Some(s) if !s.targets.is_empty() => {
                Err("A linked spotlight's holes follow its objects")
            }
            Some(_) => Ok(()),
        },
        ContextOp::SpotlightPreview(motion) => match spotlight(editor) {
            None => Err(SPOT),
            Some(s) if s.animation(motion).is_none() => Err("Pick an effect first"),
            Some(_) => Ok(()),
        },
        ContextOp::SpotlightVeil
        | ContextOp::SpotlightOpacity
        | ContextOp::SpotlightPadding
        | ContextOp::SpotlightDuration(_)
        | ContextOp::SpotlightEasing(_) => spotlight(editor).map(|_| ()).ok_or(SPOT),
        _ => Ok(()),
    }
}

/// Delete Row, Delete Column and Merge Cells, which act on the selected range.
fn table_range_op_available(editor: &Editor, op: ContextOp) -> Result<(), &'static str> {
    let t = table(editor).ok_or("Select one table")?;
    match op {
        ContextOp::TableDeleteRow if t.rows < 2 || t.cells.is_some_and(|c| c.2 >= t.rows) => {
            Err("A table must have at least one row")
        }
        ContextOp::TableDeleteColumn
            if t.columns < 2 || t.cells.is_some_and(|c| c.3 >= t.columns) =>
        {
            Err("A table must have at least one column")
        }
        ContextOp::TableMerge if !t.mergeable => Err("Select two or more cells first"),
        _ => Ok(()),
    }
}

/// Whether a toggle-like control shows as on.
#[must_use]
pub fn selected(editor: &Editor, op: ContextOp) -> bool {
    match op {
        ContextOp::TableHeaderRow => table(editor).is_some_and(|t| t.header_row),
        ContextOp::TableBandedRows => table(editor).is_some_and(|t| t.banded_rows),
        ContextOp::TableValign(v) => table(editor).is_some_and(|t| t.valign == Some(v)),
        ContextOp::ChartType(want) => selected_chart(editor).is_some_and(|c| c.chart_kind == want),
        ContextOp::ChartLegend(want) => selected_chart(editor).is_some_and(|c| c.legend == want),
        ContextOp::ChartShowValues => selected_chart(editor).is_some_and(|c| c.shows_values()),
        ContextOp::ChartPatterns => selected_chart(editor).is_some_and(|c| c.patterns),
        ContextOp::ChartNumberFormat(want) => {
            selected_chart(editor).is_some_and(|c| c.number_format == want)
        }
        ContextOp::IconStyle(want) => {
            let icons = selected_icons(editor);
            !icons.is_empty()
                && icons
                    .iter()
                    .all(|o| matches!(&o.kind, ObjectKind::Icon { style, .. } if *style == want))
        }
        ContextOp::IconBackground(want) => {
            let icons = selected_icons(editor);
            !icons.is_empty()
                && icons.iter().all(|o| {
                    matches!(&o.kind, ObjectKind::Icon { background, .. }
                        if background.as_ref().map(|b| b.shape) == want)
                })
        }
        ContextOp::PictureZoom => selected_images(editor).is_some_and(|(_, imgs)| {
            imgs.iter()
                .all(|o| matches!(o.kind, ObjectKind::Image { zoomable: true, .. }))
        }),
        ContextOp::QuestionView(form) => editor.ui.question_form_view == form,
        ContextOp::QuestionShuffle => editor
            .session
            .course
            .slide(&editor.selection.slide)
            .and_then(|s| s.question.as_ref())
            .is_some_and(|q| q.shuffle),
        ContextOp::SpotlightHole(want) => {
            spotlight(editor).is_some_and(|s| !s.targets.is_empty() && s.hole == want)
        }
        _ => false,
    }
}

/// Whether a control is drawn for the selection: the hole choices only for a linked
/// spotlight, Change Shape only for a standalone one.
#[must_use]
pub fn shown(editor: &Editor, op: ContextOp) -> bool {
    let linked = || spotlight(editor).is_none_or(|s| !s.targets.is_empty());
    match op {
        ContextOp::SpotlightHole(_) => linked(),
        ContextOp::SpotlightShape => !linked(),
        _ => true,
    }
}

const SPOT: &str = "Select one spotlight";

/// The selected spotlight, and what Link Selected would add.
pub struct SpotAt {
    pub slide: String,
    pub object: String,
    pub targets: Vec<String>,
    pub hole: coursecraft_course::SpotlightHole,
    pub veil: String,
    pub opacity: f32,
    pub padding: f32,
    pub entrance: Option<coursecraft_course::Animation>,
    pub exit: Option<coursecraft_course::Animation>,
    /// The other selected objects as targets: a whole selected group by its group id.
    pub others: Vec<String>,
    /// One of the others sits inside a scrolling panel.
    pub others_in_panel: bool,
    /// The targets' names (or ids), for Linked Objects.
    pub target_names: Vec<String>,
}

impl SpotAt {
    fn animation(&self, motion: Motion) -> Option<&coursecraft_course::Animation> {
        if motion == Motion::Exit {
            self.exit.as_ref()
        } else {
            self.entrance.as_ref()
        }
    }
}

/// The one spotlight in the selection (other selected objects are the ones to link).
#[must_use]
pub fn spotlight(editor: &Editor) -> Option<SpotAt> {
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let ids = editor.selection.ids();
    let mut spots = ids.iter().filter_map(|id| {
        slide
            .object(id)
            .filter(|(o, _)| matches!(o.kind, ObjectKind::Spotlight { .. }))
    });
    let (spot, layer) = spots.next()?;
    if spots.next().is_some() {
        return None;
    }
    let ObjectKind::Spotlight {
        targets,
        hole,
        veil,
        opacity,
        padding,
        ..
    } = &spot.kind
    else {
        return None;
    };
    let objects: &[Object] = match layer {
        Some(l) => slide.layer(l).map_or(&[], |l| l.objects.as_slice()),
        None => &slide.objects,
    };
    let whole_groups = editor.ui.group_focus.is_none();
    let mut others: Vec<String> = Vec::new();
    let mut others_in_panel = false;
    for id in ids.iter().filter(|id| **id != spot.id) {
        let Some(o) = objects.iter().find(|o| o.id == *id) else {
            continue;
        };
        let group = o.group.as_ref().filter(|g| {
            whole_groups
                && objects
                    .iter()
                    .filter(|m| m.group.as_ref() == Some(*g))
                    .all(|m| ids.contains(&m.id))
        });
        let target = match group {
            Some(g) => {
                others_in_panel |= objects
                    .iter()
                    .any(|m| m.group.as_ref() == Some(g) && m.panel.is_some());
                g.clone()
            }
            None => {
                others_in_panel |= o.panel.is_some();
                o.id.clone()
            }
        };
        if !targets.contains(&target) && !others.contains(&target) {
            others.push(target);
        }
    }
    let target_names = targets
        .iter()
        .map(|t| {
            let name = match slide.object(t) {
                Some((o, _)) => o.name.clone(),
                None => slide
                    .group(t)
                    .map(|(g, _)| g.name.clone())
                    .unwrap_or_default(),
            };
            if name.trim().is_empty() {
                t.clone()
            } else {
                name
            }
        })
        .collect();
    Some(SpotAt {
        slide: slide.id.clone(),
        object: spot.id.clone(),
        targets: targets.clone(),
        hole: *hole,
        veil: veil.0.clone(),
        opacity: *opacity,
        padding: *padding,
        entrance: spot.entrance.clone(),
        exit: spot.exit.clone(),
        others,
        others_in_panel,
        target_names,
    })
}

/// Whether the spotlight galleries can be used now.
pub fn spotlight_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.is_editing_custom_state() {
        return Err(super::STATE);
    }
    spotlight(editor).map(|_| ()).ok_or(SPOT)
}

/// The selected spotlight's entrance (Reveal) or exit (Hide).
#[must_use]
pub fn spotlight_animation(
    editor: &Editor,
    motion: Motion,
) -> Option<coursecraft_course::Animation> {
    spotlight(editor).and_then(|s| s.animation(motion).cloned())
}

/// Run `spotlight.set_style` with `change` (`veil`, `opacity`, `padding`, `hole`).
pub fn set_spotlight_style(editor: &mut Editor, change: serde_json::Value) {
    let Some(s) = spotlight(editor) else {
        return;
    };
    let mut params = json!({ "slide": s.slide, "object": s.object });
    if let (Some(p), Some(c)) = (params.as_object_mut(), change.as_object()) {
        p.extend(c.clone());
    }
    editor.run("spotlight.set_style", params);
}

/// Give the selected standalone spotlight's hole `shape` (`object.update` with its kind).
pub fn set_spotlight_shape(editor: &mut Editor, shape: coursecraft_course::ShapeKind) {
    let Some(s) = spotlight(editor) else {
        return;
    };
    let Some(mut kind) = editor
        .session
        .course
        .slide(&s.slide)
        .and_then(|sl| sl.object(&s.object))
        .map(|(o, _)| o.kind.clone())
    else {
        return;
    };
    let ObjectKind::Spotlight {
        targets,
        shape: current,
        adjust,
        ..
    } = &mut kind
    else {
        return;
    };
    if !targets.is_empty() || *current == Some(shape) {
        return;
    }
    *current = Some(shape);
    adjust.clear();
    editor.run(
        "object.update",
        json!({ "slide": s.slide, "object": s.object, "kind": kind }),
    );
}

/// Change the spotlight's entrance or exit with `change`; with none yet, it starts from Fade.
fn update_spotlight_animation(
    editor: &mut Editor,
    motion: Motion,
    change: impl FnOnce(&mut coursecraft_course::Animation),
) {
    let Some(s) = spotlight(editor) else {
        return;
    };
    let mut a = s
        .animation(motion)
        .cloned()
        .unwrap_or_else(|| coursecraft_course::Animation {
            effect: coursecraft_course::AnimEffect::new("fade"),
            duration_ms: 500,
            easing: coursecraft_course::Easing::default(),
            sequence: coursecraft_course::Sequence::default(),
            paragraph_starts_ms: None,
        });
    change(&mut a);
    let which = if motion == Motion::Exit {
        "exit"
    } else {
        "entrance"
    };
    editor.run(
        "object.set_animation",
        json!({ "slide": s.slide, "object": s.object, "which": which, "animation": a }),
    );
}

/// Give the spotlight's Reveal or Hide effect `def`, keeping its duration and easing.
pub fn set_spotlight_effect(
    editor: &mut Editor,
    motion: Motion,
    def: &coursecraft_course::SpotlightEffectDef,
) {
    let fresh = spotlight_animation(editor, motion).is_none();
    let id = def.id;
    let default_ms = def.default_duration_ms;
    update_spotlight_animation(editor, motion, |a| {
        a.effect = coursecraft_course::AnimEffect::new(id);
        if fresh {
            a.duration_ms = default_ms;
        }
        a.duration_ms = a.duration_ms.clamp(1, 60_000);
    });
}

/// Remove the spotlight's Reveal or Hide effect; nothing to do when it has none.
pub fn remove_spotlight_effect(editor: &mut Editor, motion: Motion) {
    let Some(s) = spotlight(editor).filter(|s| s.animation(motion).is_some()) else {
        return;
    };
    let which = if motion == Motion::Exit {
        "exit"
    } else {
        "entrance"
    };
    editor.run(
        "object.set_animation",
        json!({ "slide": s.slide, "object": s.object, "which": which, "animation": null }),
    );
}

/// Hole shapes Change Shape offers a standalone spotlight.
pub const SPOTLIGHT_SHAPES: [(coursecraft_course::ShapeKind, &str); 8] = [
    (coursecraft_course::ShapeKind::Rectangle, "Rectangle"),
    (
        coursecraft_course::ShapeKind::RoundedRectangle,
        "Rounded Rectangle",
    ),
    (coursecraft_course::ShapeKind::Ellipse, "Oval"),
    (coursecraft_course::ShapeKind::Triangle, "Triangle"),
    (coursecraft_course::ShapeKind::Diamond, "Diamond"),
    (coursecraft_course::ShapeKind::Hexagon, "Hexagon"),
    (coursecraft_course::ShapeKind::Octagon, "Octagon"),
    (coursecraft_course::ShapeKind::Heart, "Heart"),
];

/// Opacity (%), Padding (px) or Duration (s) of the selected spotlight; a committed edit is
/// one command.
pub fn spotlight_field(
    editor: &mut Editor,
    ui: &mut Ui,
    item: &'static Item,
    op: ContextOp,
    width: f32,
    enabled: bool,
) -> Response {
    let spot = spotlight(editor);
    let (current, range, suffix) = match op {
        ContextOp::SpotlightOpacity => (
            spot.as_ref().map_or(60.0, |s| (s.opacity * 100.0).round()),
            0.0..=100.0,
            " %",
        ),
        ContextOp::SpotlightPadding => (
            spot.as_ref().map_or(8.0, |s| s.padding),
            0.0..=coursecraft_course::SPOTLIGHT_MAX_PADDING,
            " px",
        ),
        ContextOp::SpotlightDuration(motion) => (
            spot.as_ref()
                .and_then(|s| s.animation(motion))
                .map_or(0.5, |a| a.duration_ms as f32 / 1000.0),
            0.1..=60.0,
            " s",
        ),
        _ => (0.0, 0.0..=0.0, ""),
    };
    let current = if current.is_finite() { current } else { 0.0 };
    let inner = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let p = coursecraft_render::palette(ui.ctx());
        let color = if enabled { p.text } else { p.text_disabled };
        ui.label(egui::RichText::new(tl!(item.label)).size(11.0).color(color));
        ui.add_enabled_ui(enabled, |ui| {
            ui.set_width(width);
            let id = egui::Id::unique(("ribbon_spotlight", item.id));
            match (op, spot.as_ref()) {
                (ContextOp::SpotlightOpacity, Some(s)) => {
                    crate::drag_preview::live_committed_number(
                        ui,
                        id,
                        current,
                        range,
                        suffix,
                        &s.slide,
                        |value| {
                            let opacity = (value / 100.0).clamp(0.0, 1.0);
                            (
                                "spotlight.set_style",
                                json!({ "slide": s.slide, "object": s.object, "opacity": opacity }),
                            )
                        },
                    )
                    .map(|cmd| (None, Some(cmd)))
                }
                (ContextOp::SpotlightPadding, Some(s)) => {
                    crate::drag_preview::live_committed_number(
                        ui,
                        id,
                        current,
                        range,
                        suffix,
                        &s.slide,
                        |value| {
                            (
                                "spotlight.set_style",
                                json!({ "slide": s.slide, "object": s.object, "padding": value }),
                            )
                        },
                    )
                    .map(|cmd| (None, Some(cmd)))
                }
                _ => crate::grid_panel::committed_number(ui, id, current, range, suffix)
                    .map(|v| (Some(v), None)),
            }
        })
        .inner
    });
    if let Some((opt_val, opt_cmd)) = inner.inner {
        if let Some((cmd, params)) = opt_cmd {
            editor.run(cmd, params);
        } else if let Some(value) = opt_val.filter(|v| v.is_finite())
            && (value - current).abs() > f32::EPSILON
            && let ContextOp::SpotlightDuration(motion) = op
        {
            let ms = (value * 1000.0).round().clamp(1.0, 60_000.0) as u32;
            update_spotlight_animation(editor, motion, |a| a.duration_ms = ms);
        }
    }
    inner.response
}

/// Linked Objects: the targets' names.
pub fn spotlight_targets_menu(editor: &Editor, ui: &mut Ui) {
    let names = spotlight(editor)
        .map(|s| s.target_names)
        .unwrap_or_default();
    if names.is_empty() {
        ui.label(crate::tl!("No linked objects"));
    }
    for name in names {
        ui.label(name);
    }
}

/// Veil Color: the colour picker.
pub fn spotlight_veil_menu(editor: &mut Editor, ui: &mut Ui) {
    let pending_id = egui::Id::unique("spotlight_veil_pending");
    let current = spotlight(editor).map_or_else(|| "#000000".to_owned(), |s| s.veil);
    let (mut hex, mut pending) = ui
        .ctx()
        .data(|d| d.get_temp::<(String, bool)>(pending_id))
        .filter(|(_, pending)| *pending)
        .unwrap_or((current, false));
    let parsed = coursecraft_render::parse_color(&coursecraft_course::Color(hex.trim().to_owned()));
    let swatch = crate::properties::color_picker_body(
        ui,
        &mut hex,
        parsed,
        pending_id,
        "spotlight_veil",
        &mut pending,
    );
    let commit = swatch || (pending && !ui.input(|i| i.pointer.any_down()));
    if commit && coursecraft_course::Color(hex.clone()).is_valid() {
        crate::properties::remember_color(ui.ctx(), &hex);
        set_spotlight_style(editor, json!({ "veil": hex }));
        pending = false;
    }
    ui.ctx()
        .data_mut(|d| d.insert_temp(pending_id, (hex, pending)));
}

/// Change Shape: the standalone hole's shapes.
pub fn spotlight_shapes_menu(editor: &mut Editor, ui: &mut Ui) {
    for (shape, label) in SPOTLIGHT_SHAPES {
        if ui.button(crate::tl!(label)).clicked() {
            set_spotlight_shape(editor, shape);
            ui.close();
        }
    }
}

/// Change Shape ▾: the shape gallery. One `shape.change_kind` per pick.
pub fn change_shape_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return;
    };
    let ids = editor.selection.ids();
    if ids.is_empty() {
        return;
    }
    let mut shapes = Vec::with_capacity(ids.len());
    for id in &ids {
        let Some((object, _)) = slide.object(id) else {
            return;
        };
        let ObjectKind::Shape { shape, .. } = &object.kind else {
            return;
        };
        shapes.push(*shape);
    }
    let current = shapes
        .first()
        .copied()
        .filter(|first| shapes.iter().all(|s| s == first));
    let slide_id = slide.id.clone();
    let mut picked = None;
    let output = crate::shape_gallery::show_shape_gallery_masks(
        ui,
        &mut editor.ui.shape_gallery_query,
        current,
        &mut |pick| picked = Some(pick),
    );
    editor.ui.shape_gallery_rects = output.icons;
    editor.ui.shape_gallery_search_rect = output.search_rect;
    if let Some(crate::shape_gallery::GalleryPick::Shape(kind)) = picked {
        let params = if ids.len() == 1 {
            json!({ "slide": slide_id, "object": ids[0], "shape": kind })
        } else {
            json!({ "slide": slide_id, "objects": ids, "shape": kind })
        };
        editor.run("shape.change_kind", params);
        ui.close();
    }
}

/// Easing of the Reveal or Hide.
pub fn spotlight_easing_menu(editor: &mut Editor, ui: &mut Ui, motion: Motion) {
    let current = spotlight_animation(editor, motion).map(|a| a.easing);
    for easing in coursecraft_course::Easing::ALL {
        if crate::widgets::radio(ui, current == Some(easing), crate::tl!(easing.label())).clicked()
        {
            update_spotlight_animation(editor, motion, |a| a.easing = easing);
            ui.close();
        }
    }
}

/// The selected slide's question.
fn selected_question(editor: &Editor) -> Option<coursecraft_course::Question> {
    editor
        .session
        .course
        .slide(&editor.selection.slide)
        .and_then(|s| s.question.clone())
}

/// Question Tools › Feedback ▾: By question, By choice (pick-one questions), None.
pub fn question_feedback_menu(editor: &mut Editor, ui: &mut Ui) {
    use coursecraft_course::FeedbackMode;
    let Some(q) = selected_question(editor) else {
        return;
    };
    let now = q.feedback_mode();
    for mode in [
        FeedbackMode::ByQuestion,
        FeedbackMode::ByChoice,
        FeedbackMode::None,
    ] {
        let allowed = mode != FeedbackMode::ByChoice || q.takes_choice_feedback();
        let label = crate::tl!(crate::question_form::feedback_mode_label(mode));
        let resp = ui.add_enabled(allowed, egui::Button::selectable(now == mode, label));
        let resp = if allowed {
            resp
        } else {
            resp.on_disabled_hover_text(crate::tl!(
                "Only multiple choice and true/false questions have feedback by choice"
            ))
        };
        if resp.clicked() {
            crate::question_form::apply_feedback_mode(editor, mode);
            ui.close();
        }
    }
}

/// Question Tools › Score ▾: By question, By choice, Partial credit, as the kind allows.
pub fn question_score_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some(q) = selected_question(editor) else {
        return;
    };
    let mut options = coursecraft_course::Question::scoring_options(q.kind);
    if options.is_empty() && !q.is_survey() {
        // Right or wrong as a whole, for the question's points.
        options = &[coursecraft_course::Scoring::AllOrNothing];
    }
    if options.is_empty() {
        ui.add_enabled(
            false,
            egui::Button::new(crate::tl!("This question is not scored")),
        );
        return;
    }
    for &scoring in options {
        let label = crate::tl!(crate::question_form::score_mode_label(scoring));
        if ui
            .add(egui::Button::selectable(q.scoring == scoring, label))
            .clicked()
        {
            crate::question_form::apply_scoring(editor, scoring);
            ui.close();
        }
    }
}

/// Question Tools › Attempts ▾.
pub fn question_attempts_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some(q) = selected_question(editor) else {
        return;
    };
    if q.is_survey() {
        ui.add_enabled(
            false,
            egui::Button::new(crate::tl!("This question is not graded")),
        );
        return;
    }
    for (label, n) in [
        ("1 attempt", 1_u32),
        ("2 attempts", 2),
        ("3 attempts", 3),
        ("5 attempts", 5),
        ("Unlimited", 0),
    ] {
        if ui
            .add(egui::Button::selectable(q.attempts == n, crate::tl!(label)))
            .clicked()
        {
            crate::question_form::apply_attempts(editor, n);
            ui.close();
        }
    }
}

/// Question Tools › Results Slide ▾: insert a results slide after this one, or go to one.
pub fn question_results_menu(editor: &mut Editor, ui: &mut Ui) {
    if ui
        .button(crate::tl!("Insert results slide"))
        .on_hover_text(crate::tl!("Add a results slide after this slide"))
        .clicked()
    {
        crate::toolbar::insert_results_slide(editor);
        ui.close();
    }
    let results: Vec<(String, String)> = editor
        .session
        .course
        .slides()
        .filter(|s| {
            s.triggers
                .iter()
                .chain(s.layers.iter().flat_map(|l| l.triggers.iter()))
                .any(|t| t.action == coursecraft_course::Action::SubmitResults)
        })
        .map(|s| (s.id.clone(), s.title.clone()))
        .collect();
    if !results.is_empty() {
        ui.separator();
    }
    for (id, title) in results {
        if ui
            .button(format!("{} {title}", crate::tl!("Go to")))
            .clicked()
        {
            editor.selection.slide = id;
            editor.selection.layer = None;
            editor.selection.clear_objects();
            ui.close();
        }
    }
}

/// The selected icons of the current slide.
fn selected_icons(editor: &Editor) -> Vec<&Object> {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return Vec::new();
    };
    editor
        .selection
        .ids()
        .iter()
        .filter_map(|id| slide.object(id).map(|(o, _)| o))
        .filter(|o| matches!(o.kind, ObjectKind::Icon { .. }))
        .collect()
}

/// The library names of the selected icons.
fn icon_names(editor: &Editor) -> Vec<String> {
    selected_icons(editor)
        .iter()
        .filter_map(|o| match &o.kind {
            ObjectKind::Icon { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// The selected table and its selected cell.
struct TableAt {
    slide: String,
    object: String,
    rows: usize,
    columns: usize,
    header_row: bool,
    banded_rows: bool,
    /// The selected cell's vertical alignment (none without a selected cell).
    valign: Option<coursecraft_course::VAlign>,
    /// Uniform cell margin (in px) if all four sides of the selected cell (or
    /// every cell in the table) share the same value.
    uniform_margin: Option<f32>,
    /// The cells Table Tools format: the selected range of cells grown over
    /// the merges it touches, else every cell, as (row, column, rows, columns).
    range: (usize, usize, usize, usize),
    /// The selected range of cells, when a cell is selected.
    cells: Option<(usize, usize, usize, usize)>,
    /// The selected range holds two or more cells that one merge can join.
    mergeable: bool,
    /// Column width fractions and row height fractions.
    widths: Vec<f32>,
    heights: Vec<f32>,
    frame: Rect,
    /// The selected cell, or the row and column past the end.
    row: usize,
    column: usize,
    /// The selected cell spans more than one row or column.
    merged: bool,
}

/// Whether the range `(row, column, rows, columns)` holds two or more visible
/// cells. A range grown over its merges can always be merged into one.
fn range_is_mergeable(
    rows: &[coursecraft_course::TableRow],
    columns: usize,
    (row, column, row_count, column_count): (usize, usize, usize, usize),
) -> bool {
    let owners = coursecraft_course::table_cell_owners(rows, columns);
    let mut seen: Option<(usize, usize)> = None;
    for r in row..row.saturating_add(row_count) {
        for c in column..column.saturating_add(column_count) {
            let Some(owner) = owners
                .get(r)
                .and_then(|line| line.get(c))
                .copied()
                .flatten()
            else {
                continue;
            };
            match seen {
                None => seen = Some(owner),
                Some(first) if first != owner => return true,
                Some(_) => {}
            }
        }
    }
    false
}

fn effective_cell_margins(cell: &coursecraft_course::TableCell) -> coursecraft_course::TextInsets {
    cell.margins.unwrap_or(coursecraft_course::TextInsets {
        left: coursecraft_course::TABLE_CELL_MARGIN,
        top: coursecraft_course::TABLE_CELL_MARGIN,
        right: coursecraft_course::TABLE_CELL_MARGIN,
        bottom: coursecraft_course::TABLE_CELL_MARGIN,
    })
}

fn table(editor: &Editor) -> Option<TableAt> {
    let (slide, object) = one(editor)?;
    let ObjectKind::Table {
        columns,
        rows,
        header_row,
        banded_rows,
        ..
    } = &object.kind
    else {
        return None;
    };
    let cell = editor.ui.table_cell;
    let selected = cell.and_then(|(r, c)| rows.get(r).and_then(|line| line.cells.get(c)));
    let merged = selected.is_some_and(|cell| cell.row_span > 1 || cell.col_span > 1);
    let cells = selected.and(editor.ui.table_range(object));
    let range = cells.unwrap_or((0, 0, rows.len(), columns.len()));
    let mergeable = cells.is_some_and(|r| range_is_mergeable(rows, columns.len(), r));
    let uniform_margin = if let Some(cell) = selected {
        let m = effective_cell_margins(cell);
        ((m.left - m.top).abs() < 0.01
            && (m.left - m.right).abs() < 0.01
            && (m.left - m.bottom).abs() < 0.01)
            .then_some(m.left)
    } else {
        let mut all = rows.iter().flat_map(|r| r.cells.iter());
        all.next().and_then(|first| {
            let m = effective_cell_margins(first);
            let same_sides = (m.left - m.top).abs() < 0.01
                && (m.left - m.right).abs() < 0.01
                && (m.left - m.bottom).abs() < 0.01;
            let all_match = all.all(|c| {
                let cm = effective_cell_margins(c);
                (cm.left - m.left).abs() < 0.01
                    && (cm.top - m.top).abs() < 0.01
                    && (cm.right - m.right).abs() < 0.01
                    && (cm.bottom - m.bottom).abs() < 0.01
            });
            (same_sides && all_match).then_some(m.left)
        })
    };
    Some(TableAt {
        slide: slide.id.clone(),
        object: object.id.clone(),
        rows: rows.len(),
        columns: columns.len(),
        header_row: *header_row,
        banded_rows: *banded_rows,
        valign: selected.map(|c| c.valign),
        uniform_margin,
        range,
        cells,
        mergeable,
        widths: columns.clone(),
        heights: rows.iter().map(|r| r.height).collect(),
        frame: object.frame,
        row: cell.map_or(rows.len(), |(r, _)| r.min(rows.len())),
        column: cell.map_or(columns.len(), |(_, c)| c.min(columns.len())),
        merged,
    })
}

/// Run an enabled contextual control.
pub fn run(editor: &mut Editor, op: ContextOp, _requests: &mut Vec<EditorRequest>) {
    if available(editor, op).is_err() {
        return;
    }
    match op {
        // The field commits its own value.
        ContextOp::Frame(_) => {}
        ContextOp::EditPoints => {
            if let Some((_, o)) = one(editor) {
                let id = o.id.clone();
                crate::canvas::start_path_edit(editor, &id);
            }
        }
        ContextOp::Crop => {
            if let Some((_, o)) = one(editor) {
                let id = o.id.clone();
                editor.start_crop(&id);
            }
        }
        ContextOp::ReplaceMedia | ContextOp::ImportCaptions => {
            let Some((_, o)) = one(editor) else {
                return;
            };
            let request = match (&o.kind, op) {
                (_, ContextOp::ImportCaptions) => EditorRequest::PickCaptions,
                (ObjectKind::Image { .. }, _) => EditorRequest::PickImage,
                (ObjectKind::Video { .. }, _) => EditorRequest::PickVideo,
                _ => EditorRequest::PickAudio,
            };
            editor.pending_image_pick = Some(crate::PendingImagePick::ReplaceObject(o.id.clone()));
            editor.request(request);
        }
        ContextOp::ResetPicture => reset_picture(editor),
        ContextOp::PictureZoom => {
            if let Some((slide, imgs)) = selected_images(editor) {
                let all_on = imgs
                    .iter()
                    .all(|o| matches!(o.kind, ObjectKind::Image { zoomable: true, .. }));
                let ids: Vec<String> = imgs.iter().map(|o| o.id.clone()).collect();
                let slide_id = slide.id.clone();
                let params = if ids.len() == 1 {
                    json!({ "slide": slide_id, "object": ids[0], "zoomable": !all_on })
                } else {
                    json!({ "slide": slide_id, "objects": ids, "zoomable": !all_on })
                };
                editor.run("image.set_style", params);
            }
        }
        ContextOp::ButtonIconPick => {
            if let Some((slide, o)) = one(editor) {
                let (slide, o) = (slide.id.clone(), o.clone());
                crate::icon_ui::open_button_picker(editor, &slide, &o);
            }
        }
        ContextOp::ButtonIconAlign => {
            if let Some((slide, o)) = one(editor)
                && let ObjectKind::Button {
                    icon: Some(icon), ..
                } = &o.kind
            {
                let all = coursecraft_course::ButtonIconPosition::ALL;
                let at = all.iter().position(|p| *p == icon.position).unwrap_or(0);
                let next = all[(at + 1) % all.len()];
                let params = json!({ "slide": slide.id, "object": o.id, "position": next });
                editor.run("button.set_icon", params);
            }
        }
        ContextOp::ButtonIconRemove => {
            if let Some((slide, o)) = one(editor) {
                let params = json!({ "slide": slide.id, "object": o.id, "icon": null });
                editor.run("button.set_icon", params);
            }
        }
        ContextOp::ExportMedia => {
            if let Some(src) = one(editor).and_then(|(_, o)| media_src(o)) {
                let src = src.to_owned();
                editor.request(EditorRequest::ExportMedia { src });
            }
        }
        ContextOp::AudioEditor => {
            if let Some((slide, o)) = one(editor) {
                let (sid, oid) = (slide.id.clone(), o.id.clone());
                editor.open_audio_editor(&sid, &oid);
            }
        }
        ContextOp::VideoEditor => {
            if let Some((slide, o)) = one(editor) {
                let (sid, oid) = (slide.id.clone(), o.id.clone());
                editor.open_video_editor(&sid, &oid);
            }
        }
        ContextOp::EditCaptions => {
            if let Some((slide, o)) = one(editor) {
                let (sid, oid) = (slide.id.clone(), o.id.clone());
                editor.open_captions_editor(&sid, &oid);
            }
        }
        ContextOp::ExportCaptions => {
            if let Some((slide, o)) = one(editor) {
                let (sid, oid) = (slide.id.clone(), o.id.clone());
                crate::captions_editor::export_captions(editor, &sid, &oid, false);
            }
        }
        ContextOp::DeleteCaptions => {
            if let Some((slide, o)) = one(editor) {
                let (sid, oid) = (slide.id.clone(), o.id.clone());
                crate::captions_editor::delete_captions(editor, &sid, &oid);
            }
        }
        ContextOp::IconChange => {
            if let Some((slide, o)) = one(editor) {
                let (slide, o) = (slide.id.clone(), o.clone());
                crate::icon_ui::open_replace(editor, &slide, &o);
            }
        }
        ContextOp::IconStyle(style) => {
            let ids: Vec<String> = selected_icons(editor)
                .iter()
                .map(|o| o.id.clone())
                .collect();
            let slide = editor.selection.slide.clone();
            editor.run(
                "icon.set",
                json!({ "slide": slide, "objects": ids, "style": style }),
            );
        }
        ContextOp::IconBackground(shape) => {
            let icons: Vec<(String, Option<coursecraft_course::IconBackground>)> =
                selected_icons(editor)
                    .iter()
                    .filter_map(|o| match &o.kind {
                        ObjectKind::Icon { background, .. } => {
                            Some((o.id.clone(), background.clone()))
                        }
                        _ => None,
                    })
                    .collect();
            let slide = editor.selection.slide.clone();
            // Each icon keeps its own colours, so one command per icon, as one step.
            if let [(id, background)] = icons.as_slice() {
                editor.run(
                    "icon.set",
                    json!({ "slide": slide, "object": id,
                            "background": crate::icon_ui::background_patch(background.as_ref(), shape) }),
                );
            } else {
                let ids: Vec<&String> = icons.iter().map(|(id, _)| id).collect();
                editor.run(
                    "icon.set",
                    json!({ "slide": slide, "objects": ids,
                            "background": crate::icon_ui::background_patch(None, shape) }),
                );
            }
        }
        ContextOp::TableHeaderRow => {
            if let Some(t) = table(editor) {
                editor.run(
                    "table.set_header_row",
                    json!({ "slide": t.slide, "object": t.object, "header_row": !t.header_row }),
                );
            }
        }
        ContextOp::TableBandedRows => {
            if let Some(t) = table(editor) {
                editor.run(
                    "table.set_options",
                    json!({ "slide": t.slide, "object": t.object, "banded_rows": !t.banded_rows }),
                );
            }
        }
        ContextOp::TableShading => {
            let color = editor.ui.table_pen.shading.clone();
            format_cells(editor, json!({ "fill": color }));
        }
        ContextOp::TableBorders => {
            let pen = &editor.ui.table_pen;
            let change = pen.border_change(&pen.last_border);
            format_cells(editor, change);
        }
        ContextOp::TableValign(v) => format_cells(editor, json!({ "valign": v })),
        // The field and the menu act on their own.
        ContextOp::TableMargins | ContextOp::TableRowHeight | ContextOp::TableColumnWidth => {}
        // The menus act on their own.
        ContextOp::ChartTypeMenu
        | ContextOp::ChartLegendMenu
        | ContextOp::ChartNumberFormatMenu
        | ContextOp::PictureBrightness
        | ContextOp::PictureContrast
        | ContextOp::PictureRecolor
        | ContextOp::PictureStyles
        | ContextOp::PictureShape
        | ContextOp::PictureBorder
        | ContextOp::PictureEffects
        | ContextOp::ChangeShape
        | ContextOp::VideoShowMode
        | ContextOp::VideoControls
        | ContextOp::MediaCompression => {}
        ContextOp::MediaVolume => toggle_media_mute(editor),
        ContextOp::ChartType(_)
        | ContextOp::ChartEditData
        | ContextOp::ChartLegend(_)
        | ContextOp::ChartShowValues
        | ContextOp::ChartPatterns
        | ContextOp::ChartNumberFormat(_) => run_chart(editor, op),
        ContextOp::TableDistributeRows | ContextOp::TableDistributeColumns => {
            if let Some(t) = table(editor) {
                let (key, n) = if op == ContextOp::TableDistributeRows {
                    ("rows", t.rows)
                } else {
                    ("columns", t.columns)
                };
                #[allow(clippy::cast_precision_loss)]
                let share = 1.0 / n.max(1) as f32;
                editor.run(
                    "table.resize",
                    json!({ "slide": t.slide, "object": t.object, key: vec![share; n] }),
                );
            }
        }
        ContextOp::TableInsertAbove
        | ContextOp::TableInsertBelow
        | ContextOp::TableInsertLeft
        | ContextOp::TableInsertRight
        | ContextOp::TableDeleteRow
        | ContextOp::TableDeleteColumn
        | ContextOp::TableMerge
        | ContextOp::TableSplit => table_edit(editor, op),
        ContextOp::QuestionPanel => {
            crate::dock::request_bottom_tab(editor, crate::BottomTab::Question);
        }
        ContextOp::QuestionView(form) => crate::question_form::set_form_view(editor, form),
        // The menus act on their own.
        ContextOp::QuestionFeedback
        | ContextOp::QuestionResults
        | ContextOp::QuestionScore
        | ContextOp::QuestionAttempts => {}
        ContextOp::QuestionShuffle => {
            let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
                return;
            };
            let Some(mut question) = slide.question.clone() else {
                return;
            };
            question.shuffle = !question.shuffle;
            let slide = slide.id.clone();
            editor.run(
                "question.set",
                json!({ "slide": slide, "question": question }),
            );
        }
        ContextOp::SpotlightLink => {
            if let Some(s) = spotlight(editor) {
                let targets: Vec<String> = s.targets.into_iter().chain(s.others).collect();
                editor.run(
                    "spotlight.set_targets",
                    json!({ "slide": s.slide, "object": s.object, "targets": targets }),
                );
            }
        }
        ContextOp::SpotlightUnlink => {
            if let Some(s) = spotlight(editor) {
                editor.run(
                    "spotlight.set_targets",
                    json!({ "slide": s.slide, "object": s.object, "targets": [] }),
                );
            }
        }
        ContextOp::SpotlightHole(hole) => set_spotlight_style(editor, json!({ "hole": hole })),
        ContextOp::SpotlightPreview(motion) => {
            if let Some(s) = spotlight(editor)
                && let Some(a) = s.animation(motion).cloned()
            {
                let slot = crate::anim_preview::Slot::of_exit(motion == Motion::Exit);
                editor
                    .ui
                    .anim_preview
                    .play(&s.slide, vec![s.object.clone()], slot, a);
            }
        }
        // The fields and menus act on their own.
        ContextOp::SpotlightTargets
        | ContextOp::SpotlightVeil
        | ContextOp::SpotlightOpacity
        | ContextOp::SpotlightPadding
        | ContextOp::SpotlightShape
        | ContextOp::SpotlightDuration(_)
        | ContextOp::SpotlightEasing(_) => {}
    }
}

fn table_edit(editor: &mut Editor, op: ContextOp) {
    let Some(t) = table(editor) else {
        return;
    };
    let base = json!({ "slide": t.slide, "object": t.object });
    let with = |extra: serde_json::Value| {
        let mut params = base.clone();
        if let (Some(p), Some(e)) = (params.as_object_mut(), extra.as_object()) {
            p.extend(e.clone());
        }
        params
    };
    // Without a selected cell a row or column is added at the end or the
    // last one deleted; with a range every row or column it spans counts.
    let (row, column, row_count, column_count) = t.cells.unwrap_or((t.row, t.column, 1, 1));
    let room_rows = coursecraft_course::TABLE_MAX_AXIS
        .saturating_sub(t.rows)
        .max(1);
    let room_columns = coursecraft_course::TABLE_MAX_AXIS
        .saturating_sub(t.columns)
        .max(1);
    let (cmd, index, count) = match op {
        ContextOp::TableInsertAbove => ("table.insert_row", row, row_count.min(room_rows)),
        ContextOp::TableInsertBelow => (
            "table.insert_row",
            row.saturating_add(row_count).min(t.rows),
            row_count.min(room_rows),
        ),
        ContextOp::TableInsertLeft => (
            "table.insert_column",
            column,
            column_count.min(room_columns),
        ),
        ContextOp::TableInsertRight => (
            "table.insert_column",
            column.saturating_add(column_count).min(t.columns),
            column_count.min(room_columns),
        ),
        ContextOp::TableDeleteRow => (
            "table.delete_row",
            row.min(t.rows.saturating_sub(1)),
            row_count,
        ),
        ContextOp::TableDeleteColumn => (
            "table.delete_column",
            column.min(t.columns.saturating_sub(1)),
            column_count,
        ),
        ContextOp::TableMerge => {
            let merged = editor.run(
                "table.merge",
                with(json!({
                    "row": row, "column": column, "rows": row_count, "columns": column_count,
                })),
            );
            if merged.is_some() {
                editor.ui.set_table_cell(Some((row, column)));
            }
            return;
        }
        ContextOp::TableSplit => {
            editor.run(
                "table.split",
                with(json!({ "row": t.row, "column": t.column })),
            );
            return;
        }
        _ => return,
    };
    let step = (cmd.to_owned(), with(json!({ "index": index })));
    let done = if count > 1 {
        // One batch keeps the whole change one undo step.
        editor.run_batch(&vec![step; count]).is_some()
    } else {
        editor.run(&step.0, step.1).is_some()
    };
    if done && t.cells.is_some() {
        match op {
            ContextOp::TableDeleteRow => {
                let left = t.rows.saturating_sub(count).max(1);
                editor
                    .ui
                    .set_table_cell(Some((row.min(left.saturating_sub(1)), column)));
            }
            ContextOp::TableDeleteColumn => {
                let left = t.columns.saturating_sub(count).max(1);
                editor
                    .ui
                    .set_table_cell(Some((row, column.min(left.saturating_sub(1)))));
            }
            _ => {}
        }
    }
}

/// Clear the crop and give the picture its own size, keeping its top left.
fn reset_picture(editor: &mut Editor) {
    let Some((slide, o)) = one(editor) else {
        return;
    };
    let ObjectKind::Image {
        src,
        adjust,
        reflection,
        soft_edge,
        effect_3d,
        frame,
        ..
    } = &o.kind
    else {
        return;
    };
    let has_adjust = adjust.is_some()
        || reflection.is_some()
        || soft_edge.is_some()
        || effect_3d.is_some()
        || frame.is_some();
    let (slide, id, frame, src) = (slide.id.clone(), o.id.clone(), o.frame, src.clone());
    let mut params = json!({ "slide": slide, "object": id, "crop": null });
    if let Some((w, h)) = editor.natural_image_size(&src)
        && w.is_finite()
        && h.is_finite()
        && w >= 1.0
        && h >= 1.0
    {
        params["frame"] = json!(Rect { w, h, ..frame });
    }
    if has_adjust {
        // Crop, size, adjustments, reflection and soft edge go back together: one undo step.
        let clear = json!({
            "slide": slide, "object": id,
            "adjust": null, "reflection": null, "soft_edge": null, "effect_3d": null,
            "frame": null
        });
        editor.run_batch(&[
            ("object.set_crop".to_owned(), params),
            ("image.set_style".to_owned(), clear),
        ]);
    } else {
        editor.run("object.set_crop", params);
    }
}

/// Largest offset or size the ribbon's number fields offer, in slide pixels.
const MAX_SPAN: f32 = 20_000.0;

/// A label and a number field of the selected object's frame (or the edited
/// custom state's frame in Edit-State Mode); a committed edit runs
/// `object.set_frame` or `object.patch_state` once.
pub fn number_field(
    editor: &mut Editor,
    ui: &mut Ui,
    item: &'static Item,
    field: FrameField,
    width: f32,
    enabled: bool,
) -> Response {
    let edit_state = editor.editing_custom_state().and_then(|session| {
        let (s, o) = one(editor)?;
        (s.id == session.slide_id
            && o.id == session.object_id
            && session.selected_extra.is_none()
            && !o.locked)
            .then(|| session.state_name.clone())
    });
    let target = one(editor).map(|(s, o)| {
        let frame = edit_state
            .as_deref()
            .map_or(o.frame, |name| o.resolved_frame(name));
        (s.id.clone(), o.id.clone(), frame)
    });
    super::widgets::field_spacing(ui);
    let inner = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let p = coursecraft_render::palette(ui.ctx());
        let color = if enabled { p.text } else { p.text_disabled };
        ui.label(egui::RichText::new(tl!(item.label)).size(11.0).color(color));
        let frame = target.as_ref().map_or(Rect::default(), |(_, _, f)| *f);
        let (current, range) = match field {
            FrameField::X => (frame.x, -MAX_SPAN..=MAX_SPAN),
            FrameField::Y => (frame.y, -MAX_SPAN..=MAX_SPAN),
            FrameField::Width => (frame.w, 1.0..=MAX_SPAN),
            FrameField::Height => (frame.h, 1.0..=MAX_SPAN),
        };
        ui.add_enabled_ui(enabled, |ui| {
            ui.set_width(width);
            let id = egui::Id::unique(("ribbon_frame", item.id));
            if let Some((slide, object, frame)) = target.as_ref() {
                crate::drag_preview::live_committed_value(ui, id, current, range, slide, |value| {
                    let frame = match field {
                        FrameField::X => Rect { x: value, ..*frame },
                        FrameField::Y => Rect { y: value, ..*frame },
                        FrameField::Width => Rect { w: value, ..*frame },
                        FrameField::Height => Rect { h: value, ..*frame },
                    };
                    if let Some(state_name) = &edit_state {
                        (
                            "object.patch_state",
                            json!({
                                "slide": slide,
                                "object": object,
                                "name": state_name,
                                "patch": { "frame": frame },
                            }),
                        )
                    } else {
                        (
                            "object.set_frame",
                            json!({ "slide": slide, "object": object, "frame": frame }),
                        )
                    }
                })
            } else {
                let _ = crate::grid_panel::committed_value(ui, id, current, range);
                None
            }
        })
        .inner
    });
    if let Some((cmd, params)) = inner.inner {
        editor.run(cmd, params);
    }
    inner.response
}

/// The caption colour of a context in theme `mode`. Each colour keeps at least
/// 4.5:1 against the ribbon panel, and against the caption's own tinted block, in
/// its theme: light tints on the dark panel, deep shades on the light one.
#[must_use]
pub fn caption_color(context: Context, mode: coursecraft_render::ThemeMode) -> egui::Color32 {
    use coursecraft_render::ThemeMode;
    let rgb = |hex: u32| egui::Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
    match mode {
        ThemeMode::Dark => match context {
            Context::Drawing => rgb(0xF0_A8_47),
            Context::Button => rgb(0x4C_C8_8F),
            Context::Picture => rgb(0xBF_9B_F5),
            Context::Video | Context::Audio => rgb(0xF5_89_B0),
            Context::Table => rgb(0x6F_A6_F5),
            Context::Chart => rgb(0x63_C7_B2),
            Context::Icon => rgb(0x45_C4_D2),
            Context::Spotlight => rgb(0xE6_C8_4C),
            Context::Question => rgb(0xEE_8A_5E),
        },
        ThemeMode::Light => match context {
            Context::Drawing => rgb(0x8A_51_00),
            Context::Button => rgb(0x18_66_42),
            Context::Picture => rgb(0x6E_3D_B3),
            Context::Video | Context::Audio => rgb(0xA3_2D_5C),
            Context::Table => rgb(0x24_59_A8),
            Context::Chart => rgb(0x16_6B_5C),
            Context::Icon => rgb(0x13_6A_76),
            Context::Spotlight => rgb(0x6B_55_00),
            Context::Question => rgb(0x9C_40_15),
        },
    }
}

/// The one selected chart, for Chart Tools.
struct SelectedChart {
    slide: String,
    object: String,
    chart_kind: coursecraft_course::ChartKind,
    legend: coursecraft_course::ChartLegendPosition,
    show_values: bool,
    /// What a pie or doughnut says on its slices; `None` for other charts.
    slice_labels: Option<coursecraft_course::ChartSliceLabels>,
    patterns: bool,
    number_format: coursecraft_course::ChartNumberFormat,
}

impl SelectedChart {
    fn shows_values(&self) -> bool {
        self.slice_labels
            .map_or(self.show_values, |labels| labels.has_value())
    }
}

fn selected_chart(editor: &Editor) -> Option<SelectedChart> {
    let (slide, object) = one(editor)?;
    match &object.kind {
        ObjectKind::Chart {
            chart_kind,
            legend,
            show_values,
            slice_labels,
            patterns,
            number_format,
            ..
        } => Some(SelectedChart {
            slide: slide.id.clone(),
            object: object.id.clone(),
            chart_kind: *chart_kind,
            legend: *legend,
            show_values: *show_values,
            slice_labels: chart_kind
                .is_pie_like()
                .then(|| coursecraft_course::ChartSliceLabels::of(*slice_labels, *show_values)),
            patterns: *patterns,
            number_format: *number_format,
        }),
        _ => None,
    }
}

fn run_chart(editor: &mut Editor, op: ContextOp) {
    if let Some((_, o)) = one(editor)
        && o.locked
    {
        editor.set_status(tl!("Unlock the object first"));
        return;
    }
    if op == ContextOp::ChartEditData {
        crate::chart_data::open_selected(editor);
        return;
    }
    let Some(c) = selected_chart(editor) else {
        return;
    };
    let params = match op {
        ContextOp::ChartType(chart_kind) => {
            json!({ "slide": c.slide, "object": c.object, "chart_kind": chart_kind })
        }
        ContextOp::ChartLegend(legend) => {
            json!({ "slide": c.slide, "object": c.object, "legend": legend })
        }
        ContextOp::ChartShowValues => {
            use coursecraft_course::ChartSliceLabels as Labels;
            match c.slice_labels {
                // The shares of a pie stay as they are.
                Some(now) => {
                    let next = match now {
                        Labels::None => Labels::Value,
                        Labels::Value => Labels::None,
                        Labels::Percent => Labels::ValuePercent,
                        Labels::ValuePercent => Labels::Percent,
                    };
                    json!({ "slide": c.slide, "object": c.object, "slice_labels": next })
                }
                None => {
                    json!({ "slide": c.slide, "object": c.object, "show_values": !c.show_values })
                }
            }
        }
        ContextOp::ChartPatterns => {
            json!({ "slide": c.slide, "object": c.object, "patterns": !c.patterns })
        }
        ContextOp::ChartNumberFormat(number_format) => {
            json!({ "slide": c.slide, "object": c.object, "number_format": number_format })
        }
        _ => return,
    };
    editor.run("chart.set_options", params);
}

/// The pen Table Tools › Borders draws with, the last border set and the last
/// Shading colour.
#[derive(Debug, Clone, PartialEq)]
pub struct TablePen {
    /// `#RRGGBB`.
    pub color: String,
    /// Slide pixels.
    pub width: f32,
    /// Solid, dashed, dotted or dash-dot.
    pub dash: coursecraft_course::DashStyle,
    pub shading: String,
    /// The border set Borders' main part repeats: a `table.format_cells`
    /// `border` value, or `none` for No Border.
    pub last_border: String,
}

impl Default for TablePen {
    fn default() -> Self {
        Self {
            color: "#1F1F1F".into(),
            width: 1.0,
            dash: coursecraft_course::DashStyle::Solid,
            shading: "#DCE6F2".into(),
            last_border: "all".into(),
        }
    }
}

impl TablePen {
    /// The pen as an outline for `table.format_cells`.
    #[must_use]
    pub fn line(&self) -> serde_json::Value {
        let mut line = json!({ "color": self.color, "width": self.width });
        if self.dash != coursecraft_course::DashStyle::Solid
            && let (Some(map), Ok(dash)) = (line.as_object_mut(), serde_json::to_value(self.dash))
        {
            map.insert("dash".into(), dash);
        }
        line
    }

    /// The `table.format_cells` change that draws `set` with this pen; `none`
    /// clears every edge.
    #[must_use]
    pub fn border_change(&self, set: &str) -> serde_json::Value {
        if set == NO_BORDER {
            json!({ "border": "all", "line": null })
        } else {
            json!({ "border": set, "line": self.line() })
        }
    }
}

/// The `TablePen::last_border` value of No Border.
pub const NO_BORDER: &str = "none";

/// Pen styles the Borders menu offers: label and dash.
pub const PEN_STYLES: [(&str, coursecraft_course::DashStyle); 4] = [
    ("Solid", coursecraft_course::DashStyle::Solid),
    ("Dash", coursecraft_course::DashStyle::Dash),
    ("Dot", coursecraft_course::DashStyle::Dot),
    ("Dash-dot", coursecraft_course::DashStyle::DashDot),
];

/// Pen weights the Borders menu offers, in slide pixels.
pub const PEN_WEIGHTS: [f32; 7] = [0.5, 1.0, 1.5, 2.0, 3.0, 4.5, 6.0];

/// Cell margin presets: label and the margin on every side, in slide pixels.
pub const MARGIN_PRESETS: [(&str, f32); 4] = [
    ("Normal", 6.0),
    ("None", 0.0),
    ("Narrow", 3.0),
    ("Wide", 12.0),
];

/// Which edges the Borders menu draws: label and `table.format_cells` `border`.
pub const BORDER_SETS: [(&str, &str); 9] = [
    ("All Borders", "all"),
    ("Outside Borders", "outside"),
    ("Inside Borders", "inside"),
    ("Top Border", "top"),
    ("Bottom Border", "bottom"),
    ("Left Border", "left"),
    ("Right Border", "right"),
    ("Inside Horizontal Border", "inside_horizontal"),
    ("Inside Vertical Border", "inside_vertical"),
];

/// Whether one table is selected, for the table style gallery.
pub fn table_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.is_editing_custom_state() {
        return Err(super::STATE);
    }
    table(editor).map(|_| ()).ok_or("Select one table")
}

/// The selected table's style.
#[must_use]
pub fn current_table_style(editor: &Editor) -> Option<coursecraft_course::TableStyle> {
    match one(editor).map(|(_, o)| &o.kind) {
        Some(ObjectKind::Table { style, .. }) => style.clone(),
        _ => None,
    }
}

/// Apply `style` (or clear it) on the selected table.
pub fn set_table_style(editor: &mut Editor, style: Option<coursecraft_course::TableStyle>) {
    if let Some(t) = table(editor) {
        editor.run(
            "table.set_style",
            json!({ "slide": t.slide, "object": t.object, "style": style }),
        );
    }
}

/// Run `table.format_cells` on the selected cell, or on every cell.
pub fn format_cells(editor: &mut Editor, change: serde_json::Value) {
    let Some(t) = table(editor) else {
        return;
    };
    let (row, column, rows, columns) = t.range;
    let mut params = json!({
        "slide": t.slide, "object": t.object,
        "row": row, "column": column, "rows": rows, "columns": columns,
    });
    if let (Some(p), Some(c)) = (params.as_object_mut(), change.as_object()) {
        p.extend(c.clone());
    }
    editor.run("table.format_cells", params);
}

/// Shading ▾: the theme, palette and recent colours, the colour wheel, then No Fill.
pub fn shading_menu(editor: &mut Editor, ui: &mut Ui) {
    // The picker reads the theme rows from the context; keep them current even
    // before the first frame publishes them.
    crate::properties::publish_theme_colors(ui.ctx(), &editor.session.course.theme);
    let pending_id = egui::Id::unique("table_shading_pending");
    let (mut hex, mut pending) = ui
        .ctx()
        .data(|d| d.get_temp::<(String, bool)>(pending_id))
        .filter(|(_, pending)| *pending)
        .unwrap_or_else(|| (editor.ui.table_pen.shading.clone(), false));
    let parsed = coursecraft_render::parse_color(&coursecraft_course::Color(hex.trim().to_owned()));
    let swatch = crate::properties::color_picker_body(
        ui,
        &mut hex,
        parsed,
        pending_id,
        "table_shading",
        &mut pending,
    );
    let commit = swatch || (pending && !ui.input(|i| i.pointer.any_down()));
    if commit && coursecraft_course::Color(hex.clone()).is_valid() {
        crate::properties::remember_color(ui.ctx(), &hex);
        editor.ui.table_pen.shading.clone_from(&hex);
        format_cells(editor, json!({ "fill": hex }));
        pending = false;
        if swatch {
            ui.close();
        }
    }
    ui.ctx()
        .data_mut(|d| d.insert_temp(pending_id, (hex, pending)));
    ui.separator();
    if ui.button(crate::tl!("No Fill")).clicked() {
        format_cells(editor, json!({ "fill": null }));
        ui.close();
    }
}

/// The bar under the Shading icon: the colour its main part applies.
#[must_use]
pub fn shading_bar(editor: &Editor) -> egui::Color32 {
    coursecraft_render::parse_color(&coursecraft_course::Color(
        editor.ui.table_pen.shading.clone(),
    ))
    .unwrap_or(egui::Color32::GRAY)
}

/// The colour of a menu's faint icon lines: the text colour, dimmed.
fn faint(color: egui::Color32) -> egui::Color32 {
    color.gamma_multiply(0.35)
}

/// A 16 px atom showing border set `set`, in the button's text colour.
fn border_atom(set: &'static str) -> egui::Atom<'static> {
    egui::Atom::paint(egui::vec2(16.0, 16.0), move |ui, args| {
        let strong = args.fallback_text_color;
        crate::table_border_icons::paint_border_icon(
            ui.painter(),
            args.rect,
            set,
            strong,
            faint(strong),
        );
    })
}

/// A 36 px wide atom previewing a pen line of `width` and `dash`.
fn pen_atom(width: f32, dash: coursecraft_course::DashStyle) -> egui::Atom<'static> {
    egui::Atom::paint(egui::vec2(36.0, 12.0), move |ui, args| {
        crate::table_border_icons::paint_pen_line(
            ui.painter(),
            args.rect,
            width,
            dash,
            args.fallback_text_color,
        );
    })
}

/// A 16 px atom filled with `color`, framed.
fn swatch_atom(color: egui::Color32) -> egui::Atom<'static> {
    egui::Atom::paint(egui::vec2(16.0, 12.0), move |ui, args| {
        let frame = faint(args.fallback_text_color);
        ui.painter()
            .rect_filled(args.rect, egui::CornerRadius::same(2), color);
        ui.painter().rect_stroke(
            args.rect,
            egui::CornerRadius::same(2),
            egui::Stroke::new(1.0, frame),
            egui::StrokeKind::Inside,
        );
    })
}

/// Borders ▾: which edges take the pen, No Border, and the pen itself (weight,
/// style, colour). A pick is remembered for the main part of the button.
pub fn borders_menu(editor: &mut Editor, ui: &mut Ui) {
    let sets = BORDER_SETS
        .iter()
        .copied()
        .chain(std::iter::once(("No Border", NO_BORDER)));
    super::widgets::menu_heading(ui, crate::tl!("Draw borders"));
    for (label, set) in sets {
        let on = editor.ui.table_pen.last_border == set;
        let button = egui::Button::selectable(on, (border_atom(set), crate::tl!(label)));
        if ui.add(button).clicked() {
            editor.ui.table_pen.last_border = set.to_owned();
            let change = editor.ui.table_pen.border_change(set);
            format_cells(editor, change);
            ui.close();
        }
    }
    super::widgets::menu_heading(ui, crate::tl!("Pen"));
    let pen_dash = editor.ui.table_pen.dash;
    ui.menu_button(crate::tl!("Pen Weight"), |ui| {
        for w in PEN_WEIGHTS {
            let on = (editor.ui.table_pen.width - w).abs() < f32::EPSILON;
            let button = egui::Button::selectable(on, (pen_atom(w, pen_dash), format!("{w} px")));
            if ui.add(button).clicked() {
                editor.ui.table_pen.width = w;
            }
        }
    });
    let pen_width = editor.ui.table_pen.width;
    ui.menu_button(crate::tl!("Pen Style"), |ui| {
        for (label, dash) in PEN_STYLES {
            let on = editor.ui.table_pen.dash == dash;
            let button = egui::Button::selectable(
                on,
                (pen_atom(pen_width.max(1.5), dash), crate::tl!(label)),
            );
            if ui.add(button).clicked() {
                editor.ui.table_pen.dash = dash;
            }
        }
    });
    let pen_color = coursecraft_render::parse_color(&coursecraft_course::Color(
        editor.ui.table_pen.color.clone(),
    ))
    .unwrap_or(egui::Color32::GRAY);
    let colour_button = egui::Button::new((swatch_atom(pen_color), crate::tl!("Pen Colour")))
        .right_text(egui::containers::menu::SubMenuButton::arrow_atom(None));
    egui::containers::menu::SubMenuButton::from_button(colour_button).ui(ui, |ui| {
        let pending_id = egui::Id::unique("table_pen_pending");
        let mut pending = false;
        let mut hex = editor.ui.table_pen.color.clone();
        let parsed =
            coursecraft_render::parse_color(&coursecraft_course::Color(hex.trim().to_owned()));
        crate::properties::color_picker_body(
            ui,
            &mut hex,
            parsed,
            pending_id,
            "table_pen",
            &mut pending,
        );
        if coursecraft_course::Color(hex.clone()).is_valid() {
            editor.ui.table_pen.color = hex;
        }
    });
}

/// Video Tools › Show Video ▾.
pub fn video_show_mode_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some((slide, obj)) = one(editor) else {
        return;
    };
    let ObjectKind::Video { new_window, .. } = &obj.kind else {
        return;
    };
    let current = *new_window;
    let (slide_id, obj_id) = (slide.id.clone(), obj.id.clone());
    let choices: [(bool, &str); 2] = [(false, "On slide"), (true, "In new window")];
    for (choice, label) in choices {
        let selected = current == choice;
        let loc = if label == "Light" {
            crate::tc!("compression", "Light")
        } else {
            crate::tl!(label)
        };
        let mut button = egui::Button::selectable(selected, loc);
        if selected {
            button = button.shortcut_text("✓");
        }
        if ui.add(button).clicked() {
            if !selected {
                editor.run(
                    "object.set_media",
                    json!({
                        "slide": slide_id,
                        "object": obj_id,
                        "new_window": choice,
                    }),
                );
            }
            ui.close();
        }
    }
}

/// Video Tools › Video Controls ▾.
pub fn video_controls_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some((slide, obj)) = one(editor) else {
        return;
    };
    if obj.locked {
        return;
    }
    let ObjectKind::Video { controls, .. } = &obj.kind else {
        return;
    };
    let current = *controls;
    let (slide_id, obj_id) = (slide.id.clone(), obj.id.clone());
    let choices: [(VideoControls, &str); 3] = [
        (VideoControls::None, "None"),
        (VideoControls::OnHover, "On hover"),
        (VideoControls::Always, "Always"),
    ];
    for (choice, label) in choices {
        let selected = current == choice;
        let loc = if label == "Light" {
            crate::tc!("compression", "Light")
        } else {
            crate::tl!(label)
        };
        let mut button = egui::Button::selectable(selected, loc);
        if selected {
            button = button.shortcut_text("✓");
        }
        if ui.add(button).clicked() {
            if !selected {
                editor.run(
                    "object.set_media",
                    json!({
                        "slide": slide_id,
                        "object": obj_id,
                        "controls": crate::properties::media::video_controls_param(choice),
                    }),
                );
            }
            ui.close();
        }
    }
}

fn video_controls_available(editor: &Editor) -> Result<(), &'static str> {
    match one(editor) {
        Some((_, o)) if matches!(o.kind, ObjectKind::Video { .. }) => {
            if o.locked {
                Err(crate::properties::size::LOCKED_TOOLTIP)
            } else {
                Ok(())
            }
        }
        _ => Err("Select one video"),
    }
}

fn media_volume_available(editor: &Editor) -> Result<(), &'static str> {
    match one(editor) {
        Some((_, o)) if matches!(o.kind, ObjectKind::Video { .. } | ObjectKind::Audio { .. }) => {
            if o.locked {
                Err(crate::properties::size::LOCKED_TOOLTIP)
            } else {
                Ok(())
            }
        }
        _ => Err("Select one video or audio"),
    }
}

/// Volume level and mute-restore helpers for `video_opt.volume` and `audio_opt.volume`.
pub(crate) fn media_volume_icon(editor: &Editor) -> Option<coursecraft_render::Icon> {
    let (_, obj) = one(editor)?;
    let volume = match &obj.kind {
        ObjectKind::Audio { volume, .. } | ObjectKind::Video { volume, .. } => *volume,
        _ => return None,
    };
    Some(volume_icon_for(volume))
}

fn volume_icon_for(volume: f32) -> coursecraft_render::Icon {
    if !volume.is_finite() || volume <= 0.0 {
        coursecraft_render::Icon::SpeakerSlash
    } else if volume <= 0.5 {
        coursecraft_render::Icon::SpeakerLow
    } else {
        coursecraft_render::Icon::SpeakerHigh
    }
}

fn toggle_media_mute(editor: &mut Editor) {
    let Some((slide, obj)) = one(editor) else {
        return;
    };
    let current = match &obj.kind {
        ObjectKind::Audio { volume, .. } | ObjectKind::Video { volume, .. } => *volume,
        _ => return,
    };
    let key = (slide.id.clone(), obj.id.clone());
    let target = if current.is_finite() && current > 0.0 {
        editor
            .ui
            .ribbon
            .last_media_volume
            .insert(key.clone(), current);
        0.0
    } else {
        editor
            .ui
            .ribbon
            .last_media_volume
            .get(&key)
            .copied()
            .filter(|v| v.is_finite() && *v > 0.0 && *v <= 1.0)
            .unwrap_or(1.0)
    };
    editor.run(
        "object.set_media",
        json!({
            "slide": key.0,
            "object": key.1,
            "volume": target,
        }),
    );
}

/// Video Tools › Volume ▾ / Audio Tools › Audio Volume ▾.
pub fn media_volume_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some((slide, obj)) = one(editor) else {
        return;
    };
    if obj.locked {
        return;
    }
    let (current, section) = match &obj.kind {
        ObjectKind::Audio { volume, .. } => (*volume, crate::panels::Section::ObjectAudio),
        ObjectKind::Video { volume, .. } => (*volume, crate::panels::Section::ObjectVideo),
        _ => return,
    };
    let (slide_id, obj_id) = (slide.id.clone(), obj.id.clone());
    let levels: [(f32, &str); 5] = [
        (0.0, "0% (Muted)"),
        (0.25, "25%"),
        (0.5, "50%"),
        (0.75, "75%"),
        (1.0, "100%"),
    ];
    for (level, label) in levels {
        let selected = current.is_finite() && (current - level).abs() < 0.005;
        let loc = if label == "Light" {
            crate::tc!("compression", "Light")
        } else {
            crate::tl!(label)
        };
        let mut button = egui::Button::selectable(selected, loc);
        if selected {
            button = button.shortcut_text("✓");
        }
        if ui.add(button).clicked() {
            if !selected {
                let key = (slide_id.clone(), obj_id.clone());
                if level > 0.0 {
                    editor.ui.ribbon.last_media_volume.insert(key, level);
                } else if current.is_finite() && current > 0.0 {
                    editor.ui.ribbon.last_media_volume.insert(key, current);
                }
                editor.run(
                    "object.set_media",
                    json!({
                        "slide": slide_id,
                        "object": obj_id,
                        "volume": level,
                    }),
                );
            }
            ui.close();
        }
    }
    ui.separator();
    let more_label = if section == crate::panels::Section::ObjectVideo {
        crate::tl!("Video options…")
    } else {
        crate::tl!("Audio options…")
    };
    if ui.button(more_label).clicked() {
        crate::panels::open_at(editor, crate::dock::Panel::Properties, Some(section));
        ui.close();
    }
}

/// Video Tools › Compression ▾ / Audio Tools › Compression ▾.
pub fn media_compression_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some((slide, obj)) = one(editor) else {
        return;
    };
    let current = match &obj.kind {
        ObjectKind::Audio { compression, .. } | ObjectKind::Video { compression, .. } => {
            *compression
        }
        _ => return,
    };
    let (slide_id, obj_id) = (slide.id.clone(), obj.id.clone());
    let choices: [(Option<MediaCompression>, &str); 5] = [
        (None, "Course setting (default)"),
        (Some(MediaCompression::Original), "Original"),
        (Some(MediaCompression::High), "High"),
        (Some(MediaCompression::Standard), "Standard"),
        (Some(MediaCompression::Light), "Light"),
    ];
    for (choice, label) in choices {
        let selected = current == choice;
        let loc = if label == "Light" {
            crate::tc!("compression", "Light")
        } else {
            crate::tl!(label)
        };
        let mut button = egui::Button::selectable(selected, loc);
        if selected {
            button = button.shortcut_text("✓");
        }
        if ui.add(button).clicked() {
            if !selected {
                editor.run(
                    "object.set_media",
                    json!({
                        "slide": slide_id,
                        "object": obj_id,
                        "compression": crate::properties::media_compression_param(choice),
                    }),
                );
            }
            ui.close();
        }
    }
}

/// Video Tools / Audio Tools › Export Captions ▾.
pub fn export_captions_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some((slide, obj)) = one(editor) else {
        return;
    };
    let (slide_id, obj_id) = (slide.id.clone(), obj.id.clone());
    if ui.button(crate::tl!("Export as WebVTT (.vtt)")).clicked() {
        crate::captions_editor::export_captions(editor, &slide_id, &obj_id, false);
        ui.close();
    }
    if ui.button(crate::tl!("Export as SRT (.srt)")).clicked() {
        crate::captions_editor::export_captions(editor, &slide_id, &obj_id, true);
        ui.close();
    }
}

/// Cell Margins ▾: one preset on every side.
pub fn margins_menu(editor: &mut Editor, ui: &mut Ui) {
    let current = table(editor).and_then(|t| t.uniform_margin);
    for (label, m) in MARGIN_PRESETS {
        let text = crate::i18n::translate_with(
            "{label}  ({px} px)",
            &[("label", crate::tl!(label)), ("px", &m.to_string())],
        );
        let is_current = current.is_some_and(|cur| (cur - m).abs() < 0.01);
        if ui.add(egui::Button::selectable(is_current, text)).clicked() {
            format_cells(
                editor,
                json!({ "margins": { "left": m, "top": m, "right": m, "bottom": m } }),
            );
            ui.close();
        }
    }
}

/// Largest row height or column width the fields offer, in slide pixels.
const MAX_CELL_SPAN: f32 = 10_000.0;

/// Cell Size › Height or Width: the selected cell's row or column in slide
/// pixels. A change keeps the table's frame and shares the rest among the
/// other rows or columns, as they were.
pub fn table_size_field(
    editor: &mut Editor,
    ui: &mut Ui,
    item: &'static Item,
    op: ContextOp,
    width: f32,
    enabled: bool,
) -> Response {
    let t = table(editor);
    let rows_axis = op == ContextOp::TableRowHeight;
    let current = t.as_ref().map_or(0.0, |t| {
        let (fracs, at, total) = if rows_axis {
            (&t.heights, t.row.min(t.rows.saturating_sub(1)), t.frame.h)
        } else {
            (
                &t.widths,
                t.column.min(t.columns.saturating_sub(1)),
                t.frame.w,
            )
        };
        fracs.get(at).copied().unwrap_or(0.0) * total
    });
    let inner = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let p = coursecraft_render::palette(ui.ctx());
        let color = if enabled { p.text } else { p.text_disabled };
        ui.label(
            egui::RichText::new(crate::tl!(item.label))
                .size(11.0)
                .color(color),
        );
        ui.add_enabled_ui(enabled, |ui| {
            ui.set_width(width);
            let id = egui::Id::unique(("ribbon_table_size", item.id));
            if let Some(t) = t.as_ref() {
                let (fracs, at, total, count) = if rows_axis {
                    (t.heights.clone(), t.row, t.frame.h, t.rows)
                } else {
                    (t.widths.clone(), t.column, t.frame.w, t.columns)
                };
                let idx = at.min(count.saturating_sub(1));
                let can_resize =
                    fracs.len() >= 2 && total.is_finite() && total > 0.0 && idx < fracs.len();
                if can_resize {
                    let key = if rows_axis { "rows" } else { "columns" };
                    crate::drag_preview::live_committed_value(
                        ui,
                        id,
                        current,
                        1.0..=MAX_CELL_SPAN,
                        &t.slide,
                        |value| {
                            let next =
                                resized(&fracs, idx, value, total).unwrap_or_else(|| fracs.clone());
                            (
                                "table.resize",
                                json!({ "slide": t.slide, "object": t.object, key: next }),
                            )
                        },
                    )
                } else {
                    let _ =
                        crate::grid_panel::committed_value(ui, id, current, 1.0..=MAX_CELL_SPAN);
                    None
                }
            } else {
                let _ = crate::grid_panel::committed_value(ui, id, current, 1.0..=MAX_CELL_SPAN);
                None
            }
        })
        .inner
    });
    if let Some((cmd, params)) = inner.inner {
        editor.run(cmd, params);
    }
    inner.response
}

/// `fracs` with entry `at` set to `value / total`, the others scaled to fill
/// the rest. `None` when there is nothing to share it with or the size is bad.
pub(crate) fn resized(fracs: &[f32], at: usize, value: f32, total: f32) -> Option<Vec<f32>> {
    if fracs.len() < 2 || !value.is_finite() || !total.is_finite() || total <= 0.0 {
        return None;
    }
    let target = (value / total).clamp(0.01, 0.95);
    let old = *fracs.get(at)?;
    let rest = (1.0 - old).max(f32::EPSILON);
    let scale = (1.0 - target) / rest;
    Some(
        fracs
            .iter()
            .enumerate()
            .map(|(i, f)| {
                if i == at {
                    target
                } else {
                    (f * scale).max(0.001)
                }
            })
            .collect(),
    )
}
