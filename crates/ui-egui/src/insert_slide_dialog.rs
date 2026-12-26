//! Unified Insert Slide / Insert Question dialog.
//!
//! Replaces separate menus with one searchable, filterable, sortable gallery
//! covering layouts, masters, graded/survey/custom questions, results &
//! certificate slides, templates, and interactions, with a live preview pane
//! and multi-select batch insertion (one undo step).

use std::collections::BTreeSet;

use coursecraft_course::{Course, ObjectKind, QuestionKind};
use coursecraft_render::{Highlight, Icon, Palette, RADIUS_MD, SlideTransform, paint, palette};
use egui::{
    Align2, CornerRadius, FontId, Id, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind,
    TextEdit, Ui, pos2, vec2,
};

use crate::dialog::{Action, Actions, Category, Dialog};
use crate::interaction_gallery::{
    CARDS as INTERACTION_CARDS, Preview as InteractionPreview,
    draw_preview as draw_interaction_preview,
};
use crate::{Editor, EditorRequest};

/// Narrowest tile. The tiles of a row grow to fill it.
const TILE_W: f32 = 150.0;
const TILE_H: f32 = 128.0;
const TILE_GAP: f32 = 10.0;
const PREVIEW_PANE_W: f32 = 248.0;

/// Category filter tabs for the Insert Slide dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InsertSlideFilter {
    #[default]
    All,
    Layouts,
    Designs,
    Graded,
    Survey,
    Custom,
    Templates,
    Interactions,
}

impl InsertSlideFilter {
    pub const ALL: &'static [Self] = &[
        Self::All,
        Self::Layouts,
        Self::Designs,
        Self::Graded,
        Self::Survey,
        Self::Custom,
        Self::Templates,
        Self::Interactions,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Layouts => "Layouts",
            Self::Designs => "Designs",
            Self::Graded => "Graded",
            Self::Survey => "Survey",
            Self::Custom => "Custom",
            Self::Templates => "Templates",
            Self::Interactions => "Interactions",
        }
    }

    const fn icon(self) -> Icon {
        match self {
            Self::All => Icon::SquaresFour,
            Self::Layouts => Icon::Layout,
            Self::Designs => Icon::Palette,
            Self::Graded => Icon::CheckCircle,
            Self::Survey => Icon::ListChecks,
            Self::Custom => Icon::CursorClick,
            Self::Templates => Icon::Cards,
            Self::Interactions => Icon::HandPointing,
        }
    }
}

/// Sort order for tiles in the Insert Slide dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InsertSlideSort {
    #[default]
    Default,
    NameAsc,
    MostUsed,
}

impl InsertSlideSort {
    pub const ALL: &'static [Self] = &[Self::Default, Self::NameAsc, Self::MostUsed];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::NameAsc => "Name (A–Z)",
            Self::MostUsed => "Most used",
        }
    }
}

/// Persistent per-course UI state for the unified Insert Slide / Question dialog.
#[derive(Debug, Clone, Default)]
pub struct InsertSlideDialogState {
    pub open: bool,
    pub filter: InsertSlideFilter,
    pub in_use_only: bool,
    pub search: String,
    pub sort: InsertSlideSort,
    pub selected: Vec<String>,
    pub anchor: Option<String>,
    pub last_clicked: Option<String>,
}

/// Open the unified Insert Slide / Insert Question dialog focused on `initial_filter`.
pub fn open(editor: &mut Editor, initial_filter: InsertSlideFilter) {
    let state = &mut editor.ui.insert_slide_dialog;
    state.open = true;
    state.filter = initial_filter;
    state.in_use_only = false;
    state.search.clear();
    state.sort = InsertSlideSort::Default;
    state.selected.clear();
    state.anchor = None;
    state.last_clicked = None;
}

#[derive(Debug, Clone)]
pub(crate) enum TileAction {
    BuiltinLayout(&'static str),
    MasterLayout(String),
    /// `builtin:<key>`.
    Design(String),
    Question(QuestionKind),
    ResultsSlide,
    CertificateSlide,
    CourseTemplate(String),
    LibraryTemplate(String),
    Interaction(&'static str),
}

#[derive(Debug, Clone)]
pub(crate) enum TilePreview {
    BuiltinLayout(&'static str),
    Design(String),
    CourseSlide { slide_id: String, is_template: bool },
    Question(QuestionKind),
    ResultsSlide,
    CertificateSlide,
    LibraryTemplate,
    Interaction(InteractionPreview),
}

#[derive(Debug, Clone)]
pub(crate) struct Tile {
    pub id: String,
    pub title: String,
    pub category: InsertSlideFilter,
    pub category_tag: String,
    pub description: String,
    pub use_count: usize,
    pub disabled_reason: Option<&'static str>,
    pub action: TileAction,
    pub preview: TilePreview,
}

pub(crate) fn course_has_question(course: &Course) -> bool {
    course.has_graded_questions()
        || course.slides().any(|slide| {
            slide.question.is_some()
                || slide.draw.as_ref().is_some_and(|draw| {
                    draw.count > 0
                        && course
                            .bank(&draw.bank)
                            .is_some_and(|bank| bank.slides.iter().any(|bs| bs.question.is_some()))
                })
        })
}

fn question_use_count(course: &Course, kind: QuestionKind) -> usize {
    course
        .slides()
        .filter(|s| s.question.as_ref().is_some_and(|q| q.kind == kind))
        .count()
}

fn question_description(kind: QuestionKind) -> &'static str {
    match kind {
        QuestionKind::MultipleChoice => "Single-answer choice question with automatic grading.",
        QuestionKind::MultipleResponse => "Select all correct answers from a list of choices.",
        QuestionKind::TrueFalse => "Two-option statement evaluated as true or false.",
        QuestionKind::FillIn => "Learner types a short text response checked against answers.",
        QuestionKind::Numeric => "Learner enters a number matched by exact value or range.",
        QuestionKind::WordBank => "Complete a sentence by filling blanks from a word bank.",
        QuestionKind::Sequence => "Arrange items into the correct order.",
        QuestionKind::Matching => "Pair prompts on the left with matching items on the right.",
        QuestionKind::Hotspot => "Click one or more target regions on an image or slide.",
        QuestionKind::DragDrop => "Drag items onto matching drop targets.",
        QuestionKind::Likert => "Ungraded survey scale across multiple statements.",
        QuestionKind::ShortAnswer => "Ungraded single-line text survey response.",
        QuestionKind::Essay => "Ungraded multi-line written survey response.",
        QuestionKind::Freeform => "Custom interactive question graded by slide triggers.",
    }
}

pub(crate) const GRADED_KINDS: [QuestionKind; 10] = [
    QuestionKind::MultipleChoice,
    QuestionKind::MultipleResponse,
    QuestionKind::TrueFalse,
    QuestionKind::FillIn,
    QuestionKind::Numeric,
    QuestionKind::WordBank,
    QuestionKind::Sequence,
    QuestionKind::Matching,
    QuestionKind::Hotspot,
    QuestionKind::DragDrop,
];

pub(crate) const SURVEY_KINDS: [QuestionKind; 3] = [
    QuestionKind::Likert,
    QuestionKind::ShortAnswer,
    QuestionKind::Essay,
];

pub(crate) const BUILTIN_LAYOUTS: [(&str, &str, &str); 6] = [
    ("blank", "Blank", "An empty slide with no placeholders."),
    ("title", "Title", "Title and subtitle centred on the slide."),
    (
        "title_content",
        "Title and content",
        "A title bar above a single content area.",
    ),
    (
        "two_columns",
        "Two columns",
        "A title bar above two side-by-side content areas.",
    ),
    (
        "picture_text",
        "Picture and text",
        "A picture area paired with a text column.",
    ),
    (
        "question",
        "Question",
        "A pre-styled multiple-choice question slide.",
    ),
];

/// Build the full catalog of insertable tiles from the live course and editor state.
pub(crate) fn build_catalog(editor: &Editor) -> Vec<Tile> {
    let course = &editor.session.course;
    let mut tiles = Vec::new();

    for (slug, label, desc) in BUILTIN_LAYOUTS {
        tiles.push(Tile {
            id: format!("layout:{slug}"),
            title: tl!(label).to_owned(),
            category: InsertSlideFilter::Layouts,
            category_tag: tl!("Layout").to_owned(),
            description: tl!(desc).to_owned(),
            use_count: 0,
            disabled_reason: None,
            action: TileAction::BuiltinLayout(slug),
            preview: TilePreview::BuiltinLayout(slug),
        });
    }

    // The layout a design tile below already stands for is not listed twice.
    let family = course
        .play_slide(&editor.selection.slide)
        .and_then(|s| s.master.as_deref())
        .and_then(|id| course.master(id))
        .map(|m| {
            course
                .layout_parent(m)
                .map_or(m.id.clone(), |p| p.id.clone())
        })
        .or_else(|| {
            course
                .masters
                .iter()
                .find(|m| m.master.is_none())
                .map(|m| m.id.clone())
        });
    for group in crate::slides::layout_groups(course) {
        let (master_id, master_title) = group.master;
        let master_uses = course
            .slides()
            .filter(|s| s.master.as_deref() == Some(master_id.as_str()))
            .count();
        tiles.push(Tile {
            id: format!("master:{master_id}"),
            title: master_title.clone(),
            category: InsertSlideFilter::Layouts,
            category_tag: tl!("Master").to_owned(),
            description: tl!("Slide master from this course.").to_owned(),
            use_count: master_uses,
            disabled_reason: None,
            action: TileAction::MasterLayout(master_id.clone()),
            preview: TilePreview::CourseSlide {
                slide_id: master_id.clone(),
                is_template: false,
            },
        });
        let mut listed = BTreeSet::new();
        for (layout_id, layout_title) in group.layouts {
            if family.as_deref() == Some(master_id.as_str())
                && coursecraft_course::builtin_design_key(&layout_id)
                    .is_some_and(|key| listed.insert(key))
            {
                continue;
            }
            let layout_uses = course
                .slides()
                .filter(|s| s.master.as_deref() == Some(layout_id.as_str()))
                .count();
            tiles.push(Tile {
                id: format!("master:{layout_id}"),
                title: format!("{master_title} — {layout_title}"),
                category: InsertSlideFilter::Layouts,
                category_tag: tl!("Master layout").to_owned(),
                description: craft_i18n::fmt(
                    tl!("Layout from {master}."),
                    &[("master", &master_title)],
                ),
                use_count: layout_uses,
                disabled_reason: None,
                action: TileAction::MasterLayout(layout_id.clone()),
                preview: TilePreview::CourseSlide {
                    slide_id: layout_id,
                    is_template: false,
                },
            });
        }
    }

    for design in coursecraft_engine::builtin_design_list() {
        let id = format!("{}{}", crate::design_gallery::BUILTIN, design.key);
        let group = tl!(design.group);
        tiles.push(Tile {
            id: format!("design:{}", design.key),
            title: tl!(design.title).to_owned(),
            category: InsertSlideFilter::Designs,
            category_tag: group.to_owned(),
            description: craft_i18n::fmt(tl!("Slide design: {group}."), &[("group", group)]),
            use_count: crate::design_gallery::uses(course, design.key),
            disabled_reason: None,
            action: TileAction::Design(id.clone()),
            preview: TilePreview::Design(id),
        });
    }

    for kind in GRADED_KINDS {
        tiles.push(Tile {
            id: format!("question:{kind:?}"),
            title: tl!(crate::question::question_kind_name(kind)).to_owned(),
            category: InsertSlideFilter::Graded,
            category_tag: tl!("Graded").to_owned(),
            description: tl!(question_description(kind)).to_owned(),
            use_count: question_use_count(course, kind),
            disabled_reason: None,
            action: TileAction::Question(kind),
            preview: TilePreview::Question(kind),
        });
    }

    for kind in SURVEY_KINDS {
        tiles.push(Tile {
            id: format!("question:{kind:?}"),
            title: tl!(crate::question::question_kind_name(kind)).to_owned(),
            category: InsertSlideFilter::Survey,
            category_tag: tl!("Survey").to_owned(),
            description: tl!(question_description(kind)).to_owned(),
            use_count: question_use_count(course, kind),
            disabled_reason: None,
            action: TileAction::Question(kind),
            preview: TilePreview::Question(kind),
        });
    }

    // Custom category: Freeform question, Results slide, Certificate slide.
    tiles.push(Tile {
        id: "question:Freeform".to_owned(),
        title: tl!(crate::question::question_kind_name(QuestionKind::Freeform)).to_owned(),
        category: InsertSlideFilter::Custom,
        category_tag: tl!("Custom").to_owned(),
        description: tl!(question_description(QuestionKind::Freeform)).to_owned(),
        use_count: question_use_count(course, QuestionKind::Freeform),
        disabled_reason: None,
        action: TileAction::Question(QuestionKind::Freeform),
        preview: TilePreview::Question(QuestionKind::Freeform),
    });

    let results_disabled = if course_has_question(course) {
        None
    } else {
        Some("Add at least one question to the course before inserting a Results slide.")
    };
    let results_uses = course.results_slides().count();
    tiles.push(Tile {
        id: "special:results".to_owned(),
        title: tl!("Results slide").to_owned(),
        category: InsertSlideFilter::Custom,
        category_tag: tl!("Results").to_owned(),
        description: tl!("Displays quiz score, pass/fail status, and review controls.").to_owned(),
        use_count: results_uses,
        disabled_reason: results_disabled,
        action: TileAction::ResultsSlide,
        preview: TilePreview::ResultsSlide,
    });

    let cert_uses = course
        .slides()
        .filter(|s| {
            s.triggers
                .iter()
                .any(|t| !t.disabled && matches!(t.action, coursecraft_course::Action::PrintSlide))
        })
        .count();
    tiles.push(Tile {
        id: "special:certificate".to_owned(),
        title: tl!("Certificate slide").to_owned(),
        category: InsertSlideFilter::Custom,
        category_tag: tl!("Certificate").to_owned(),
        description: tl!("Awards a printable completion certificate.").to_owned(),
        use_count: cert_uses,
        disabled_reason: None,
        action: TileAction::CertificateSlide,
        preview: TilePreview::CertificateSlide,
    });

    for tpl in &course.templates {
        tiles.push(Tile {
            id: format!("template:{}", tpl.id),
            title: tpl.title.clone(),
            category: InsertSlideFilter::Templates,
            category_tag: tl!("Template").to_owned(),
            description: tl!("Saved slide template in this course.").to_owned(),
            use_count: 0,
            disabled_reason: None,
            action: TileAction::CourseTemplate(tpl.id.clone()),
            preview: TilePreview::CourseSlide {
                slide_id: tpl.id.clone(),
                is_template: true,
            },
        });
    }

    let library_available = !cfg!(target_arch = "wasm32")
        && editor.file_ops_available
        && editor.library_templates_available;
    if library_available {
        for tpl in &editor.library_templates {
            tiles.push(Tile {
                id: format!("library:{}", tpl.id),
                title: tpl.title.clone(),
                category: InsertSlideFilter::Templates,
                category_tag: tl!("My library").to_owned(),
                description: tl!("Saved template from your shared library.").to_owned(),
                use_count: 0,
                disabled_reason: None,
                action: TileAction::LibraryTemplate(tpl.id.clone()),
                preview: TilePreview::LibraryTemplate,
            });
        }
    }

    for card in INTERACTION_CARDS {
        tiles.push(Tile {
            id: format!("interaction:{}", card.id),
            title: tl!(card.name).to_owned(),
            category: InsertSlideFilter::Interactions,
            category_tag: tl!("Interaction").to_owned(),
            description: tl!(card.description).to_owned(),
            use_count: 0,
            disabled_reason: None,
            action: TileAction::Interaction(card.id),
            preview: TilePreview::Interaction(card.preview),
        });
    }

    tiles
}

/// Filter and sort catalog tiles according to the dialog state.
pub(crate) fn visible_tiles(catalog: &[Tile], state: &InsertSlideDialogState) -> Vec<Tile> {
    let query = state.search.trim().to_lowercase();
    let mut indexed: Vec<(usize, &Tile)> = catalog
        .iter()
        .enumerate()
        .filter(|(_, tile)| {
            if state.filter != InsertSlideFilter::All && tile.category != state.filter {
                return false;
            }
            if state.in_use_only && tile.use_count == 0 {
                return false;
            }
            if !query.is_empty() {
                let hay_title = tile.title.to_lowercase();
                let hay_desc = tile.description.to_lowercase();
                let hay_tag = tile.category_tag.to_lowercase();
                if !hay_title.contains(&query)
                    && !hay_desc.contains(&query)
                    && !hay_tag.contains(&query)
                {
                    return false;
                }
            }
            true
        })
        .collect();

    match state.sort {
        InsertSlideSort::Default => {}
        InsertSlideSort::NameAsc => {
            indexed.sort_by(|(idx_a, a), (idx_b, b)| {
                a.title
                    .to_lowercase()
                    .cmp(&b.title.to_lowercase())
                    .then_with(|| idx_a.cmp(idx_b))
            });
        }
        InsertSlideSort::MostUsed => {
            indexed.sort_by(|(idx_a, a), (idx_b, b)| {
                b.use_count
                    .cmp(&a.use_count)
                    .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
                    .then_with(|| idx_a.cmp(idx_b))
            });
        }
    }

    indexed.into_iter().map(|(_, t)| t.clone()).collect()
}

/// Update multi-selection state on tile click (plain, Ctrl/Cmd, or Shift-range).
pub(crate) fn handle_tile_click(
    state: &mut InsertSlideDialogState,
    id: &str,
    visible_ids: &[String],
    ctrl: bool,
    shift: bool,
) {
    if shift
        && let Some(anchor) = state.anchor.as_deref()
        && let Some(a_pos) = visible_ids.iter().position(|v| v == anchor)
        && let Some(b_pos) = visible_ids.iter().position(|v| v == id)
    {
        let (lo, hi) = if a_pos <= b_pos {
            (a_pos, b_pos)
        } else {
            (b_pos, a_pos)
        };
        state.selected = visible_ids
            .get(lo..=hi)
            .map(<[String]>::to_vec)
            .unwrap_or_default();
        state.last_clicked = Some(id.to_owned());
        return;
    }

    if ctrl {
        if let Some(pos) = state.selected.iter().position(|s| s == id) {
            state.selected.remove(pos);
        } else {
            state.selected.push(id.to_owned());
        }
        state.anchor = Some(id.to_owned());
        state.last_clicked = Some(id.to_owned());
        return;
    }

    state.selected = vec![id.to_owned()];
    state.anchor = Some(id.to_owned());
    state.last_clicked = Some(id.to_owned());
}

fn first_free_slide_id(taken: &mut BTreeSet<String>, prefix: &str) -> String {
    let id = (1u64..)
        .map(|n| format!("{prefix}{n}"))
        .find(|candidate| !taken.contains(candidate.as_str()))
        .unwrap_or_else(|| prefix.to_owned());
    taken.insert(id.clone());
    id
}

fn centred_frame(course: &Course, width: f32, height: f32) -> coursecraft_course::Rect {
    let size = course.slide_size;
    let max_w = (size.w as f32).max(1.0);
    let max_h = (size.h as f32).max(1.0);
    let width = coursecraft_course::safe_clamp(width, 20.0_f32.min(max_w), max_w);
    let height = coursecraft_course::safe_clamp(height, 20.0_f32.min(max_h), max_h);
    coursecraft_course::Rect {
        x: ((size.w as f32 - width) * 0.5).max(0.0),
        y: ((size.h as f32 - height) * 0.5).max(0.0),
        w: width,
        h: height,
    }
}

fn append_interaction_steps(
    editor: &Editor,
    slide_id: &str,
    interaction_id: &str,
    steps: &mut Vec<(String, serde_json::Value)>,
) {
    let course = &editor.session.course;
    match interaction_id {
        "marker" => {
            if let Ok(kind_json) = serde_json::to_value(ObjectKind::Marker {
                title: "Marker".to_owned(),
                body: String::new(),
                runs: Vec::new(),
                paragraphs: Vec::new(),
                icon: coursecraft_course::MarkerIcon::Info,
                color: None,
                label_width: None,
                label_side: None,
            }) {
                steps.push((
                    "object.add".to_owned(),
                    serde_json::json!({
                        "slide": slide_id,
                        "kind": kind_json,
                        "frame": centred_frame(course, 36.0, 36.0),
                        "name": "Marker",
                    }),
                ));
            }
        }
        "scroll_panel" => {
            let frame = centred_frame(course, 480.0, 300.0);
            if let Ok(kind_json) = serde_json::to_value(ObjectKind::ScrollPanel {
                content_height: frame.h,
                bar: coursecraft_course::ScrollBar::Visible,
            }) {
                steps.push((
                    "object.add".to_owned(),
                    serde_json::json!({
                        "slide": slide_id,
                        "kind": kind_json,
                        "frame": frame,
                        "name": "Scrolling panel",
                    }),
                ));
            }
        }
        "timer" => {
            if let Ok(kind_json) = serde_json::to_value(ObjectKind::Timer {
                duration_ms: coursecraft_course::DEFAULT_TIMER_DURATION_MS,
                format: coursecraft_course::TimerFormat::MmSs,
                autostart: true,
                style: coursecraft_course::TextStyle::default(),
            }) {
                steps.push((
                    "object.add".to_owned(),
                    serde_json::json!({
                        "slide": slide_id,
                        "kind": kind_json,
                        "frame": centred_frame(course, 200.0, 64.0),
                        "name": "Timer",
                    }),
                ));
            }
        }
        "progress" => {
            let base = "progress";
            let variable = if course.variable(base).is_none() {
                base.to_owned()
            } else {
                (2u64..)
                    .map(|n| format!("{base}{n}"))
                    .find(|name| course.variable(name).is_none())
                    .unwrap_or_else(|| format!("{base}2"))
            };
            if let Ok(kind_json) = serde_json::to_value(ObjectKind::ProgressMeter {
                variable: variable.clone(),
                min: 0.0,
                max: 100.0,
                style: coursecraft_course::MeterStyle::Bar,
                show_value: false,
            }) {
                steps.push((
                    "variable.add".to_owned(),
                    serde_json::json!({ "name": variable, "value": 0.0 }),
                ));
                steps.push((
                    "object.add".to_owned(),
                    serde_json::json!({
                        "slide": slide_id,
                        "kind": kind_json,
                        "frame": centred_frame(course, 360.0, 48.0),
                        "name": "Progress meter",
                    }),
                ));
            }
        }
        kind => {
            steps.push((
                "interaction.insert".to_owned(),
                serde_json::json!({
                    "slide": slide_id,
                    "kind": kind,
                }),
            ));
        }
    }
}

fn interaction_english_name(interaction_id: &str) -> &str {
    INTERACTION_CARDS
        .iter()
        .find(|card| card.id == interaction_id)
        .map_or(interaction_id, |card| card.name)
}

fn add_placement(params: &mut serde_json::Value, after: Option<&str>, scene: Option<&str>) {
    if let Some(a) = after {
        params["after"] = serde_json::json!(a);
    }
    if let Some(sc) = scene {
        params["scene"] = serde_json::json!(sc);
    }
}

/// Insert all selected tiles in order as a single undo step (plus any desktop library requests).
pub(crate) fn insert_selected(editor: &mut Editor, tiles: &[Tile]) {
    if tiles.is_empty() {
        return;
    }
    if editor.ui.master_view {
        editor.set_status(tl!("Not available in slide masters"));
        return;
    }

    let mut ordered_tiles: Vec<&Tile> = tiles
        .iter()
        .filter(|tile| tile.disabled_reason.is_none())
        .collect();
    if ordered_tiles.is_empty() {
        return;
    }

    let after = if editor
        .session
        .course
        .slides()
        .any(|s| s.id == editor.selection.slide)
    {
        Some(editor.selection.slide.clone())
    } else {
        None
    };
    let scene = editor
        .session
        .course
        .scenes
        .iter()
        .find(|sc| sc.slides.iter().any(|s| s.id == editor.selection.slide))
        .map(|sc| sc.id.clone())
        .or_else(|| editor.session.course.scenes.first().map(|s| s.id.clone()));

    let mut taken: BTreeSet<String> = editor
        .session
        .course
        .taken_slide_ids()
        .map(str::to_owned)
        .collect();

    // When inserting immediately after an anchor slide, run the tiles in reverse
    // order so each step lands at `anchor + 1` and the final scene order matches
    // the author's selection order (`[anchor, tile_0, tile_1, ...]`).
    if after.is_some() {
        ordered_tiles.reverse();
    }

    let mut steps: Vec<(String, serde_json::Value)> = Vec::new();
    let mut library_requests: Vec<EditorRequest> = Vec::new();
    let mut saw_question = false;
    let mut slide_producing_step_indices: Vec<usize> = Vec::new();

    for tile in &ordered_tiles {
        match &tile.action {
            TileAction::BuiltinLayout(layout) => {
                let mut params = serde_json::json!({ "layout": layout });
                add_placement(&mut params, after.as_deref(), scene.as_deref());
                slide_producing_step_indices.push(steps.len());
                steps.push(("slide.add_from_layout".to_owned(), params));
                if *layout == "question" {
                    saw_question = true;
                }
            }
            TileAction::MasterLayout(layout_id) => {
                let mut params = serde_json::json!({ "layout": layout_id });
                add_placement(&mut params, after.as_deref(), scene.as_deref());
                slide_producing_step_indices.push(steps.len());
                steps.push(("slide.add_with_layout".to_owned(), params));
            }
            TileAction::Design(design) => {
                let mut params = serde_json::json!({ "layout": design });
                add_placement(&mut params, after.as_deref(), scene.as_deref());
                slide_producing_step_indices.push(steps.len());
                steps.push(("slide.add_with_layout".to_owned(), params));
            }
            TileAction::CourseTemplate(template_id) => {
                let mut params = serde_json::json!({ "template": template_id });
                add_placement(&mut params, after.as_deref(), scene.as_deref());
                slide_producing_step_indices.push(steps.len());
                steps.push(("template.add_slide".to_owned(), params));
            }
            TileAction::Question(kind) => {
                let new_id = first_free_slide_id(&mut taken, "slide_item");
                slide_producing_step_indices.push(steps.len());
                steps.extend(crate::toolbar::question_slide_steps(
                    &new_id,
                    *kind,
                    after.as_deref(),
                    scene.as_deref(),
                ));
                saw_question = true;
            }
            TileAction::Interaction(interaction_id) => {
                let new_id = first_free_slide_id(&mut taken, "slide_item");
                let mut slide_params = serde_json::json!({
                    "id": new_id,
                    "title": interaction_english_name(interaction_id),
                });
                add_placement(&mut slide_params, after.as_deref(), scene.as_deref());
                slide_producing_step_indices.push(steps.len());
                steps.push(("slide.add".to_owned(), slide_params));
                append_interaction_steps(editor, &new_id, interaction_id, &mut steps);
            }
            TileAction::ResultsSlide => {
                let mut params = serde_json::json!({});
                add_placement(&mut params, after.as_deref(), None);
                slide_producing_step_indices.push(steps.len());
                steps.push(("results.insert".to_owned(), params));
            }
            TileAction::CertificateSlide => {
                let mut params = serde_json::json!({});
                add_placement(&mut params, after.as_deref(), None);
                slide_producing_step_indices.push(steps.len());
                steps.push(("certificate.insert".to_owned(), params));
            }
            TileAction::LibraryTemplate(lib_id) => {
                library_requests.push(EditorRequest::InsertLibraryTemplate {
                    id: lib_id.clone(),
                    scene: scene.clone(),
                    after: after.clone(),
                });
            }
        }
    }

    let first_created_id = if steps.is_empty() {
        None
    } else if steps.len() == 1 {
        let (cmd, params) = &steps[0];
        editor.run(cmd, params.clone()).and_then(extract_slide_id)
    } else {
        let first_visual_step = if after.is_some() {
            slide_producing_step_indices.last().copied()
        } else {
            slide_producing_step_indices.first().copied()
        };
        editor.run_batch(&steps).and_then(|results| {
            first_visual_step
                .and_then(|idx| results.get(idx))
                .cloned()
                .and_then(extract_slide_id)
        })
    };

    for req in library_requests {
        editor.pending_requests.push(req);
    }

    if let Some(slide_id) = first_created_id {
        editor.selection.slide = slide_id;
        editor.selection.also_slides.clear();
        editor.selection.layer = None;
        editor.selection.clear_objects();
        if saw_question && ordered_tiles.len() == 1 {
            editor.ui.bottom_tab = crate::BottomTab::Question;
        }
    }
    editor.ui.insert_slide_dialog.open = false;
}

fn extract_slide_id(value: serde_json::Value) -> Option<String> {
    value
        .get("id")
        .or_else(|| value.get("slide"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

pub(crate) fn draw_builtin_layout_preview(
    painter: &egui::Painter,
    area: Rect,
    slug: &str,
    p: &Palette,
) {
    let r = area.shrink(4.0);
    painter.rect_filled(r, CornerRadius::same(3), p.canvas);
    painter.rect_stroke(
        r,
        CornerRadius::same(3),
        Stroke::new(1.0, p.border),
        StrokeKind::Outside,
    );
    let inner = r.shrink(6.0);
    let title_h = (inner.height() * 0.2).max(6.0);
    let title_rect = Rect::from_min_max(inner.min, pos2(inner.max.x, inner.min.y + title_h));
    let body_top = title_rect.max.y + 4.0;
    let fill = p.hover;
    let stroke = Stroke::new(1.0, p.border);
    match slug {
        "blank" => {}
        "title" => {
            let cy = inner.center().y;
            let r1 = Rect::from_center_size(
                pos2(inner.center().x, cy - 6.0),
                vec2(inner.width() * 0.72, 9.0),
            );
            let r2 = Rect::from_center_size(
                pos2(inner.center().x, cy + 7.0),
                vec2(inner.width() * 0.5, 6.0),
            );
            painter.rect_filled(r1, CornerRadius::same(2), p.accent.gamma_multiply(0.35));
            painter.rect_filled(r2, CornerRadius::same(2), fill);
        }
        "title_content" => {
            painter.rect_filled(
                title_rect,
                CornerRadius::same(2),
                p.accent.gamma_multiply(0.3),
            );
            let body = Rect::from_min_max(pos2(inner.min.x, body_top), inner.max);
            painter.rect_filled(body, CornerRadius::same(2), fill);
            painter.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Outside);
        }
        "two_columns" => {
            painter.rect_filled(
                title_rect,
                CornerRadius::same(2),
                p.accent.gamma_multiply(0.3),
            );
            let mid = inner.center().x;
            let left =
                Rect::from_min_max(pos2(inner.min.x, body_top), pos2(mid - 2.0, inner.max.y));
            let right = Rect::from_min_max(pos2(mid + 2.0, body_top), inner.max);
            for col in [left, right] {
                painter.rect_filled(col, CornerRadius::same(2), fill);
                painter.rect_stroke(col, CornerRadius::same(2), stroke, StrokeKind::Outside);
            }
        }
        "picture_text" => {
            painter.rect_filled(
                title_rect,
                CornerRadius::same(2),
                p.accent.gamma_multiply(0.3),
            );
            let mid = inner.center().x;
            let pic = Rect::from_min_max(pos2(inner.min.x, body_top), pos2(mid - 2.0, inner.max.y));
            painter.rect_filled(pic, CornerRadius::same(2), p.accent.gamma_multiply(0.2));
            painter.rect_stroke(pic, CornerRadius::same(2), stroke, StrokeKind::Outside);
            let txt = Rect::from_min_max(pos2(mid + 2.0, body_top), inner.max);
            painter.rect_filled(txt, CornerRadius::same(2), fill);
        }
        "question" => {
            painter.rect_filled(
                title_rect,
                CornerRadius::same(2),
                p.accent.gamma_multiply(0.35),
            );
            for i in 0..3 {
                let y = body_top + i as f32 * 9.0;
                if y + 6.0 > inner.max.y {
                    break;
                }
                painter.circle_stroke(
                    pos2(inner.min.x + 5.0, y + 3.0),
                    3.0,
                    Stroke::new(1.0, p.accent),
                );
                let row = Rect::from_min_max(
                    pos2(inner.min.x + 12.0, y),
                    pos2(inner.max.x - 8.0, y + 6.0),
                );
                painter.rect_filled(row, CornerRadius::same(2), fill);
            }
        }
        _ => {}
    }
}

fn draw_question_preview(painter: &egui::Painter, area: Rect, kind: QuestionKind, p: &Palette) {
    let r = area.shrink(4.0);
    painter.rect_filled(r, CornerRadius::same(3), p.canvas);
    painter.rect_stroke(
        r,
        CornerRadius::same(3),
        Stroke::new(1.0, p.border),
        StrokeKind::Outside,
    );
    let inner = r.shrink(6.0);
    let header = Rect::from_min_max(
        inner.min,
        pos2(inner.max.x * 0.8 + inner.min.x * 0.2, inner.min.y + 7.0),
    );
    painter.rect_filled(header, CornerRadius::same(2), p.accent.gamma_multiply(0.4));
    let top = header.max.y + 5.0;
    let stroke = Stroke::new(1.1, p.accent);
    let bar = p.hover;

    match kind {
        QuestionKind::MultipleChoice | QuestionKind::TrueFalse => {
            let count = if kind == QuestionKind::TrueFalse {
                2
            } else {
                3
            };
            for i in 0..count {
                let y = top + i as f32 * 9.0;
                if y + 6.0 > inner.max.y {
                    break;
                }
                let c = pos2(inner.min.x + 4.0, y + 3.0);
                painter.circle_stroke(c, 3.0, stroke);
                if i == 0 {
                    painter.circle_filled(c, 1.5, p.accent);
                }
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(inner.min.x + 11.0, y),
                        pos2(inner.max.x - 10.0, y + 5.0),
                    ),
                    CornerRadius::same(2),
                    bar,
                );
            }
        }
        QuestionKind::MultipleResponse => {
            for i in 0..3 {
                let y = top + i as f32 * 9.0;
                if y + 6.0 > inner.max.y {
                    break;
                }
                let bx = Rect::from_min_size(pos2(inner.min.x + 1.0, y), vec2(6.0, 6.0));
                painter.rect_stroke(bx, CornerRadius::same(1), stroke, StrokeKind::Outside);
                if i < 2 {
                    painter.rect_filled(bx.shrink(1.5), CornerRadius::same(1), p.accent);
                }
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(inner.min.x + 11.0, y),
                        pos2(inner.max.x - 10.0, y + 5.0),
                    ),
                    CornerRadius::same(2),
                    bar,
                );
            }
        }
        QuestionKind::FillIn
        | QuestionKind::Numeric
        | QuestionKind::ShortAnswer
        | QuestionKind::Essay => {
            let h: f32 = if kind == QuestionKind::Essay {
                20.0
            } else {
                10.0
            };
            let box_r = Rect::from_min_size(
                pos2(inner.min.x, top + 2.0),
                vec2(
                    (inner.width() * 0.78).max(20.0),
                    h.min((inner.max.y - top).max(8.0)),
                ),
            );
            painter.rect_filled(box_r, CornerRadius::same(2), p.raised);
            painter.rect_stroke(box_r, CornerRadius::same(2), stroke, StrokeKind::Outside);
        }
        QuestionKind::Matching
        | QuestionKind::Sequence
        | QuestionKind::WordBank
        | QuestionKind::DragDrop => {
            for i in 0..3 {
                let y = top + i as f32 * 9.0;
                if y + 6.0 > inner.max.y {
                    break;
                }
                let mid = inner.center().x;
                painter.rect_filled(
                    Rect::from_min_max(pos2(inner.min.x, y), pos2(mid - 4.0, y + 6.0)),
                    CornerRadius::same(2),
                    bar,
                );
                painter.rect_filled(
                    Rect::from_min_max(pos2(mid + 4.0, y), pos2(inner.max.x, y + 6.0)),
                    CornerRadius::same(2),
                    p.accent.gamma_multiply(0.25),
                );
            }
        }
        QuestionKind::Hotspot | QuestionKind::Freeform => {
            let box_r = Rect::from_min_max(pos2(inner.min.x, top), inner.max);
            painter.rect_filled(box_r, CornerRadius::same(2), bar);
            painter.circle_stroke(box_r.center(), 7.0, stroke);
            painter.circle_filled(box_r.center(), 2.5, p.accent);
        }
        QuestionKind::Likert => {
            for i in 0..4 {
                let x = inner.min.x + 12.0 + i as f32 * 14.0;
                if x + 4.0 > inner.max.x {
                    break;
                }
                painter.circle_stroke(pos2(x, top + 8.0), 3.0, stroke);
            }
        }
    }
}

fn draw_special_preview(painter: &egui::Painter, area: Rect, is_results: bool, p: &Palette) {
    let r = area.shrink(4.0);
    painter.rect_filled(r, CornerRadius::same(3), p.canvas);
    painter.rect_stroke(
        r,
        CornerRadius::same(3),
        Stroke::new(1.0, if is_results { p.accent } else { p.border }),
        StrokeKind::Outside,
    );
    let inner = r.shrink(6.0);
    if is_results {
        let bar = Rect::from_min_max(
            inner.min,
            pos2(inner.max.x * 0.75 + inner.min.x * 0.25, inner.min.y + 6.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), p.accent.gamma_multiply(0.45));
        painter.text(
            pos2(inner.center().x, inner.center().y + 4.0),
            Align2::CENTER_CENTER,
            "80%",
            FontId::proportional(13.0),
            p.accent,
        );
    } else {
        painter.rect_stroke(
            inner.shrink(2.0),
            CornerRadius::same(2),
            Stroke::new(1.2, p.accent),
            StrokeKind::Outside,
        );
        painter.circle_filled(pos2(inner.max.x - 10.0, inner.max.y - 10.0), 5.0, p.accent);
    }
}

fn draw_tile_preview(editor: &mut Editor, ui: &Ui, area: Rect, preview: &TilePreview, p: &Palette) {
    match preview {
        TilePreview::BuiltinLayout(slug) => {
            draw_builtin_layout_preview(ui.painter(), area, slug, p)
        }
        TilePreview::Design(id) => crate::design_gallery::paint_design(editor, ui, area, id),
        TilePreview::Question(kind) => draw_question_preview(ui.painter(), area, *kind, p),
        TilePreview::ResultsSlide => draw_special_preview(ui.painter(), area, true, p),
        TilePreview::CertificateSlide => draw_special_preview(ui.painter(), area, false, p),
        TilePreview::LibraryTemplate => {
            draw_builtin_layout_preview(ui.painter(), area, "title_content", p)
        }
        TilePreview::Interaction(kind) => {
            ui.painter()
                .rect_filled(area.shrink(4.0), CornerRadius::same(3), p.canvas);
            draw_interaction_preview(ui.painter(), area.shrink(6.0), *kind, p);
        }
        TilePreview::CourseSlide {
            slide_id,
            is_template,
        } => {
            let slide_opt = if *is_template {
                editor.session.course.template(slide_id).cloned()
            } else {
                editor.session.course.master(slide_id).cloned()
            };
            if let Some(slide) = slide_opt {
                let revision = editor.session.revision;
                let changed = editor.session.last_changed_slide().map(str::to_owned);
                let (thumb_bg, items) = editor.ui.thumbnail_cache.get_or_compose_ctx(
                    ui.ctx(),
                    revision,
                    changed.as_deref(),
                    &editor.session.course,
                    &slide,
                );
                let painter = ui.painter_at(area);
                painter.rect_filled(area, CornerRadius::same(RADIUS_MD as u8), thumb_bg);
                if let Some(t) = SlideTransform::fit(area, editor.session.course.slide_size) {
                    let source = crate::MemoryMediaSource::from_store(&editor.media);
                    paint(
                        &painter,
                        &t,
                        &items,
                        Highlight::default(),
                        Some((&mut editor.media_cache, &source)),
                        Some(&editor.session.course.theme),
                        Some(editor.session.course.slide_background(&slide)),
                    );
                }
            } else {
                draw_builtin_layout_preview(ui.painter(), area, "blank", p);
            }
        }
    }
}

fn draw_tile_grid(
    editor: &mut Editor,
    ui: &mut Ui,
    visible: &[Tile],
    p: &Palette,
    double_clicked_tile: &mut Option<Tile>,
) {
    let visible_ids: Vec<String> = visible
        .iter()
        .filter(|t| t.disabled_reason.is_none())
        .map(|t| t.id.clone())
        .collect();
    if visible.is_empty() {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(tl!("No matching slides or questions.")).color(p.text_secondary),
            );
        });
        return;
    }

    let avail_w = ui.available_width().max(TILE_W);
    let cols = ((avail_w + TILE_GAP) / (TILE_W + TILE_GAP))
        .floor()
        .max(1.0) as usize;
    let tile_w = ((avail_w + TILE_GAP) / cols as f32 - TILE_GAP).floor();

    for row_tiles in visible.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(TILE_GAP, TILE_GAP);
            for tile in row_tiles {
                let is_selected = editor
                    .ui
                    .insert_slide_dialog
                    .selected
                    .iter()
                    .any(|s| s == &tile.id);
                let is_disabled = tile.disabled_reason.is_some();

                let (rect, response) = ui.allocate_exact_size(vec2(tile_w, TILE_H), Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, !is_disabled, tile.title.clone())
                });

                let bg = if is_disabled {
                    p.panel
                } else if is_selected || response.hovered() {
                    p.hover_raised
                } else {
                    p.raised
                };
                let border_stroke = if is_selected && !is_disabled {
                    Stroke::new(2.0, p.accent)
                } else {
                    Stroke::new(1.0, p.border)
                };
                ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(8),
                    border_stroke,
                    StrokeKind::Outside,
                );

                let preview_rect = Rect::from_min_max(
                    rect.min + vec2(8.0, 8.0),
                    pos2(rect.max.x - 8.0, rect.min.y + 74.0),
                );
                draw_tile_preview(editor, ui, preview_rect, &tile.preview, p);

                let title_color = if is_disabled { p.text_disabled } else { p.text };
                let title_text = truncate_title(&tile.title, 22);
                let rtl = crate::i18n::is_rtl();
                let text_x = if rtl {
                    rect.max.x - 10.0
                } else {
                    rect.min.x + 10.0
                };
                let text_align = crate::i18n::start_align2(egui::Align::TOP);
                ui.painter().text(
                    pos2(text_x, rect.min.y + 82.0),
                    text_align,
                    title_text,
                    FontId::proportional(12.5),
                    title_color,
                );

                let meta = if tile.use_count > 0 {
                    craft_i18n::fmt(
                        tl!("{tag} · {n} used"),
                        &[
                            ("tag", tile.category_tag.as_str()),
                            ("n", &tile.use_count.to_string()),
                        ],
                    )
                } else {
                    tile.category_tag.clone()
                };
                ui.painter().text(
                    pos2(text_x, rect.min.y + 102.0),
                    text_align,
                    meta,
                    FontId::proportional(10.5),
                    p.text_secondary,
                );

                crate::widgets::paint_focus_ring(ui, rect, CornerRadius::same(8), &response);
                let response = if let Some(reason) = tile.disabled_reason {
                    response.on_hover_text(tl!(reason))
                } else {
                    let response = crate::widgets::with_pointer(response, true);
                    if response.double_clicked() {
                        *double_clicked_tile = Some(tile.clone());
                    } else if response.clicked() {
                        let (ctrl, shift) = ui.input(|i| {
                            (i.modifiers.command || i.modifiers.ctrl, i.modifiers.shift)
                        });
                        handle_tile_click(
                            &mut editor.ui.insert_slide_dialog,
                            &tile.id,
                            &visible_ids,
                            ctrl,
                            shift,
                        );
                    }
                    response
                };
                let _ = response;
            }
        });
        ui.add_space(TILE_GAP);
    }
}

fn truncate_title(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

fn draw_preview_pane(
    editor: &mut Editor,
    ui: &mut Ui,
    focused: Option<&Tile>,
    selected_count: usize,
    p: &Palette,
) {
    let Some(tile) = focused else {
        ui.label(RichText::new(tl!("Select a slide or question")).color(p.text_secondary));
        return;
    };

    let (preview_rect, _) =
        ui.allocate_exact_size(vec2(PREVIEW_PANE_W - 12.0, 136.0), Sense::hover());
    draw_tile_preview(editor, ui, preview_rect, &tile.preview, p);
    ui.add_space(8.0);
    ui.label(RichText::new(&tile.title).strong().size(14.0).color(p.text));
    ui.add_space(2.0);
    let badge = if tile.use_count > 0 {
        craft_i18n::fmt(
            tl!("{tag} · {n} used"),
            &[
                ("tag", tile.category_tag.as_str()),
                ("n", &tile.use_count.to_string()),
            ],
        )
    } else {
        tile.category_tag.clone()
    };
    ui.label(RichText::new(badge).small().color(p.text_secondary));
    ui.add_space(6.0);
    ui.label(RichText::new(&tile.description).color(p.text_secondary));

    if let Some(reason) = tile.disabled_reason {
        ui.add_space(8.0);
        ui.label(RichText::new(tl!(reason)).small().color(p.warning));
    }

    if selected_count > 1 {
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(4.0);
        ui.label(
            RichText::new(craft_i18n::fmt(
                tl!("{n} slides selected"),
                &[("n", &selected_count.to_string())],
            ))
            .strong()
            .color(p.accent),
        );
    }
}

/// Draw the unified Insert Slide / Insert Question dialog when open.
pub fn show_insert_slide_dialog(editor: &mut Editor, ctx: &egui::Context) {
    if !editor.ui.insert_slide_dialog.open {
        return;
    }

    let p = palette(ctx);
    let catalog = build_catalog(editor);
    let mut open = true;
    let mut trigger_insert: Option<Vec<Tile>> = None;

    let on_top = editor.escape_window() == Some(crate::shortcuts::EscapeWindow::InsertSlide);
    let short = crate::dialog::dialog_area(ctx).height() < 400.0;
    Dialog::new(tl!("Insert slide"), Id::unique("insert_slide_dialog"))
        .close_on_escape(on_top)
        .width(crate::dialog::DIALOG_WIDE)
        .height(crate::dialog::DIALOG_LARGE_HEIGHT)
        .open(&mut open)
        .show_with_footer(ctx, |dialog| {
            let categories: Vec<Category<'_, InsertSlideFilter>> = InsertSlideFilter::ALL
                .iter()
                .map(|filter| Category::new(*filter, filter.icon(), tl!(filter.label())))
                .collect();
            let mut chosen = editor.ui.insert_slide_dialog.filter;
            dialog.categories(&mut chosen, &categories, |dialog, filter| {
                editor.ui.insert_slide_dialog.filter = filter;
                let content = |ui: &mut egui::Ui| {
                    // Search, "In use" toggle, and Sort controls
                    ui.horizontal(|ui| {
                        crate::widgets::checkbox(
                            ui,
                            &mut editor.ui.insert_slide_dialog.in_use_only,
                            tl!("In use"),
                        );
                        ui.add_space(8.0);
                        crate::widgets::text_field(
                            ui,
                            TextEdit::singleline(&mut editor.ui.insert_slide_dialog.search)
                                .align(crate::i18n::text_edit_align())
                                .hint_text(tl!("Search slides & questions…"))
                                .desired_width((ui.available_width() - 180.0).clamp(100.0, 240.0)),
                        );
                        ui.with_layout(crate::i18n::trailing_layout(), |ui| {
                            let current_sort = editor.ui.insert_slide_dialog.sort;
                            egui::ComboBox::from_id_salt("insert_slide_sort")
                                .selected_text(tl!(current_sort.label()))
                                .show_ui(ui, |ui| {
                                    for &sort in InsertSlideSort::ALL {
                                        ui.selectable_value(
                                            &mut editor.ui.insert_slide_dialog.sort,
                                            sort,
                                            tl!(sort.label()),
                                        );
                                    }
                                });
                            ui.label(RichText::new(tl!("Sort:")).color(p.text_secondary));
                        });
                    });
                    let visible = visible_tiles(&catalog, &editor.ui.insert_slide_dialog);

                    // In a low window the whole body scrolls and the two panes are as tall as
                    // they need: there is no room for panes that scroll on their own.
                    let body_h = if short {
                        0.0
                    } else {
                        ui.available_height().max(140.0)
                    };
                    let pane_max = if short { f32::INFINITY } else { body_h };
                    // A narrow window keeps the slides and gives up the preview beside them.
                    let with_preview = ui.available_width() >= 260.0 + PREVIEW_PANE_W + 16.0;
                    let grid_w = if with_preview {
                        ui.available_width() - PREVIEW_PANE_W - 16.0
                    } else {
                        ui.available_width()
                    };

                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            vec2(grid_w, body_h),
                            crate::i18n::column_layout(),
                            |ui| {
                                ScrollArea::vertical()
                                    .id_salt("insert_slide_grid")
                                    .max_height(pane_max)
                                    .auto_shrink([false, short])
                                    .show(ui, |ui| {
                                        let mut dbl: Option<Tile> = None;
                                        draw_tile_grid(editor, ui, &visible, &p, &mut dbl);
                                        if let Some(tile) = dbl {
                                            trigger_insert = Some(vec![tile]);
                                        }
                                    });
                            },
                        );

                        if !with_preview {
                            return;
                        }
                        ui.separator();

                        ui.allocate_ui_with_layout(
                            vec2(PREVIEW_PANE_W, body_h),
                            crate::i18n::column_layout(),
                            |ui| {
                                ScrollArea::vertical()
                                    .id_salt("insert_slide_preview")
                                    .max_height(pane_max)
                                    .auto_shrink([false, short])
                                    .show(ui, |ui| {
                                        let focused_id = editor
                                            .ui
                                            .insert_slide_dialog
                                            .last_clicked
                                            .clone()
                                            .or_else(|| {
                                                editor
                                                    .ui
                                                    .insert_slide_dialog
                                                    .selected
                                                    .first()
                                                    .cloned()
                                            });
                                        let focused_tile = focused_id
                                            .as_deref()
                                            .and_then(|id| catalog.iter().find(|t| t.id == id))
                                            .or_else(|| visible.first());
                                        let selected_count = editor
                                            .ui
                                            .insert_slide_dialog
                                            .selected
                                            .iter()
                                            .filter(|id| {
                                                catalog.iter().any(|t| {
                                                    &t.id == *id && t.disabled_reason.is_none()
                                                })
                                            })
                                            .count();
                                        draw_preview_pane(
                                            editor,
                                            ui,
                                            focused_tile,
                                            selected_count,
                                            &p,
                                        );
                                    });
                            },
                        );
                    });
                };
                if short {
                    dialog.body(content);
                } else {
                    dialog.body_unscrolled(content);
                }
            });

            let selected_tiles: Vec<Tile> = editor
                .ui
                .insert_slide_dialog
                .selected
                .iter()
                .filter_map(|id| {
                    catalog
                        .iter()
                        .find(|t| &t.id == id && t.disabled_reason.is_none())
                        .cloned()
                })
                .collect();

            let summary = if selected_tiles.len() > 1 {
                craft_i18n::fmt(
                    tl!("{n} slides selected"),
                    &[("n", &selected_tiles.len().to_string())],
                )
            } else if let Some(first) = selected_tiles.first() {
                first.title.clone()
            } else {
                tl!("Select a slide or question").to_owned()
            };
            let insert_label = if selected_tiles.len() > 1 {
                craft_i18n::fmt(
                    tl!("Insert {n} slides"),
                    &[("n", &selected_tiles.len().to_string())],
                )
            } else {
                tl!("Insert").to_owned()
            };
            let can_insert = !selected_tiles.is_empty() && !editor.ui.master_view;
            let disabled_tip = if editor.ui.master_view {
                tl!("Not available in slide masters")
            } else {
                tl!("Select at least one slide or question to insert")
            };
            let actions = Actions::new().cancel(tl!("Cancel")).primary_enabled(
                &insert_label,
                can_insert,
                disabled_tip,
            );
            let ((), action) = dialog.actions_with(actions, |ui| {
                ui.label(RichText::new(summary).color(p.text_secondary));
            });
            match action {
                Some(Action::Primary) => trigger_insert = Some(selected_tiles),
                Some(_) => editor.ui.insert_slide_dialog.open = false,
                None => {}
            }
        });

    if let Some(tiles) = trigger_insert {
        insert_selected(editor, &tiles);
    } else if !open {
        editor.ui.insert_slide_dialog.open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_harness::TestHarness;
    use coursecraft_course::{Course, QuestionKind};
    use serde_json::json;

    fn blank_no_questions_course() -> Course {
        let mut c = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
            .expect("hello course");
        for sc in &mut c.scenes {
            for sl in &mut sc.slides {
                sl.question = None;
                sl.draw = None;
            }
        }
        c.banks.clear();
        c
    }

    /// Visual review 2026-12-13: on a 1366x768 screen the dialog ran past the window's
    /// bottom edge and its Insert / Cancel footer could not be reached.
    #[test]
    fn footer_stays_on_screen_on_laptop_sizes() {
        for size in [(1366.0_f32, 768.0_f32), (1536.0, 864.0), (1280.0, 720.0)] {
            let mut h = TestHarness::new_with_size(blank_no_questions_course(), size);
            for _ in 0..3 {
                h.idle_frame();
            }
            // The first visible frame after opening (a still snapshot can stop
            // there), and settled.
            h.editor.ui.insert_slide_dialog.open = true;
            let mut first = None;
            for _ in 0..8 {
                if let Some(found) = h.find_text_clipped("Cancel") {
                    first = Some(found);
                    break;
                }
            }
            let (cancel, clip) = first.expect("Cancel drawn");
            assert!(
                cancel.y < size.1 - 4.0 && clip.contains(cancel),
                "first frame: Cancel at {cancel:?} (clip {clip:?}) is off a {size:?} screen"
            );
            for _ in 0..5 {
                h.idle_frame();
            }
            let (cancel, clip) = h.find_text_clipped("Cancel").expect("Cancel drawn");
            assert!(
                cancel.y < size.1 - 4.0 && clip.contains(cancel),
                "Cancel at {cancel:?} (clip {clip:?}) is off a {size:?} screen"
            );
        }
    }

    #[test]
    fn m90_t4_insert_slide_dialog_filters_search_sort_and_in_use() {
        let mut h = TestHarness::new(blank_no_questions_course());
        // Add one TrueFalse question so TrueFalse has use_count = 1.
        h.editor.run(
            "question.insert",
            json!({ "slide": h.editor.selection.slide, "kind": "true_false" }),
        );
        let catalog = build_catalog(&h.editor);

        // Category filters
        let mut state = InsertSlideDialogState {
            filter: InsertSlideFilter::Graded,
            ..Default::default()
        };
        let graded = visible_tiles(&catalog, &state);
        assert_eq!(graded.len(), 10, "expected 10 graded question kinds");

        state.filter = InsertSlideFilter::Survey;
        let survey = visible_tiles(&catalog, &state);
        assert_eq!(survey.len(), 3, "expected 3 survey question kinds");

        state.filter = InsertSlideFilter::Custom;
        let custom = visible_tiles(&catalog, &state);
        assert_eq!(custom.len(), 3, "expected Freeform + Results + Certificate");

        state.filter = InsertSlideFilter::Interactions;
        let interactions = visible_tiles(&catalog, &state);
        assert_eq!(interactions.len(), 12, "expected 12 interaction cards");

        // Search
        state.filter = InsertSlideFilter::All;
        state.search = "likert".to_owned();
        let searched = visible_tiles(&catalog, &state);
        assert_eq!(searched.len(), 1);
        assert_eq!(searched[0].id, "question:Likert");

        // In use
        state.search.clear();
        state.in_use_only = true;
        let in_use = visible_tiles(&catalog, &state);
        assert!(in_use.iter().any(|t| t.id == "question:TrueFalse"));
        assert!(!in_use.iter().any(|t| t.id == "question:Likert"));

        // Sort: MostUsed puts used items (including TrueFalse) at the top
        state.in_use_only = false;
        state.sort = InsertSlideSort::MostUsed;
        let most_used = visible_tiles(&catalog, &state);
        assert!(most_used[0].use_count >= 1);
        assert!(
            most_used
                .iter()
                .take(2)
                .any(|t| t.id == "question:TrueFalse"),
            "expected TrueFalse among top most-used tiles"
        );

        // Sort: NameAsc is alphabetically ordered
        state.sort = InsertSlideSort::NameAsc;
        let name_asc = visible_tiles(&catalog, &state);
        for pair in name_asc.windows(2) {
            assert!(
                pair[0].title.to_lowercase() <= pair[1].title.to_lowercase(),
                "expected alphabetical order: {:?} <= {:?}",
                pair[0].title,
                pair[1].title
            );
        }
    }

    #[test]
    fn m90_t4_insert_slide_dialog_multi_select_inserts_slides_and_questions_in_one_undo() {
        let mut h = TestHarness::new(blank_no_questions_course());
        let initial_count = h.editor.session.course.slides().count();
        let anchor_id = h.editor.selection.slide.clone();
        let anchor_idx = h.editor.session.course.scenes[0]
            .slides
            .iter()
            .position(|s| s.id == anchor_id)
            .expect("anchor slide in scene 0");
        let catalog = build_catalog(&h.editor);
        let visible_ids: Vec<String> = catalog.iter().map(|t| t.id.clone()).collect();

        // Seed a stale multi-slide selection to verify insertion clears it.
        h.editor.selection.also_slides.push(anchor_id.clone());

        open(&mut h.editor, InsertSlideFilter::All);
        handle_tile_click(
            &mut h.editor.ui.insert_slide_dialog,
            "layout:title_content",
            &visible_ids,
            false,
            false,
        );
        handle_tile_click(
            &mut h.editor.ui.insert_slide_dialog,
            "question:MultipleChoice",
            &visible_ids,
            true,
            false,
        );
        handle_tile_click(
            &mut h.editor.ui.insert_slide_dialog,
            "question:Likert",
            &visible_ids,
            true,
            false,
        );
        assert_eq!(h.editor.ui.insert_slide_dialog.selected.len(), 3);

        let selected_tiles: Vec<Tile> = h
            .editor
            .ui
            .insert_slide_dialog
            .selected
            .iter()
            .filter_map(|id| catalog.iter().find(|t| &t.id == id).cloned())
            .collect();
        insert_selected(&mut h.editor, &selected_tiles);

        assert!(!h.editor.ui.insert_slide_dialog.open);
        assert_eq!(
            h.editor.session.course.slides().count(),
            initial_count + 3,
            "all 3 selected items should be inserted"
        );
        let slides = &h.editor.session.course.scenes[0].slides;
        assert_eq!(slides[anchor_idx].id, anchor_id);
        assert!(
            slides[anchor_idx + 1].question.is_none(),
            "first inserted slide must be the title_content layout"
        );
        assert_eq!(
            slides[anchor_idx + 1].objects.len(),
            2,
            "title_content layout should have 2 placeholder objects"
        );
        assert_eq!(
            slides[anchor_idx + 2].question.as_ref().map(|q| q.kind),
            Some(QuestionKind::MultipleChoice),
            "second inserted slide must be MultipleChoice"
        );
        assert_eq!(
            slides[anchor_idx + 3].question.as_ref().map(|q| q.kind),
            Some(QuestionKind::Likert),
            "third inserted slide must be Likert"
        );
        assert_eq!(
            h.editor.selection.slide,
            slides[anchor_idx + 1].id,
            "selection must land on the first newly created slide"
        );
        assert!(
            h.editor.selection.also_slides.is_empty(),
            "stale multi-slide selection must be cleared"
        );

        // One undo removes all 3 inserted slides.
        h.editor.run("edit.undo", json!({}));
        assert_eq!(
            h.editor.session.course.slides().count(),
            initial_count,
            "single edit.undo must revert the entire batch"
        );

        // Multi-layout batch preserves exact order: [anchor, blank (0 objs), title (1 obj), two_columns (3 objs)].
        h.editor.selection.slide = anchor_id.clone();
        let layouts_batch: Vec<Tile> = ["layout:blank", "layout:title", "layout:two_columns"]
            .into_iter()
            .map(|id| {
                catalog
                    .iter()
                    .find(|t| t.id == id)
                    .cloned()
                    .expect("layout tile")
            })
            .collect();
        insert_selected(&mut h.editor, &layouts_batch);
        let slides = &h.editor.session.course.scenes[0].slides;
        assert_eq!(slides[anchor_idx].id, anchor_id);
        assert_eq!(slides[anchor_idx + 1].objects.len(), 0, "first is blank");
        assert_eq!(slides[anchor_idx + 2].objects.len(), 1, "second is title");
        assert_eq!(
            slides[anchor_idx + 3].objects.len(),
            3,
            "third is two_columns"
        );
        assert_eq!(h.editor.selection.slide, slides[anchor_idx + 1].id);
        h.editor.run("edit.undo", json!({}));

        // Mixed question + layout + question batch preserves exact order.
        h.editor.selection.slide = anchor_id.clone();
        let mixed_batch: Vec<Tile> = ["question:MultipleChoice", "layout:blank", "question:Likert"]
            .into_iter()
            .map(|id| {
                catalog
                    .iter()
                    .find(|t| t.id == id)
                    .cloned()
                    .expect("mixed tile")
            })
            .collect();
        insert_selected(&mut h.editor, &mixed_batch);
        let slides = &h.editor.session.course.scenes[0].slides;
        assert_eq!(slides[anchor_idx].id, anchor_id);
        assert_eq!(
            slides[anchor_idx + 1].question.as_ref().map(|q| q.kind),
            Some(QuestionKind::MultipleChoice)
        );
        assert!(slides[anchor_idx + 2].question.is_none());
        assert_eq!(slides[anchor_idx + 2].objects.len(), 0);
        assert_eq!(
            slides[anchor_idx + 3].question.as_ref().map(|q| q.kind),
            Some(QuestionKind::Likert)
        );
        assert_eq!(h.editor.selection.slide, slides[anchor_idx + 1].id);
        h.editor.run("edit.undo", json!({}));

        // Single CertificateSlide clears stale multi-slide selection too.
        h.editor.selection.slide = anchor_id.clone();
        h.editor.selection.also_slides.push(anchor_id);
        let cert_tile = catalog
            .iter()
            .find(|t| t.id == "special:certificate")
            .cloned()
            .expect("certificate tile");
        insert_selected(&mut h.editor, &[cert_tile]);
        assert!(
            h.editor.selection.also_slides.is_empty(),
            "CertificateSlide insertion must clear stale multi-slide selection"
        );
    }

    #[test]
    fn m90_t4_insert_slide_dialog_pseudo_locale_localizes_ui_strings_without_leaking_to_course() {
        let mut h = TestHarness::new_with_size(blank_no_questions_course(), (1280.0, 900.0));
        let master = h
            .editor
            .run("master.add", json!({ "title": "Brand Master" }))
            .expect("add master");
        let master_id = master["id"].as_str().expect("master id").to_owned();
        h.editor
            .run(
                "master.add_layout",
                json!({ "master": master_id, "title": "Hero Layout" }),
            )
            .expect("add master layout");

        h.editor.set_language("pseudo");
        open(&mut h.editor, InsertSlideFilter::Layouts);
        h.idle_frame();
        h.idle_frame();

        // Built-in layout titles, descriptions, category tags, and master layout description are localized.
        for text in [
            "Blank",
            "Title and content",
            "Layout",
            "An empty slide with no placeholders.",
        ] {
            assert!(
                h.find_text(&format!("⟦{text}⟧")).is_some(),
                "{text:?} should render through tl! in Layouts"
            );
            assert!(
                h.find_text(text).is_none(),
                "{text:?} must not render untranslated in Layouts"
            );
        }

        // Verify catalog strings directly in pseudo locale, including "Layout from {master}."
        let catalog = build_catalog(&h.editor);
        let master_layout_tile = catalog
            .iter()
            .find(|t| t.id.starts_with("master:") && t.title == "Brand Master — Hero Layout")
            .expect("master layout tile");
        assert_eq!(master_layout_tile.category_tag, "⟦Master layout⟧");
        assert_eq!(
            master_layout_tile.description,
            "⟦Layout from Brand Master.⟧"
        );

        // Graded questions render localized titles, descriptions, and category tag.
        h.editor.ui.insert_slide_dialog.filter = InsertSlideFilter::Graded;
        h.editor.ui.insert_slide_dialog.last_clicked = Some("question:MultipleChoice".to_owned());
        h.idle_frame();
        for text in [
            "Multiple choice",
            "Graded",
            "Single-answer choice question with automatic grading.",
        ] {
            assert!(
                h.find_text(&format!("⟦{text}⟧")).is_some(),
                "{text:?} should render through tl! in Graded"
            );
            assert!(
                h.find_text(text).is_none(),
                "{text:?} must not render untranslated in Graded"
            );
        }

        // Interactions render localized names and category tags, while inserting keeps plain English slide title.
        h.editor.ui.insert_slide_dialog.filter = InsertSlideFilter::Interactions;
        h.editor.ui.insert_slide_dialog.last_clicked = Some("interaction:tabs".to_owned());
        h.idle_frame();
        for text in ["Tabs", "Interaction", "Switch between three panels."] {
            assert!(
                h.find_text(&format!("⟦{text}⟧")).is_some(),
                "{text:?} should render through tl! in Interactions"
            );
            assert!(
                h.find_text(text).is_none(),
                "{text:?} must not render untranslated in Interactions"
            );
        }

        let tabs_tile = catalog
            .iter()
            .find(|t| t.id == "interaction:tabs")
            .cloned()
            .expect("tabs interaction tile");
        assert_eq!(tabs_tile.title, "⟦Tabs⟧");
        insert_selected(&mut h.editor, &[tabs_tile]);
        let created_id = h.editor.selection.slide.clone();
        let created_slide = h
            .editor
            .session
            .course
            .play_slide(&created_id)
            .expect("created interaction slide");
        assert_eq!(
            created_slide.title, "Tabs",
            "inserted interaction slide title must stay unlocalized English, not pseudo-locale"
        );

        crate::i18n::set_current(crate::i18n::Lang::EN);
    }

    #[test]
    fn m90_t4_insert_slide_dialog_preview_and_results_guard() {
        let mut h = TestHarness::new(blank_no_questions_course());
        open(&mut h.editor, InsertSlideFilter::Custom);
        assert!(h.editor.modal_dialog_open());
        h.idle_frame();

        // Results slide is disabled when the course has no questions yet.
        let catalog = build_catalog(&h.editor);
        let results_tile = catalog
            .iter()
            .find(|t| t.id == "special:results")
            .expect("results tile exists");
        assert!(
            results_tile.disabled_reason.is_some(),
            "Results slide must be disabled when course has no questions"
        );

        // Clicking a tile updates the preview pane with its description.
        let cert_pos = h
            .find_text("Certificate slide")
            .expect("Certificate slide tile");
        h.click_at(cert_pos);
        h.idle_frame();
        assert_eq!(
            h.editor.ui.insert_slide_dialog.last_clicked.as_deref(),
            Some("special:certificate")
        );
        assert!(
            h.find_text("Awards a printable completion certificate.")
                .is_some(),
            "preview pane should show selected tile description"
        );

        // Close via Cancel
        let cancel_pos = h.find_text("Cancel").expect("Cancel button");
        h.click_at(cancel_pos);
        h.idle_frame();
        assert!(!h.editor.ui.insert_slide_dialog.open);
        assert!(!h.editor.modal_dialog_open());
    }
}
