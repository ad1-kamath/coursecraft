//! Settings panels: what a ribbon group's ↘ launcher opens (`docs/ui/panels.md`).
//!
//! Every dock panel belongs to a [`Family`]. The settings panels hold every
//! setting of one category, in [`Section`]s; a launcher opens its panel at one
//! section. A settings panel also opens by itself when the author starts work
//! that needs it (editing text opens Text), so the controls are there without a
//! click. With docking off, a launcher opens a settings panel as a floating
//! window; the work in hand does not, since it would cover the canvas.

use crate::Editor;
use crate::dock::Panel;

/// The kinds of panel, in View › Panels order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Where the course is built: slides, canvas, the timeline and the bottom
    /// tabs beside it (states, triggers, variables, question).
    Workspace,
    /// Quick settings for the selection: Format, Animate, Slide, Course.
    Inspectors,
    /// Panels for working aids: Grid and Guides, AI.
    Tools,
    /// Every setting of one category, opened by a ↘ launcher.
    Settings,
}

impl Family {
    pub const ALL: [Family; 4] = [
        Family::Workspace,
        Family::Inspectors,
        Family::Tools,
        Family::Settings,
    ];

    /// Whether a panel of this family opens as a floating window when docking
    /// is off, and joins an open inspector's group when docked.
    #[must_use]
    pub fn floats_undocked(self) -> bool {
        matches!(self, Family::Tools | Family::Settings)
    }

    /// English heading, looked up through `tl!` when drawn.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Family::Workspace => "Workspace",
            Family::Inspectors => "Inspectors",
            Family::Tools => "Tools",
            Family::Settings => "Settings",
        }
    }
}

/// A part of a settings panel a launcher can open it at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Font,
    Paragraph,
    TextBox,
    Grid,
    Guides,
    Rulers,
    Size,
    Rotate,
    Position,
    Fill,
    Outline,
    Animations,
    Transition,
    MediaPicture,
    MediaVideo,
    MediaAudio,
    TableStyle,
    TableLayout,
    TableBorders,
    AiChat,
    A11yObject,
    A11yFocusOrder,
    A11yContrast,
    SlideBackground,
    SlideOptions,
    SlidePlayer,
    ThemeColors,
    ThemeFonts,
    CourseGeneral,
    CoursePlayer,
    CourseLabels,
    CourseQuiz,
}

impl Section {
    /// English section heading, looked up through `tl!` when drawn.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Section::Font => "Font",
            Section::Paragraph => "Paragraph",
            Section::TextBox => "Text Box",
            Section::Grid => "Grid",
            Section::Guides => "Guides",
            Section::Rulers => "Rulers",
            Section::Size => "Size",
            Section::Rotate => "Rotate",
            Section::Position => "Position",
            Section::Fill => "Fill",
            Section::Outline => "Outline",
            Section::Animations => "Animations",
            Section::Transition => "Transition",
            Section::MediaPicture => "Picture",
            Section::MediaVideo => "Video",
            Section::MediaAudio => "Audio",
            Section::TableStyle => "Style",
            Section::TableLayout => "Layout",
            Section::TableBorders => "Borders",
            Section::AiChat => "AI Chat",
            Section::A11yObject => "Alt text & name",
            Section::A11yFocusOrder => "Focus & tab order",
            Section::A11yContrast => "Contrast check",
            Section::SlideBackground => "Background",
            Section::SlideOptions => "Slide options",
            Section::SlidePlayer => "Player overrides",
            Section::ThemeColors => "Colours",
            Section::ThemeFonts => "Fonts",
            Section::CourseGeneral => "General",
            Section::CoursePlayer => "Player",
            Section::CourseLabels => "Text labels",
            Section::CourseQuiz => "Quiz & tracking",
        }
    }

    /// The panel the section belongs to.
    #[must_use]
    pub fn panel(self) -> Panel {
        match self {
            Section::Font | Section::Paragraph | Section::TextBox => Panel::Text,
            Section::Grid | Section::Guides | Section::Rulers => Panel::GridGuides,
            Section::Size | Section::Rotate | Section::Position => Panel::SizePosition,
            Section::Fill | Section::Outline => Panel::ShapeStyle,
            Section::Animations => Panel::Animation,
            Section::Transition => Panel::Transition,
            Section::MediaPicture | Section::MediaVideo | Section::MediaAudio => Panel::Media,
            Section::TableStyle | Section::TableLayout | Section::TableBorders => Panel::Table,
            Section::AiChat => Panel::Ai,
            Section::A11yObject | Section::A11yFocusOrder | Section::A11yContrast => {
                Panel::Accessibility
            }
            Section::SlideBackground | Section::SlideOptions | Section::SlidePlayer => {
                Panel::SlideProperties
            }
            Section::ThemeColors | Section::ThemeFonts => Panel::Theme,
            Section::CourseGeneral
            | Section::CoursePlayer
            | Section::CourseLabels
            | Section::CourseQuiz => Panel::CoursePlayer,
        }
    }
}

/// The family `panel` is listed under.
#[must_use]
pub fn family(panel: Panel) -> Family {
    match panel {
        Panel::Slides
        | Panel::Canvas
        | Panel::Timeline
        | Panel::States
        | Panel::Triggers
        | Panel::Variables
        | Panel::Question
        | Panel::Layers
        | Panel::Notes => Family::Workspace,
        Panel::Format | Panel::Animate | Panel::SlideInspector | Panel::CourseInspector => {
            Family::Inspectors
        }
        Panel::GridGuides | Panel::Ai => Family::Tools,
        Panel::Text
        | Panel::SizePosition
        | Panel::ShapeStyle
        | Panel::Animation
        | Panel::Transition
        | Panel::Media
        | Panel::Table
        | Panel::Accessibility
        | Panel::SlideProperties
        | Panel::Theme
        | Panel::CoursePlayer => Family::Settings,
    }
}

/// The sections of a settings panel, top to bottom; empty for other panels.
#[must_use]
pub fn sections(panel: Panel) -> &'static [Section] {
    match panel {
        Panel::Text => &[Section::Font, Section::Paragraph, Section::TextBox],
        Panel::GridGuides => &[Section::Grid, Section::Guides, Section::Rulers],
        Panel::SizePosition => &[Section::Size, Section::Rotate, Section::Position],
        Panel::ShapeStyle => &[Section::Fill, Section::Outline],
        Panel::Animation => &[Section::Animations],
        Panel::Transition => &[Section::Transition],
        Panel::Media => &[
            Section::MediaPicture,
            Section::MediaVideo,
            Section::MediaAudio,
        ],
        Panel::Table => &[
            Section::TableStyle,
            Section::TableLayout,
            Section::TableBorders,
        ],
        Panel::Ai => &[Section::AiChat],
        Panel::Accessibility => &[
            Section::A11yObject,
            Section::A11yFocusOrder,
            Section::A11yContrast,
        ],
        Panel::SlideProperties => &[
            Section::SlideBackground,
            Section::SlideOptions,
            Section::SlidePlayer,
        ],
        Panel::Theme => &[Section::ThemeColors, Section::ThemeFonts],
        Panel::CoursePlayer => &[
            Section::CourseGeneral,
            Section::CoursePlayer,
            Section::CourseLabels,
            Section::CourseQuiz,
        ],
        Panel::Slides
        | Panel::Canvas
        | Panel::Timeline
        | Panel::States
        | Panel::Triggers
        | Panel::Variables
        | Panel::Question
        | Panel::Layers
        | Panel::Notes
        | Panel::Format
        | Panel::Animate
        | Panel::SlideInspector
        | Panel::CourseInspector => &[],
    }
}

/// What the settings panels remember between frames.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PanelsState {
    /// The section a launcher asked for; the panel scrolls to it once.
    pub focus: Option<Section>,
    /// Frames spent scrolling to `focus`.
    pub focus_tries: u8,
    /// The panel the work in hand needed last frame (see [`wanted`]).
    pub wanted: Option<Panel>,
    /// With docking off, the settings panels shown as floating windows.
    pub floating: Vec<Panel>,
}

/// Open `panel`, bring it forward and scroll it to `section`. A closed panel
/// comes back where it was closed, else as a tab beside an open inspector.
/// Launchers only reveal: an open panel stays open.
pub fn open_at(editor: &mut Editor, panel: Panel, section: Option<Section>) {
    if let Some(tab) = panel.inspector() {
        editor.ui.inspector_tab = tab;
    }
    if let Some(tab) = panel.bottom_tab(false) {
        editor.ui.bottom_tab = tab;
        editor.ui.dock.shown_bottom = tab;
        if editor.ui.dock.collapsed.bottom && panel.bottom_tab(editor.ui.dock.enabled).is_some() {
            crate::dock::set_edge_collapsed(editor, crate::dock::CollapseEdge::Bottom, false);
        }
    }
    editor.ui.panels.focus = section.filter(|s| s.panel() == panel);
    editor.ui.panels.focus_tries = 0;
    if editor.ui.dock.enabled {
        crate::dock::reveal(editor, panel);
    } else if panel.bottom_tab(false).is_some() {
        // A bottom panel is a tab of the fixed bottom area, never a floating window (`N88`).
    } else if has_floating_body(panel) && !editor.ui.panels.floating.contains(&panel) {
        editor.ui.panels.floating.push(panel);
    }
}

/// Whether [`body`] draws `panel`, so that it can open as a floating window.
fn has_floating_body(panel: Panel) -> bool {
    matches!(
        panel,
        Panel::Text
            | Panel::GridGuides
            | Panel::SizePosition
            | Panel::ShapeStyle
            | Panel::Animation
            | Panel::Transition
            | Panel::Media
            | Panel::Table
            | Panel::Ai
            | Panel::Accessibility
            | Panel::SlideProperties
            | Panel::Theme
            | Panel::CoursePlayer
    )
}

/// Close `panel` (View › Panels, a floating window's ×).
pub fn close(editor: &mut Editor, panel: Panel) {
    if panel == Panel::Theme {
        editor.ui.theme_dialog.confirm_reset = false;
    }
    if editor.ui.dock.enabled {
        crate::dock::set_open(editor, panel, false);
    } else {
        editor.ui.panels.floating.retain(|p| *p != panel);
    }
}

/// Whether `panel` is on screen as a dock panel or a floating window.
#[must_use]
pub fn is_shown(editor: &Editor, panel: Panel) -> bool {
    if editor.ui.dock.enabled {
        crate::dock::is_open(editor, panel)
    } else {
        editor.ui.panels.floating.contains(&panel)
    }
}

/// The panel the work in hand needs, if any: editing text on the canvas needs
/// Text (or Table for a table cell), and Edit-State Mode needs States.
#[must_use]
pub fn wanted(editor: &Editor) -> Option<(Panel, Option<Section>)> {
    if let Some(edit) = &editor.ui.inline_edit {
        if edit.cell.is_some() {
            return Some((Panel::Table, Some(Section::TableLayout)));
        }
        return Some((Panel::Text, Some(Section::Font)));
    }
    if editor.ui.editing_state.is_some() {
        return Some((Panel::States, None));
    }
    None
}

/// Open the panel the work in hand needs when that work starts. Only the start
/// counts: a panel the author closes while working stays closed. Docked panels
/// only: with docking off the fixed inspector already holds these controls, and
/// a window that opened by itself would cover the canvas being worked on.
pub fn follow_work(editor: &mut Editor) {
    let now = wanted(editor);
    let panel = now.map(|(panel, _)| panel);
    if panel == editor.ui.panels.wanted {
        return;
    }
    editor.ui.panels.wanted = panel;
    if let Some((panel, section)) = now {
        open_at(editor, panel, section);
    }
}

/// Draw a settings panel's body.
pub fn body(editor: &mut Editor, ui: &mut egui::Ui, panel: Panel) {
    match panel {
        Panel::Text => crate::properties::show_text_panel(editor, ui),
        Panel::GridGuides => crate::grid_panel::show(editor, ui),
        Panel::SizePosition => crate::size_panel::show(editor, ui),
        Panel::ShapeStyle => crate::properties::show_shape_style_panel(editor, ui),
        Panel::Animation => crate::properties::show_animation_panel(editor, ui),
        Panel::Transition => crate::properties::show_transition_panel(editor, ui),
        Panel::Media => crate::media_panel::show(editor, ui),
        Panel::Table => crate::table_panel::show(editor, ui),
        Panel::Ai => crate::ai_panel::show(editor, ui),
        Panel::Accessibility => crate::a11y_panel::show(editor, ui),
        Panel::SlideProperties => crate::properties::show_slide_properties_panel(editor, ui),
        Panel::Theme => crate::theme_dialog::show_theme_panel(editor, ui),
        Panel::CoursePlayer => crate::course_settings::show_course_player_panel(editor, ui),
        Panel::Slides
        | Panel::Canvas
        | Panel::Timeline
        | Panel::States
        | Panel::Triggers
        | Panel::Variables
        | Panel::Question
        | Panel::Layers
        | Panel::Notes
        | Panel::Format
        | Panel::Animate
        | Panel::SlideInspector
        | Panel::CourseInspector => {}
    }
}

/// With docking off, the settings panels as floating windows with a ×.
pub fn show_floating(editor: &mut Editor, ctx: &egui::Context) {
    let shown = editor.ui.panels.floating.clone();
    let screen = ctx.content_rect();
    let constrain = egui::Rect::from_min_max(
        egui::pos2(screen.min.x, (screen.min.y + 28.0).min(screen.max.y)),
        screen.max,
    );
    for panel in shown {
        let mut open = true;
        egui::Window::new(tl!(panel.label()))
            .id(egui::Id::unique(("settings_panel", panel.label())))
            .open(&mut open)
            .constrain_to(constrain)
            .default_width(crate::PROPERTIES_PANEL_WIDTH)
            .default_height(480.0)
            .min_width(240.0)
            .min_height(160.0)
            // The body scrolls; the window must not grow with it past the screen.
            .max_height((ctx.content_rect().height() - 120.0).max(240.0))
            .resizable(true)
            .show(ctx, |ui| body(editor, ui, panel));
        if !open {
            editor.ui.panels.floating.retain(|p| *p != panel);
        }
    }
}

/// A section heading in a settings panel; scrolls into view when a launcher
/// asked for it. A panel that just opened is still settling its size, so the
/// scroll is asked again until the heading is on screen, for a few frames at most.
pub fn section_header(state: &mut PanelsState, ui: &mut egui::Ui, section: Section) {
    let before = ui.cursor().min;
    crate::properties::inspector_section_header(ui, section.label());
    if state.focus != Some(section) || ui.is_sizing_pass() {
        return;
    }
    let rect = egui::Rect::from_min_max(before, ui.cursor().min + egui::vec2(1.0, 0.0));
    state.focus_tries += 1;
    if ui.clip_rect().contains_rect(rect) && state.focus_tries > 1
        || state.focus_tries >= FOCUS_TRIES
    {
        state.focus = None;
        state.focus_tries = 0;
    } else {
        ui.scroll_to_rect(rect, Some(egui::Align::TOP));
        ui.ctx().request_repaint();
    }
}

/// Frames a launcher's section scroll is retried before giving up.
const FOCUS_TRIES: u8 = 8;
