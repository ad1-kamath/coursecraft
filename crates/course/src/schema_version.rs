//! Determines the minimum `schema_version` a [`Course`] needs when saved.
//!
//! A course that uses nothing CourseCraft 0.22.1 cannot read saves as version 1;
//! one that uses any version 2 field, variant, or chart colour form saves as
//! version 2.
//!
//! Every struct and enum that existed in schema version 1 is destructured
//! exhaustively here: adding a new optional field or variant to the model fails
//! to compile until you decide whether 0.22.1 can read it (v1) or not (v2).

use std::collections::BTreeMap;

use serde::Serialize;

use crate::{
    Action, Autofit, BackgroundAudio, BankDraw, CellBorders, ChartSeries, CmpOp, Comment,
    Condition, Course, CourseLanguage, DefaultShapeStyle, EditorSettings, Event, FontFace,
    GlossaryEntry, IconBackground, Layer, LineCap, MAX_CONDITION_DEPTH, MotionPath, NamedTextStyle,
    NextRequirement, NumericAnswer, Object, ObjectKind, Outline, Path, PhoneLayout,
    PlayerColorSource, PlayerLayout, PlayerMenu, PlayerSettings, PlayerSize, PlayerTheme,
    PublishSettings, Question, QuestionBank, QuestionDefaults, QuizSet, QuizSettings, Resource,
    Scene, Shadow, ShapeText, ShownLanguage, Size, Slide, SlidePlayerOverrides, StateDef,
    StateExtra, StateExtraKind, TableBorders, TableCell, TextDirection, TextStyle, Theme,
    TrackingSettings, Trigger, ValueSource, VarOp, VariableDef, is_normal_media_rate,
};

/// Maximum categories a chart could hold in schema version 1 (0.22.1).
const V1_CHART_MAX_CATEGORIES: usize = 64;

impl Course {
    /// The lowest `schema_version` that can represent this course without losing
    /// data or failing to open in CourseCraft 0.22.1 (`1` or `2`).
    #[must_use]
    pub fn required_schema_version(&self) -> u32 {
        if course_needs_v2(self) { 2 } else { 1 }
    }
}

/// Zero-copy view of [`Course`] that writes [`Course::required_schema_version`]
/// as `schema_version` when serialised.
#[derive(Serialize)]
pub(crate) struct CourseForSave<'a> {
    schema_version: u32,
    id: &'a String,
    title: &'a String,
    slide_size: &'a Size,
    #[serde(skip_serializing_if = "vec_is_empty")]
    variables: &'a Vec<VariableDef>,
    scenes: &'a Vec<Scene>,
    #[serde(skip_serializing_if = "vec_is_empty")]
    masters: &'a Vec<Slide>,
    #[serde(skip_serializing_if = "vec_is_empty")]
    templates: &'a Vec<Slide>,
    #[serde(skip_serializing_if = "opt_is_none")]
    feedback_layouts: &'a Option<Slide>,
    #[serde(skip_serializing_if = "vec_is_empty")]
    components: &'a Vec<Slide>,
    #[serde(skip_serializing_if = "vec_is_empty")]
    banks: &'a Vec<QuestionBank>,
    #[serde(skip_serializing_if = "opt_is_none")]
    start_slide: &'a Option<String>,
    #[serde(skip_serializing_if = "opt_is_none")]
    quiz: &'a Option<QuizSettings>,
    #[serde(skip_serializing_if = "vec_is_empty")]
    quizzes: &'a Vec<QuizSet>,
    #[serde(skip_serializing_if = "question_defaults_is_default")]
    question_defaults: &'a QuestionDefaults,
    #[serde(skip_serializing_if = "tracking_is_default")]
    tracking: &'a TrackingSettings,
    player: &'a PlayerSettings,
    #[serde(skip_serializing_if = "opt_is_none")]
    menu: &'a Option<PlayerMenu>,
    #[serde(skip_serializing_if = "theme_is_default")]
    theme: &'a Theme,
    #[serde(skip_serializing_if = "opt_is_none")]
    language: &'a Option<String>,
    #[serde(skip_serializing_if = "map_is_empty")]
    strings: &'a BTreeMap<String, String>,
    #[serde(skip_serializing_if = "vec_is_empty")]
    fonts: &'a Vec<FontFace>,
    #[serde(skip_serializing_if = "opt_is_none")]
    background_audio: &'a Option<BackgroundAudio>,
    #[serde(skip_serializing_if = "vec_is_empty")]
    text_styles: &'a Vec<NamedTextStyle>,
    #[serde(skip_serializing_if = "vec_is_empty")]
    resources: &'a Vec<Resource>,
    #[serde(skip_serializing_if = "vec_is_empty")]
    glossary: &'a Vec<GlossaryEntry>,
    #[serde(skip_serializing_if = "editor_is_default")]
    editor: &'a EditorSettings,
    #[serde(skip_serializing_if = "opt_is_none")]
    build_id: &'a Option<String>,
    #[serde(skip_serializing_if = "vec_is_empty")]
    comments: &'a Vec<Comment>,
    #[serde(skip_serializing_if = "vec_is_empty")]
    languages: &'a Vec<CourseLanguage>,
    #[serde(skip_serializing_if = "opt_is_none")]
    shown: &'a Option<ShownLanguage>,
}

impl<'a> CourseForSave<'a> {
    pub(crate) fn new(course: &'a Course) -> Self {
        let Course {
            schema_version: _,
            id,
            title,
            slide_size,
            variables,
            scenes,
            masters,
            templates,
            feedback_layouts,
            components,
            banks,
            start_slide,
            quiz,
            quizzes,
            question_defaults,
            tracking,
            player,
            menu,
            theme,
            language,
            strings,
            fonts,
            background_audio,
            text_styles,
            resources,
            glossary,
            editor,
            build_id,
            comments,
            languages,
            shown,
            accepted_checks: _,
        } = course;
        Self {
            schema_version: course.required_schema_version(),
            id,
            title,
            slide_size,
            variables,
            scenes,
            masters,
            templates,
            feedback_layouts,
            components,
            banks,
            start_slide,
            quiz,
            quizzes,
            question_defaults,
            tracking,
            player,
            menu,
            theme,
            language,
            strings,
            fonts,
            background_audio,
            text_styles,
            resources,
            glossary,
            editor,
            build_id,
            comments,
            languages,
            shown,
        }
    }
}

#[allow(clippy::ptr_arg)]
fn vec_is_empty<T>(v: &&Vec<T>) -> bool {
    v.is_empty()
}

fn opt_is_none<T>(v: &&Option<T>) -> bool {
    v.is_none()
}

fn map_is_empty<K, V>(v: &&BTreeMap<K, V>) -> bool {
    v.is_empty()
}

fn question_defaults_is_default(v: &&QuestionDefaults) -> bool {
    v.is_default()
}

fn tracking_is_default(v: &&TrackingSettings) -> bool {
    v.is_default()
}

fn theme_is_default(v: &&Theme) -> bool {
    **v == Theme::default()
}

fn editor_is_default(v: &&EditorSettings) -> bool {
    v.is_default()
}

// ------------------------------------------------------------------
// One list of everything 0.22.1 cannot read (needs schema_version 2).
// ------------------------------------------------------------------

fn course_needs_v2(course: &Course) -> bool {
    let Course {
        schema_version: _,
        id: _,
        title: _,
        slide_size: _,
        variables,
        scenes,
        masters,
        templates,
        feedback_layouts,
        components,
        banks,
        start_slide: _,
        quiz,
        quizzes,
        question_defaults,
        tracking,
        player,
        menu,
        theme,
        language: _,
        strings: _,
        fonts: _,
        background_audio,
        text_styles,
        resources: _,
        glossary: _,
        editor,
        build_id: _,
        comments: _,
        languages,
        shown,
        accepted_checks: _,
    } = course;

    // Top-level v2 fields.
    if !components.is_empty()
        || !quizzes.is_empty()
        || !question_defaults.is_default()
        || menu.is_some()
        || !languages.is_empty()
        || shown.is_some()
    {
        return true;
    }

    if player_needs_v2(player)
        || theme_needs_v2(theme)
        || background_audio
            .as_ref()
            .is_some_and(background_audio_needs_v2)
        || quiz.as_ref().is_some_and(quiz_settings_needs_v2)
        || tracking_needs_v2(tracking)
        || editor_needs_v2(editor)
        || variables.iter().any(variable_needs_v2)
        || text_styles.iter().any(named_text_style_needs_v2)
    {
        return true;
    }

    scenes.iter().any(scene_needs_v2)
        || banks.iter().any(bank_needs_v2)
        || masters.iter().any(slide_needs_v2)
        || templates.iter().any(slide_needs_v2)
        || feedback_layouts.as_ref().is_some_and(slide_needs_v2)
}

fn player_needs_v2(player: &PlayerSettings) -> bool {
    let PlayerSettings {
        show_bar: _,
        show_nav: _,
        show_submit: _,
        show_menu: _,
        show_seekbar: _,
        show_speed: _,
        show_fullscreen: _,
        learner_settings,
        logo: _,
        cover: _,
        backdrop,
        size,
        phone_layout,
        layout,
        show_title: _,
        show_volume: _,
        show_captions: _,
        show_transcript: _,
        navigation: _,
        next_requires,
        seekbar: _,
        resume,
        swipe_prev: _,
        swipe_next: _,
        keyboard_shortcuts,
        caption_style: _,
        buttons,
        english_labels,
    } = player;
    *learner_settings
        || backdrop.is_some()
        || *size != PlayerSize::Fit
        || *phone_layout != PhoneLayout::Scale
        || player_layout_needs_v2(*layout)
        || next_requirement_needs_v2(next_requires)
        || !resume.is_default()
        || !*keyboard_shortcuts
        || !buttons.is_empty()
        || *english_labels
}

fn player_layout_needs_v2(layout: PlayerLayout) -> bool {
    match layout {
        PlayerLayout::Classic | PlayerLayout::Sidebar => false,
        PlayerLayout::SidebarRight | PlayerLayout::TopBar => true,
    }
}

fn next_requirement_needs_v2(req: &NextRequirement) -> bool {
    match req {
        NextRequirement::Nothing
        | NextRequirement::TimelineEnds
        | NextRequirement::Variable { .. }
        | NextRequirement::VideosWatched => false,
    }
}

fn theme_needs_v2(theme: &Theme) -> bool {
    let Theme {
        accent: _,
        background: _,
        text: _,
        text_2: _,
        background_2: _,
        accent_2: _,
        accent_3: _,
        accent_4: _,
        accent_5: _,
        accent_6: _,
        link: _,
        visited_link: _,
        font: _,
        font_weight: _,
        heading_font: _,
        heading_font_weight: _,
        player,
        palette: _,
    } = theme;
    player_theme_needs_v2(player)
}

fn player_theme_needs_v2(theme: &PlayerTheme) -> bool {
    let PlayerTheme {
        bar: _,
        bar_text: _,
        mode: _,
        colors,
        ground,
        panel,
        panel_text,
        accent,
        radius,
        font,
        theme_font,
    } = theme;
    *colors != PlayerColorSource::Own
        || ground.is_some()
        || panel.is_some()
        || panel_text.is_some()
        || accent.is_some()
        || radius.is_some()
        || font.is_some()
        || *theme_font
}

fn background_audio_needs_v2(audio: &BackgroundAudio) -> bool {
    let BackgroundAudio {
        src: _,
        volume: _,
        looping: _,
        duck_to,
    } = audio;
    duck_to.is_some()
}

fn quiz_settings_needs_v2(quiz: &QuizSettings) -> bool {
    let QuizSettings {
        passing_percent: _,
        passing_points,
        attempts,
        time_limit_s,
        review_hide_correct,
        review_only_wrong,
    } = quiz;
    passing_points.is_some()
        || *attempts != 0
        || time_limit_s.is_some()
        || *review_hide_correct
        || *review_only_wrong
}

fn tracking_needs_v2(tracking: &TrackingSettings) -> bool {
    let TrackingSettings {
        mode: _,
        slides_viewed: _,
        quiz: _,
        variable,
    } = tracking;
    variable.as_ref().is_some_and(|c| condition_needs_v2(c, 0))
}

fn editor_needs_v2(editor: &EditorSettings) -> bool {
    let EditorSettings {
        show_rulers: _,
        show_grid: _,
        snap_to_grid: _,
        grid_spacing: _,
        show_guides: _,
        guides: _,
        slide_guides,
        last_publish,
        retired_ids: _,
        default_shape,
        pack_fonts: _,
        base_slide_view: _,
        load_clamps: _,
    } = editor;
    !slide_guides.is_empty()
        || last_publish.as_ref().is_some_and(publish_settings_needs_v2)
        || default_shape.as_ref().is_some_and(default_shape_needs_v2)
}

fn publish_settings_needs_v2(publish: &PublishSettings) -> bool {
    let PublishSettings {
        standard: _,
        lms_status: _,
        output: _,
        image_quality: _,
        external_lrs: _,
        offline,
    } = publish;
    *offline
}

fn default_shape_needs_v2(shape: &DefaultShapeStyle) -> bool {
    let DefaultShapeStyle {
        fill: _,
        fill_style: _,
        outline,
        shadow,
        glow: _,
        reflection: _,
        soft_edge: _,
        effect_3d: _,
        opacity: _,
        text_style,
        autofit,
    } = shape;
    outline.as_ref().is_some_and(outline_needs_v2)
        || shadow.as_ref().is_some_and(shadow_needs_v2)
        || text_style.as_ref().is_some_and(text_style_needs_v2)
        || autofit.is_some_and(autofit_needs_v2)
}

fn variable_needs_v2(variable: &VariableDef) -> bool {
    let VariableDef {
        name: _,
        value: _,
        random_start,
        empty_when_zero,
    } = variable;
    random_start.is_some() || *empty_when_zero
}

fn named_text_style_needs_v2(named: &NamedTextStyle) -> bool {
    let NamedTextStyle {
        id: _,
        name: _,
        style,
        paragraphs: _,
    } = named;
    text_style_needs_v2(style)
}

fn scene_needs_v2(scene: &Scene) -> bool {
    let Scene {
        id: _,
        title: _,
        start_slide: _,
        slides,
    } = scene;
    slides.iter().any(slide_needs_v2)
}

fn bank_needs_v2(bank: &QuestionBank) -> bool {
    let QuestionBank {
        id: _,
        title: _,
        slides,
    } = bank;
    slides.iter().any(slide_needs_v2)
}

fn slide_needs_v2(slide: &Slide) -> bool {
    let Slide {
        id: _,
        uid: _,
        title: _,
        title_from_slide: _,
        duration_ms: _,
        background: _,
        background_fill: _,
        background_layers,
        objects,
        layers,
        groups: _,
        triggers,
        cue_points: _,
        question,
        draw,
        transition: _,
        notes: _,
        master: _,
        revisit: _,
        player,
        hide_from_menu: _,
        hide_master_graphics: _,
        hidden_placeholders: _,
        component_copies,
        preserve: _,
        text_levels,
        cursor: _,
        pack: _,
    } = slide;
    !background_layers.is_empty()
        || !component_copies.is_empty()
        || !text_levels.is_empty()
        || draw.as_ref().is_some_and(bank_draw_needs_v2)
        || player.as_ref().is_some_and(slide_player_needs_v2)
        || question.as_ref().is_some_and(question_needs_v2)
        || objects.iter().any(object_needs_v2)
        || triggers.iter().any(trigger_needs_v2)
        || layers.iter().any(layer_needs_v2)
}

fn layer_needs_v2(layer: &Layer) -> bool {
    let Layer {
        id: _,
        name: _,
        duration_ms: _,
        hide_other_layers: _,
        pause_base_timeline: _,
        prevent_base_clicks: _,
        hide_base_objects: _,
        hidden_base_objects: _,
        hide_when_timeline_ends: _,
        allow_seek: _,
        revisit: _,
        presentation: _,
        dialog_label: _,
        dialog_description: _,
        objects,
        groups: _,
        triggers,
        cue_points: _,
    } = layer;
    objects.iter().any(object_needs_v2) || triggers.iter().any(trigger_needs_v2)
}

fn bank_draw_needs_v2(draw: &BankDraw) -> bool {
    let BankDraw {
        bank: _,
        count: _,
        always,
        never,
    } = draw;
    !always.is_empty() || !never.is_empty()
}

fn slide_player_needs_v2(overrides: &SlidePlayerOverrides) -> bool {
    let SlidePlayerOverrides {
        show_bar: _,
        next_requires,
        show_nav: _,
        show_submit: _,
        show_seekbar: _,
        show_menu: _,
        swipe_prev: _,
        swipe_next: _,
        phone_layout,
        auto_advance,
        next_when,
        previous_when,
        uncounted,
        skip_in_review,
    } = overrides;
    next_requires
        .as_ref()
        .is_some_and(next_requirement_needs_v2)
        || phone_layout.is_some()
        || *auto_advance
        || next_when.is_some()
        || previous_when.is_some()
        || *uncounted
        || *skip_in_review
}

fn question_needs_v2(question: &Question) -> bool {
    let Question {
        kind: _,
        prompt: _,
        choices: _,
        points: _,
        penalty,
        draw_group,
        scoring: _,
        attempts: _,
        shuffle: _,
        practice: _,
        correct_layer: _,
        incorrect_layer: _,
        try_again_layer: _,
        accepted: _,
        case_sensitive: _,
        numeric_answers,
        word_bank_text: _,
        word_bank_distractors: _,
        word_bank_reuse: _,
        pairs: _,
        hotspot_image: _,
        regions: _,
        markers: _,
        require_all_regions: _,
        drag_items: _,
        drop_targets: _,
        snap_to_center: _,
        return_if_wrong: _,
        one_per_target: _,
        drop_states_on_submit: _,
        object_feedback: _,
        correct_when,
        frame: _,
        prompt_object: _,
        prompt_frame: _,
        layout_prompt_frame: _,
        rows_frame: _,
        answers_frame: _,
        input_object: _,
        prompt_style,
        answer_style,
        timing: _,
        entrance: _,
        drop_downs,
        pick_on_slide,
        how_many,
        time_limit_s,
    } = question;
    *penalty != 0
        || !draw_group.is_empty()
        || *drop_downs
        || *pick_on_slide
        || *how_many
        || time_limit_s.is_some()
        || prompt_style.as_ref().is_some_and(text_style_needs_v2)
        || answer_style.as_ref().is_some_and(text_style_needs_v2)
        || numeric_answers.iter().any(numeric_answer_needs_v2)
        || correct_when
            .as_ref()
            .is_some_and(|c| condition_needs_v2(c, 0))
}

fn numeric_answer_needs_v2(answer: &NumericAnswer) -> bool {
    let NumericAnswer {
        condition: _,
        value: _,
        upper: _,
        tolerance,
    } = answer;
    tolerance.is_some()
}

fn trigger_needs_v2(trigger: &Trigger) -> bool {
    let Trigger {
        when,
        action,
        condition,
        disabled: _,
    } = trigger;
    event_needs_v2(when)
        || action_needs_v2(action)
        || condition.as_ref().is_some_and(|c| condition_needs_v2(c, 0))
}

fn event_needs_v2(event: &Event) -> bool {
    match event {
        Event::TimelineStarts { .. }
        | Event::TimelineEnds { .. }
        | Event::TimelineReaches { .. }
        | Event::Click { .. }
        | Event::DoubleClick { .. }
        | Event::ClickOutside { .. }
        | Event::HoverStart { .. }
        | Event::HoverEnd { .. }
        | Event::VariableChanges { .. }
        | Event::StateChanges { .. }
        | Event::MediaEnds { .. }
        | Event::CueReached { .. }
        | Event::KeyPressed { .. }
        | Event::DroppedOn { .. }
        | Event::ObjectsIntersect { .. }
        | Event::ObjectsStopIntersecting { .. }
        | Event::Submit
        | Event::ChoiceSelected { .. }
        | Event::AnimationCompletes { .. }
        | Event::MarkerOpened { .. }
        | Event::MarkerClosed { .. }
        | Event::TimerEnds { .. } => false,
        Event::FocusGained { .. }
        | Event::FocusLost { .. }
        | Event::SlideLeft
        | Event::LayerShown { .. }
        | Event::LayerHidden { .. }
        | Event::MediaStarts { .. }
        | Event::MediaPauses { .. }
        | Event::MediaReaches { .. }
        | Event::RightClick { .. }
        | Event::SliderReleased { .. }
        | Event::PlayerButtonPressed { .. } => true,
    }
}

fn action_needs_v2(action: &Action) -> bool {
    match action {
        Action::JumpToSlide { .. }
        | Action::HideLayer { .. }
        | Action::ChangeState { .. }
        | Action::PlayMedia { .. }
        | Action::PauseMedia { .. }
        | Action::ToggleMedia { .. }
        | Action::StopMedia { .. }
        | Action::MoveOnPath { .. }
        | Action::MoveToStart { .. }
        | Action::Emphasize { .. }
        | Action::PauseTimeline { .. }
        | Action::ResumeTimeline { .. }
        | Action::SubmitQuestion
        | Action::SubmitResults
        | Action::RetryQuiz
        | Action::ReviewQuiz
        | Action::ExitReview
        | Action::PrintSlide
        | Action::CompleteCourse { .. }
        | Action::ExitCourse
        | Action::RunJavaScript { .. }
        | Action::LightboxSlide { .. }
        | Action::CloseLightbox
        | Action::StartTimer { .. }
        | Action::PauseTimer { .. }
        | Action::ResetTimer { .. } => false,
        Action::ShowLayer { others, .. } => others.is_some(),
        Action::SetVariable { op, value, .. } => {
            var_op_needs_v2(*op) || value.as_ref().is_some_and(value_source_needs_v2)
        }
        Action::RestartCourse { confirm } => *confirm,
        Action::OpenUrl { window, .. } => window.is_some(),
        Action::SeekTimeline { .. }
        | Action::StopAllMedia
        | Action::SetFocus { .. }
        | Action::ResetObjectStates
        | Action::PrintResults
        | Action::OpenFile { .. } => true,
    }
}

fn var_op_needs_v2(op: VarOp) -> bool {
    match op {
        VarOp::Assign
        | VarOp::Add
        | VarOp::Subtract
        | VarOp::Multiply
        | VarOp::Divide
        | VarOp::Toggle => false,
        VarOp::Append
        | VarOp::Modulo
        | VarOp::Min
        | VarOp::Max
        | VarOp::Round
        | VarOp::Absolute => true,
    }
}

fn value_source_needs_v2(source: &ValueSource) -> bool {
    match source {
        ValueSource::Constant(_) | ValueSource::Variable { .. } => false,
        ValueSource::Random { random } => random.uses_variable(),
    }
}

fn condition_needs_v2(condition: &Condition, depth: usize) -> bool {
    if depth > MAX_CONDITION_DEPTH {
        return false;
    }
    match condition {
        Condition::Compare { op, value, .. } => {
            cmp_op_needs_v2(*op) || value_source_needs_v2(value)
        }
        Condition::ObjectState { .. } => false,
        Condition::ObjectVisited { .. } => true,
        Condition::All(list) | Condition::Any(list) => list
            .iter()
            .any(|inner| condition_needs_v2(inner, depth.saturating_add(1))),
        Condition::Not(inner) => condition_needs_v2(inner, depth.saturating_add(1)),
    }
}

fn cmp_op_needs_v2(op: CmpOp) -> bool {
    match op {
        CmpOp::Eq
        | CmpOp::Ne
        | CmpOp::Lt
        | CmpOp::Le
        | CmpOp::Gt
        | CmpOp::Ge
        | CmpOp::Contains
        | CmpOp::EqIgnoreCase
        | CmpOp::ContainsIgnoreCase => false,
        CmpOp::StartsWith
        | CmpOp::StartsWithIgnoreCase
        | CmpOp::EndsWith
        | CmpOp::EndsWithIgnoreCase
        | CmpOp::IsEmpty => true,
    }
}

fn object_needs_v2(object: &Object) -> bool {
    let Object {
        id: _,
        name: _,
        kind,
        frame: _,
        timing: _,
        states,
        initial_state: _,
        state_transition_ms: _,
        entrance: _,
        exit: _,
        motion_paths,
        emphasis: _,
        group: _,
        former_group: _,
        panel: _,
        rotation: _,
        flip_h: _,
        flip_v: _,
        opacity: _,
        shadow,
        glow: _,
        backdrop,
        locked: _,
        editor_hidden: _,
        button_set: _,
        drag: _,
        focus_order: _,
        decorative: _,
        description: _,
        placeholder: _,
        stretch: _,
        place: _,
        phone,
    } = object;
    backdrop.is_some()
        || phone.as_ref().is_some_and(|p| !p.is_empty())
        || shadow.as_ref().is_some_and(shadow_needs_v2)
        || motion_paths.iter().any(motion_path_needs_v2)
        || states.iter().any(state_needs_v2)
        || object_kind_needs_v2(kind)
}

fn shadow_needs_v2(shadow: &Shadow) -> bool {
    let Shadow {
        color: _,
        offset_x: _,
        offset_y: _,
        blur: _,
        inner,
        more,
    } = shadow;
    *inner || !more.is_empty()
}

fn outline_needs_v2(outline: &Outline) -> bool {
    let Outline {
        color: _,
        width: _,
        dash: _,
        dash_pattern: _,
        join: _,
        miter_limit: _,
        cap,
        gradient,
    } = outline;
    *cap != LineCap::Flat || gradient.is_some()
}

fn motion_path_needs_v2(mp: &MotionPath) -> bool {
    let MotionPath {
        id: _,
        points: _,
        controls: _,
        start_ms: _,
        clock,
        duration_ms: _,
        easing: _,
        reverse: _,
        relative: _,
        orient: _,
        auto_reverse: _,
        restart: _,
        repeat,
        speed_px_s,
    } = mp;
    *repeat != 1 || speed_px_s.is_some() || !clock.is_default()
}

fn text_style_needs_v2(style: &TextStyle) -> bool {
    let TextStyle {
        font: _,
        size: _,
        color: _,
        bold: _,
        weight: _,
        italic: _,
        underline: _,
        underline_style: _,
        underline_color: _,
        strikethrough: _,
        baseline: _,
        letter_spacing: _,
        caps: _,
        align: _,
        valign: _,
        wrap: _,
        insets: _,
        direction,
        columns: _,
        column_gap: _,
    } = style;
    text_direction_needs_v2(*direction)
}

fn text_direction_needs_v2(direction: TextDirection) -> bool {
    match direction {
        TextDirection::Horizontal | TextDirection::Vertical | TextDirection::Vertical270 => false,
        TextDirection::Stacked => true,
    }
}

fn autofit_needs_v2(autofit: Autofit) -> bool {
    match autofit {
        Autofit::None | Autofit::Shrink | Autofit::Grow => false,
        Autofit::Scroll => true,
    }
}

fn shape_text_needs_v2(text: &ShapeText) -> bool {
    let ShapeText {
        text: _,
        style,
        runs: _,
        paragraphs: _,
        autofit,
    } = text;
    text_style_needs_v2(style) || autofit_needs_v2(*autofit)
}

fn path_needs_v2(path: &Path) -> bool {
    let Path {
        points: _,
        subpaths: _,
        style: _,
        closed: _,
        fill: _,
        fill_style: _,
        outline,
        start_end: _,
        end_end: _,
        connector: _,
        start_glue: _,
        end_glue: _,
        text,
    } = path;
    outline_needs_v2(outline) || text.as_ref().is_some_and(shape_text_needs_v2)
}

fn state_needs_v2(state: &StateDef) -> bool {
    let StateDef {
        name: _,
        fill: _,
        text: _,
        description,
        src: _,
        crop: _,
        clear_crop: _,
        image_shape: _,
        clear_image_shape: _,
        fill_style: _,
        clear_fill_style: _,
        outline,
        clear_outline: _,
        text_style,
        runs: _,
        paragraphs: _,
        autofit,
        opacity: _,
        shadow,
        clear_shadow: _,
        glow: _,
        clear_glow: _,
        rotation: _,
        flip_h: _,
        flip_v: _,
        scale: _,
        frame: _,
        extras,
    } = state;
    description.is_some()
        || outline.as_ref().is_some_and(outline_needs_v2)
        || text_style.as_ref().is_some_and(text_style_needs_v2)
        || autofit.is_some_and(autofit_needs_v2)
        || shadow.as_ref().is_some_and(shadow_needs_v2)
        || extras.iter().any(state_extra_needs_v2)
}

fn state_extra_needs_v2(extra: &StateExtra) -> bool {
    let StateExtra {
        id: _,
        name: _,
        kind,
        frame: _,
        rotation: _,
        flip_h: _,
        flip_v: _,
        opacity: _,
        shadow,
        glow: _,
    } = extra;
    shadow.as_ref().is_some_and(shadow_needs_v2)
        || match kind {
            StateExtraKind::Shape { outline, text, .. } => {
                outline.as_ref().is_some_and(outline_needs_v2)
                    || text.as_ref().is_some_and(shape_text_needs_v2)
            }
            StateExtraKind::Image { outline, .. } => outline.as_ref().is_some_and(outline_needs_v2),
            StateExtraKind::Text {
                style,
                autofit,
                outline,
                ..
            } => {
                text_style_needs_v2(style)
                    || autofit_needs_v2(*autofit)
                    || outline.as_ref().is_some_and(outline_needs_v2)
            }
            StateExtraKind::Path { path } => path_needs_v2(path),
        }
}

fn icon_background_needs_v2(bg: &IconBackground) -> bool {
    let IconBackground {
        shape: _,
        fill: _,
        outline,
        padding: _,
    } = bg;
    outline.as_ref().is_some_and(outline_needs_v2)
}

fn table_cell_needs_v2(cell: &TableCell) -> bool {
    let TableCell {
        text: _,
        style,
        runs: _,
        paragraphs: _,
        fill: _,
        row_span: _,
        col_span: _,
        valign: _,
        borders,
        margins: _,
    } = cell;
    text_style_needs_v2(style) || cell_borders_need_v2(borders)
}

fn cell_borders_need_v2(borders: &CellBorders) -> bool {
    let CellBorders {
        top,
        right,
        bottom,
        left,
    } = borders;
    [top, right, bottom, left]
        .into_iter()
        .flatten()
        .any(outline_needs_v2)
}

fn table_borders_need_v2(borders: &TableBorders) -> bool {
    let TableBorders {
        outer,
        inner,
        hide_style_edges: _,
    } = borders;
    [outer, inner].into_iter().flatten().any(outline_needs_v2)
}

fn chart_series_needs_v2(series: &ChartSeries) -> bool {
    let ChartSeries {
        name: _,
        values: _,
        color,
        point_colors,
    } = series;
    color.is_none() || point_colors.iter().any(Option::is_none)
}

fn object_kind_needs_v2(kind: &ObjectKind) -> bool {
    match kind {
        ObjectKind::Text {
            text: _,
            style,
            runs: _,
            paragraphs: _,
            autofit,
            text_style: _,
            outline,
            fill: _,
            point_text: _,
        } => {
            text_style_needs_v2(style)
                || autofit_needs_v2(*autofit)
                || outline.as_ref().is_some_and(outline_needs_v2)
        }
        ObjectKind::Shape {
            shape: _,
            fill: _,
            fill_style: _,
            outline,
            text,
            adjust: _,
            reflection: _,
            soft_edge: _,
            effect_3d: _,
        } => {
            outline.as_ref().is_some_and(outline_needs_v2)
                || text.as_ref().is_some_and(shape_text_needs_v2)
        }
        ObjectKind::Image {
            src: _,
            alt: _,
            crop: _,
            outline,
            shape: _,
            adjust: _,
            reflection: _,
            soft_edge: _,
            effect_3d: _,
            zoomable: _,
            frame: _,
            compression: _,
        } => outline.as_ref().is_some_and(outline_needs_v2),
        ObjectKind::Audio {
            src: _,
            autoplay: _,
            captions: _,
            caption_tracks,
            volume: _,
            trim: _,
            cuts: _,
            splits: _,
            compression: _,
            fade_in_ms: _,
            fade_out_ms: _,
            loop_playback: _,
            rate,
            narration,
        } => !caption_tracks.is_empty() || !is_normal_media_rate(rate) || narration.is_some(),
        ObjectKind::Video {
            src: _,
            autoplay: _,
            captions: _,
            caption_tracks,
            volume: _,
            trim: _,
            cuts: _,
            splits: _,
            cues: _,
            poster: _,
            compression: _,
            new_window: _,
            fade_in_ms: _,
            fade_out_ms: _,
            controls: _,
            rate,
            loop_playback,
        } => !caption_tracks.is_empty() || !is_normal_media_rate(rate) || *loop_playback,
        ObjectKind::Button {
            label: _,
            fill: _,
            fill_style: _,
            style,
            icon: _,
            outline,
            reflection: _,
            soft_edge: _,
            effect_3d: _,
        } => {
            style.as_ref().is_some_and(text_style_needs_v2)
                || outline.as_ref().is_some_and(outline_needs_v2)
        }
        ObjectKind::Path { path } => path_needs_v2(path),
        ObjectKind::Icon {
            name: _,
            style: _,
            path: _,
            even_odd: _,
            fill: _,
            outline,
            background,
        } => {
            outline.as_ref().is_some_and(outline_needs_v2)
                || background.as_ref().is_some_and(icon_background_needs_v2)
        }
        ObjectKind::Table {
            columns: _,
            rows,
            borders,
            header_row: _,
            plain_header: _,
            total_row: _,
            first_column: _,
            last_column: _,
            banded_rows: _,
            banded_columns: _,
            style: _,
        } => {
            table_borders_need_v2(borders)
                || rows
                    .iter()
                    .any(|row| row.cells.iter().any(table_cell_needs_v2))
        }
        ObjectKind::Chart {
            chart_kind: _,
            title: _,
            categories,
            series,
            legend: _,
            category_axis_title: _,
            value_axis_title: _,
            show_values: _,
            slice_labels,
            patterns: _,
            number_format: _,
            prefix: _,
            suffix: _,
            min: _,
            max: _,
            font: _,
            text_size: _,
            bold,
            italic,
            text_color: _,
            background: _,
        } => {
            categories.len() > V1_CHART_MAX_CATEGORIES
                || slice_labels.is_some()
                || *bold
                || *italic
                || series.iter().any(chart_series_needs_v2)
        }
        ObjectKind::Timer {
            duration_ms: _,
            format: _,
            autostart: _,
            style,
        } => text_style_needs_v2(style),
        ObjectKind::Web {
            source: _,
            trusted: _,
            single_file: _,
        }
        | ObjectKind::TextEntry {
            variable: _,
            placeholder: _,
            multiline: _,
            max_chars: _,
        }
        | ObjectKind::Slider {
            variable: _,
            min: _,
            max: _,
            step: _,
            orientation: _,
            handle_size: _,
        }
        | ObjectKind::Dial {
            variable: _,
            min: _,
            max: _,
            step: _,
            start_angle: _,
            end_angle: _,
        }
        | ObjectKind::Checkbox {
            variable: _,
            label: _,
        }
        | ObjectKind::RadioGroup {
            variable: _,
            options: _,
        }
        | ObjectKind::Marker {
            title: _,
            body: _,
            runs: _,
            paragraphs: _,
            icon: _,
            color: _,
            label_width: _,
            label_side: _,
        }
        | ObjectKind::ScrollPanel {
            content_height: _,
            bar: _,
        }
        | ObjectKind::ProgressMeter {
            variable: _,
            min: _,
            max: _,
            style: _,
            show_value: _,
        }
        | ObjectKind::Lottie {
            src: _,
            loop_playback: _,
            autoplay: _,
            speed: _,
        }
        | ObjectKind::Spotlight {
            targets: _,
            hole: _,
            shape: _,
            adjust: _,
            veil: _,
            opacity: _,
            padding: _,
        }
        | ObjectKind::Hotspot {
            shape: _,
            points: _,
            label: _,
        } => false,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use serde_json::{Value as Json, json};

    use crate::{Course, SCHEMA_VERSION};

    fn minimal() -> Course {
        Course::from_json(
            &json!({
                "schema_version": 1,
                "id": "c",
                "title": "Course",
                "scenes": [{
                    "id": "sc1",
                    "title": "Scene",
                    "slides": [{ "id": "s1", "title": "One", "objects": [] }]
                }]
            })
            .to_string(),
        )
        .expect("minimal course")
    }

    fn saved_version(course: &Course) -> u64 {
        let pretty: Json = serde_json::from_str(&course.to_json().expect("pretty")).expect("json");
        let compact: Json =
            serde_json::from_str(&course.to_json_compact().expect("compact")).expect("json");
        let v = pretty["schema_version"].as_u64().expect("version");
        assert_eq!(
            compact["schema_version"].as_u64(),
            Some(v),
            "compact and pretty must agree"
        );
        v
    }

    #[test]
    fn plain_course_writes_v1_and_reads_v1_and_v2() {
        let c = minimal();
        assert_eq!(SCHEMA_VERSION, 2);
        assert_eq!(c.required_schema_version(), 1);
        assert_eq!(saved_version(&c), 1);

        // Version 2 opens cleanly, and re-saves as 1 when no v2 features are used.
        let v2_plain = Course::from_json(
            &json!({
                "schema_version": 2,
                "id": "c",
                "title": "Course",
                "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{ "id": "s1", "title": "One", "objects": [] }] }]
            })
            .to_string(),
        )
        .expect("v2 opens");
        let errs: Vec<_> = v2_plain
            .validate()
            .into_iter()
            .filter(|i| i.severity == crate::Severity::Error)
            .collect();
        assert!(errs.is_empty(), "{errs:?}");
        assert_eq!(saved_version(&v2_plain), 1);

        // Version 3 is refused with a plain message.
        let err = Course::from_json(
            &json!({
                "schema_version": 3,
                "id": "c",
                "title": "Course",
                "scenes": [],
                "future_field": true
            })
            .to_string(),
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.contains("newer CourseCraft") && err.contains("version 3"),
            "{err}"
        );
    }

    #[test]
    fn table_and_cell_borders_with_new_outline_options_write_v2() {
        let table = |borders: Json, cell: Json| {
            Course::from_json(
                &json!({
                    "schema_version": 1, "id": "c", "title": "Course",
                    "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
                        "id": "s1", "title": "One",
                        "objects": [{
                            "id": "t1",
                            "frame": { "x": 0, "y": 0, "w": 200, "h": 100 },
                            "kind": {
                                "type": "table", "columns": [1.0], "borders": borders,
                                "rows": [{ "height": 1.0, "cells": [{ "text": "A", "borders": cell }] }]
                            }
                        }]
                    }] }]
                })
                .to_string(),
            )
            .expect("course")
        };
        let plain = json!({ "color": "#000000", "width": 2 });
        assert_eq!(
            saved_version(&table(json!({ "outer": plain }), json!({ "top": plain }))),
            1
        );
        let round = json!({ "color": "#000000", "width": 2, "cap": "round" });
        let shaded = json!({ "color": "#000000", "width": 2, "gradient": {
            "type": "linear",
            "stops": [{ "color": "#000000", "position": 0 }, { "color": "#FFFFFF", "position": 1 }]
        } });
        for edge in [&round, &shaded] {
            for side in ["outer", "inner"] {
                let course = table(json!({ side: edge }), json!({}));
                assert_eq!(saved_version(&course), 2, "table {side} {edge}");
            }
            for side in ["top", "right", "bottom", "left"] {
                let course = table(json!({}), json!({ side: edge }));
                assert_eq!(saved_version(&course), 2, "cell {side} {edge}");
            }
        }
    }

    #[test]
    fn chart_with_explicit_v1_colors_stays_v1_while_auto_colors_write_v2() {
        let v1_chart = Course::from_json(
            &json!({
                "schema_version": 1,
                "id": "c",
                "title": "Course",
                "scenes": [{
                    "id": "sc1",
                    "title": "Scene",
                    "slides": [{
                        "id": "s1",
                        "title": "One",
                        "objects": [{
                            "id": "ch1",
                            "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 300.0 },
                            "kind": {
                                "type": "chart",
                                "chart_kind": "column",
                                "categories": ["A", "B"],
                                "series": [{ "name": "S1", "values": [1.0, 2.0], "color": "#2F6FEB" }]
                            }
                        }]
                    }]
                }]
            })
            .to_string(),
        )
        .expect("v1 chart");
        assert_eq!(saved_version(&v1_chart), 1);

        let auto_chart = Course::from_json(
            &json!({
                "schema_version": 2,
                "id": "c",
                "title": "Course",
                "scenes": [{
                    "id": "sc1",
                    "title": "Scene",
                    "slides": [{
                        "id": "s1",
                        "title": "One",
                        "objects": [{
                            "id": "ch1",
                            "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 300.0 },
                            "kind": {
                                "type": "chart",
                                "chart_kind": "column",
                                "categories": ["A", "B"],
                                "series": [{ "name": "S1", "values": [1.0, 2.0] }]
                            }
                        }]
                    }]
                }]
            })
            .to_string(),
        )
        .expect("auto chart");
        assert_eq!(saved_version(&auto_chart), 2);
    }

    #[test]
    fn every_v2_feature_raises_saved_schema_version_to_2() {
        let cases: &[(&str, Json)] = &[
            ("languages", json!({ "languages": [{ "tag": "fr" }] })),
            (
                "shown",
                json!({ "shown": { "tag": "fr", "slides": "fr", "captions": "en" } }),
            ),
            (
                "menu",
                json!({ "menu": { "numbered": true, "entries": [] } }),
            ),
            (
                "question_defaults",
                json!({ "question_defaults": { "points": 5 } }),
            ),
            (
                "quizzes",
                json!({ "quizzes": [{ "id": "q1", "title": "Q", "slide": "s1", "questions": ["s1"], "settings": { "passing_percent": 80 } }] }),
            ),
            (
                "components",
                json!({ "components": [{ "id": "comp1", "title": "C", "objects": [] }] }),
            ),
            (
                "player.phone_layout",
                json!({ "player": { "phone_layout": "column" } }),
            ),
            (
                "player.learner_settings",
                json!({ "player": { "learner_settings": true } }),
            ),
            (
                "player.backdrop",
                json!({ "player": { "backdrop": "media/bg.png" } }),
            ),
            ("player.size", json!({ "player": { "size": "actual" } })),
            (
                "player.layout=top_bar",
                json!({ "player": { "layout": "top_bar" } }),
            ),
            ("player.resume", json!({ "player": { "resume": "ask" } })),
            (
                "player.keyboard_shortcuts",
                json!({ "player": { "keyboard_shortcuts": false } }),
            ),
            (
                "player.buttons",
                json!({ "player": { "buttons": [{ "id": "b1", "label": "Help", "steps": [] }] } }),
            ),
            (
                "player.english_labels",
                json!({ "player": { "english_labels": true } }),
            ),
            (
                "theme.player.colors",
                json!({ "theme": { "player": { "colors": "theme" } } }),
            ),
            (
                "theme.player.radius",
                json!({ "theme": { "player": { "radius": 8 } } }),
            ),
            (
                "background_audio.duck_to",
                json!({ "background_audio": { "src": "a.mp3", "duck_to": 0.3 } }),
            ),
            (
                "quiz.passing_points",
                json!({ "quiz": { "passing_percent": 80, "passing_points": 10 } }),
            ),
            (
                "quiz.attempts",
                json!({ "quiz": { "passing_percent": 80, "attempts": 2 } }),
            ),
            (
                "variable.random_start",
                json!({ "variables": [{ "name": "n", "value": 0, "random_start": { "min": 1, "max": 5 } }] }),
            ),
            (
                "variable.empty_when_zero",
                json!({ "variables": [{ "name": "n", "value": 0, "empty_when_zero": true }] }),
            ),
            (
                "editor.slide_guides",
                json!({ "editor": { "slide_guides": { "s1": [{ "vertical": true, "at": 100.0 }] } } }),
            ),
            (
                "editor.last_publish.offline",
                json!({ "editor": { "last_publish": { "standard": "web", "offline": true } } }),
            ),
        ];

        for (label, patch) in cases {
            let mut base = json!({
                "schema_version": 1,
                "id": "c",
                "title": "Course",
                "scenes": [{
                    "id": "sc1",
                    "title": "Scene",
                    "slides": [{ "id": "s1", "title": "One", "objects": [] }]
                }]
            });
            if let (Some(dst), Some(src)) = (base.as_object_mut(), patch.as_object()) {
                for (k, v) in src {
                    dst.insert(k.clone(), v.clone());
                }
            }
            let c = Course::from_json(&base.to_string())
                .unwrap_or_else(|e| panic!("{label}: parse failed: {e}"));
            assert_eq!(saved_version(&c), 2, "{label} must write schema_version 2");
        }
    }

    #[test]
    fn slide_object_and_trigger_v2_features_write_v2() {
        let mut c = minimal();
        // Slide background layer
        c.scenes[0].slides[0]
            .background_layers
            .push(crate::BackgroundLayer {
                color: crate::Color("#112233".into()),
                fill_style: None,
                opacity: 0.5,
            });
        assert_eq!(saved_version(&c), 2);
        c.scenes[0].slides[0].background_layers.clear();
        assert_eq!(saved_version(&c), 1);

        // Object backdrop & phone & stacked text & scroll autofit & outline cap & inner shadow
        let slide_cases: &[(&str, Json)] = &[
            (
                "object.backdrop",
                json!({ "objects": [{ "id": "o1", "frame": { "x": 0, "y": 0, "w": 50, "h": 50 }, "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" }, "backdrop": { "blur": 10.0 } }] }),
            ),
            (
                "object.phone",
                json!({ "objects": [{ "id": "o1", "frame": { "x": 0, "y": 0, "w": 50, "h": 50 }, "kind": { "type": "text", "text": "Hi" }, "phone": { "hide": true } }] }),
            ),
            (
                "text.direction=stacked",
                json!({ "objects": [{ "id": "o1", "frame": { "x": 0, "y": 0, "w": 50, "h": 50 }, "kind": { "type": "text", "text": "Hi", "style": { "direction": "stacked" } } }] }),
            ),
            (
                "text.autofit=scroll",
                json!({ "objects": [{ "id": "o1", "frame": { "x": 0, "y": 0, "w": 50, "h": 50 }, "kind": { "type": "text", "text": "Hi", "autofit": "scroll" } }] }),
            ),
            (
                "outline.cap",
                json!({ "objects": [{ "id": "o1", "frame": { "x": 0, "y": 0, "w": 50, "h": 50 }, "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233", "outline": { "color": "#000000", "width": 2.0, "cap": "round" } } }] }),
            ),
            (
                "shadow.inner",
                json!({ "objects": [{ "id": "o1", "frame": { "x": 0, "y": 0, "w": 50, "h": 50 }, "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" }, "shadow": { "color": "#000000", "inner": true } }] }),
            ),
            (
                "video.loop",
                json!({ "objects": [{ "id": "o1", "frame": { "x": 0, "y": 0, "w": 50, "h": 50 }, "kind": { "type": "video", "src": "v.mp4", "loop": true } }] }),
            ),
            (
                "audio.rate",
                json!({ "objects": [{ "id": "o1", "frame": { "x": 0, "y": 0, "w": 50, "h": 50 }, "kind": { "type": "audio", "src": "a.mp3", "rate": 1.5 } }] }),
            ),
            (
                "audio.narration",
                json!({ "objects": [{ "id": "o1", "frame": { "x": 0, "y": 0, "w": 50, "h": 50 }, "kind": { "type": "audio", "src": "a.mp3", "narration": { "text": "Hi", "engine": "kokoro" } } }] }),
            ),
            (
                "trigger.event=slide_left",
                json!({ "triggers": [{ "when": { "event": "slide_left" }, "action": { "action": "jump_to_slide", "target": "next" } }] }),
            ),
            (
                "trigger.action=stop_all_media",
                json!({ "triggers": [{ "when": { "event": "timeline_starts" }, "action": { "action": "stop_all_media" } }] }),
            ),
            (
                "trigger.action=restart_course(confirm)",
                json!({ "triggers": [{ "when": { "event": "timeline_starts" }, "action": { "action": "restart_course", "confirm": true } }] }),
            ),
            (
                "trigger.condition=object_visited",
                json!({ "triggers": [{ "when": { "event": "timeline_starts" }, "action": { "action": "jump_to_slide", "target": "next" }, "condition": { "object_visited": { "object": "o1" } } }] }),
            ),
            (
                "question.penalty",
                json!({ "question": { "kind": "true_false", "prompt": "Q?", "choices": [{ "id": "a", "text": "T", "correct": true }, { "id": "b", "text": "F", "correct": false }], "penalty": 2 } }),
            ),
        ];

        for (label, patch) in slide_cases {
            let mut slide = json!({ "id": "s1", "title": "One", "objects": [] });
            if let (Some(dst), Some(src)) = (slide.as_object_mut(), patch.as_object()) {
                for (k, v) in src {
                    dst.insert(k.clone(), v.clone());
                }
            }
            let c = Course::from_json(
                &json!({
                    "schema_version": 1,
                    "id": "c",
                    "title": "Course",
                    "scenes": [{ "id": "sc1", "title": "Scene", "slides": [slide] }]
                })
                .to_string(),
            )
            .unwrap_or_else(|e| panic!("{label}: {e}"));
            assert_eq!(saved_version(&c), 2, "{label} must write schema_version 2");
        }
    }

    /// Compile-time field guard for leaf v1 model structs that hold no v2 fields
    /// yet. Every other v1 struct and enum is destructured exhaustively in
    /// `course_needs_v2` above, so adding a new optional field anywhere in the
    /// course model fails to compile until its schema version is decided.
    #[test]
    fn leaf_v1_structs_are_accounted_for_in_schema_versioning() {
        let _guard = |run: crate::TextRun,
                      para: crate::Paragraph,
                      choice: crate::Choice,
                      group: crate::Group,
                      res: crate::Resource,
                      gloss: crate::GlossaryEntry,
                      font: crate::FontFace,
                      comment: crate::Comment,
                      lrs: crate::ExternalLrsSettings,
                      qt: crate::QuizTracking,
                      cap: crate::CaptionStyle| {
            let crate::TextRun {
                text: _,
                bold: _,
                weight: _,
                italic: _,
                underline: _,
                strikethrough: _,
                baseline: _,
                letter_spacing: _,
                size: _,
                color: _,
                link: _,
                font: _,
                highlight: _,
                shadow: _,
                caps: _,
                underline_style: _,
                underline_color: _,
            } = run;
            let crate::Paragraph {
                direction: _,
                list: _,
                level: _,
                line_spacing: _,
                line_height: _,
                space_before: _,
                space_after: _,
                bullet: _,
                bullet_color: _,
                bullet_size: _,
                number_scheme: _,
                start_at: _,
                bullet_icon: _,
                bullet_scale: _,
                margin_left: _,
                indent: _,
                tab_stops: _,
                default_tab_stop: _,
            } = para;
            let crate::Choice {
                id: _,
                text: _,
                correct: _,
                points: _,
                frame: _,
                object: _,
                feedback_layer: _,
                picture: _,
            } = choice;
            let crate::Group {
                id: _,
                name: _,
                interactive: _,
                initial_state: _,
                focus_order: _,
                description: _,
                entrance: _,
                exit: _,
                emphasis: _,
            } = group;
            let crate::Resource {
                id: _,
                title: _,
                target: _,
            } = res;
            let crate::GlossaryEntry {
                id: _,
                term: _,
                definition: _,
            } = gloss;
            let crate::FontFace {
                family: _,
                style: _,
                weight: _,
                src: _,
                fallback: _,
            } = font;
            let crate::Comment {
                id: _,
                reply_to: _,
                slide_id: _,
                layer_id: _,
                x: _,
                y: _,
                time_ms: _,
                reviewer: _,
                date: _,
                text: _,
                status: _,
                round: _,
                source_course_id: _,
                source_course_version: _,
            } = comment;
            let crate::ExternalLrsSettings {
                enabled: _,
                endpoint: _,
                key: _,
                secret: _,
                activity_id_base: _,
            } = lrs;
            let crate::QuizTracking { slide: _ } = qt;
            let crate::CaptionStyle {
                font: _,
                size_permille: _,
                text_color: _,
                background_color: _,
                background_opacity: _,
                position: _,
            } = cap;
        };
    }
}
