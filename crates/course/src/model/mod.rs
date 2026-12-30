//! Serde types for `course.json`. See `docs/spec/course-model.md`.

mod backdrop;
mod background;
mod chart;
#[cfg(test)]
mod comments_tests;
mod components;
#[cfg(test)]
mod components_tests;
mod custom_buttons;
mod languages;
#[cfg(test)]
mod masters_layout_tests;
mod masters_play;
#[cfg(test)]
mod masters_play_tests;
mod menu;
mod objects;
mod phone;
mod player_size;
mod player_theme;
mod questions;
mod quiz;
mod scope;
mod theme;
mod triggers;
mod types;
mod web_url;

pub use backdrop::{Backdrop, BlendMode, MAX_BACKDROP_BLUR, MAX_BACKDROPS_PER_SLIDE};
pub use background::{BackgroundLayer, MAX_BACKGROUND_LAYERS};
pub use chart::{
    CHART_LEGEND_COLUMNS, CHART_LEGEND_SHARE, CHART_LEGEND_SIZES, CHART_MAX_AFFIX_CHARS,
    CHART_MAX_AXIS_BOUND, CHART_MAX_CATEGORIES, CHART_MAX_LABEL_BYTES, CHART_MAX_SERIES, ChartKind,
    ChartLegendPosition, ChartNumberFormat, ChartNumberMarks, ChartSeries, ChartSliceLabels,
    chart_default_series_color, format_chart_share, format_chart_share_in, format_chart_tick,
    format_chart_tick_in, format_chart_value, format_chart_value_in, pie_slice_weights,
};
pub(crate) use components::whole_group;
pub use components::{
    ComponentAspect, ComponentCopy, ComponentError, CopyMarks, CopyTotals,
    MAX_COMPONENT_COPY_OBJECTS, MAX_COMPONENT_COPY_TRIGGERS, MAX_COMPONENT_OBJECTS, MAX_COMPONENTS,
};
pub use custom_buttons::{
    CustomButton, CustomButtonPlace, CustomButtonStep, MAX_CUSTOM_BUTTON_LABEL_BYTES,
    MAX_CUSTOM_BUTTON_STEPS, MAX_CUSTOM_BUTTONS,
};
pub use languages::{
    CourseLanguage, LanguageFile, LanguagePart, MAX_COURSE_ID_CHARS, MAX_COURSE_LANGUAGES,
    MAX_LANGUAGE_MEDIA, MAX_LANGUAGE_NAME_CHARS, MAX_LANGUAGE_TEXTS, MAX_LANGUAGES_BYTES,
    MAX_TRANSLATION_BYTES, MAX_UNIT_ID_BYTES, ShownLanguage, Translation, language_part,
    match_language, same_language_tag,
};
pub use masters_play::{GuardVideo, GuardVideoSource};
pub use menu::{
    MAX_MENU_ENTRIES, MAX_MENU_LEVEL, MAX_MENU_TITLE_BYTES, MenuEntry, MenuNumbers, PlayerMenu,
};
pub use objects::{
    Align, AnimEffect, Animation, Autofit, BULLET_MAX_BYTES, BULLET_SCALE_MAX, BULLET_SCALE_MIN,
    BUTTON_SET_MAX_NAME, Bevel, BevelProfile, BulletIcon, ButtonIcon, ButtonIconPosition,
    CellBorders, ConnectorStyle, Cue, DEFAULT_MARKER_DOT_SIZE, DEFAULT_SLIDER_HANDLE_SIZE,
    DEFAULT_TAB_INTERVAL, DEFAULT_TIMER_DURATION_MS, DashStyle, Direction, DragSpec, Easing,
    Effect3d, Emphasis, EmphasisEffect, FRAME_THICKNESS_RANGE, FillStyle, FrameKind, Glow, Glue,
    GradientStop, HotspotObjectShape, ICON_MAX_NAME, ICON_MAX_PADDING, ICON_MAX_PATH,
    ICON_VIEW_BOX, IconBackground, IconBackgroundShape, IconStyle, InOut, InputKind,
    LOTTIE_MAX_SPEED, LOTTIE_MIN_SPEED, LineCap, LineEnd, LineHeight, LineJoin, Link, ListKind,
    MAX_3D_DEPTH, MAX_3D_PERSPECTIVE, MAX_3D_TILT, MAX_BEVEL_SIZE, MAX_CELL_MARGIN, MAX_CUES,
    MAX_EMPHASIS_PER_OBJECT, MAX_EMPHASIS_REPEAT, MAX_GLOW_SIZE, MAX_GRADIENT_STOPS,
    MAX_HIDDEN_BASE_OBJECT_ID_BYTES, MAX_HIDDEN_BASE_OBJECTS, MAX_INPUT_CHARS,
    MAX_MARKER_LABEL_WIDTH, MAX_MEDIA_CUTS, MAX_MEDIA_SPLITS, MAX_OBJECT_FRAME_SIZE,
    MAX_OUTLINE_WIDTH, MAX_PARAGRAPH_SPACING, MAX_RADIO_OPTIONS, MAX_REFLECTION_BLUR,
    MAX_REFLECTION_GAP, MAX_SCROLL_CONTENT_HEIGHT, MAX_SHADOW_BLUR, MAX_SHADOW_OFFSET,
    MAX_SHADOWS_PER_OBJECT, MAX_SLIDER_HANDLE_SIZE, MAX_SOFT_EDGE, MAX_STATE_EXTRAS,
    MAX_STATE_NAME_CHARS, MAX_STATE_SCALE, MAX_STATE_TRANSITION_MS, MAX_STATES_PER_OBJECT,
    MAX_TAB_INTERVAL, MAX_TAB_POS, MAX_TAB_STOPS, MAX_TEXT_SIZE, MAX_TIMELINE_DURATION_MS,
    MAX_TIMER_DURATION_MS, MAX_TRIM_MS, MIN_MARKER_LABEL_WIDTH, MIN_MEDIA_CUT_MS,
    MIN_MEDIA_KEPT_MS, MIN_RADIO_OPTIONS, MIN_SLIDER_HANDLE_SIZE, MIN_STATE_FRAME_SIZE,
    MIN_STATE_SCALE, MIN_TAB_INTERVAL, MOTION_CURVE_STEPS, MarkerIcon, MarkerLabelSide,
    MediaCompression, MediaCut, MeterStyle, MotionPath, MotionPathClock, MotionPathRestart,
    NumberScheme, Object, ObjectKind, Orientation, Outline, PARAGRAPH_MARGIN_MAX, PATH_MAX_POINTS,
    PATH_MIN_POINTS, PICTURE_ADJUST_LIMIT, Paragraph, ParagraphDirection, Path, PathPoint,
    PathStyle, PathSubpath, PictureAdjust, PictureFillMode, PictureFrame, PlaceholderKind, Point,
    REFLECTION_SIZE_RANGE, RadioOption, Recolor, Reflection, RevealShape,
    SPOTLIGHT_DEFAULT_OPACITY, SPOTLIGHT_DEFAULT_PADDING, SPOTLIGHT_MAX_PADDING, ScrollBar,
    Sequence, Shadow, ShadowLayer, ShapeKind, ShapeText, SpotlightHole, StateDef, StateExtra,
    StateExtraKind, TABLE_CELL_MARGIN, TABLE_MAX_AXIS, TABLE_MAX_CELLS, TABLE_MIN_FRACTION,
    TabStop, TabStopKind, TableBorders, TableCell, TablePreset, TableRow, TableStyle, TextRun,
    TimerFormat, Timing, Trim, VAlign, VideoControls, WEB_DEFAULT_ENTRY, WEB_MAX_BYTES,
    WEB_MAX_FILES, WebSource, clamp_frame_thickness, clamp_lottie_speed, clamp_opacity,
    clamp_panel_offset, clamp_slider_handle_size, clamp_soft_edge, clamp_state_frame,
    clamp_state_scale, clamp_state_transition_ms, d500, d1000, effective_slider_handle_size,
    format_timer_text, icon_fill, icon_padding, is_image_src, is_safe_media_path,
    is_timer_remaining_variable_on, is_valid_link_url, is_valid_web_entry,
    is_valid_web_folder_path, is_valid_web_url, normalize_rotation, normalize_table_fractions,
    path_frame_and_points, safe_clamp, safe_clamp_ord, snap_to_step, sort_and_repair_cues,
    table_cell_is_visible, table_cell_owners, table_fraction_offsets,
    timer_id_for_remaining_variable, timer_remaining_seconds, timer_remaining_variable,
    web_folder_within_caps,
};
pub use objects::{MAX_MEDIA_RATE, MIN_MEDIA_RATE, is_normal_media_rate, sane_media_rate};
pub use objects::{MAX_MOTION_REPEAT, MOTION_SPEED_RANGE};
pub use phone::{MAX_PHONE_ORDER, PhoneLayout, PhoneObject};
pub use player_size::PlayerSize;
pub use player_theme::{
    DEFAULT_PLAYER_RADIUS, MAX_PLAYER_RADIUS, PlayerColorSource, PlayerColors, PlayerTheme,
};
pub use questions::{
    CHOICE_PICTURE_MAX_ALT, Choice, ChoicePicture, DragItem, FeedbackMode, HotspotRegion,
    HotspotShape, MAX_COUNT, MatchPair, NumericAnswer, NumericCondition, ObjectFeedback, Question,
    QuestionKind, Scoring, WordBankSegment, format_numeric_value, language_uses_decimal_comma,
    word_bank_blanks_of, word_bank_segments, word_bank_text_with_gaps,
};
pub use quiz::{
    MAX_PASSING_POINTS, MAX_QUESTION_PENALTY, MAX_QUIZ_ATTEMPTS, MAX_QUIZ_SETS,
    MAX_QUIZ_TIME_LIMIT_S, MIN_QUIZ_TIME_LIMIT_S, QuestionDefaults, QuizSet, best_draw_total,
    draw_units,
};
pub use scope::PublishScope;
pub use theme::{
    ALL_THEME_COLOR_SLOTS, Baseline, ChromeMode, Color, DEFAULT_COLUMN_GAP, LIGHT_BAR_COLOR,
    LIGHT_BAR_TEXT_COLOR, MAX_COLUMN_GAP, MAX_LETTER_SPACING, MAX_PALETTE_COLORS,
    MAX_STACKED_LETTERS, MAX_TEXT_COLUMNS, MAX_TEXT_STYLES, MIN_LETTER_SPACING, NamedTextStyle,
    OPTIONAL_THEME_COLOR_SLOTS, PaletteColor, TextCaps, TextDirection, TextInsets, TextStyle,
    Theme, ThemeColorSlot, UnderlineStyle, clamp_letter_spacing, default_accent_color,
    default_background_color, default_bar_color, default_bar_text_color, default_theme_font,
    default_theme_text_color, effective_weight, nearest_weight, normalize_weight, run_weight,
};
pub use triggers::{
    Action, CmpOp, CompletionStatus, Condition, Event, MAX_APPENDED_TEXT_BYTES,
    MAX_JAVASCRIPT_BYTES, MAX_ROUND_DECIMALS, OtherLayers, PlayerButton, RANDOM_BOUND_LIMIT,
    RandomBound, RandomRange, SlideTarget, TimelineTarget, Trigger, TriggerOrigin,
    URL_WINDOW_RANGE, UrlWindow, ValueSource, VarOp, objects_asked_visited, round_decimals,
};
pub use types::{
    AUTO_BUILTIN_STATES, BACKGROUND_AUDIO_ID, BUILTIN_STATES, BackgroundAudio, BankDraw,
    BaseSlideView, BuiltinCursor, CHROME_STRINGS, CURSOR_MAX_DRAW_PX, Comment, CommentStatus,
    Course, CropRect, DefaultShapeStyle, EditorSettings, ExternalLrsSettings, FontFace, FontStyle,
    GlossaryEntry, Group, Guide, Layer, LayerPresentation, LmsStatus, MAX_COMMENT_DATE_CHARS,
    MAX_COMMENT_ID_CHARS, MAX_COMMENT_REVIEWER_BYTES, MAX_COMMENT_TEXT_BYTES, MAX_COMMENTS,
    MAX_FONT_FACES, MAX_FONT_FAMILY_CHARS, MAX_LANGUAGE_TAG_BYTES, MIN_IMAGE_QUALITY, NavMode,
    NextRequirement, PlayerLayout, PlayerSettings, PublishSettings, QuestionBank, QuizSettings,
    QuizTracking, RandomStart, Rect, Resource, ResourceTarget, ResumeMode, RevisitMode,
    SCHEMA_VERSION, Scene, SeekMode, SeekbarBehaviour, Size, Slide, SlideCue, SlideCursor,
    SlidePlayerOverrides, SlidesViewedTracking, TrackingMode, TrackingSettings, Transition,
    TransitionEffect, VALID_TRIGGER_KEYS, Value, ValueKind, VariableDef, chrome_string_default,
    fill, is_auto_builtin_state, is_language_tag_valid, is_valid_trigger_key, placeholders,
};
pub use web_url::{
    VideoHost, embed_referrer_policy, normalize_web_url, video_host, video_watch_url,
    youtube_embed_id,
};
