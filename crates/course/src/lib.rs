//! CourseCraft document model (L1): pure data, no behaviour beyond lookup and
//! validation. The authoritative description is `docs/spec/course-model.md`;
//! trigger semantics live in `docs/spec/triggers.md`.
//!
//! The model serialises to the `course.json` inside a `.ccraft` project. Every
//! field that is not required has a serde default so hand-written and
//! agent-written courses stay short.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

mod accepted_checks;
mod audit;
mod audit_fix;
mod builtins;
pub mod button_states;
pub mod caption_style;
pub mod caption_time;
mod caption_tracks;
mod chart;
pub mod clip_map;
mod connector_route;
mod contrast_fix;
mod course_map;
mod design;
mod diff;
pub mod effects;
mod feedback_layouts;
mod fonts_used;
#[cfg(test)]
mod hunt_m116_a_tests;
pub mod issue_path;
mod language_media;
mod language_names;
#[cfg(test)]
mod language_tests;
mod layer_loops;
mod learner_prefs;
pub mod logic_guard;
mod media;
mod media_edit;
mod model;
mod motion_shapes;
#[cfg(test)]
mod motion_timing_tests;
mod named_styles;
mod narration;
mod off_slide;
mod old_files;
pub mod outline;
mod phone_layout;
mod player_labels;
mod player_settings;
pub mod question_layout;
pub mod recolor;
mod retheme;
pub mod scaffold;
mod schema_version;
mod slide_navigation;
mod text_levels;
mod text_scroll;
pub use scaffold::feedback_body_object_id;
mod object_words;
mod shapes;
pub mod strings;
mod symbol_table;
pub mod symbols;
pub mod table_style;
pub mod text;
mod theme_pack;
pub mod transcript;
pub mod transcript_sync;
mod trigger_words;
mod uid;
mod validate;
mod variable_refs;

pub use builtins::{
    BUILTINS, Builtin, BuiltinGroup, builtin_variable_kind, language_is_right_to_left,
    normalize_language_tag,
};
pub use button_states::{default_button_states, default_selected_state};
pub use caption_style::{
    CaptionBackground, CaptionPosition, CaptionPrefs, CaptionSize, CaptionStyle,
    MAX_CAPTION_FONT_PX, ResolvedCaption, resolve_caption_style,
};
pub use caption_tracks::{
    CaptionLanguage, CaptionLanguageOption, CaptionTrack, MAX_CAPTION_TRACK_NAME_CHARS,
    MAX_CAPTION_TRACKS, apply_caption_parts, caption_language_index, caption_languages,
    remove_captions_off,
};
pub use chart::{
    CHART_MIN_COLOR_DISTANCE, ChartCells, ChartData, ChartDataSeries, InvalidChartNumber,
    chart_color_distance, chart_colors, chart_colors_on, chart_data_to_tsv, chart_fill_colors,
    chart_legend_may_overflow, chart_own_colors, parse_chart_cell, parse_chart_cells,
    parse_chart_number, read_chart_block, read_chart_cells,
};
pub use clip_map::{ClipMap, MediaRange};
pub use connector_route::{
    CONNECTOR_MIN_LEAD, connector_site, connector_site_direction, route_connector,
};
pub use design::{
    Assignment, BUILTIN_DESIGN_KEYS, ContentKind, Fit, Shortfall, builtin_design_key, design_fit,
    frames_in_reading_order, is_builtin_design_id_for,
};
pub use effects::{
    DISTANCE_RANGE, EFFECTS, EMPHASIS, EffectCategory, EffectDef, EffectOptionDef, EmphasisDef,
    FALLBACK_EFFECT, FALLBACK_EMPHASIS, OPTION_FIELDS, SPOTLIGHT_EFFECTS, SpotlightEffectDef,
    TRANSITIONS, TURN_RANGE, TransitionDef, effect_def, emphasis_def, spotlight_effect_def,
    transition_def,
};
pub use learner_prefs::{LearnerPrefs, TextSize};
pub use narration::{
    MAX_NARRATION_CHARS, MAX_NARRATION_VOICE_CHARS, NARRATION_SPEED_RANGE, Narration, SpeechEngine,
    narration_follows_component, outdated_narrations,
};
pub use text_levels::{
    LevelLook, LevelLooks, TEXT_LEVELS, TextLevel, has_levels, level_looks, move_looks,
};
pub use text_scroll::MAX_TEXT_SCROLL_HEIGHT;
pub use variable_refs::{
    rename_variable, rename_variable_reporting_skipped, variable_use_counts, visit_variable_fields,
    visit_variable_fields_mut,
};

pub use course_map::{
    CourseMap, MapEdge, MapEdgeKind, MapScene, MapSlide, course_map, describe_condition,
};

pub use caption_time::{retime_webvtt, retime_webvtt_through_edits};
pub use diff::{Change, ChangeKind, MediaHashes, diff, diff_with_media};
pub use feedback_layouts::{FEEDBACK_LAYOUTS_ID, FeedbackKind};
pub use fonts_used::{all_used_font_families, used_font_weights};
pub use media::{
    MediaOwner, MediaRef, MediaRole, MediaScope, SlideContainer, font_licence_keys, media_url,
    media_url_src, percent_encode_url_path, referenced_media_keys, transcript_sidecar_keys,
    visit_course_media, visit_language_media, visit_object_media, visit_slide_media,
};
pub use media_edit::{
    EditSegment, EditTimeMap, MAX_GAIN, MAX_MEDIA_EDIT_DURATION_MS, MAX_MEDIA_EDITS,
    MAX_SILENCE_MS, MediaEdit, map_file_ms_through_edits, validate_media_edits,
};
pub use named_styles::{
    BUILTIN_TEXT_STYLES, StyleLink, all_text_styles, apply_named_style, builtin_text_style,
    clear_run_look, fold_shared_run_look, is_builtin_text_style, style_link, style_of_text_box,
    text_style_by_id,
};
pub use object_words::{
    ENGLISH as ENGLISH_NAME_WORDS, NameWords, group_name_in, kind_name, name_without_author_in,
    object_name_in,
};
pub use recolor::{RecolorError, count_color_uses, normalize_hex, recolor_course, same_rgb};
pub use retheme::{
    DesignContrastSnapshot, ThemeReport, apply_theme, apply_theme_with, design_contrast_snapshot,
    fix_design_contrast,
};
pub use theme_pack::{
    MAX_PACK_MASTERS, MAX_PACK_TEMPLATES, MAX_PACK_VARIANTS, PACK_FORMAT_VERSION, PackColors,
    PackDescription, PackVariant, is_plain_link_url, pack_variant_issues,
    required_pack_format_version, shown_plainly, theme_pack_course_issues, theme_pack_media_keys,
};
pub use transcript::{
    MAX_TRANSCRIPT_BYTES, MAX_TRANSCRIPT_WORDS, MAX_WORD_CHARS, SentenceSpan,
    TRANSCRIPT_SCHEMA_VERSION, TRANSCRIPT_SIDECAR_SUFFIX, Transcript, TranscriptError,
    TranscriptWord, parse_transcript, retime_transcript, sentence_spans, to_transcript_json,
    transcript_sidecar_src, words_to_webvtt_cues,
};
pub use transcript_sync::{
    SyncProposal, SyncTarget, clip_transcript_segments, plan_sync, plan_sync_segmented,
};
/// The program version and course format this build reads and writes. The web player carries
/// it, and publishing looks for it in the player's file.
pub const FORMAT_STAMP: &str = concat!(
    "coursecraft-format:",
    env!("CARGO_PKG_VERSION"),
    ":",
    env!("COURSECRAFT_FORMAT"),
    ";"
);

pub use trigger_words::{
    condition_sentence, custom_button_sentences, navigation_sentences, trigger_sentence,
};

pub use accepted_checks::{
    AcceptedCheck, CHECKS_FILE, CHECKS_SCHEMA_VERSION, MAX_ACCEPTED_CHECKS, MAX_CHECK_ID_BYTES,
    MAX_CHECK_OBJECTS, MAX_CHECK_REF_BYTES, MAX_CHECKS_BYTES, MAX_FINGERPRINT_BYTES,
    accepted_check_for, canonical_check_objects, finding_fingerprint, parse_accepted_checks,
    prune_accepted_checks, serialize_accepted_checks,
};
pub use audit::{
    AuditFinding, AuditReport, AuditSeverity, BUTTON_DARK_INK, ContrastCheck, ContrastStatus,
    LARGE_BOLD_PX, LARGE_CONTRAST, LARGE_TEXT_PX, MANUAL_CHECKS, MIN_TARGET_PX, MIN_TEXT_PX,
    NORMAL_CONTRAST, Rgba, button_default_style, button_label_color, check_selection_contrast,
    contrast_passes, contrast_ratio, effective_slide_background, is_large_text, legible_ink,
    parse_color, relative_luminance, word_bank_sentence_ink,
};

pub use audit_fix::{
    AuditFix, AuditFixKind, AuditFixOutcome, AuditFixRequest, AuditRepair, AuditSkip, AuditTarget,
    contrast_places as audit_contrast_places, count_safe_audit_fixes, fix_accessibility,
    safe_audit_fixes, suggest_audit_fix, suggest_audit_fix_for, suggest_audit_fix_with_contrast,
};

pub use contrast_fix::{
    ContrastChange, ContrastFix, ContrastPair, ContrastPlace, fix_contrast, nearest_readable,
};

pub use language_media::{
    LanguageFileState, MediaSlot, apply_language_media, language_file_state, language_media_slots,
    media_slot_role, slide_media_slots,
};
pub use language_names::{known_languages, language_english_name, language_own_name};
pub use logic_guard::{LogicFix, suggest_logic_fix};
pub use model::MAX_LANGUAGE_TAG_BYTES;
pub use model::{
    ALL_THEME_COLOR_SLOTS, AUTO_BUILTIN_STATES, Action, Align, AnimEffect, Animation, Autofit,
    BACKGROUND_AUDIO_ID, BUILTIN_STATES, BULLET_MAX_BYTES, BULLET_SCALE_MAX, BULLET_SCALE_MIN,
    BUTTON_SET_MAX_NAME, Backdrop, BackgroundAudio, BackgroundLayer, BankDraw, BaseSlideView,
    Baseline, Bevel, BevelProfile, BlendMode, BuiltinCursor, BulletIcon, ButtonIcon,
    ButtonIconPosition, CHART_LEGEND_COLUMNS, CHART_LEGEND_SHARE, CHART_LEGEND_SIZES,
    CHART_MAX_AFFIX_CHARS, CHART_MAX_AXIS_BOUND, CHART_MAX_CATEGORIES, CHART_MAX_LABEL_BYTES,
    CHART_MAX_SERIES, CHOICE_PICTURE_MAX_ALT, CHROME_STRINGS, CURSOR_MAX_DRAW_PX, CellBorders,
    ChartKind, ChartLegendPosition, ChartNumberFormat, ChartNumberMarks, ChartSeries,
    ChartSliceLabels, Choice, ChoicePicture, ChromeMode, CmpOp, Color, Comment, CommentStatus,
    CompletionStatus, ComponentAspect, ComponentCopy, ComponentError, Condition, ConnectorStyle,
    CopyMarks, CopyTotals, Course, CropRect, Cue, DEFAULT_COLUMN_GAP, DEFAULT_MARKER_DOT_SIZE,
    DEFAULT_PLAYER_RADIUS, DEFAULT_SLIDER_HANDLE_SIZE, DEFAULT_TAB_INTERVAL,
    DEFAULT_TIMER_DURATION_MS, DashStyle, DefaultShapeStyle, Direction, DragItem, DragSpec, Easing,
    EditorSettings, Effect3d, Emphasis, EmphasisEffect, Event, ExternalLrsSettings,
    FRAME_THICKNESS_RANGE, FeedbackMode, FillStyle, FontFace, FontStyle, FrameKind, GlossaryEntry,
    Glow, Glue, GradientStop, Group, GuardVideo, GuardVideoSource, Guide, HotspotObjectShape,
    HotspotRegion, HotspotShape, ICON_MAX_NAME, ICON_MAX_PADDING, ICON_MAX_PATH, ICON_VIEW_BOX,
    IconBackground, IconBackgroundShape, IconStyle, InOut, InputKind, LIGHT_BAR_COLOR,
    LIGHT_BAR_TEXT_COLOR, LOTTIE_MAX_SPEED, LOTTIE_MIN_SPEED, Layer, LayerPresentation, LineCap,
    LineEnd, LineHeight, LineJoin, Link, ListKind, LmsStatus, MAX_3D_DEPTH, MAX_3D_PERSPECTIVE,
    MAX_3D_TILT, MAX_APPENDED_TEXT_BYTES, MAX_BACKDROP_BLUR, MAX_BACKDROPS_PER_SLIDE,
    MAX_BACKGROUND_LAYERS, MAX_BEVEL_SIZE, MAX_CELL_MARGIN, MAX_COLUMN_GAP, MAX_COMMENT_DATE_CHARS,
    MAX_COMMENT_ID_CHARS, MAX_COMMENT_REVIEWER_BYTES, MAX_COMMENT_TEXT_BYTES, MAX_COMMENTS,
    MAX_COMPONENT_COPY_OBJECTS, MAX_COMPONENT_COPY_TRIGGERS, MAX_COMPONENT_OBJECTS, MAX_COMPONENTS,
    MAX_COUNT, MAX_CUES, MAX_EMPHASIS_PER_OBJECT, MAX_EMPHASIS_REPEAT, MAX_FONT_FACES,
    MAX_FONT_FAMILY_CHARS, MAX_GLOW_SIZE, MAX_GRADIENT_STOPS, MAX_HIDDEN_BASE_OBJECT_ID_BYTES,
    MAX_HIDDEN_BASE_OBJECTS, MAX_INPUT_CHARS, MAX_JAVASCRIPT_BYTES, MAX_LETTER_SPACING,
    MAX_MARKER_LABEL_WIDTH, MAX_MEDIA_CUTS, MAX_MEDIA_SPLITS, MAX_MENU_ENTRIES, MAX_MENU_LEVEL,
    MAX_MENU_TITLE_BYTES, MAX_OBJECT_FRAME_SIZE, MAX_OUTLINE_WIDTH, MAX_PALETTE_COLORS,
    MAX_PARAGRAPH_SPACING, MAX_PASSING_POINTS, MAX_PLAYER_RADIUS, MAX_QUESTION_PENALTY,
    MAX_QUIZ_ATTEMPTS, MAX_QUIZ_SETS, MAX_QUIZ_TIME_LIMIT_S, MAX_RADIO_OPTIONS,
    MAX_REFLECTION_BLUR, MAX_REFLECTION_GAP, MAX_ROUND_DECIMALS, MAX_SCROLL_CONTENT_HEIGHT,
    MAX_SHADOW_BLUR, MAX_SHADOW_OFFSET, MAX_SHADOWS_PER_OBJECT, MAX_SLIDER_HANDLE_SIZE,
    MAX_SOFT_EDGE, MAX_STACKED_LETTERS, MAX_STATE_EXTRAS, MAX_STATE_NAME_CHARS, MAX_STATE_SCALE,
    MAX_STATE_TRANSITION_MS, MAX_STATES_PER_OBJECT, MAX_TAB_INTERVAL, MAX_TAB_POS, MAX_TAB_STOPS,
    MAX_TEXT_COLUMNS, MAX_TEXT_SIZE, MAX_TEXT_STYLES, MAX_TIMELINE_DURATION_MS,
    MAX_TIMER_DURATION_MS, MAX_TRIM_MS, MIN_IMAGE_QUALITY, MIN_LETTER_SPACING,
    MIN_MARKER_LABEL_WIDTH, MIN_MEDIA_CUT_MS, MIN_MEDIA_KEPT_MS, MIN_QUIZ_TIME_LIMIT_S,
    MIN_RADIO_OPTIONS, MIN_SLIDER_HANDLE_SIZE, MIN_STATE_FRAME_SIZE, MIN_STATE_SCALE,
    MIN_TAB_INTERVAL, MOTION_CURVE_STEPS, MarkerIcon, MarkerLabelSide, MatchPair, MediaCompression,
    MediaCut, MenuEntry, MenuNumbers, MeterStyle, MotionPath, MotionPathClock, MotionPathRestart,
    NamedTextStyle, NavMode, NextRequirement, NumberScheme, NumericAnswer, NumericCondition,
    OPTIONAL_THEME_COLOR_SLOTS, Object, ObjectFeedback, ObjectKind, Orientation, Outline,
    PARAGRAPH_MARGIN_MAX, PATH_MAX_POINTS, PATH_MIN_POINTS, PICTURE_ADJUST_LIMIT, PaletteColor,
    Paragraph, ParagraphDirection, Path, PathPoint, PathStyle, PathSubpath, PictureAdjust,
    PictureFillMode, PictureFrame, PlaceholderKind, PlayerButton, PlayerColorSource, PlayerColors,
    PlayerLayout, PlayerMenu, PlayerSettings, PlayerTheme, Point, PublishScope, PublishSettings,
    Question, QuestionBank, QuestionDefaults, QuestionKind, QuizSet, QuizSettings, QuizTracking,
    RANDOM_BOUND_LIMIT, REFLECTION_SIZE_RANGE, RadioOption, RandomBound, RandomRange, RandomStart,
    Recolor, Rect, Reflection, Resource, ResourceTarget, ResumeMode, RevealShape, RevisitMode,
    SCHEMA_VERSION, SPOTLIGHT_DEFAULT_OPACITY, SPOTLIGHT_DEFAULT_PADDING, SPOTLIGHT_MAX_PADDING,
    Scene, Scoring, ScrollBar, SeekMode, SeekbarBehaviour, Sequence, Shadow, ShadowLayer,
    ShapeKind, ShapeText, Size, Slide, SlideCue, SlideCursor, SlidePlayerOverrides, SlideTarget,
    SlidesViewedTracking, SpotlightHole, StateDef, StateExtra, StateExtraKind, TABLE_CELL_MARGIN,
    TABLE_MAX_AXIS, TABLE_MAX_CELLS, TABLE_MIN_FRACTION, TabStop, TabStopKind, TableBorders,
    TableCell, TablePreset, TableRow, TableStyle, TextCaps, TextDirection, TextInsets, TextRun,
    TextStyle, Theme, ThemeColorSlot, TimelineTarget, TimerFormat, Timing, TrackingMode,
    TrackingSettings, Transition, TransitionEffect, Trigger, TriggerOrigin, Trim, UnderlineStyle,
    VALID_TRIGGER_KEYS, VAlign, Value, ValueKind, ValueSource, VarOp, VariableDef, VideoControls,
    VideoHost, WEB_DEFAULT_ENTRY, WEB_MAX_BYTES, WEB_MAX_FILES, WebSource, WordBankSegment,
    best_draw_total, chart_default_series_color, chrome_string_default, clamp_frame_thickness,
    clamp_letter_spacing, clamp_lottie_speed, clamp_opacity, clamp_panel_offset,
    clamp_slider_handle_size, clamp_soft_edge, clamp_state_frame, clamp_state_scale,
    clamp_state_transition_ms, d500, d1000, default_accent_color, default_background_color,
    default_bar_color, default_bar_text_color, default_theme_font, default_theme_text_color,
    draw_units, effective_slider_handle_size, effective_weight, embed_referrer_policy, fill,
    format_chart_share, format_chart_share_in, format_chart_tick, format_chart_tick_in,
    format_chart_value, format_chart_value_in, format_numeric_value, format_timer_text, icon_fill,
    icon_padding, is_auto_builtin_state, is_image_src, is_language_tag_valid, is_safe_media_path,
    is_timer_remaining_variable_on, is_valid_link_url, is_valid_trigger_key, is_valid_web_entry,
    is_valid_web_folder_path, is_valid_web_url, language_uses_decimal_comma, nearest_weight,
    normalize_rotation, normalize_table_fractions, normalize_web_url, normalize_weight,
    objects_asked_visited, path_frame_and_points, pie_slice_weights, placeholders, round_decimals,
    run_weight, safe_clamp, safe_clamp_ord, snap_to_step, sort_and_repair_cues,
    table_cell_is_visible, table_cell_owners, table_fraction_offsets,
    timer_id_for_remaining_variable, timer_remaining_seconds, timer_remaining_variable, video_host,
    video_watch_url, web_folder_within_caps, word_bank_blanks_of, word_bank_segments,
    word_bank_text_with_gaps, youtube_embed_id,
};
pub use model::{
    CourseLanguage, LanguageFile, LanguagePart, MAX_COURSE_ID_CHARS, MAX_COURSE_LANGUAGES,
    MAX_LANGUAGE_MEDIA, MAX_LANGUAGE_NAME_CHARS, MAX_LANGUAGE_TEXTS, MAX_LANGUAGES_BYTES,
    MAX_TRANSLATION_BYTES, MAX_UNIT_ID_BYTES, ShownLanguage, Translation, language_part,
    match_language, same_language_tag,
};
pub use model::{
    CustomButton, CustomButtonPlace, CustomButtonStep, MAX_CUSTOM_BUTTON_LABEL_BYTES,
    MAX_CUSTOM_BUTTON_STEPS, MAX_CUSTOM_BUTTONS, PlayerSize,
};
pub use model::{MAX_MEDIA_RATE, MIN_MEDIA_RATE, is_normal_media_rate, sane_media_rate};
pub use model::{MAX_MOTION_REPEAT, MOTION_SPEED_RANGE};
pub use model::{MAX_PHONE_ORDER, PhoneLayout, PhoneObject};
pub use model::{OtherLayers, URL_WINDOW_RANGE, UrlWindow};
pub use motion_shapes::{
    BendHandle, MOTION_MAX_POINTS, MOTION_PRESET_SIZE, MOTION_PRESET_SIZE_RANGE, MotionControls,
    MotionPreset, MotionShape, simplify_to_curves,
};
pub use off_slide::{OffSlideObject, off_slide_summary, off_slide_unreachable_objects};
pub use old_files::{present_text_id, update_old_json};
pub use outline::{
    CourseOutline, MAX_BODY_LINES, MAX_CHOICES, MAX_LINE_BYTES, MAX_OUTLINE_SLIDES, OutlineChoice,
    OutlineProblem, OutlineQuestion, OutlineScene, OutlineSlide, outline_from_markdown,
};
pub use phone_layout::{
    PHONE_WINDOW_POINTS, PhoneBlock, PhoneBlockKind, PhoneFallback, PhoneMetrics, PhonePlaced,
    PhonePlan, PhoneSheet, PhoneWhy, is_phone_window, phone_bad_orders, phone_beside_slide,
    phone_column_wanted, phone_fallback, phone_hidden_videos, phone_hidden_way_on, phone_plan,
    phone_plan_at_rest, phone_plan_natural_at_rest, phone_plan_prejoin_at_rest,
    phone_plan_prejoin_natural_at_rest, phone_small_text, phone_tight_labels, place_blocks,
};
pub use player_labels::{player_label, player_label_language};
pub use player_settings::{
    MAX_PLAYER_PRESET_BYTES, PLAYER_PRESET_VERSION, PlayerOverrideField, PlayerOverrideUse,
    PlayerPreset, PresetMenu,
};
pub use shapes::{
    AdjustSpec, SHAPE_CATALOG, ShapeCategory, ShapeInfo, adjust_defaults, adjust_spec,
    clamp_adjust, shape_allows_text, shape_info, shape_is_adjustable, shape_kind_for_ooxml,
    shape_label, shape_text_on_fill,
};
pub use strings::{
    Hit, Location, MAX_HITS, PLAYER_LABEL_PREFIX, ReplaceOutcome, StringItem, StringTarget,
    course_string_locations, course_strings, find_in_course, find_matches,
    parse_formatted_reference_at, parse_variable_reference_at, player_label_strings,
    replace_in_target, snippet, string_mut, variable_reference_name, variable_reference_spans,
    visit_text_runs,
};
pub use table_style::{CellLook, CellPlace, TABLE_PRESETS, TableStyleOptions, cell_look};
pub use text::{
    CaseChange, MAX_BULLET_PARAGRAPHS, MAX_PARAGRAPH_STARTS, TextRunPatch, align_paragraph_starts,
    align_paragraphs, apply_link_to_range, apply_style_to_range, apply_style_to_range_with_base,
    apply_text_edit, bullet_paragraph_count, bullet_paragraph_lines, bullet_paragraph_texts,
    change_case_in_range, clear_formatting_in_range, even_paragraph_starts_ms, normalize_runs,
    paragraph_range_at, paragraphs_for, resolve_paragraph_start_ms, split_font_weight,
};
pub use uid::{SlideIdentities, stable_uid};
pub use validate::{
    Issue, MAX_CONDITION_DEPTH, NO_RESULT_WARNING, Severity, ValidationCache,
    is_missing_slide_reference_issue,
};

/// Maximum characters taken from a slide's title placeholder when updating
/// `Slide.title` automatically. Matches the 200-character limit used by
/// PPTX, SCORM and question title extraction.
pub const MAX_SLIDE_TITLE_FROM_TEXT_CHARS: usize = 200;

/// Whether `title` is an automatic placeholder name (`""`, `"Untitled"`,
/// `"Untitled slide"`, or `"Slide <digits>"`).
#[must_use]
pub fn is_automatic_slide_title(title: &str) -> bool {
    let trimmed = title.trim();
    if trimmed.is_empty() || trimmed == "Untitled" || trimmed == "Untitled slide" {
        return true;
    }
    trimmed
        .strip_prefix("Slide ")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

/// Plain text of an [`ObjectKind::Text`] object: joins `runs` texts when `runs`
/// is non-empty, else returns `text`. Returns `None` for other object kinds.
#[must_use]
pub fn object_text_plain(kind: &ObjectKind) -> Option<String> {
    match kind {
        ObjectKind::Text { text, runs, .. } => {
            if runs.is_empty() {
                Some(text.clone())
            } else {
                Some(runs.iter().map(|r| r.text.as_str()).collect())
            }
        }
        ObjectKind::Chart { title, .. } => title.clone(),
        _ => None,
    }
}

/// The words an object shows, whatever its kind: [`object_text_plain`], and the text in a
/// shape or drawing, or on a button. Returns `None` when it has none.
#[must_use]
pub fn object_words(kind: &ObjectKind) -> Option<String> {
    let text = match kind {
        ObjectKind::Shape { text, .. } => text.as_ref(),
        ObjectKind::Path { path } => path.text.as_ref(),
        _ => None,
    };
    let words = match kind {
        ObjectKind::Button { label, .. } => Some(label.clone()),
        _ => match text {
            Some(text) if text.runs.is_empty() => Some(text.text.clone()),
            Some(text) => Some(text.runs.iter().map(|run| run.text.as_str()).collect()),
            None => object_text_plain(kind),
        },
    };
    words.filter(|words| !words.trim().is_empty())
}

/// Normalise `raw` text for use as a slide title: collapses line breaks and runs
/// of whitespace to single ASCII spaces, trims, and cuts at
/// [`MAX_SLIDE_TITLE_FROM_TEXT_CHARS`] characters (trimming any trailing space
/// left by truncation). Returns `None` when blank. Keeps `%variable%` as typed.
#[must_use]
pub fn normalize_slide_title_from_text(raw: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars_used = 0usize;
    for word in raw.split_whitespace() {
        if chars_used > 0 {
            if chars_used >= MAX_SLIDE_TITLE_FROM_TEXT_CHARS {
                break;
            }
            out.push(' ');
            chars_used += 1;
        }
        for ch in word.chars() {
            if chars_used >= MAX_SLIDE_TITLE_FROM_TEXT_CHARS {
                break;
            }
            out.push(ch);
            chars_used += 1;
        }
        if chars_used >= MAX_SLIDE_TITLE_FROM_TEXT_CHARS {
            break;
        }
    }
    let trimmed = out.trim_end();
    if trimmed.is_empty() {
        None
    } else if trimmed.len() == out.len() {
        Some(out)
    } else {
        Some(trimmed.to_owned())
    }
}

/// One place in a course that uses a media file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaReference {
    /// The media key (`src`) the course points at. A web folder's key ends in
    /// `/` and stands for every file under that folder.
    pub src: String,
    /// Human label such as `Slide 3 › Logo`.
    pub place: String,
    /// The slide that owns the reference, if any.
    pub slide: Option<String>,
    /// The object that owns the reference, if any.
    pub object: Option<String>,
}

/// Every media reference in a course, in play order then masters, templates
/// and banks.
///
/// Objects contribute their image, audio, video and Lottie sources, captions,
/// picture fills and state sources. Course fonts, background audio and web
/// folders are included too. A web folder contributes one reference to its
/// `web/<name>/` prefix, which every file under it matches.
#[must_use]
pub fn media_references(course: &Course) -> Vec<MediaReference> {
    use std::fmt::Write as _;

    let mut out = Vec::new();
    visit_course_media(course, MediaScope::AllIncludingTemplates, &mut |r| {
        if r.role != MediaRole::WebFolder && r.src.is_empty() {
            return;
        }
        let src = if r.role == MediaRole::WebFolder {
            format!("{}/", r.src)
        } else {
            r.src.to_owned()
        };
        let (place, slide, object) = match r.owner {
            MediaOwner::Font { family } => {
                let name = if family.trim().is_empty() {
                    r.src
                } else {
                    family
                };
                (format!("Fonts › {name}"), None, None)
            }
            MediaOwner::BackgroundAudio => ("Course › Background audio".to_owned(), None, None),
            MediaOwner::PlayerLogo => ("Course › Player logo".to_owned(), None, None),
            MediaOwner::PlayerCover => ("Course › Course image".to_owned(), None, None),
            MediaOwner::PlayerBackdrop => {
                ("Course › Picture around the slide".to_owned(), None, None)
            }
            MediaOwner::Resource { title, .. } => (format!("Resources › {title}"), None, None),
            MediaOwner::Language { language, slot } => {
                let slide = slot
                    .strip_prefix("slide/")
                    .and_then(|rest| rest.split_once('/'));
                let object = slide
                    .and_then(|(_, rest)| rest.strip_prefix("object/"))
                    .and_then(|rest| rest.split_once('/'));
                (
                    format!("Language {} › {slot}", language.display_name()),
                    slide.map(|(id, _)| id.to_owned()),
                    object.map(|(id, _)| id.to_owned()),
                )
            }
            MediaOwner::DefaultShape => ("Course › Default shape".to_owned(), None, None),
            MediaOwner::SlideBackground { container, slide } => {
                let name = slide_place_name(&slide.title, &slide.id);
                let place = match container {
                    SlideContainer::SceneSlide { number } => format!("Slide {number}"),
                    SlideContainer::Master => format!("Master \"{name}\""),
                    SlideContainer::Template => format!("Template \"{name}\""),
                    SlideContainer::Component => format!("Component \"{name}\""),
                    SlideContainer::FeedbackLayouts => "Feedback layouts".to_owned(),
                    SlideContainer::Bank { bank } => {
                        let bank_name = slide_place_name(&bank.title, &bank.id);
                        format!("Bank \"{bank_name}\" › {name}")
                    }
                    SlideContainer::Detached => name.to_owned(),
                };
                (
                    format!("{place} › Background"),
                    Some(slide.id.clone()),
                    None,
                )
            }
            MediaOwner::SlideCursor { container, slide } => {
                let name = slide_place_name(&slide.title, &slide.id);
                let place = match container {
                    SlideContainer::SceneSlide { number } => format!("Slide {number}"),
                    SlideContainer::Master => format!("Master \"{name}\""),
                    SlideContainer::Template => format!("Template \"{name}\""),
                    SlideContainer::Component => format!("Component \"{name}\""),
                    SlideContainer::FeedbackLayouts => "Feedback layouts".to_owned(),
                    SlideContainer::Bank { bank } => {
                        let bank_name = slide_place_name(&bank.title, &bank.id);
                        format!("Bank \"{bank_name}\" › {name}")
                    }
                    SlideContainer::Detached => name.to_owned(),
                };
                (
                    format!("{place} › Mouse cursor"),
                    Some(slide.id.clone()),
                    None,
                )
            }
            MediaOwner::ChoicePicture {
                container, slide, ..
            } => {
                let name = slide_place_name(&slide.title, &slide.id);
                let place = match container {
                    SlideContainer::SceneSlide { number } => format!("Slide {number}"),
                    SlideContainer::Master => format!("Master \"{name}\""),
                    SlideContainer::Template => format!("Template \"{name}\""),
                    SlideContainer::Component => format!("Component \"{name}\""),
                    SlideContainer::FeedbackLayouts => "Feedback layouts".to_owned(),
                    SlideContainer::Bank { bank } => {
                        let bank_name = slide_place_name(&bank.title, &bank.id);
                        format!("Bank \"{bank_name}\" › {name}")
                    }
                    SlideContainer::Detached => name.to_owned(),
                };
                (
                    format!("{place} › Answer picture"),
                    Some(slide.id.clone()),
                    None,
                )
            }
            MediaOwner::Object {
                container,
                slide,
                layer,
                object,
                state_name,
            } => {
                let mut place = match container {
                    SlideContainer::SceneSlide { number } => format!("Slide {number}"),
                    SlideContainer::Master => {
                        let name = slide.map_or("", |s| slide_place_name(&s.title, &s.id));
                        format!("Master \"{name}\"")
                    }
                    SlideContainer::Template => {
                        let name = slide.map_or("", |s| slide_place_name(&s.title, &s.id));
                        format!("Template \"{name}\"")
                    }
                    SlideContainer::Component => {
                        let name = slide.map_or("", |s| slide_place_name(&s.title, &s.id));
                        format!("Component \"{name}\"")
                    }
                    SlideContainer::FeedbackLayouts => "Feedback layouts".to_owned(),
                    SlideContainer::Bank { bank } => {
                        let name = slide_place_name(&bank.title, &bank.id);
                        format!("Bank \"{name}\"")
                    }
                    SlideContainer::Detached => slide.map_or_else(String::new, |s| {
                        slide_place_name(&s.title, &s.id).to_owned()
                    }),
                };
                if let Some(layer) = layer {
                    let _ = write!(
                        place,
                        " › Layer \"{}\"",
                        slide_place_name(&layer.name, &layer.id)
                    );
                }
                let _ = write!(place, " › {}", slide_place_name(&object.name, &object.id));
                if let Some(state_name) = state_name {
                    let _ = write!(place, " › State \"{state_name}\"");
                }
                (place, slide.map(|s| s.id.clone()), Some(object.id.clone()))
            }
        };
        out.push(MediaReference {
            src,
            place,
            slide,
            object,
        });
    });
    out
}

fn slide_place_name<'a>(title: &'a str, id: &'a str) -> &'a str {
    if title.is_empty() { id } else { title }
}

/// The `schema_version` of a course file when it is newer than this build reads.
fn newer_version(text: &str) -> Option<u64> {
    #[derive(serde::Deserialize)]
    struct Probe {
        schema_version: u64,
    }
    let probe: Probe = serde_json::from_str(text).ok()?;
    (probe.schema_version > u64::from(SCHEMA_VERSION)).then_some(probe.schema_version)
}

// Standalone StateDef and ObjectKind reads clamp immediately. During a full
// load defer those two repairs until we know the slide, object and state ids.
thread_local! {
    static LOADING_COURSE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct LoadingGuard(bool);

impl Drop for LoadingGuard {
    fn drop(&mut self) {
        LOADING_COURSE.set(self.0);
    }
}

impl Course {
    /// Parse a course from JSON text.
    ///
    /// # Errors
    /// Returns the serde error (with line/column) for malformed or unknown fields.
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        let newer = |version: u64| {
            <serde_json::Error as serde::de::Error>::custom(format!(
                "this course was made with a newer CourseCraft (format version {version}); \
                 update CourseCraft to open it"
            ))
        };
        let loading = LoadingGuard(LOADING_COURSE.replace(true));
        let parsed = serde_json::from_str::<Self>(text).or_else(|error| {
            // Only a file that does not read as it is can hold the shapes of an
            // earlier build. A newer one is not touched.
            if newer_version(text).is_some() {
                return Err(error);
            }
            let Ok(mut value) = serde_json::from_str::<serde_json::Value>(text) else {
                return Err(error);
            };
            if update_old_json(&mut value) {
                serde_json::from_value(value)
            } else {
                Err(error)
            }
        });
        drop(loading);
        match parsed {
            Ok(course) if course.schema_version > SCHEMA_VERSION => {
                Err(newer(u64::from(course.schema_version)))
            }
            Ok(mut course) => {
                old_files::update_course_language_text_ids(&mut course.languages);
                course.repair_objects(true);
                if course.schema_version == 1 && course.required_schema_version() == 2 {
                    course.schema_version = 2;
                }
                Ok(course)
            }
            // A newer file may use fields this build does not know, so say
            // that plainly instead of naming a field.
            Err(error) => Err(newer_version(text).map_or(error, newer)),
        }
    }

    /// Silently repair benign values that older CourseCraft versions or
    /// commands could write before stricter validation was added, so existing
    /// saved courses stay playable. Hostile values that no CourseCraft path
    /// could produce are left intact for [`Course::validate`] to reject.
    pub fn repair_legacy(&mut self) {
        self.repair_objects(false);
    }

    fn repair_objects(&mut self, loading: bool) {
        let slides = self
            .scenes
            .iter_mut()
            .flat_map(|scene| scene.slides.iter_mut())
            .chain(
                self.banks
                    .iter_mut()
                    .flat_map(|bank| bank.slides.iter_mut()),
            )
            .chain(self.masters.iter_mut())
            .chain(self.templates.iter_mut())
            .chain(self.feedback_layouts.iter_mut())
            .chain(self.components.iter_mut());
        for slide in slides {
            for (idx, layer) in slide.layers.iter_mut().enumerate() {
                if layer.name.trim().is_empty() {
                    layer.name = format!("Layer {}", idx + 1);
                }
            }
            // Importers (PowerPoint among them) could write a visual object with a zero
            // width or height. Validation now refuses those, so give the zero side 1 px.
            let objects = slide
                .objects
                .iter_mut()
                .chain(slide.layers.iter_mut().flat_map(|l| l.objects.iter_mut()));
            for object in objects {
                if loading {
                    self.editor.clamp_loaded_object(&slide.id, object);
                }
                let f = object.frame;
                if f.w.is_finite()
                    && f.h.is_finite()
                    && f.w >= 0.0
                    && f.h >= 0.0
                    && !validate::frame_dimensions_allowed(f, &object.kind)
                {
                    object.frame.w = f.w.max(1.0);
                    object.frame.h = f.h.max(1.0);
                }
            }
        }
    }

    /// Serialise to pretty JSON.
    ///
    /// Writes `schema_version: 1` when the course uses only features CourseCraft
    /// 0.22.1 can read, and `2` otherwise (see [`Course::required_schema_version`]).
    ///
    /// # Errors
    /// Only if a value cannot be represented in JSON (e.g. a non-finite number).
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&schema_version::CourseForSave::new(self))
    }

    /// Serialise to compact (single-line, no whitespace) JSON for published packages.
    ///
    /// Writes `schema_version` from [`Course::required_schema_version`].
    ///
    /// # Errors
    /// Only if a value cannot be represented in JSON (e.g. a non-finite number).
    pub fn to_json_compact(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(&schema_version::CourseForSave::new(self))
    }

    /// All slides in play order (scene order, then slide order). Masters and
    /// templates are never in play order.
    pub fn slides(&self) -> impl Iterator<Item = &Slide> {
        self.scenes.iter().flat_map(|s| s.slides.iter())
    }

    /// Play-order index of a slide id. Masters and templates have no index.
    #[must_use]
    pub fn slide_index(&self, id: &str) -> Option<usize> {
        self.slides().position(|s| s.id == id)
    }

    /// A slide the player can reach: slides in scenes, then bank slides.
    #[must_use]
    pub fn play_slide(&self, id: &str) -> Option<&Slide> {
        self.slides()
            .find(|s| s.id == id)
            .or_else(|| self.bank_slide(id))
    }

    /// Mutable counterpart to [`Course::play_slide`], searching scene slides
    /// then bank slides.
    #[must_use]
    pub fn play_slide_mut(&mut self, id: &str) -> Option<&mut Slide> {
        if self
            .scenes
            .iter()
            .any(|s| s.slides.iter().any(|sl| sl.id == id))
        {
            return self
                .scenes
                .iter_mut()
                .flat_map(|s| s.slides.iter_mut())
                .find(|s| s.id == id);
        }
        self.banks
            .iter_mut()
            .flat_map(|bank| bank.slides.iter_mut())
            .find(|s| s.id == id)
    }

    /// A slide master by id.
    #[must_use]
    pub fn master(&self, id: &str) -> Option<&Slide> {
        self.masters.iter().find(|s| s.id == id)
    }

    /// The parent master of `master` when it is a valid slide layout: its `master` names a
    /// top-level master (one with no `master` of its own) that is not itself. One level only:
    /// a missing parent, a deeper chain or a cycle gives `None` (validation warns), so
    /// resolution follows at most one step and a hostile file cannot loop.
    #[must_use]
    pub fn layout_parent(&self, master: &Slide) -> Option<&Slide> {
        let parent = self.master(master.master.as_deref()?)?;
        (parent.id != master.id && parent.master.is_none()).then_some(parent)
    }

    /// Whether `id` names a valid slide layout (see [`Course::layout_parent`]).
    #[must_use]
    pub fn is_layout(&self, id: &str) -> bool {
        self.master(id)
            .is_some_and(|m| self.layout_parent(m).is_some())
    }

    /// The valid layouts under top-level master `parent_id`, in `masters` order.
    pub fn layouts_of<'a>(&'a self, parent_id: &'a str) -> impl Iterator<Item = &'a Slide> + 'a {
        self.masters
            .iter()
            .filter(move |m| m.master.as_deref() == Some(parent_id) && m.id != parent_id)
            .filter(move |m| self.layout_parent(m).is_some())
    }

    /// The masters a slide that names `master_id` inherits, bottom first: the parent master
    /// then the layout, or just the master. Empty when it names none or a missing one.
    #[must_use]
    pub fn master_chain(&self, master_id: &str) -> Vec<&Slide> {
        let Some(m) = self.master(master_id) else {
            return Vec::new();
        };
        match self.layout_parent(m) {
            Some(parent) => vec![parent, m],
            None => vec![m],
        }
    }

    /// Every master a slide inherits, bottom first (parent, then layout; or the one master),
    /// each with whether its graphics are hidden on this slide: the slide's own
    /// `hide_master_graphics` hides all, a layout's hides its parent's. Hidden masters still
    /// contribute the triggers that name none of their objects (see
    /// [`Slide::master_triggers_kept`]).
    #[must_use]
    pub fn master_layers<'a>(&'a self, slide: &Slide) -> Vec<(&'a Slide, bool)> {
        let chain = slide
            .master
            .as_deref()
            .map_or_else(Vec::new, |id| self.master_chain(id));
        let layout_hides = chain.len() == 2 && chain[1].hide_master_graphics;
        let last = chain.len().saturating_sub(1);
        chain
            .into_iter()
            .enumerate()
            .map(|(i, m)| {
                let hidden = slide.hide_master_graphics || (layout_hides && i < last);
                (m, hidden)
            })
            .collect()
    }

    /// The masters that draw and play under a slide, bottom first (see
    /// [`Course::master_chain`]), with the slide's own hide flag applied.
    #[must_use]
    pub fn slide_masters(&self, slide: &Slide) -> Vec<&Slide> {
        self.slide_masters_with(slide.master.as_deref(), slide.hide_master_graphics)
    }

    /// [`Course::slide_masters`] with `master_id` standing in for the slide's master and
    /// `hide` for its `hide_master_graphics`. `hide` hides every master's objects; a layout
    /// that hides master graphics hides its parent's.
    #[must_use]
    pub fn slide_masters_with(&self, master_id: Option<&str>, hide: bool) -> Vec<&Slide> {
        if hide {
            return Vec::new();
        }
        let mut chain = master_id.map_or_else(Vec::new, |id| self.master_chain(id));
        if chain.len() == 2 && chain[1].hide_master_graphics {
            chain.remove(0);
        }
        chain
    }

    /// The placeholders a slide can fill, bottom first: those of the masters that draw under
    /// it ([`Course::slide_masters`]), a layout's placeholder replacing its parent's of the
    /// same id (the order stays the parent's). Empty when the slide hides master graphics.
    #[must_use]
    pub fn all_slide_placeholders<'a>(&'a self, slide: &Slide) -> Vec<&'a Object> {
        let mut out: Vec<&'a Object> = Vec::new();
        for master in self.slide_masters(slide) {
            for object in master.objects.iter().filter(|o| o.is_placeholder()) {
                match out.iter().position(|o| o.id == object.id) {
                    Some(i) => {
                        if let Some(slot) = out.get_mut(i) {
                            *slot = object;
                        }
                    }
                    None => out.push(object),
                }
            }
        }
        out
    }
    /// Layout placeholders remaining after this slide's removals.
    #[must_use]
    pub fn slide_placeholders<'a>(&'a self, slide: &Slide) -> Vec<&'a Object> {
        let mut out = self.all_slide_placeholders(slide);
        out.retain(|ph| !slide.hidden_placeholders.contains(&ph.id));
        out
    }

    /// The active, visible title placeholder on `slide`, if any: the layout's own
    /// title placeholder first, else the parent master's. Returns `None` when
    /// the slide hides master graphics or has no visible title placeholder.
    #[must_use]
    pub fn slide_title_placeholder(&self, slide: &Slide) -> Option<&Object> {
        self.slide_placeholders(slide)
            .into_iter()
            .rev()
            .find(|o| o.placeholder == Some(PlaceholderKind::Title) && !o.editor_hidden)
    }

    /// The base-layer text object on `slide` that fills its active visible
    /// title placeholder, if one exists.
    #[must_use]
    pub fn slide_title_object<'a>(&self, slide: &'a Slide) -> Option<&'a Object> {
        let ph = self.slide_title_placeholder(slide)?;
        slide.place_filler(&ph.id, PlaceholderKind::Title)
    }

    /// Normalised plain text of `slide`'s title-placeholder object, or `None`
    /// when there is no title placeholder object or its text is blank.
    #[must_use]
    pub fn slide_title_box_text(&self, slide: &Slide) -> Option<String> {
        let obj = self.slide_title_object(slide)?;
        let raw = object_text_plain(&obj.kind)?;
        normalize_slide_title_from_text(&raw)
    }

    pub fn slide_body_placeholder(&self, slide: &Slide) -> Option<&Object> {
        let placeholders = self.slide_placeholders(slide);
        [PlaceholderKind::Content, PlaceholderKind::Text]
            .into_iter()
            .find_map(|kind| {
                placeholders
                    .iter()
                    .copied()
                    .find(|o| !o.editor_hidden && o.placeholder == Some(kind))
            })
    }

    pub fn question_claimed_placeholder_ids(&self, slide: &Slide) -> Vec<String> {
        let Some(q) = &slide.question else {
            return Vec::new();
        };
        [
            self.slide_title_placeholder(slide)
                .filter(|_| q.layout_prompt_frame.is_some() && q.prompt_object.is_none()),
            self.slide_body_placeholder(slide)
                .filter(|_| q.answers_frame.is_some()),
        ]
        .into_iter()
        .flatten()
        .filter(|o| !slide.place_is_filled(&o.id))
        .map(|o| o.id.clone())
        .collect()
    }

    /// Shared by the editor command and the transient layout preview.
    pub fn fit_question_to_layout(&self, slide: &mut Slide, reset: bool) {
        let title = self.slide_title_placeholder(slide);
        let body = self.slide_body_placeholder(slide);
        let title_free = title.is_none_or(|o| !slide.place_is_filled(&o.id));
        let body_free = body.is_none_or(|o| !slide.place_is_filled(&o.id));
        let above_submit = body.and_then(|o| question_layout::clear_of_submit(slide, o.frame));
        let Some(q) = &mut slide.question else { return };
        if reset {
            q.frame = None;
            q.prompt_frame = None;
            q.rows_frame = None;
            for choice in &mut q.choices {
                choice.frame = None;
            }
        }
        let style = |o: &Object| match &o.kind {
            ObjectKind::Text { style, .. } => Some(style.clone()),
            _ => None,
        };
        if title_free && q.prompt_object.is_none() {
            q.layout_prompt_frame = title.map(|o| o.frame);
            q.prompt_style = title.and_then(style);
        }
        if body_free {
            if body.is_none() || q.frame.is_none() {
                q.answers_frame = body.map(|o| above_submit.unwrap_or(o.frame));
            }
            q.answer_style = body.and_then(style);
            if let Some(place) = body.map(|o| o.frame) {
                // Clear of the Submit button when there is room.
                if above_submit
                    .is_none_or(|clear| !question_layout::move_objects_into(slide, clear))
                {
                    question_layout::move_objects_into(slide, place);
                }
            }
        }
    }

    pub fn slide_question_title_text(&self, slide: &Slide) -> Option<String> {
        let q = slide.question.as_ref()?;
        if self
            .slide_title_object(slide)
            .is_some_and(|o| Some(&o.id) != q.prompt_object.as_ref())
            && self.slide_title_box_text(slide).is_some()
        {
            return None;
        }
        if let Some(id) = &q.prompt_object {
            let obj = slide.objects.iter().find(|o| &o.id == id)?;
            normalize_slide_title_from_text(&object_text_plain(&obj.kind)?)
        } else {
            normalize_slide_title_from_text(&q.prompt)
        }
    }

    pub fn slide_has_title_source(&self, slide: &Slide) -> bool {
        slide.question.is_some() || self.slide_title_placeholder(slide).is_some()
    }

    pub fn slide_title_source_text(&self, slide: &Slide) -> Option<String> {
        self.slide_title_box_text(slide)
            .or_else(|| self.slide_question_title_text(slide))
    }

    /// Whether the slide name follows its title box or question.
    #[must_use]
    pub fn slide_follows_title_box(&self, slide: &Slide) -> bool {
        match slide.title_from_slide {
            Some(follow) => follow,
            None => {
                is_automatic_slide_title(&slide.title)
                    || self
                        .slide_title_source_text(slide)
                        .is_some_and(|t| t == slide.title.trim())
            }
        }
    }

    /// Whether any slide-like record names master `id` in its `master` field:
    /// a scene slide, a bank slide, a template, or another master. Used to tell
    /// unused masters from used ones (`master.delete_unused`).
    #[must_use]
    pub fn master_used(&self, id: &str) -> bool {
        self.slides()
            .chain(self.banks.iter().flat_map(|bank| bank.slides.iter()))
            .chain(self.templates.iter())
            .chain(self.masters.iter())
            .any(|slide| slide.master.as_deref() == Some(id))
    }

    /// The masters nothing keeps: unpreserved, and not reached from any
    /// preserved master, slide, bank slide or template — following each kept
    /// master's own `master` link to a fixed point, so a chain or cycle of
    /// unused masters all come back at once (in `masters` order).
    #[must_use]
    pub fn unused_master_ids(&self) -> Vec<String> {
        let mut kept: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        for master in &self.masters {
            if master.preserve {
                kept.insert(master.id.as_str());
            }
        }
        for slide in self
            .slides()
            .chain(self.banks.iter().flat_map(|bank| bank.slides.iter()))
            .chain(self.templates.iter())
        {
            if let Some(id) = slide.master.as_deref() {
                kept.insert(id);
            }
        }
        loop {
            let mut grown = false;
            for master in &self.masters {
                if kept.contains(master.id.as_str())
                    && let Some(parent) = master.master.as_deref()
                    && kept.insert(parent)
                {
                    grown = true;
                }
            }
            if !grown {
                break;
            }
        }
        self.masters
            .iter()
            .filter(|master| !master.preserve && !kept.contains(master.id.as_str()))
            .map(|master| master.id.clone())
            .collect()
    }

    /// The course without the masters and layouts no played surface uses, as
    /// publishing ships it. Used: named by a scene slide or a bank slide (drawn or
    /// not), or by `extra_roots` (ids), and every master those name in turn (a
    /// layout keeps its parent). Templates and feedback layouts are not played, and
    /// `preserve` is an authoring choice, so neither keeps a master. Borrowed when
    /// every master is used.
    #[must_use]
    pub fn without_unused_masters(&self, extra_roots: &[&str]) -> std::borrow::Cow<'_, Course> {
        use std::borrow::Cow;
        use std::collections::{HashMap, HashSet};
        if self.masters.is_empty() {
            return Cow::Borrowed(self);
        }
        // Duplicate ids keep every record that has a used id.
        let mut parents: HashMap<&str, Vec<&str>> = HashMap::new();
        for master in &self.masters {
            let named = parents.entry(master.id.as_str()).or_default();
            named.extend(master.master.as_deref());
        }
        let mut pending: Vec<&str> = self
            .slides()
            .chain(self.banks.iter().flat_map(|bank| bank.slides.iter()))
            .filter_map(|slide| slide.master.as_deref())
            .chain(extra_roots.iter().copied())
            .collect();
        let mut used: HashSet<&str> = HashSet::new();
        while let Some(id) = pending.pop() {
            if used.insert(id)
                && let Some(named) = parents.get(id)
            {
                pending.extend(named.iter().copied());
            }
        }
        if self.masters.iter().all(|m| used.contains(m.id.as_str())) {
            return Cow::Borrowed(self);
        }
        let mut out = self.clone();
        out.masters.retain(|m| used.contains(m.id.as_str()));
        Cow::Owned(out)
    }

    /// A reusable template by id.
    #[must_use]
    pub fn template(&self, id: &str) -> Option<&Slide> {
        self.templates.iter().find(|s| s.id == id)
    }

    /// A question bank by id.
    #[must_use]
    pub fn bank(&self, id: &str) -> Option<&QuestionBank> {
        self.banks.iter().find(|bank| bank.id == id)
    }

    /// A slide in a question bank by id.
    #[must_use]
    pub fn bank_slide(&self, id: &str) -> Option<&Slide> {
        self.banks
            .iter()
            .flat_map(|bank| bank.slides.iter())
            .find(|s| s.id == id)
    }

    /// Whether the player's slide menu leaves `slide` out: its own
    /// `hide_from_menu`, or, for a bank slide, every draw slide that draws
    /// from its bank is hidden from the menu.
    #[must_use]
    pub fn hidden_from_menu(&self, slide: &Slide) -> bool {
        if slide.hide_from_menu {
            return true;
        }
        let Some(bank) = self
            .banks
            .iter()
            .find(|bank| bank.slides.iter().any(|s| s.id == slide.id))
        else {
            return false;
        };
        let mut draws = self
            .slides()
            .filter(|s| s.draw.as_ref().is_some_and(|d| d.bank == bank.id))
            .peekable();
        draws.peek().is_some() && draws.all(|s| s.hide_from_menu)
    }

    /// Every slide id in the course: scenes, masters, templates and banks.
    /// Slide ids are unique across all of them.
    pub fn all_slide_ids(&self) -> impl Iterator<Item = &str> {
        self.slides()
            .map(|s| s.id.as_str())
            .chain(self.masters.iter().map(|s| s.id.as_str()))
            .chain(self.templates.iter().map(|s| s.id.as_str()))
            .chain(self.feedback_layouts.iter().map(|s| s.id.as_str()))
            .chain(self.components.iter().map(|s| s.id.as_str()))
            .chain(
                self.banks
                    .iter()
                    .flat_map(|bank| bank.slides.iter().map(|s| s.id.as_str())),
            )
    }

    /// Slide ids a new slide must not take: every slide id in the course plus the ids
    /// of slides and scenes that were deleted earlier.
    pub fn taken_slide_ids(&self) -> impl Iterator<Item = &str> {
        self.all_slide_ids().chain(self.retired_global_ids())
    }

    /// Scene ids a new scene must not take: every scene id plus deleted ones.
    pub fn taken_scene_ids(&self) -> impl Iterator<Item = &str> {
        self.scenes
            .iter()
            .map(|sc| sc.id.as_str())
            .chain(self.retired_global_ids())
    }

    /// Retired slide and scene ids (the entries without a `/`).
    pub fn retired_global_ids(&self) -> impl Iterator<Item = &str> {
        self.editor
            .retired_ids
            .iter()
            .map(String::as_str)
            .filter(|id| !id.contains('/'))
    }

    /// Remember that slide or scene `id` was deleted, so it is never handed out again.
    pub fn retire_id(&mut self, id: &str) {
        self.editor.slide_guides.remove(id);
        self.editor.retired_ids.insert(id.to_owned());
    }

    /// Find a slide the editor can edit: a scene slide first, then a bank
    /// slide, then a master, the feedback layouts, then a component. Templates are never
    /// found here.
    #[must_use]
    pub fn slide(&self, id: &str) -> Option<&Slide> {
        self.play_slide(id)
            .or_else(|| self.master(id))
            .or_else(|| self.feedback_layouts.as_ref().filter(|s| s.id == id))
            .or_else(|| self.component(id))
    }

    #[must_use]
    pub fn slide_mut(&mut self, id: &str) -> Option<&mut Slide> {
        if self
            .scenes
            .iter()
            .any(|s| s.slides.iter().any(|sl| sl.id == id))
        {
            return self
                .scenes
                .iter_mut()
                .flat_map(|s| s.slides.iter_mut())
                .find(|s| s.id == id);
        }
        if self
            .banks
            .iter()
            .any(|bank| bank.slides.iter().any(|sl| sl.id == id))
        {
            return self
                .banks
                .iter_mut()
                .flat_map(|bank| bank.slides.iter_mut())
                .find(|s| s.id == id);
        }
        if let Some(m) = self.masters.iter_mut().find(|s| s.id == id) {
            return Some(m);
        }
        if let Some(layouts) = self.feedback_layouts.as_mut().filter(|s| s.id == id) {
            return Some(layouts);
        }
        self.components.iter_mut().find(|s| s.id == id)
    }

    /// The background a slide draws with: its own, else its master's, else the
    /// theme's. This is the one helper every drawing path uses.
    #[must_use]
    pub fn slide_background<'a>(&'a self, slide: &'a Slide) -> &'a Color {
        slide
            .background
            .as_ref()
            .or_else(|| {
                slide
                    .master
                    .as_deref()
                    .map_or_else(Vec::new, |id| self.master_chain(id))
                    .into_iter()
                    .rev()
                    .find_map(|master| master.background.as_ref())
            })
            .unwrap_or(&self.theme.background)
    }

    /// The colour under a slide's objects when that is one plain colour, and `None`
    /// when a gradient, picture or pattern covers it.
    #[must_use]
    pub fn plain_slide_background<'a>(&'a self, slide: &'a Slide) -> Option<&'a Color> {
        self.slide_background_fill(slide)
            .is_none()
            .then(|| self.slide_background(slide))
    }

    /// The gradient or picture fill a slide draws over its background colour: its own;
    /// else, when the slide sets no `background` colour either, its master's. A slide
    /// colour hides the master's fill, so a colour picked for one slide always shows.
    #[must_use]
    pub fn slide_background_fill<'a>(&'a self, slide: &'a Slide) -> Option<&'a FillStyle> {
        self.slide_background_fill_with_master(slide, slide.master.as_deref())
    }

    /// [`Course::slide_background_fill`] with `master` standing in for the slide's own
    /// master, for previews that try another master.
    #[must_use]
    pub fn slide_background_fill_with_master<'a>(
        &'a self,
        slide: &'a Slide,
        master: Option<&str>,
    ) -> Option<&'a FillStyle> {
        if let Some(fill) = slide.background_fill.as_ref() {
            return Some(fill);
        }
        if slide.background.is_some() {
            return None;
        }
        // Layout, then its parent: a fill wins, and a colour at a level hides the fills below.
        for m in master
            .map_or_else(Vec::new, |id| self.master_chain(id))
            .into_iter()
            .rev()
        {
            if let Some(fill) = m.background_fill.as_ref() {
                return Some(fill);
            }
            if m.background.is_some() {
                return None;
            }
        }
        None
    }

    /// The layers a slide draws over its background, bottom to top: its own; else, when the
    /// slide sets neither a `background` colour nor a fill, its master's, found like
    /// [`Course::slide_background_fill`]: a level with a background of its own hides the
    /// layers below it.
    #[must_use]
    pub fn slide_background_layers<'a>(&'a self, slide: &'a Slide) -> &'a [BackgroundLayer] {
        self.slide_background_layers_with_master(slide, slide.master.as_deref())
    }

    /// [`Course::slide_background_layers`] with `master` standing in for the slide's own.
    #[must_use]
    pub fn slide_background_layers_with_master<'a>(
        &'a self,
        slide: &'a Slide,
        master: Option<&str>,
    ) -> &'a [BackgroundLayer] {
        let levels = std::iter::once(slide).chain(
            master
                .map_or_else(Vec::new, |id| self.master_chain(id))
                .into_iter()
                .rev(),
        );
        for level in levels {
            if !level.background_layers.is_empty() {
                let count = level.background_layers.len().min(MAX_BACKGROUND_LAYERS);
                return level.background_layers.get(..count).unwrap_or(&[]);
            }
            if level.background.is_some() || level.background_fill.is_some() {
                return &[];
            }
        }
        &[]
    }

    /// Whether the slide's background is its one colour, with no fill and no layer over it.
    #[must_use]
    pub fn slide_background_is_plain(&self, slide: &Slide) -> bool {
        self.slide_background_fill(slide).is_none()
            && !self
                .slide_background_layers(slide)
                .iter()
                .any(BackgroundLayer::is_visible)
    }

    #[must_use]
    pub fn variable(&self, name: &str) -> Option<&VariableDef> {
        self.variables.iter().find(|v| v.name == name)
    }

    /// A review comment by id.
    #[must_use]
    pub fn comment(&self, id: &str) -> Option<&Comment> {
        self.comments.iter().find(|c| c.id == id)
    }

    /// Mutable counterpart to [`Course::comment`].
    #[must_use]
    pub fn comment_mut(&mut self, id: &str) -> Option<&mut Comment> {
        self.comments.iter_mut().find(|c| c.id == id)
    }

    /// Whether `comment`'s slide is no longer in the course. Such comments are
    /// kept and shown as "slide deleted" instead of being dropped.
    #[must_use]
    pub fn comment_slide_deleted(&self, comment: &Comment) -> bool {
        !self.all_slide_ids().any(|id| id == comment.slide_id)
    }

    /// Whether `name` is the built-in font or one of this course's families.
    /// Matching is trimmed and case-insensitive, like render lookup.
    #[must_use]
    pub fn has_font_family(&self, name: &str) -> bool {
        let name = name.trim();
        name.eq_ignore_ascii_case("Inter")
            // The pre-M11 default; it has always been drawn with Inter.
            || name.eq_ignore_ascii_case("Open Sans")
            || self
                .fonts
                .iter()
                .any(|face| face.family.trim().eq_ignore_ascii_case(name))
    }

    /// Distinct custom font families, in first-registration order.
    #[must_use]
    pub fn font_families(&self) -> Vec<&str> {
        let mut seen = std::collections::BTreeSet::new();
        let mut families = Vec::new();
        for face in &self.fonts {
            let family = face.family.trim();
            let key = family.to_ascii_lowercase();
            if seen.insert(key) {
                families.push(family);
            }
        }
        families
    }

    /// The player's own text for `key`: the course override, else the English
    /// text in a package whose fonts do not draw the course's language
    /// ([`PlayerSettings::english_labels`]), else [`Self::chrome_default`]. An
    /// unknown key is the empty string.
    #[must_use]
    pub fn chrome_string(&self, key: &str) -> &str {
        self.strings
            .get(key)
            .map(String::as_str)
            .or_else(|| {
                if self.player.english_labels {
                    chrome_string_default(key)
                } else {
                    self.chrome_default(key)
                }
            })
            .unwrap_or_default()
    }

    /// The text the player shows for `key` when the course does not override
    /// it: the built-in label in the course's language, else the English one
    /// from [`CHROME_STRINGS`]. `None` for an unknown key.
    #[must_use]
    pub fn chrome_default(&self, key: &str) -> Option<&'static str> {
        player_label(self.language.as_deref(), key)
    }

    /// Total number of slides in play order, expanding bank-draw placeholders.
    #[must_use]
    pub fn play_slide_count(&self) -> usize {
        self.slides().fold(0usize, |acc, slide| {
            let count = slide.draw.as_ref().map_or(1, |d| d.count as usize);
            acc.saturating_add(count)
        })
    }

    /// All play-order slides that carry an enabled `SubmitResults` trigger.
    pub fn results_slides(&self) -> impl Iterator<Item = &Slide> {
        self.slides().filter(|s| self.slide_submits_results(s))
    }

    /// The triggers of the master `slide` names, which play on it (see
    /// [`Course::for_play`]); empty when it names none or a missing one.
    #[must_use]
    pub fn master_triggers(&self, slide: &Slide) -> &[Trigger] {
        slide
            .master
            .as_deref()
            .and_then(|id| self.master(id))
            .map_or(&[], |m| m.triggers.as_slice())
    }

    /// The master triggers that actually play on `slide` after [`Course::for_play`]
    /// filtering: none of a self-lightbox, and, when the slide hides its master's
    /// graphics, none that name the master's objects or groups.
    #[must_use]
    pub fn kept_master_triggers<'a>(&'a self, slide: &'a Slide) -> Vec<&'a Trigger> {
        let mut out = Vec::new();
        for (master, hidden) in self.master_layers(slide) {
            out.extend(
                master
                    .master_triggers_kept(&slide.id, hidden)
                    .into_iter()
                    .filter_map(|i| master.triggers.get(i)),
            );
        }
        out
    }

    /// Whether an enabled `submit_results` trigger plays on `slide`: its own, a layer's,
    /// or one of its master's.
    #[must_use]
    pub fn slide_submits_results(&self, slide: &Slide) -> bool {
        slide.has_submit_results_trigger()
            || self
                .kept_master_triggers(slide)
                .iter()
                .any(|t| !t.disabled && matches!(t.action, Action::SubmitResults))
    }

    /// True when the course has at least one graded question in play order
    /// (either directly on a scene slide or in a non-empty drawn question bank).
    #[must_use]
    pub fn has_graded_questions(&self) -> bool {
        self.slides().any(|slide| {
            if slide
                .question
                .as_ref()
                .is_some_and(Question::counts_toward_score)
            {
                return true;
            }
            if let Some(draw) = &slide.draw
                && draw.count > 0
                && let Some(bank) = self.bank(&draw.bank)
            {
                return bank.slides.iter().any(|bs| {
                    bs.question
                        .as_ref()
                        .is_some_and(Question::counts_toward_score)
                });
            }
            false
        })
    }

    /// True when the course can report a result to the LMS via triggers or
    /// configured [`TrackingSettings`].
    #[must_use]
    pub fn reports_result(&self) -> bool {
        // A submitted quiz result that waits for other options is one of the
        // conditions below, not a report of its own.
        let held = self.tracking.holds_quiz_result();
        if self.has_enabled_trigger(|action| match action {
            Action::CompleteCourse { .. } => true,
            Action::SubmitResults => !held,
            _ => false,
        }) {
            return true;
        }
        let slides = self
            .tracking
            .slides_viewed
            .map(|_| self.play_slide_count() > 0);
        let quiz = self.tracking.quiz.as_ref().map(|qt| {
            let own = match &qt.slide {
                Some(id) => self.slide_index(id).is_some(),
                None => self.has_graded_questions(),
            };
            own || self.has_enabled_trigger(|action| matches!(action, Action::SubmitResults))
        });
        let variable = self.tracking.variable.as_ref().map(|_| true);
        let mut options = [slides, quiz, variable].into_iter().flatten().peekable();
        match self.tracking.mode {
            TrackingMode::Any => options.any(|reachable| reachable),
            TrackingMode::All => options.peek().is_some() && options.all(|reachable| reachable),
        }
    }

    /// Whether a trigger that can fire on a slide in play order runs an action
    /// `wanted` accepts.
    fn has_enabled_trigger(&self, wanted: impl Fn(&Action) -> bool) -> bool {
        self.slides().any(|slide| {
            slide
                .triggers
                .iter()
                .chain(slide.layers.iter().flat_map(|layer| layer.triggers.iter()))
                .chain(self.kept_master_triggers(slide))
                .any(|trigger| {
                    // A disabled trigger never fires.
                    !trigger.disabled && wanted(&trigger.action)
                })
        })
    }

    /// The slide the player opens on: `start_slide`, else the first
    /// non-empty scene's start slide (its [`Scene::start_slide_id`]), else
    /// the first slide.
    #[must_use]
    pub fn start_index(&self) -> Option<usize> {
        match &self.start_slide {
            Some(id) => self.slide_index(id),
            None => match self.scenes.iter().find_map(|scene| scene.start_slide_id()) {
                Some(id) => self.slide_index(id),
                None => self.slides().next().map(|_| 0),
            },
        }
    }
}

impl Slide {
    /// The state an interactive group starts in at play time: `hidden` when every member
    /// has its timeline eye closed (the group eye closes them all), otherwise the group's
    /// `initial_state`. A group with only some members hidden keeps its `initial_state`.
    #[must_use]
    pub fn group_start_state<'a>(&self, group: &'a Group) -> &'a str {
        let members = self.group_members(&group.id);
        if !members.is_empty() && members.iter().all(|o| o.editor_hidden) {
            "hidden"
        } else {
            &group.initial_state
        }
    }

    /// True when the slide or any of its layers has an enabled `SubmitResults` trigger.
    #[must_use]
    pub fn has_submit_results_trigger(&self) -> bool {
        self.triggers
            .iter()
            .chain(self.layers.iter().flat_map(|layer| layer.triggers.iter()))
            .any(|trigger| !trigger.disabled && matches!(trigger.action, Action::SubmitResults))
    }

    #[must_use]
    pub fn layer(&self, id: &str) -> Option<&Layer> {
        self.layers.iter().find(|l| l.id == id)
    }

    #[must_use]
    pub fn layer_mut(&mut self, id: &str) -> Option<&mut Layer> {
        self.layers.iter_mut().find(|l| l.id == id)
    }

    /// Find an object on the base layer or any slide layer. Returns the object
    /// and the id of the layer that owns it (`None` = base layer).
    #[must_use]
    pub fn object(&self, id: &str) -> Option<(&Object, Option<&str>)> {
        if let Some(o) = self.objects.iter().find(|o| o.id == id) {
            return Some((o, None));
        }
        self.layers.iter().find_map(|l| {
            l.objects
                .iter()
                .find(|o| o.id == id)
                .map(|o| (o, Some(l.id.as_str())))
        })
    }

    /// Find a group record on the base layer or any slide layer. Returns the
    /// group and the id of the layer that owns it (`None` = base layer).
    #[must_use]
    pub fn group(&self, id: &str) -> Option<(&Group, Option<&str>)> {
        if let Some(g) = self.groups.iter().find(|g| g.id == id) {
            return Some((g, None));
        }
        self.layers.iter().find_map(|l| {
            l.groups
                .iter()
                .find(|g| g.id == id)
                .map(|g| (g, Some(l.id.as_str())))
        })
    }

    /// Find an interactive group record on the base layer or any slide layer.
    #[must_use]
    pub fn interactive_group(&self, id: &str) -> Option<(&Group, Option<&str>)> {
        self.group(id).filter(|(g, _)| g.interactive)
    }

    /// If `obj_id` belongs to a recorded [`Group`] on its own layer (interactive
    /// or not), return that group and its owning layer id (`None` = base layer).
    #[must_use]
    pub fn group_of_object(&self, obj_id: &str) -> Option<(&Group, Option<&str>)> {
        let (obj, owner) = self.object(obj_id)?;
        let group_id = obj.group.as_deref()?;
        let groups = match owner {
            None => self.groups.as_slice(),
            Some(layer_id) => self.layer(layer_id)?.groups.as_slice(),
        };
        groups.iter().find(|g| g.id == group_id).map(|g| (g, owner))
    }

    /// If `obj_id` belongs to an interactive group on its own layer, return
    /// that group and its owning layer id (`None` = base layer).
    #[must_use]
    pub fn interactive_group_of_object(&self, obj_id: &str) -> Option<(&Group, Option<&str>)> {
        self.group_of_object(obj_id).filter(|(g, _)| g.interactive)
    }

    /// Compute the union timing window of all member objects of `group_id` on
    /// `owner` (`None` = base layer). Returns `None` if the group has no members.
    #[must_use]
    pub fn group_timing(&self, group_id: &str, owner: Option<&str>) -> Option<Timing> {
        let objects = match owner {
            None => self.objects.as_slice(),
            Some(layer_id) => self.layer(layer_id)?.objects.as_slice(),
        };
        let mut start_ms: Option<u32> = None;
        let mut end_ms: Option<u32> = Some(0);
        for o in objects
            .iter()
            .filter(|o| o.group.as_deref() == Some(group_id))
        {
            start_ms = Some(start_ms.map_or(o.timing.start_ms, |s| s.min(o.timing.start_ms)));
            end_ms = match (end_ms, o.timing.end_ms) {
                (Some(cur), Some(e)) => Some(cur.max(e)),
                _ => None,
            };
        }
        start_ms.map(|start_ms| Timing { start_ms, end_ms })
    }

    /// Compute the union bounding [`Rect`] of all member objects of `group_id` on
    /// `owner` (`None` = base layer), skipping non-finite or negative-size frames.
    /// Returns `None` if no valid member frames exist.
    #[must_use]
    pub fn group_frame(&self, group_id: &str, owner: Option<&str>) -> Option<Rect> {
        let objects = match owner {
            None => self.objects.as_slice(),
            Some(layer_id) => self.layer(layer_id)?.objects.as_slice(),
        };
        let mut bounds: Option<(f32, f32, f32, f32)> = None;
        for o in objects
            .iter()
            .filter(|o| o.group.as_deref() == Some(group_id))
        {
            let f = &o.frame;
            if !f.x.is_finite()
                || !f.y.is_finite()
                || !f.w.is_finite()
                || !f.h.is_finite()
                || f.w < 0.0
                || f.h < 0.0
            {
                continue;
            }
            let x2 = f.x + f.w;
            let y2 = f.y + f.h;
            if !x2.is_finite() || !y2.is_finite() {
                continue;
            }
            bounds = Some(match bounds {
                None => (f.x, f.y, x2, y2),
                Some((min_x, min_y, max_x, max_y)) => {
                    (min_x.min(f.x), min_y.min(f.y), max_x.max(x2), max_y.max(y2))
                }
            });
        }
        bounds.and_then(|(x, y, x2, y2)| {
            let w = x2 - x;
            let h = y2 - y;
            (w.is_finite() && h.is_finite()).then_some(Rect { x, y, w, h })
        })
    }

    /// Return the member objects of `group_id`. When a [`Group`] record exists,
    /// returns matching objects on that group's owning object list; otherwise
    /// returns all matching objects across the slide.
    #[must_use]
    pub fn group_members(&self, group_id: &str) -> Vec<&Object> {
        if let Some((_, owner)) = self.group(group_id) {
            let objects = match owner {
                None => self.objects.as_slice(),
                Some(layer_id) => self
                    .layer(layer_id)
                    .map_or(&[][..], |l| l.objects.as_slice()),
            };
            return objects
                .iter()
                .filter(|o| o.group.as_deref() == Some(group_id))
                .collect();
        }
        self.objects
            .iter()
            .chain(self.layers.iter().flat_map(|l| l.objects.iter()))
            .filter(|o| o.group.as_deref() == Some(group_id))
            .collect()
    }

    /// Whether `state` is valid for interactive group `group_id`: `"normal"`,
    /// `"hidden"`, `"disabled"`, or a state defined on at least one member.
    #[must_use]
    pub fn group_has_state(&self, group_id: &str, state: &str) -> bool {
        matches!(state, "normal" | "hidden" | "disabled")
            || self
                .group_members(group_id)
                .into_iter()
                .any(|member| member.states.iter().any(|s| s.name == state))
    }

    /// The button set an interaction unit belongs to, with the layer that owns it
    /// (`None` = base layer). `unit` is an object id or an interactive group id; a group
    /// belongs to a set when one of its members names it. Empty names count as none.
    #[must_use]
    pub fn button_set_of(&self, unit: &str) -> Option<(String, Option<String>)> {
        let named = |o: &Object| {
            o.button_set
                .as_deref()
                .filter(|n| !n.trim().is_empty())
                .map(str::to_owned)
        };
        if let Some((group, owner)) = self.interactive_group(unit) {
            let name = self.group_members(&group.id).into_iter().find_map(&named)?;
            return Some((name, owner.map(str::to_owned)));
        }
        let (obj, owner) = self.object(unit)?;
        Some((named(obj)?, owner.map(str::to_owned)))
    }

    /// Every interaction unit (an object id, or the id of its interactive group) that
    /// belongs to a button set, in authored order, with its set name and owning layer.
    /// Each unit appears once.
    #[must_use]
    pub fn button_set_units(&self) -> Vec<(String, String, Option<String>)> {
        let mut seen: Vec<String> = Vec::new();
        let mut out = Vec::new();
        let scopes = std::iter::once((None, self.objects.as_slice())).chain(
            self.layers
                .iter()
                .map(|l| (Some(l.id.as_str()), l.objects.as_slice())),
        );
        for (owner, objects) in scopes {
            for o in objects {
                let unit = self
                    .interactive_group_of_object(&o.id)
                    .map_or_else(|| o.id.clone(), |(g, _)| g.id.clone());
                if seen.contains(&unit) {
                    continue;
                }
                if let Some((name, _)) = self.button_set_of(&unit) {
                    seen.push(unit.clone());
                    out.push((unit, name, owner.map(str::to_owned)));
                }
            }
        }
        out
    }

    /// The other units of `unit`'s button set on the same layer, in authored order.
    #[must_use]
    pub fn button_set_peers(&self, unit: &str) -> Vec<String> {
        let Some((name, owner)) = self.button_set_of(unit) else {
            return Vec::new();
        };
        self.button_set_units()
            .into_iter()
            .filter(|(u, n, o)| u != unit && *n == name && *o == owner)
            .map(|(u, _, _)| u)
            .collect()
    }

    /// Every id used on this slide (objects, layers and group records share one
    /// namespace).
    pub fn local_ids(&self) -> impl Iterator<Item = &str> {
        self.objects
            .iter()
            .map(|o| o.id.as_str())
            .chain(self.layers.iter().map(|l| l.id.as_str()))
            .chain(
                self.layers
                    .iter()
                    .flat_map(|l| l.objects.iter().map(|o| o.id.as_str())),
            )
            .chain(self.groups.iter().map(|g| g.id.as_str()))
            .chain(
                self.layers
                    .iter()
                    .flat_map(|l| l.groups.iter().map(|g| g.id.as_str())),
            )
    }
}

/// Whether `obj` is disallowed as a member of an interactive group (inputs,
/// scrolling panels, web objects, audio/video media, markers, tables, charts, draggable
/// objects, or question hotspot images / drag items).
#[must_use]
pub fn is_disallowed_interactive_group_member(obj: &Object, question: Option<&Question>) -> bool {
    if obj.kind.input_kind().is_some()
        || matches!(
            obj.kind,
            ObjectKind::ScrollPanel { .. }
                | ObjectKind::Web { .. }
                | ObjectKind::Audio { .. }
                | ObjectKind::Video { .. }
                | ObjectKind::Marker { .. }
                | ObjectKind::Table { .. }
                | ObjectKind::Chart { .. }
        )
        || obj.drag.is_some()
    {
        return true;
    }
    question.is_some_and(|q| {
        q.hotspot_image.as_deref() == Some(obj.id.as_str())
            || q.drag_items.iter().any(|d| d.item == obj.id)
            || q.choices
                .iter()
                .any(|c| c.object.as_deref() == Some(obj.id.as_str()))
    })
}

impl Object {
    /// The state the object starts in when a learner plays the slide: `hidden` while
    /// its timeline eye is closed (`editor_hidden`), otherwise `initial_state`. The eye
    /// never rewrites `initial_state`, so opening it gives the author's start state back.
    #[must_use]
    pub fn start_state(&self) -> &str {
        if self.editor_hidden {
            "hidden"
        } else {
            &self.initial_state
        }
    }

    /// Whether `state` is valid for this object: a built-in that needs no
    /// definition (`normal`, `hidden`) or one listed in `states`.
    #[must_use]
    pub fn has_state(&self, state: &str) -> bool {
        matches!(state, "normal" | "hidden") || self.states.iter().any(|s| s.name == state)
    }
}

#[cfg(test)]
mod anim_window_tests;
#[cfg(test)]
mod bh1212_a_tests;
#[cfg(test)]
mod bh1212_b_tests;
#[cfg(test)]
mod bughunt_m25_strings;
#[cfg(test)]
mod hunt0191_d_tests;
#[cfg(test)]
mod huntm109_b_tests;
#[cfg(test)]
mod icon_tests;
#[cfg(test)]
mod m100_52_tests;
#[cfg(test)]
mod m100_s14b_tests;
#[cfg(test)]
mod m101_t1a_tests;
#[cfg(test)]
mod m104_s2_tests;
#[cfg(test)]
mod m104_s9_tests;
#[cfg(test)]
mod m110_s1_tests;
#[cfg(test)]
mod m110_s3_tests;
#[cfg(test)]
mod m110_s6_tests;
#[cfg(test)]
mod m112_s5_chart_tests;
#[cfg(test)]
mod m115_content_tests;
#[cfg(test)]
mod m29_state_validation_tests;
#[cfg(test)]
mod m39_t_tests;
#[cfg(test)]
mod m41_choice_picture_tests;
#[cfg(test)]
mod m41_cursor_tests;
#[cfg(test)]
mod m51_logic_guard_tests;
#[cfg(test)]
mod m57_trigger_validation_tests;
#[cfg(test)]
mod m58_custom_button_tests;
#[cfg(test)]
mod m58_menu_tests;
#[cfg(test)]
mod m58_navigation_tests;
#[cfg(test)]
mod m58_player_look_tests;
#[cfg(test)]
mod m60_effects_tests;
#[cfg(test)]
mod m69_media_keys_tests;
#[cfg(test)]
mod m69_s8_decorative_tests;
#[cfg(test)]
mod m77_question_layout_tests;
#[cfg(test)]
mod m78_validation_tests;
#[cfg(test)]
mod m83_frame_tests;
#[cfg(test)]
mod m83_picture_adjust_tests;
#[cfg(test)]
mod m83b_bullet_tests;
#[cfg(test)]
mod m83c_tests;
#[cfg(test)]
mod m85_compression_tests;
#[cfg(test)]
mod m85_media_edit_tests;
#[cfg(test)]
mod m85_video_window_tests;
#[cfg(test)]
mod m88_button_border_tests;
#[cfg(test)]
mod m88_effect_3d_tests;
#[cfg(test)]
mod m88_shape_effects_tests;
#[cfg(test)]
mod m91_hotspot_tests;
#[cfg(test)]
mod m94_t1_tests;
#[cfg(test)]
mod m94_t2_model_tests;
#[cfg(test)]
mod m94_t3_model_tests;
#[cfg(test)]
mod m95_t6_hidden_base_model_tests;
#[cfg(test)]
mod m97_dialog_model_tests;
#[cfg(test)]
mod m98_layers_validation_tests;
#[cfg(test)]
mod m98_state_frame_tests;
#[cfg(test)]
mod m98_trigger_warnings_tests;
#[cfg(test)]
mod m98_validation_tests;
#[cfg(test)]
mod outline_tests;
#[cfg(test)]
mod question_kinds_tests;
#[cfg(test)]
mod quiz_options_tests;
#[cfg(test)]
mod spotlight_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod trigger_action_options_tests;
#[cfg(test)]
mod u19_state_src_tests;
#[cfg(test)]
mod u21_lms_status_tests;
#[cfg(test)]
mod watched_videos_tests;
