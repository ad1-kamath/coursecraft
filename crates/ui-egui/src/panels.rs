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
use crate::properties::{PropertiesTab, SectionPrefs};

/// The kinds of panel, in View › Panels order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Where the course is built: slides, canvas, the timeline and the bottom
    /// tabs beside it (states, triggers, variables, question).
    Workspace,
    /// The selection's settings: the Properties panel (Object, Animations,
    /// Slide, Course).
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
            Family::Inspectors => "Properties",
            Family::Tools => "Tools",
            Family::Settings => "Settings",
        }
    }
}

/// A part of a panel a launcher can open it at: a section of a settings panel
/// or of a Properties tab.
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
    // The Properties panel's sections (`docs/ui/panels.md`). Transition,
    // SlideBackground, SlidePlayer, CourseGeneral, CourseLabels and CourseQuiz
    // above are also Properties sections once their category moves there.
    ObjectStyle,
    ObjectText,
    ObjectSize,
    ObjectPicture,
    ObjectVideo,
    ObjectAudio,
    ObjectTable,
    ObjectKind,
    ObjectQuestion,
    ObjectStates,
    ObjectA11y,
    ObjectAdvanced,
    AnimEntrance,
    AnimEmphasis,
    AnimExit,
    AnimMotionPaths,
    SlideGeneral,
    SlideDraw,
    SlideQuestion,
    SlideA11y,
    SlideNotes,
    CourseTheme,
    CoursePlayerFeatures,
    CourseMenu,
    CourseResources,
    CourseGlossary,
    CoursePlayerColours,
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
            Section::ObjectStyle => "Style",
            Section::ObjectText => "Text",
            Section::ObjectSize => "Size and Position",
            Section::ObjectPicture => "Picture",
            Section::ObjectVideo => "Video",
            Section::ObjectAudio => "Audio",
            Section::ObjectTable => "Table",
            Section::ObjectKind => "Behaviour",
            Section::ObjectQuestion => "Question",
            Section::ObjectStates => "States",
            Section::ObjectA11y => "Accessibility",
            Section::ObjectAdvanced => "Advanced",
            Section::AnimEntrance => "Entrance animation",
            Section::AnimEmphasis => "Emphasis",
            Section::AnimExit => "Exit animation",
            Section::AnimMotionPaths => "Motion paths",
            Section::SlideGeneral => "General",
            Section::SlideDraw => "Draw",
            Section::SlideQuestion => "Question",
            Section::SlideA11y => "Accessibility",
            Section::SlideNotes => "Notes",
            Section::CourseTheme => "Theme",
            Section::CoursePlayerFeatures => "Player features",
            Section::CourseMenu => "Menu",
            Section::CourseResources => "Resources",
            Section::CourseGlossary => "Glossary",
            Section::CoursePlayerColours => "Player colours and effects",
        }
    }

    /// Stable snake_case id, saved in the preferences (collapsed and More… state).
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Section::Font => "font",
            Section::Paragraph => "paragraph",
            Section::TextBox => "text_box",
            Section::Grid => "grid",
            Section::Guides => "guides",
            Section::Rulers => "rulers",
            Section::Size => "size",
            Section::Rotate => "rotate",
            Section::Position => "position",
            Section::Fill => "fill",
            Section::Outline => "outline",
            Section::Animations => "animations",
            Section::Transition => "transition",
            Section::MediaPicture => "media_picture",
            Section::MediaVideo => "media_video",
            Section::MediaAudio => "media_audio",
            Section::TableStyle => "table_style",
            Section::TableLayout => "table_layout",
            Section::TableBorders => "table_borders",
            Section::AiChat => "ai_chat",
            Section::A11yObject => "a11y_object",
            Section::A11yFocusOrder => "a11y_focus_order",
            Section::A11yContrast => "a11y_contrast",
            Section::SlideBackground => "slide_background",
            Section::SlideOptions => "slide_options",
            Section::SlidePlayer => "slide_player",
            Section::ThemeColors => "theme_colors",
            Section::ThemeFonts => "theme_fonts",
            Section::CourseGeneral => "course_general",
            Section::CoursePlayer => "course_player",
            Section::CourseLabels => "course_labels",
            Section::CourseQuiz => "course_quiz",
            Section::ObjectStyle => "object_style",
            Section::ObjectText => "object_text",
            Section::ObjectSize => "object_size",
            Section::ObjectPicture => "object_picture",
            Section::ObjectVideo => "object_video",
            Section::ObjectAudio => "object_audio",
            Section::ObjectTable => "object_table",
            Section::ObjectKind => "object_kind",
            Section::ObjectQuestion => "object_question",
            Section::ObjectStates => "object_states",
            Section::ObjectA11y => "object_a11y",
            Section::ObjectAdvanced => "object_advanced",
            Section::AnimEntrance => "anim_entrance",
            Section::AnimEmphasis => "anim_emphasis",
            Section::AnimExit => "anim_exit",
            Section::AnimMotionPaths => "anim_motion_paths",
            Section::SlideGeneral => "slide_general",
            Section::SlideDraw => "slide_draw",
            Section::SlideQuestion => "slide_question",
            Section::SlideA11y => "slide_a11y",
            Section::SlideNotes => "slide_notes",
            Section::CourseTheme => "course_theme",
            Section::CoursePlayerFeatures => "course_player_features",
            Section::CourseMenu => "course_menu",
            Section::CourseResources => "course_resources",
            Section::CourseGlossary => "course_glossary",
            Section::CoursePlayerColours => "course_player_colours",
        }
    }

    /// The Properties tab the section is drawn in; `None` for the sections of
    /// settings and Tools panels.
    #[must_use]
    pub fn tab(self) -> Option<PropertiesTab> {
        match self {
            Section::ObjectStyle
            | Section::ObjectText
            | Section::ObjectSize
            | Section::ObjectPicture
            | Section::ObjectVideo
            | Section::ObjectAudio
            | Section::ObjectTable
            | Section::ObjectKind
            | Section::ObjectQuestion
            | Section::ObjectStates
            | Section::ObjectA11y
            | Section::ObjectAdvanced => Some(PropertiesTab::Object),
            Section::AnimEntrance
            | Section::AnimEmphasis
            | Section::AnimExit
            | Section::AnimMotionPaths => Some(PropertiesTab::Animations),
            Section::SlideGeneral
            | Section::SlideDraw
            | Section::SlideQuestion
            | Section::SlideA11y
            | Section::SlideNotes => Some(PropertiesTab::Slide),
            Section::CourseTheme
            | Section::CoursePlayerFeatures
            | Section::CourseMenu
            | Section::CourseResources
            | Section::CourseGlossary
            | Section::CoursePlayerColours => Some(PropertiesTab::Course),
            Section::Font
            | Section::Paragraph
            | Section::TextBox
            | Section::Grid
            | Section::Guides
            | Section::Rulers
            | Section::Size
            | Section::Rotate
            | Section::Position
            | Section::Fill
            | Section::Outline
            | Section::Animations
            | Section::Transition
            | Section::MediaPicture
            | Section::MediaVideo
            | Section::MediaAudio
            | Section::TableStyle
            | Section::TableLayout
            | Section::TableBorders
            | Section::AiChat
            | Section::A11yObject
            | Section::A11yFocusOrder
            | Section::A11yContrast
            | Section::SlideBackground
            | Section::SlideOptions
            | Section::SlidePlayer
            | Section::ThemeColors
            | Section::ThemeFonts
            | Section::CourseGeneral
            | Section::CoursePlayer
            | Section::CourseLabels
            | Section::CourseQuiz => None,
        }
    }

    /// The one-line hint a launcher shows when the section does not apply to the
    /// selection, so it is not drawn.
    #[must_use]
    pub fn hint(self) -> &'static str {
        match self {
            Section::ObjectStyle => "Select an object to change its style",
            Section::ObjectText => "Select a text box, button or shape to change its text",
            Section::ObjectSize => "Select an object to change its size and position",
            Section::ObjectPicture | Section::MediaPicture => {
                "Select a picture to change its settings"
            }
            Section::ObjectVideo | Section::MediaVideo => "Select a video to change its settings",
            Section::ObjectAudio | Section::MediaAudio => {
                "Select an audio clip to change its settings"
            }
            Section::ObjectTable
            | Section::TableStyle
            | Section::TableLayout
            | Section::TableBorders => "Select a table to change its settings",
            Section::ObjectQuestion => "Select a question's object to change the question",
            Section::ObjectStates => "Select an object to change its states",
            Section::ObjectA11y | Section::A11yObject => {
                "Select an object to change its accessibility"
            }
            Section::AnimEntrance
            | Section::AnimEmphasis
            | Section::AnimExit
            | Section::AnimMotionPaths
            | Section::Animations => "Select an object to animate it",
            Section::SlideDraw => "Select a draw slide to change its bank and count",
            Section::SlideQuestion => "Select a question slide to change its question",
            Section::SlideNotes => "Open the slide's notes in the Notes panel",
            Section::Transition
            | Section::SlideGeneral
            | Section::SlideA11y
            | Section::SlideBackground
            | Section::SlideOptions
            | Section::SlidePlayer
            | Section::A11yFocusOrder
            | Section::A11yContrast => "Select a slide to change its settings",
            Section::ObjectKind
            | Section::ObjectAdvanced
            | Section::Font
            | Section::Paragraph
            | Section::TextBox
            | Section::Size
            | Section::Rotate
            | Section::Position
            | Section::Fill
            | Section::Outline => "Select an object to change its settings",
            Section::Grid
            | Section::Guides
            | Section::Rulers
            | Section::AiChat
            | Section::ThemeColors
            | Section::ThemeFonts
            | Section::CourseGeneral
            | Section::CoursePlayer
            | Section::CourseLabels
            | Section::CourseQuiz
            | Section::CourseTheme
            | Section::CoursePlayerFeatures
            | Section::CourseMenu
            | Section::CourseResources
            | Section::CourseGlossary
            | Section::CoursePlayerColours => "This section is not available here yet",
        }
    }

    /// The Properties panel's own sections, tab by tab, top to bottom.
    pub const PROPERTIES: [Section; 27] = [
        Section::ObjectStyle,
        Section::ObjectText,
        Section::ObjectSize,
        Section::ObjectPicture,
        Section::ObjectVideo,
        Section::ObjectAudio,
        Section::ObjectTable,
        Section::ObjectKind,
        Section::ObjectQuestion,
        Section::ObjectStates,
        Section::ObjectA11y,
        Section::ObjectAdvanced,
        Section::AnimEntrance,
        Section::AnimEmphasis,
        Section::AnimExit,
        Section::AnimMotionPaths,
        Section::SlideGeneral,
        Section::SlideDraw,
        Section::SlideQuestion,
        Section::SlideA11y,
        Section::SlideNotes,
        Section::CourseTheme,
        Section::CoursePlayerFeatures,
        Section::CourseMenu,
        Section::CourseResources,
        Section::CourseGlossary,
        Section::CoursePlayerColours,
    ];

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
            Section::ObjectStyle
            | Section::ObjectText
            | Section::ObjectSize
            | Section::ObjectPicture
            | Section::ObjectVideo
            | Section::ObjectAudio
            | Section::ObjectTable
            | Section::ObjectKind
            | Section::ObjectQuestion
            | Section::ObjectStates
            | Section::ObjectA11y
            | Section::ObjectAdvanced
            | Section::AnimEntrance
            | Section::AnimEmphasis
            | Section::AnimExit
            | Section::AnimMotionPaths
            | Section::SlideGeneral
            | Section::SlideDraw
            | Section::SlideQuestion
            | Section::SlideA11y
            | Section::SlideNotes
            | Section::CourseTheme
            | Section::CoursePlayerFeatures
            | Section::CourseMenu
            | Section::CourseResources
            | Section::CourseGlossary
            | Section::CoursePlayerColours => Panel::Properties,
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
        Panel::Properties => Family::Inspectors,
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

/// The sections of a settings panel or of the Properties panel, top to bottom;
/// empty for other panels.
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
        Panel::Properties => &Section::PROPERTIES,
        Panel::Slides
        | Panel::Canvas
        | Panel::Timeline
        | Panel::States
        | Panel::Triggers
        | Panel::Variables
        | Panel::Question
        | Panel::Layers
        | Panel::Notes => &[],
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
    /// Which Properties sections are collapsed and which have More… open, saved
    /// in the preferences.
    pub sections: SectionPrefs,
    /// The section a launcher asked for that does not apply to the selection:
    /// its tab shows the section's hint at the top instead.
    pub hint: Option<Section>,
    /// The next section header drawn is the first of its tab (no separator above).
    pub first_section: bool,
    /// The section header a launcher brought into view, highlighted until the time
    /// given (egui input time, seconds).
    pub flash: Option<(Section, f64)>,
}

/// Open `panel`, bring it forward and scroll it to `section`. A closed panel
/// comes back where it was closed, else as a tab beside an open inspector.
/// Launchers only reveal: an open panel stays open.
pub fn open_at(editor: &mut Editor, panel: Panel, section: Option<Section>) {
    if panel == Panel::Properties
        && let Some(section) = section
    {
        if let Some(tab) = section.tab() {
            editor.ui.properties_tab = tab;
        }
        // Reveal the section: expanded, its More… open, a hint if it does not apply.
        editor.ui.panels.sections.set_collapsed(section, false);
        editor.ui.panels.sections.set_more_open(section, true);
        editor.ui.panels.hint = Some(section);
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
        | Panel::Properties => {}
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
