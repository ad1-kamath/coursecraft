//! The ribbon as data: every tab, group and control in order (docs/ui/ribbon.md).
//!
//! The drawing code in `ribbon/mod.rs` walks these tables, so the docs and the UI
//! stay in step. A control whose feature does not exist yet (`Action::NotYet`) and one
//! that is not planned (`Action::NotPlanned`) are kept here with their reason and hidden
//! from the UI: a control the author sees always does something.
//! Every label, caption and reason here is English source text, looked up through
//! `tl!` when drawn.

use coursecraft_render::Icon;

/// One tab of the strip.
pub struct Tab {
    /// Stable id, saved as the open tab.
    pub id: &'static str,
    pub label: &'static str,
    pub when: TabWhen,
    /// The groups, left to right. Empty while the tab is still being built.
    pub groups: &'static [Group],
    /// Groups shown instead while the Course Map is open (Home only).
    pub map_groups: Option<&'static [Group]>,
}

/// When a tab's controls can be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabWhen {
    Always,
    /// Drawn always; its controls are disabled in the Course Map.
    SlideOpen,
}

/// A group of controls with its caption under it.
pub struct Group {
    pub id: &'static str,
    pub label: &'static str,
    /// The ↘ dialog launcher in the caption.
    pub launcher: Option<Action>,
    pub items: &'static [Item],
}

impl Group {
    /// Whether the group has at least one control visible in the UI.
    #[must_use]
    pub fn has_visible_items(&self) -> bool {
        self.items.iter().any(|item| !item.is_hidden())
    }
}

/// One control.
pub struct Item {
    /// Unique across the ribbon.
    pub id: &'static str,
    pub label: &'static str,
    pub icon: Icon,
    pub kind: Kind,
    pub action: Action,
    /// One sentence of help in the tooltip; empty for none.
    pub help: &'static str,
    /// The ▾ menu of a split control.
    pub menu: Menu,
}

impl Item {
    /// Hidden from the drawn ribbon, menus, tooltips and accessibility tree.
    #[must_use]
    pub const fn is_hidden(&self) -> bool {
        self.action.is_hidden()
    }

    /// Whether this item opens `menu`, one of the ribbon's own.
    #[must_use]
    pub fn menu_is(&self, menu: RibbonMenu) -> bool {
        matches!(self.menu, Menu::Ui(UiMenu::Own(own)) if own == menu)
    }

    /// Whether this item can be pinned to the Quick Access Toolbar.
    #[must_use]
    pub const fn can_pin_to_quick_access(&self) -> bool {
        matches!(
            self.kind,
            Kind::Large
                | Kind::LargeSplit
                | Kind::Small
                | Kind::SmallSplit
                | Kind::Toggle
                | Kind::ToggleSplit
        ) && !self.is_hidden()
            && !matches!(self.action, Action::Ui(UiAction::Open(RibbonMenu::More)))
    }
}

/// How a control is drawn. Consecutive small kinds stack in columns of three.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// 32 px icon over the label.
    Large,
    /// Large, with a ▾ strip under the label for its menu.
    LargeSplit,
    /// 16 px icon beside the label.
    Small,
    /// Small, with a ▾ for its menu.
    SmallSplit,
    /// A small icon-only toggle (Bold, Align Left…); its label is the tooltip.
    Toggle,
    /// A small icon-only toggle with a ▾ strip for its menu (Numbering).
    ToggleSplit,
    /// A text field with a ▾ (font family, size), this wide.
    Combo { width: f32 },
    /// A label and a number field (X, Y, Width, Height), the field this wide.
    Number { width: f32 },
    /// A row of tiles this many wide, with a ▾ that shows them all.
    Gallery { tiles: u8 },
}

impl Kind {
    /// Drawn in a column of small controls.
    #[must_use]
    pub fn is_small(self) -> bool {
        !matches!(self, Kind::Large | Kind::LargeSplit | Kind::Gallery { .. })
    }

    /// Has a ▾ menu.
    #[must_use]
    pub fn is_split(self) -> bool {
        matches!(
            self,
            Kind::LargeSplit | Kind::SmallSplit | Kind::ToggleSplit
        )
    }
}

/// What a control does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// An engine command id, with parameters from the selection (`menu::adapter`).
    Command(&'static str),
    /// An editor-side action.
    Ui(UiAction),
    /// The feature does not exist yet: kept in the spec with its reason, hidden from the UI.
    NotYet(&'static str),
    /// Kept in the spec for possible future use and hidden from the UI by owner decision.
    NotPlanned(&'static str),
    /// A text formatting control (`crate::text_format`): it acts on the text
    /// being edited or the selected text objects.
    Text(TextOp),
}

impl Action {
    /// Kept in the spec for possible future use; hidden from the ribbon, menus,
    /// tooltips, command search and accessibility tree.
    #[must_use]
    pub const fn is_hidden(self) -> bool {
        matches!(self, Self::NotYet(_) | Self::NotPlanned(_))
    }
}

/// The text formatting controls of Home › Font and Home › Paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextOp {
    /// Text Styles ▾: the course's named text styles.
    TextStyles,
    /// Font ▾: the course fonts.
    Font,
    /// Font size ▾.
    Size,
    Grow,
    Shrink,
    Bold,
    Italic,
    Underline,
    Strikethrough,
    /// Clear Formatting: remove the character formatting of the text, keeping links.
    ClearFormatting,
    /// Text Shadow.
    Shadow,
    /// Change Case ▾.
    Case,
    /// Highlight ▾: the colour behind the letters.
    Highlight,
    /// Text Fill ▾: the colour filling the whole text box behind its text.
    Fill,
    /// Text Direction ▾.
    Direction,
    /// Reading Direction ▾: automatic, left to right, or right to left.
    ReadingDirection,
    /// Character Spacing ▾.
    Spacing,
    /// Font Color ▾: the theme colours.
    Color,
    Bullets,
    Numbering,
    IndentLess,
    IndentMore,
    /// Line Spacing ▾.
    LineSpacing,
    AlignLeft,
    AlignCenter,
    AlignRight,
    Justify,
    /// Align Text ▾: top, middle, bottom.
    AlignText,
    /// Wrap text inside the box width (turns point text into area text).
    WrapText,
}

impl TextOp {
    /// Opens a ▾ menu instead of acting at once.
    #[must_use]
    pub fn has_menu(self) -> bool {
        matches!(
            self,
            TextOp::TextStyles
                | TextOp::Font
                | TextOp::Size
                | TextOp::Spacing
                | TextOp::Color
                | TextOp::LineSpacing
                | TextOp::AlignText
                | TextOp::Case
                | TextOp::Highlight
                | TextOp::Fill
                | TextOp::Direction
                | TextOp::ReadingDirection
                | TextOp::Numbering
                | TextOp::Bullets
        )
    }

    /// A click on the main part opens the menu too. Numbering toggles on the main part, and
    /// Font Color, Highlight and Text Fill apply their last colour there; their menus stay behind
    /// the ▾.
    #[must_use]
    pub fn main_opens(self) -> bool {
        self.has_menu()
            && !matches!(
                self,
                TextOp::Bullets
                    | TextOp::Numbering
                    | TextOp::Color
                    | TextOp::Highlight
                    | TextOp::Fill
            )
    }
}

/// Editor-side actions (dialogs, views, the clipboard), run in `ribbon/mod.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiAction {
    Paste,
    /// Paste exactly as copied.
    PasteKeepSource,
    /// Paste the text of the copied objects as one plain text box.
    PasteTextOnly,
    /// Open the Paste Special window.
    PasteSpecial,
    /// Open the Focus Order window.
    FocusOrder,
    /// Open the window of the course's languages and translations.
    Translations,
    Cut,
    Copy,
    FormatPainter,
    /// Animations › Animation Painter: copy entrance, exit and emphasis onto other objects.
    AnimationPainter,
    /// Animations › One after another: start the selected timeline items in turn.
    Stagger,
    NewSlide,
    NewScene,
    /// Course Map › Start Section: make the selected slide its scene's start slide.
    StartSection,
    DuplicateSlide,
    /// Reset the current slide to its master (`slide.reset_to_master`).
    ResetSlideToMaster,
    NarrationFromText,
    /// Every narration whose words changed, made again.
    NarrationAgain,
    FindReplace,
    /// Every trigger of the course in one list.
    AllTriggers,
    SelectAll,
    AltText,
    AiInsertText,
    AiEditText,
    AiSummary,
    AiQuiz,
    AiQuestion,
    /// AI › Captions and timing: write down what a clip says, with word times.
    Transcribe,
    CaptionsFromTranscript,
    SyncToNarration,
    /// Preferences › Transcription: download, choose and remove speech models.
    SpeechModels,
    Spelling,
    FormatInspector,
    Arrange,
    Player,
    Preview,
    Publish,
    // Insert
    SlideLayer,
    Picture,
    MediaLibrary,
    /// Insert ▸ Picture ▾ Screenshot: a picture from the system's screen picker.
    Screenshot,
    Shape,
    Caption,
    Video,
    Audio,
    RecordNarration,
    RecordWebcam,
    WebObject,
    Lottie,
    /// Insert ▸ Icons: open the icon library picker.
    Icon,
    TextBox,
    /// Insert ▸ Slide Number: the slide number reference (`%Course.SlideNumber%`).
    InsertSlideNumber,
    /// Insert ▸ Slide Number ▾ "Slide number of total".
    InsertSlideNumberOfTotal,
    /// Insert ▸ Symbol: open the symbol picker.
    InsertSymbol,
    /// Insert ▸ Reference: open the variable reference picker.
    InsertReference,
    Table,
    /// Insert ▸ Chart: insert an editable data chart (Column by default).
    Chart,
    /// Insert ▸ Chart ▾: insert a chart of the given kind.
    ChartKind(coursecraft_course::ChartKind),
    Button,
    HotspotRect,
    HotspotOval,
    HotspotFreeform,
    Slider,
    Dial,
    InputText,
    InputCheckbox,
    InputRadio,
    Marker,
    /// Insert › Spotlight: link the selected objects, or pick a shape to draw.
    Spotlight,
    ScrollPanel,
    /// Insert › Components: save, place and manage reusable groups of objects.
    Components,
    /// Insert ▸ Mouse: the per-slide cursor dialog.
    MouseCursor,
    /// Insert › Slide › Convert to Custom Question.
    ConvertToQuestion,
    Trigger,
    Interaction,
    // Slides
    Question,
    ResultsSlide,
    Certificate,
    ImportPptx,
    ImportScorm,
    ImportQuestions,
    ImportDocument,
    ImportOutline,
    SlideMaster,
    /// Slides and View › Feedback Layouts: open the Feedback Layouts view.
    FeedbackLayouts,
    /// Feedback Layouts › Reset layout: the selected layout back to the built-in default.
    ResetFeedbackLayout,
    /// Feedback Layouts › Apply to existing questions (asks first).
    ApplyFeedbackLayout,
    /// Feedback Layouts › Close Feedback Layouts.
    CloseFeedbackLayouts,
    // View
    CourseMap,
    SlideView,
    ZoomFit,
    ZoomIn,
    ZoomOut,
    Zoom100,
    Rulers,
    Grid,
    Guides,
    SnapToGrid,
    SnapToGuides,
    /// Draw slide-flow arrows in the Scenes panel.
    FlowArrows,
    ShowOffSlideObjects,
    /// View › Show comments: comment pins on the canvas and marks on the
    /// timeline ruler.
    ShowComments,
    /// Show or hide a dock panel.
    Panel(crate::dock::Panel),
    /// A ↘ launcher: open a panel (Properties or a Tools panel at one of its sections)
    /// and bring it forward. Never closes it.
    PanelAt(crate::dock::Panel, Option<crate::panels::Section>),
    /// Shape Effect and Button Effects: open Properties › Object › Style with More…
    /// open, where the effects are. They write the base object, never a state.
    EffectOptions,
    ResetPanels,
    /// View › Panels › More panels ▾: its menu lists every panel as a toggle.
    MorePanels,
    ThemeLight,
    ThemeDark,
    ThemeSystem,
    // Design, Transitions, Animations
    SlideSize,
    /// The Setup group's corner button: File › Course Info.
    CourseInfo,
    /// The Theme colours window.
    Themes,
    /// Design › Slide designs: the panel of slide designs.
    SlideDesigns,
    /// Design › Fonts (the main part): the Create New Theme Fonts window.
    ThemeFonts,
    /// Design (and Slide Master) › Background › Hide Background Graphics: toggle
    /// whether the selected slide hides its master's objects.
    HideMasterGraphics,
    SlideInspector,
    AnimateInspector,
    AddMotionPath,
    // Help
    Guide,
    Shortcuts,
    /// Help › Welcome Screen.
    Welcome,
    /// Help › Tutorials: guided lessons inside the editor.
    Tutorials,
    GitHub,
    ReportProblem,
    SuggestFeature,
    CheckUpdates,
    CopySystemInfo,
    /// Help › About CourseCraft.
    About,
    /// Insert › Audio › Options…: Course Info at Cover and sound.
    CourseAudio,
    /// Video Tools / Audio Tools › Play: play or stop the selected clip in the editor.
    PlayClip,
    ConnectAgent,
    AiSettings,
    Automation,
    /// A control of a contextual tab (`ribbon/contextual.rs`).
    Context(ContextOp),
    /// A gallery's tiles (`ribbon/gallery.rs`).
    Gallery(Gallery),
    // Slide Master
    InsertMaster,
    DeleteMaster,
    RenameMaster,
    /// Slide Master › Preserve: keep the master being edited when unused masters are deleted.
    PreserveMaster,
    /// Slide Master › Insert Placeholder ▾: add a placeholder of the chosen kind to the master.
    InsertPlaceholder(coursecraft_course::PlaceholderKind),
    /// Slide Master › Title: add or remove the master's title placeholder.
    MasterTitle,
    /// Slide Master › Insert Layout: add a layout under the selected master.
    InsertLayout,
    /// Slide Master › Duplicate Layout: copy the selected layout.
    DuplicateLayout,
    /// Home and Course Map › Apply Layout ▾: its menu lists the masters and layouts; the
    /// control itself only opens the menu.
    ApplyLayout,
    /// A gallery's options: effect direction, duration, apply to all.
    Effect(EffectOp),
    /// Insert › Text › Special Text › Hyperlink…: link the selected text to a web address or a slide.
    Hyperlink,
    /// A control that opens one of the ribbon's own menus from anywhere on it. Run on its
    /// own (from command search) it opens the matching settings in Properties.
    Open(RibbonMenu),
}

/// The ribbon's own menus (`ribbon/style_menus.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RibbonMenu {
    /// Shape Fill ▾ and Button Fill ▾: the colour palette, No Fill and More options….
    Fill,
    /// Shape Outline ▾: the colour palette, No Outline, weight, dashes and More options….
    Outline,
    /// Button Border ▾.
    ButtonBorder,
    /// Quick Styles ▾: fill, outline and text colour together, from the theme.
    QuickStyles,
    /// Background Styles ▾: backgrounds from the theme for the slide or the master.
    BackgroundStyles,
    /// Question Banks ▾: a new bank, a question for a bank, a draw from a bank.
    QuestionBanks,
    /// Video Options › Play Video ▾: automatically, or when clicked or triggered.
    PlayVideo,
    /// Insert › Table ▾: the rows × columns grid.
    TableGrid,
    /// A menu with the less used controls of a group (their own entries hold the actions).
    More,
}

/// The galleries of the Design, Transitions and Animations tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gallery {
    Themes,
    Transitions,
    Entrance,
    Exit,
    /// Emphasis: a pick adds one (it never shows as selected).
    Emphasis,
    /// Table Tools › Design › Table Styles: presets in the theme colours.
    TableStyles,
    /// Spotlight Tools › Reveal: the spotlight's entrance (`SPOTLIGHT_EFFECTS`).
    SpotlightReveal,
    /// Spotlight Tools › Hide: the spotlight's exit (`SPOTLIGHT_EFFECTS`).
    SpotlightHide,
}

/// What an effect option acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// The current slide's transition.
    Transition,
    /// The selected objects' entrance animation.
    Entrance,
    /// The selected objects' exit animation.
    Exit,
}

/// The options beside a gallery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectOp {
    /// Effect Options ▾: the directions of the current effect.
    Options(Motion),
    /// The direction the effect comes from.
    From(Motion, coursecraft_course::Direction),
    /// Its duration, as a number field in seconds.
    Duration(Motion),
    /// The current slide's transition on every slide.
    TransitionToAll,
    /// Path Options ▾: the choices and checked rows of the selected object's motion path.
    PathOptions,
}

/// Which selection shows a contextual tab (contextual-tabs.md › When each one shows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    Drawing,
    Button,
    Picture,
    Video,
    Audio,
    Table,
    Chart,
    Icon,
    Spotlight,
    Question,
}

impl Context {
    /// The coloured caption over the context's tabs.
    #[must_use]
    pub fn caption(self) -> &'static str {
        match self {
            Context::Drawing => "Drawing Tools",
            Context::Button => "Button Tools",
            Context::Picture => "Picture Tools",
            Context::Video => "Video Tools",
            Context::Audio => "Audio Tools",
            Context::Table => "Table Tools",
            Context::Chart => "Chart Tools",
            Context::Icon => "Icon Tools",
            Context::Spotlight => "Spotlight Tools",
            Context::Question => "Question Tools",
        }
    }
}

/// One side of the selected object's frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameField {
    X,
    Y,
    Width,
    Height,
}

/// The controls of the contextual tabs that need the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextOp {
    /// A number field of the selected object's frame.
    Frame(FrameField),
    EditPoints,
    Crop,
    /// Replace the selected picture, video or audio with another file.
    ReplaceMedia,
    /// Clear the crop, the adjustments and go back to the picture's own size.
    ResetPicture,
    /// Brightness ▾ (preset grid and Options…).
    PictureBrightness,
    /// Contrast ▾.
    PictureContrast,
    /// Recolour ▾.
    PictureRecolor,
    /// Picture Styles ▾ (designer frames and classic mixes).
    PictureStyles,
    /// Picture Shape ▾ (the shape gallery as a mask).
    PictureShape,
    /// Picture Border ▾.
    PictureBorder,
    /// Picture Effects ▾ (shadow, glow, reflection and soft edges).
    PictureEffects,
    /// Shape Format › Change Shape ▾ (the shape gallery; keeps the shape's format).
    ChangeShape,
    /// Zoom Picture: the learner can click the picture to see it enlarged (toggle).
    PictureZoom,
    /// Save the selected picture, video or audio file to disk.
    ExportMedia,
    /// Open the Audio Editor window for the selected audio clip.
    AudioEditor,
    /// Open the Video Editor window for the selected video clip.
    VideoEditor,
    /// Video Tools › Show Video ▾ (On slide / In new window).
    VideoShowMode,
    /// Video Tools › Video Controls ▾ (None / On hover / Always).
    VideoControls,
    /// Video Tools › Volume / Audio Tools › Audio Volume (mute toggle + level menu).
    MediaVolume,
    /// Video Tools / Audio Tools › Compression ▾.
    MediaCompression,
    /// Open the Closed Captions editor for the selected audio or video clip.
    EditCaptions,
    ImportCaptions,
    /// Export closed captions as WebVTT or SRT.
    ExportCaptions,
    /// Remove closed captions from the selected audio or video clip.
    DeleteCaptions,
    TableHeaderRow,
    TableBandedRows,
    /// Shading: the last colour on the selected cell (or the whole table).
    TableShading,
    /// Borders: all edges with the pen on the selected cell (or the whole table).
    TableBorders,
    /// Cell vertical alignment.
    TableValign(coursecraft_course::VAlign),
    /// Cell Margins ▾.
    TableMargins,
    /// Height of the selected cell's row, in slide pixels.
    TableRowHeight,
    /// Width of the selected cell's column, in slide pixels.
    TableColumnWidth,
    TableDistributeRows,
    TableDistributeColumns,
    TableInsertAbove,
    TableInsertBelow,
    TableInsertLeft,
    TableInsertRight,
    TableDeleteRow,
    TableDeleteColumn,
    /// Merge the selected range of cells into one.
    TableMerge,
    TableSplit,
    /// Chart Tools › Chart Type ▾.
    ChartTypeMenu,
    /// Chart Tools › Chart Type › <kind>.
    ChartType(coursecraft_course::ChartKind),
    /// Chart Tools › Edit Data….
    ChartEditData,
    /// Chart Tools › Legend ▾.
    ChartLegendMenu,
    /// Chart Tools › Legend › <position>.
    ChartLegend(coursecraft_course::ChartLegendPosition),
    /// Chart Tools › Value Labels (toggle).
    ChartShowValues,
    /// Chart Tools › Patterns (toggle).
    ChartPatterns,
    /// Chart Tools › Number Format ▾.
    ChartNumberFormatMenu,
    /// Chart Tools › Number Format › <format>.
    ChartNumberFormat(coursecraft_course::ChartNumberFormat),
    /// Open the icon picker to swap the selected icon's glyph.
    IconChange,
    /// Open the icon picker to put an icon in the selected button.
    ButtonIconPick,
    /// Move the selected button's icon to its next position (left, right, top, only).
    ButtonIconAlign,
    /// Take the icon out of the selected button.
    ButtonIconRemove,
    /// Give the selected icons this library style.
    IconStyle(coursecraft_course::IconStyle),
    /// Give the selected icons this background shape, or none.
    IconBackground(Option<coursecraft_course::IconBackgroundShape>),
    /// Open the Question panel.
    QuestionPanel,
    QuestionShuffle,
    /// Form View (true) or Slide View (false) of the question slide.
    QuestionView(bool),
    /// Feedback ▾ (By question, By choice, None).
    QuestionFeedback,
    /// Results Slide ▾ (insert one, go to one).
    QuestionResults,
    /// Score ▾ (By question, By choice, Partial credit).
    QuestionScore,
    /// Attempts ▾ (1, 2, 3, 5, Unlimited).
    QuestionAttempts,
    /// Spotlight Tools › Link Selected: add the other selected objects (whole groups by their
    /// group id) to the selected spotlight's targets.
    SpotlightLink,
    /// Spotlight Tools › Unlink: make the spotlight standalone.
    SpotlightUnlink,
    /// Linked Objects ▾: the names of the spotlight's targets.
    SpotlightTargets,
    /// Veil Color ▾.
    SpotlightVeil,
    /// The veil's opacity, 0–100 %.
    SpotlightOpacity,
    /// Room around each hole, in slide pixels.
    SpotlightPadding,
    /// The holes' outline (linked spotlights only).
    SpotlightHole(coursecraft_course::SpotlightHole),
    /// Change Shape ▾ (standalone spotlights only).
    SpotlightShape,
    /// The Reveal (entrance) or Hide (exit) duration, in seconds.
    SpotlightDuration(Motion),
    /// The Reveal or Hide easing ▾.
    SpotlightEasing(Motion),
    /// Play the Reveal or Hide once on the canvas.
    SpotlightPreview(Motion),
}

/// A split control's ▾ menu.
#[derive(Clone, Copy)]
pub enum Menu {
    None,
    /// Entries drawn from the spec, by the same rules as controls.
    Items(&'static [Item]),
    /// A menu the editor already has, reused as is.
    Ui(UiMenu),
}

/// Menus the editor already draws elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiMenu {
    /// New Slide ▾ (`slides::show_new_slide_popup`).
    NewSlide,
    /// Apply Layout ▾ (`slides::show_apply_layout_menu`).
    ApplyLayout,
    /// Preview ▾ (this slide, selected slides, from the start).
    Preview,
    /// Arrange ▾ (the Arrange menu's commands).
    Arrange,
    /// More panels ▾: every panel by family, open ones checked.
    Panels,
    /// Design › Fonts ▾ (built-in heading and body pairs, Create New Theme Fonts…).
    ThemeFonts,
    /// Shape ▾ (the shape gallery).
    Shapes,
    /// Caption ▾ (callout shapes in the shape gallery).
    Callouts,
    /// Question ▾ (the question kinds).
    Questions,
    /// Question Tools › Feedback ▾.
    QuestionFeedback,
    /// Question Tools › Results Slide ▾.
    QuestionResults,
    /// Question Tools › Score ▾.
    QuestionScore,
    /// Question Tools › Attempts ▾.
    QuestionAttempts,
    /// Effect Options ▾ of the Transitions, Entrance or Exit gallery, built from the registries
    /// (`gallery::effect_options_menu`).
    EffectOptions(Motion),
    /// Animations › Add Motion Path ▾: path shapes and Draw Path (`motion_presets::menu`).
    MotionPresets,
    /// Animations › Path Options ▾ (`path_options::menu`).
    PathOptions,
    /// Table Tools › Shading ▾: colours and No Fill.
    TableShading,
    /// Table Tools › Borders ▾: which edges, and the pen's weight and colour.
    TableBorders,
    /// Table Tools › Cell Margins ▾: margin presets.
    TableMargins,
    /// Spotlight Tools › Linked Objects ▾: the target names.
    SpotlightTargets,
    /// Spotlight Tools › Veil Color ▾: the colour picker.
    SpotlightVeil,
    /// Spotlight Tools › Change Shape ▾: the standalone hole's shapes.
    SpotlightShapes,
    /// Spotlight Tools › Easing ▾ of the Reveal or Hide.
    SpotlightEasing(Motion),
    /// Picture Tools › Brightness ▾.
    PictureBrightness,
    /// Picture Tools › Contrast ▾.
    PictureContrast,
    /// Picture Tools › Recolour ▾.
    PictureRecolor,
    /// Picture Tools › Picture Styles ▾.
    PictureStyles,
    /// Picture Tools › Picture Shape ▾.
    PictureShape,
    /// Picture Tools › Picture Border ▾.
    PictureBorder,
    /// Picture Tools › Picture Effects ▾.
    PictureEffects,
    /// Drawing Tools and Button Tools › Shape Effects ▾.
    ShapeEffects,
    /// A menu of the ribbon's own.
    Own(RibbonMenu),
    /// Button Tools › Selection Group ▾.
    SelectionGroup,
    /// Shape Format › Change Shape ▾.
    ChangeShape,
    /// Video Tools › Show Video ▾.
    VideoShowMode,
    /// Video Tools › Video Controls ▾.
    VideoControls,
    /// Video Tools › Volume ▾ / Audio Tools › Audio Volume ▾.
    MediaVolume,
    /// Video Tools / Audio Tools › Compression ▾.
    MediaCompression,
    /// Video Tools / Audio Tools › Export Captions ▾.
    ExportCaptions,
}

const fn item(
    id: &'static str,
    label: &'static str,
    icon: Icon,
    kind: Kind,
    action: Action,
) -> Item {
    Item {
        id,
        label,
        icon,
        kind,
        action,
        help: "",
        menu: Menu::None,
    }
}

const fn split(
    id: &'static str,
    label: &'static str,
    icon: Icon,
    kind: Kind,
    action: Action,
    menu: Menu,
) -> Item {
    Item {
        id,
        label,
        icon,
        kind,
        action,
        help: "",
        menu,
    }
}

/// A ▾ control that opens one of the ribbon's own menus from anywhere on it.
const fn opens(
    id: &'static str,
    label: &'static str,
    icon: Icon,
    kind: Kind,
    menu: RibbonMenu,
) -> Item {
    split(
        id,
        label,
        icon,
        kind,
        Ui(UiAction::Open(menu)),
        Menu::Ui(UiMenu::Own(menu)),
    )
}

/// A menu with the less used controls of a group, named after what is in it.
const fn more(id: &'static str, label: &'static str, icon: Icon, entries: &'static [Item]) -> Item {
    split(
        id,
        label,
        icon,
        LargeSplit,
        Ui(UiAction::Open(RibbonMenu::More)),
        Menu::Items(entries),
    )
}

const fn helped(mut i: Item, help: &'static str) -> Item {
    i.help = help;
    i
}

use Action::{Command, NotPlanned, NotYet, Text, Ui};
use Kind::{Combo, Large, LargeSplit, Small, SmallSplit, Toggle, ToggleSplit};

// ---------------------------------------------------------------------------
// Shared groups
// ---------------------------------------------------------------------------

const PASTE_MENU: &[Item] = &[
    item(
        "paste.destination",
        "Use Destination Theme",
        Icon::Notepad,
        Small,
        Ui(UiAction::Paste),
    ),
    item(
        "paste.keep_source",
        "Keep Source Formatting",
        Icon::Notepad,
        Small,
        Ui(UiAction::PasteKeepSource),
    ),
    item(
        "paste.text_only",
        "Keep Text Only",
        Icon::TextT,
        Small,
        Ui(UiAction::PasteTextOnly),
    ),
    item(
        "paste.special",
        "Paste Special…",
        Icon::Notepad,
        Small,
        Ui(UiAction::PasteSpecial),
    ),
];

const COPY_MENU: &[Item] = &[
    item("copy.copy", "Copy", Icon::Copy, Small, Ui(UiAction::Copy)),
    item(
        "copy.duplicate",
        "Duplicate",
        Icon::Copy,
        Small,
        Command("object.duplicate"),
    ),
];

/// Player, on Home and Design.
const PLAYER: Group = Group {
    id: "player",
    label: "Player",
    launcher: None,
    items: &[helped(
        item(
            "publish.player",
            "Player",
            Icon::Monitor,
            Large,
            Ui(UiAction::Player),
        ),
        "Set up the player around the course.",
    )],
};

/// The controls fixed at the right end of the tab strip, on every tab: Preview and Publish.
pub const STRIP: Group = Group {
    id: "strip",
    label: "Publish",
    launcher: None,
    items: &[STRIP_PREVIEW, STRIP_PUBLISH],
};

/// Preview ▾, beside Publish on the tab strip.
pub const STRIP_PREVIEW: Item = helped(
    split(
        "publish.preview",
        "Preview",
        Icon::Play,
        SmallSplit,
        Ui(UiAction::Preview),
        Menu::Ui(UiMenu::Preview),
    ),
    "Play the current slide as a learner sees it.",
);

/// Publish, the primary button at the right end of the tab strip.
pub const STRIP_PUBLISH: Item = helped(
    item(
        "publish.publish",
        "Publish",
        Icon::UploadSimple,
        Small,
        Ui(UiAction::Publish),
    ),
    "Publish the course for the web or an LMS.",
);

const NEW_SLIDE: Item = helped(
    split(
        "slide.new",
        "New Slide",
        Icon::PlusSquare,
        LargeSplit,
        Ui(UiAction::NewSlide),
        Menu::Ui(UiMenu::NewSlide),
    ),
    "Add a slide after the current one.",
);

// ---------------------------------------------------------------------------
// Home (Slide variant)
// ---------------------------------------------------------------------------

const HOME_SLIDE: &[Group] = &[
    Group {
        id: "clipboard",
        label: "Clipboard",
        launcher: None,
        items: &[
            split(
                "clipboard.paste",
                "Paste",
                Icon::Notepad,
                LargeSplit,
                Ui(UiAction::Paste),
                Menu::Items(PASTE_MENU),
            ),
            item(
                "clipboard.cut",
                "Cut",
                Icon::XSquare,
                Small,
                Ui(UiAction::Cut),
            ),
            split(
                "clipboard.copy",
                "Copy",
                Icon::Copy,
                SmallSplit,
                Ui(UiAction::Copy),
                Menu::Items(COPY_MENU),
            ),
            helped(
                item(
                    "clipboard.format_painter",
                    "Format Painter",
                    Icon::PaintBrush,
                    Small,
                    Ui(UiAction::FormatPainter),
                ),
                "Copy the selected object's format. Double-click to keep it on.",
            ),
            item(
                "clipboard.select_all",
                "Select All",
                Icon::Selection,
                Small,
                Ui(UiAction::SelectAll),
            ),
        ],
    },
    Group {
        id: "slide",
        label: "Slide",
        launcher: None,
        items: &[
            NEW_SLIDE,
            split(
                "slide.apply_layout",
                "Apply Layout",
                Icon::Layout,
                SmallSplit,
                Ui(UiAction::ApplyLayout),
                Menu::Ui(UiMenu::ApplyLayout),
            ),
            item(
                "slide.focus_order",
                "Focus Order",
                Icon::ListNumbers,
                Small,
                Ui(UiAction::FocusOrder),
            ),
            item(
                "slide.duplicate",
                "Duplicate",
                Icon::Copy,
                Small,
                Ui(UiAction::DuplicateSlide),
            ),
        ],
    },
    Group {
        id: "font",
        label: "Font",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectText),
        ))),
        items: &[
            item(
                "font.text_styles",
                "Text Styles",
                Icon::TextAa,
                LargeSplit,
                Text(TextOp::TextStyles),
            ),
            // Three rows: see `row_lengths`.
            item(
                "font.family",
                "Font",
                Icon::TextT,
                Combo { width: 112.0 },
                Text(TextOp::Font),
            ),
            item(
                "font.size",
                "Font size",
                Icon::TextT,
                Combo { width: 52.0 },
                Text(TextOp::Size),
            ),
            item(
                "font.grow",
                "Grow Font",
                Icon::CaretUp,
                Toggle,
                Text(TextOp::Grow),
            ),
            item(
                "font.shrink",
                "Shrink Font",
                Icon::CaretDown,
                Toggle,
                Text(TextOp::Shrink),
            ),
            item(
                "font.clear",
                "Clear Formatting",
                Icon::X,
                Toggle,
                Text(TextOp::ClearFormatting),
            ),
            item("font.bold", "Bold", Icon::TextB, Toggle, Text(TextOp::Bold)),
            item(
                "font.italic",
                "Italic",
                Icon::TextItalic,
                Toggle,
                Text(TextOp::Italic),
            ),
            item(
                "font.underline",
                "Underline",
                Icon::TextUnderline,
                Toggle,
                Text(TextOp::Underline),
            ),
            item(
                "font.strikethrough",
                "Strikethrough",
                Icon::Minus,
                Toggle,
                Text(TextOp::Strikethrough),
            ),
            item(
                "font.shadow",
                "Text Shadow",
                Icon::TextT,
                Toggle,
                Text(TextOp::Shadow),
            ),
            item(
                "font.spacing",
                "Character Spacing",
                Icon::ArrowsOut,
                Toggle,
                Text(TextOp::Spacing),
            ),
            item(
                "font.case",
                "Change Case",
                Icon::TextAa,
                Toggle,
                Text(TextOp::Case),
            ),
            item(
                "font.color",
                "Font Colour",
                Icon::Palette,
                ToggleSplit,
                Text(TextOp::Color),
            ),
            item(
                "font.highlight",
                "Highlight",
                Icon::PaintBrush,
                ToggleSplit,
                Text(TextOp::Highlight),
            ),
            item(
                "font.fill",
                "Text Fill",
                Icon::Drop,
                ToggleSplit,
                Text(TextOp::Fill),
            ),
            helped(
                item(
                    "font.spelling",
                    "Spelling",
                    Icon::CheckSquare,
                    Toggle,
                    Ui(UiAction::Spelling),
                ),
                "Check the spelling of the whole course.",
            ),
        ],
    },
    Group {
        id: "paragraph",
        label: "Paragraph",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectText),
        ))),
        items: &[
            item(
                "paragraph.bullets",
                "Bullets",
                Icon::ListBullets,
                ToggleSplit,
                Text(TextOp::Bullets),
            ),
            item(
                "paragraph.numbering",
                "Numbering",
                Icon::ListNumbers,
                ToggleSplit,
                Text(TextOp::Numbering),
            ),
            item(
                "paragraph.indent_less",
                "Decrease Indent",
                Icon::ArrowLeft,
                Toggle,
                Text(TextOp::IndentLess),
            ),
            item(
                "paragraph.indent_more",
                "Increase Indent",
                Icon::ArrowRight,
                Toggle,
                Text(TextOp::IndentMore),
            ),
            item(
                "paragraph.line_spacing",
                "Line Spacing",
                Icon::Rows,
                Toggle,
                Text(TextOp::LineSpacing),
            ),
            item(
                "paragraph.align_left",
                "Align Left",
                Icon::TextAlignLeft,
                Toggle,
                Text(TextOp::AlignLeft),
            ),
            item(
                "paragraph.align_center",
                "Centre",
                Icon::TextAlignCenter,
                Toggle,
                Text(TextOp::AlignCenter),
            ),
            item(
                "paragraph.align_right",
                "Align Right",
                Icon::TextAlignRight,
                Toggle,
                Text(TextOp::AlignRight),
            ),
            item(
                "paragraph.justify",
                "Justify",
                Icon::List,
                Toggle,
                Text(TextOp::Justify),
            ),
            item(
                "paragraph.direction",
                "Text Direction",
                Icon::ArrowsDownUp,
                SmallSplit,
                Text(TextOp::Direction),
            ),
            item(
                "paragraph.reading_direction",
                "Reading direction",
                Icon::ArrowRight,
                SmallSplit,
                Text(TextOp::ReadingDirection),
            ),
            item(
                "paragraph.align_text",
                "Align Text",
                Icon::TextColumns,
                SmallSplit,
                Text(TextOp::AlignText),
            ),
            helped(
                item(
                    "paragraph.wrap_text",
                    "Wrap Text",
                    Icon::Article,
                    Small,
                    Text(TextOp::WrapText),
                ),
                "Wrap text inside the box width. Turning this on converts point text to a fixed-width text box.",
            ),
            helped(
                item(
                    "paragraph.find",
                    "Find / Replace",
                    Icon::MagnifyingGlass,
                    Small,
                    Ui(UiAction::FindReplace),
                ),
                "Find text in the course and replace it.",
            ),
        ],
    },
    Group {
        id: "drawing",
        label: "Drawing",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectStyle),
        ))),
        items: &[
            split(
                "drawing.arrange",
                "Arrange",
                Icon::Stack,
                LargeSplit,
                Ui(UiAction::Arrange),
                Menu::Ui(UiMenu::Arrange),
            ),
            helped(
                opens(
                    "drawing.quick_styles",
                    "Quick Styles",
                    Icon::Palette,
                    LargeSplit,
                    RibbonMenu::QuickStyles,
                ),
                "Give the selected objects a fill, an outline and a text colour from the theme.",
            ),
            helped(
                opens(
                    "drawing.fill",
                    "Shape Fill",
                    Icon::PaintBrush,
                    SmallSplit,
                    RibbonMenu::Fill,
                ),
                "Pick the colour that fills the selected objects.",
            ),
            helped(
                opens(
                    "drawing.outline",
                    "Shape Outline",
                    Icon::Square,
                    SmallSplit,
                    RibbonMenu::Outline,
                ),
                "Pick the colour, weight and dashes of the outline.",
            ),
            split(
                "drawing.effect",
                "Shape Effect",
                Icon::Sparkle,
                SmallSplit,
                SHAPE_EFFECT,
                Menu::Ui(UiMenu::ShapeEffects),
            ),
        ],
    },
    PLAYER,
];

// ---------------------------------------------------------------------------
// Home (Course Map variant)
// ---------------------------------------------------------------------------

const HOME_MAP: &[Group] = &[
    Group {
        id: "map.clipboard",
        label: "Clipboard",
        launcher: None,
        items: &[
            item(
                "map.paste",
                "Paste",
                Icon::Notepad,
                Large,
                Ui(UiAction::Paste),
            ),
            item("map.cut", "Cut", Icon::XSquare, Small, Ui(UiAction::Cut)),
            item("map.copy", "Copy", Icon::Copy, Small, Ui(UiAction::Copy)),
        ],
    },
    Group {
        id: "map.scenes",
        label: "Scenes",
        launcher: None,
        items: &[
            helped(
                item(
                    "map.new_scene",
                    "New Scene",
                    Icon::FilePlus,
                    Large,
                    Ui(UiAction::NewScene),
                ),
                "Add a scene with one slide.",
            ),
            item(
                "map.start_section",
                "Start Section",
                Icon::Flag,
                Small,
                Ui(UiAction::StartSection),
            ),
            helped(
                opens(
                    "map.question_banks",
                    "Question Banks",
                    Icon::Cards,
                    SmallSplit,
                    RibbonMenu::QuestionBanks,
                ),
                "Add a question bank, or draw questions from one.",
            ),
        ],
    },
    Group {
        id: "map.slide",
        label: "Slide",
        launcher: None,
        items: &[
            Item {
                id: "map.new_slide",
                ..NEW_SLIDE
            },
            split(
                "map.apply_layout",
                "Apply Layout",
                Icon::Layout,
                SmallSplit,
                Ui(UiAction::ApplyLayout),
                Menu::Ui(UiMenu::ApplyLayout),
            ),
            helped(
                item(
                    "map.reset",
                    "Reset",
                    Icon::ArrowCounterClockwise,
                    Small,
                    Ui(UiAction::ResetSlideToMaster),
                ),
                "Put this slide back to its master: objects sharing a master \
                 object's id get their master frame and formatting back \
                 (their content stays), and the slide's background override \
                 is cleared.",
            ),
            item(
                "map.duplicate",
                "Duplicate",
                Icon::Copy,
                Small,
                Ui(UiAction::DuplicateSlide),
            ),
            // Kept for possible future use; hidden from the UI by owner decision.
            item(
                "map.record_screen",
                "Record Screen",
                Icon::VideoCamera,
                Large,
                NotPlanned("screen recording"),
            ),
        ],
    },
    Group {
        id: "map.player",
        ..PLAYER
    },
];

// ---------------------------------------------------------------------------
// Insert
// ---------------------------------------------------------------------------

const PICTURE_MENU: &[Item] = &[
    item(
        "picture.file",
        "Picture from File…",
        Icon::Image,
        Small,
        Ui(UiAction::Picture),
    ),
    item(
        "picture.library",
        "Media Library…",
        Icon::FolderOpen,
        Small,
        Ui(UiAction::MediaLibrary),
    ),
    item(
        "picture.screenshot",
        "Screenshot",
        Icon::Monitor,
        Small,
        Ui(UiAction::Screenshot),
    ),
];

const SPECIAL_TEXT_MENU: &[Item] = &[
    helped(
        split(
            "insert.caption",
            "Caption",
            Icon::Subtitles,
            SmallSplit,
            Ui(UiAction::Caption),
            Menu::Ui(UiMenu::Callouts),
        ),
        "Pick a callout shape, then drag on the slide.",
    ),
    helped(
        item(
            "insert.slide_number",
            "Slide Number",
            Icon::ListNumbers,
            Small,
            Ui(UiAction::InsertSlideNumber),
        ),
        "Insert the slide number. It shows the number in the preview and the player.",
    ),
    helped(
        item(
            "slide_number.of_total",
            "Slide number of total",
            Icon::ListNumbers,
            Small,
            Ui(UiAction::InsertSlideNumberOfTotal),
        ),
        "Insert the slide number and the number of slides, such as 3 / 12.",
    ),
    helped(
        item(
            "insert.reference",
            "Reference",
            Icon::BracketsCurly,
            Small,
            Ui(UiAction::InsertReference),
        ),
        "Insert a variable reference. It shows the variable's value in the preview and the player.",
    ),
    helped(
        item(
            "insert.symbol",
            "Symbol",
            Icon::TextAa,
            Small,
            Ui(UiAction::InsertSymbol),
        ),
        "Insert a symbol such as a copyright sign, an arrow or a Greek letter.",
    ),
    helped(
        item(
            "insert.hyperlink",
            "Hyperlink…",
            Icon::Link,
            Small,
            Ui(UiAction::Hyperlink),
        ),
        "Link the selected text to a web address or a slide.",
    ),
];

const WEB_MENU: &[Item] = &[
    helped(
        item(
            "insert.web_object",
            "Web Object",
            Icon::Link,
            Small,
            Ui(UiAction::WebObject),
        ),
        "Embed a web page or a video from a website.",
    ),
    helped(
        item(
            "insert.lottie",
            "Animation",
            Icon::Sparkle,
            Small,
            Ui(UiAction::Lottie),
        ),
        "Insert a Lottie animation.",
    ),
];

const SLIDERS_MENU: &[Item] = &[
    item(
        "insert.slider",
        "Slider",
        Icon::SlidersHorizontal,
        Small,
        Ui(UiAction::Slider),
    ),
    item(
        "insert.dial",
        "Dial",
        Icon::Timer,
        Small,
        Ui(UiAction::Dial),
    ),
    item(
        "insert.marker",
        "Marker",
        Icon::Flag,
        Small,
        Ui(UiAction::Marker),
    ),
    helped(
        item(
            "insert.spotlight",
            "Spotlight",
            Icon::Sun,
            Small,
            Ui(UiAction::Spotlight),
        ),
        "Dim the slide around the selected objects, or draw a spotlight shape.",
    ),
    item(
        "insert.scroll_panel",
        "Scrolling Panel",
        Icon::ArrowsDownUp,
        Small,
        Ui(UiAction::ScrollPanel),
    ),
    helped(
        item(
            "insert.variables",
            "Variables",
            Icon::BracketsCurly,
            Small,
            Ui(UiAction::PanelAt(crate::dock::Panel::Variables, None)),
        ),
        "View and edit course and built-in variables.",
    ),
];

const QUESTION_MOUSE_MENU: &[Item] = &[
    helped(
        item(
            "insert.convert_question",
            "Convert to Custom Question",
            Icon::Question,
            Small,
            Ui(UiAction::ConvertToQuestion),
        ),
        "Turn this slide's own objects into a graded question.",
    ),
    helped(
        item(
            "insert.mouse",
            "Mouse",
            Icon::Cursor,
            Small,
            Ui(UiAction::MouseCursor),
        ),
        "Choose the mouse cursor for this slide: a built-in cursor or a picture.",
    ),
    item(
        "insert.camera_zoom",
        "Camera Zoom",
        Icon::MagnifyingGlassPlus,
        Small,
        NotYet("camera zoom"),
    ),
];

const VIDEO_MENU: &[Item] = &[
    item(
        "video.file",
        "Video from File…",
        Icon::FilmStrip,
        Small,
        Ui(UiAction::Video),
    ),
    item(
        "video.website",
        "Video from Website…",
        Icon::Link,
        Small,
        Ui(UiAction::WebObject),
    ),
    helped(
        item(
            "video.webcam",
            "Record Webcam…",
            Icon::VideoCamera,
            Small,
            Ui(UiAction::RecordWebcam),
        ),
        "Record video from your camera onto this slide.",
    ),
    item(
        "video.library",
        "Media Library…",
        Icon::FolderOpen,
        Small,
        Ui(UiAction::MediaLibrary),
    ),
];

const AUDIO_MENU: &[Item] = &[
    item(
        "audio.file",
        "Audio from File…",
        Icon::SpeakerHigh,
        Small,
        Ui(UiAction::Audio),
    ),
    item(
        "audio.library",
        "Media Library…",
        Icon::FolderOpen,
        Small,
        Ui(UiAction::MediaLibrary),
    ),
    item(
        "audio.record",
        "Record Mic…",
        Icon::Headphones,
        Small,
        Ui(UiAction::RecordNarration),
    ),
    item(
        "audio.tts",
        "Text-to-Speech…",
        Icon::SpeakerHigh,
        Small,
        Ui(UiAction::NarrationFromText),
    ),
    item(
        "audio.ai",
        "AI Audio",
        Icon::Sparkle,
        Small,
        NotYet("AI sound effects and music"),
    ),
    item(
        "audio.options",
        "Options…",
        Icon::Gear,
        Small,
        Ui(UiAction::CourseAudio),
    ),
];

const HOTSPOT_MENU: &[Item] = &[
    helped(
        item(
            "hotspot.rect",
            "Rectangle",
            Icon::Square,
            Small,
            Ui(UiAction::HotspotRect),
        ),
        "Draw a rectangular invisible clickable hotspot.",
    ),
    helped(
        item(
            "hotspot.oval",
            "Oval",
            Icon::Circle,
            Small,
            Ui(UiAction::HotspotOval),
        ),
        "Draw an oval invisible clickable hotspot.",
    ),
    helped(
        item(
            "hotspot.freeform",
            "Freeform",
            Icon::Path,
            Small,
            Ui(UiAction::HotspotFreeform),
        ),
        "Draw a custom polygon invisible clickable hotspot.",
    ),
];

const INPUT_MENU: &[Item] = &[
    item(
        "input.text",
        "Text Entry",
        Icon::TextT,
        Small,
        Ui(UiAction::InputText),
    ),
    item(
        "input.checkbox",
        "Checkbox",
        Icon::CheckSquare,
        Small,
        Ui(UiAction::InputCheckbox),
    ),
    item(
        "input.radio",
        "Radio Buttons",
        Icon::RadioButton,
        Small,
        Ui(UiAction::InputRadio),
    ),
];

const CHART_INSERT_MENU: &[Item] = &[
    helped(
        item(
            "insert.chart_column",
            "Column chart",
            Icon::Presentation,
            Small,
            Ui(UiAction::ChartKind(coursecraft_course::ChartKind::Column)),
        ),
        "Insert a vertical clustered column chart.",
    ),
    helped(
        item(
            "insert.chart_column_stacked",
            "Stacked column chart",
            Icon::Presentation,
            Small,
            Ui(UiAction::ChartKind(
                coursecraft_course::ChartKind::ColumnStacked,
            )),
        ),
        "Insert a vertical stacked column chart.",
    ),
    helped(
        item(
            "insert.chart_bar",
            "Bar chart",
            Icon::Presentation,
            Small,
            Ui(UiAction::ChartKind(coursecraft_course::ChartKind::Bar)),
        ),
        "Insert a horizontal clustered bar chart.",
    ),
    helped(
        item(
            "insert.chart_bar_stacked",
            "Stacked bar chart",
            Icon::Presentation,
            Small,
            Ui(UiAction::ChartKind(
                coursecraft_course::ChartKind::BarStacked,
            )),
        ),
        "Insert a horizontal stacked bar chart.",
    ),
    helped(
        item(
            "insert.chart_line",
            "Line chart",
            Icon::Presentation,
            Small,
            Ui(UiAction::ChartKind(coursecraft_course::ChartKind::Line)),
        ),
        "Insert a line chart with markers.",
    ),
    helped(
        item(
            "insert.chart_pie",
            "Pie chart",
            Icon::Presentation,
            Small,
            Ui(UiAction::ChartKind(coursecraft_course::ChartKind::Pie)),
        ),
        "Insert a pie chart showing share of a whole.",
    ),
    helped(
        item(
            "insert.chart_doughnut",
            "Doughnut chart",
            Icon::Presentation,
            Small,
            Ui(UiAction::ChartKind(coursecraft_course::ChartKind::Doughnut)),
        ),
        "Insert a doughnut chart showing share of a whole.",
    ),
];

// The everyday controls are in view; the rest are in a named menu of their group.
const INSERT: &[Group] = &[
    Group {
        id: "insert.text",
        label: "Text",
        launcher: None,
        items: &[
            helped(
                item(
                    "insert.text_box",
                    "Text Box",
                    Icon::TextT,
                    Large,
                    Ui(UiAction::TextBox),
                ),
                "Click on the slide to add a single-line label, or drag to draw a fixed-width text box.",
            ),
            helped(
                split(
                    "insert.table",
                    "Table",
                    Icon::Rows,
                    LargeSplit,
                    Ui(UiAction::Table),
                    Menu::Ui(UiMenu::Own(RibbonMenu::TableGrid)),
                ),
                "Pick how many rows and columns the table has.",
            ),
            helped(
                split(
                    "insert.chart",
                    "Chart",
                    Icon::Presentation,
                    LargeSplit,
                    Ui(UiAction::Chart),
                    Menu::Items(CHART_INSERT_MENU),
                ),
                "Insert an editable data chart onto the slide.",
            ),
            more(
                "insert.more_text",
                "Special Text",
                Icon::BracketsCurly,
                SPECIAL_TEXT_MENU,
            ),
        ],
    },
    Group {
        id: "insert.media",
        label: "Media",
        launcher: None,
        items: &[
            helped(
                split(
                    "insert.picture",
                    "Picture",
                    Icon::Image,
                    LargeSplit,
                    Ui(UiAction::Picture),
                    Menu::Items(PICTURE_MENU),
                ),
                "Insert a picture from a file.",
            ),
            helped(
                split(
                    "insert.shape",
                    "Shape",
                    Icon::Shapes,
                    LargeSplit,
                    Ui(UiAction::Shape),
                    Menu::Ui(UiMenu::Shapes),
                ),
                "Pick a shape, then drag on the slide.",
            ),
            helped(
                item(
                    "insert.icons",
                    "Icons",
                    Icon::House,
                    Large,
                    Ui(UiAction::Icon),
                ),
                "Insert a vector icon from the Material Design icon library.",
            ),
            split(
                "insert.audio",
                "Audio",
                Icon::SpeakerHigh,
                LargeSplit,
                Ui(UiAction::Audio),
                Menu::Items(AUDIO_MENU),
            ),
            split(
                "insert.video",
                "Video",
                Icon::FilmStrip,
                LargeSplit,
                Ui(UiAction::Video),
                Menu::Items(VIDEO_MENU),
            ),
            // Kept for possible future use; hidden from the UI by owner decision.
            item(
                "insert.image_360",
                "360° Image",
                Icon::Circle,
                Large,
                NotPlanned("360° images"),
            ),
            more(
                "insert.more_media",
                "Web & Animation",
                Icon::Sparkle,
                WEB_MENU,
            ),
        ],
    },
    Group {
        id: "insert.library",
        label: "Library",
        launcher: None,
        items: &[
            // Kept for possible future use; hidden from the UI by owner decision.
            item(
                "insert.characters",
                "Characters",
                Icon::Robot,
                Large,
                NotPlanned("characters"),
            ),
            // Kept for possible future use; hidden from the UI by owner decision.
            item(
                "insert.photos",
                "Photos",
                Icon::Image,
                Large,
                NotPlanned("a stock asset library"),
            ),
            // Kept for possible future use; hidden from the UI by owner decision.
            item(
                "insert.illustrations",
                "Illustrations",
                Icon::Palette,
                Small,
                NotPlanned("a stock asset library"),
            ),
            // Kept for possible future use; hidden from the UI by owner decision.
            item(
                "insert.videos",
                "Videos",
                Icon::FilmStrip,
                Small,
                NotPlanned("a stock asset library"),
            ),
        ],
    },
    Group {
        id: "insert.interactive",
        label: "Interactive Objects",
        launcher: Some(Ui(UiAction::PanelAt(crate::dock::Panel::Triggers, None))),
        items: &[
            helped(
                item(
                    "insert.button",
                    "Button",
                    Icon::CursorClick,
                    Large,
                    Ui(UiAction::Button),
                ),
                "Drag on the slide to place a button.",
            ),
            split(
                "insert.input",
                "Input",
                Icon::TextColumns,
                LargeSplit,
                Ui(UiAction::InputText),
                Menu::Items(INPUT_MENU),
            ),
            helped(
                split(
                    "insert.hotspot",
                    "Hotspot",
                    Icon::Target,
                    LargeSplit,
                    Ui(UiAction::HotspotRect),
                    Menu::Items(HOTSPOT_MENU),
                ),
                "Draw an invisible clickable area on the slide.",
            ),
            helped(
                item(
                    "insert.interaction",
                    "Interaction",
                    Icon::SquaresFour,
                    Large,
                    Ui(UiAction::Interaction),
                ),
                "Tabs, accordions, flip cards and more, built from layers and triggers.",
            ),
            helped(
                item(
                    "insert.components",
                    "Components",
                    Icon::Shapes,
                    Large,
                    Ui(UiAction::Components),
                ),
                "Save the selected objects to use again, and place copies that follow the \
                 original.",
            ),
            helped(
                item(
                    "insert.trigger",
                    "Trigger",
                    Icon::Lightning,
                    Large,
                    Ui(UiAction::Trigger),
                ),
                "Add a trigger to the selected object or the slide.",
            ),
            more(
                "insert.more_interactive",
                "Sliders & Markers",
                Icon::SlidersHorizontal,
                SLIDERS_MENU,
            ),
        ],
    },
    Group {
        id: "insert.slide",
        label: "Slide",
        launcher: None,
        items: &[
            helped(
                item(
                    "insert.slide_layer",
                    "Slide Layer",
                    Icon::Stack,
                    Large,
                    Ui(UiAction::SlideLayer),
                ),
                "Add a layer to the current slide.",
            ),
            more(
                "insert.more_slide",
                "Question & Mouse",
                Icon::Cursor,
                QUESTION_MOUSE_MENU,
            ),
        ],
    },
];

// ---------------------------------------------------------------------------
// Slides
// ---------------------------------------------------------------------------

const IMPORT_MENU: &[Item] = &[
    item(
        "import.pptx",
        "PowerPoint…",
        Icon::MicrosoftPowerpointLogo,
        Small,
        Ui(UiAction::ImportPptx),
    ),
    item(
        "import.scorm",
        "SCORM Package…",
        Icon::FilePlus,
        Small,
        Ui(UiAction::ImportScorm),
    ),
    item(
        "import.questions",
        "Questions from CSV…",
        Icon::ListChecks,
        Small,
        Ui(UiAction::ImportQuestions),
    ),
    item(
        "import.document",
        "Course from Document…",
        Icon::Article,
        Small,
        Ui(UiAction::ImportDocument),
    ),
    item(
        "import.outline",
        "Slides from Outline…",
        Icon::ListBullets,
        Small,
        Ui(UiAction::ImportOutline),
    ),
];

const SLIDES: &[Group] = &[
    Group {
        id: "slides.slide",
        label: "Slide",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::SlideGeneral),
        ))),
        items: &[
            Item {
                id: "slides.new_slide",
                ..NEW_SLIDE
            },
            split(
                "slides.import",
                "Import",
                Icon::FilePlus,
                LargeSplit,
                Ui(UiAction::ImportPptx),
                Menu::Items(IMPORT_MENU),
            ),
            item(
                "slides.duplicate",
                "Duplicate",
                Icon::Copy,
                Small,
                Ui(UiAction::DuplicateSlide),
            ),
        ],
    },
    Group {
        id: "slides.scene",
        label: "Scene",
        launcher: None,
        items: &[helped(
            item(
                "slides.new_scene",
                "New Scene",
                Icon::PlusSquare,
                Large,
                Ui(UiAction::NewScene),
            ),
            "Add a scene that starts with one slide.",
        )],
    },
    Group {
        id: "slides.questions",
        label: "Questions",
        launcher: Some(Ui(UiAction::PanelAt(crate::dock::Panel::Question, None))),
        items: &[
            helped(
                split(
                    "slides.question",
                    "Question",
                    Icon::Question,
                    LargeSplit,
                    Ui(UiAction::Question),
                    Menu::Ui(UiMenu::Questions),
                ),
                "Add a question slide: pick the kind.",
            ),
            helped(
                opens(
                    "slides.banks",
                    "Question Banks",
                    Icon::Cards,
                    LargeSplit,
                    RibbonMenu::QuestionBanks,
                ),
                "Add a question bank, or draw questions from one.",
            ),
            item(
                "slides.results",
                "Results Slide",
                Icon::Trophy,
                Large,
                Ui(UiAction::ResultsSlide),
            ),
            item(
                "slides.certificate",
                "Certificate",
                Icon::GraduationCap,
                Large,
                Ui(UiAction::Certificate),
            ),
        ],
    },
    Group {
        id: "slides.masters",
        label: "Masters",
        launcher: None,
        items: &[
            item(
                "slides.slide_master",
                "Slide Master",
                Icon::Layout,
                Large,
                Ui(UiAction::SlideMaster),
            ),
            item(
                "slides.feedback_layouts",
                "Feedback Layouts",
                Icon::Layout,
                Large,
                Ui(UiAction::FeedbackLayouts),
            ),
        ],
    },
    Group {
        id: "slides.languages",
        label: "Languages and Captions",
        launcher: None,
        items: &[
            // Its icon is a painted globe (`icon_painter`): the icon font has none.
            helped(
                item(
                    "slides.translations",
                    "Translations",
                    Icon::BookOpen,
                    Large,
                    Ui(UiAction::Translations),
                ),
                "The course's languages and translation files.",
            ),
            item(
                "slides.captions",
                "Captions",
                Icon::Subtitles,
                Large,
                NotYet("the Captions window"),
            ),
        ],
    },
];

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

const VIEW: &[Group] = &[
    Group {
        id: "view.views",
        label: "Views",
        launcher: None,
        items: &[
            helped(
                item(
                    "view.course_map",
                    "Course Map",
                    Icon::SquaresFour,
                    Large,
                    Ui(UiAction::CourseMap),
                ),
                "Every scene and slide, with how they link.",
            ),
            item(
                "view.slide",
                "Slide",
                Icon::Presentation,
                Large,
                Ui(UiAction::SlideView),
            ),
            item(
                "view.slide_master",
                "Slide Master",
                Icon::Layout,
                Large,
                Ui(UiAction::SlideMaster),
            ),
            item(
                "view.feedback_layouts",
                "Feedback Layouts",
                Icon::Layout,
                Large,
                Ui(UiAction::FeedbackLayouts),
            ),
        ],
    },
    Group {
        id: "view.zoom",
        label: "Zoom",
        launcher: None,
        items: &[
            item(
                "view.fit",
                "Fit in Window",
                Icon::CornersIn,
                Large,
                Ui(UiAction::ZoomFit),
            ),
            item(
                "view.zoom_in",
                "Zoom In",
                Icon::MagnifyingGlassPlus,
                Small,
                Ui(UiAction::ZoomIn),
            ),
            item(
                "view.zoom_out",
                "Zoom Out",
                Icon::MagnifyingGlassMinus,
                Small,
                Ui(UiAction::ZoomOut),
            ),
            item(
                "view.zoom_100",
                "100%",
                Icon::MagnifyingGlass,
                Small,
                Ui(UiAction::Zoom100),
            ),
        ],
    },
    Group {
        id: "view.show",
        label: "Show",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::GridGuides,
            Some(crate::panels::Section::Grid),
        ))),
        items: &[
            item(
                "view.rulers",
                "Rulers",
                Icon::Rows,
                Small,
                Ui(UiAction::Rulers),
            ),
            item(
                "view.grid",
                "Grid",
                Icon::SquaresFour,
                Small,
                Ui(UiAction::Grid),
            ),
            item(
                "view.guides",
                "Guides",
                Icon::Plus,
                Small,
                Ui(UiAction::Guides),
            ),
            item(
                "view.snap_grid",
                "Snap to Grid",
                Icon::Selection,
                Small,
                Ui(UiAction::SnapToGrid),
            ),
            item(
                "view.snap_guides",
                "Snap to Guides",
                Icon::SelectionPlus,
                Small,
                Ui(UiAction::SnapToGuides),
            ),
            item(
                "view.flow_arrows",
                "Flow arrows",
                Icon::ArrowRight,
                Small,
                Ui(UiAction::FlowArrows),
            ),
            item(
                "view.show_off_slide_objects",
                "Show objects off the slide",
                Icon::Selection,
                Small,
                Ui(UiAction::ShowOffSlideObjects),
            ),
            helped(
                item(
                    "view.show_comments",
                    "Show comments",
                    Icon::Notepad,
                    Small,
                    Ui(UiAction::ShowComments),
                ),
                "Numbered comment pins on the slide and marks on the timeline ruler. On by default when the course has open comments.",
            ),
        ],
    },
    Group {
        id: "view.panels",
        label: "Panels",
        launcher: None,
        items: &[
            item(
                "view.panel_slides",
                "Slides",
                Icon::SidebarSimple,
                Small,
                Ui(UiAction::Panel(crate::dock::Panel::Slides)),
            ),
            item(
                "view.panel_timeline",
                "Timeline",
                Icon::Clock,
                Small,
                Ui(UiAction::Panel(crate::dock::Panel::Timeline)),
            ),
            item(
                "view.panel_properties",
                "Properties",
                Icon::SlidersHorizontal,
                Small,
                Ui(UiAction::Panel(crate::dock::Panel::Properties)),
            ),
            helped(
                item(
                    "view.panel_comments",
                    "Comments",
                    Icon::Notepad,
                    Small,
                    Ui(UiAction::Panel(crate::dock::Panel::Comments)),
                ),
                "Review comments pinned on slides, grouped by slide.",
            ),
            helped(
                item(
                    "view.panel_phone",
                    "Phone view",
                    Icon::FrameCorners,
                    Small,
                    Ui(UiAction::Panel(crate::dock::Panel::Phone)),
                ),
                "The current slide as a phone shows it, beside the slide.",
            ),
            helped(
                item(
                    "view.panel_text",
                    "Text",
                    Icon::TextT,
                    Small,
                    Ui(UiAction::PanelAt(
                        crate::dock::Panel::Properties,
                        Some(crate::panels::Section::ObjectText),
                    )),
                ),
                "Every text setting: font, paragraph, text box, in Properties › Object › Text. Opens by itself when you edit text.",
            ),
            helped(
                item(
                    "view.all_triggers",
                    "All triggers",
                    Icon::ListChecks,
                    Small,
                    Ui(UiAction::AllTriggers),
                ),
                "Every trigger of the course in one list: find, open, turn off or delete many at once.",
            ),
            helped(
                split(
                    "view.more_panels",
                    "More panels",
                    Icon::SidebarSimple,
                    SmallSplit,
                    Ui(UiAction::MorePanels),
                    Menu::Ui(UiMenu::Panels),
                ),
                "Every panel, grouped by kind. Tick one to show it, untick to hide it.",
            ),
            helped(
                item(
                    "view.reset_panels",
                    "Reset Panels",
                    Icon::ArrowCounterClockwise,
                    Small,
                    Ui(UiAction::ResetPanels),
                ),
                "Put every panel back where it starts.",
            ),
        ],
    },
    Group {
        id: "view.theme",
        label: "Theme",
        launcher: None,
        items: &[
            item(
                "view.light",
                "Light",
                Icon::Sun,
                Small,
                Ui(UiAction::ThemeLight),
            ),
            item(
                "view.dark",
                "Dark",
                Icon::Moon,
                Small,
                Ui(UiAction::ThemeDark),
            ),
            item(
                "view.system",
                "Match System",
                Icon::Monitor,
                Small,
                Ui(UiAction::ThemeSystem),
            ),
        ],
    },
];

// ---------------------------------------------------------------------------
// Design
// ---------------------------------------------------------------------------

const DESIGN: &[Group] = &[
    Group {
        id: "design.setup",
        label: "Setup",
        launcher: Some(Ui(UiAction::CourseInfo)),
        items: &[helped(
            item(
                "design.slide_size",
                "Slide Size",
                Icon::FrameCorners,
                Large,
                Ui(UiAction::SlideSize),
            ),
            "Change the size of every slide.",
        )],
    },
    Group {
        id: "design.themes",
        label: "Themes",
        launcher: Some(Ui(UiAction::Themes)),
        items: &[helped(
            item(
                "design.themes",
                "Themes",
                Icon::Palette,
                Kind::Gallery { tiles: 5 },
                Ui(UiAction::Gallery(Gallery::Themes)),
            ),
            "Pick a theme: colours for the whole course.",
        )],
    },
    Group {
        id: "design.designs",
        label: "Slide designs",
        launcher: None,
        items: &[helped(
            item(
                "design.slide_designs",
                "Slide designs",
                Icon::Layout,
                Large,
                Ui(UiAction::SlideDesigns),
            ),
            "Give the selected slides a design, keeping their content.",
        )],
    },
    Group {
        id: "design.options",
        label: "Theme Options",
        launcher: Some(Ui(UiAction::Themes)),
        items: &[
            item(
                "design.colors",
                "Colours",
                Icon::Drop,
                Small,
                Ui(UiAction::Themes),
            ),
            split(
                "design.fonts",
                "Fonts",
                Icon::TextAa,
                SmallSplit,
                Ui(UiAction::ThemeFonts),
                Menu::Ui(UiMenu::ThemeFonts),
            ),
        ],
    },
    Group {
        id: "design.background",
        label: "Background",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::SlideBackground),
        ))),
        items: &[
            helped(
                opens(
                    "design.background_styles",
                    "Background Styles",
                    Icon::Image,
                    SmallSplit,
                    RibbonMenu::BackgroundStyles,
                ),
                "Pick a background from the theme colours.",
            ),
            item(
                "design.hide_background",
                "Hide Background Graphics",
                Icon::EyeSlash,
                Small,
                Ui(UiAction::HideMasterGraphics),
            ),
        ],
    },
    PLAYER,
];

// ---------------------------------------------------------------------------
// Transitions
// ---------------------------------------------------------------------------

const TRANSITIONS: &[Group] = &[
    Group {
        id: "transitions.to_this_slide",
        label: "Transition to This Slide",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::Transition),
        ))),
        items: &[
            helped(
                item(
                    "transitions.pick",
                    "Transitions",
                    Icon::FilmStrip,
                    Kind::Gallery { tiles: 10 },
                    Ui(UiAction::Gallery(Gallery::Transitions)),
                ),
                "How this slide comes in.",
            ),
            split(
                "transitions.options",
                "Effect Options",
                Icon::SlidersHorizontal,
                LargeSplit,
                Ui(UiAction::Effect(EffectOp::Options(Motion::Transition))),
                Menu::Ui(UiMenu::EffectOptions(Motion::Transition)),
            ),
        ],
    },
    Group {
        id: "transitions.timing",
        label: "Timing",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::Transition),
        ))),
        items: &[
            item(
                "transitions.duration",
                "Duration",
                Icon::Timer,
                Kind::Number { width: 64.0 },
                Ui(UiAction::Effect(EffectOp::Duration(Motion::Transition))),
            ),
            helped(
                item(
                    "transitions.apply_all",
                    "Apply To All",
                    Icon::Stack,
                    Small,
                    Ui(UiAction::Effect(EffectOp::TransitionToAll)),
                ),
                "Give every slide this slide's transition.",
            ),
        ],
    },
];

// ---------------------------------------------------------------------------
// Animations
// ---------------------------------------------------------------------------

const ANIMATIONS: &[Group] = &[
    Group {
        id: "animations.advanced",
        label: "Advanced",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::AnimEntrance),
        ))),
        items: &[item(
            "animations.painter",
            "Animation Painter",
            Icon::PaintBrush,
            Large,
            Ui(UiAction::AnimationPainter),
        )],
    },
    Group {
        id: "animations.timing",
        label: "Timing",
        launcher: None,
        items: &[helped(
            item(
                "animations.stagger",
                "One after another…",
                Icon::ListNumbers,
                Large,
                Ui(UiAction::Stagger),
            ),
            "Start the selected objects one after another, with a gap between them.",
        )],
    },
    Group {
        id: "animations.entrance",
        label: "Entrance Animations",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::AnimEntrance),
        ))),
        items: &[
            helped(
                item(
                    "animations.entrance",
                    "Entrance",
                    Icon::ArrowRight,
                    Kind::Gallery { tiles: 4 },
                    Ui(UiAction::Gallery(Gallery::Entrance)),
                ),
                "How the selected objects come in.",
            ),
            split(
                "animations.entrance_options",
                "Effect Options",
                Icon::SlidersHorizontal,
                SmallSplit,
                Ui(UiAction::Effect(EffectOp::Options(Motion::Entrance))),
                Menu::Ui(UiMenu::EffectOptions(Motion::Entrance)),
            ),
            item(
                "animations.entrance_duration",
                "Duration",
                Icon::Timer,
                Kind::Number { width: 56.0 },
                Ui(UiAction::Effect(EffectOp::Duration(Motion::Entrance))),
            ),
        ],
    },
    Group {
        id: "animations.exit",
        label: "Exit Animations",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::AnimExit),
        ))),
        items: &[
            helped(
                item(
                    "animations.exit",
                    "Exit",
                    Icon::ArrowLeft,
                    Kind::Gallery { tiles: 4 },
                    Ui(UiAction::Gallery(Gallery::Exit)),
                ),
                "How the selected objects go out.",
            ),
            split(
                "animations.exit_options",
                "Effect Options",
                Icon::SlidersHorizontal,
                SmallSplit,
                Ui(UiAction::Effect(EffectOp::Options(Motion::Exit))),
                Menu::Ui(UiMenu::EffectOptions(Motion::Exit)),
            ),
            item(
                "animations.exit_duration",
                "Duration",
                Icon::Timer,
                Kind::Number { width: 56.0 },
                Ui(UiAction::Effect(EffectOp::Duration(Motion::Exit))),
            ),
        ],
    },
    Group {
        id: "animations.emphasis",
        label: "Emphasis Animations",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::AnimEmphasis),
        ))),
        items: &[helped(
            item(
                "animations.emphasis",
                "Add Emphasis Animation",
                Icon::Sparkle,
                Kind::Gallery { tiles: 4 },
                Ui(UiAction::Gallery(Gallery::Emphasis)),
            ),
            "Add an emphasis to the selected objects, at the playhead.",
        )],
    },
    Group {
        id: "animations.motion",
        label: "Motion Paths",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::AnimMotionPaths),
        ))),
        items: &[
            helped(
                split(
                    "animations.motion_path",
                    "Add Motion Path",
                    Icon::Path,
                    LargeSplit,
                    Ui(UiAction::AddMotionPath),
                    Menu::Ui(UiMenu::MotionPresets),
                ),
                "Move the selected object along a path. The arrow lists shapes and Draw Path.",
            ),
            helped(
                split(
                    "animations.path_options",
                    "Path Options",
                    Icon::SlidersHorizontal,
                    LargeSplit,
                    Ui(UiAction::Effect(EffectOp::PathOptions)),
                    Menu::Ui(UiMenu::PathOptions),
                ),
                "When the object's motion path starts, where it is, and how the object travels along it.",
            ),
        ],
    },
    Group {
        id: "animations.size",
        label: "Size and Position",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectSize),
        ))),
        items: &[item(
            "animations.size_position",
            "Size and Position",
            Icon::CornersOut,
            Large,
            Ui(UiAction::PanelAt(
                crate::dock::Panel::Properties,
                Some(crate::panels::Section::ObjectSize),
            )),
        )],
    },
];

// ---------------------------------------------------------------------------
// Help
// ---------------------------------------------------------------------------

const AI: &[Group] = &[
    Group {
        id: "ai.write",
        label: "Write",
        launcher: None,
        items: &[
            item(
                "ai.insert_text",
                "Insert Text",
                Icon::Sparkle,
                Large,
                Ui(UiAction::AiInsertText),
            ),
            item(
                "ai.edit_text",
                "Edit Text",
                Icon::PencilSimple,
                Large,
                Ui(UiAction::AiEditText),
            ),
            item(
                "ai.summary",
                "Summary",
                Icon::Article,
                Large,
                Ui(UiAction::AiSummary),
            ),
            helped(
                item(
                    "ai.alt_text",
                    "Suggest Alt Text",
                    Icon::Eye,
                    Large,
                    Ui(UiAction::AltText),
                ),
                "Describe the course's pictures for screen readers.",
            ),
        ],
    },
    Group {
        id: "ai.media",
        label: "Media",
        launcher: None,
        items: &[
            item(
                "ai.insert_image",
                "Insert Image",
                Icon::Image,
                Large,
                NotYet("AI media generation"),
            ),
            split(
                "ai.insert_audio",
                "Insert Audio",
                Icon::SpeakerHigh,
                LargeSplit,
                Ui(UiAction::NarrationFromText),
                Menu::Items(&[
                    item(
                        "ai.audio.narration",
                        "Narration from Text…",
                        Icon::SpeakerHigh,
                        Small,
                        Ui(UiAction::NarrationFromText),
                    ),
                    item(
                        "ai.audio.narration_again",
                        "Make Narration Again…",
                        Icon::ArrowClockwise,
                        Small,
                        Ui(UiAction::NarrationAgain),
                    ),
                    item(
                        "ai.audio.effect",
                        "Sound Effect",
                        Icon::SpeakerHigh,
                        Small,
                        NotYet("AI media generation"),
                    ),
                    item(
                        "ai.audio.music",
                        "Music",
                        Icon::SpeakerHigh,
                        Small,
                        NotYet("AI media generation"),
                    ),
                ]),
            ),
        ],
    },
    Group {
        id: "ai.captions",
        label: "Captions and Timing",
        launcher: None,
        items: &[
            item(
                "ai.transcribe",
                "Transcribe",
                Icon::Subtitles,
                Large,
                Ui(UiAction::Transcribe),
            ),
            item(
                "ai.captions_from_transcript",
                "Captions from Transcript…",
                Icon::Subtitles,
                Small,
                Ui(UiAction::CaptionsFromTranscript),
            ),
            item(
                "ai.sync_narration",
                "Sync to Narration…",
                Icon::SpeakerHigh,
                Small,
                Ui(UiAction::SyncToNarration),
            ),
            item(
                "ai.speech_models",
                "Speech Models…",
                Icon::Gear,
                Small,
                Ui(UiAction::SpeechModels),
            ),
        ],
    },
    Group {
        id: "ai.assess",
        label: "Assess",
        launcher: None,
        items: &[
            item(
                "ai.quiz",
                "Quiz",
                Icon::ListChecks,
                Large,
                Ui(UiAction::AiQuiz),
            ),
            item(
                "ai.question",
                "Question",
                Icon::Question,
                Large,
                Ui(UiAction::AiQuestion),
            ),
        ],
    },
    Group {
        id: "ai.agents",
        label: "Agents",
        launcher: None,
        items: &[
            item(
                "ai.panel",
                "AI Panel",
                Icon::Sparkle,
                Small,
                Ui(UiAction::PanelAt(
                    crate::dock::Panel::Ai,
                    Some(crate::panels::Section::AiChat),
                )),
            ),
            item(
                "ai.connect_agent",
                "Connect an AI Agent…",
                Icon::Robot,
                Small,
                Ui(UiAction::ConnectAgent),
            ),
            item(
                "ai.settings",
                "AI Settings…",
                Icon::Gear,
                Small,
                Ui(UiAction::AiSettings),
            ),
            item(
                "ai.automation",
                "Allow Automation",
                Icon::Lock,
                Small,
                Ui(UiAction::Automation),
            ),
        ],
    },
];

const HELP: &[Group] = &[
    Group {
        id: "help.help",
        label: "Help",
        launcher: None,
        items: &[
            item(
                "help.guide",
                "Guide",
                Icon::BookOpen,
                Large,
                Ui(UiAction::Guide),
            ),
            item(
                "help.shortcuts",
                "Keyboard Shortcuts",
                Icon::Keyboard,
                Large,
                Ui(UiAction::Shortcuts),
            ),
            item(
                "help.tutorials",
                "Tutorials",
                Icon::GraduationCap,
                Large,
                Ui(UiAction::Tutorials),
            ),
            item(
                "help.welcome",
                "Welcome Screen",
                Icon::House,
                Large,
                Ui(UiAction::Welcome),
            ),
        ],
    },
    Group {
        id: "help.community",
        label: "Community",
        launcher: None,
        items: &[
            item(
                "help.github",
                "CourseCraft on GitHub",
                Icon::ArrowSquareOut,
                Small,
                Ui(UiAction::GitHub),
            ),
            item(
                "help.report",
                "Report a Problem…",
                Icon::Warning,
                Small,
                Ui(UiAction::ReportProblem),
            ),
            item(
                "help.suggest",
                "Suggest a Feature…",
                Icon::Lightning,
                Small,
                Ui(UiAction::SuggestFeature),
            ),
        ],
    },
    Group {
        id: "help.updates",
        label: "Updates",
        launcher: None,
        items: &[item(
            "help.check_updates",
            "Check for Updates",
            Icon::ArrowClockwise,
            Large,
            Ui(UiAction::CheckUpdates),
        )],
    },
    Group {
        id: "help.about",
        label: "About",
        launcher: None,
        items: &[
            item(
                "help.system_info",
                "Copy System Info",
                Icon::Info,
                Large,
                Ui(UiAction::CopySystemInfo),
            ),
            item(
                "help.about",
                "About CourseCraft",
                Icon::Info,
                Large,
                Ui(UiAction::About),
            ),
        ],
    },
];

// ---------------------------------------------------------------------------
// Contextual tabs (contextual-tabs.md)
// ---------------------------------------------------------------------------

const fn ctx(op: ContextOp) -> Action {
    Ui(UiAction::Context(op))
}

const fn number(id: &'static str, label: &'static str, field: FrameField) -> Item {
    item(
        id,
        label,
        Icon::FrameCorners,
        Kind::Number { width: 64.0 },
        ctx(ContextOp::Frame(field)),
    )
}

const ARRANGE_AND_ALIGN: Group = Group {
    id: "ctx_arrange",
    label: "Arrange and Align",
    launcher: None,
    items: &[
        helped(
            split(
                "ctx.arrange",
                "Arrange",
                Icon::Stack,
                LargeSplit,
                Ui(UiAction::Arrange),
                Menu::Ui(UiMenu::Arrange),
            ),
            "Order, align and distribute the selected objects.",
        ),
        item(
            "ctx.group",
            "Group",
            Icon::SquaresFour,
            Small,
            Command("object.group"),
        ),
        item(
            "ctx.ungroup",
            "Ungroup",
            Icon::SquaresFour,
            Small,
            Command("object.ungroup"),
        ),
        item(
            "ctx.regroup",
            "Regroup",
            Icon::SquaresFour,
            Small,
            Command("object.regroup"),
        ),
        helped(
            item(
                "ctx.group_button",
                "Make button from group",
                Icon::CursorClick,
                Small,
                Command("group.set_interactive"),
            ),
            "Share button states and triggers across every object in the selected group.",
        ),
        item(
            "ctx.rotate",
            "Rotate",
            Icon::ArrowClockwise,
            Small,
            Ui(UiAction::PanelAt(
                crate::dock::Panel::Properties,
                Some(crate::panels::Section::ObjectSize),
            )),
        ),
    ],
};

const SIZE_AND_POSITION: Group = Group {
    id: "ctx_size",
    label: "Size and Position",
    launcher: Some(Ui(UiAction::PanelAt(
        crate::dock::Panel::Properties,
        Some(crate::panels::Section::ObjectSize),
    ))),
    items: &[
        number("ctx.x", "X", FrameField::X),
        number("ctx.y", "Y", FrameField::Y),
        number("ctx.width", "Width", FrameField::Width),
        number("ctx.height", "Height", FrameField::Height),
    ],
};

const SHAPE_STYLE_LAUNCHER: Option<Action> = Some(Ui(UiAction::PanelAt(
    crate::dock::Panel::Properties,
    Some(crate::panels::Section::ObjectStyle),
)));

const SHAPE_EFFECT: Action = Ui(UiAction::EffectOptions);

const DRAWING_FORMAT: &[Group] = &[
    Group {
        id: "insert_shapes",
        label: "Insert Shapes",
        launcher: None,
        items: &[
            helped(
                split(
                    "drawing_fmt.shapes",
                    "Shapes",
                    Icon::Shapes,
                    LargeSplit,
                    Ui(UiAction::Shape),
                    Menu::Ui(UiMenu::Shapes),
                ),
                "Draw a shape on the slide.",
            ),
            helped(
                split(
                    "drawing_fmt.change_shape",
                    "Change Shape",
                    Icon::Shapes,
                    SmallSplit,
                    ctx(ContextOp::ChangeShape),
                    Menu::Ui(UiMenu::ChangeShape),
                ),
                "Give the selected shape another geometry; fill, outline, effects and text stay.",
            ),
            helped(
                item(
                    "drawing_fmt.edit_points",
                    "Edit Points",
                    Icon::Path,
                    Small,
                    ctx(ContextOp::EditPoints),
                ),
                "Move the points of the selected freeform.",
            ),
            item(
                "drawing_fmt.text_box",
                "Text Box",
                Icon::TextT,
                Small,
                Ui(UiAction::TextBox),
            ),
        ],
    },
    Group {
        id: "shape_styles",
        label: "Shape Styles",
        launcher: SHAPE_STYLE_LAUNCHER,
        items: &[
            helped(
                opens(
                    "drawing_fmt.styles",
                    "Quick Styles",
                    Icon::Palette,
                    LargeSplit,
                    RibbonMenu::QuickStyles,
                ),
                "Give the selected objects a fill, an outline and a text colour from the theme.",
            ),
            helped(
                opens(
                    "drawing_fmt.fill",
                    "Shape Fill",
                    Icon::PaintBrush,
                    SmallSplit,
                    RibbonMenu::Fill,
                ),
                "Pick the colour that fills the selected objects.",
            ),
            helped(
                opens(
                    "drawing_fmt.outline",
                    "Shape Outline",
                    Icon::Square,
                    SmallSplit,
                    RibbonMenu::Outline,
                ),
                "Pick the colour, weight and dashes of the outline.",
            ),
            split(
                "drawing_fmt.effect",
                "Shape Effect",
                Icon::Sparkle,
                SmallSplit,
                SHAPE_EFFECT,
                Menu::Ui(UiMenu::ShapeEffects),
            ),
        ],
    },
    ARRANGE_AND_ALIGN,
    SIZE_AND_POSITION,
];

const BUTTON_FORMAT: &[Group] = &[
    Group {
        id: "button_action",
        label: "Action",
        launcher: None,
        items: &[
            helped(
                item(
                    "button_fmt.action",
                    "On Click",
                    Icon::CursorClick,
                    Large,
                    Ui(UiAction::Trigger),
                ),
                "Add a trigger that runs when this button is clicked.",
            ),
            helped(
                split(
                    "button_fmt.selection_group",
                    "Selection Group",
                    Icon::RadioButton,
                    LargeSplit,
                    Ui(UiAction::PanelAt(
                        crate::dock::Panel::Properties,
                        Some(crate::panels::Section::ObjectKind),
                    )),
                    Menu::Ui(UiMenu::SelectionGroup),
                ),
                "Make the selected buttons a group where choosing one deselects the others.",
            ),
        ],
    },
    Group {
        id: "button_icons",
        label: "Button Icons",
        launcher: None,
        items: &[
            item(
                "button_fmt.icons",
                "Icons",
                Icon::Sparkle,
                Large,
                ctx(ContextOp::ButtonIconPick),
            ),
            item(
                "button_fmt.icon_align",
                "Align Icon",
                Icon::TextAlignLeft,
                Small,
                ctx(ContextOp::ButtonIconAlign),
            ),
            item(
                "button_fmt.icon_color",
                "Icon Colour",
                Icon::Palette,
                Small,
                Ui(UiAction::PanelAt(
                    crate::dock::Panel::Properties,
                    Some(crate::panels::Section::ObjectKind),
                )),
            ),
            item(
                "button_fmt.icon_remove",
                "Remove Icon",
                Icon::X,
                Small,
                ctx(ContextOp::ButtonIconRemove),
            ),
        ],
    },
    Group {
        id: "button_styles",
        label: "Button Styles",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectStyle),
        ))),
        items: &[
            helped(
                opens(
                    "button_fmt.styles",
                    "Quick Styles",
                    Icon::Palette,
                    LargeSplit,
                    RibbonMenu::QuickStyles,
                ),
                "Give the selected objects a fill, an outline and a text colour from the theme.",
            ),
            helped(
                opens(
                    "button_fmt.fill",
                    "Button Fill",
                    Icon::PaintBrush,
                    SmallSplit,
                    RibbonMenu::Fill,
                ),
                "Pick the colour that fills the selected buttons.",
            ),
            opens(
                "button_fmt.border",
                "Button Border",
                Icon::Square,
                SmallSplit,
                RibbonMenu::ButtonBorder,
            ),
            split(
                "button_fmt.effects",
                "Button Effects",
                Icon::Sparkle,
                SmallSplit,
                SHAPE_EFFECT,
                Menu::Ui(UiMenu::ShapeEffects),
            ),
        ],
    },
    ARRANGE_AND_ALIGN,
    SIZE_AND_POSITION,
];

const ICON_FORMAT: &[Group] = &[
    Group {
        id: "icon_glyph",
        label: "Icon",
        launcher: None,
        items: &[
            helped(
                item(
                    "icon_fmt.change",
                    "Change Icon",
                    Icon::Shapes,
                    Large,
                    ctx(ContextOp::IconChange),
                ),
                "Pick another icon from the library; size, colours and triggers stay.",
            ),
            item(
                "icon_fmt.filled",
                "Filled",
                Icon::Circle,
                Small,
                ctx(ContextOp::IconStyle(coursecraft_course::IconStyle::Filled)),
            ),
            item(
                "icon_fmt.outlined",
                "Outlined",
                Icon::Circle,
                Small,
                ctx(ContextOp::IconStyle(
                    coursecraft_course::IconStyle::Outlined,
                )),
            ),
            item(
                "icon_fmt.round",
                "Round",
                Icon::Circle,
                Small,
                ctx(ContextOp::IconStyle(coursecraft_course::IconStyle::Round)),
            ),
            item(
                "icon_fmt.sharp",
                "Sharp",
                Icon::Square,
                Small,
                ctx(ContextOp::IconStyle(coursecraft_course::IconStyle::Sharp)),
            ),
        ],
    },
    Group {
        id: "icon_styles",
        label: "Icon Styles",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectKind),
        ))),
        items: &[
            helped(
                item(
                    "icon_fmt.colors",
                    "Icon Colours",
                    Icon::Palette,
                    Large,
                    Ui(UiAction::PanelAt(
                        crate::dock::Panel::Properties,
                        Some(crate::panels::Section::ObjectKind),
                    )),
                ),
                "Set the icon's fill, outline and background colours in Properties › Object.",
            ),
            item(
                "icon_fmt.no_background",
                "No Background",
                Icon::X,
                Small,
                ctx(ContextOp::IconBackground(None)),
            ),
            item(
                "icon_fmt.circle",
                "Circle",
                Icon::Circle,
                Small,
                ctx(ContextOp::IconBackground(Some(
                    coursecraft_course::IconBackgroundShape::Circle,
                ))),
            ),
            item(
                "icon_fmt.square",
                "Square",
                Icon::Square,
                Small,
                ctx(ContextOp::IconBackground(Some(
                    coursecraft_course::IconBackgroundShape::Square,
                ))),
            ),
            item(
                "icon_fmt.rounded",
                "Rounded Square",
                Icon::Rectangle,
                Small,
                ctx(ContextOp::IconBackground(Some(
                    coursecraft_course::IconBackgroundShape::Rounded,
                ))),
            ),
        ],
    },
    ARRANGE_AND_ALIGN,
    Group {
        id: "icon_size",
        label: "Size",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectSize),
        ))),
        items: &[
            number("icon_fmt.x", "X", FrameField::X),
            number("icon_fmt.y", "Y", FrameField::Y),
            number("icon_fmt.width", "Width", FrameField::Width),
            number("icon_fmt.height", "Height", FrameField::Height),
        ],
    },
];

const SPOTLIGHT_FORMAT: &[Group] = &[
    Group {
        id: "spotlight_targets",
        label: "Targets",
        launcher: None,
        items: &[
            helped(
                item(
                    "spotlight_fmt.link",
                    "Link Selected",
                    Icon::Link,
                    Large,
                    ctx(ContextOp::SpotlightLink),
                ),
                "Ctrl-click the objects to light up, then press: the spotlight gets a hole for each.",
            ),
            item(
                "spotlight_fmt.unlink",
                "Unlink",
                Icon::X,
                Small,
                ctx(ContextOp::SpotlightUnlink),
            ),
            split(
                "spotlight_fmt.targets",
                "Linked Objects",
                Icon::ListBullets,
                SmallSplit,
                ctx(ContextOp::SpotlightTargets),
                Menu::Ui(UiMenu::SpotlightTargets),
            ),
        ],
    },
    Group {
        id: "spotlight_veil",
        label: "Veil",
        launcher: None,
        items: &[
            split(
                "spotlight_fmt.veil",
                "Veil Colour",
                Icon::Palette,
                SmallSplit,
                ctx(ContextOp::SpotlightVeil),
                Menu::Ui(UiMenu::SpotlightVeil),
            ),
            item(
                "spotlight_fmt.opacity",
                "Opacity",
                Icon::Circle,
                Kind::Number { width: 64.0 },
                ctx(ContextOp::SpotlightOpacity),
            ),
            item(
                "spotlight_fmt.padding",
                "Padding",
                Icon::Square,
                Kind::Number { width: 64.0 },
                ctx(ContextOp::SpotlightPadding),
            ),
        ],
    },
    Group {
        id: "spotlight_hole",
        label: "Hole",
        launcher: None,
        items: &[
            item(
                "spotlight_fmt.hole_match",
                "Match Object",
                Icon::Shapes,
                Small,
                ctx(ContextOp::SpotlightHole(
                    coursecraft_course::SpotlightHole::Match,
                )),
            ),
            item(
                "spotlight_fmt.hole_rectangle",
                "Rectangle",
                Icon::Square,
                Small,
                ctx(ContextOp::SpotlightHole(
                    coursecraft_course::SpotlightHole::Rectangle,
                )),
            ),
            item(
                "spotlight_fmt.hole_rounded",
                "Rounded",
                Icon::Rectangle,
                Small,
                ctx(ContextOp::SpotlightHole(
                    coursecraft_course::SpotlightHole::Rounded,
                )),
            ),
            item(
                "spotlight_fmt.hole_ellipse",
                "Ellipse",
                Icon::Circle,
                Small,
                ctx(ContextOp::SpotlightHole(
                    coursecraft_course::SpotlightHole::Ellipse,
                )),
            ),
            split(
                "spotlight_fmt.shape",
                "Change Shape",
                Icon::Shapes,
                SmallSplit,
                ctx(ContextOp::SpotlightShape),
                Menu::Ui(UiMenu::SpotlightShapes),
            ),
        ],
    },
    Group {
        id: "spotlight_reveal",
        label: "Reveal",
        launcher: None,
        items: &[
            item(
                "spotlight_fmt.reveal",
                "Reveal Effects",
                Icon::Sparkle,
                Kind::Gallery { tiles: 4 },
                Ui(UiAction::Gallery(Gallery::SpotlightReveal)),
            ),
            item(
                "spotlight_fmt.reveal_duration",
                "Duration",
                Icon::Clock,
                Kind::Number { width: 56.0 },
                ctx(ContextOp::SpotlightDuration(Motion::Entrance)),
            ),
            split(
                "spotlight_fmt.reveal_easing",
                "Easing",
                Icon::Sparkle,
                SmallSplit,
                ctx(ContextOp::SpotlightEasing(Motion::Entrance)),
                Menu::Ui(UiMenu::SpotlightEasing(Motion::Entrance)),
            ),
            item(
                "spotlight_fmt.reveal_preview",
                "Preview",
                Icon::Play,
                Small,
                ctx(ContextOp::SpotlightPreview(Motion::Entrance)),
            ),
        ],
    },
    Group {
        id: "spotlight_hide",
        label: "Hide",
        launcher: None,
        items: &[
            item(
                "spotlight_fmt.hide",
                "Hide Effects",
                Icon::Sparkle,
                Kind::Gallery { tiles: 4 },
                Ui(UiAction::Gallery(Gallery::SpotlightHide)),
            ),
            item(
                "spotlight_fmt.hide_duration",
                "Duration",
                Icon::Clock,
                Kind::Number { width: 56.0 },
                ctx(ContextOp::SpotlightDuration(Motion::Exit)),
            ),
            split(
                "spotlight_fmt.hide_easing",
                "Easing",
                Icon::Sparkle,
                SmallSplit,
                ctx(ContextOp::SpotlightEasing(Motion::Exit)),
                Menu::Ui(UiMenu::SpotlightEasing(Motion::Exit)),
            ),
            item(
                "spotlight_fmt.hide_preview",
                "Preview",
                Icon::Play,
                Small,
                ctx(ContextOp::SpotlightPreview(Motion::Exit)),
            ),
        ],
    },
];

const PICTURE_FORMAT: &[Group] = &[
    Group {
        id: "picture_adjust",
        label: "Adjust",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectPicture),
        ))),
        items: &[
            helped(
                split(
                    "picture_fmt.brightness",
                    "Brightness",
                    Icon::Sun,
                    SmallSplit,
                    ctx(ContextOp::PictureBrightness),
                    Menu::Ui(UiMenu::PictureBrightness),
                ),
                "Make the picture lighter or darker; Options… has an exact value.",
            ),
            helped(
                split(
                    "picture_fmt.contrast",
                    "Contrast",
                    Icon::Drop,
                    SmallSplit,
                    ctx(ContextOp::PictureContrast),
                    Menu::Ui(UiMenu::PictureContrast),
                ),
                "Make the light and dark parts of the picture more or less different.",
            ),
            helped(
                split(
                    "picture_fmt.recolor",
                    "Recolour",
                    Icon::Palette,
                    SmallSplit,
                    ctx(ContextOp::PictureRecolor),
                    Menu::Ui(UiMenu::PictureRecolor),
                ),
                "Greyscale, sepia, faded or a one-colour look.",
            ),
            helped(
                item(
                    "picture_fmt.replace",
                    "Replace Picture",
                    Icon::Image,
                    Small,
                    ctx(ContextOp::ReplaceMedia),
                ),
                "Pick another picture file; size, position and triggers stay.",
            ),
            helped(
                item(
                    "picture_fmt.reset",
                    "Reset Picture",
                    Icon::ArrowCounterClockwise,
                    Small,
                    ctx(ContextOp::ResetPicture),
                ),
                "Remove the crop and the adjustments, and go back to the picture's own size.",
            ),
            helped(
                item(
                    "picture_fmt.export",
                    "Save as Picture",
                    Icon::Export,
                    Small,
                    ctx(ContextOp::ExportMedia),
                ),
                "Save the picture file to your computer.",
            ),
        ],
    },
    Group {
        id: "picture_styles",
        label: "Picture Styles",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectStyle),
        ))),
        items: &[
            helped(
                split(
                    "picture_fmt.styles",
                    "Picture Styles",
                    Icon::FrameCorners,
                    LargeSplit,
                    ctx(ContextOp::PictureStyles),
                    Menu::Ui(UiMenu::PictureStyles),
                ),
                "Ready-made frames and looks for the picture.",
            ),
            helped(
                split(
                    "picture_fmt.shape",
                    "Picture Shape",
                    Icon::Circle,
                    SmallSplit,
                    ctx(ContextOp::PictureShape),
                    Menu::Ui(UiMenu::PictureShape),
                ),
                "Cut the picture to a shape.",
            ),
            helped(
                split(
                    "picture_fmt.border",
                    "Picture Border",
                    Icon::Square,
                    SmallSplit,
                    ctx(ContextOp::PictureBorder),
                    Menu::Ui(UiMenu::PictureBorder),
                ),
                "Colour, weight and dashes of the line around the picture.",
            ),
            helped(
                split(
                    "picture_fmt.effects",
                    "Picture Effects",
                    Icon::Sparkle,
                    SmallSplit,
                    ctx(ContextOp::PictureEffects),
                    Menu::Ui(UiMenu::PictureEffects),
                ),
                "Shadow and glow around the picture.",
            ),
        ],
    },
    ARRANGE_AND_ALIGN,
    Group {
        id: "picture_size",
        label: "Size",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectSize),
        ))),
        items: &[
            item(
                "picture_fmt.zoom",
                "Zoom Picture",
                Icon::MagnifyingGlassPlus,
                Large,
                ctx(ContextOp::PictureZoom),
            ),
            helped(
                item(
                    "picture_fmt.crop",
                    "Crop",
                    Icon::FrameCorners,
                    Large,
                    ctx(ContextOp::Crop),
                ),
                "Drag the crop handles on the canvas; Enter applies.",
            ),
            number("picture_fmt.x", "X", FrameField::X),
            number("picture_fmt.y", "Y", FrameField::Y),
            number("picture_fmt.width", "Width", FrameField::Width),
            number("picture_fmt.height", "Height", FrameField::Height),
        ],
    },
];

const VIDEO_OPTIONS: &[Group] = &[
    Group {
        id: "video_play",
        label: "Play",
        launcher: None,
        items: &[item(
            "video_opt.play",
            "Play",
            Icon::Play,
            Large,
            Ui(UiAction::PlayClip),
        )],
    },
    Group {
        id: "video_options",
        label: "Video Options",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectVideo),
        ))),
        items: &[
            helped(
                split(
                    "video_opt.volume",
                    "Volume",
                    Icon::SpeakerHigh,
                    LargeSplit,
                    ctx(ContextOp::MediaVolume),
                    Menu::Ui(UiMenu::MediaVolume),
                ),
                "Set the playback volume for the selected video.",
            ),
            helped(
                item(
                    "video_opt.editor",
                    "Video Editor",
                    Icon::FilmStrip,
                    Large,
                    ctx(ContextOp::VideoEditor),
                ),
                "Trim, cut, crop or adjust the video's audio.",
            ),
            helped(
                item(
                    "video_opt.replace",
                    "Replace Video",
                    Icon::VideoCamera,
                    Small,
                    ctx(ContextOp::ReplaceMedia),
                ),
                "Pick another video file; size, position and triggers stay.",
            ),
            helped(
                item(
                    "video_opt.export",
                    "Export Video",
                    Icon::Export,
                    Small,
                    ctx(ContextOp::ExportMedia),
                ),
                "Save the video file to your computer.",
            ),
            helped(
                split(
                    "video_opt.show",
                    "Show Video",
                    Icon::Monitor,
                    SmallSplit,
                    ctx(ContextOp::VideoShowMode),
                    Menu::Ui(UiMenu::VideoShowMode),
                ),
                "Play the video on the slide or in a larger overlay window.",
            ),
            helped(
                opens(
                    "video_opt.play_mode",
                    "Play Video",
                    Icon::PlayCircle,
                    SmallSplit,
                    RibbonMenu::PlayVideo,
                ),
                "Choose whether the video starts by itself.",
            ),
            helped(
                split(
                    "video_opt.controls",
                    "Video Controls",
                    Icon::SlidersHorizontal,
                    SmallSplit,
                    ctx(ContextOp::VideoControls),
                    Menu::Ui(UiMenu::VideoControls),
                ),
                "Choose when the learner sees playback controls on this video.",
            ),
            helped(
                split(
                    "video_opt.compression",
                    "Compression",
                    Icon::ArrowsIn,
                    SmallSplit,
                    ctx(ContextOp::MediaCompression),
                    Menu::Ui(UiMenu::MediaCompression),
                ),
                "Choose publish compression for this clip, or follow the course setting.",
            ),
        ],
    },
    Group {
        id: "video_captions",
        label: "Closed Captions",
        launcher: None,
        items: &[
            helped(
                item(
                    "video_opt.captions",
                    "Add Captions",
                    Icon::Subtitles,
                    Large,
                    ctx(ContextOp::EditCaptions),
                ),
                "Add or edit closed captions for this clip.",
            ),
            helped(
                item(
                    "video_opt.import_captions",
                    "Import Captions",
                    Icon::UploadSimple,
                    Small,
                    ctx(ContextOp::ImportCaptions),
                ),
                "Add captions from a WebVTT or SRT file.",
            ),
            helped(
                split(
                    "video_opt.export_captions",
                    "Export Captions",
                    Icon::Export,
                    SmallSplit,
                    ctx(ContextOp::ExportCaptions),
                    Menu::Ui(UiMenu::ExportCaptions),
                ),
                "Save captions as a WebVTT or SRT file.",
            ),
            helped(
                item(
                    "video_opt.delete_captions",
                    "Delete Captions",
                    Icon::Trash,
                    Small,
                    ctx(ContextOp::DeleteCaptions),
                ),
                "Remove closed captions from this clip.",
            ),
        ],
    },
];

const AUDIO_OPTIONS: &[Group] = &[
    Group {
        id: "audio_play",
        label: "Play",
        launcher: None,
        items: &[item(
            "audio_opt.play",
            "Play",
            Icon::Play,
            Large,
            Ui(UiAction::PlayClip),
        )],
    },
    Group {
        id: "audio_options",
        label: "Audio Options",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectAudio),
        ))),
        items: &[
            helped(
                split(
                    "audio_opt.volume",
                    "Audio Volume",
                    Icon::SpeakerHigh,
                    LargeSplit,
                    ctx(ContextOp::MediaVolume),
                    Menu::Ui(UiMenu::MediaVolume),
                ),
                "Set the playback volume for the selected audio clip.",
            ),
            helped(
                item(
                    "audio_opt.editor",
                    "Audio Editor",
                    Icon::Headphones,
                    Large,
                    ctx(ContextOp::AudioEditor),
                ),
                "Trim, cut, fade, adjust volume or insert silence.",
            ),
            helped(
                item(
                    "audio_opt.replace",
                    "Replace Audio",
                    Icon::SpeakerHigh,
                    Small,
                    ctx(ContextOp::ReplaceMedia),
                ),
                "Pick another audio file; timing and triggers stay.",
            ),
            helped(
                item(
                    "audio_opt.export",
                    "Export Audio",
                    Icon::Export,
                    Small,
                    ctx(ContextOp::ExportMedia),
                ),
                "Save the audio file to your computer.",
            ),
            helped(
                split(
                    "audio_opt.compression",
                    "Compression",
                    Icon::ArrowsIn,
                    SmallSplit,
                    ctx(ContextOp::MediaCompression),
                    Menu::Ui(UiMenu::MediaCompression),
                ),
                "Choose publish compression for this clip, or follow the course setting.",
            ),
        ],
    },
    Group {
        id: "audio_captions",
        label: "Closed Captions",
        launcher: None,
        items: &[
            helped(
                item(
                    "audio_opt.captions",
                    "Add Captions",
                    Icon::Subtitles,
                    Large,
                    ctx(ContextOp::EditCaptions),
                ),
                "Add or edit closed captions for this clip.",
            ),
            helped(
                item(
                    "audio_opt.import_captions",
                    "Import Captions",
                    Icon::UploadSimple,
                    Small,
                    ctx(ContextOp::ImportCaptions),
                ),
                "Add captions from a WebVTT or SRT file.",
            ),
            helped(
                split(
                    "audio_opt.export_captions",
                    "Export Captions",
                    Icon::Export,
                    SmallSplit,
                    ctx(ContextOp::ExportCaptions),
                    Menu::Ui(UiMenu::ExportCaptions),
                ),
                "Save captions as a WebVTT or SRT file.",
            ),
            helped(
                item(
                    "audio_opt.delete_captions",
                    "Delete Captions",
                    Icon::Trash,
                    Small,
                    ctx(ContextOp::DeleteCaptions),
                ),
                "Remove closed captions from this clip.",
            ),
        ],
    },
];

const TABLE_DESIGN: &[Group] = &[
    Group {
        id: "table_style_options",
        label: "Table Style Options",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectTable),
        ))),
        items: &[
            helped(
                item(
                    "table_design.header_row",
                    "Header Row",
                    Icon::Rows,
                    Small,
                    ctx(ContextOp::TableHeaderRow),
                ),
                "Format the first row as a header.",
            ),
            helped(
                item(
                    "table_design.banded_rows",
                    "Banded Rows",
                    Icon::Rows,
                    Small,
                    ctx(ContextOp::TableBandedRows),
                ),
                "Shade every other body row.",
            ),
        ],
    },
    Group {
        id: "table_styles",
        label: "Table Styles",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectTable),
        ))),
        items: &[
            helped(
                item(
                    "table_design.styles",
                    "Table Styles",
                    Icon::SquaresFour,
                    Kind::Gallery { tiles: 5 },
                    Ui(UiAction::Gallery(Gallery::TableStyles)),
                ),
                "A built-in look for the whole table. It replaces the cells' own fills and borders.",
            ),
            helped(
                split(
                    "table_design.shading",
                    "Shading",
                    Icon::PaintBrush,
                    SmallSplit,
                    ctx(ContextOp::TableShading),
                    Menu::Ui(UiMenu::TableShading),
                ),
                "Fill the selected cell, or every cell when none is selected.",
            ),
            helped(
                split(
                    "table_design.borders",
                    "Borders",
                    Icon::Square,
                    SmallSplit,
                    ctx(ContextOp::TableBorders),
                    Menu::Ui(UiMenu::TableBorders),
                ),
                "Draw edges on the selected cell, or on the whole table, with the pen.",
            ),
        ],
    },
];

const TABLE_LAYOUT: &[Group] = &[
    Group {
        id: "table_rows_columns",
        label: "Rows & Columns",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectTable),
        ))),
        items: &[
            item(
                "table_layout.delete_row",
                "Delete Row",
                Icon::Trash,
                Small,
                ctx(ContextOp::TableDeleteRow),
            ),
            item(
                "table_layout.delete_column",
                "Delete Column",
                Icon::Trash,
                Small,
                ctx(ContextOp::TableDeleteColumn),
            ),
            item(
                "table_layout.insert_above",
                "Insert Above",
                Icon::ArrowUp,
                Small,
                ctx(ContextOp::TableInsertAbove),
            ),
            item(
                "table_layout.insert_below",
                "Insert Below",
                Icon::ArrowDown,
                Small,
                ctx(ContextOp::TableInsertBelow),
            ),
            item(
                "table_layout.insert_left",
                "Insert Left",
                Icon::ArrowLeft,
                Small,
                ctx(ContextOp::TableInsertLeft),
            ),
            item(
                "table_layout.insert_right",
                "Insert Right",
                Icon::ArrowRight,
                Small,
                ctx(ContextOp::TableInsertRight),
            ),
        ],
    },
    Group {
        id: "table_merge",
        label: "Merge",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectTable),
        ))),
        items: &[
            helped(
                item(
                    "table_layout.merge",
                    "Merge Cells",
                    Icon::CornersIn,
                    Small,
                    ctx(ContextOp::TableMerge),
                ),
                "Merge the selected cells into one. Shift+click or drag across cells to select them.",
            ),
            helped(
                item(
                    "table_layout.split",
                    "Split Cells",
                    Icon::CornersOut,
                    Small,
                    ctx(ContextOp::TableSplit),
                ),
                "Split the selected merged cell back into single cells.",
            ),
        ],
    },
    Group {
        id: "table_cell_size",
        label: "Cell Size",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectTable),
        ))),
        items: &[
            item(
                "table_layout.row_height",
                "Height",
                Icon::ArrowsDownUp,
                Kind::Number { width: 56.0 },
                ctx(ContextOp::TableRowHeight),
            ),
            item(
                "table_layout.column_width",
                "Width",
                Icon::ArrowsOut,
                Kind::Number { width: 56.0 },
                ctx(ContextOp::TableColumnWidth),
            ),
            helped(
                item(
                    "table_layout.distribute_rows",
                    "Distribute Rows",
                    Icon::ArrowsDownUp,
                    Small,
                    ctx(ContextOp::TableDistributeRows),
                ),
                "Give every row the same height.",
            ),
            helped(
                item(
                    "table_layout.distribute_columns",
                    "Distribute Columns",
                    Icon::ArrowsOut,
                    Small,
                    ctx(ContextOp::TableDistributeColumns),
                ),
                "Give every column the same width.",
            ),
        ],
    },
    Group {
        id: "table_alignment",
        label: "Alignment",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectTable),
        ))),
        items: &[
            item(
                "table_layout.align_top",
                "Align Top",
                Icon::ArrowUp,
                Toggle,
                ctx(ContextOp::TableValign(coursecraft_course::VAlign::Top)),
            ),
            item(
                "table_layout.align_middle",
                "Centre Vertically",
                Icon::ArrowsDownUp,
                Toggle,
                ctx(ContextOp::TableValign(coursecraft_course::VAlign::Middle)),
            ),
            item(
                "table_layout.align_bottom",
                "Align Bottom",
                Icon::ArrowDown,
                Toggle,
                ctx(ContextOp::TableValign(coursecraft_course::VAlign::Bottom)),
            ),
            helped(
                split(
                    "table_layout.margins",
                    "Cell Margins",
                    Icon::FrameCorners,
                    SmallSplit,
                    ctx(ContextOp::TableMargins),
                    Menu::Ui(UiMenu::TableMargins),
                ),
                "Space between the cell edges and the text.",
            ),
        ],
    },
];

const QUESTION_DESIGN: &[Group] = &[
    Group {
        id: "question_feedback",
        label: "Feedback",
        launcher: None,
        items: &[item(
            "question_design.feedback_layouts",
            "Feedback Layouts",
            Icon::Layout,
            Large,
            Ui(UiAction::FeedbackLayouts),
        )],
    },
    Group {
        id: "question_display",
        label: "Display",
        launcher: Some(Ui(UiAction::PanelAt(crate::dock::Panel::Question, None))),
        items: &[
            split(
                "question_design.feedback",
                "Feedback",
                Icon::Notepad,
                SmallSplit,
                ctx(ContextOp::QuestionFeedback),
                Menu::Ui(UiMenu::QuestionFeedback),
            ),
            helped(
                item(
                    "question_design.shuffle",
                    "Shuffle Answers",
                    Icon::ArrowsDownUp,
                    Small,
                    ctx(ContextOp::QuestionShuffle),
                ),
                "Show the choices in a new order each time.",
            ),
            split(
                "question_design.results",
                "Results Slide",
                Icon::Trophy,
                SmallSplit,
                ctx(ContextOp::QuestionResults),
                Menu::Ui(UiMenu::QuestionResults),
            ),
        ],
    },
    Group {
        id: "question_scoring",
        label: "Scoring",
        launcher: Some(Ui(UiAction::PanelAt(crate::dock::Panel::Question, None))),
        items: &[
            split(
                "question_design.score",
                "Score",
                Icon::Target,
                SmallSplit,
                ctx(ContextOp::QuestionScore),
                Menu::Ui(UiMenu::QuestionScore),
            ),
            split(
                "question_design.attempts",
                "Attempts",
                Icon::ArrowClockwise,
                SmallSplit,
                ctx(ContextOp::QuestionAttempts),
                Menu::Ui(UiMenu::QuestionAttempts),
            ),
        ],
    },
    Group {
        id: "question_view",
        label: "View",
        launcher: None,
        items: &[
            helped(
                item(
                    "question_design.form_view",
                    "Form View",
                    Icon::Notepad,
                    Toggle,
                    ctx(ContextOp::QuestionView(true)),
                ),
                "Edit the question's text, answers, feedback and scoring in one form.",
            ),
            helped(
                item(
                    "question_design.slide_view",
                    "Slide View",
                    Icon::Layout,
                    Toggle,
                    ctx(ContextOp::QuestionView(false)),
                ),
                "Back to the slide canvas.",
            ),
        ],
    },
    Group {
        id: "question_edit",
        label: "Question",
        launcher: None,
        items: &[helped(
            item(
                "question_design.edit",
                "Edit Question",
                Icon::PencilSimple,
                Large,
                ctx(ContextOp::QuestionPanel),
            ),
            "Open the question's choices, feedback and scoring.",
        )],
    },
];

// ---------------------------------------------------------------------------
// Slide Master (contextual-tabs.md › Slide Master tab)
// ---------------------------------------------------------------------------

const PLACEHOLDER_MENU: &[Item] = &[
    item(
        "master.placeholder.text",
        "Text",
        Icon::TextT,
        Small,
        Ui(UiAction::InsertPlaceholder(
            coursecraft_course::PlaceholderKind::Text,
        )),
    ),
    item(
        "master.placeholder.picture",
        "Picture",
        Icon::Image,
        Small,
        Ui(UiAction::InsertPlaceholder(
            coursecraft_course::PlaceholderKind::Picture,
        )),
    ),
    item(
        "master.placeholder.media",
        "Media",
        Icon::VideoCamera,
        Small,
        Ui(UiAction::InsertPlaceholder(
            coursecraft_course::PlaceholderKind::Media,
        )),
    ),
    item(
        "master.placeholder.content",
        "Content",
        Icon::FrameCorners,
        Small,
        Ui(UiAction::InsertPlaceholder(
            coursecraft_course::PlaceholderKind::Content,
        )),
    ),
];

const SLIDE_MASTER: &[Group] = &[
    Group {
        id: "master.edit",
        label: "Edit Master",
        launcher: None,
        items: &[
            helped(
                item(
                    "master.insert",
                    "Insert Slide Master",
                    Icon::PlusSquare,
                    Large,
                    Ui(UiAction::InsertMaster),
                ),
                "Add a new, empty slide master.",
            ),
            helped(
                item(
                    "master.insert_layout",
                    "Insert Layout",
                    Icon::Layout,
                    Large,
                    Ui(UiAction::InsertLayout),
                ),
                "Add a layout under the selected master: it draws on top of the master and \
                 holds its own placeholders.",
            ),
            item(
                "master.delete",
                "Delete",
                Icon::Trash,
                Small,
                Ui(UiAction::DeleteMaster),
            ),
            item(
                "master.rename",
                "Rename",
                Icon::PencilSimple,
                Small,
                Ui(UiAction::RenameMaster),
            ),
            item(
                "master.preserve",
                "Preserve",
                Icon::Lock,
                Small,
                Ui(UiAction::PreserveMaster),
            ),
            item(
                "master.duplicate_layout",
                "Duplicate Layout",
                Icon::Copy,
                Small,
                Ui(UiAction::DuplicateLayout),
            ),
        ],
    },
    Group {
        id: "master.layout",
        label: "Master Layout",
        launcher: None,
        items: &[
            split(
                "master.placeholder",
                "Insert Placeholder",
                Icon::FrameCorners,
                LargeSplit,
                Ui(UiAction::InsertPlaceholder(
                    coursecraft_course::PlaceholderKind::Content,
                )),
                Menu::Items(PLACEHOLDER_MENU),
            ),
            item(
                "master.title",
                "Title",
                Icon::TextT,
                Small,
                Ui(UiAction::MasterTitle),
            ),
        ],
    },
    Group {
        id: "master.theme",
        label: "Edit Theme",
        launcher: None,
        items: &[
            item(
                "master.themes",
                "Themes",
                Icon::Palette,
                Kind::Gallery { tiles: 3 },
                Ui(UiAction::Gallery(Gallery::Themes)),
            ),
            item(
                "master.colors",
                "Colours",
                Icon::Drop,
                Small,
                Ui(UiAction::Themes),
            ),
            item(
                "master.fonts",
                "Fonts",
                Icon::TextAa,
                Small,
                Ui(UiAction::ThemeFonts),
            ),
        ],
    },
    Group {
        id: "master.background",
        label: "Background",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::SlideBackground),
        ))),
        items: &[
            helped(
                opens(
                    "master.background_styles",
                    "Background Styles",
                    Icon::Image,
                    SmallSplit,
                    RibbonMenu::BackgroundStyles,
                ),
                "Pick a background from the theme colours.",
            ),
            item(
                "master.hide_background",
                "Hide Background Graphics",
                Icon::EyeSlash,
                Small,
                Ui(UiAction::HideMasterGraphics),
            ),
        ],
    },
    Group {
        id: "master.close",
        label: "Close",
        launcher: None,
        items: &[helped(
            item(
                "master.close_view",
                "Close Master View",
                Icon::XCircle,
                Large,
                Ui(UiAction::SlideView),
            ),
            "Go back to the slides.",
        )],
    },
];

const FEEDBACK_LAYOUTS: &[Group] = &[
    Group {
        id: "feedback.edit",
        label: "Edit Layout",
        launcher: None,
        items: &[
            helped(
                item(
                    "feedback.reset",
                    "Reset Layout",
                    Icon::ArrowCounterClockwise,
                    Large,
                    Ui(UiAction::ResetFeedbackLayout),
                ),
                "Put the selected layout back to the built-in design.",
            ),
            helped(
                item(
                    "feedback.apply",
                    "Apply to Existing Questions",
                    Icon::Check,
                    Large,
                    Ui(UiAction::ApplyFeedbackLayout),
                ),
                "Replace the same feedback layer of every question with this layout.",
            ),
        ],
    },
    Group {
        id: "feedback.close",
        label: "Close",
        launcher: None,
        items: &[helped(
            item(
                "feedback.close_view",
                "Close Feedback Layouts",
                Icon::XCircle,
                Large,
                Ui(UiAction::CloseFeedbackLayouts),
            ),
            "Go back to the slides.",
        )],
    },
];

/// The Feedback Layouts tab, first in the strip while that view is open.
pub const FEEDBACK_TAB: Tab = Tab {
    id: "feedback_layouts",
    label: "Feedback Layouts",
    when: TabWhen::Always,
    groups: FEEDBACK_LAYOUTS,
    map_groups: None,
};

/// The main tabs drawn next to Feedback Layouts, in order.
pub const FEEDBACK_STRIP: &[&str] = &["home", "insert", "view", "help"];

/// The Slide Master tab, first in the strip while Master View is open.
pub const MASTER_TAB: Tab = Tab {
    id: "slide_master",
    label: "Slide Master",
    when: TabWhen::Always,
    groups: SLIDE_MASTER,
    map_groups: None,
};

/// The main tabs drawn next to Slide Master in Master View, in order.
pub const MASTER_STRIP: &[&str] = &[
    "home",
    "insert",
    "transitions",
    "animations",
    "view",
    "help",
];

/// A tab shown right of Help, under its context's caption, while the
/// selection needs it.
pub struct ContextTab {
    pub context: Context,
    pub tab: Tab,
}

const fn context_tab(
    context: Context,
    id: &'static str,
    label: &'static str,
    groups: &'static [Group],
) -> ContextTab {
    ContextTab {
        context,
        tab: Tab {
            id,
            label,
            when: TabWhen::SlideOpen,
            groups,
            map_groups: None,
        },
    }
}

const CHART_TYPE_MENU: &[Item] = &[
    helped(
        item(
            "chart_design.type_column",
            "Column chart",
            Icon::Presentation,
            Small,
            ctx(ContextOp::ChartType(coursecraft_course::ChartKind::Column)),
        ),
        "Display the chart as vertical clustered columns.",
    ),
    helped(
        item(
            "chart_design.type_column_stacked",
            "Stacked column chart",
            Icon::Presentation,
            Small,
            ctx(ContextOp::ChartType(
                coursecraft_course::ChartKind::ColumnStacked,
            )),
        ),
        "Display the chart as vertical stacked columns.",
    ),
    helped(
        item(
            "chart_design.type_bar",
            "Bar chart",
            Icon::Presentation,
            Small,
            ctx(ContextOp::ChartType(coursecraft_course::ChartKind::Bar)),
        ),
        "Display the chart as horizontal clustered bars.",
    ),
    helped(
        item(
            "chart_design.type_bar_stacked",
            "Stacked bar chart",
            Icon::Presentation,
            Small,
            ctx(ContextOp::ChartType(
                coursecraft_course::ChartKind::BarStacked,
            )),
        ),
        "Display the chart as horizontal stacked bars.",
    ),
    helped(
        item(
            "chart_design.type_line",
            "Line chart",
            Icon::Presentation,
            Small,
            ctx(ContextOp::ChartType(coursecraft_course::ChartKind::Line)),
        ),
        "Display the chart as lines with markers.",
    ),
    helped(
        item(
            "chart_design.type_pie",
            "Pie chart",
            Icon::Presentation,
            Small,
            ctx(ContextOp::ChartType(coursecraft_course::ChartKind::Pie)),
        ),
        "Display the chart as a pie chart.",
    ),
    helped(
        item(
            "chart_design.type_doughnut",
            "Doughnut chart",
            Icon::Presentation,
            Small,
            ctx(ContextOp::ChartType(
                coursecraft_course::ChartKind::Doughnut,
            )),
        ),
        "Display the chart as a doughnut chart.",
    ),
];

const CHART_LEGEND_MENU: &[Item] = &[
    helped(
        item(
            "chart_design.legend_bottom",
            "Bottom",
            Icon::Rows,
            Small,
            ctx(ContextOp::ChartLegend(
                coursecraft_course::ChartLegendPosition::Bottom,
            )),
        ),
        "Place the legend below the plot area.",
    ),
    helped(
        item(
            "chart_design.legend_top",
            "Top",
            Icon::Rows,
            Small,
            ctx(ContextOp::ChartLegend(
                coursecraft_course::ChartLegendPosition::Top,
            )),
        ),
        "Place the legend above the plot area.",
    ),
    helped(
        item(
            "chart_design.legend_left",
            "Left",
            Icon::Rows,
            Small,
            ctx(ContextOp::ChartLegend(
                coursecraft_course::ChartLegendPosition::Left,
            )),
        ),
        "Place the legend on the left of the plot area.",
    ),
    helped(
        item(
            "chart_design.legend_right",
            "Right",
            Icon::Rows,
            Small,
            ctx(ContextOp::ChartLegend(
                coursecraft_course::ChartLegendPosition::Right,
            )),
        ),
        "Place the legend on the right of the plot area.",
    ),
    helped(
        item(
            "chart_design.legend_none",
            "None",
            Icon::X,
            Small,
            ctx(ContextOp::ChartLegend(
                coursecraft_course::ChartLegendPosition::None,
            )),
        ),
        "Hide the chart legend.",
    ),
];

const CHART_FORMAT_MENU: &[Item] = &[
    helped(
        item(
            "chart_design.format_auto",
            "Auto",
            Icon::TextT,
            Small,
            ctx(ContextOp::ChartNumberFormat(
                coursecraft_course::ChartNumberFormat::Auto,
            )),
        ),
        "Format numbers automatically based on their size.",
    ),
    helped(
        item(
            "chart_design.format_integer",
            "Integer",
            Icon::TextT,
            Small,
            ctx(ContextOp::ChartNumberFormat(
                coursecraft_course::ChartNumberFormat::Integer,
            )),
        ),
        "Round values to whole numbers with thousands separators.",
    ),
    helped(
        item(
            "chart_design.format_decimal",
            "Decimal",
            Icon::TextT,
            Small,
            ctx(ContextOp::ChartNumberFormat(
                coursecraft_course::ChartNumberFormat::Decimal,
            )),
        ),
        "Show two decimal places with thousands separators.",
    ),
    helped(
        item(
            "chart_design.format_percent",
            "Percent",
            Icon::TextT,
            Small,
            ctx(ContextOp::ChartNumberFormat(
                coursecraft_course::ChartNumberFormat::Percent,
            )),
        ),
        "Append a percent sign after each value.",
    ),
];

const CHART_DESIGN: &[Group] = &[
    Group {
        id: "chart_type",
        label: "Type",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectChart),
        ))),
        items: &[helped(
            split(
                "chart_design.type",
                "Chart Type",
                Icon::Presentation,
                LargeSplit,
                ctx(ContextOp::ChartTypeMenu),
                Menu::Items(CHART_TYPE_MENU),
            ),
            "Switch the selected chart between column, bar, line, pie and doughnut.",
        )],
    },
    Group {
        id: "chart_data",
        label: "Data",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectChart),
        ))),
        items: &[helped(
            item(
                "chart_design.edit_data",
                "Edit Data…",
                Icon::Rows,
                Large,
                ctx(ContextOp::ChartEditData),
            ),
            "Open the data grid to edit categories, series and values.",
        )],
    },
    Group {
        id: "chart_elements",
        label: "Elements",
        launcher: Some(Ui(UiAction::PanelAt(
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectChart),
        ))),
        items: &[
            helped(
                split(
                    "chart_design.legend",
                    "Legend",
                    Icon::Rows,
                    SmallSplit,
                    ctx(ContextOp::ChartLegendMenu),
                    Menu::Items(CHART_LEGEND_MENU),
                ),
                "Choose where the legend appears, or hide it.",
            ),
            helped(
                item(
                    "chart_design.show_values",
                    "Value Labels",
                    Icon::TextT,
                    Small,
                    ctx(ContextOp::ChartShowValues),
                ),
                "Show each data value on the chart.",
            ),
            helped(
                item(
                    "chart_design.patterns",
                    "Patterns",
                    Icon::SquaresFour,
                    Small,
                    ctx(ContextOp::ChartPatterns),
                ),
                "Draw distinct patterns on bars to help people who cannot tell the colours apart.",
            ),
            helped(
                split(
                    "chart_design.number_format",
                    "Number Format",
                    Icon::TextT,
                    SmallSplit,
                    ctx(ContextOp::ChartNumberFormatMenu),
                    Menu::Items(CHART_FORMAT_MENU),
                ),
                "Choose how values and axis ticks are formatted.",
            ),
        ],
    },
    SIZE_AND_POSITION,
];

/// The contextual tabs, in strip order (contextual-tabs.md).
pub const CONTEXT_TABS: &[ContextTab] = &[
    context_tab(Context::Drawing, "drawing_format", "Format", DRAWING_FORMAT),
    context_tab(Context::Button, "button_format", "Format", BUTTON_FORMAT),
    context_tab(Context::Picture, "picture_format", "Format", PICTURE_FORMAT),
    context_tab(Context::Video, "video_options", "Options", VIDEO_OPTIONS),
    context_tab(Context::Audio, "audio_options", "Options", AUDIO_OPTIONS),
    context_tab(Context::Table, "table_design", "Design", TABLE_DESIGN),
    context_tab(Context::Table, "table_layout", "Layout", TABLE_LAYOUT),
    context_tab(Context::Chart, "chart_design", "Design", CHART_DESIGN),
    context_tab(Context::Icon, "icon_format", "Format", ICON_FORMAT),
    context_tab(
        Context::Spotlight,
        "spotlight_format",
        "Format",
        SPOTLIGHT_FORMAT,
    ),
    context_tab(
        Context::Question,
        "question_design",
        "Design",
        QUESTION_DESIGN,
    ),
];

// ---------------------------------------------------------------------------
// The strip
// ---------------------------------------------------------------------------

/// The tab strip after File, in order (ribbon.md › Tab strip).
pub const TABS: &[Tab] = &[
    Tab {
        id: "home",
        label: "Home",
        when: TabWhen::Always,
        groups: HOME_SLIDE,
        map_groups: Some(HOME_MAP),
    },
    Tab {
        id: "insert",
        label: "Insert",
        when: TabWhen::SlideOpen,
        groups: INSERT,
        map_groups: None,
    },
    Tab {
        id: "slides",
        label: "Slides",
        when: TabWhen::Always,
        groups: SLIDES,
        map_groups: None,
    },
    Tab {
        id: "design",
        label: "Design",
        when: TabWhen::Always,
        groups: DESIGN,
        map_groups: None,
    },
    Tab {
        id: "transitions",
        label: "Transitions",
        when: TabWhen::SlideOpen,
        groups: TRANSITIONS,
        map_groups: None,
    },
    Tab {
        id: "animations",
        label: "Animations",
        when: TabWhen::SlideOpen,
        groups: ANIMATIONS,
        map_groups: None,
    },
    Tab {
        id: "view",
        label: "View",
        when: TabWhen::Always,
        groups: VIEW,
        map_groups: None,
    },
    Tab {
        id: "ai",
        label: "AI",
        when: TabWhen::Always,
        groups: AI,
        map_groups: None,
    },
    Tab {
        id: "help",
        label: "Help",
        when: TabWhen::Always,
        groups: HELP,
        map_groups: None,
    },
];

/// The tab with this id.
#[must_use]
pub fn tab(id: &str) -> Option<&'static Tab> {
    TABS.iter()
        .chain(std::iter::once(&MASTER_TAB))
        .chain(std::iter::once(&FEEDBACK_TAB))
        .chain(CONTEXT_TABS.iter().map(|c| &c.tab))
        .find(|t| t.id == id)
}

/// The contextual tab with this id.
#[must_use]
pub fn context_tab_of(id: &str) -> Option<&'static ContextTab> {
    CONTEXT_TABS.iter().find(|c| c.tab.id == id)
}

/// Every item of every tab and of the strip, menus included, for checks.
pub fn all_items() -> impl Iterator<Item = &'static Item> {
    fn with_menu(item: &'static Item) -> Vec<&'static Item> {
        let mut out = vec![item];
        if let Menu::Items(entries) = item.menu {
            out.extend(entries.iter());
        }
        out
    }
    TABS.iter()
        .chain(std::iter::once(&MASTER_TAB))
        .chain(std::iter::once(&FEEDBACK_TAB))
        .chain(CONTEXT_TABS.iter().map(|c| &c.tab))
        .flat_map(|t| t.groups.iter().chain(t.map_groups.unwrap_or(&[]).iter()))
        .chain(std::iter::once(&STRIP))
        .flat_map(|g| g.items.iter())
        .flat_map(with_menu)
}

/// How many controls each row of a group's fields and toggles holds, for groups whose
/// rows are set by hand. Other groups share their controls out evenly.
#[must_use]
pub fn row_lengths(group: &str) -> Option<&'static [usize]> {
    match group {
        // Family, size, grow, shrink, clear; the letters; the colours and spelling.
        "font" => Some(&[5, 7, 4]),
        // Lists; indents and line spacing; alignment.
        "paragraph" => Some(&[2, 3, 4]),
        _ => None,
    }
}

/// Look up a ribbon item by its stable id.
#[must_use]
pub fn find_item(id: &str) -> Option<&'static Item> {
    all_items().find(|item| item.id == id)
}

/// Whether a tab holds the control `id`, in its groups or in one of its menus.
#[must_use]
pub fn tab_has_item(tab: &Tab, id: &str) -> bool {
    tab.groups
        .iter()
        .chain(tab.map_groups.unwrap_or(&[]).iter())
        .flat_map(|g| g.items.iter())
        .any(|item| {
            item.id == id
                || matches!(item.menu, Menu::Items(entries) if entries.iter().any(|e| e.id == id))
        })
}

/// Tab-level gating for a pinned Quick Access Toolbar item, matching `show_tab`
/// and mode-only tabs (`MASTER_TAB` / `FEEDBACK_TAB`).
#[must_use]
pub fn quick_access_blocked(
    id: &str,
    story_view: bool,
    master_view: bool,
    feedback_layouts_view: bool,
) -> Option<&'static str> {
    let in_always_tab = TABS
        .iter()
        .any(|t| t.when == TabWhen::Always && tab_has_item(t, id));
    let in_slide_open_tab = TABS
        .iter()
        .filter(|t| t.when == TabWhen::SlideOpen)
        .chain(CONTEXT_TABS.iter().map(|c| &c.tab))
        .any(|t| tab_has_item(t, id));
    let in_master_tab = tab_has_item(&MASTER_TAB, id);
    let in_feedback_tab = tab_has_item(&FEEDBACK_TAB, id);

    if in_master_tab && !in_always_tab && !in_slide_open_tab && !in_feedback_tab {
        return (!(master_view && !feedback_layouts_view)).then_some("Open Slide Master first");
    }
    if in_feedback_tab && !in_always_tab && !in_slide_open_tab && !in_master_tab {
        return (!feedback_layouts_view).then_some("Open Feedback Layouts first");
    }
    if story_view && !master_view && in_slide_open_tab && !in_always_tab {
        return Some("Open a slide first");
    }
    None
}
