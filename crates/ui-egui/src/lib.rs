//! CourseCraft editor UI (L6).
//!
//! The egui editor: menus generated from the engine's command registry, the
//! slides panel, the canvas and the editing panels. It reads the course to
//! draw and changes it only through `coursecraft_engine::Session::execute`,
//! so undo, atomicity and validity come from the engine. It never touches the
//! filesystem; the app shell handles the `EditorRequest`s it returns.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

#[cfg(not(target_arch = "wasm32"))]
pub use coursecraft_render::IndexFontProvider;
pub use coursecraft_render::SystemFontProvider;

// First, so `tl!` reads as defined before every other module.
pub mod ai_assess;
pub mod ai_panel;
pub mod ai_settings;
pub mod ai_write;
pub mod all_triggers;
#[cfg(test)]
mod all_triggers_tests;
pub mod alt_text;
pub mod anim_panel;
pub mod anim_preview;
pub mod audio_ai;
#[cfg(test)]
mod audit_fix_tests;
mod autosave_drafts;
pub mod canvas;
pub mod clipboard;
pub(crate) mod clipboard_files;
#[cfg(test)]
mod clipboard_files_tests;
pub mod clipboard_media;
#[cfg(test)]
mod clipboard_media_tests;
mod clock;
pub mod coach;
pub(crate) mod command_search;
pub mod comments_panel;
pub mod components_ui;
pub mod connect_agent;
mod content_region;
pub mod contrast_fix;
#[cfg(test)]
mod contrast_fix_tests;
pub mod convert_question;
pub mod course_map;
pub mod course_map_lines;
pub mod course_map_view;
pub mod course_report_ui;
pub mod course_settings;
pub mod crop;
pub mod cursor_dialog;
mod design_gallery;
pub mod dialog;
pub mod dialog_form;
pub mod document;
#[cfg(test)]
mod hunt_m116_a_tests;
mod phone_view;

/// Thread-local counters used by tests to verify that unsaved-work checks stay
/// lazy on desktop frames and cached across unchanged frames on the web.
#[cfg(debug_assertions)]
pub mod unsaved_check_counts {
    use std::cell::Cell;

    thread_local! {
        static DIALOG_EDIT_CHECKS: Cell<u64> = const { Cell::new(0) };
        static PLAYER_COURSE_COMPARES: Cell<u64> = const { Cell::new(0) };
        static LANGUAGE_TEXTS_SCANS: Cell<u64> = const { Cell::new(0) };
    }

    pub(crate) fn note_dialog_edit_check() {
        DIALOG_EDIT_CHECKS.set(DIALOG_EDIT_CHECKS.get().saturating_add(1));
    }

    #[must_use]
    pub fn dialog_edit_check_count() -> u64 {
        DIALOG_EDIT_CHECKS.get()
    }

    pub(crate) fn note_player_course_compare() {
        PLAYER_COURSE_COMPARES.set(PLAYER_COURSE_COMPARES.get().saturating_add(1));
    }

    #[must_use]
    pub fn player_course_compare_count() -> u64 {
        PLAYER_COURSE_COMPARES.get()
    }

    pub(crate) fn note_language_texts_scan() {
        LANGUAGE_TEXTS_SCANS.set(LANGUAGE_TEXTS_SCANS.get().saturating_add(1));
    }

    #[must_use]
    pub fn language_texts_scan_count() -> u64 {
        LANGUAGE_TEXTS_SCANS.get()
    }

    pub fn reset_all() {
        DIALOG_EDIT_CHECKS.set(0);
        PLAYER_COURSE_COMPARES.set(0);
        LANGUAGE_TEXTS_SCANS.set(0);
    }
}
pub mod elevenlabs;
pub mod export_dialog;
pub(crate) mod eyedropper;
pub mod feedback_import;
pub mod feedback_layouts;
pub mod find;
mod find_captions;
pub mod fonts;
#[cfg(test)]
mod import_resize_tests;
#[cfg(test)]
mod issue47_slide_size_typing_tests;
pub mod kokoro_voice;
#[cfg(test)]
mod m112_f4_chart_ui_tests;
#[cfg(test)]
mod m112_f8_chart_tests;
#[cfg(test)]
mod m112_s7_chart_ui_tests;
#[cfg(test)]
mod m112_s9_layout_tests;
pub mod slide_flow;
pub mod system_voice;
#[macro_use]
pub mod i18n;
pub(crate) mod button_border;
pub mod chart_data;
pub mod doc_tabs;
pub mod dock;
pub(crate) mod effect_3d_ui;
pub mod file_page;
mod glyphs;
pub mod grid_panel;
pub mod menu_tree_ui;
pub mod panels;
pub mod picture_gallery;
pub mod picture_style;
pub mod player_buttons_ui;
pub mod player_look_ui;
pub mod player_preview;
pub mod player_window;
pub mod ribbon;
#[cfg(test)]
mod scroll_audit;
pub(crate) mod selection_group;
pub(crate) mod shape_effects;
pub mod table_border_icons;
pub mod ui_state;
pub use ui_state::{
    ActiveArea, AuditFindingSummary, CourseUiState, CropSession, DrawTool, InlineEditSelection,
    MediaRefsCache, PendingWebFolder, PlaceholderChoice, PlacementTool, PropertiesListCache,
    RESTRICTED_FONT_NOTE, StateEditSession, SyncRevision, SystemFontChoice, UiState,
    ValidationIssueSummary,
};
#[allow(unused_imports)]
pub(crate) use ui_state::{CanvasComposeCache, InlineEditTargetRef, NudgeBurst};
mod about;
pub mod bullets_dialog;
pub mod clip_play;
pub(crate) mod drag_preview;
pub mod font_picker;
pub mod format_painter;
#[cfg(test)]
mod hidden_controls_tests;
pub mod history;
pub(crate) mod hover_preview;
pub mod icon_ui;
#[cfg(test)]
mod icon_ui_tests;
pub mod import_report;
#[cfg(test)]
mod import_report_tests;
pub mod input_insert;
pub mod insert_slide_dialog;
pub mod insert_text;
pub mod interaction_gallery;
pub mod interaction_insert;
pub mod languages;
#[cfg(test)]
mod languages_tests;
pub mod layers;
#[cfg(test)]
mod m83b_bullet_ui_tests;
#[cfg(test)]
mod m90c_status_dialog_tests;
#[cfg(test)]
mod m93_states_tests;
#[cfg(test)]
mod m94_t1_paste_tests;
#[cfg(test)]
mod m94_t2_editor_tests;
#[cfg(test)]
mod m94_t3_ui_tests;
#[cfg(test)]
mod m94_t4_shortcuts_tests;
#[cfg(test)]
mod m96_button_states_tests;
#[cfg(test)]
mod m96_regroup_ui_tests;
#[cfg(test)]
mod m96_states_ui_tests;
pub mod media_library;
mod media_store;
mod media_thumbs;
pub use media_store::MediaStore;
pub use theme_packs::{
    LoadedPack, PackTarget, ThemePackEntry, load_pack, pack_error_words, pack_file_name,
};
pub mod audio_editor;
pub mod captions_editor;
pub mod focus_order;
pub mod issue_text;
mod layout_schematic;
pub mod menu;
pub mod narration_again;
mod new_slide_menu;
pub mod object_names;
pub mod outline;
pub mod preferences;
pub mod preview;
pub mod preview_lms;
pub mod preview_settings;
pub mod preview_why;
pub mod project_links;
pub mod properties;
pub mod publish;
pub mod question;
pub mod question_form;
pub mod question_media;
mod quiz_ui;
pub mod record_narration;
pub mod record_webcam;
pub mod replace_crop;
pub mod report;
mod requests;
#[cfg(test)]
mod start_and_slides_tests;
pub mod video_editor;
pub use requests::{AiPurpose, EditorRequest, PendingImagePick, PlayerImage};
pub mod resources_ui;
pub mod rulers;
mod saving_modal;
mod screenshot;
pub use saving_modal::{drop_editing_input, show_saving_modal};
pub use screenshot::ScreenshotSupport;
pub mod selection;
pub mod shape_gallery;
pub mod shortcuts;
#[cfg(test)]
pub(crate) use shortcuts::registry_shortcuts;
pub mod renderer;
pub mod slide_size_dialog;
pub mod slides;
pub mod snap;
pub mod snapshot;
pub mod spell_check;
pub mod state_text_route;
pub mod states;
pub mod status;
pub mod sync_narration;
pub mod text_format;
pub mod text_styles_ui;
pub mod text_units;
pub mod theme_dialog;
pub mod theme_packs;
pub mod timeline;
pub mod timeline_bars;
pub mod timeline_menu;
pub mod timeline_playback;
pub mod timeline_scale;
pub mod timeline_stagger;
pub mod timeline_timing;
pub mod timeline_transcript;
pub mod toolbar;
pub mod tracking_ui;
pub mod transcription;
pub mod translate_ai;
pub mod translation;
mod trigger_actions;
mod trigger_pickers;
pub mod triggers;
pub(crate) mod triggers_inline;
pub mod tutorials;
pub mod variables;
pub mod version_history;
pub mod web_insert;
pub mod welcome;
pub mod widgets;
mod workspaces;

#[cfg(test)]
mod alt_text_tests;
#[cfg(test)]
mod audio_ai_tests;
#[cfg(test)]
#[cfg(test)]
mod base_slide_view_tests;
#[cfg(test)]
mod bh1212_a_tests;
#[cfg(test)]
mod bh1212_b_tests;
#[cfg(test)]
mod bughunt_insert;
#[cfg(test)]
mod bughunt_m24_canvas;
#[cfg(test)]
mod bughunt_m24_rename;
#[cfg(test)]
mod bughunt_m24_stress;
#[cfg(test)]
mod bughunt_m24b_canvas;
#[cfg(test)]
mod bughunt_m24b_format;
#[cfg(test)]
mod bughunt_m24b_misc;
#[cfg(test)]
mod bughunt_m24b_trigger;
#[cfg(test)]
mod bughunt_m25_templates;
#[cfg(test)]
mod bughunt_m26_a10_question_panel;
#[cfg(test)]
mod bughunt_m26_a11_format_painter;
#[cfg(test)]
mod bughunt_m26_a12_preview_close;
#[cfg(test)]
mod bughunt_m26_a1_text_format;
#[cfg(test)]
mod bughunt_m26_a2_gradients;
#[cfg(test)]
mod bughunt_m26_a4_timeline;
#[cfg(test)]
mod bughunt_m26_a5_shape_preview;
#[cfg(test)]
mod bughunt_m26_a6_dialogs;
#[cfg(test)]
mod bughunt_m26_a7_video;
#[cfg(test)]
mod bughunt_m26_a9_base_slide_view;
#[cfg(test)]
mod bughunt_m26_crosscut;
#[cfg(test)]
mod bughunt_m26_f19_fonts_inline_edit;
#[cfg(test)]
mod bughunt_menus;
#[cfg(test)]
mod bughunt_stress;
#[cfg(test)]
mod bughunt_undo;
#[cfg(test)]
mod canvas_speed_tests;
#[cfg(test)]
mod course_settings_tabs_tests;
#[cfg(test)]
mod daily_fixes_tests;
#[cfg(test)]
mod dialog_layout_tests;
#[cfg(test)]
mod dialog_reopen_tests;
#[cfg(test)]
mod doc_tabs_tests;
#[cfg(test)]
mod dock_tests;
#[cfg(test)]
mod document_tests;
#[cfg(test)]
mod eyedropper_tests;
#[cfg(test)]
mod f22_fill_outline_dash_tests;
#[cfg(test)]
mod f24_exit_animation_labels_tests;
#[cfg(test)]
mod file_page_tests;
#[cfg(test)]
mod fill_style_tests;
#[cfg(test)]
mod find_captions_tests;
#[cfg(test)]
mod find_tests;
#[cfg(test)]
mod fix_a_shell_tests;
#[cfg(test)]
mod fix_b_canvas_tests;
#[cfg(test)]
mod fix_c_fields_tests;
#[cfg(test)]
mod fix_d_ribbon_tests;
#[cfg(test)]
mod font_harness_tests;
#[cfg(test)]
mod font_picker_tests;
#[cfg(test)]
mod github_32_33_tests;
#[cfg(test)]
mod github_34_tests;
#[cfg(test)]
mod github_35_tests;
#[cfg(test)]
mod github_37_tests;
#[cfg(test)]
mod github_39_tests;
#[cfg(test)]
mod guard_counters;
#[cfg(test)]
mod guard_tests;
#[cfg(test)]
mod h7_video_revisit_tests;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod hunt0170_d_tests;
#[cfg(test)]
mod hunt0170_e_tests;
#[cfg(test)]
mod hunt0180_b_tests;
#[cfg(test)]
mod hunt0190_d_tests;
#[cfg(test)]
mod hunt0191_a_tests;
#[cfg(test)]
mod hunt0191_b_tests;
#[cfg(test)]
mod hunt0210_a_tests;
#[cfg(test)]
mod hunt0210_d_tests;
#[cfg(test)]
mod hunt0220_d_tests;
#[cfg(test)]
mod huntm109_a_tests;
#[cfg(test)]
mod i18n_layout_tests;
#[cfg(test)]
mod i18n_rtl_tests;
#[cfg(test)]
mod i18n_tests;
#[cfg(test)]
mod idle_tests;
#[cfg(test)]
mod issue43_text_colour_field_tests;
#[cfg(test)]
mod issue8_timeline_group_tests;
#[cfg(test)]
mod kokoro_voice_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod m100_s13b_tests;
#[cfg(test)]
mod m100_s14a_tests;
#[cfg(test)]
mod m100_s14b_tests;
#[cfg(test)]
mod m100_s15a_tests;
#[cfg(test)]
mod m101_56_inline_selection_tests;
#[cfg(test)]
mod m101_57_question_form_layout_tests;
#[cfg(test)]
mod m101_t6a_transcription_ui_tests;
#[cfg(test)]
mod m101_t7_timeline_word_strip_tests;
#[cfg(test)]
mod m101_t8_word_context_menu_tests;
#[cfg(test)]
mod m102_s1_picture_multiselect_tests;
#[cfg(test)]
mod m102_s2_map_and_preview_tests;
#[cfg(test)]
mod m102_s3_layer_media_and_empty_textbox_tests;
#[cfg(test)]
mod m102_s4_timeline_cues_and_snap_guide_tests;
#[cfg(test)]
mod m102_s5_crop_readout_and_publish_title_tests;
#[cfg(test)]
mod m104_s6_tests;
#[cfg(test)]
mod m105_s7_feedback_import_tests;
#[cfg(test)]
mod m105_s8_comments_panel_tests;
#[cfg(test)]
mod m105_s9_comment_pins_tests;
#[cfg(test)]
mod m114_autosave_tests;
#[cfg(test)]
mod m25_input_tests;
#[cfg(test)]
mod m26_text_format_tests;
#[cfg(test)]
mod m27_find_a11y_tests;
#[cfg(test)]
mod m27_layers_questions_tests;
#[cfg(test)]
mod m27_masters_scenes_tests;
#[cfg(test)]
mod m27_timeline_media_tests;
#[cfg(test)]
mod m27_triggers_states_tests;
#[cfg(test)]
mod m27_undo_clipboard_tests;
#[cfg(test)]
mod m29_edit_state_mode_tests;
#[cfg(test)]
mod m29_format_state_routing_tests;
#[cfg(test)]
mod m29_slice2_interactions_tests;
#[cfg(test)]
mod m29_state_extras_ui_tests;
#[cfg(test)]
mod m29_states_tab_tests;
#[cfg(test)]
mod m37_point_text_ui_tests;
#[cfg(test)]
mod m39_f_theme_size_tests;
#[cfg(test)]
mod m39_i_insert_tests;
#[cfg(test)]
mod m39_l_triggers_layers_tests;
#[cfg(test)]
mod m39_p_paste_focus_tests;
#[cfg(test)]
mod m39_t_text_tests;
#[cfg(test)]
mod m41_convert_tests;
#[cfg(test)]
mod m41_cursor_tests;
#[cfg(test)]
mod m41_feedback_layouts_tests;
#[cfg(test)]
mod m41_master_placeholder_tests;
#[cfg(test)]
mod m41_question_form_tests;
#[cfg(test)]
mod m41_question_media_tests;
#[cfg(test)]
mod m57_trigger_editor_tests;
#[cfg(test)]
mod m89_t2_tests;
#[cfg(test)]
mod m91_hotspot_tests;
#[cfg(test)]
mod narration_again_tests;
#[cfg(test)]
mod object_layer_tests;
#[cfg(test)]
mod rel0190_f4_tests;
#[cfg(test)]
mod rel0190_f5_tests;
#[cfg(test)]
mod rel0190_f6_tests;

#[cfg(test)]
mod bugfix_motion_transition_tests;
#[cfg(test)]
mod bugfix_multi_text_tests;
#[cfg(test)]
mod chart_ui_tests;
#[cfg(test)]
mod components_ui_tests;
#[cfg(test)]
mod m101_a11y_tests;
#[cfg(test)]
mod m101_anim_slide_tests;
#[cfg(test)]
mod m101_layout_scoped_tests;
#[cfg(test)]
mod m101_media_tests;
#[cfg(test)]
mod m101_properties_tests;
#[cfg(test)]
mod m101_size_tests;
#[cfg(test)]
mod m101_t9_sync_and_captions_tests;
#[cfg(test)]
mod m101_table_tests;
#[cfg(test)]
mod m101_text_style_tests;
#[cfg(test)]
mod m109_s7_timeline_cuts_tests;
#[cfg(test)]
mod m109_s8_timeline_trim_tests;
#[cfg(test)]
mod m109_s9_tests;
#[cfg(test)]
mod m110_b2_tests;
#[cfg(test)]
mod m110_s1_tests;
#[cfg(test)]
mod m110_s2_tests;
#[cfg(test)]
mod m110_s3_tests;
#[cfg(test)]
mod m110_s4_tests;
#[cfg(test)]
mod m110_s5_tests;
#[cfg(test)]
mod m110_s7_tests;
#[cfg(test)]
mod m110_s8_tests;
#[cfg(test)]
mod m110_s9_tests;
#[cfg(test)]
mod m42_course_map_tests;
#[cfg(test)]
mod m42_path_options_tests;
#[cfg(test)]
mod m48_layer_bar_tests;
#[cfg(test)]
mod m48_nofill_effects_ui_tests;
#[cfg(test)]
mod m48_split_buttons_tests;
#[cfg(test)]
mod m49_group_anim_ui_tests;
#[cfg(test)]
mod m49_master_anim_ui_tests;
#[cfg(test)]
mod m50_command_search_tests;
#[cfg(test)]
mod m50_content_media_tests;
#[cfg(test)]
mod m50_editor_tests;
#[cfg(test)]
mod m50_hover_preview_tests;
#[cfg(test)]
mod m50_quiz_publish_tests;
#[cfg(test)]
mod m50_triggers_states_tests;
#[cfg(test)]
mod m51_autopilot_ui_tests;
#[cfg(test)]
mod m51_lms_panel_tests;
#[cfg(test)]
mod m51_logic_guard_ui_tests;
#[cfg(test)]
mod m51_why_panel_tests;
#[cfg(test)]
mod m52_b01_tests;
#[cfg(test)]
mod m52_b03_panels_tests;
#[cfg(test)]
mod m52_b03_properties_tests;
#[cfg(test)]
mod m69_ribbon_cache_tests;
#[cfg(test)]
mod m69_s10_tests;
#[cfg(test)]
mod m69_s11_tests;
#[cfg(test)]
mod m69_s12_tests;
#[cfg(test)]
mod m69_s9_tests;
#[cfg(test)]
mod m76_master_panels_tests;
#[cfg(test)]
mod m77_question_canvas_tests;
#[cfg(test)]
mod m78_more_panels_tests;
#[cfg(test)]
mod m85_audio_editor_tests;
#[cfg(test)]
mod m85_captions_editor_tests;
#[cfg(test)]
mod m85_compression_tests;
#[cfg(test)]
mod m85_record_webcam_tests;
#[cfg(test)]
mod m85_video_editor_tests;
#[cfg(test)]
mod m85_video_window_tests;
#[cfg(test)]
mod m88_t2_tests;
#[cfg(test)]
mod m88_t3_tests;
#[cfg(test)]
mod m90c_drag_preview_tests;
#[cfg(test)]
mod m95_layout_tests;
#[cfg(test)]
mod m95_t1_trigger_select_tests;
#[cfg(test)]
mod m95_t2_trigger_drag_tests;
#[cfg(test)]
mod m95_t3_trigger_inline_tests;
#[cfg(test)]
mod m95_t4_trigger_group_event_tests;
#[cfg(test)]
mod m95_t5_layer_copy_paste_tests;
#[cfg(test)]
mod m95_t5_multi_layer_tests;
#[cfg(test)]
mod m95_t6_timeline_hide_base_tests;
#[cfg(test)]
mod m97_dialog_editor_tests;
#[cfg(test)]
mod m97_dialog_preview_tests;
#[cfg(test)]
mod m97_slider_editor_tests;
#[cfg(test)]
mod m98_editor_fixes_tests;
#[cfg(test)]
mod m98_layers_ui_tests;
#[cfg(test)]
mod m98_triggers_panel_tests;
#[cfg(test)]
mod metafile_import_tests;
#[cfg(test)]
mod motion_path_editor_tests;
#[cfg(test)]
mod motion_timeline_tests;
#[cfg(test)]
mod neon_editor_fix_tests;
#[cfg(test)]
mod outline_tests;
#[cfg(test)]
mod panels_tests;
#[cfg(test)]
mod perf_tests;
#[cfg(test)]
mod player_window_tests;
#[cfg(test)]
mod preview_close_tests;
#[cfg(test)]
mod preview_drawer_tests;
#[cfg(test)]
mod preview_subset_tests;
#[cfg(test)]
mod preview_variables_tests;
#[cfg(test)]
mod preview_window_tests;
#[cfg(test)]
mod publish_tests;
#[cfg(test)]
mod question_panel_tests;
#[cfg(test)]
mod rename_tests;
#[cfg(test)]
mod shape_preview_tests;
#[cfg(test)]
mod slide_delete_tests;
#[cfg(test)]
mod spacing_tests;
#[cfg(test)]
mod spell_check_tests;
#[cfg(test)]
mod spotlight_ui_tests;
#[cfg(test)]
mod style_toggles_tests;
#[cfg(test)]
mod system_voice_tests;
#[cfg(test)]
mod templates_tests;
#[cfg(test)]
pub(crate) mod test_harness;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_format_ribbon_tests;
#[cfg(test)]
mod text_format_tests;
#[cfg(test)]
mod text_resize_tests;
#[cfg(test)]
mod timeline_bars_tests;
#[cfg(test)]
mod timeline_cue_tests;
#[cfg(test)]
mod timeline_f23_tests;
#[cfg(test)]
mod timeline_scrub_tests;
#[cfg(test)]
mod timeline_stagger_tests;
#[cfg(test)]
mod timeline_timing_tests;
#[cfg(test)]
mod toolbar_menu_tests;
#[cfg(test)]
mod translate_tests;
#[cfg(test)]
mod trigger_editor_stale_tests;
#[cfg(test)]
mod trigger_problems_tests;
#[cfg(test)]
mod trigger_speed_tests;
#[cfg(test)]
mod try_again_tests;
#[cfg(test)]
mod u10_timeline_layers_tests;
#[cfg(test)]
mod u11_triggers_vars_question_tests;
#[cfg(test)]
mod u12_media_fonts_styles_galleries_tests;
#[cfg(test)]
mod u13_core_authoring_dialogs_tests;
#[cfg(test)]
mod u14_ai_dialogs_tests;
#[cfg(test)]
mod u15_status_welcome_tests;
#[cfg(test)]
mod u16_preview_tests;
#[cfg(test)]
mod u19_state_check_tests;
#[cfg(test)]
mod u20_state_image_picker_tests;
#[cfg(test)]
mod u21_publish_status_tests;
#[cfg(test)]
mod u23_shadow_glow_opacity_tests;
#[cfg(test)]
mod u8_inspector_tests;
#[cfg(test)]
mod u9_navigator_canvas_tests;
#[cfg(test)]
mod uiux_allowlist;
#[cfg(test)]
mod uiux_sweep_tests;
#[cfg(test)]
mod ux_fix_a_tests;
#[cfg(test)]
mod var_compare_tests;
#[cfg(test)]
mod variables_panel_tests;
#[cfg(test)]
mod video_selection_tests;
#[cfg(test)]
mod walkthrough_tests;
#[cfg(test)]
mod workspace_tests;

pub use ai_assess::{AiAssessState, show_ai_assess_windows};
pub use ai_panel::AiPanelState;
pub use ai_settings::{
    AgentRow, AiProvider, AiSettingsState, AiSettingsTab, AiTestState, show_ai_not_ready,
    show_ai_settings_window, test_connection_request,
};
pub use ai_write::{AiWriteState, show_ai_write_windows};
pub use alt_text::{AltTextState, show_alt_text_window};
pub use audio_ai::{CaptionsState, SpeechState, show_captions_window, show_speech_window};
pub use canvas::{
    CanvasDrag, DragOp, PlacementDrag, ResizeHandle, ZoomLevel, canvas_fit_rect, canvas_rect,
    object_screen_rect, show_canvas_and_layers,
};
pub use coach::show_coach_marks;
pub use course_map::{CourseMapState, MapDrag, show_course_map};
pub use course_settings::{CourseSettingsState, show_course_settings_window};
pub use coursecraft_media;
pub use coursecraft_render::{self, install_fonts};
pub use document::{DocumentDialogState, DocumentRequestState, show_document_dialog};
pub use elevenlabs::{
    ElevenLabsState, SpeechSource, commit_pasted_voice, config_option as elevenlabs_config_option,
    push_save as push_elevenlabs_save, request_models as request_elevenlabs_models,
    request_voices as request_elevenlabs_voices,
};
pub use export_dialog::{
    ExportJobView, ReviewFormat, ReviewOptionsView, VideoCaptions, show_export_dialog,
    show_export_review_dialog, show_export_status,
};
pub use input_insert::{
    insert_checkbox, insert_dial, insert_radio_group, insert_slider, insert_text_entry,
};
pub use interaction_gallery::{
    GALLERY_WIDTH as INTERACTION_GALLERY_WIDTH, show_interaction_gallery,
    show_interaction_gallery_window,
};
pub use interaction_insert::{insert_marker, insert_scroll_panel};
pub use kokoro_voice::{KokoroInstall, KokoroState, KokoroVoiceChoice};
pub use layers::{
    LAYER_ROW_HEIGHT, LAYERS_PANEL_NARROW_BELOW, LAYERS_PANEL_NARROW_WIDTH, LAYERS_PANEL_WIDTH,
    LayerRename, LayerRowDrag, LayerSettingsState, LayerSettingsTarget, LayersState,
    open_layer_settings, open_multi_layer_settings, show_layer_settings_window, show_layers_panel,
};
pub use menu::{
    MenuRoute, adapter, adapter_reason, font_has_glyph, format_shortcut, menu_route,
    parse_shortcut, reorder_params, shortcut_label, show_menu_bar,
};
pub use outline::show_outline_dialog;
pub use player_preview::PreviewPane;
pub use player_window::{PlayerCategory, PlayerWindow, show_player_window};
pub use preview::{Preview, PreviewDevice, ReplayScope, fit_device_frame, replay_start_slide};
pub use preview_settings::{PreviewPanels, PreviewSettings};
pub use properties::{
    PROPERTIES_PANEL_WIDTH, PropertiesState, PropertiesTab, show_properties_panel,
};
pub use publish::{
    PublishDestination, PublishPhase, PublishProgressInfo, PublishStandard, PublishState,
    PublishStep, show_publish_dialog,
};
pub use question::{QuestionState, next_choice_id, show_question_tab};
pub use selection::Selection;
pub use shape_gallery::{
    GALLERY_MAX_HEIGHT, GALLERY_WIDTH, ShapeGalleryOutput, shape_picker_button, show_shape_gallery,
    show_shape_gallery_category, show_shape_gallery_selected, show_shape_gallery_window,
};
pub use shortcuts::show_shortcuts_dialog;
pub use slides::{
    PANEL_PADDING_X, PANEL_PADDING_Y, SCENE_HEADER_HEIGHT, SLIDE_INFO_HEIGHT, SLIDE_ROW_GAP,
    SLIDES_PANEL_WIDTH, THUMBNAIL_HEIGHT, THUMBNAIL_WIDTH, show_slides_panel, slide_thumbnail_rect,
};
pub use snapshot::{
    SnapshotSelect, WINDOWS, WindowSpec, open_window, snapshot_editor,
    snapshot_editor_with_provider, window_names, window_spec,
};
pub use spell_check::{
    SpelledWord, SpellingIssue, SpellingState, WordMenuOutcome, WordRects, spell_underlines,
    underline_rects,
};
pub use states::{SUGGESTED_STATE_NAMES, StateEditBuffer, StatesState};
pub use status::{STATUS_BAR_HEIGHT, marked_title, navigate_to_issue_path, show_status_bar};
pub use system_voice::{SystemVoice, SystemVoicesState, VoicePlatform};
pub use theme_dialog::{ThemeDialogState, show_theme_dialog_window};
pub use timeline::{
    BottomTab, PLAYHEAD_SNAP_PX, TIMELINE_HEADER_HEIGHT, TIMELINE_PANEL_HEIGHT,
    TIMELINE_PANEL_MAX_FRACTION, TIMELINE_PANEL_MIN_HEIGHT, TimelineDrag, TimelineDragOp,
    TimelineState, format_timeline_ms, format_timeline_readout, show_timeline_panel,
    snapped_playhead_ms,
};
pub use timeline_playback::{
    TimelineMedia, TimelinePlayback, TimelineTrack, TrackSpec, timeline_track_specs,
    timing_includes,
};
pub use timeline_scale::TimelineScale;
pub use toolbar::{TOOLBAR_HEIGHT, show_toolbar};
pub use translate_ai::{TranslateRow, TranslateState, show_translate_window};
pub use translation::show_translation_windows;
pub use triggers::{
    ActionTag, ConditionKind, ConditionNode, EventKindTag, JumpTargetTag, TriggerFormState,
    TriggersState, combo_popup_height, describe, describe_action, describe_condition,
    describe_event, describe_value, layer_name, object_label, object_name,
    show_trigger_editor_window, show_triggers_tab,
};
pub use variables::{VariablesState, show_variables_tab};
pub use web_insert::{insert_web_object, show_web_insert_window};
pub use welcome::{
    ExampleId, LoadedExample, TemplateId, example_course_and_media, show_welcome_screen,
    template_course,
};
pub use widgets::{
    COMBO_MIN_POPUP_HEIGHT, COMBO_MIN_WIDTH, IconTone, icon_button, icon_button_danger,
    icon_button_danger_reason, icon_button_enabled, icon_button_enabled_reason, icon_toggle,
    mixed_toggle, modal_backdrop_color, styled_combo, toolbar_button, toolbar_button_active,
    toolbar_button_enabled, toolbar_caret_button, toolbar_primary_button, toolbar_toggle,
};

use coursecraft_course::{Course, FontStyle};
use coursecraft_engine::Session;
#[cfg(test)]
use coursecraft_engine::registry;
use coursecraft_playback::{MediaKind, VideoFrame};
use egui::{Key, Modifiers, Panel, Ui};
use serde_json::Value as Json;

pub const TOP_BAR_HEIGHT: f32 = 26.0;

/// One template saved in the shared desktop library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryTemplateEntry {
    /// Safe file stem under `<config_dir>/templates/`.
    pub id: String,
    /// Display title of the template.
    pub title: String,
}

/// Main CourseCraft editor component.
pub struct Editor {
    pub session: Session,
    pub selection: Selection,
    pub ui: UiState,
    pub preview: Option<Preview>,
    /// Home › Player, while it is open.
    pub player_window: Option<Box<PlayerWindow>>,
    pub recent_files: Vec<String>,
    /// The first slide of each recent course, drawn as its thumbnail on the
    /// start page (the desktop app reads them in the background).
    pub recent_previews: Vec<(String, welcome::RecentPreview)>,
    pub library_templates: Vec<LibraryTemplateEntry>,
    pub library_templates_available: bool,
    pub file_ops_available: bool,
    pub publish_available: bool,
    /// Bytes the web player adds to a published package, for the size on the Quality page.
    pub player_size: Option<fn() -> u64>,
    pub title_info: Option<(String, bool)>,
    pub media: MediaStore,
    pub media_cache: coursecraft_render::MediaCache,
    /// Cached audio waveform peak envelopes (`0.0..=1.0`, <= 2,000 peaks) keyed by media id (`src`).
    pub audio_waveforms: std::collections::HashMap<String, Option<Vec<f32>>>,
    /// Cached audio file durations in ms keyed by media id (`src`).
    pub audio_durations: std::collections::HashMap<String, Option<u64>>,
    /// Audio decodes running off the UI thread, at most one per media id (`src`). Their results
    /// fill `audio_waveforms` and `audio_durations` when they arrive.
    pub(crate) audio_analysis_jobs: std::collections::HashMap<
        String,
        std::sync::mpsc::Receiver<coursecraft_playback::AudioAnalysis>,
    >,
    /// Cached video durations in ms keyed by media `src`, populated off the UI thread.
    pub video_durations:
        std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, Option<u64>>>>,
    /// What the next picked file is for, if not inserting a new object on the canvas.
    pub pending_image_pick: Option<PendingImagePick>,
    pub pending_requests: Vec<EditorRequest>,
    pub automation_available: bool,
    /// Whether desktop in-app update checks are supported on this host.
    pub updates_available: bool,
    /// This app's own binary, for the Connect an AI agent dialog.
    pub agent_exe_path: Option<String>,
    pub automation_enabled: bool,
    pub automation_port: Option<u16>,
    pub theme_pref: coursecraft_render::ThemePref,
    /// Interface language setting: [`i18n::AUTO`] or a code (docs/ui/localization.md).
    pub language: String,
    /// The language setting immediately before the most recent change.
    pub previous_language: String,
    /// The ribbon, docking and panel arrangement last saved (or loaded), so a
    /// change is sent once as [`EditorRequest::SaveLayout`].
    saved_layout: (
        bool,
        bool,
        dock::CollapsedEdges,
        craft_ui::docking::Workspace<dock::Panel>,
        Vec<String>,
        properties::SectionPrefs,
    ),
    /// A saved layout from an older generation was replaced by the default: send the new
    /// one as [`EditorRequest::SaveLayout`] even though nothing changed since.
    layout_reset_unsaved: bool,
    /// User-selected editor performance mode (`Auto` / `Standard` / `Lite`).
    pub performance_mode: coursecraft_render::PerformanceMode,
    /// True when the host shell detected a constrained/low-memory device (e.g. `deviceMemory <= 4`).
    pub low_memory_device: bool,
    /// True when reduced motion is active (simplifies hover transition previews).
    pub reduced_motion: bool,
    /// A field held the keyboard when this frame began: its Enter ends the field and is not
    /// also a key for the canvas.
    pub(crate) field_had_keyboard: bool,
    /// Whether a field had the keyboard when this frame began, in the main window
    /// or in a panel of its own window. See [`Editor::pending_draft_stamp`].
    pub(crate) panel_field_focused: bool,
    /// Whether the panel fields held something not in the course when last read.
    pub(crate) panel_draft_seen: std::cell::Cell<bool>,
    /// Timeline playback (authoring-only: no runtime, no document writes).
    pub timeline_playback: timeline_playback::TimelinePlayback,
    /// Video Tools / Audio Tools › Play.
    pub clip_play: clip_play::ClipPlay,
    /// Small pictures and the player of the Media Library.
    pub media_library: media_library::MediaLibraryRuntime,
    /// Playback revision the timeline last saw. A change stops Play.
    pub timeline_last_revision: u64,
    /// Monotonic timeline clock in milliseconds, from frame deltas.
    pub timeline_mono_ms: u64,
    /// The speller of the course language, built the first time something
    /// needs it.
    pub spell: Option<coursecraft_spell::Speller>,
    /// The course language `spell` and `spell_state` were worked out for.
    pub(crate) spell_language: Option<String>,
    /// Whether there is a dictionary for that language.
    pub(crate) spell_state: spell_check::DictionaryState,
    /// Set when the application answers dictionary requests.
    pub(crate) dictionary_files: bool,
    /// Misspellings cached on the hash of the text they came from.
    pub spell_cache: spell_check::SpellCache,
    /// Bumped whenever the dictionary or ignored words change.
    pub spell_version: u64,
    /// Optional provider of installed desktop fonts (unset on wasm).
    pub system_font_provider: Option<std::sync::Arc<dyn coursecraft_render::SystemFontProvider>>,
    /// Where copied media waits for a paste in another window (desktop only).
    pub clipboard_stash: Option<std::sync::Arc<dyn clipboard_media::ClipboardMediaStash>>,
    /// What the host offers for Insert › Picture › Screenshot.
    pub(crate) screenshot_support: ScreenshotSupport,
    /// The host autosaves in the browser's storage (the web editor).
    pub(crate) browser_autosave: bool,
    /// True when the host can transcribe offline (desktop app; false on wasm).
    pub transcription_available: bool,
    /// Offline transcription models and jobs, as the desktop host reports them.
    pub transcription: transcription::TranscriptionUiState,
    /// Parsed word-timed transcripts, keyed by media `src` (`None` = no sidecar).
    pub transcript_cache:
        std::collections::HashMap<String, Option<std::sync::Arc<coursecraft_course::Transcript>>>,
    /// Bumped whenever [`Self::transcript_cache`] changes.
    pub transcript_cache_gen: u64,
    /// Recently executed Command Search action ids (most recent first).
    recent_commands: Vec<String>,
    /// Active background Course Autopilot job (non-Clone so `PublishState` stays `Clone + PartialEq`).
    pub(crate) autopilot_job: Option<publish::AutopilotJob>,
    /// Monotonic counter incremented whenever [`Editor::replace_course`] loads a new course.
    course_epoch: u64,
}

/// Text tone of a [`quiet_button`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuietTone {
    /// `accent_text` at rest (primary list actions).
    Accent,
    /// `text_secondary` at rest, `text` on hover (row actions).
    Secondary,
    /// `text_secondary` at rest, `danger` on hover (destructive row actions).
    Danger,
}

/// A quiet text button: no fill at rest, the `hover` fill on hover, no border.
///
/// A disabled button is painted in `text_disabled`, never highlights and does not sense clicks.
pub fn quiet_button(ui: &mut Ui, text: &str, tone: QuietTone, enabled: bool) -> egui::Response {
    quiet_button_enabled(ui, text, tone, enabled, tl!("Not available right now"))
}

/// A quiet text button with an explicit disabled hover reason.
///
/// Wraps the button in [`Ui::add_enabled_ui`] so `.on_disabled_hover_text` fires reliably in egui.
pub fn quiet_button_enabled(
    ui: &mut Ui,
    text: &str,
    tone: QuietTone,
    enabled: bool,
    disabled_reason: &str,
) -> egui::Response {
    let p = coursecraft_render::palette(ui.ctx());
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        egui::FontId::proportional(coursecraft_render::SIZE_BODY),
        egui::Color32::PLACEHOLDER,
    );
    let pad_x = coursecraft_render::SPACE_MD;
    let size = egui::vec2(
        galley.size().x + 2.0 * pad_x,
        coursecraft_render::CONTROL_COMPACT,
    );
    let resp = ui
        .add_enabled_ui(enabled, |ui| {
            let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, enabled, text.to_owned())
            });
            if ui.is_rect_visible(rect) {
                let hovered = enabled && resp.hovered();
                let color = if !enabled {
                    p.text_disabled
                } else {
                    match (tone, hovered) {
                        (QuietTone::Accent, _) => p.accent_text,
                        (QuietTone::Secondary, true) => p.text,
                        (QuietTone::Danger, true) => p.danger,
                        (QuietTone::Secondary | QuietTone::Danger, false) => p.text_secondary,
                    }
                };
                let radius = egui::CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
                if enabled && resp.is_pointer_button_down_on() {
                    ui.painter().rect_filled(rect, radius, p.pressed);
                } else if hovered {
                    ui.painter()
                        .rect_filled(rect, radius, widgets::hover_fill(ui, &p));
                }
                let pos = egui::pos2(rect.left() + pad_x, rect.center().y - galley.size().y * 0.5);
                ui.painter().galley(pos, galley, color);
                widgets::paint_focus_ring(ui, rect, radius, &resp);
            }
            resp
        })
        .inner
        .on_disabled_hover_text(disabled_reason);
    widgets::with_pointer(resp, enabled)
}

/// A quiet button with `accent_text` color used for primary list actions.
pub fn quiet_primary_button(ui: &mut Ui, text: impl Into<egui::WidgetText>) -> egui::Response {
    let wt = text.into();
    quiet_button_enabled(ui, wt.text(), QuietTone::Accent, true, "")
}

/// A quiet button for destructive actions with text colored `danger` on hover only.
pub fn destructive_action_button(ui: &mut Ui, text: &str) -> egui::Response {
    quiet_button_enabled(ui, text, QuietTone::Danger, true, "")
}

/// Shared tooltip for object-level controls locked during Edit-State Mode.
pub const STATE_LOCK_TOOLTIP: &str = "Shared across all states — exit state editing to change";

/// Source pixels of pictures decoded in one frame before the others wait for the next.
const PICTURE_PIXELS_PER_FRAME: u64 = 12_000_000;

impl Editor {
    /// Create a new editor for the given course.
    #[must_use]
    pub fn new(course: Course) -> Self {
        design_gallery::warm_counts();
        let first_slide = course
            .slides()
            .next()
            .map(|s| s.id.clone())
            .unwrap_or_default();
        let session = Session::new(course);
        let initial_playback_revision = session.playback_revision;
        let initial_slides = selection::slide_layout(&session.course);
        let mut selection = Selection::new(first_slide);
        selection.repair(&session.course);

        let mut ui = UiState::default();
        ui.course.last_known_slides = initial_slides;

        let mut editor = Self {
            session,
            selection,
            ui,
            preview: None,
            player_window: None,
            recent_files: Vec::new(),
            recent_previews: Vec::new(),
            library_templates: Vec::new(),
            library_templates_available: false,
            file_ops_available: true,
            publish_available: true,
            player_size: None,
            title_info: None,
            media: MediaStore::new(),
            media_cache: coursecraft_render::MediaCache::new(),
            audio_waveforms: std::collections::HashMap::new(),
            audio_durations: std::collections::HashMap::new(),
            audio_analysis_jobs: std::collections::HashMap::new(),
            video_durations: std::sync::Arc::new(std::sync::Mutex::new(
                std::collections::HashMap::new(),
            )),
            pending_image_pick: None,
            pending_requests: Vec::new(),
            automation_available: false,
            updates_available: false,
            agent_exe_path: None,
            automation_enabled: true,
            automation_port: None,
            theme_pref: coursecraft_render::ThemePref::Dark,
            language: i18n::AUTO.to_owned(),
            previous_language: i18n::AUTO.to_owned(),
            saved_layout: (
                true,
                true,
                dock::CollapsedEdges::default(),
                craft_ui::docking::Workspace::new(dock::default_layout()),
                Vec::new(),
                properties::SectionPrefs::default(),
            ),
            layout_reset_unsaved: false,
            performance_mode: coursecraft_render::PerformanceMode::Auto,
            low_memory_device: false,
            reduced_motion: false,
            field_had_keyboard: false,
            panel_field_focused: false,
            panel_draft_seen: std::cell::Cell::new(false),
            timeline_playback: timeline_playback::TimelinePlayback::create_default(),
            clip_play: clip_play::ClipPlay::default(),
            media_library: media_library::MediaLibraryRuntime::default(),
            timeline_last_revision: initial_playback_revision,
            timeline_mono_ms: 0,
            spell: None,
            spell_language: None,
            spell_state: spell_check::DictionaryState::default(),
            dictionary_files: false,
            spell_cache: spell_check::SpellCache::default(),
            spell_version: 0,
            system_font_provider: None,
            clipboard_stash: None,
            screenshot_support: ScreenshotSupport::default(),
            browser_autosave: false,
            transcription_available: false,
            transcription: transcription::TranscriptionUiState::default(),
            transcript_cache: std::collections::HashMap::new(),
            transcript_cache_gen: 0,
            recent_commands: Vec::new(),
            autopilot_job: None,
            course_epoch: 0,
        };
        editor.sync_perf_profile(None);
        editor.check_revision();
        editor.refresh_audit_now();
        editor
    }

    /// Monotonic counter incremented each time [`Self::replace_course`] loads a course.
    #[must_use]
    pub fn course_epoch(&self) -> u64 {
        self.course_epoch
    }

    /// Recently executed Command Search action ids (most recent first).
    #[must_use]
    pub fn recent_commands(&self) -> &[String] {
        &self.recent_commands
    }

    /// Replace the stored list of recent Command Search action ids (deduplicated, MRU order).
    pub fn set_recent_commands(&mut self, ids: Vec<String>) {
        let mut clean = Vec::with_capacity(ids.len().min(command_search::MAX_RECENT_STORED));
        for id in ids {
            if !id.is_empty() && !clean.contains(&id) {
                clean.push(id);
                if clean.len() >= command_search::MAX_RECENT_STORED {
                    break;
                }
            }
        }
        self.recent_commands = clean;
    }

    /// Tell the editor whether the host detected a constrained/low-memory device.
    pub fn set_low_memory_device(&mut self, low: bool) {
        self.low_memory_device = low;
        self.sync_perf_profile(None);
    }

    /// Set whether reduced motion is active in the editor.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
        if let Some(preview) = &mut self.preview {
            preview.frame.reduced_motion = reduced;
        }
    }

    /// Set whether hovering gallery and picker choices previews them live on the slide.
    pub fn set_preview_choices_on_hover(&mut self, enabled: bool) {
        self.ui.prefs.preview_choices_on_hover = enabled;
        self.ui.hover_preview.set_enabled(enabled);
        self.ui.anim_preview.set_hover_enabled(enabled);
    }

    /// Synchronize live drag preview state with the current egui pass.
    pub(crate) fn sync_drag_preview(&mut self, ctx: &egui::Context) {
        self.ui
            .drag_preview
            .sync(ctx, &mut self.session, &self.selection.slide);
    }

    /// Set whether the Scenes panel draws slide-flow arrows (a saved view preference).
    pub fn set_flow_arrows(&mut self, enabled: bool) {
        self.ui.prefs.flow_arrows = enabled;
    }

    /// Change the work-area visibility and persist it through the app shell.
    pub fn set_show_off_slide_objects(&mut self, show: bool) {
        if self.ui.prefs.show_off_slide_objects != show {
            self.ui.prefs.show_off_slide_objects = show;
            self.pending_requests
                .push(EditorRequest::SetShowOffSlideObjects(show));
        }
    }

    /// Set the unit font sizes are shown in.
    pub fn set_text_unit(&mut self, unit: text_units::TextUnit) {
        self.ui.prefs.text_unit = unit;
    }

    /// Show the saved graphics renderer choice in Preferences.
    pub fn set_renderer(&mut self, renderer: renderer::RendererPref) {
        self.ui.prefs.renderer = renderer;
    }

    /// Resolve the active editor [`coursecraft_render::PerfProfile`] for the current course and device.
    #[must_use]
    pub fn resolved_perf_profile(&self) -> coursecraft_render::PerfProfile {
        let slide_count: usize = self
            .session
            .course
            .scenes
            .iter()
            .map(|scene| scene.slides.len())
            .sum();
        coursecraft_render::PerfProfile::for_editor(
            self.performance_mode,
            cfg!(target_arch = "wasm32"),
            self.low_memory_device,
            slide_count,
            self.media.total_bytes(),
        )
    }

    pub(crate) fn sync_perf_profile(&mut self, ctx: Option<&egui::Context>) {
        let profile = self.resolved_perf_profile();
        if self.ui.applied_cache_profile != Some(profile) {
            self.media_cache.apply_perf_profile(&profile);
            self.ui
                .thumbnail_cache
                .set_max_entries(profile.thumbnail_cache_entries);
            self.ui.applied_cache_profile = Some(profile);
        }
        if let Some(ctx) = ctx
            && self.ui.applied_ctx_profile != Some(profile)
        {
            coursecraft_render::set_render_profile(ctx, &profile);
            self.ui.applied_ctx_profile = Some(profile);
        }
    }

    fn check_memory_pressure(&mut self) {
        #[cfg(target_arch = "wasm32")]
        const THRESHOLD: u64 = 128 * 1024 * 1024;
        #[cfg(not(target_arch = "wasm32"))]
        const THRESHOLD: u64 = 512 * 1024 * 1024;

        if !self.ui.memory_pressure_warned && self.media.total_bytes() > THRESHOLD {
            self.ui.memory_pressure_warned = true;
            self.set_status(tl!(
                "Large media library detected. Consider saving as a project folder or switching Preferences to Lite mode."
            ));
        }
    }

    /// Register (or clear) where copied media waits for a paste in another window.
    pub fn set_clipboard_stash(
        &mut self,
        stash: Option<std::sync::Arc<dyn clipboard_media::ClipboardMediaStash>>,
    ) {
        self.clipboard_stash = stash;
    }

    /// Register (or clear) the optional system font provider for slide rendering.
    pub fn set_system_font_provider(
        &mut self,
        provider: Option<std::sync::Arc<dyn coursecraft_render::SystemFontProvider>>,
    ) {
        self.system_font_provider = provider;
        // The installed fonts decide which font warnings stand.
        self.refresh_validate_only();
    }

    /// Set the user's active theme preference.
    pub fn set_theme_pref(&mut self, pref: coursecraft_render::ThemePref) {
        self.theme_pref = pref;
    }

    /// Set the saved interface language: [`i18n::AUTO`] or a code. Applies from
    /// the next frame; an unknown code shows English but is kept.
    pub fn set_language(&mut self, setting: &str) {
        let next = i18n::normalize(setting);
        if next != self.language {
            self.previous_language = std::mem::replace(&mut self.language, next);
        }
    }

    /// Apply the saved ribbon, docking and panel settings (app start).
    pub fn set_layout_prefs(&mut self, prefs: &dock::LayoutPrefs) {
        self.ui.ribbon.visible = prefs.ribbon;
        self.ui.ribbon.quick_access = ribbon::sanitize_quick_access(&prefs.quick_access);
        self.ui.dock.enabled = prefs.docked;
        let (workspace, reset) =
            dock::load_saved_workspace(prefs.workspace.as_ref(), prefs.layout_generation);
        self.ui.dock.aside = None;
        self.ui.dock.question = workspaces::QuestionTab::default();
        self.ui.dock.workspace = workspace;
        self.ui.dock.collapsed = if reset {
            dock::CollapsedEdges::default()
        } else {
            prefs.collapsed.clone()
        };
        dock::reconcile_collapsed(self);
        self.ui.panels.sections = prefs.sections.clone();
        self.saved_layout = (
            prefs.ribbon,
            prefs.docked,
            self.ui.dock.collapsed.clone(),
            self.ui.dock.workspace.clone(),
            self.ui.ribbon.quick_access.clone(),
            self.ui.panels.sections.clone(),
        );
        // The new arrangement is saved at once, so the reset happens only once.
        self.layout_reset_unsaved = reset;
        if reset {
            self.set_status(tl!(dock::LAYOUT_RESET_TOAST));
        }
    }

    /// The ribbon, docking and panel settings to save.
    #[must_use]
    pub fn layout_prefs(&self) -> dock::LayoutPrefs {
        dock::LayoutPrefs {
            ribbon: self.ui.ribbon.visible,
            docked: self.ui.dock.enabled,
            workspace: serde_json::to_value(self.ui.dock.own_workspace()).ok(),
            collapsed: self.ui.dock.own_collapsed().clone(),
            quick_access: self.ui.ribbon.quick_access.clone(),
            layout_generation: dock::LAYOUT_GENERATION,
            sections: self.ui.panels.sections.clone(),
        }
    }

    /// Whether the ribbon is shown on screen right now.
    ///
    /// While a guided tutorial runs, the ribbon is shown because the lessons speak
    /// of its tabs; the saved `ribbon` preference (`ui.ribbon.visible`) is untouched
    /// so the flat toolbar returns when the lesson ends or is closed.
    #[must_use]
    pub fn ribbon_shown(&self) -> bool {
        self.ui.ribbon.visible || self.ui.tutorials.active.is_some()
    }

    /// The settings to save when they differ from the last saved ones.
    fn layout_changed(&mut self) -> Option<dock::LayoutPrefs> {
        let now = (
            self.ui.ribbon.visible,
            self.ui.dock.enabled,
            self.ui.dock.own_collapsed(),
            self.ui.dock.own_workspace(),
            &self.ui.ribbon.quick_access,
            &self.ui.panels.sections,
        );
        if !std::mem::take(&mut self.layout_reset_unsaved)
            && (now.0, now.1, now.2, now.3, now.4, now.5)
                == (
                    self.saved_layout.0,
                    self.saved_layout.1,
                    &self.saved_layout.2,
                    &self.saved_layout.3,
                    &self.saved_layout.4,
                    &self.saved_layout.5,
                )
        {
            return None;
        }
        self.saved_layout = (
            now.0,
            now.1,
            now.2.clone(),
            now.3.clone(),
            now.4.clone(),
            now.5.clone(),
        );
        Some(self.layout_prefs())
    }

    /// Update recent files list shown in the File menu.
    pub fn set_recent(&mut self, recent: Vec<String>) {
        self.recent_previews
            .retain(|(path, _)| recent.iter().any(|r| r == path));
        self.recent_files = recent;
    }

    /// Remember the course at `path` (a recent file) for its thumbnail.
    pub fn set_recent_preview(&mut self, path: String, course: &Course) {
        let Some(preview) = welcome::RecentPreview::of(course) else {
            return;
        };
        self.recent_previews.retain(|(p, _)| *p != path);
        self.recent_previews.push((path, preview));
    }

    /// Whether the start page is on screen (its thumbnails are wanted).
    #[must_use]
    pub fn start_page_shown(&self) -> bool {
        self.ui.show_welcome || self.ui.file_page.open
    }

    /// Update the list of templates shown under "My library".
    pub fn set_library_templates(&mut self, templates: Vec<LibraryTemplateEntry>) {
        self.library_templates = templates;
    }

    /// Configure whether the shared desktop template library is available.
    pub fn set_library_templates_available(&mut self, available: bool) {
        self.library_templates_available = available;
    }

    /// Configure whether file open/save operations are enabled.
    ///
    /// Disabled on web targets where the host shell cannot open native file pickers.
    pub fn set_file_ops_available(&mut self, available: bool) {
        self.file_ops_available = available;
    }

    /// Set file name and dirty status displayed in the status bar and window title.
    pub fn set_title_info(&mut self, name: impl Into<String>, dirty: bool) {
        self.title_info = Some((name.into(), dirty));
    }

    /// Tell the Connect an AI agent dialog where this app's own binary is.
    pub fn set_agent_exe_path(&mut self, path: Option<String>) {
        self.agent_exe_path = path;
    }

    /// Configure whether local control channel automation is supported on this platform.
    pub fn set_automation_available(&mut self, available: bool) {
        self.automation_available = available;
    }

    /// Configure whether desktop in-app update checks are supported on this host.
    pub fn set_updates_available(&mut self, available: bool) {
        self.updates_available = available;
    }

    /// Configure whether local control channel automation is enabled.
    pub fn set_automation_enabled(&mut self, enabled: bool) {
        self.automation_enabled = enabled;
    }

    /// Set the listening port of the running control server (None if stopped).
    pub fn set_automation_port(&mut self, port: Option<u16>) {
        self.automation_port = port;
    }

    /// Toggle timeline Play (authoring-only; never writes the document).
    ///
    /// Play from the end restarts at 0, and the inspector's "Add cue at
    /// playhead" reads the playhead the author sees afterwards.
    pub fn toggle_timeline_playback(&mut self, duration_ms: u32) {
        if self.timeline_playback.is_playing() {
            self.timeline_playback.pause_play();
            return;
        }
        let playhead_ms = self.ui.timeline.playhead_ms;
        let now_mono = self.timeline_mono_ms;
        let effective = self
            .timeline_playback
            .start_play(playhead_ms, now_mono, duration_ms);
        self.ui.timeline.playhead_ms = effective;
        self.ui.timeline.play_origin_ms = effective;
    }

    /// Stop timeline playback: end Play and return the playhead to where Play started.
    pub fn stop_timeline_playback(&mut self, duration_ms: u32) {
        self.timeline_playback.pause_play();
        let origin = self.ui.timeline.play_origin_ms.min(duration_ms);
        self.ui.timeline.playhead_ms = origin;
        self.timeline_playback
            .seek_to(origin, duration_ms, self.timeline_mono_ms);
    }

    /// Replace the timeline backend (tests inject a fake frame source).
    pub fn set_timeline_playback(&mut self, playback: timeline_playback::TimelinePlayback) {
        self.timeline_playback = playback;
    }

    /// Advance timeline playback for this frame: sync the slide's tracks,
    /// stop Play on a playback-invalidating edit or an open preview, handle Space,
    /// tick Play and keep repainting while frames are pending.
    ///
    /// Authoring-only: this never runs triggers or engine commands.
    fn update_timeline_playback(&mut self, ui: &mut Ui) {
        let dt = ui.input(|input| input.stable_dt);
        let dt_ms = if dt.is_finite() && dt > 0.0 {
            (dt * 1000.0).round().clamp(0.0, 60_000.0) as u64
        } else {
            0
        };
        let now_mono = self.timeline_mono_ms.saturating_add(dt_ms);
        self.timeline_mono_ms = now_mono;

        let slide_id = self.selection.slide.clone();
        let duration_ms = self
            .session
            .course
            .slide(&slide_id)
            .map_or(100, |slide| slide.duration_ms.max(100));
        if !self.timeline_playback.slide_id().is_empty()
            && self.timeline_playback.slide_id() != slide_id
        {
            self.ui.timeline.playhead_ms = 0;
            self.ui.timeline.play_origin_ms = 0;
        }
        self.timeline_playback.update_clock(now_mono);
        self.timeline_playback.sync_slide_indexed(
            &self.session.course,
            &slide_id,
            duration_ms,
            &self.media,
            Some(self.media.index()),
            Some(self.session.playback_revision),
            self.ui.timeline.playhead_ms,
        );

        if self.session.playback_revision != self.timeline_last_revision {
            self.timeline_last_revision = self.session.playback_revision;
            self.timeline_playback.pause_play();
        }
        if self.preview.is_some() {
            self.timeline_playback.pause_play();
        }

        let text_focus = ui.ctx().egui_wants_keyboard_input()
            || ui.memory(|memory| memory.focused().is_some())
            || self.ui.inline_edit.is_some()
            || self.ui.languages.canvas_box_open()
            || self.is_cropping();
        if !text_focus
            && self.preview.is_none()
            && self.timeline_visible()
            && self.ui.timeline.timing_dialog.is_none()
            && self.ui.timeline.stagger_dialog.is_none()
            && self.ui.timeline.pending_clear_cues.is_none()
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Space))
        {
            self.toggle_timeline_playback(duration_ms);
        }

        if self.timeline_playback.is_playing() {
            let playhead_ms = self.ui.timeline.playhead_ms;
            // Send a waiting seek first: the canvas flushes too, but only while it is
            // drawn, and a seek that never reaches the backend lets the clock run alone.
            self.timeline_playback.flush_seeks(playhead_ms);
            let next = self
                .timeline_playback
                .tick(playhead_ms, now_mono, duration_ms);
            self.ui.timeline.playhead_ms = next.min(duration_ms);
        }

        let playhead_ms = self.ui.timeline.playhead_ms;
        if self.timeline_playback.needs_repaint(playhead_ms) {
            ui.ctx().request_repaint();
        }
        self.update_clip_play(ui.ctx());
    }

    /// Replace the current course with a new one, resetting the session, selection,
    /// and all transient UI buffers.
    pub fn replace_course(&mut self, course: Course) {
        record_webcam::close_record_webcam(self);
        self.course_epoch = self.course_epoch.wrapping_add(1);
        let first_slide = course
            .slides()
            .next()
            .map(|s| s.id.clone())
            .unwrap_or_default();
        self.session = Session::new(course);
        self.selection = Selection::new(first_slide);
        self.selection.repair(&self.session.course);
        // Zoom and collapsed scenes belong to one course; the cached map is of the old one.
        self.ui.course_map.view = course_map::MapView::default();
        self.ui.course_map.cached_map = None;

        // Keep a running Course from Document request: changing the course
        // must not throw away an answer that is already on its way.
        let running_doc = self
            .ui
            .course
            .document
            .is_running()
            .then(|| std::mem::take(&mut self.ui.course.document));
        self.ui.course = CourseUiState::default();
        self.ui.theme_packs.course_replaced();
        if let Some(doc) = running_doc {
            self.ui.course.document = doc;
        }
        self.ui.course.last_known_slides = selection::slide_layout(&self.session.course);
        self.ui.reset_properties_bound_fields();

        let had_chart_data = self.ui.chart_data.take().is_some();
        self.player_window = None;
        self.ui.trigger_form = None;
        self.ui.tutorials.active = None;
        self.ui.tutorials.show_picker = false;
        self.ui.timeline.timing_dialog = None;
        self.ui.timeline.stagger_dialog = None;
        self.ui.crop_edit = None;
        self.ui.rulers.drag = None;
        if had_chart_data {
            self.set_status(tl!(
                "The chart data grid was closed because the course changed."
            ));
        }
        // A course really loaded: the start page and the File page have done their job.
        self.ui.show_welcome = false;
        self.ui.file_page.open = false;
        self.ui.has_loaded_course = true;
        self.ui.publish.open = false;
        self.ui.publish.phase = PublishPhase::Idle;
        self.ui.publish.progress = None;
        self.ui.publish.status = None;
        self.ui.publish.embedded_fonts.clear();
        self.ui.publish.font_warnings.clear();
        self.ui.publish.pending_save_fonts.clear();
        publish::clear_autopilot_results(self);

        self.audio_waveforms.clear();
        self.audio_durations.clear();
        // Dropping the receivers discards any result from the previous project.
        self.audio_analysis_jobs.clear();
        // Replace the Arc so any in-flight video duration probe from the previous project
        // cannot write stale durations into the new project's map.
        self.video_durations =
            std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new()));
        self.spell_cache.clear_entries();
        self.spell_version = self.spell_version.wrapping_add(1);
        self.preview = None;

        self.stop_clip_play();
        self.media_library = media_library::MediaLibraryRuntime::default();
        self.timeline_playback.reset();
        self.timeline_last_revision = self.session.playback_revision;
        self.timeline_mono_ms = 0;

        self.media.clear();
        self.clear_transcript_cache();
        self.transcription.reset_course_state();
        self.media_cache = coursecraft_render::MediaCache::new();
        self.sync_perf_profile(None);
        self.pending_image_pick = None;
        self.pending_requests.clear();
        // A dictionary request just dropped is made again.
        if self.spell_state == spell_check::DictionaryState::Loading {
            self.spell_language = None;
        }

        self.check_revision();
    }

    /// Open one of the built-in example courses (Healthy Habits, Workplace Safety Basics or the Feature Tour).
    pub fn open_example(&mut self, id: ExampleId) {
        if let Ok((course, media)) = welcome::example_course_and_media(id) {
            self.replace_course(course);
            self.set_media(media);
            self.ui.show_welcome = false;
            self.ui.has_loaded_course = true;
        }
    }

    /// Open one of the built-in starter template courses.
    pub fn open_template(&mut self, id: TemplateId) {
        if let Ok(course) = welcome::template_course(id) {
            self.replace_course(course);
            self.set_media(Vec::new());
            self.ui.show_welcome = false;
            self.ui.has_loaded_course = true;
        }
    }

    /// Close the project: put `blank` in its place and show the start page with no course
    /// open, as on first start (the File page Start section; the entries that need a course
    /// are drawn disabled).
    pub fn close_project(&mut self, blank: Course) {
        let had_chart_data = self.ui.chart_data.is_some();
        self.replace_course(blank);
        if had_chart_data {
            self.set_status(tl!(
                "The chart data grid was closed because the course was closed."
            ));
        }
        self.set_media(Vec::new());
        self.ui.show_welcome = true;
        self.ui.has_loaded_course = false;
        self.ui.file_page.open = false;
        self.ui.file_page.section = file_page::FileSection::Start;
    }

    /// Configure whether the welcome screen mode is active.
    pub fn set_welcome(&mut self, welcome: bool) {
        self.ui.show_welcome = welcome;
    }

    /// Whether a course is open, rather than only the blank one behind the start page.
    #[must_use]
    pub fn has_loaded_course(&self) -> bool {
        self.ui.has_loaded_course
    }

    /// Something that differs between runs, for a new pack's id.
    fn theme_pack_seed(&self) -> u64 {
        use std::hash::{BuildHasher, Hasher};
        std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish()
    }

    /// True when the welcome screen mode is active.
    #[must_use]
    pub fn is_welcome(&self) -> bool {
        self.ui.show_welcome
    }

    /// Configure whether coach marks have been completed or skipped.
    pub fn set_coach_marks_done(&mut self, done: bool) {
        self.ui.coach_marks_done = done;
        if done {
            self.ui.current_coach_mark = None;
        }
    }

    /// True when coach marks have been completed or skipped.
    #[must_use]
    pub fn coach_marks_done(&self) -> bool {
        self.ui.coach_marks_done
    }

    /// Ids of guided tutorials the user has finished.
    #[must_use]
    pub fn tutorials_done(&self) -> &[String] {
        &self.ui.tutorials.completed
    }

    /// Replace the list of finished guided tutorial ids (from preferences).
    pub fn set_tutorials_done(&mut self, done: Vec<String>) {
        self.ui.tutorials.set_completed(done);
    }

    /// Start a guided tutorial in a new practice course. Returns `false` if unknown.
    pub fn start_tutorial(&mut self, lesson_id: &str) -> bool {
        tutorials::start_lesson(self, lesson_id)
    }

    /// Open the Tutorials picker dialog.
    pub fn open_tutorials_picker(&mut self) {
        self.ui.tutorials.show_picker = true;
    }

    /// Update the in-memory media list (e.g. after opening a project file).
    pub fn set_media(&mut self, media: Vec<(String, std::sync::Arc<[u8]>)>) {
        self.media.set_all(media);
        self.clear_transcript_cache();
        self.media_cache = coursecraft_render::MediaCache::new();
        self.ui.applied_cache_profile = None;
        self.sync_perf_profile(None);
        // The course was checked before its files arrived: check again, so that a file that
        // is here is not reported as missing.
        self.refresh_validate_only();
    }

    /// [`Self::set_media`] for a saved project. A file in it that nothing uses was brought
    /// into the Media Library by the author: it stays when the project is saved again.
    pub fn set_project_media(&mut self, media: Vec<(String, std::sync::Arc<[u8]>)>) {
        self.set_media(media);
        self.media_library.kept = media_library::unused_srcs(self).into_iter().collect();
    }

    /// [`Self::add_media_bytes`] for Import in the Media Library: the file is saved with the
    /// course even while nothing uses it, until the author deletes it there.
    pub fn import_to_library(&mut self, file_name: &str, bytes: &[u8]) -> Option<String> {
        let src = self.add_media_bytes(file_name, bytes)?;
        self.media_library.kept.insert(src.clone());
        Some(src)
    }

    /// Append a raw media entry directly into the editor's media store.
    pub fn add_raw_media(&mut self, name: String, bytes: std::sync::Arc<[u8]>) {
        let sidecar_owner = name
            .strip_suffix(coursecraft_course::TRANSCRIPT_SIDECAR_SUFFIX)
            .map(str::to_owned);
        self.media.push(name, bytes);
        if let Some(media_src) = sidecar_owner {
            self.invalidate_transcript_cache(&media_src);
        }
    }

    /// Open the Insert ▸ Web object dialog in the folder entry-picker view.
    pub fn open_web_entry_picker(&mut self, pending: PendingWebFolder) {
        self.ui.web_pending_folder = Some(pending);
        self.ui.web_error = None;
        self.ui.show_web_window = true;
    }

    /// Return the bytes of media entry `src`, if present.
    #[must_use]
    pub fn media_get(&self, src: &str) -> Option<&std::sync::Arc<[u8]>> {
        self.media.get(src)
    }

    pub(crate) fn media_contains(&self, src: &str) -> bool {
        self.media.contains(src)
    }

    /// Access the in-memory media list.
    #[must_use]
    pub fn media(&self) -> &[(String, std::sync::Arc<[u8]>)] {
        self.media.as_slice()
    }

    /// Mark a media-list change as a document change, so autosave and the
    /// unsaved-changes prompt see it. Media entries live outside `course.json`,
    /// so this bumps the revision without adding an undo step.
    pub(crate) fn mark_media_changed(&mut self) {
        self.session.revision = self.session.revision.wrapping_add(1);
        self.ui.last_seen_revision = self.session.revision;
    }

    /// Import one file into the media library without placing it in the course.
    ///
    /// Validation, sanitising and size limits match the Insert pickers. The
    /// entry is added to [`Self::media`] only; the course is untouched.
    pub fn add_media_bytes(&mut self, file_name: &str, bytes: &[u8]) -> Option<String> {
        self.ui.last_shrunk_note = None;
        let lower = file_name.to_ascii_lowercase();
        let is_image = lower.ends_with(".png")
            || lower.ends_with(".jpg")
            || lower.ends_with(".jpeg")
            || lower.ends_with(".webp")
            || lower.ends_with(".gif");
        let is_lottie = lower.ends_with(".json") || lower.ends_with(".lottie");
        let is_audio = lower.ends_with(".mp3")
            || lower.ends_with(".wav")
            || lower.ends_with(".ogg")
            || lower.ends_with(".m4a");
        let is_video = is_video_file_name(&lower);
        let is_font = lower.ends_with(".ttf") || lower.ends_with(".otf");

        // The Insert importers arm a placement tool (or replace a queued
        // object). The library wants the bytes only, so keep both untouched.
        let previous_tool = self.ui.placement_tool.take();
        let previous_pick = self.pending_image_pick.take();
        let previous_place = std::mem::replace(&mut self.ui.place_imported_media, false);
        let src = if is_image
            || lower.ends_with(".svg")
            || lower.ends_with(".svgz")
            || coursecraft_media::is_metafile_name(&lower)
        {
            self.import_image(file_name, bytes)
        } else if is_lottie {
            self.import_lottie(file_name, bytes)
        } else if is_audio {
            self.import_audio(file_name, bytes)
        } else if is_video {
            self.import_video(file_name, bytes)
        } else if lower.ends_with(".vtt") || lower.ends_with(".srt") {
            self.import_captions(file_name, bytes)
        } else if is_font {
            match coursecraft_media::font_info(bytes) {
                Ok(_) => {
                    let src = sanitize_font_src(file_name, &self.media);
                    self.media.push(src.clone(), bytes.into());
                    Some(src)
                }
                Err(e) => {
                    let msg = format!("Failed to add font '{file_name}': {e}");
                    self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                    self.ui.error_history.push(msg);
                    None
                }
            }
        } else {
            if bytes.len() > Self::MAX_MEDIA_IMPORT_BYTES {
                let msg = format!(
                    "Failed to import '{file_name}': file exceeds maximum allowed size of {} (was {:.1} MiB)",
                    Self::MAX_MEDIA_IMPORT_LABEL,
                    bytes.len() as f64 / (1024.0 * 1024.0)
                );
                self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                self.ui.error_history.push(msg);
                None
            } else {
                let src = sanitize_media_src(file_name, &self.media);
                self.media.push(src.clone(), bytes.into());
                Some(src)
            }
        };
        self.ui.placement_tool = previous_tool;
        self.ui.place_imported_media = previous_place;
        self.pending_image_pick = previous_pick;
        let src = src?;
        self.mark_media_changed();
        if let Some(note) = self.ui.last_shrunk_note.as_deref() {
            self.set_status(i18n::translate_with(
                "Added “{src}”. {note} File operations are not undoable.",
                &[("src", &craft_i18n::ltr(&src)), ("note", note)],
            ));
        } else {
            self.set_status(i18n::translate_with(
                "Added “{src}”. File operations are not undoable.",
                &[("src", &craft_i18n::ltr(&src))],
            ));
        }
        Some(src)
    }

    /// Take and clear the most recent shrunk-picture notice, if any.
    pub fn take_shrunk_note(&mut self) -> Option<String> {
        self.ui.last_shrunk_note.take()
    }

    /// Take and clear the most recent fitted-removed-parts notice, if any.
    pub fn take_media_fit_note(&mut self) -> Option<String> {
        self.ui.last_fit_note.take()
    }

    /// Fit every clip using `src` to the length of the bytes just
    /// stored under that name, when the length can be probed. Returns
    /// the plain-words note for the status line when anything changed.
    fn fit_replaced_file_to_length(&mut self, src: &str, bytes: &[u8]) -> Option<String> {
        let mut media_kind: Option<coursecraft_playback::MediaKind> = None;
        coursecraft_course::visit_course_media(
            &self.session.course,
            coursecraft_course::MediaScope::AllIncludingTemplates,
            &mut |reference| {
                if media_kind.is_none() && reference.src == src {
                    media_kind = match reference.role {
                        coursecraft_course::MediaRole::Audio => {
                            Some(coursecraft_playback::MediaKind::Audio)
                        }
                        coursecraft_course::MediaRole::Video => {
                            Some(coursecraft_playback::MediaKind::Video)
                        }
                        _ => None,
                    };
                }
            },
        );
        let kind = media_kind?;
        let file_ms = coursecraft_playback::media_duration_ms(kind, src, bytes)
            .filter(|ms| *ms <= coursecraft_course::MAX_TRIM_MS)?;
        let result = self.run(
            "media.fit_to_file",
            serde_json::json!({ "src": src, "file_duration_ms": file_ms }),
        )?;
        let adjusted = result
            .get("adjusted_clips")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        if adjusted == 0 {
            return None;
        }
        Some(
            tl!("Removed parts, trim and split points that no longer fit the new file were cleared or shortened.")
                .to_owned(),
        )
    }

    /// Replace the bytes of an existing media entry, keeping its name.
    ///
    /// When the new file's length is known and clips using it carry
    /// removed parts, trim or split points that no longer fit, they
    /// are fitted to the new length in one undo step
    /// (`media.fit_to_file`) and the status line says so. Images get
    /// a fresh media cache so the new picture is decoded and drawn.
    pub fn replace_media_bytes(&mut self, src: &str, bytes: &[u8]) -> bool {
        self.ui.last_shrunk_note = None;
        self.ui.last_fit_note = None;
        if bytes.len() > Self::MAX_MEDIA_IMPORT_BYTES {
            let msg = format!(
                "Failed to replace '{src}': file exceeds maximum allowed size of {}",
                Self::MAX_MEDIA_IMPORT_LABEL
            );
            self.ui.last_error = Some((msg.clone(), self.ui.current_time));
            self.ui.error_history.push(msg);
            return false;
        }
        // Clip art replacing an SVG entry is stored as the SVG it converts to.
        let lower = src.to_ascii_lowercase();
        let converted = if lower.ends_with(".svg") && coursecraft_media::is_metafile(bytes) {
            let fonts = CourseFonts {
                faces: &self.session.course.fonts,
                media: &self.media,
            };
            match coursecraft_media::metafile_to_svg(bytes, &fonts) {
                Ok(converted) => Some(converted.svg),
                Err(e) => {
                    let msg = format!("Failed to replace '{src}': {e}");
                    self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                    self.ui.error_history.push(msg);
                    return false;
                }
            }
        } else {
            None
        };
        let shrunk = converted
            .is_none()
            .then(|| {
                coursecraft_media::shrink_to_limits(bytes, &coursecraft_media::Limits::default())
            })
            .flatten();
        let bytes = converted
            .as_deref()
            .or(shrunk.as_ref().map(|s| s.picture.bytes.as_slice()))
            .unwrap_or(bytes);
        if !self.media.replace(src, bytes.into()) {
            return false;
        }
        // The new file under this name no longer matches any old word timings.
        self.discard_transcript_sidecar(src);
        self.media_cache = coursecraft_render::MediaCache::new();
        self.audio_waveforms.remove(src);
        self.audio_durations.remove(src);
        // A decode of the old bytes may still be running: drop it and start over.
        self.audio_analysis_jobs.remove(src);
        if let Ok(mut map) = self.video_durations.lock() {
            map.remove(src);
        }
        self.ensure_audio_waveform(src);
        self.mark_media_changed();
        // Removed parts, trim and split points belonged to the old
        // file's length: fit every clip using this file to the new
        // length, and say so.
        self.ui.last_fit_note = self.fit_replaced_file_to_length(src, bytes);
        if let Some(note) = self.ui.last_fit_note.as_deref() {
            self.set_status(craft_i18n::fmt(
                tl!("Replaced “{src}”. {note} File operations are not undoable."),
                &[("src", &craft_i18n::ltr(src)), ("note", note)],
            ));
        } else {
            self.set_status(craft_i18n::fmt(
                tl!("Replaced “{src}”. File operations are not undoable."),
                &[("src", &craft_i18n::ltr(src))],
            ));
        }
        if let Some(shrunk) = shrunk.as_ref() {
            self.note_shrunk_picture(src, shrunk);
        }
        true
    }

    /// Return the media assets referenced by any object in the course, suitable for saving,
    /// with the `OFL.txt` beside a course font in its own folder and the files the author
    /// imported into the Media Library, used or not (publishing takes only the used ones).
    /// Other unused media, such as the picture of a deleted object, is excluded from the
    /// result but kept in memory so undo can restore it; in-memory media is only released
    /// when the project is replaced.
    #[must_use]
    pub fn used_media(&self) -> Vec<(String, std::sync::Arc<[u8]>)> {
        let referenced = referenced_media_srcs(&self.session.course);
        let folders = web_folder_prefixes(&self.session.course);
        let licences = coursecraft_course::font_licence_keys(&self.session.course);
        let sidecars = coursecraft_course::transcript_sidecar_keys(&self.session.course);
        self.media
            .iter()
            .filter(|(src, _)| {
                referenced.contains(src)
                    || self.media_library.kept.contains(src)
                    || licences.contains(src)
                    || sidecars.contains(src)
                    || folders.iter().any(|prefix| src.starts_with(prefix))
            })
            .map(|(src, bytes)| (src.clone(), std::sync::Arc::clone(bytes)))
            .collect()
    }

    /// What a template saved outside the course takes with it: the layout `slide` draws
    /// under (and its slide master), and the media of all of them.
    #[must_use]
    pub fn template_parts(
        &self,
        slide: &coursecraft_course::Slide,
    ) -> (Vec<coursecraft_course::Slide>, Vec<(String, Vec<u8>)>) {
        let layouts = clipboard::layouts_used(&self.session.course, std::slice::from_ref(slide));
        let mut media: std::collections::BTreeMap<String, Vec<u8>> =
            self.slide_media(slide).into_iter().collect();
        for layout in &layouts {
            media.extend(self.slide_media(layout));
        }
        (layouts, media.into_iter().collect())
    }

    /// Collect the media assets referenced by a single slide (and its layers).
    #[must_use]
    pub fn slide_media(&self, slide: &coursecraft_course::Slide) -> Vec<(String, Vec<u8>)> {
        let mut referenced = std::collections::HashSet::new();
        let mut web_prefixes = std::collections::BTreeSet::new();
        coursecraft_course::visit_slide_media(slide, &mut |r| {
            if r.role == coursecraft_course::MediaRole::WebFolder {
                referenced.insert(format!("{}/{}", r.src, r.web_entry.unwrap_or("")));
                web_prefixes.insert(format!("{}/", r.src));
            } else if !r.src.is_empty() {
                referenced.insert(r.src.to_owned());
                if matches!(
                    r.role,
                    coursecraft_course::MediaRole::Audio | coursecraft_course::MediaRole::Video
                ) && let Some(sidecar) = coursecraft_course::transcript_sidecar_src(r.src)
                {
                    referenced.insert(sidecar);
                }
            }
        });
        self.media
            .iter()
            .filter(|(src, _)| {
                referenced.contains(src)
                    || web_prefixes.iter().any(|prefix| src.starts_with(prefix))
            })
            .map(|(src, bytes)| (src.clone(), bytes.to_vec()))
            .collect()
    }

    /// Insert a template slide loaded from the shared library, adding its
    /// media and dispatching `slide.paste`.
    pub fn insert_library_template(
        &mut self,
        slide: coursecraft_course::Slide,
        media: Vec<(String, Vec<u8>)>,
        scene: Option<String>,
        after: Option<String>,
    ) {
        self.insert_library_template_with_layouts(slide, Vec::new(), media, scene, after);
    }

    /// [`Editor::insert_library_template`] for a template saved with its layout (and the
    /// layout's slide master), which comes along when the course lacks it.
    pub fn insert_library_template_with_layouts(
        &mut self,
        mut slide: coursecraft_course::Slide,
        mut layouts: Vec<coursecraft_course::Slide>,
        media: Vec<(String, Vec<u8>)>,
        scene: Option<String>,
        after: Option<String>,
    ) {
        // A saved template does not carry components: its copies are ordinary groups here.
        slide.component_copies.clear();
        let prev_media_len = self.media.len();
        let mut renames = std::collections::HashMap::new();
        let mut media_added = false;
        let mut recordings = std::collections::BTreeSet::new();
        for part in std::iter::once(&slide).chain(&layouts) {
            coursecraft_course::visit_slide_media(part, &mut |r| {
                if matches!(
                    r.role,
                    coursecraft_course::MediaRole::Audio | coursecraft_course::MediaRole::Video
                ) {
                    recordings.insert(r.src.to_owned());
                }
            });
        }
        let mut media: std::collections::BTreeMap<_, _> = media.into_iter().collect();
        for src in recordings {
            let Some(key) = coursecraft_course::transcript_sidecar_src(&src) else {
                continue;
            };
            let sidecar = media.remove(&key).map(std::sync::Arc::from);
            let Some(bytes) = media.remove(&src) else {
                continue;
            };
            let dest = clipboard_media::import_recording(self, &src, bytes.into(), sidecar);
            if dest != src {
                renames.insert(src, dest);
            }
        }
        media_added |= self.media.len() != prev_media_len;
        for (src, bytes) in media {
            if let Some((existing_name, existing)) = self
                .media
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&src))
            {
                if existing.as_ref() != bytes.as_slice() {
                    // Kept under another name by an earlier insert: use that file again,
                    // so the same template's layout still looks the same.
                    let held = self
                        .media
                        .iter()
                        .find(|(_, held)| held.as_ref() == bytes.as_slice())
                        .map(|(name, _)| name.clone());
                    let dest = held.unwrap_or_else(|| {
                        let new_src = sanitize_media_src(&src, &self.media);
                        self.media.push(new_src.clone(), bytes.into());
                        media_added = true;
                        new_src
                    });
                    renames.insert(src, dest);
                } else if existing_name != &src {
                    renames.insert(src, existing_name.clone());
                }
            } else {
                self.media.push(src, bytes.into());
                media_added = true;
            }
        }
        if !renames.is_empty() {
            rewrite_slide_media_srcs(&mut slide, &renames);
            for layout in &mut layouts {
                rewrite_slide_media_srcs(layout, &renames);
            }
        }
        let (Ok(slide_json), Ok(layouts_json)) =
            (serde_json::to_value(&slide), serde_json::to_value(&layouts))
        else {
            self.media.truncate(prev_media_len);
            self.clear_transcript_cache();
            return;
        };
        // Nor the files of the course's resources: a trigger that opens one is left out.
        let mut params = serde_json::json!({
            "slide": slide_json, "layouts": layouts_json, "resources": []
        });
        if let Some(after) = after {
            params["after"] = serde_json::json!(after);
        }
        if let Some(scene) = scene {
            params["scene"] = serde_json::json!(scene);
        }
        if let Some(result) = self.run("slide.paste", params) {
            if media_added {
                self.mark_media_changed();
            }
            let skipped = result.get("skipped").and_then(Json::as_u64).unwrap_or(0);
            if skipped > 0 {
                self.set_status(i18n::I18N.trn(
                    i18n::current(),
                    skipped,
                    "Pasted 1 slide; skipped {n} trigger",
                    "Pasted 1 slide; skipped {n} triggers",
                ));
            }
        } else {
            self.media.truncate(prev_media_len);
            self.clear_transcript_cache();
        }
    }

    /// Media files the course references but the editor's media store does not
    /// contain, sorted for a stable report. Publishing would fail on these, so
    /// the Publish dialog blocks before building.
    #[must_use]
    pub fn missing_media(&self) -> Vec<String> {
        let referenced = referenced_media_srcs(&self.session.course);
        referenced
            .into_iter()
            .filter(|src| !self.media_contains(src))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Return the natural size (width, height) of the image `src` if available.
    #[must_use]
    pub fn natural_image_size(&mut self, src: &str) -> Option<(f32, f32)> {
        if let Some(size) = self.media_cache.natural_size(src) {
            return Some(size);
        }
        if let Some(bytes) = self.media_get(src) {
            let lower = src.to_ascii_lowercase();
            if lower.ends_with(".svg") || lower.ends_with(".svgz") {
                if let Some(size) = coursecraft_media::svg_natural_size(bytes) {
                    return Some(size);
                }
            } else if let Ok(img) =
                coursecraft_media::decode_image(bytes, &coursecraft_media::Limits::default())
            {
                return Some((img.width as f32, img.height as f32));
            }
        }
        None
    }

    /// Natural size of `src`, but only when its texture is already uploaded.
    ///
    /// Crop mode draws the source straight from the texture, so entering it
    /// before the picture is loaded would show nothing to crop.
    #[must_use]
    pub fn loaded_image_size(&self, src: &str) -> Option<(f32, f32)> {
        if let Some(size) = self.media_cache.natural_size(src) {
            return Some(size);
        }
        match self.media_cache.get_entry(src) {
            Some(coursecraft_render::MediaEntry::Texture(_, size)) => {
                Some((size[0] as f32, size[1] as f32))
            }
            _ => None,
        }
    }

    /// Queue a request for the host application shell.
    pub fn request(&mut self, req: EditorRequest) {
        self.pending_requests.push(req);
    }

    /// True while an image is being cropped on the canvas.
    #[must_use]
    pub fn is_cropping(&self) -> bool {
        self.ui.crop_edit.is_some()
    }

    /// Enter crop mode for the image `object_id` on the selected slide.
    ///
    /// Needs the loaded picture's natural size: a missing or undecodable file
    /// leaves the editor as it is (the placeholder has nothing to crop).
    pub fn start_crop(&mut self, object_id: &str) -> bool {
        let slide_id = self.selection.slide.clone();
        let found = self
            .session
            .course
            .slide(&slide_id)
            .and_then(|slide| slide.object(object_id))
            .and_then(|(object, _)| match &object.kind {
                coursecraft_course::ObjectKind::Image {
                    src, crop, frame, ..
                } => {
                    let outer = egui::Rect::from_min_size(
                        egui::pos2(object.frame.x, object.frame.y),
                        egui::vec2(object.frame.w, object.frame.h),
                    );
                    // A designer frame leaves the picture only its content rectangle.
                    let area = frame.as_ref().map_or(outer, |f| {
                        coursecraft_render::frame_content_rect(f.kind, outer, f.thickness)
                    });
                    Some((src.clone(), crop.map(crop::CropEdit::model_rect), area))
                }
                _ => None,
            });
        let locked = self
            .session
            .course
            .slide(&slide_id)
            .and_then(|slide| slide.object(object_id))
            .is_some_and(|(object, _)| object.locked);
        if locked {
            return false;
        }
        let Some((src, stored, object_frame)) = found else {
            return false;
        };
        // A full or hostile stored window draws exactly like no crop, so treat
        // it the same here and start from the aspect-fit rectangle.
        let stored = stored.filter(|rect| {
            let stored = coursecraft_course::CropRect::from(*rect);
            stored.is_valid() && !stored.is_full()
        });
        let Some(source_px) = self.loaded_image_size(&src) else {
            return false;
        };
        let drawn_crop = stored.map(|rect| {
            egui::Rect::from_min_size(egui::pos2(rect.x, rect.y), egui::vec2(rect.w, rect.h))
        });
        // With no crop the picture is drawn aspect-fit inside the object's
        // frame, so start from that rectangle with a full crop: opening crop
        // mode moves nothing the author can see.
        let Some(frame) =
            coursecraft_render::paint::image_dest_rect(object_frame, source_px, drawn_crop)
        else {
            return false;
        };
        let Some(edit) = crop::CropEdit::new(stored, frame, source_px) else {
            return false;
        };
        self.ui.inline_edit = None;
        self.ui.placement_drag = None;
        self.ui.canvas_drag = None;
        self.ui.crop_drag = None;
        self.ui.group_focus = None;
        self.selection.set_many([object_id.to_owned()]);
        self.ui.crop_edit = Some(CropSession {
            slide: slide_id,
            object: object_id.to_owned(),
            edit,
            entry: edit,
            revision: self.session.revision,
        });
        true
    }

    /// Leave crop mode without changing the course.
    pub fn cancel_crop(&mut self) {
        self.ui.crop_edit = None;
        self.ui.crop_drag = None;
    }

    /// Leave crop mode and write the working crop as one undo step.
    ///
    /// Nothing is written when the window did not change, so simply opening
    /// and closing crop mode never adds an undo step.
    pub fn apply_crop(&mut self) {
        self.ui.crop_drag = None;
        let Some(session) = self.ui.crop_edit.take() else {
            return;
        };
        if session.slide != self.selection.slide {
            return;
        }
        let crop = session.edit.crop_model();
        let frame = session.edit.frame;
        let Some(slide) = self.session.course.slide(&session.slide) else {
            return;
        };
        let Some((object, _)) = slide.object(&session.object) else {
            return;
        };
        if !matches!(object.kind, coursecraft_course::ObjectKind::Image { .. }) {
            return;
        }
        // Compare with the state crop mode opened in, not with the stored
        // frame: an uncropped image starts from its aspect-fit rectangle, so
        // merely opening and applying must not write that frame back.
        let entry_crop = session.entry.crop_model();
        let unchanged_crop = (entry_crop.x - crop.x).abs() < 1e-6
            && (entry_crop.y - crop.y).abs() < 1e-6
            && (entry_crop.w - crop.w).abs() < 1e-6
            && (entry_crop.h - crop.h).abs() < 1e-6;
        let entry_frame = session.entry.frame;
        let unchanged_frame = (entry_frame.min.x - frame.min.x).abs() < 1e-4
            && (entry_frame.min.y - frame.min.y).abs() < 1e-4
            && (entry_frame.width() - frame.width()).abs() < 1e-4
            && (entry_frame.height() - frame.height()).abs() < 1e-4;
        if unchanged_frame && unchanged_crop {
            return;
        }
        // The window was edited upright; a turned or flipped picture goes back
        // to its place on the slide.
        // With a designer frame the window is the picture's content rectangle; the
        // object's frame is the one that has it as its content.
        let frame = match &object.kind {
            coursecraft_course::ObjectKind::Image { frame: Some(f), .. } => {
                coursecraft_render::frame_outer_for_content(f.kind, frame, f.thickness)
            }
            _ => frame,
        };
        let frame = canvas::CropXform {
            pivot: egui::pos2(
                object.frame.x + object.frame.w * 0.5,
                object.frame.y + object.frame.h * 0.5,
            ),
            rotation: if object.rotation.is_finite() {
                object.rotation
            } else {
                0.0
            },
            flip_h: object.flip_h,
            flip_v: object.flip_v,
        }
        .world_frame(frame);
        let full = coursecraft_course::CropRect::from(crop).is_full();
        let crop_json = if full {
            Json::Null
        } else {
            serde_json::json!({
                "x": crop.x,
                "y": crop.y,
                "w": crop.w,
                "h": crop.h,
            })
        };
        if let Some(state_session) = self.editing_custom_state().cloned()
            && state_session.slide_id == session.slide
            && state_session.object_id == session.object
        {
            let base_has_crop = matches!(
                object.kind,
                coursecraft_course::ObjectKind::Image { crop: Some(_), .. }
            );
            let patch = if full {
                if base_has_crop {
                    serde_json::json!({ "clear_crop": true })
                } else {
                    serde_json::json!({ "crop": Json::Null })
                }
            } else {
                serde_json::json!({ "crop": crop_json })
            };
            self.run(
                "object.patch_state",
                serde_json::json!({
                    "slide": state_session.slide_id,
                    "object": state_session.object_id,
                    "name": state_session.state_name,
                    "patch": patch,
                }),
            );
            return;
        }
        let params = serde_json::json!({
            "slide": session.slide,
            "object": session.object,
            "crop": crop_json,
            "frame": {
                "x": frame.min.x,
                "y": frame.min.y,
                "w": frame.width(),
                "h": frame.height(),
            },
        });
        self.run("object.set_crop", params);
    }

    /// Clear the selected image's crop as one undo step, growing its frame so
    /// the whole picture shows at the same scale with the kept pixels unmoved.
    pub fn reset_crop(&mut self) {
        let (Some(object_id), slide_id) =
            (self.selection.object.clone(), self.selection.slide.clone())
        else {
            return;
        };
        let locked = self
            .session
            .course
            .slide(&slide_id)
            .and_then(|slide| slide.object(&object_id))
            .is_some_and(|(object, _)| object.locked);
        if locked {
            return;
        }
        if let Some(state_session) = self.editing_custom_state().cloned()
            && state_session.slide_id == slide_id
            && state_session.object_id == object_id
        {
            let base_has_crop = self
                .session
                .course
                .slide(&slide_id)
                .and_then(|slide| slide.object(&object_id))
                .is_some_and(|(object, _)| {
                    matches!(
                        object.kind,
                        coursecraft_course::ObjectKind::Image { crop: Some(_), .. }
                    )
                });
            let patch = if base_has_crop {
                serde_json::json!({ "clear_crop": true })
            } else {
                serde_json::json!({ "crop": Json::Null })
            };
            self.run(
                "object.patch_state",
                serde_json::json!({
                    "slide": state_session.slide_id,
                    "object": state_session.object_id,
                    "name": state_session.state_name,
                    "patch": patch,
                }),
            );
            return;
        }
        let found = self
            .session
            .course
            .slide(&slide_id)
            .and_then(|slide| slide.object(&object_id))
            .and_then(|(object, _)| match &object.kind {
                coursecraft_course::ObjectKind::Image { src, crop, .. } => crop.map(|stored| {
                    (
                        src.clone(),
                        stored,
                        egui::Rect::from_min_size(
                            egui::pos2(object.frame.x, object.frame.y),
                            egui::vec2(object.frame.w, object.frame.h),
                        ),
                    )
                }),
                _ => None,
            });
        let Some((src, stored, frame)) = found else {
            return;
        };
        let target = self
            .natural_image_size(&src)
            .and_then(|source_px| {
                crop::CropEdit::new(Some(crop::CropEdit::model_rect(stored)), frame, source_px)
            })
            .map_or(frame, |edit| edit.reset_frame());
        self.run(
            "object.set_crop",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "crop": Json::Null,
                "frame": {
                    "x": target.min.x,
                    "y": target.min.y,
                    "w": target.width(),
                    "h": target.height(),
                },
            }),
        );
    }

    /// Display an import report popup window.
    pub fn set_import_report(&mut self, report: impl Into<String>) {
        let report = report.into();
        self.set_import_rows(report.clone(), report, Vec::new());
    }

    /// Display the XLIFF import report in a popup window.
    pub fn set_translation_report(&mut self, report: impl Into<String>) {
        self.ui.translation_report = Some(report.into());
    }

    /// Open the Slides from Outline window and focus its field.
    pub fn open_outline_dialog(&mut self) {
        outline::open(self);
    }

    /// Replace the outline field text (used by headless UI tests).
    #[doc(hidden)]
    pub fn set_outline_text_for_test(&mut self, text: &str) {
        self.ui.outline_text = text.to_owned();
    }

    /// Problems in the current outline field (used by headless UI tests).
    #[doc(hidden)]
    #[must_use]
    pub fn outline_problems_for_test(&self) -> Vec<coursecraft_course::OutlineProblem> {
        match outline::parse(self) {
            Ok(_) => Vec::new(),
            Err(problems) => problems,
        }
    }

    /// Whether Add slides is enabled (used by headless UI tests).
    #[doc(hidden)]
    #[must_use]
    pub fn outline_dialog_can_add(&self) -> bool {
        outline::can_add(self)
    }

    /// Run Add slides for the current field (used by headless UI tests).
    #[doc(hidden)]
    pub fn add_outline_for_test(&mut self) -> bool {
        outline::add(self)
    }

    /// The first slide the last import selected (used by headless UI tests).
    #[doc(hidden)]
    #[must_use]
    pub fn outline_last_first_slide_for_test(&self) -> Option<String> {
        self.ui.outline_last_first_slide.clone()
    }

    /// Whether the outline window is open (used by headless UI tests).
    #[doc(hidden)]
    #[must_use]
    pub fn outline_dialog_open_for_test(&self) -> bool {
        self.ui.show_outline_dialog
    }

    /// Whether the Course from Document window is open (used by headless UI tests).
    #[doc(hidden)]
    #[must_use]
    pub fn document_dialog_open_for_test(&self) -> bool {
        self.ui.document.open
    }

    /// Replace the document field text (used by headless UI tests).
    #[doc(hidden)]
    pub fn set_document_text_for_test(&mut self, text: &str) {
        self.ui.document.text = text.to_owned();
    }

    /// Number of undo steps recorded (used by headless UI tests).
    #[doc(hidden)]
    #[must_use]
    pub fn undo_len_for_test(&self) -> usize {
        self.session.undo_len()
    }

    /// The selected slide id (used by headless UI tests).
    #[doc(hidden)]
    #[must_use]
    pub fn selected_slide_for_test(&self) -> String {
        self.selection.slide.clone()
    }

    /// Paste PNG bytes as a picture on the current slide, centred and selected.
    ///
    /// The bytes go through [`Self::import_image`] so they are validated and
    /// stored under a unique name. The picture is then created with a single
    /// `object.add` command, so one undo removes it. Returns `false` without
    /// changing the course in Master View or when no slide is selected.
    pub fn paste_image_png(&mut self, png_bytes: &[u8]) -> bool {
        if self.ui.master_view {
            self.set_status(tl!("Not available in slide masters"));
            return false;
        }
        let slide_id = self.selection.slide.clone();
        if self.session.course.slide(&slide_id).is_none() {
            self.set_status(tl!("Select a slide to paste into"));
            return false;
        }

        // import_image validates, stores under a unique name and reports the
        // natural size through the placement tool. Paste always inserts a new
        // picture, so a pending "replace" intent must not consume the import.
        let pending_pick = self.pending_image_pick.take();
        self.ui.placement_tool = None;
        let previous_place = std::mem::replace(&mut self.ui.place_imported_media, false);
        let imported = self.import_image("pasted-image.png", png_bytes);
        self.ui.place_imported_media = previous_place;
        let Some(src) = imported else {
            self.pending_image_pick = pending_pick;
            return false;
        };
        let Some(PlacementTool::Image { natural_size, .. }) = self.ui.placement_tool.take() else {
            return false;
        };

        let slide_size = self.session.course.slide_size;
        let slide_w = slide_size.w as f32;
        let slide_h = slide_size.h as f32;
        let (w, h) = placed_picture_size(natural_size, (slide_w, slide_h));
        let x = ((slide_w - w) * 0.5).max(0.0).round();
        let y = ((slide_h - h) * 0.5).max(0.0).round();

        let mut params = serde_json::json!({
            "slide": slide_id,
            "kind": { "type": "image", "src": src, "alt": "" },
            "frame": { "x": x, "y": y, "w": w.round().max(1.0), "h": h.round().max(1.0) },
        });
        if let Some(ref layer) = self.selection.layer {
            params["layer"] = serde_json::json!(layer);
        }
        let Some(result) = self.run("object.add", params) else {
            return false;
        };
        result
            .get("id")
            .and_then(serde_json::Value::as_str)
            .is_some()
    }

    /// Import EMF or WMF clip art: converted to an SVG that keeps its
    /// vectors (text as outlines, in the course's fonts or Inter), then
    /// imported as that SVG under the same name with `.svg`.
    fn import_metafile(&mut self, file_name: &str, bytes: &[u8]) -> Option<String> {
        let fonts = CourseFonts {
            faces: &self.session.course.fonts,
            media: &self.media,
        };
        let converted = match coursecraft_media::metafile_to_svg(bytes, &fonts) {
            Ok(converted) => converted,
            Err(e) => {
                let msg = format!("Failed to import image '{file_name}': {e}");
                self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                self.ui.error_history.push(msg);
                return None;
            }
        };
        let svg_name = coursecraft_media::metafile_svg_name(file_name);
        let src = self.import_image(&svg_name, &converted.svg)?;
        let mut lost = Vec::new();
        if converted.skipped_records > 0 {
            lost.push(format!(
                "{} drawing records CourseCraft can't read",
                converted.skipped_records
            ));
        }
        if converted.missing_glyphs > 0 {
            lost.push(format!(
                "{} characters no font draws",
                converted.missing_glyphs
            ));
        }
        if !lost.is_empty() {
            let msg = format!(
                "Imported “{file_name}” as “{src}” without {}.",
                lost.join(" and ")
            );
            self.ui.error_history.push(msg.clone());
            self.set_status(msg);
        }
        Some(src)
    }

    /// Run `slide.fill_placeholder` for a picked picture or video file and select
    /// the filled object. The caller has already stored the file under `src`;
    /// on refusal the stored file is dropped again.
    fn run_placeholder_fill(
        &mut self,
        slide_id: &str,
        placeholder: &str,
        kind: serde_json::Value,
    ) -> bool {
        let mut params = serde_json::json!({
            "slide": slide_id,
            "placeholder": placeholder,
            "kind": kind,
        });
        // A picture's size lets a place that reaches the slide's edges be filled edge to edge.
        if let Some(src) = kind
            .get("type")
            .and_then(Json::as_str)
            .filter(|t| *t == "image")
            .and_then(|_| kind.get("src"))
            .and_then(Json::as_str)
            && let Some((w, h)) = self.natural_image_size(src)
            && w.is_finite()
            && h.is_finite()
            && w > 0.0
            && h > 0.0
        {
            params["size"] = serde_json::json!([w, h]);
        }
        let Some(filled) = self.run("slide.fill_placeholder", params) else {
            return false;
        };
        self.ui.placeholder_choice = None;
        let id = filled
            .get("id")
            .and_then(Json::as_str)
            .unwrap_or(placeholder)
            .to_owned();
        self.selection.set_many([id]);
        true
    }

    /// Validate and decode image bytes (including SVG and EMF/WMF metafiles),
    /// storing the resulting media entry in `self.media` without mutating
    /// `pending_image_pick` or arming placement.
    fn decode_and_store_image(
        &mut self,
        file_name: &str,
        bytes: &[u8],
    ) -> Option<(String, (f32, f32))> {
        if is_metafile_import(file_name, bytes) {
            let fonts = CourseFonts {
                faces: &self.session.course.fonts,
                media: &self.media,
            };
            let converted = match coursecraft_media::metafile_to_svg(bytes, &fonts) {
                Ok(converted) => converted,
                Err(e) => {
                    let msg = format!("Failed to import image '{file_name}': {e}");
                    self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                    self.ui.error_history.push(msg);
                    return None;
                }
            };
            let svg_name = coursecraft_media::metafile_svg_name(file_name);
            let (src, natural_size) = self.decode_and_store_image(&svg_name, &converted.svg)?;
            let mut lost = Vec::new();
            if converted.skipped_records > 0 {
                lost.push(format!(
                    "{} drawing records CourseCraft can't read",
                    converted.skipped_records
                ));
            }
            if converted.missing_glyphs > 0 {
                lost.push(format!(
                    "{} characters no font draws",
                    converted.missing_glyphs
                ));
            }
            if !lost.is_empty() {
                let msg = format!(
                    "Imported “{file_name}” as “{src}” without {}.",
                    lost.join(" and ")
                );
                self.ui.error_history.push(msg.clone());
                self.set_status(msg);
            }
            return Some((src, natural_size));
        }

        let lower = file_name.to_ascii_lowercase();
        let is_svg = lower.ends_with(".svg") || lower.ends_with(".svgz");
        let shrunk = (!is_svg)
            .then(|| {
                coursecraft_media::shrink_to_limits(bytes, &coursecraft_media::Limits::default())
            })
            .flatten();
        let bytes: &[u8] = shrunk.as_ref().map_or(bytes, |s| &s.picture.bytes);
        let (natural_width, natural_height) = if is_svg {
            let Some((width, height)) = coursecraft_media::svg_natural_size(bytes) else {
                let msg = format!("Failed to import image '{file_name}': invalid SVG");
                self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                self.ui.error_history.push(msg);
                return None;
            };
            let limits = coursecraft_media::Limits::default();
            let target = coursecraft_media::fit_to_limits(
                width.round().clamp(1.0, u32::MAX as f32) as u32,
                height.round().clamp(1.0, u32::MAX as f32) as u32,
                &limits,
            );
            if let Err(e) = coursecraft_media::decode_svg(bytes, target, &limits) {
                let msg = format!("Failed to import image '{file_name}': {e}");
                self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                self.ui.error_history.push(msg);
                return None;
            }
            (width, height)
        } else {
            let decoded =
                match coursecraft_media::decode_image(bytes, &coursecraft_media::Limits::default())
                {
                    Ok(img) => img,
                    Err(e) => {
                        let msg = format!("Failed to import image '{file_name}': {e}");
                        self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                        self.ui.error_history.push(msg);
                        return None;
                    }
                };
            if (lower.ends_with(".gif") || lower.ends_with(".webp"))
                && let Err(e) = coursecraft_media::decode_animation(
                    bytes,
                    &coursecraft_media::Limits::default(),
                )
            {
                let msg =
                    format!("Animated image “{file_name}” will show only its first frame: {e}");
                self.ui.error_history.push(msg.clone());
                self.set_status(msg);
            }
            (decoded.width as f32, decoded.height as f32)
        };

        let src = sanitize_media_src(file_name, &self.media);
        let arc_bytes: std::sync::Arc<[u8]> = bytes.into();
        self.media.push(src.clone(), arc_bytes);

        if is_svg && bytes.windows(5).any(|w| w.eq_ignore_ascii_case(b"<text")) {
            self.set_status(tl!(
                "This SVG has text, which CourseCraft draws only as shapes. Convert text to outlines in your drawing app."
            ));
        }
        if let Some(shrunk) = shrunk.as_ref() {
            self.note_shrunk_picture(file_name, shrunk);
        }

        Some((src, (natural_width, natural_height)))
    }

    /// Add one state per picked picture file onto an existing image object in one undo step.
    ///
    /// Returns the number of states added.
    pub fn add_states_from_pictures(
        &mut self,
        slide_id: &str,
        object_id: &str,
        files: &[(String, Vec<u8>)],
    ) -> usize {
        let Some((obj, _)) = self
            .session
            .course
            .slide(slide_id)
            .and_then(|s| s.object(object_id))
        else {
            self.set_status(crate::tl!("Select a picture to add states from pictures."));
            return 0;
        };
        if !matches!(obj.kind, coursecraft_course::ObjectKind::Image { .. }) {
            self.set_status(crate::tl!(
                "States from pictures can only be added to a picture object."
            ));
            return 0;
        }

        let mut taken: std::collections::BTreeSet<String> =
            obj.states.iter().map(|s| s.name.clone()).collect();
        let remaining = coursecraft_course::MAX_STATES_PER_OBJECT.saturating_sub(obj.states.len());
        if remaining == 0 {
            self.set_status(craft_i18n::fmt(
                crate::tl!("This object already has the maximum of {n} states."),
                &[("n", &coursecraft_course::MAX_STATES_PER_OBJECT.to_string())],
            ));
            return 0;
        }

        let mut steps: Vec<(String, serde_json::Value)> = Vec::new();
        let mut stored_srcs: Vec<String> = Vec::new();
        let mut first_added: Option<String> = None;
        let mut capped = false;

        for (file_name, bytes) in files {
            if steps.len() >= remaining {
                capped = true;
                break;
            }
            let Some((src, _)) = self.decode_and_store_image(file_name, bytes) else {
                continue;
            };
            stored_srcs.push(src.clone());
            let state_name = crate::states::state_name_from_file_name(file_name, &mut taken);
            if first_added.is_none() {
                first_added = Some(state_name.clone());
            }
            let state_def = coursecraft_course::StateDef {
                name: state_name,
                src: Some(src),
                ..Default::default()
            };
            if let Ok(state_val) = serde_json::to_value(&state_def) {
                steps.push((
                    "object.add_state".to_owned(),
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "state": state_val,
                    }),
                ));
            }
        }

        if steps.is_empty() {
            return 0;
        }

        let added_count = steps.len();
        if self.run_batch(&steps).is_none() {
            self.media.retain(|(name, _)| !stored_srcs.contains(name));
            return 0;
        }

        if self.ui.editing_state.is_none()
            && !self.selection.is_multi()
            && self.selection.slide == slide_id
            && self.selection.object.as_deref() == Some(object_id)
        {
            self.ui.preview_state = first_added;
        }

        if capped {
            self.set_status(craft_i18n::fmt(
                crate::tl!("Added {n} states (reached the {max} state limit)."),
                &[
                    ("n", &added_count.to_string()),
                    (
                        "max",
                        &coursecraft_course::MAX_STATES_PER_OBJECT.to_string(),
                    ),
                ],
            ));
        } else if added_count == 1 {
            self.set_status(crate::tl!("Added 1 state from picture."));
        } else {
            self.set_status(craft_i18n::fmt(
                crate::tl!("Added {n} states from pictures."),
                &[("n", &added_count.to_string())],
            ));
        }

        added_count
    }

    /// Import an image from raw bytes, validating with the decoder and learning natural dimensions.
    ///
    /// Stores the bytes under a sanitized, unique `src` key. If an image object is queued for replacement,
    /// it updates that object; otherwise, it arms the Image placement tool.
    pub fn import_image(&mut self, file_name: &str, bytes: &[u8]) -> Option<String> {
        let lower = file_name.to_ascii_lowercase();
        let is_svg = lower.ends_with(".svg") || lower.ends_with(".svgz");
        if is_metafile_import(file_name, bytes) {
            return self.import_metafile(file_name, bytes);
        }
        // A picture over the decode limits is scaled down to fit them instead of refused.
        let shrunk = (!is_svg)
            .then(|| {
                coursecraft_media::shrink_to_limits(bytes, &coursecraft_media::Limits::default())
            })
            .flatten();
        let bytes: &[u8] = shrunk.as_ref().map_or(bytes, |s| &s.picture.bytes);
        let (natural_width, natural_height) = if is_svg {
            let Some((width, height)) = coursecraft_media::svg_natural_size(bytes) else {
                let msg = format!("Failed to import image '{file_name}': invalid SVG");
                self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                self.ui.error_history.push(msg);
                return None;
            };
            let limits = coursecraft_media::Limits::default();
            // Check it draws at a size the limits allow; a huge natural size is fine.
            let target = coursecraft_media::fit_to_limits(
                width.round().clamp(1.0, u32::MAX as f32) as u32,
                height.round().clamp(1.0, u32::MAX as f32) as u32,
                &limits,
            );
            if let Err(e) = coursecraft_media::decode_svg(bytes, target, &limits) {
                let msg = format!("Failed to import image '{file_name}': {e}");
                self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                self.ui.error_history.push(msg);
                return None;
            }
            (width, height)
        } else {
            let decoded =
                match coursecraft_media::decode_image(bytes, &coursecraft_media::Limits::default())
                {
                    Ok(img) => img,
                    Err(e) => {
                        let msg = format!("Failed to import image '{file_name}': {e}");
                        self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                        self.ui.error_history.push(msg);
                        return None;
                    }
                };
            if (lower.ends_with(".gif") || lower.ends_with(".webp"))
                && let Err(e) = coursecraft_media::decode_animation(
                    bytes,
                    &coursecraft_media::Limits::default(),
                )
            {
                // The first frame still shows; say why the animation won't play.
                let msg =
                    format!("Animated image “{file_name}” will show only its first frame: {e}");
                self.ui.error_history.push(msg.clone());
                self.set_status(msg);
            }
            (decoded.width as f32, decoded.height as f32)
        };

        let pending_pick = self.pending_image_pick.take();
        if let Some(PendingImagePick::StateImage {
            slide: slide_id,
            object: object_id,
            state: state_name,
        }) = pending_pick
        {
            let state_exists = self
                .session
                .course
                .slide(&slide_id)
                .and_then(|s| s.object(&object_id))
                .is_some_and(|(o, _)| o.states.iter().any(|st| st.name == state_name));
            if !state_exists {
                return None;
            }
            let src = sanitize_media_src(file_name, &self.media);
            let arc_bytes: std::sync::Arc<[u8]> = bytes.into();
            self.media.push(src.clone(), arc_bytes);
            if self
                .run(
                    "object.patch_state",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "name": state_name,
                        "patch": { "src": src },
                    }),
                )
                .is_none()
            {
                self.media.retain(|(name, _)| name != &src);
                return None;
            }
            if is_svg && bytes.windows(5).any(|w| w.eq_ignore_ascii_case(b"<text")) {
                self.set_status(tl!(
                    "This SVG has text, which CourseCraft draws only as shapes. Convert text to outlines in your drawing app."
                ));
            }
            if let Some(shrunk) = shrunk.as_ref() {
                self.note_shrunk_picture(file_name, shrunk);
            }
            return Some(src);
        }
        if let Some(PendingImagePick::StateExtraImage {
            slide: slide_id,
            object: object_id,
            state: state_name,
        }) = pending_pick
        {
            let parent_frame = self
                .session
                .course
                .slide(&slide_id)
                .and_then(|s| s.object(&object_id))
                .and_then(|(o, _)| {
                    o.states
                        .iter()
                        .any(|st| st.name == state_name)
                        .then_some(o.frame)
                });
            let parent_frame = parent_frame?;
            let src = sanitize_media_src(file_name, &self.media);
            let arc_bytes: std::sync::Arc<[u8]> = bytes.into();
            self.media.push(src.clone(), arc_bytes);

            let (mut w, mut h) = (natural_width, natural_height);
            if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
                w = 120.0;
                h = 90.0;
            }
            let max_w = parent_frame.w.clamp(48.0, 240.0);
            let max_h = parent_frame.h.clamp(48.0, 240.0);
            if w > max_w || h > max_h {
                let scale = (max_w / w).min(max_h / h);
                w = (w * scale).round().max(16.0);
                h = (h * scale).round().max(16.0);
            }
            let rel_x = ((parent_frame.w - w) * 0.5).round();
            let rel_y = ((parent_frame.h - h) * 0.5).round();
            let res = self.run(
                "object.state_add_extra",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "state": state_name,
                    "extra": {
                        "name": file_name,
                        "kind": {
                            "type": "image",
                            "src": src,
                            "alt": ""
                        },
                        "frame": {
                            "x": rel_x,
                            "y": rel_y,
                            "w": w.round().max(1.0),
                            "h": h.round().max(1.0)
                        }
                    }
                }),
            );
            let Some(res) = res else {
                self.media.retain(|(name, _)| name != &src);
                return None;
            };
            if let Some(id) = res.get("id").and_then(serde_json::Value::as_str)
                && let Some(session) = self.ui.editing_state.as_mut()
                && session.slide_id == slide_id
                && session.object_id == object_id
                && session.state_name == state_name
            {
                session.selected_extra = Some(id.to_owned());
            }
            if is_svg && bytes.windows(5).any(|w| w.eq_ignore_ascii_case(b"<text")) {
                self.set_status(tl!(
                    "This SVG has text, which CourseCraft draws only as shapes. Convert text to outlines in your drawing app."
                ));
            }
            if let Some(shrunk) = shrunk.as_ref() {
                self.note_shrunk_picture(file_name, shrunk);
            }
            return Some(src);
        }

        if let Some(
            pick @ (PendingImagePick::ChoicePicture { .. }
            | PendingImagePick::FormMedia {
                kind: question_media::PickKind::Picture,
                ..
            }),
        ) = pending_pick
        {
            let natural = (natural_width, natural_height);
            return self.import_form_picture(pick, file_name, bytes, natural, shrunk.as_ref());
        }
        self.restore_form_media_pick(&pending_pick);

        if let Some(PendingImagePick::SlideCursor { slide: slide_id }) = pending_pick {
            let slide_exists = self.session.course.play_slide(&slide_id).is_some();
            if !slide_exists {
                return None;
            }
            let src = sanitize_media_src(file_name, &self.media);
            // Keep the hotspot when the same picture is re-imported.
            let (hotspot_x, hotspot_y) = self
                .session
                .course
                .play_slide(&slide_id)
                .and_then(|slide| slide.cursor.as_ref())
                .and_then(|cursor| match cursor {
                    coursecraft_course::SlideCursor::Picture {
                        src: current,
                        hotspot_x,
                        hotspot_y,
                    } if *current == src => Some((*hotspot_x, *hotspot_y)),
                    _ => None,
                })
                .unwrap_or((0, 0));
            let arc_bytes: std::sync::Arc<[u8]> = bytes.into();
            self.media.push(src.clone(), arc_bytes);
            if self
                .run(
                    "slide.update",
                    serde_json::json!({
                        "slide": slide_id,
                        "cursor": {
                            "type": "picture", "src": src,
                            "hotspot_x": hotspot_x, "hotspot_y": hotspot_y,
                        },
                    }),
                )
                .is_none()
            {
                self.media.retain(|(name, _)| name != &src);
                return None;
            }
            // Keep an open Mouse dialog in step with the imported picture:
            // its hotspot fields and preview size seed from the new
            // picture, not the previous cursor's.
            if self.ui.cursor_dialog.slide_id == slide_id {
                self.ui.cursor_dialog.hotspot_x = hotspot_x;
                self.ui.cursor_dialog.hotspot_y = hotspot_y;
                self.ui.cursor_dialog.preview_texture_size = None;
            }
            if let Some(shrunk) = shrunk.as_ref() {
                self.note_shrunk_picture(file_name, shrunk);
            }
            return Some(src);
        }

        if let Some(PendingImagePick::PlaceholderFill {
            slide: slide_id,
            placeholder,
            video: false,
        }) = pending_pick
        {
            let src = sanitize_media_src(file_name, &self.media);
            let arc_bytes: std::sync::Arc<[u8]> = bytes.into();
            self.media.push(src.clone(), arc_bytes);
            if !self.run_placeholder_fill(
                &slide_id,
                &placeholder,
                serde_json::json!({ "type": "image", "src": src.clone(), "alt": "" }),
            ) {
                self.media.retain(|(name, _)| name != &src);
                return None;
            }
            if is_svg && bytes.windows(5).any(|w| w.eq_ignore_ascii_case(b"<text")) {
                self.set_status(tl!(
                    "This SVG has text, which CourseCraft draws only as shapes. Convert text to outlines in your drawing app."
                ));
            }
            if let Some(shrunk) = shrunk.as_ref() {
                self.note_shrunk_picture(file_name, shrunk);
            }
            return Some(src);
        }

        let src = sanitize_media_src(file_name, &self.media);
        let arc_bytes: std::sync::Arc<[u8]> = bytes.into();
        self.media.push(src.clone(), arc_bytes);

        match pending_pick {
            Some(PendingImagePick::PictureFill {
                slide: slide_id,
                object: object_id,
            }) if self.selection.slide == slide_id
                && self.selection.object.as_deref() == Some(object_id.as_str()) =>
            {
                self.apply_picture_fill(&slide_id, &object_id, &src);
            }
            Some(PendingImagePick::ReplaceObject(object_id)) => {
                self.replace_picture(&object_id, &src, (natural_width, natural_height), true);
            }
            Some(PendingImagePick::ReplaceWithPicture(object_id)) => {
                self.replace_object_with_picture(&object_id, &src, (natural_width, natural_height));
            }
            Some(PendingImagePick::InsertAt(pos)) => {
                canvas::place_media_now(
                    self,
                    PlacementTool::Image {
                        src: src.clone(),
                        natural_size: (natural_width, natural_height),
                    },
                    Some(pos),
                );
            }
            Some(PendingImagePick::StateExtraReplace {
                slide: slide_id,
                object: object_id,
                state: state_name,
                extra: extra_id,
            }) => {
                if let Some(mut kind) = self
                    .session
                    .course
                    .slide(&slide_id)
                    .and_then(|s| s.object(&object_id))
                    .and_then(|(o, _)| o.states.iter().find(|st| st.name == state_name))
                    .and_then(|st| st.extras.iter().find(|e| e.id == extra_id))
                    .map(|e| e.kind.clone())
                    && let coursecraft_course::StateExtraKind::Image { src: ref mut s, .. } = kind
                {
                    *s = src.clone();
                    self.run(
                        "object.state_update_extra",
                        serde_json::json!({
                            "slide": slide_id,
                            "object": object_id,
                            "state": state_name,
                            "extra": extra_id,
                            "patch": { "kind": kind },
                        }),
                    );
                }
            }
            _ => {
                self.place_imported_media(PlacementTool::Image {
                    src: src.clone(),
                    natural_size: (natural_width, natural_height),
                });
            }
        }

        if is_svg && bytes.windows(5).any(|w| w.eq_ignore_ascii_case(b"<text")) {
            self.set_status(tl!(
                "This SVG has text, which CourseCraft draws only as shapes. Convert text to outlines in your drawing app."
            ));
        }
        if let Some(shrunk) = shrunk.as_ref() {
            self.note_shrunk_picture(file_name, shrunk);
        }

        Some(src)
    }

    /// Replace a shape, icon, or text box with a picture and report any dropped text or state formatting.
    fn replace_object_with_picture(&mut self, object_id: &str, src: &str, natural: (f32, f32)) {
        let slide_id = self.selection.slide.clone();
        let Some(res) = self.run(
            "object.replace_with_picture",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "src": src,
                "natural_w": natural.0,
                "natural_h": natural.1,
            }),
        ) else {
            return;
        };
        let lost_text = res
            .get("lost_text")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let lost_states_len = res
            .get("lost_states")
            .and_then(serde_json::Value::as_array)
            .map_or(0, Vec::len);
        if lost_text && lost_states_len > 0 {
            self.set_status(tl!(
                "Replaced with picture; text and custom state formatting could not be kept."
            ));
        } else if lost_text {
            self.set_status(tl!(
                "Replaced with picture; the object's text could not be kept."
            ));
        } else if lost_states_len > 0 {
            self.set_status(tl!(
                "Replaced with picture; custom state text or fill formatting could not be kept."
            ));
        }
    }

    /// Put an unconsumed form-media pick back: a picture import must not
    /// consume a video or audio pick, so the file the menu asked for can
    /// still arrive.
    fn restore_form_media_pick(&mut self, pending_pick: &Option<PendingImagePick>) {
        if matches!(pending_pick, Some(PendingImagePick::FormMedia { .. })) {
            self.pending_image_pick = pending_pick.clone();
        }
    }

    /// Finish an image import started from the question form: an answer's picture
    /// (`question.set_choice_picture`) or a picture object on the question slide or one of
    /// its feedback layers (`object.add`). The bytes are dropped again when the command fails.
    fn import_form_picture(
        &mut self,
        pick: PendingImagePick,
        file_name: &str,
        bytes: &[u8],
        natural: (f32, f32),
        shrunk: Option<&coursecraft_media::ShrunkPicture>,
    ) -> Option<String> {
        let src = sanitize_media_src(file_name, &self.media);
        let ran = match pick {
            PendingImagePick::ChoicePicture {
                slide: slide_id,
                choice,
            } => {
                let alt = question_media::choice_alt(&self.session.course, &slide_id, &choice);
                self.media.push(src.clone(), bytes.into());
                self.run(
                    "question.set_choice_picture",
                    serde_json::json!({
                        "slide": slide_id, "choice": choice, "src": src, "alt": alt,
                    }),
                )
                .is_some()
            }
            PendingImagePick::FormMedia {
                slide: slide_id,
                layer,
                kind: _,
            } => {
                self.media.push(src.clone(), bytes.into());
                question_media::place(
                    self,
                    &slide_id,
                    layer.as_deref(),
                    question_media::FormMediaKind::Picture { natural },
                    &src,
                )
            }
            _ => return None,
        };
        if !ran {
            self.media.retain(|(name, _)| name != &src);
            return None;
        }
        if let Some(shrunk) = shrunk {
            self.note_shrunk_picture(file_name, shrunk);
        }
        Some(src)
    }

    /// Say that an imported picture was scaled down to fit the limits.
    fn note_shrunk_picture(&mut self, file_name: &str, shrunk: &coursecraft_media::ShrunkPicture) {
        let note = craft_i18n::fmt(
            tl!(
                "“{name}” was {from_w}×{from_h} px, more than CourseCraft shows; scaled it to {to_w}×{to_h} px"
            ),
            &[
                ("name", &craft_i18n::ltr(file_name)),
                ("from_w", &shrunk.from.0.to_string()),
                ("from_h", &shrunk.from.1.to_string()),
                ("to_w", &shrunk.to.0.to_string()),
                ("to_h", &shrunk.to.1.to_string()),
            ],
        );
        self.ui.last_shrunk_note = Some(note.clone());
        self.set_status(note);
    }

    /// Make picture `src` the fill of shape or button `object_id`, keeping its
    /// picture fit when it already has a picture fill.
    fn apply_picture_fill(&mut self, slide_id: &str, object_id: &str, src: &str) {
        let mode = self
            .session
            .course
            .slide(slide_id)
            .and_then(|slide| slide.object(object_id))
            .and_then(|(obj, _)| match &obj.kind {
                coursecraft_course::ObjectKind::Shape { fill_style, .. }
                | coursecraft_course::ObjectKind::Button { fill_style, .. } => fill_style.clone(),
                _ => None,
            })
            .and_then(|style| match style {
                coursecraft_course::FillStyle::Picture { mode, .. } => Some(mode),
                _ => None,
            })
            .unwrap_or(coursecraft_course::PictureFillMode::Stretch);
        let style = coursecraft_course::FillStyle::Picture {
            src: src.to_owned(),
            mode,
            tile_scale: [1.0, 1.0],
        };
        let fill_style = serde_json::to_value(&style).unwrap_or(serde_json::Value::Null);
        self.run(
            "object.set_fill_style",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "fill_style": fill_style,
            }),
        );
    }

    /// Maximum import size allowed for a media file (512 MiB). A saved project allows
    /// 1 GiB per file, but published eLearning should stay small, and the editor's video
    /// preview reads files up to this size.
    pub const MAX_MEDIA_IMPORT_BYTES: usize = 512 * 1024 * 1024;

    /// [`Self::MAX_MEDIA_IMPORT_BYTES`] as people read it in messages.
    pub const MAX_MEDIA_IMPORT_LABEL: &'static str = "512 MiB";

    /// Import an audio file into the editor's media library and arm placement or replace selected object.
    pub fn import_audio(&mut self, file_name: &str, bytes: &[u8]) -> Option<String> {
        let src = self.import_media(MediaKind::Audio, file_name, bytes)?;
        self.ensure_audio_waveform(&src);
        Some(src)
    }

    /// Return the cached peak envelope for audio `src`. The first call starts one decode off
    /// the UI thread (never blocks); until it finishes this returns `None` and the timeline
    /// draws its placeholder. [`Editor::poll_audio_analysis`] collects the result.
    pub(crate) fn ensure_audio_waveform(&mut self, src: &str) -> Option<&[f32]> {
        self.collect_audio_analysis(src);
        if !self.audio_waveforms.contains_key(src) && !self.audio_analysis_jobs.contains_key(src) {
            match self.media.iter().find(|(name, _)| name == src) {
                Some((_, bytes)) => {
                    let rx = coursecraft_playback::spawn_audio_analysis(
                        src,
                        std::sync::Arc::clone(bytes),
                        coursecraft_playback::MAX_WAVEFORM_PEAKS,
                    );
                    self.audio_analysis_jobs.insert(src.to_owned(), rx);
                    // On wasm the result is already there.
                    self.collect_audio_analysis(src);
                }
                None => {
                    self.audio_waveforms.insert(src.to_owned(), None);
                    self.audio_durations.insert(src.to_owned(), None);
                }
            }
        }
        self.audio_waveforms.get(src).and_then(|v| v.as_deref())
    }

    /// Take the finished decode for `src`, if any, into the waveform and duration caches.
    fn collect_audio_analysis(&mut self, src: &str) {
        let Some(rx) = self.audio_analysis_jobs.get(src) else {
            return;
        };
        let analysis = match rx.try_recv() {
            Ok(analysis) => analysis,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                coursecraft_playback::AudioAnalysis::default()
            }
        };
        self.audio_analysis_jobs.remove(src);
        self.audio_waveforms.insert(src.to_owned(), analysis.peaks);
        self.audio_durations
            .insert(src.to_owned(), analysis.duration_ms);
    }

    /// Collect finished audio decodes; while any is running, check again shortly.
    pub(crate) fn poll_audio_analysis(&mut self, ctx: &egui::Context) {
        if self.audio_analysis_jobs.is_empty() {
            return;
        }
        let srcs: Vec<String> = self.audio_analysis_jobs.keys().cloned().collect();
        for src in &srcs {
            self.collect_audio_analysis(src);
        }
        if !self.audio_analysis_jobs.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// Wait for every running audio decode and collect it. Tests only.
    #[cfg(test)]
    pub(crate) fn finish_audio_analysis(&mut self) {
        let jobs: Vec<_> = self.audio_analysis_jobs.drain().collect();
        for (src, rx) in jobs {
            let analysis = rx.recv().unwrap_or_default();
            self.audio_waveforms.insert(src.clone(), analysis.peaks);
            self.audio_durations.insert(src, analysis.duration_ms);
        }
    }

    /// Import a video file into the editor's media library and arm placement or replace selected object.
    pub fn import_video(&mut self, file_name: &str, bytes: &[u8]) -> Option<String> {
        let src = self.import_media(MediaKind::Video, file_name, bytes)?;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((_, stored_bytes)) = self.media.iter().find(|(name, _)| name == &src) {
            let cache = std::sync::Arc::clone(&self.video_durations);
            let key = src.clone();
            let bytes = std::sync::Arc::clone(stored_bytes);
            std::thread::spawn(move || {
                let ms = coursecraft_playback::media_duration_ms(MediaKind::Video, &key, &bytes);
                if let Ok(mut map) = cache.lock() {
                    map.insert(key, ms);
                }
            });
        }
        Some(src)
    }

    /// Import an audio file and make it the course's background track.
    ///
    /// Only the media entry is added; the file is not placed as an object.
    pub fn import_background_audio(&mut self, file_name: &str, bytes: &[u8]) -> Option<String> {
        let src = self.store_media(MediaKind::Audio, file_name, bytes)?;
        if self
            .run(
                "course.set_background_audio",
                serde_json::json!({ "src": src }),
            )
            .is_none()
        {
            self.media.retain(|(name, _)| name != &src);
            return None;
        }
        Some(src)
    }

    /// The step that lengthens the timeline media `src` is placed on — the
    /// base slide (`slide.update`) or, when `layer_id` names one, that layer
    /// (`layer.update`) — to fit the media starting at 0, when the media is
    /// longer than that timeline, with the new duration. `None` when it
    /// already fits or the length cannot be read (the web editor, an
    /// unreadable file).
    pub(crate) fn media_fit_step(
        &self,
        slide_id: &str,
        layer_id: Option<&str>,
        kind: MediaKind,
        src: &str,
    ) -> Option<((String, Json), u32)> {
        let bytes = self.media_get(src)?;
        let ms = if kind == MediaKind::Video {
            let cached = self
                .video_durations
                .lock()
                .ok()
                .and_then(|map| map.get(src).copied());
            match cached {
                Some(v) => v?,
                None => {
                    let probed = coursecraft_playback::media_duration_ms(kind, src, bytes);
                    if let Ok(mut map) = self.video_durations.lock() {
                        map.insert(src.to_owned(), probed);
                    }
                    probed?
                }
            }
        } else {
            coursecraft_playback::media_duration_ms(kind, src, bytes)?
        };
        let slide = self.session.course.slide(slide_id)?;
        let needed = ms
            .div_ceil(100)
            .saturating_mul(100)
            .min(24 * 60 * 60 * 1000);
        let needed = u32::try_from(needed).ok()?;
        if let Some(lid) = layer_id {
            let layer = slide.layers.iter().find(|l| l.id == lid)?;
            if needed <= layer.duration_ms {
                return None;
            }
            return Some((
                (
                    "layer.update".to_owned(),
                    serde_json::json!({ "slide": slide_id, "layer": lid, "duration_ms": needed }),
                ),
                needed,
            ));
        }
        if needed <= slide.duration_ms {
            return None;
        }
        Some((
            (
                "slide.update".to_owned(),
                serde_json::json!({ "slide": slide_id, "duration_ms": needed }),
            ),
            needed,
        ))
    }

    /// Status line after a slide was lengthened to fit media.
    pub(crate) fn note_slide_fitted(&mut self, kind: MediaKind, duration_ms: u32) {
        self.note_timeline_fitted(false, kind, duration_ms);
    }

    /// Status line after the base slide (`on_layer` false) or a slide layer
    /// (`on_layer` true) was lengthened to fit media.
    pub(crate) fn note_timeline_fitted(
        &mut self,
        on_layer: bool,
        kind: MediaKind,
        duration_ms: u32,
    ) {
        let secs = duration_ms / 1000;
        let tenths = (duration_ms % 1000) / 100;
        let time = format!("{}:{:02}.{}", secs / 60, secs % 60, tenths);
        let template = match (on_layer, kind) {
            (true, MediaKind::Audio) => tl!("Layer lengthened to {time} to fit the sound"),
            (true, MediaKind::Video) => tl!("Layer lengthened to {time} to fit the video"),
            (false, MediaKind::Audio) => tl!("Slide lengthened to {time} to fit the sound"),
            (false, MediaKind::Video) => tl!("Slide lengthened to {time} to fit the video"),
        };
        self.set_status(craft_i18n::fmt(template, &[("time", time.as_str())]));
    }

    /// Size-check, sanitise and store a media file, returning its `media/` name.
    fn store_media(&mut self, kind: MediaKind, file_name: &str, bytes: &[u8]) -> Option<String> {
        let label = match kind {
            MediaKind::Audio => "audio",
            MediaKind::Video => "video",
        };
        if bytes.len() > Self::MAX_MEDIA_IMPORT_BYTES {
            let msg = format!(
                "Failed to import {label} '{file_name}': file exceeds maximum allowed size of {} (was {:.1} MiB)",
                Self::MAX_MEDIA_IMPORT_LABEL,
                bytes.len() as f64 / (1024.0 * 1024.0)
            );
            self.ui.last_error = Some((msg.clone(), self.ui.current_time));
            self.ui.error_history.push(msg);
            return None;
        }

        let stored_name = match kind {
            MediaKind::Video => video_storage_name(file_name),
            MediaKind::Audio => file_name.to_owned(),
        };
        let src = sanitize_media_src(&stored_name, &self.media);
        let arc_bytes: std::sync::Arc<[u8]> = bytes.into();
        self.media.push(src.clone(), arc_bytes);
        Some(src)
    }

    fn import_media(&mut self, kind: MediaKind, file_name: &str, bytes: &[u8]) -> Option<String> {
        let label = match kind {
            MediaKind::Audio => "audio",
            MediaKind::Video => "video",
        };
        let src = self.store_media(kind, file_name, bytes)?;

        if kind == MediaKind::Video
            && matches!(
                self.pending_image_pick,
                Some(PendingImagePick::PlaceholderFill { video: true, .. })
            )
            && let Some(PendingImagePick::PlaceholderFill {
                slide: slide_id,
                placeholder,
                ..
            }) = self.pending_image_pick.take()
        {
            if !self.run_placeholder_fill(
                &slide_id,
                &placeholder,
                serde_json::json!({
                    "type": label,
                    "src": src.clone(),
                    "autoplay": false,
                }),
            ) {
                self.media.retain(|(name, _)| name != &src);
                return None;
            }
            return Some(src);
        }
        if matches!(
            self.pending_image_pick,
            Some(PendingImagePick::FormMedia {
                kind: question_media::PickKind::Audio,
                ..
            })
        ) && kind == MediaKind::Audio
            && let Some(PendingImagePick::FormMedia {
                slide: slide_id,
                layer,
                kind: _,
            }) = self.pending_image_pick.take()
        {
            if !question_media::place(
                self,
                &slide_id,
                layer.as_deref(),
                question_media::FormMediaKind::Audio,
                &src,
            ) {
                self.media.retain(|(name, _)| name != &src);
                return None;
            }
            return Some(src);
        }
        if matches!(
            self.pending_image_pick,
            Some(PendingImagePick::FormMedia {
                kind: question_media::PickKind::Video,
                ..
            })
        ) && kind == MediaKind::Video
            && let Some(PendingImagePick::FormMedia {
                slide: slide_id,
                layer,
                kind: _,
            }) = self.pending_image_pick.take()
        {
            if !question_media::place(
                self,
                &slide_id,
                layer.as_deref(),
                question_media::FormMediaKind::Video,
                &src,
            ) {
                self.media.retain(|(name, _)| name != &src);
                return None;
            }
            return Some(src);
        }
        if matches!(
            self.pending_image_pick,
            Some(PendingImagePick::ReplaceObject(_))
        ) && let Some(PendingImagePick::ReplaceObject(object_id)) =
            self.pending_image_pick.take()
        {
            let kind_json = self
                .session
                .course
                .slide(&self.selection.slide)
                .and_then(|s| s.object(&object_id))
                .filter(|(o, _)| {
                    matches!(
                        (&o.kind, kind),
                        (
                            coursecraft_course::ObjectKind::Audio { .. },
                            MediaKind::Audio
                        ) | (
                            coursecraft_course::ObjectKind::Video { .. },
                            MediaKind::Video
                        )
                    )
                })
                .map(|(o, _)| {
                    crate::properties::patch_object_kind(&o.kind, |map| {
                        // The words belong to the old file.
                        map.remove("narration");
                        map.insert("src".into(), serde_json::json!(src));
                    })
                })
                .unwrap_or_else(|| {
                    serde_json::json!({
                        "type": label,
                        "src": src,
                        "autoplay": false,
                    })
                });

            // Cue points stay with the replaced file; pass the new
            // file's length when it is known so the engine can say how
            // many of them fall past its end.
            let mut replace_params = serde_json::json!({
                "slide": self.selection.slide,
                "object": object_id,
                "kind": kind_json,
            });
            if let Some(file_ms) =
                crate::timeline::cuts::probed_file_ms(self, kind == MediaKind::Video, &src)
                    .filter(|ms| *ms <= coursecraft_course::MAX_TRIM_MS)
                && let Some(map) = replace_params.as_object_mut()
            {
                map.insert("file_duration_ms".to_owned(), serde_json::json!(file_ms));
            }
            let replaced = self.run("object.update", replace_params);
            // A new file cannot keep the cuts that belonged to the old
            // one: the engine cleared them, so say so. Cue points past
            // the end of the new file are said first, in plain words.
            let cleared_cuts = replaced
                .as_ref()
                .and_then(|value| value.get("cleared_cuts"))
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            let cues_past_end = replaced
                .as_ref()
                .and_then(|value| value.get("cues_past_end"))
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            if cues_past_end == 1 {
                self.set_status(tl!(
                    "File replaced. 1 cue point is past the end of the new file; it will not play."
                ));
            } else if cues_past_end > 1 {
                self.set_status(craft_i18n::fmt(
                    crate::tl!(
                        "File replaced. {n} cue points are past the end of the new file; they will not play."
                    ),
                    &[("n", &cues_past_end.to_string())],
                ));
            } else if cleared_cuts > 0 {
                self.set_status(tl!(
                    "File replaced. Its removed parts were cleared, because they belonged to the old file."
                ));
            }
        } else {
            self.place_imported_media(match kind {
                MediaKind::Audio => PlacementTool::Audio { src: src.clone() },
                MediaKind::Video => PlacementTool::Video { src: src.clone() },
            });
        }

        Some(src)
    }

    /// Put a freshly imported picture, sound, video or animation on the current
    /// slide at once, selected, like Insert in other slide tools.
    ///
    /// It goes where the file was dropped (`ui.media_drop_point`, slide space)
    /// or in the middle of the slide. Each file of one drop lands 20 px down and
    /// right of the one before. Paste and the Media Library add only store the
    /// file, so they turn `place_imported_media` off and get the armed tool
    /// instead. With no slide to put it on, the tool is armed as a fallback.
    fn place_imported_media(&mut self, tool: PlacementTool) {
        let has_target = self.session.course.slide(&self.selection.slide).is_some()
            || self.session.course.master(&self.selection.slide).is_some();
        if !self.ui.place_imported_media || !has_target {
            self.ui.placement_tool = Some(tool);
            return;
        }
        self.ui.placement_tool = None;
        let at = self.ui.media_drop_point;
        let frame = canvas::place_media_now(self, tool, at);
        if at.is_some() {
            self.ui.media_drop_point = Some(frame.center() + egui::vec2(20.0, 20.0));
        }
    }

    /// Start placing files dropped on the window at screen point `pointer`.
    ///
    /// A drop on the slide lands where it was dropped; a drop elsewhere, or
    /// one with no usable pointer, lands in the middle of the slide. Call
    /// [`Editor::end_media_drop`] when the dropped files are done.
    pub fn begin_media_drop(&mut self, pointer: Option<egui::Pos2>) {
        let size = self.session.course.slide_size;
        let (slide_w, slide_h) = (size.w.max(1) as f32, size.h.max(1) as f32);
        let on_slide = self
            .ui
            .last_slide_rect
            .zip(pointer)
            .filter(|(rect, p)| {
                rect.width() > 0.0
                    && rect.height() > 0.0
                    && p.x.is_finite()
                    && p.y.is_finite()
                    && (rect.contains(*p)
                        || (self.ui.prefs.show_off_slide_objects
                            && self
                                .ui
                                .last_canvas_rect
                                .is_some_and(|canvas| canvas.contains(*p))))
            })
            .map(|(rect, p)| {
                egui::pos2(
                    (p.x - rect.min.x) / rect.width() * slide_w,
                    (p.y - rect.min.y) / rect.height() * slide_h,
                )
            });
        self.ui.media_drop_point =
            Some(on_slide.unwrap_or_else(|| egui::pos2(slide_w / 2.0, slide_h / 2.0)));
    }

    /// Finish a drop started with [`Editor::begin_media_drop`].
    pub fn end_media_drop(&mut self) {
        self.ui.media_drop_point = None;
    }

    /// Import a `.json` or `.lottie` animation and place it on the slide.
    ///
    /// The file is validated under the shared Lottie limits before its bytes are
    /// stored, so a bad file reports an error instead of becoming an object.
    pub fn import_lottie(&mut self, file_name: &str, bytes: &[u8]) -> Option<String> {
        let info = match coursecraft_render::parse_info(bytes) {
            Ok(info) => info,
            Err(error) => {
                let msg = format!("Failed to import Lottie '{file_name}': {error}");
                self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                self.ui.error_history.push(msg);
                return None;
            }
        };
        let src = sanitize_media_src(file_name, &self.media);
        let arc_bytes: std::sync::Arc<[u8]> = bytes.into();
        self.media.push(src.clone(), arc_bytes);
        self.place_imported_media(PlacementTool::Lottie {
            src: src.clone(),
            natural_size: (info.width as f32, info.height as f32),
        });
        Some(src)
    }

    /// Import a WebVTT or SRT caption file and attach it to the selected audio or video object.
    ///
    /// An SRT file is converted and stored as `<stem>.vtt`, since the model keeps WebVTT only.
    pub fn import_captions(&mut self, file_name: &str, bytes: &[u8]) -> Option<String> {
        let lower = file_name.to_ascii_lowercase();
        let is_srt = lower.ends_with(".srt");
        if !is_srt && !lower.ends_with(".vtt") {
            let msg =
                format!("Failed to import captions '{file_name}': expected a .vtt or .srt file");
            self.ui.last_error = Some((msg.clone(), self.ui.current_time));
            self.ui.error_history.push(msg);
            return None;
        }
        if bytes.len() > Self::MAX_MEDIA_IMPORT_BYTES {
            let msg = format!(
                "Failed to import captions '{file_name}': file exceeds maximum allowed size of {}",
                Self::MAX_MEDIA_IMPORT_LABEL
            );
            self.ui.last_error = Some((msg.clone(), self.ui.current_time));
            self.ui.error_history.push(msg);
            return None;
        }

        let (stored_name, arc_bytes): (String, std::sync::Arc<[u8]>) = if is_srt {
            let mut cues = match coursecraft_media::parse_srt(bytes) {
                Ok(cues) => cues,
                Err(e) => {
                    let msg = format!("Failed to import captions '{file_name}': {e}");
                    self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                    self.ui.error_history.push(msg);
                    return None;
                }
            };
            coursecraft_media::tidy_cues(&mut cues, None);
            let stem = std::path::Path::new(file_name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("captions");
            (
                format!("{stem}.vtt"),
                coursecraft_media::to_webvtt(&cues).into_bytes().into(),
            )
        } else {
            (file_name.to_owned(), bytes.into())
        };

        let path = sanitize_media_src(&stored_name, &self.media);
        self.media.push(path.clone(), arc_bytes);

        let (object_id, language) = match self.pending_image_pick.take() {
            Some(PendingImagePick::ReplaceObject(object)) => (object, None),
            Some(PendingImagePick::CaptionTrack { object, language }) => (object, Some(language)),
            other => {
                self.pending_image_pick = other;
                return Some(path);
            }
        };
        let params = captions_editor::set_captions_params(
            &self.selection.slide,
            &object_id,
            Some(&path),
            language.as_deref(),
        );
        if self.run("object.set_captions", params).is_none() {
            self.media.retain(|(name, _)| name != &path);
            return None;
        }
        Some(path)
    }

    /// Import a `.ttf`/`.otf` file as a course font.
    ///
    /// The family and style come from the file's name table, and the bytes are
    /// stored under `fonts/` before the undoable `course.add_font` command runs.
    /// Returns the media path on success.
    pub fn import_font(&mut self, file_name: &str, bytes: &[u8]) -> Option<String> {
        let info = match coursecraft_media::font_info(bytes) {
            Ok(info) => info,
            Err(e) => {
                let msg = format!("Failed to add font '{file_name}': {e}");
                self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                self.ui.error_history.push(msg);
                return None;
            }
        };
        let src = sanitize_font_src(file_name, &self.media);
        let arc_bytes: std::sync::Arc<[u8]> = bytes.into();
        self.media.push(src.clone(), arc_bytes);
        let style = match info.style {
            coursecraft_media::FontFileStyle::Regular => FontStyle::Regular,
            coursecraft_media::FontFileStyle::Bold => FontStyle::Bold,
            coursecraft_media::FontFileStyle::Italic => FontStyle::Italic,
            coursecraft_media::FontFileStyle::BoldItalic => FontStyle::BoldItalic,
        };
        let result = self.run(
            "course.add_font",
            serde_json::json!({
                "src": src,
                "family": info.family,
                "style": style,
                "weight": info.weight,
            }),
        );
        if result.is_none() {
            self.media.retain(|(name, _)| name != &src);
            return None;
        }
        Some(src)
    }

    /// Rename a font face's family, keeping its media file.
    pub fn rename_font_family(&mut self, old: &str, new: &str) -> bool {
        let Some(new) = (!new.trim().is_empty()).then(|| new.trim().to_owned()) else {
            return false;
        };
        let faces: Vec<_> = self
            .session
            .course
            .fonts
            .iter()
            .filter(|face| face.family.eq_ignore_ascii_case(old))
            .cloned()
            .collect();
        if faces.is_empty() {
            return false;
        }
        let mut steps = Vec::with_capacity(faces.len() + 1);
        steps.push((
            "course.remove_font".to_owned(),
            serde_json::json!({ "family": old }),
        ));
        for face in faces {
            steps.push((
                "course.add_font".to_owned(),
                serde_json::json!({
                    "src": face.src,
                    "family": new,
                    "style": face.style,
                    "weight": face.weight_value(),
                }),
            ));
        }
        self.run_batch(&steps).is_some()
    }

    /// Before an installed font is copied into the course: drop the other installed
    /// families no text uses, so trying fonts one after another never fills the course's
    /// font list (GitHub #35). Only families `installed` says are on this
    /// computer go, since picking one again copies it back; fonts imported from a file
    /// stay. One undo step; returns how many families were removed.
    pub fn free_unused_installed_fonts(
        &mut self,
        keep: &str,
        installed: &dyn Fn(&str) -> bool,
    ) -> usize {
        let families = self.unused_installed_font_families(keep, installed);
        if families.is_empty() {
            return 0;
        }
        let steps: Vec<(String, Json)> = families
            .iter()
            .map(|family| {
                (
                    "course.remove_font".to_owned(),
                    serde_json::json!({ "family": family }),
                )
            })
            .collect();
        if self.run_batch(&steps).is_some() {
            families.len()
        } else {
            0
        }
    }

    fn unused_installed_font_families(
        &self,
        keep: &str,
        installed: &dyn Fn(&str) -> bool,
    ) -> Vec<String> {
        let mut families: Vec<String> = Vec::new();
        for face in &self.session.course.fonts {
            let family = face.family.trim();
            if family.eq_ignore_ascii_case(keep.trim())
                || families.iter().any(|f| f.eq_ignore_ascii_case(family))
            {
                continue;
            }
            families.push(family.to_owned());
        }
        // "Inter" and "Open Sans" are also the default font's names: never removed here.
        families.retain(|family| {
            installed(family)
                && !family.eq_ignore_ascii_case("Inter")
                && !family.eq_ignore_ascii_case("Open Sans")
                && !(self.ui.theme_dialog.fonts_open
                    && (family.eq_ignore_ascii_case(&self.ui.theme_dialog.fonts_heading)
                        || family.eq_ignore_ascii_case(&self.ui.theme_dialog.fonts_body)))
                && !self.font_family_in_use(family)
        });
        families
    }

    /// Embed installed faces and apply the chosen text style in the same engine batch.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn apply_installed_font_weight(
        &mut self,
        index: &coursecraft_media::system_fonts::SystemFontIndex,
        family: &str,
        weight: u16,
        mut formatting: Vec<(String, Json)>,
    ) {
        let Some(found) = index.find_family(family) else {
            return;
        };
        let unused =
            self.unused_installed_font_families(family, &|name| index.find_family(name).is_some());
        let retained = self
            .session
            .course
            .fonts
            .iter()
            .filter(|face| {
                !unused
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(&face.family))
            })
            .count();
        let capacity = coursecraft_course::MAX_FONT_FACES.saturating_sub(retained);
        let mut steps: Vec<_> = unused
            .iter()
            .map(|family| {
                (
                    "course.remove_font".to_owned(),
                    serde_json::json!({ "family": family }),
                )
            })
            .collect();
        let mut faces = found.faces_by_priority();
        if weight != 0 {
            // Reserve room for the selected weight even when the course is nearly full.
            faces.sort_by_key(|face| face.weight != weight);
        }
        let mut registered: std::collections::HashSet<_> = self
            .session
            .course
            .fonts
            .iter()
            .filter(|face| face.family.eq_ignore_ascii_case(family))
            .map(|face| (face.weight_value(), face.style.is_italic()))
            .collect();
        let original_media_len = self.media.len();
        for face in faces {
            if self.media.len() - original_media_len == capacity {
                break;
            }
            if registered.contains(&(face.weight, face.italic)) {
                continue;
            }
            let Some(bytes) = index.load_face_bytes(face) else {
                continue;
            };
            // Never save a font file above MAX_FONT_BYTES into a course.
            // For a large collection, extract the single chosen face and keep
            // it only when that standalone face fits within MAX_FONT_BYTES.
            let (course_bytes, extracted_single): (std::sync::Arc<[u8]>, bool) = if bytes.len()
                > coursecraft_media::MAX_FONT_BYTES
            {
                let Ok(single) = coursecraft_media::extract_single_face(&bytes, face.face_index)
                else {
                    continue;
                };
                if single.len() > coursecraft_media::MAX_FONT_BYTES {
                    continue;
                }
                (single.into(), true)
            } else {
                (bytes, false)
            };
            let info_index = if extracted_single { 0 } else { face.face_index };
            let Ok(info) = coursecraft_media::font_info_at(&course_bytes, info_index) else {
                continue;
            };
            if info.weight != face.weight || info.style != face.style {
                continue;
            }
            let raw_name = face
                .path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("font.ttf");
            let file_name_owned: String;
            let file_name = if extracted_single {
                let ext = if course_bytes.starts_with(b"OTTO") {
                    "otf"
                } else {
                    "ttf"
                };
                let stem = raw_name.rsplit_once('.').map_or(raw_name, |(s, _)| s);
                file_name_owned = format!("{stem}.{ext}");
                &file_name_owned
            } else {
                raw_name
            };
            let src = sanitize_font_src(file_name, &self.media);
            let style = match face.style {
                coursecraft_media::FontFileStyle::Regular => FontStyle::Regular,
                coursecraft_media::FontFileStyle::Bold => FontStyle::Bold,
                coursecraft_media::FontFileStyle::Italic => FontStyle::Italic,
                coursecraft_media::FontFileStyle::BoldItalic => FontStyle::BoldItalic,
            };
            steps.push((
                "course.add_font".to_owned(),
                serde_json::json!({ "src": src, "family": family, "style": style, "weight": face.weight }),
            ));
            self.media.push(src, course_bytes);
            registered.insert((face.weight, face.italic));
        }
        let weight_ok = if weight == 0 {
            !registered.is_empty()
        } else {
            registered.iter().any(|(w, _)| *w == weight)
        };
        if !weight_ok {
            self.media.truncate(original_media_len);
            self.set_status(tl!(
                "The selected font weight could not be added to the course"
            ));
            return;
        }
        let flushed_inline = formatting.first().is_some_and(|(cmd, params)| {
            self.ui.inline_edit.as_ref().is_some_and(|edit| {
                let text = match cmd.as_str() {
                    "text.set" => &params["text"],
                    "object.patch_state" => &params["patch"]["text"],
                    _ => return false,
                };
                params["slide"].as_str() == Some(&edit.slide)
                    && params["object"].as_str() == Some(&edit.object)
                    && text.as_str() == Some(&edit.buffer)
            })
        });
        steps.append(&mut formatting);
        if !steps.is_empty() && self.run_batch(&steps).is_none() {
            self.media.truncate(original_media_len);
            return;
        }
        if flushed_inline && let Some(edit) = self.ui.inline_edit.as_mut() {
            edit.original = edit.buffer.clone();
        }
        if found.embedding_restricted {
            self.set_status(RESTRICTED_FONT_NOTE);
        }
    }

    /// Remove every face of `family`. The caller confirms first when text uses it.
    pub fn remove_font_family(&mut self, family: &str) -> bool {
        self.run(
            "course.remove_font",
            serde_json::json!({ "family": family }),
        )
        .is_some()
    }

    /// Whether any text (including master, template and feedback layout
    /// text) names `family`.
    #[must_use]
    pub fn font_family_in_use(&self, family: &str) -> bool {
        let matches = |name: &str| name.trim().eq_ignore_ascii_case(family);
        if matches(&self.session.course.theme.font) {
            return true;
        }
        if self
            .session
            .course
            .theme
            .heading_font
            .as_deref()
            .is_some_and(matches)
        {
            return true;
        }
        if self
            .session
            .course
            .player
            .caption_style
            .font
            .as_deref()
            .is_some_and(matches)
        {
            return true;
        }
        // Named text styles, question banks, states, extras, tables and markers too
        // (the same scan publish uses to embed fonts).
        if coursecraft_course::used_font_weights(&self.session.course)
            .iter()
            .any(|(name, _, _)| matches(name))
        {
            return true;
        }
        let slide_uses = |slide: &coursecraft_course::Slide| {
            slide
                .objects
                .iter()
                .any(|object| object_uses_font(object, &matches))
                || slide
                    .layers
                    .iter()
                    .any(|layer| layer.objects.iter().any(|o| object_uses_font(o, &matches)))
        };
        self.session
            .course
            .slides()
            .chain(self.session.course.masters.iter())
            .chain(self.session.course.templates.iter())
            .chain(self.session.course.feedback_layouts.iter())
            .chain(self.session.course.components.iter())
            .any(slide_uses)
    }

    /// True when the editor is showing slide masters.
    #[must_use]
    pub fn is_master_view(&self) -> bool {
        self.ui.master_view
    }

    /// True when the selected slide is a master.
    #[must_use]
    pub fn selected_is_master(&self) -> bool {
        self.session.course.master(&self.selection.slide).is_some()
    }

    /// Toggle Master View.
    pub fn toggle_master_view(&mut self) {
        if self.ui.master_view {
            self.leave_master_view();
        } else {
            self.enter_master_view();
        }
    }

    pub(crate) fn preview_navigated_state(&mut self, state_name: String) {
        if !self.ui.master_view {
            dock::request_bottom_tab(self, BottomTab::States);
            self.ui.preview_state = Some(state_name);
            self.ui.last_selected_object = self.selection.object.clone();
        }
    }

    #[must_use]
    pub(crate) fn editing_custom_state(&self) -> Option<&StateEditSession> {
        self.ui.editing_state.as_ref().filter(|s| s.is_custom())
    }

    #[must_use]
    pub(crate) fn is_editing_custom_state(&self) -> bool {
        self.editing_custom_state().is_some()
    }

    /// Enter Canvas Edit-State Mode for `state_name` on `object_id` (`slide_id`).
    pub fn enter_edit_state(&mut self, slide_id: &str, object_id: &str, state_name: &str) {
        let Some((obj, _)) = self
            .session
            .course
            .slide(slide_id)
            .and_then(|s| s.object(object_id))
        else {
            return;
        };
        if state_name != "normal" && !obj.states.iter().any(|st| st.name == state_name) {
            return;
        }
        let preview_state = if state_name == "normal" {
            (obj.initial_state != "normal").then(|| "normal".to_owned())
        } else {
            Some(state_name.to_owned())
        };
        self.selection.slide = slide_id.to_owned();
        self.selection.set_many([object_id.to_owned()]);
        self.ui.last_selected_object = Some(object_id.to_owned());
        self.ui.editing_state = Some(StateEditSession {
            slide_id: slide_id.to_owned(),
            object_id: object_id.to_owned(),
            state_name: state_name.to_owned(),
            selected_extra: None,
        });
        self.ui.preview_state = preview_state;
        self.ui.properties_tab = PropertiesTab::Object;
        self.ui.format_painter = None;
        self.ui.placement_tool = None;
        self.ui.placement_drag = None;
        self.ui.draw = None;
        self.ui.path_edit = None;
        self.ui.canvas_drag = None;
        self.ui.group_focus = None;
        self.ui.states.card_strip_focused = false;
        self.ui.states.clear_hovered_state_preview();
    }

    /// Flush any in-progress panel edits (Inspector/Notes, Question, States)
    /// without committing canvas inline text editing.
    ///
    /// All panels are diffed against the pre-flush course snapshot before any
    /// command runs so a panel that was not edited (for example `States` while
    /// editing a state's fill/text in `Inspector`) never overwrites another
    /// panel's freshly flushed edit.
    pub(crate) fn flush_panel_edits(&mut self) {
        let expected_rev = self.session.revision;
        let props = properties::collect_pending_edits(self, expected_rev);
        let question = question::collect_pending_edits(self, expected_rev);
        let form = question_form::collect_pending_edits(self, expected_rev);
        let states = states::collect_pending_edits(self, expected_rev);
        let course_settings = course_settings::collect_pending_edits(self, expected_rev);
        let theme = theme_dialog::collect_pending_edits(self, expected_rev);
        let layer = properties::layer::pending(self);
        properties::apply_pending_edits(self, props);
        question::apply_pending_edits(self, question);
        question_form::apply_pending_edits(self, form);
        states::apply_pending_edits(self, states);
        if let Some(params) = layer {
            self.run("layer.update", params);
        }
        for actions in [course_settings, theme] {
            if actions.len() > 1 {
                let steps: Vec<(String, Json)> = actions
                    .into_iter()
                    .map(|(cmd, params)| (cmd.to_owned(), params))
                    .collect();
                self.run_batch(&steps);
            } else if let Some((cmd, params)) = actions.into_iter().next() {
                self.run(cmd, params);
            }
        }
    }

    /// The commands [`Editor::flush_panel_edits`] would run now, in its order.
    /// Nothing in the editor changes.
    pub(crate) fn pending_panel_commands(&self) -> Vec<(&'static str, Json)> {
        let revision = self.session.revision;
        let mut commands = properties::collect_pending_edits(self, revision).into_commands();
        if let Some(pending) = question::collect_pending_edits(self, revision) {
            commands.extend(pending.into_commands());
        }
        if let Some(pending) = question_form::collect_pending_edits(self, revision) {
            commands.extend(pending.into_commands());
        }
        commands.extend(states::collect_pending_edits(self, revision).into_commands());
        commands.extend(properties::layer::pending(self).map(|params| ("layer.update", params)));
        commands.extend(course_settings::collect_pending_edits(self, revision));
        commands.extend(theme_dialog::collect_pending_edits(self, revision));
        commands
    }

    /// Flush any in-progress inline or panel edits into the course session.
    pub fn flush_pending_edits(&mut self) {
        self.flush_panel_edits();
        languages::store_canvas_drafts(self);
        canvas::commit_inline_edit(self);
    }

    /// True when any open modal dialog or canvas crop session holds uncommitted
    /// edits or drafts that have not been applied to the course yet.
    ///
    /// An open dialog whose fields are unchanged returns `false`. Drafts are
    /// never applied or saved on the author's behalf; the shell uses this to
    /// show the unsaved-changes prompt once before closing, quitting, or
    /// replacing the course.
    #[must_use]
    pub fn has_unsaved_dialog_edits(&self) -> bool {
        #[cfg(debug_assertions)]
        unsaved_check_counts::note_dialog_edit_check();
        let ui = &self.ui;
        let course = &self.session.course;
        let revision = self.session.revision;
        let epoch = self.course_epoch();
        self.player_window
            .as_ref()
            .is_some_and(|w| w.has_unsaved_changes(course, revision, epoch))
            || ui.chart_data.as_ref().is_some_and(|g| g.dirty)
            || ui.languages.has_unsaved_drafts(course, revision, epoch)
            || (ui.translate.open && ui.translate.has_unapplied_work())
            || (ui.captions_editor.open && ui.captions_editor.has_unsaved_changes())
            || (ui.focus_order.open && ui.focus_order.dirty)
            || (ui.audio_editor.open && ui.audio_editor.has_unsaved_changes())
            || (ui.video_editor.open && ui.video_editor.has_unsaved_changes())
            || ui
                .trigger_form
                .as_ref()
                .is_some_and(|f| f.has_unsaved_changes(course))
            || (ui.record_narration.open && ui.record_narration.has_unsaved_take())
            || (ui.record_webcam.open
                && (ui.record_webcam.recorded_mp4.is_some()
                    || ui.record_webcam.phase == record_webcam::WebcamPhase::Recording))
            || (ui.alt.open && ui.alt.rows.iter().any(|r| !r.suggestion.trim().is_empty()))
            || (ui.captions.open && ui.captions.vtt.is_some())
            || (ui.speech.open && ui.speech.mp3.is_some())
            || (ui.ai_write.insert.open && ui.ai_write.insert.has_reply)
            || (ui.ai_write.edit.open && ui.ai_write.edit.has_reply)
            || (ui.ai_write.summary.open && ui.ai_write.summary.has_reply)
            || (ui.ai_assess.quiz.open && ui.ai_assess.quiz.has_reply)
            || (ui.ai_assess.question.open && ui.ai_assess.question.draft.is_some())
            || (ui.show_outline_dialog && !ui.outline_text.trim().is_empty())
            || (ui.document.open
                && (!ui.document.text.trim().is_empty() || !ui.document.replies.is_empty()))
            || (ui.slide_size_dialog.open
                && (ui.slide_size_dialog.w != course.slide_size.w
                    || ui.slide_size_dialog.h != course.slide_size.h))
            || ui
                .timeline
                .timing_dialog
                .as_ref()
                .is_some_and(timeline_timing::TimingDialog::has_unsaved_changes)
            || ui
                .timeline
                .stagger_dialog
                .as_ref()
                .is_some_and(timeline_stagger::StaggerDialog::has_unsaved_changes)
            || ui.crop_edit.as_ref().is_some_and(|c| c.edit != c.entry)
            || ui.theme_dialog.has_unsaved_fonts(course)
            || ui.components.has_unsaved_draft(course)
            || (ui.sync_narration.open && ui.sync_narration.has_unsaved_changes())
    }

    /// Exit Canvas Edit-State Mode without clearing the selected object.
    pub fn exit_edit_state(&mut self) {
        self.flush_pending_edits();
        if self.ui.editing_state.take().is_some() {
            self.ui.canvas_drag = None;
            self.ui.inline_edit = None;
            self.ui.crop_edit = None;
            self.ui.crop_drag = None;
        }
    }

    /// Enter Master View, remembering the slide to return to.
    pub fn enter_master_view(&mut self) {
        if self.ui.master_view {
            return;
        }
        self.flush_pending_edits();
        self.exit_edit_state();
        self.ui.master_view = true;
        // The Course map shows play slides: it cannot stay open here.
        self.ui.story_view = false;
        self.ui.master_view_return_slide = Some(self.selection.slide.clone());
        self.ui.properties_tab = PropertiesTab::Slide;
        dock::request_bottom_tab(self, BottomTab::Timeline);
        self.ui.placement_tool = None;
        self.ui.placement_drag = None;
        if self
            .ui
            .format_painter
            .as_ref()
            .is_some_and(|p| p.kind == format_painter::PainterKind::Format)
        {
            self.ui.format_painter = None;
        }
        self.ui.canvas_drag = None;
        self.ui.inline_edit = None;
        self.ui.crop_edit = None;
        self.ui.crop_drag = None;
        self.ui.group_focus = None;
        self.ui.master_rename = None;
        let first = self
            .session
            .course
            .masters
            .first()
            .map(|master| master.id.clone())
            .unwrap_or_default();
        self.selection.slide = first;
        self.selection.layer = None;
        self.selection.clear_objects();
    }

    /// Leave Master View and return to the slide that was selected before.
    pub fn leave_master_view(&mut self) {
        if !self.ui.master_view {
            return;
        }
        self.flush_pending_edits();
        self.ui.master_view = false;
        self.ui.feedback_layouts_view = false;
        self.ui.pending_apply_feedback = None;
        self.ui.components.editing = None;
        let remembered = self.ui.master_view_return_slide.take();
        let target = remembered
            .filter(|id| self.session.course.play_slide(id).is_some())
            .or_else(|| self.session.course.slides().next().map(|s| s.id.clone()))
            .unwrap_or_default();
        self.selection.slide = target;
        self.selection.layer = None;
        self.selection.clear_objects();
        self.ui.master_rename = None;
    }

    /// Create a master and select it. Used by the empty state and `+ New master`.
    pub fn create_master(&mut self) {
        if let Some(result) = self.run("master.add", serde_json::json!({}))
            && let Some(id) = result.get("id").and_then(Json::as_str)
        {
            self.ui.master_view = true;
            self.ui.feedback_layouts_view = false;
            self.ui.pending_apply_feedback = None;
            self.ui.story_view = false;
            self.selection.slide = id.to_owned();
            self.selection.layer = None;
            self.selection.clear_objects();
            self.ui.properties_tab = PropertiesTab::Slide;
            dock::request_bottom_tab(self, BottomTab::Timeline);
        }
    }

    /// Select the authored owner of a preview "Why?" trigger link: a slide, or the master
    /// whose trigger `for_play` copied into the slide (Master view), with the Triggers panel
    /// in front and scrolled to the trigger, which is selected.
    pub(crate) fn open_trigger_link(&mut self, link: &preview_why::TriggerLink) {
        let played_slide = link.slide_id.clone();
        let link = preview_why::authored_trigger_link(&self.session.course, link);
        if self.session.course.slide(&link.slide_id).is_none() {
            return;
        }
        let owner_is_master = self.session.course.master(&link.slide_id).is_some();
        self.selection.also_slides.clear();
        self.selection.slide = link.slide_id.clone();
        self.selection.layer = link.layer_id.clone();
        self.selection.object = link
            .object_id
            .clone()
            .or_else(|| preview_why::trigger_event_object(&self.session.course, &link));
        self.selection.also.clear();
        self.selection.repair(&self.session.course);
        self.ui.story_view = false;
        self.ui.editing_state = None;
        self.ui.feedback_layouts_view = false;
        self.ui.pending_apply_feedback = None;
        if owner_is_master {
            self.ui.master_view = true;
            self.ui.master_view_return_slide = Some(played_slide);
            self.ui.properties_tab = PropertiesTab::Slide;
        } else {
            self.ui.master_view = false;
            self.ui.master_view_return_slide = None;
        }
        crate::dock::request_bottom_tab(self, crate::BottomTab::Triggers);
        all_triggers::reveal_row(
            self,
            &link.slide_id,
            link.layer_id.as_deref(),
            link.trigger_index,
        );
    }

    /// Set the preview device viewport used when opening Preview.
    pub fn set_preview_device(&mut self, device: PreviewDevice) {
        self.ui.preview_device = device;
        if let Some(preview) = self.preview.as_mut() {
            preview.set_device(device);
        }
    }

    /// Without installed fonts (the web editor) the preview draws with the same
    /// fonts as the package, so it shows the built-in labels in English where
    /// the package would.
    fn match_published_labels(&self, preview: &mut Preview) {
        if self.system_font_provider.is_none() {
            preview.course.player.english_labels =
                coursecraft_publish::labels_need_english(&preview.course, &self.media);
        }
    }

    /// How Preview opens: full screen, sound, side panels.
    pub fn set_preview_settings(&mut self, settings: PreviewSettings) {
        self.ui.preview_settings = settings;
    }

    /// Open the in-editor course preview window starting at the selected slide.
    pub fn open_preview(&mut self) {
        let slide = if self.selection.slide.is_empty() {
            None
        } else {
            Some(self.selection.slide.clone())
        };
        self.open_preview_at(slide.as_deref());
    }

    /// Open the in-editor course preview window for the given slide, or the whole course if `None`.
    ///
    /// Bank slides live outside play order, so starting a preview at one
    /// falls back to the whole course from its start slide.
    pub fn open_preview_at(&mut self, slide: Option<&str>) {
        self.exit_edit_state();
        let slide = slide.filter(|id| self.session.course.bank_slide(id).is_none());
        let mut preview = Preview::new(&self.shown_course(), slide);
        self.match_published_labels(&mut preview);
        preview.frame.reduced_motion = self.reduced_motion;
        preview.set_initial_size(self.ui.preview_size);
        preview.set_device(self.ui.preview_device);
        preview.apply_settings(self.ui.preview_settings);
        self.ui.hover_preview.clear();
        self.preview = Some(preview);
    }

    /// Open the in-editor full-course preview starting at `slide_id`.
    ///
    /// Falls back to the whole course from its start slide if `slide_id` is empty
    /// or refers to a question bank slide.
    pub fn open_preview_from(&mut self, slide_id: &str) {
        self.exit_edit_state();
        let is_scene_slide = !slide_id.is_empty()
            && self.session.course.bank_slide(slide_id).is_none()
            && self.session.course.play_slide(slide_id).is_some();
        let mut preview = if is_scene_slide {
            Preview::new_from_slide(&self.shown_course(), slide_id)
        } else {
            Preview::new(&self.shown_course(), None)
        };
        self.match_published_labels(&mut preview);
        preview.frame.reduced_motion = self.reduced_motion;
        preview.set_initial_size(self.ui.preview_size);
        preview.set_device(self.ui.preview_device);
        preview.apply_settings(self.ui.preview_settings);
        self.ui.hover_preview.clear();
        self.preview = Some(preview);
    }

    /// Open the in-editor course preview window restricted to the given slide IDs.
    ///
    /// Bank slides are ignored; if no scene slides remain, opens the whole course.
    pub fn open_preview_subset(&mut self, slides: &[String]) {
        self.open_preview_subset_from(slides, None);
    }

    /// Like [`Editor::open_preview_subset`], but the preview starts on
    /// `start_slide` when it is among `slides` (a draw slide starts on its
    /// first drawn question); otherwise it starts at the first slide.
    pub fn open_preview_subset_from(&mut self, slides: &[String], start_slide: Option<&str>) {
        self.exit_edit_state();
        let filtered: Vec<String> = slides
            .iter()
            .filter(|id| !id.is_empty() && self.session.course.bank_slide(id).is_none())
            .cloned()
            .collect();
        let mut preview = if filtered.is_empty() {
            Preview::new(&self.shown_course(), None)
        } else {
            Preview::new_subset_from(&self.shown_course(), Some(&filtered), start_slide)
        };
        self.match_published_labels(&mut preview);
        preview.frame.reduced_motion = self.reduced_motion;
        preview.set_initial_size(self.ui.preview_size);
        preview.set_device(self.ui.preview_device);
        preview.apply_settings(self.ui.preview_settings);
        self.ui.hover_preview.clear();
        self.preview = Some(preview);
    }

    /// Open the in-editor course preview window for all currently selected slides.
    pub fn open_preview_selected(&mut self) {
        let ids = self.selection.slide_ids();
        self.open_preview_subset(&ids);
    }

    /// Open the in-editor preview restricted to the scene containing `slide_id`,
    /// starting on the scene's start slide when one is set (else its first
    /// slide). A draw-from-bank slide in the scene previews the questions it
    /// draws. Returns the scene's start slide ID, or `None` if not a scene slide.
    pub fn open_preview_scene(&mut self, slide_id: &str) -> Option<String> {
        let (scene_slides, start_slide) = {
            let scene = self
                .session
                .course
                .scenes
                .iter()
                .find(|scene| scene.slides.iter().any(|slide| slide.id == slide_id))?;
            (
                scene
                    .slides
                    .iter()
                    .map(|slide| slide.id.clone())
                    .collect::<Vec<_>>(),
                scene
                    .start_slide_id()
                    .map(ToOwned::to_owned)
                    .unwrap_or_default(),
            )
        };
        if scene_slides.is_empty() {
            return None;
        }
        let first = scene_slides.first().cloned().unwrap_or_default();
        let start = if start_slide.is_empty() {
            first.clone()
        } else {
            start_slide
        };
        self.open_preview_subset_from(&scene_slides, Some(&start));
        Some(start)
    }

    /// Show a neutral status message in the status bar.
    pub fn set_status(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.ui.report.record(&message);
        self.ui.status_message = Some((message, self.ui.current_time));
    }

    /// Every selected object id on the focused layer, in selection order.
    #[must_use]
    pub fn selected_object_ids(&self) -> Vec<String> {
        self.selection.ids()
    }

    fn reconcile_placeholder_selection(&mut self) {
        let Some(id) = self.ui.selected_placeholder.as_ref() else {
            self.ui.context_placeholder = None;
            return;
        };
        let course = &self.session.course;
        if self.selection.object.is_some()
            || self.selection.layer.is_some()
            || self.ui.master_view
            || self.ui.placeholder_slide.as_ref() != Some(&self.selection.slide)
            || !course
                .play_slide(&self.selection.slide)
                .is_some_and(|slide| {
                    !slide.place_is_filled(id)
                        && !course.question_claimed_placeholder_ids(slide).contains(id)
                        && course
                            .slide_placeholders(slide)
                            .iter()
                            .any(|o| &o.id == id && !o.editor_hidden)
                })
        {
            self.ui.selected_placeholder = None;
            self.ui.context_placeholder = None;
        }
    }

    /// Delete every selected object as one undo step.
    ///
    /// In point-edit mode, Delete removes the selected point instead, refusing
    /// to leave a path with fewer than two.
    pub fn delete_selection(&mut self) {
        self.reconcile_placeholder_selection();
        if let Some(ph) = self.ui.selected_placeholder.take() {
            self.ui.context_placeholder = None;
            self.run(
                "slide.hide_placeholder",
                serde_json::json!({"slide": self.selection.slide, "placeholder":ph}),
            );
            return;
        }
        if let Some(session) = self.editing_custom_state().cloned() {
            if let Some(extra_id) = session.selected_extra
                && self
                    .run(
                        "object.state_delete_extra",
                        serde_json::json!({
                            "slide": session.slide_id,
                            "object": session.object_id,
                            "state": session.state_name,
                            "extra": extra_id,
                        }),
                    )
                    .is_some()
                && let Some(active) = self.ui.editing_state.as_mut()
            {
                active.selected_extra = None;
            }
            return;
        }
        if let Some(region) = canvas::question_items::picked_region(self).map(str::to_owned) {
            let params = serde_json::json!({ "slide": self.selection.slide, "id": region });
            if self.run("question.remove_region", params).is_some() {
                self.ui.question.selected_item = None;
            }
            return;
        }
        if crate::canvas::delete_selected_path_point(self) {
            return;
        }
        let all_ids = self.selected_object_ids();
        if all_ids.is_empty() {
            self.set_status(tl!("Select an object to delete"));
            return;
        }
        // Locked objects are not deleted by a keystroke, whatever put them in the selection.
        let locked = |id: &String| {
            self.session
                .course
                .slide(&self.selection.slide)
                .and_then(|slide| slide.object(id))
                .is_some_and(|(object, _)| object.locked)
        };
        let ids: Vec<String> = all_ids.iter().filter(|id| !locked(id)).cloned().collect();
        if ids.is_empty() {
            self.set_status(tl!("Unlock the object to delete it"));
            return;
        }
        let slide = self.selection.slide.clone();
        // One command, so the whole selection is validated once (an interactive group's
        // members cannot be deleted one at a time).
        let result = self.run(
            "object.delete",
            serde_json::json!({ "slide": slide, "objects": ids }),
        );
        if result.is_some() {
            self.selection.clear_objects();
            self.ui.group_focus = None;
        }
    }

    /// Delete every selected slide as one undo step, refusing to leave the course empty.
    pub fn delete_selected_slides(&mut self) {
        self.flush_pending_edits();
        let valid_ids: Vec<String> = self
            .selection
            .slide_ids()
            .into_iter()
            .filter(|id| self.session.course.slide(id).is_some())
            .collect();
        if valid_ids.is_empty() {
            return;
        }
        let total = self.session.course.slides().count();
        if valid_ids.len() >= total {
            self.set_status(tl!("A course needs at least one slide"));
            return;
        }
        let steps: Vec<(String, Json)> = valid_ids
            .iter()
            .map(|id| {
                (
                    "slide.delete".to_owned(),
                    serde_json::json!({ "slide": id }),
                )
            })
            .collect();
        if steps.len() == 1 {
            self.run("slide.delete", steps[0].1.clone());
        } else {
            self.run_batch(&steps);
        }
    }

    /// Duplicate every selected object as one undo step and select the copies.
    pub fn duplicate_selection(&mut self) {
        let ids = self.selected_object_ids();
        if ids.is_empty() {
            self.set_status(tl!("Select an object to duplicate"));
            return;
        }
        let slide = self.selection.slide.clone();
        let steps = vec![(
            "object.duplicate".to_owned(),
            serde_json::json!({ "slide": slide, "objects": ids }),
        )];
        if let Some(results) = self.run_batch(&steps) {
            let copies: Vec<String> = results
                .first()
                .and_then(|value| value.get("ids"))
                .and_then(Json::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Json::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            if !copies.is_empty() {
                self.selection.set_many(copies);
                self.ui.group_focus = None;
            }
        }
    }

    /// Move the selection to the front or the back of its layer's stacking order.
    ///
    /// The selected objects keep their relative order. Like the one-step reorder, this
    /// is dispatched as `object.reorder` commands and batched into one undo step.
    pub fn reorder_selection_to(&mut self, to_front: bool) {
        let slide_id = self.selection.slide.clone();
        let Some(ids) = self.stack_ids() else {
            return;
        };
        if ids.is_empty() {
            return;
        }
        let selected_ids = self.selection.ids();
        let selected: std::collections::BTreeSet<&str> =
            selected_ids.iter().map(String::as_str).collect();
        if selected.is_empty() {
            return;
        }
        let mut unit: Vec<String> = Vec::new();
        let mut rest: Vec<String> = Vec::new();
        for id in &ids {
            if selected.contains(id.as_str()) {
                unit.push(id.clone());
            } else {
                rest.push(id.clone());
            }
        }
        if unit.is_empty() {
            return;
        }
        let target: Vec<String> = if to_front {
            rest.iter().chain(unit.iter()).cloned().collect()
        } else {
            unit.iter().chain(rest.iter()).cloned().collect()
        };
        if target == ids {
            self.set_status(if to_front {
                "Already at the front"
            } else {
                "Already at the back"
            });
            return;
        }
        self.run_reorder_steps(&slide_id, &target, &unit);
    }

    /// Apply a computed stacking order for a drag, moving only `moved` in one undo step.
    ///
    /// `target` is the full object order for the focused layer or base. It must contain
    /// exactly the ids that are currently stacked, or nothing happens.
    pub fn reorder_selection_to_order(&mut self, target: Vec<String>, moved: Vec<String>) {
        let slide_id = self.selection.slide.clone();
        let Some(current) = self.stack_ids() else {
            return;
        };
        if current.is_empty() || moved.is_empty() || target.len() != current.len() {
            return;
        }
        let current_set: std::collections::BTreeSet<&str> =
            current.iter().map(String::as_str).collect();
        let target_set: std::collections::BTreeSet<&str> =
            target.iter().map(String::as_str).collect();
        if target_set != current_set || !moved.iter().all(|id| current_set.contains(id.as_str())) {
            return;
        }
        if target == current {
            return;
        }
        self.run_reorder_steps(&slide_id, &target, &moved);
    }

    /// Ids in stacking order for the focused layer, or the base when no layer is selected.
    fn stack_ids(&self) -> Option<Vec<String>> {
        let slide = self.session.course.slide(&self.selection.slide)?;
        Some(match self.selection.layer.as_deref() {
            Some(lid) => slide
                .layer(lid)
                .map(|layer| layer.objects.iter().map(|o| o.id.clone()).collect())
                .unwrap_or_default(),
            None => slide.objects.iter().map(|o| o.id.clone()).collect(),
        })
    }

    /// Dispatch `object.reorder` for each moved id so `current` becomes `target`, as one step.
    fn run_reorder_steps(&mut self, slide_id: &str, target: &[String], moved: &[String]) {
        let Some(mut sim) = self.stack_ids() else {
            return;
        };
        let mut remaining: std::collections::BTreeSet<&str> =
            moved.iter().map(String::as_str).collect();
        let ordered_moved: Vec<&str> = target
            .iter()
            .map(String::as_str)
            .filter(|id| remaining.contains(id))
            .collect();
        let mut steps = Vec::with_capacity(ordered_moved.len());
        for id in ordered_moved {
            remaining.remove(id);
            let Some(cur_pos) = sim.iter().position(|x| x == id) else {
                continue;
            };
            sim.remove(cur_pos);
            let target_pos = target.iter().position(|x| x == id).unwrap_or(target.len());
            let next_anchor = target[target_pos + 1..]
                .iter()
                .map(String::as_str)
                .find(|after| !remaining.contains(after));
            let insert_at = next_anchor
                .and_then(|anchor| sim.iter().position(|x| x == anchor))
                .unwrap_or(sim.len());
            sim.insert(insert_at, id.to_owned());
            if cur_pos != insert_at {
                steps.push((
                    "object.reorder".to_owned(),
                    serde_json::json!({
                        "slide": slide_id,
                        "object": id,
                        "index": insert_at,
                    }),
                ));
            }
        }
        match steps.len() {
            0 => {}
            1 => {
                if let Some((cmd, params)) = steps.into_iter().next() {
                    self.run(&cmd, params);
                }
            }
            _ => {
                self.run_batch(&steps);
            }
        }
    }

    /// Move the selection forward (`delta > 0`) or backward, keeping relative order.
    pub fn reorder_selection(&mut self, delta: isize) {
        let slide_id = self.selection.slide.clone();
        let Some(slide) = self.session.course.slide(&slide_id) else {
            return;
        };
        let ids: Vec<String> = match self.selection.layer.as_deref() {
            Some(lid) => slide
                .layer(lid)
                .map(|layer| layer.objects.iter().map(|o| o.id.clone()).collect())
                .unwrap_or_default(),
            None => slide.objects.iter().map(|o| o.id.clone()).collect(),
        };
        if ids.is_empty() {
            return;
        }
        let selected_ids = self.selection.ids();
        let selected: std::collections::BTreeSet<&str> =
            selected_ids.iter().map(String::as_str).collect();
        if selected.is_empty() {
            return;
        }
        let mut order: Vec<Option<String>> = ids.iter().cloned().map(Some).collect();
        let is_selected = |order: &[Option<String>], index: usize| {
            order
                .get(index)
                .and_then(Option::as_deref)
                .is_some_and(|id| selected.contains(id))
        };
        if delta > 0 {
            for i in (0..order.len().saturating_sub(1)).rev() {
                if is_selected(&order, i) && !is_selected(&order, i + 1) {
                    order.swap(i, i + 1);
                }
            }
        } else if delta < 0 {
            for i in 1..order.len() {
                if is_selected(&order, i) && !is_selected(&order, i - 1) {
                    order.swap(i, i - 1);
                }
            }
        }
        let target: Vec<String> = order.into_iter().flatten().collect();
        if target == ids {
            self.set_status(if delta > 0 {
                "Already at the front"
            } else {
                "Already at the back"
            });
            return;
        }
        let steps: Vec<(String, Json)> = target
            .iter()
            .enumerate()
            .map(|(index, id)| {
                (
                    "object.reorder".to_owned(),
                    serde_json::json!({
                        "slide": slide_id,
                        "object": id,
                        "index": index,
                    }),
                )
            })
            .collect();
        self.run_batch(&steps);
    }

    /// Select `id` together with every member of its group.
    pub fn select_object_group(&mut self, id: &str) {
        let members = self.selection.group_members(&self.session.course, id);
        self.selection.set_many(members);
        self.ui.group_focus = None;
    }

    /// Add or remove `id`'s whole group, preserving selection click order.
    pub fn toggle_object_group(&mut self, id: &str) {
        let members = self.selection.group_members(&self.session.course, id);
        if members.len() <= 1 {
            self.selection.toggle(id);
            return;
        }
        if members.iter().all(|member| self.selection.contains(member)) {
            for member in &members {
                self.selection.toggle(member);
            }
            self.ui.group_focus = None;
            return;
        }
        let mut ids = self.selection.ids();
        for member in members {
            if !ids.contains(&member) {
                ids.push(member);
            }
        }
        self.selection.set_many(ids);
        self.ui.group_focus = None;
    }

    /// Grow the current selection to whole groups.
    pub fn expand_selection_groups(&mut self) {
        self.selection.expand_groups(&self.session.course);
    }

    /// True when the selection is exactly one complete group.
    #[must_use]
    pub fn selection_is_one_group(&self) -> bool {
        self.selection.is_one_group(&self.session.course)
    }

    /// Group id when a single whole group is selected and not focused on one child.
    #[must_use]
    pub fn selected_group_for_animation(&self) -> Option<String> {
        if self.ui.group_focus.is_some() {
            return None;
        }
        self.selection.selected_group_id(&self.session.course)
    }

    /// Select every object on the focused layer.
    pub fn select_all_objects(&mut self) {
        let Some(slide) = self.session.course.slide(&self.selection.slide) else {
            return;
        };
        // Locked and hidden objects cannot be picked on the canvas, so Select All
        // skips them too: a following move or delete must not reach them.
        let pickable = |o: &coursecraft_course::Object| !o.locked && !o.editor_hidden;
        let ids: Vec<String> = match self.selection.layer.as_deref() {
            Some(lid) => slide
                .layer(lid)
                .map(|layer| {
                    layer
                        .objects
                        .iter()
                        .filter(|o| pickable(o))
                        .map(|o| o.id.clone())
                        .collect()
                })
                .unwrap_or_default(),
            None => slide
                .objects
                .iter()
                .filter(|o| pickable(o))
                .map(|o| o.id.clone())
                .collect(),
        };
        self.selection.set_many(ids);
    }

    /// The scale `Fit` shows now, from the slide drawn last frame.
    pub(crate) fn fit_scale(&self) -> Option<f32> {
        let rect = self.ui.last_slide_rect?;
        let width = self.session.course.slide_size.w as f32;
        (width > 0.0 && rect.width().is_finite()).then(|| rect.width() / width)
    }

    /// Current effective slide zoom percentage (rounded integer), using `fit_scale()` when `ZoomLevel::Fit`.
    pub(crate) fn effective_zoom_percent(&self) -> i32 {
        let scale = self
            .ui
            .zoom
            .fixed_scale()
            .or_else(|| self.fit_scale())
            .unwrap_or(1.0);
        (scale * 100.0).round() as i32
    }

    /// The zoom level one step in (Zoom in button, Ctrl+=).
    #[must_use]
    pub fn zoom_in_level(&self) -> ZoomLevel {
        self.ui.zoom.zoom_in_at(self.fit_scale())
    }

    /// The zoom level one step out (Zoom out button, Ctrl+-).
    #[must_use]
    pub fn zoom_out_level(&self) -> ZoomLevel {
        self.ui.zoom.zoom_out_at(self.fit_scale())
    }

    /// Zoom one step in.
    pub fn zoom_in(&mut self) {
        self.ui.zoom = self.zoom_in_level();
    }

    /// Zoom one step out.
    pub fn zoom_out(&mut self) {
        self.ui.zoom = self.zoom_out_level();
    }

    /// Keep the selected table cell inside the selected table after a command
    /// changed it (a deleted row or column can strand the old index).
    fn clamp_table_cell_selection(&mut self) {
        let Some(object_id) = self.selection.object.clone() else {
            return;
        };
        let Some(slide) = self.session.course.slide(&self.selection.slide) else {
            return;
        };
        let Some((object, _)) = slide.object(&object_id) else {
            self.ui.set_table_cell(None);
            return;
        };
        let coursecraft_course::ObjectKind::Table { columns, rows, .. } = &object.kind else {
            return;
        };
        if rows.is_empty() || columns.is_empty() {
            self.ui.set_table_cell(None);
            return;
        }
        let last = (rows.len() - 1, columns.len() - 1);
        let clamp = |cell: (usize, usize)| (cell.0.min(last.0), cell.1.min(last.1));
        if let Some(cell) = self.ui.table_cell {
            self.ui.table_cell = Some(clamp(cell));
        }
        if let Some(focus) = self.ui.table_cell_focus {
            self.ui.table_cell_focus = Some(clamp(focus));
        }
    }

    /// Apply theme values to the whole course (`theme.apply`), and say how many
    /// places changed.
    pub fn apply_theme(&mut self, params: Json) {
        self.ui.hover_preview.clear();
        let Some(report) = self.run("theme.apply", params) else {
            return;
        };
        let places: u64 = ["changed", "fonts", "contrast_fixes"]
            .iter()
            .filter_map(|key| report.get(*key).and_then(Json::as_u64))
            .sum();
        if places > 0 {
            self.set_status(i18n::trn_count(
                usize::try_from(places).unwrap_or(usize::MAX),
                "Theme applied: {n} place changed",
                "Theme applied: {n} places changed",
            ));
        }
    }

    /// Single place that calls `session.execute`.
    ///
    /// On `Err` it stores the error message in `ui.last_error` and returns `None`.
    /// Nothing else in the crate calls `execute` on the live session (autosave runs
    /// pending drafts on a scratch one).
    pub fn run(&mut self, id: &str, params: Json) -> Option<Json> {
        if self.ui.fresh_placeholder.is_some() {
            let steps = vec![(id.to_owned(), params.clone())];
            canvas::discard_blank_fresh_before_commands(self, &steps);
        }
        self.ui.drag_preview.clear();
        #[cfg(test)]
        let before_for_log = std::env::var("CC_FAILED_LOG")
            .ok()
            .map(|_| self.session.course.clone());
        let rev_before = self.session.revision;
        let slide_before = self.selection.slide.clone();
        match self.session.execute(id, &params) {
            Ok(v) => {
                #[cfg(test)]
                if let Some(before) = before_for_log
                    && before == self.session.course
                    && !matches!(id, "edit.undo" | "edit.redo")
                    && registry().iter().any(|cmd| cmd.id == id && cmd.mutates)
                {
                    log_failed_for_test(id, &params, "NO CHANGE");
                }
                self.ui.pending_undo_redo = matches!(id, "edit.undo" | "edit.redo");
                self.select_created(id, &v);
                self.clamp_table_cell_selection();
                if self.session.revision != rev_before
                    && !self.ui.story_view
                    && !self.ui.master_view
                    && self.selection.slide == slide_before
                    && !matches!(id, "edit.undo" | "edit.redo")
                    && self.ribbon_shown()
                    && !self.ui.doc_tabs.open.contains(&slide_before)
                {
                    doc_tabs::pin(self, &slide_before);
                }
                self.note_removed_triggers(&v);
                if id == "template.save" {
                    self.set_status(crate::tl!("Slide saved as a template"));
                }
                Some(v)
            }
            Err(e) => {
                let msg = e.to_string();
                log_failed_for_test(id, &params, &msg);
                self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                self.ui.error_history.push(msg);
                None
            }
        }
    }

    /// Run a batch of commands atomically through `session.execute_batch`.
    ///
    /// On `Err` it stores the error message in `ui.last_error` and returns `None`.
    /// On success, selects the last created item if any.
    pub fn run_batch(&mut self, steps: &[(String, Json)]) -> Option<Vec<Json>> {
        self.run_batch_named(None, steps)
    }

    /// [`Editor::run_batch`] whose undo step is called `name` in the history.
    pub(crate) fn run_batch_named(
        &mut self,
        name: Option<&str>,
        steps: &[(String, Json)],
    ) -> Option<Vec<Json>> {
        if self.ui.fresh_placeholder.is_some() {
            canvas::discard_blank_fresh_before_commands(self, steps);
        }
        self.ui.drag_preview.clear();
        let rev_before = self.session.revision;
        let slide_before = self.selection.slide.clone();
        let result = match name {
            Some(name) => self.session.execute_batch_named(name, steps),
            None => self.session.execute_batch(steps),
        };
        match result {
            Ok(results) => {
                self.ui.pending_undo_redo = false;
                for (step, res) in steps.iter().zip(&results) {
                    self.select_created(&step.0, res);
                }
                self.clamp_table_cell_selection();
                let is_undo_redo = steps
                    .iter()
                    .any(|(cmd, _)| matches!(cmd.as_str(), "edit.undo" | "edit.redo"));
                if self.session.revision != rev_before
                    && !self.ui.story_view
                    && !self.ui.master_view
                    && self.selection.slide == slide_before
                    && !is_undo_redo
                    && self.ribbon_shown()
                    && !self.ui.doc_tabs.open.contains(&slide_before)
                {
                    doc_tabs::pin(self, &slide_before);
                }
                let removed: u64 = results
                    .iter()
                    .filter_map(|res| res.get("removed_triggers").and_then(Json::as_u64))
                    .sum();
                self.note_removed_triggers(&serde_json::json!({ "removed_triggers": removed }));
                Some(results)
            }
            Err(e) => {
                let msg = e.to_string();
                log_failed_for_test("batch", &serde_json::json!(steps), &msg);
                self.ui.last_error = Some((msg.clone(), self.ui.current_time));
                self.ui.error_history.push(msg);
                None
            }
        }
    }

    /// Tell the author when a delete also removed the triggers that used
    /// what was deleted (they come back with one Undo).
    fn note_removed_triggers(&mut self, result: &Json) {
        let removed = result
            .get("removed_triggers")
            .and_then(Json::as_u64)
            .unwrap_or(0);
        if removed > 0 {
            self.set_status(i18n::trn_count(
                usize::try_from(removed).unwrap_or(usize::MAX),
                "Deleted, with {n} trigger that used it (Undo brings it back)",
                "Deleted, with {n} triggers that used it (Undo brings them back)",
            ));
        }
    }

    /// After a creating command succeeds, select the new item named by its `{"id": …}` result.
    fn select_created(&mut self, command: &str, result: &Json) {
        if command == "object.paste" {
            let ids: Vec<String> = result
                .get("ids")
                .and_then(Json::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Json::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            if !ids.is_empty() {
                self.selection.set_many(ids);
            }
            return;
        }
        let Some(new_id) = result.get("id").and_then(Json::as_str) else {
            return;
        };
        match command {
            "slide.add"
            | "slide.duplicate"
            | "slide.paste"
            | "slide.add_from_layout"
            | "slide.add_with_layout"
            | "template.add_slide"
            | "bank.add_question"
            | "draw.insert" => {
                self.selection.slide = new_id.to_owned();
                self.selection.also_slides.clear();
                self.selection.layer = None;
                self.selection.clear_objects();
            }
            "layer.add" | "layer.duplicate" => {
                self.selection.layer = Some(new_id.to_owned());
                self.selection.clear_objects();
            }
            "object.add" | "object.duplicate" => {
                self.selection.set_many([new_id.to_owned()]);
            }
            _ => {}
        }
    }

    /// Check if the course revision changed, repairing selection and updating validation.
    pub fn check_revision(&mut self) {
        if self.session.revision != self.ui.last_seen_revision {
            self.ui.last_seen_revision = self.session.revision;
            if self
                .ui
                .publish
                .autopilot_revision
                .is_some_and(|rev| rev != self.session.revision)
            {
                publish::clear_autopilot_results(self);
            }
            let reselect_restored = std::mem::take(&mut self.ui.pending_undo_redo);
            self.selection.repair_with_prev_ex(
                &self.session.course,
                &self.ui.last_known_slides,
                reselect_restored,
            );
            if !slide_layout_matches(&self.session.course, &self.ui.last_known_slides) {
                self.ui.last_known_slides = selection::slide_layout(&self.session.course);
            }
            self.ui.pending_undo_redo = false;
            if let Some(session) = self.ui.editing_state.clone()
                && let Some(ref extra_id) = session.selected_extra
            {
                let extra_exists = self
                    .session
                    .course
                    .slide(&session.slide_id)
                    .and_then(|slide| slide.object(&session.object_id))
                    .and_then(|(obj, _)| obj.states.iter().find(|st| st.name == session.state_name))
                    .is_some_and(|st| st.extras.iter().any(|e| e.id == *extra_id));
                if !extra_exists && let Some(active) = self.ui.editing_state.as_mut() {
                    active.selected_extra = None;
                }
            }
            if self.ui.feedback_layouts_view {
                self.repair_feedback_layouts_selection();
            } else if self.ui.master_view {
                if !self.repair_component_view()
                    && self.session.course.master(&self.selection.slide).is_none()
                {
                    let first = self
                        .session
                        .course
                        .masters
                        .first()
                        .map(|master| master.id.clone())
                        .unwrap_or_default();
                    self.selection.slide = first;
                    self.selection.layer = None;
                    self.selection.clear_objects();
                }
            } else if self
                .session
                .course
                .play_slide(&self.selection.slide)
                .is_none()
            {
                let first = self
                    .session
                    .course
                    .slides()
                    .next()
                    .map(|slide| slide.id.clone())
                    .unwrap_or_default();
                self.selection.slide = first;
                self.selection.layer = None;
                self.selection.clear_objects();
            }
            if let Some(ref focused) = self.ui.group_focus
                && self
                    .session
                    .course
                    .slide(&self.selection.slide)
                    .and_then(|slide| slide.object(focused))
                    .is_none()
            {
                self.ui.group_focus = None;
            }
            self.refresh_validate_only();
            self.ui.audit_dirty = true;
            self.ui.audit_dirty_since = None;
        }
        // Leaving the slide, undo, redo or a replace makes the working crop
        // stale even when the course revision did not change (a slide change
        // does not touch the course), so check every frame, not only on a
        // revision bump.
        if self.ui.crop_edit.is_some() {
            let stale = self.ui.crop_edit.as_ref().is_some_and(|session| {
                session.revision != self.session.revision
                    || session.slide != self.selection.slide
                    || self
                        .session
                        .course
                        .slide(&session.slide)
                        .and_then(|slide| slide.object(&session.object))
                        .is_none()
            });
            if stale {
                self.cancel_crop();
            }
        }
        if let Some(session) = self.ui.editing_state.clone() {
            let state_exists = self
                .session
                .course
                .slide(&session.slide_id)
                .and_then(|slide| slide.object(&session.object_id))
                .is_some_and(|(obj, _)| {
                    session.is_normal() || obj.states.iter().any(|st| st.name == session.state_name)
                });
            let context_invalid = self.ui.story_view
                || self.preview.is_some()
                || session.slide_id != self.selection.slide
                || self.selection.is_multi()
                || self.selection.object.as_deref() != Some(session.object_id.as_str());
            if state_exists {
                if context_invalid {
                    self.exit_edit_state();
                }
            } else {
                self.ui.preview_state = None;
                self.exit_edit_state();
            }
        }
        if self
            .ui
            .slide_rename
            .as_ref()
            .is_some_and(|rename| self.session.course.slide(&rename.scene).is_none())
        {
            self.ui.slide_rename = None;
        }
        if self
            .ui
            .course_map
            .slide_rename
            .as_ref()
            .is_some_and(|rename| {
                !self.ui.story_view || self.session.course.slide(&rename.scene).is_none()
            })
        {
            self.ui.course_map.slide_rename = None;
            self.ui.course_map.slide_rename_edit_rect = None;
        }
        if self
            .ui
            .timeline
            .object_rename
            .as_ref()
            .is_some_and(|rename| {
                self.session
                    .course
                    .slide(&rename.slide)
                    .and_then(|slide| slide.object(&rename.object))
                    .is_none()
            })
        {
            self.ui.timeline.object_rename = None;
        }
    }

    /// Run course validation (schema and trigger checks) now, through the engine.
    pub(crate) fn refresh_validate_only(&mut self) {
        #[cfg(test)]
        crate::guard_counters::note_validation_run();
        // An installed font that allows embedding is copied into the package at
        // publish, so text in it does not fall back to Inter: no warning.
        self.ui.ensure_embeddable_fonts();
        let embeddable = &self.ui.embeddable_fonts_cache;
        let engine_issues = self.session.validation_issues();
        let mut errs = 0usize;
        let mut warns = 0usize;
        let mut issues = Vec::with_capacity(engine_issues.len());
        for issue in engine_issues {
            if issue
                .font
                .as_deref()
                .is_some_and(|family| embeddable.contains(&family.trim().to_lowercase()))
            {
                continue;
            }
            let severity = match issue.severity {
                coursecraft_course::Severity::Error => {
                    errs += 1;
                    "error"
                }
                coursecraft_course::Severity::Warning => {
                    warns += 1;
                    "warning"
                }
                coursecraft_course::Severity::Note => "note",
            };
            issues.push(ValidationIssueSummary {
                severity: severity.to_owned(),
                path: issue.path.clone(),
                message: issue.message.clone(),
                objects: issue.objects.clone(),
            });
        }
        for r in coursecraft_course::media_references(&self.session.course) {
            if r.src.ends_with('/') {
                continue;
            }
            if !self.media_contains(&r.src) {
                warns += 1;
                issues.push(ValidationIssueSummary {
                    severity: "warning".to_owned(),
                    path: r.place.clone(),
                    message: format!("Missing media \u{201C}{}\u{201D} in {}.", r.src, r.place),
                    objects: Vec::new(),
                });
            }
        }
        self.ui.trigger_issues_by_path = index_trigger_issues(&issues);
        self.ui.validation_errors = errs;
        self.ui.validation_warnings = warns;
        self.ui.validation_issues = issues;
    }

    /// Run the accessibility audit now, through the engine, and clear the dirty flag.
    pub(crate) fn refresh_audit_now(&mut self) {
        #[cfg(test)]
        crate::guard_counters::note_audit_run();
        if let Some(res) = self.run("course.audit", serde_json::json!({})) {
            let (findings, manual_checks) = parse_audit_result(&res);
            self.ui.audit_findings = findings;
            self.ui.audit_accepted = parse_audit_findings(&res, "accepted");
            self.ui.audit_manual_checks = manual_checks;
        }
        self.ui.audit_fixes.clear();
        self.ui.audit_safe_fix_count = 0;
        self.ui.audit_fixes_revision = None;
        self.ui.audit_dirty = false;
        self.ui.audit_dirty_since = None;
    }

    /// Recompute cached per-finding accessibility fix suggestions and the safe
    /// fix count for the current course revision.
    pub(crate) fn refresh_audit_fixes_cache(&mut self) {
        #[cfg(test)]
        crate::guard_counters::note_audit_fix_compute();
        let known_contrast = if crate::contrast_fix::has_pairs(self) {
            coursecraft_course::audit_contrast_places(&self.session.course)
        } else {
            std::collections::BTreeSet::new()
        };
        let fixes: Vec<Option<coursecraft_course::AuditFix>> = self
            .ui
            .audit_findings
            .iter()
            .map(|finding| {
                coursecraft_course::suggest_audit_fix_with_contrast(
                    &self.session.course,
                    &finding.check,
                    finding.slide.as_deref(),
                    finding.object.as_deref(),
                    &finding.objects,
                    &known_contrast,
                )
            })
            .collect();
        self.ui.audit_safe_fix_count = coursecraft_course::count_safe_audit_fixes(&fixes);
        self.ui.audit_fixes = fixes;
        self.ui.audit_fixes_revision = Some(self.session.revision);
    }

    /// Run the accessibility audit if it is dirty and either a panel that shows
    /// it is open or edits have been quiet for 300 ms.
    pub(crate) fn maybe_run_deferred_audit(&mut self, ctx: &egui::Context) {
        if !self.ui.audit_dirty {
            return;
        }
        if self.ui.show_validation_window || self.ui.publish.open {
            self.refresh_audit_now();
            return;
        }
        let now = ctx.input(|i| i.time);
        let since = *self.ui.audit_dirty_since.get_or_insert(now);
        let elapsed = now - since;
        if elapsed >= 0.3 {
            self.refresh_audit_now();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(
                (0.3 - elapsed).max(0.001),
            ));
        }
    }

    /// Run validation and the accessibility audit now, through the engine.
    pub(crate) fn refresh_validation(&mut self) {
        self.refresh_validate_only();
        self.refresh_audit_now();
    }

    /// The slides panel's contents (thumbnails, scenes).
    pub(crate) fn slides_body(&mut self, ui: &mut Ui) {
        let panel_rect = ui.available_rect_before_wrap();
        slides::show_slides_panel(self, ui, panel_rect);
    }

    /// The Properties panel's contents (Object, Animations, Slide, Course): `docked`
    /// for the dock panel, else the fixed right panel.
    pub(crate) fn inspector_body(&mut self, ui: &mut Ui, docked: bool) {
        // A child that doesn't report overflow: a wide row must not grow the
        // panel, which would push the rest of the window off screen.
        let rect = ui.available_rect_before_wrap();
        let mut content = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        content.set_clip_rect(rect.intersect(ui.clip_rect()));
        properties::show_properties_panel(self, &mut content, docked);
        if std::mem::take(&mut self.ui.properties.open_bullets) {
            bullets_dialog::open(self);
        }
        ui.allocate_rect(rect, egui::Sense::hover());
    }

    /// The canvas with its layers strip, or the Course Map.
    pub(crate) fn canvas_body(&mut self, ui: &mut Ui) {
        if self.ui.story_view {
            course_map::handle_map_keys(self, ui);
            course_map::show_course_map(self, ui);
        } else if question_form::wanted(self) {
            question_form::show(self, ui);
        } else {
            self.ui.question_form.prompt_rect = None;
            canvas::show_canvas_and_layers(self, ui);
        }
    }

    /// Whether the timeline is on screen: the active bottom tab, or a panel of its own
    /// (docked or floating) that was drawn last frame.
    #[must_use]
    pub(crate) fn timeline_visible(&self) -> bool {
        if self.ui.dock.enabled {
            self.ui.dock.rect(dock::Panel::Timeline).is_some()
        } else {
            !self.ui.dock.collapsed.bottom && self.ui.bottom_tab == BottomTab::Timeline
        }
    }

    /// Whether the triggers panel is on screen: the active bottom tab, or a panel of its own
    /// (docked or floating) that was drawn last frame.
    #[must_use]
    pub(crate) fn triggers_visible(&self) -> bool {
        if self.ui.dock.enabled {
            self.ui.dock.rect(dock::Panel::Triggers).is_some()
        } else {
            !self.ui.dock.collapsed.bottom && self.ui.bottom_tab == BottomTab::Triggers
        }
    }

    /// Whether the Slide Layers panel is on screen: its own panel when docked,
    /// or beside the Timeline when undocked (outside master view).
    #[must_use]
    pub(crate) fn layers_visible(&self) -> bool {
        if self.ui.master_view {
            return false;
        }
        if self.ui.dock.enabled {
            self.ui.dock.rect(dock::Panel::Layers).is_some()
        } else {
            !self.ui.dock.collapsed.bottom && self.ui.bottom_tab == BottomTab::Timeline
        }
    }

    /// The timeline's contents; its edits run as commands.
    pub(crate) fn timeline_body(&mut self, ui: &mut Ui) {
        let mut actions = Vec::new();
        // Docked, Slide Layers is a panel of its own beside the Timeline;
        // the fixed Timeline panel keeps it on its right.
        if self.ui.dock.enabled {
            timeline::show_timeline_content(self, ui, &mut actions);
        } else {
            timeline::show_timeline_panel(self, ui, &mut actions);
        }
        // Focus follows presses in this window: inside the body takes it, elsewhere in the
        // same window drops it. Read from this ui's own input, so a floating window's
        // coordinates are its own.
        if ui.input(|i| i.pointer.primary_pressed())
            && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
        {
            self.ui.timeline.focused = ui.max_rect().contains(pos);
        }
        for (cmd, params) in actions {
            self.run(cmd, params);
        }
    }

    /// The Slide Layers dock panel.
    pub(crate) fn layers_body(&mut self, ui: &mut Ui) {
        let mut actions = Vec::new();
        layers::show_layers_panel(self, ui, &mut actions);
        for (cmd, params) in actions {
            self.run(cmd, params);
        }
    }

    /// One bottom tab drawn as a dock panel of its own (States, Triggers,
    /// Variables, Question).
    pub(crate) fn bottom_tab_body(&mut self, ui: &mut Ui, tab: BottomTab) {
        if let Some(reason) = timeline::bottom_tab_unavailable(self, tab) {
            ui.add_space(8.0);
            ui.label(reason);
            return;
        }
        let mut actions = Vec::new();
        timeline::show_bottom_tab(self, ui, tab, &mut actions);
        for (cmd, params) in actions {
            self.run(cmd, params);
        }
    }

    /// Measure the active language's real glyph vertical extents once per
    /// `(locale, font_epoch, catalog_generation)` and adjust only the interface
    /// font families when glyphs exceed Inter's default row height.
    fn sync_ui_vertical_metrics(ctx: &egui::Context, active_code: &str) {
        if coursecraft_render::ui_fonts_pending_apply(ctx) {
            ctx.request_repaint();
            return;
        }
        let epoch = coursecraft_render::font_epoch(ctx);
        let cat_gen = i18n::catalog_generation();
        let cache_id = egui::Id::unique("coursecraft_ui_metrics_cache_key");
        let key = (active_code.to_owned(), epoch, cat_gen);
        let hit = ctx.data(|d| {
            d.get_temp::<(String, u64, u64)>(cache_id)
                .is_some_and(|prev| prev == key)
        });
        if hit {
            return;
        }
        let samples = i18n::sample_strings_for_metrics(active_code);
        let extra = coursecraft_render::measure_ui_line_height_extra(ctx, &samples);
        let changed = coursecraft_render::set_ui_line_height_extra(ctx, extra);
        // If fonts changed, wait until next pass applies them before caching the new epoch.
        if !changed {
            ctx.data_mut(|d| d.insert_temp(cache_id, key));
        }
    }

    /// Display the editor UI inside `ui` and return any shell requests.
    #[allow(clippy::cognitive_complexity)]
    pub fn show(&mut self, ui: &mut Ui) -> Vec<EditorRequest> {
        #[cfg(test)]
        crate::guard_counters::begin_frame();
        self.ui.current_time = ui.input(|i| i.time);
        self.field_had_keyboard = ui.ctx().egui_wants_keyboard_input();
        self.panel_field_focused = self.field_had_keyboard;
        // Keys a detached panel's window passed on count as this frame's input, for
        // everything below (playback Space, shortcuts).
        dock::replay_forwarded(self, ui.ctx());
        // Strings are looked up on the drawing thread in the saved language.
        let active_lang = i18n::resolve(&self.language);
        i18n::set_current(active_lang);
        let rlm_plugin_key = egui::Id::unique("coursecraft_strip_accesskit_rlm_installed");
        if !ui
            .ctx()
            .data(|d| d.get_temp::<bool>(rlm_plugin_key).unwrap_or(false))
        {
            ui.ctx().add_plugin(i18n::StripAccessKitRlmPlugin);
            ui.ctx().data_mut(|d| d.insert_temp(rlm_plugin_key, true));
        }
        let dir = i18n::direction();
        let needs_dir_apply = craft_ui::direction::HasDirection::direction(ui.ctx()) != dir
            || ui.style().right_to_left != (dir == craft_i18n::Direction::Rtl);
        if needs_dir_apply {
            craft_ui::direction::apply(ui.ctx(), dir);
        }
        let active_code = i18n::I18N.code(active_lang);
        let _ = coursecraft_render::install_ui_locale_font(ui.ctx(), active_code);
        Self::sync_ui_vertical_metrics(ui.ctx(), active_code);
        self.media_cache.begin_frame();
        // A slide full of large photos appears a picture at a time, and the window answers
        // meanwhile. A still picture of the editor shows them all.
        self.media_cache.set_decode_budget(
            (!self.media_library.thumbs.is_blocking()).then_some(PICTURE_PIXELS_PER_FRAME),
        );
        self.poll_audio_analysis(ui.ctx());
        self.sync_perf_profile(Some(ui.ctx()));
        self.check_memory_pressure();
        widgets::begin_press_guard(ui.ctx());
        widgets::set_reduced_motion(ui.ctx(), self.reduced_motion);
        // Pick mode owns the pointer and Escape before anything else sees them.
        eyedropper::process_frame_with_revision(ui.ctx(), self.session.revision);
        self.check_revision();
        // A click-filled placeholder left empty goes back to its prompt (GitHub #34).
        canvas::settle_fresh_placeholder(self);
        self.maybe_run_deferred_audit(ui.ctx());
        font_picker::publish_theme_fonts(ui.ctx(), &self.session.course.theme);
        if self.ui.last_published_theme_rev != Some(self.session.revision) {
            properties::publish_theme_colors(ui.ctx(), &self.session.course.theme);
            self.ui.last_published_theme_rev = Some(self.session.revision);
        }
        coursecraft_render::set_system_font_provider(ui.ctx(), self.system_font_provider.clone());
        coursecraft_render::install_course_fonts(
            ui.ctx(),
            &self.session.course,
            &MemoryMediaSource::from_store(&self.media),
        );
        coursecraft_render::set_text_language(ui.ctx(), self.session.course.slides_language());
        // Before Space plays the timeline and any other key acts.
        canvas::type_into_selection(self, ui);
        self.update_timeline_playback(ui);

        let mut requests = Vec::new();
        triggers::handle_focused_keys(self, ui);
        layers::handle_focused_keys(self, ui);
        self.reconcile_placeholder_selection();
        self.handle_shortcuts(ui, &mut requests);

        // The layer eyes follow the slide even while the Slide Layers panel is closed, so a
        // layer shown on one slide is not shown on the next (`N108`).
        self.ui
            .layers
            .sync(&self.session.course, &self.selection, self.session.revision);

        // Auto-switch inspector tab on selection change
        if self.selection.object != self.ui.last_selected_object {
            self.ui.preview_state = None;
            self.ui.states.clear_hovered_state_preview();
            let before = self.ui.properties_tab;
            match (&self.selection.object, &self.ui.properties_tab) {
                (Some(_), PropertiesTab::Slide) => {
                    self.ui.properties_tab = PropertiesTab::Object;
                }
                (None, PropertiesTab::Object | PropertiesTab::Animations) => {
                    self.ui.properties_tab = PropertiesTab::Slide;
                }
                _ => {}
            }
            if self.ui.properties_tab != before && !self.ui.dock.reveal_inspector_requested {
                self.ui.dock.shown_inspector = self.ui.properties_tab;
            }
            self.ui.last_selected_object = self.selection.object.clone();
        }

        self.check_revision();

        if self.selection.object.is_none() {
            self.ui.preview_state = None;
            self.ui.states.clear_hovered_state_preview();
        }
        if self.selection.is_multi()
            || (self.ui.states.hovered_state_preview.is_some()
                && self.selection.slide != self.ui.states.last_synced_selection.slide)
        {
            self.ui.states.clear_hovered_state_preview();
        }

        // F12 previews this slide, Ctrl+F12 (Cmd+F12 on macOS) previews from here,
        // and Shift+F12 previews the whole course, like the Preview menu and toolbar.
        if !self.ui.show_welcome
            && self.preview.is_none()
            && !self.ui.master_view
            && !ui.ctx().egui_wants_keyboard_input()
        {
            if ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F12)) {
                self.flush_pending_edits();
                self.open_preview_at(None);
                requests.push(EditorRequest::Preview {
                    slide: String::new(),
                });
            } else if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F12)) {
                self.flush_pending_edits();
                let slide_id = self.selection.slide.clone();
                self.open_preview_from(&slide_id);
                requests.push(EditorRequest::Preview { slide: slide_id });
            } else if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F12)) {
                self.flush_pending_edits();
                toolbar::preview_slide(self, &mut requests);
            }
        }
        let p = coursecraft_render::palette(ui.ctx());
        // Horizontal inner margin shared by the menu row, bottom panel and status bar, so their
        // content never touches the window edge (matches the side panels).
        let edge_margin = egui::Margin::symmetric(coursecraft_render::PANEL_MARGIN as i8, 0);

        if self.ui.show_welcome && self.ribbon_shown() {
            // The File page is the start page (docs/ui/ribbon.md › File).
            dialog::set_top_inset(ui.ctx(), ui.max_rect().min.y);
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(p.app))
                .show(ui, |ui| file_page::show(self, ui, &mut requests));
        } else if self.ui.show_welcome {
            // Top menu bar
            let menu_bar = Panel::top("editor_menu_bar")
                .exact_size(TOP_BAR_HEIGHT)
                .resizable(false)
                .frame(egui::Frame::NONE.fill(p.panel).inner_margin(edge_margin))
                .show_separator_line(true)
                .show(ui, |ui| {
                    menu::show_menu_bar(self, ui, &mut requests);
                });
            dialog::set_top_inset(ui.ctx(), menu_bar.response.rect.max.y);

            // Welcome screen card across the window ground
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(p.app))
                .show(ui, |ui| {
                    welcome::show_welcome_screen(self, ui, &mut requests);
                });
        }
        if self.ui.show_welcome {
            // Editor-only overlays are not drawn on the welcome screen, so close them
            // before they can keep `modal_dialog_open` or `escape_window` stuck.
            if self.ui.design_gallery.open {
                design_gallery::close(self, None);
            }
            self.ui.insert_slide_dialog.open = false;
            self.ui.command_search.close();
            theme_packs::show(self, ui.ctx(), &mut requests);
            shortcuts::show_shortcuts_dialog(self, ui.ctx());
            report::show_report_windows(self, ui.ctx(), &mut requests);
            translation::show_translation_windows(self, ui.ctx(), &mut requests);
            feedback_import::show_feedback_windows(self, ui.ctx());
            outline::show_outline_dialog(self, ui.ctx());
            document::show_document_dialog(self, ui.ctx(), &mut requests);
            publish::show_publish_dialog(self, ui.ctx(), &mut requests);
            export_dialog::show_export_dialog(self, ui.ctx(), &mut requests);
            export_dialog::show_export_review_dialog(self, ui.ctx(), &mut requests);
            ai_settings::show_ai_settings_window(self, ui.ctx(), &mut requests);
            ai_write::show_ai_write_windows(self, ui.ctx(), &mut requests);
            ai_assess::show_ai_assess_windows(self, ui.ctx(), &mut requests);
            alt_text::show_alt_text_window(self, ui.ctx(), &mut requests);
            audio_ai::show_captions_window(self, ui.ctx(), &mut requests);
            audio_ai::show_speech_window(self, ui.ctx(), &mut requests);
            narration_again::show_narration_again_window(self, ui.ctx(), &mut requests);
            translate_ai::show_translate_window(self, ui.ctx(), &mut requests);
            layers::show_layer_settings_window(self, ui.ctx());
            preferences::show_preferences_window(self, ui.ctx(), &mut requests);
            transcription::show_download_dialog(self, ui.ctx(), &mut requests);
            transcription::show_transcribe_dialog(self, ui.ctx(), &mut requests);

            self.ui.states.clear_stale_hovered_state_preview(ui.ctx());
            eyedropper::paint_overlay(ui.ctx());
            requests.append(&mut self.pending_requests);
            return requests;
        }

        // The File page covers the window until an action or Esc closes it.
        if self.ribbon_shown() && self.ui.file_page.open {
            if self.ui.design_gallery.open {
                design_gallery::close(self, None);
            }
            self.ui.insert_slide_dialog.open = false;
            self.ui.command_search.close();
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(p.app))
                .show(ui, |ui| file_page::show(self, ui, &mut requests));
            theme_packs::show(self, ui.ctx(), &mut requests);
            self.ui.states.clear_stale_hovered_state_preview(ui.ctx());
            requests.append(&mut self.pending_requests);
            return requests;
        }
        if !self.ribbon_shown() {
            self.ui.file_page.open = false;
        }

        // Record tutorial target rects only while a lesson runs.
        tutorials::begin_frame(ui.ctx(), &mut self.ui.tutorials);

        // Skip drawing the editor body while Preview is open (T3.1).
        if self.preview.is_some() {
            if self.ui.tutorials.active.is_some() {
                tutorials::set_preview_reserve(self, ui.ctx());
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(p.app))
                .show(ui, |_| {});
            let mut open = true;
            let mut trigger_link = None;
            let mut edit_slide = None;
            if let Some(ref mut preview) = self.preview {
                let source = MemoryMediaSource::from_store(&self.media);
                preview.show(ui.ctx(), &mut open, Some((&mut self.media_cache, &source)));
                if let Some(size) = preview.remembered_size() {
                    self.ui.preview_size = Some(size);
                }
                if preview.device_changed {
                    preview.device_changed = false;
                    self.ui.preview_device = preview.device;
                    requests.push(EditorRequest::SetPreviewDevice(preview.device));
                }
                if std::mem::take(&mut preview.settings_changed) {
                    self.ui.preview_settings = preview.settings;
                    requests.push(EditorRequest::SetPreviewSettings(preview.settings));
                }
                if let Some(slide_id) = preview.pending_edit_slide.take() {
                    edit_slide = Some(slide_id);
                    open = false;
                }
                requests.append(&mut preview.requests);
                trigger_link = preview.pending_trigger_link.take();
                if tutorials::is_recording(ui.ctx())
                    && let Some(rect) = preview.window_rect
                {
                    tutorials::record_preview(ui.ctx(), rect);
                }
            }
            tutorials::update_and_show(self, ui.ctx(), &mut requests);
            if let Some(link) = trigger_link {
                self.open_trigger_link(&link);
                // The preview covers the editor: close it, so the trigger is seen.
                open = false;
            }
            if !open {
                self.preview = None;
                ui.ctx().request_repaint();
            }
            if let Some(slide_id) = edit_slide {
                crate::doc_tabs::open_slide(self, &slide_id);
                self.ui.slides_scrolled_to = None;
                self.ui.slides_scroll_stalled = 0;
                self.ui.slides_scroll_gap = f32::NAN;
            }
            if let Some(text) = self.ui.pending_copy_text.take() {
                ui.ctx().copy_text(text);
            }
            self.check_revision();
            let any_popup_open = egui::Popup::is_any_open(ui.ctx());
            ui.ctx().data_mut(|d| {
                d.insert_temp(
                    egui::Id::unique("coursecraft_popup_open_prev_frame"),
                    any_popup_open,
                );
            });
            self.ui.states.clear_stale_hovered_state_preview(ui.ctx());
            widgets::end_press_guard(ui.ctx());
            requests.append(&mut self.pending_requests);
            return requests;
        }

        let ribbon_shown = self.ribbon_shown();
        // 1. Top menu bar (panel fill, hairline below); the ribbon replaces it.
        let menu_h = if ribbon_shown { 0.0 } else { TOP_BAR_HEIGHT };
        let menu_bar = Panel::top("editor_menu_bar")
            .exact_size(menu_h)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(p.panel).inner_margin(edge_margin))
            .show_separator_line(menu_h > 0.0)
            .show(ui, |ui| {
                if menu_h > 0.0 {
                    menu::show_menu_bar(self, ui, &mut requests);
                }
            });

        // 1b. The ribbon (M37, the default), or the older flat toolbar when the
        // ribbon is turned off in Preferences (unless a guided tutorial is running).
        self.ui.ribbon.rect = egui::Rect::NOTHING;
        let top_panel = if ribbon_shown {
            Panel::top("editor_ribbon")
                .exact_size(ribbon::height_for(ui.ctx(), self))
                .resizable(false)
                .frame(egui::Frame::NONE.fill(p.panel).inner_margin(edge_margin))
                .show_separator_line(true)
                .show(ui, |ui| {
                    ribbon::show(self, ui, &mut requests);
                })
        } else {
            Panel::top("editor_toolbar")
                .exact_size(toolbar::TOOLBAR_HEIGHT)
                .resizable(false)
                .frame(egui::Frame::NONE.fill(p.panel).inner_margin(edge_margin))
                .show_separator_line(true)
                .show(ui, |ui| {
                    toolbar::show_toolbar(self, ui, &mut requests);
                })
        };
        // 1c. Document tabs (Course Map, opened slides) under the ribbon.
        let doc_tabs_h = if ribbon_shown {
            Panel::top("editor_doc_tabs")
                .exact_size(doc_tabs::row_height(ui.ctx()))
                .resizable(false)
                .frame(egui::Frame::NONE.fill(p.panel).inner_margin(edge_margin))
                .show_separator_line(false)
                .show(ui, |ui| doc_tabs::show(self, ui))
                .response
                .rect
                .height()
        } else {
            0.0
        };
        let top_bottom = top_panel.response.rect.max.y + doc_tabs_h;
        let top_h = top_panel.response.rect.height() + doc_tabs_h;
        // Dialogs open below the toolbar or the ribbon.
        dialog::set_top_inset(ui.ctx(), top_bottom);

        // 2. Bottom status bar (26 px minimum; grows if active script is taller)
        let status_bar = Panel::bottom("editor_status_bar")
            .exact_size(status::status_bar_height(ui.ctx()))
            .resizable(false)
            .frame(egui::Frame::NONE.fill(p.panel).inner_margin(edge_margin))
            .show_separator_line(true)
            .show(ui, |ui| {
                status::show_status_bar(self, ui, &mut requests);
            });
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("coursecraft_screen_rect"),
                egui::Rect::from_min_max(
                    egui::pos2(0.0, 0.0),
                    egui::pos2(menu_bar.response.rect.max.x, status_bar.response.rect.max.y),
                ),
            );
        });

        if !self.ui.dock.enabled {
            panels::show_floating(self, ui.ctx());
        }
        if self.ui.dock.enabled {
            // 3–6 docked: collapsed side rails sit outside the CentralPanel so
            // DockArea never enforces minimum sizes on them; the folded bottom panel is a
            // line under the canvas, drawn by the canvas panel.
            workspaces::follow_course_map(self);
            if self.ui.dock.collapsed.bottom {
                self.ui.timeline.panel_rect = None;
                self.ui.timeline.focused = false;
            }
            let collapsed_left_rect = self
                .ui
                .dock
                .collapsed
                .left
                .then(|| dock::show_collapsed_left_rail(self, ui));
            let collapsed_right_rect = self
                .ui
                .dock
                .collapsed
                .right
                .then(|| dock::show_collapsed_right_rail(self, ui));
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(p.panel))
                .show(ui, |ui| dock::show(self, ui));
            coach::set_chrome_rects(
                ui.ctx(),
                top_panel.response.rect,
                collapsed_left_rect
                    .or_else(|| self.ui.dock.rect(dock::Panel::Slides))
                    .unwrap_or(egui::Rect::NOTHING),
                collapsed_right_rect
                    .or_else(|| self.ui.dock.inspector_rect())
                    .unwrap_or(egui::Rect::NOTHING),
            );
        } else {
            // 3. Bottom timeline panel (or one-line collapsed bar). Keep at least 200 px of canvas above it.
            // The Course Map takes this room and the slide list's.
            workspaces::follow_course_map(self);
            if self.ui.story_view {
                self.ui.timeline.panel_rect = None;
                self.ui.timeline.focused = false;
            } else if self.ui.dock.collapsed.bottom {
                dock::show_collapsed_bottom_bar(self, ui);
                self.ui.timeline.panel_rect = None;
                self.ui.timeline.focused = false;
            } else {
                let content_h = ui.ctx().content_rect().height();
                let chrome_h = menu_h + top_h + STATUS_BAR_HEIGHT;
                let max_by_canvas =
                    (content_h - chrome_h - 200.0).max(timeline::TIMELINE_PANEL_MIN_HEIGHT);
                let max_panel_h = (content_h * timeline::TIMELINE_PANEL_MAX_FRACTION)
                    .min(max_by_canvas)
                    .max(timeline::TIMELINE_PANEL_MIN_HEIGHT);
                let initial_panel_h = self
                    .ui
                    .timeline
                    .panel_height
                    .clamp(timeline::TIMELINE_PANEL_MIN_HEIGHT, max_panel_h);
                // The canvas/side panels are laid out after this panel and sit on top of the outer half
                // of the default 5px resize grab zone, leaving only ~4px inside the panel. Widen it and
                // keep the first `RESIZE_GRAB_PX` of the panel free of content so it is easy to hit.
                let old_grab = ui.style().interaction.resize_grab_radius_side;
                ui.style_mut().interaction.resize_grab_radius_side = timeline::PANEL_RESIZE_GRAB_PX;
                let timeline_panel = Panel::bottom("editor_timeline_panel")
                    .default_size(initial_panel_h)
                    .size_range(timeline::TIMELINE_PANEL_MIN_HEIGHT..=max_panel_h)
                    .resizable(true)
                    .frame(egui::Frame::NONE.fill(p.panel).inner_margin(edge_margin))
                    .show_separator_line(true)
                    .show(ui, |ui| {
                        // A resizable panel otherwise shrinks to its content; always fill the
                        // size the user picked (or the default).
                        ui.set_min_height(ui.available_height());
                        ui.add_space(timeline::PANEL_RESIZE_GRAB_PX - 2.0);
                        self.timeline_body(ui);
                    });
                ui.style_mut().interaction.resize_grab_radius_side = old_grab;
                self.ui.timeline.panel_rect = Some(timeline_panel.response.rect);
                self.ui.timeline.panel_height = timeline_panel.response.rect.height();
                if ui.input(|i| i.pointer.primary_pressed())
                    && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
                {
                    self.ui.timeline.focused = timeline_panel.response.rect.contains(pos);
                }
            }

            // 4. Left slides panel (or slim rail); mirrors to the right in RTL.
            let slides_rect = if self.ui.story_view {
                egui::Rect::NOTHING
            } else if self.ui.dock.collapsed.left {
                dock::show_collapsed_left_rail(self, ui)
            } else {
                craft_ui::direction::start_panel(ui, "editor_slides_panel")
                    .default_size(220.0)
                    .size_range(180.0..=320.0)
                    .resizable(true)
                    .frame(egui::Frame::NONE.fill(p.panel))
                    .show_separator_line(true)
                    .show(ui, |ui| self.slides_body(ui))
                    .response
                    .rect
            };

            // 5. Right Properties panel (Object, Animations, Slide, Course), or slim rail; mirrors to the left in RTL.
            let properties_rect = if self.ui.dock.collapsed.right {
                dock::show_collapsed_right_rail(self, ui)
            } else {
                craft_ui::direction::end_panel(ui, "editor_properties_panel")
                    .default_size(PROPERTIES_PANEL_WIDTH)
                    .size_range(260.0..=400.0)
                    .resizable(true)
                    .frame(egui::Frame::NONE.fill(p.panel))
                    .show_separator_line(true)
                    .show(ui, |ui| self.inspector_body(ui, false))
                    .response
                    .rect
            };
            coach::set_chrome_rects(
                ui.ctx(),
                top_panel.response.rect,
                slides_rect,
                properties_rect,
            );
            if tutorials::is_recording(ui.ctx()) {
                if !self.ui.story_view && !self.ui.dock.collapsed.left {
                    tutorials::record_panel(ui.ctx(), dock::Panel::Slides, slides_rect);
                }
                if !self.ui.dock.collapsed.right {
                    tutorials::record_panel(ui.ctx(), dock::Panel::Properties, properties_rect);
                }
            }

            // 6. Central canvas and layers strip, or the course map.
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(p.canvas))
                .show(ui, |ui| self.canvas_body(ui));
        }
        // Before the hover preview's end of pass, so a hovered design stays.
        design_gallery::show(self, ui.ctx());
        theme_packs::show(self, ui.ctx(), &mut requests);
        self.ui.hover_preview.end_pass(ui.ctx());
        self.ui.states.clear_stale_hovered_state_preview(ui.ctx());
        self.sync_drag_preview(ui.ctx());

        // Insert menu's shape gallery (search needs a real text field).
        shape_gallery::show_shape_gallery_window(self, ui.ctx());

        // Insert ▸ Interaction gallery.
        interaction_gallery::show_interaction_gallery_window(self, ui.ctx());

        // Unified Insert Slide / Insert Question dialog.
        insert_slide_dialog::show_insert_slide_dialog(self, ui.ctx());

        // Insert ▸ Web object dialog.
        web_insert::show_web_insert_window(self, ui.ctx(), &mut requests);

        // Insert ▸ Mouse dialog.
        cursor_dialog::show_cursor_window(self, ui.ctx(), &mut requests);

        // Insert ▸ Convert to Custom Question dialog.
        convert_question::show_dialog(self, ui.ctx());

        // Insert ▸ Symbol and Reference windows.
        insert_text::show_symbol_window(self, ui.ctx());
        insert_text::show_reference_window(self, ui.ctx());
        icon_ui::show_icon_window(self, ui.ctx());
        bullets_dialog::show(self, ui.ctx());

        // Delete-scene confirmation
        slides::show_scene_delete_dialog(self, ui.ctx());

        // Delete-master confirmation
        slides::show_master_delete_dialog(self, ui.ctx());
        slides::show_delete_unused_masters_dialog(self, ui.ctx());
        feedback_layouts::show_apply_dialog(self, ui.ctx());
        components_ui::show(self, ui.ctx());

        // Delete-cue confirmation (kept top-level so switching tabs never orphans modal_dialog_open)
        timeline::show_cue_delete_confirm_window(self, ui.ctx());
        timeline_timing::show_timing_dialog(self, ui.ctx());
        timeline_stagger::show_stagger_dialog(self, ui.ctx());
        timeline_menu::show_clear_cues_confirm(self, ui.ctx());
        states::show_pending_rename_modal(self, ui.ctx());
        chart_data::show_window(self, ui.ctx());

        // Trigger Editor dialog window
        triggers::show_trigger_editor_window(self, ui.ctx());
        variables::show_variables_window(self, ui.ctx());

        // Layer Settings dialog window
        layers::show_layer_settings_window(self, ui.ctx());

        // Course Info window
        course_settings::show_course_settings_window(self, ui.ctx());

        // Player window
        player_window::show_player_window(self, ui.ctx());

        // Theme colours window
        theme_dialog::show_theme_dialog_window(self, ui.ctx());
        clipboard::show_paste_special_window(self, ui.ctx());
        focus_order::show_focus_order_window(self, ui.ctx());
        text_styles_ui::show_manage_styles_window(self, ui.ctx());
        slide_size_dialog::show_slide_size_dialog(self, ui.ctx(), &mut requests);
        preferences::show_preferences_window(self, ui.ctx(), &mut requests);
        transcription::show_download_dialog(self, ui.ctx(), &mut requests);
        transcription::show_transcribe_dialog(self, ui.ctx(), &mut requests);
        version_history::show_version_history_window(self, ui.ctx(), &mut requests);
        report::show_report_windows(self, ui.ctx(), &mut requests);

        // XLIFF export language dialog and import report
        translation::show_translation_windows(self, ui.ctx(), &mut requests);

        // Feedback import: other-course warning and merge summary
        feedback_import::show_feedback_windows(self, ui.ctx());

        // Slides from Outline window
        outline::show_outline_dialog(self, ui.ctx());

        // Course from Document window
        document::show_document_dialog(self, ui.ctx(), &mut requests);

        // Find and Replace window
        find::show_find_window(self, ui.ctx());

        // Every trigger of the course
        all_triggers::show_all_triggers_window(self, ui.ctx());

        // Text colours that are hard to read
        contrast_fix::show_contrast_fix_window(self, ui.ctx());

        // Check Spelling window
        spell_check::show_spelling_window(self, ui.ctx());

        // Publish dialog
        publish::show_publish_dialog(self, ui.ctx(), &mut requests);

        // File ▸ Export ▸ Video (MP4)…
        export_dialog::show_export_dialog(self, ui.ctx(), &mut requests);
        export_dialog::show_export_review_dialog(self, ui.ctx(), &mut requests);

        // Optional AI endpoint settings
        ai_settings::show_ai_settings_window(self, ui.ctx(), &mut requests);

        // AI Write dialogs (Insert Text, Edit Text)
        ai_write::show_ai_write_windows(self, ui.ctx(), &mut requests);

        // AI Assess dialogs (Quiz, Question)
        ai_assess::show_ai_assess_windows(self, ui.ctx(), &mut requests);

        // Suggest alt text for images
        alt_text::show_alt_text_window(self, ui.ctx(), &mut requests);

        // Captions from audio and narration from text
        audio_ai::show_captions_window(self, ui.ctx(), &mut requests);
        audio_ai::show_speech_window(self, ui.ctx(), &mut requests);
        narration_again::show_narration_again_window(self, ui.ctx(), &mut requests);

        // Record narration from the microphone
        record_narration::show_record_narration_window(self, ui.ctx());

        // Record webcam video onto the current slide
        record_webcam::show_record_webcam_window(self, ui.ctx());

        // Audio Editor modal window
        audio_editor::show_audio_editor_window(self, ui.ctx());

        // Video Editor modal window
        video_editor::show_video_editor_window(self, ui.ctx());

        // Closed Captions editor modal window
        captions_editor::show_captions_editor_window(self, ui.ctx());

        // Sync to narration modal window
        sync_narration::show_sync_narration_window(self, ui.ctx());

        // Translate with AI
        translate_ai::show_translate_window(self, ui.ctx(), &mut requests);

        // First-run coach marks
        coach::show_coach_marks(self, ui);

        // Keyboard shortcuts dialog
        shortcuts::show_shortcuts_dialog(self, ui.ctx());

        // Help › About CourseCraft
        about::show_about_window(self, ui.ctx(), &mut requests);

        // Command Search overlay
        command_search::show_command_search(self, ui.ctx(), &mut requests);

        // Custom font manager
        fonts::show_fonts_window(self, ui.ctx());

        // Hyperlink window (Insert › Text › Special Text)
        ribbon::text_link::show(self, ui.ctx());

        // History window
        history::show_history_window(self, ui.ctx());

        // Media Library window
        media_library::show_media_library(self, ui.ctx());

        // Replace Picture with a picture of another shape
        replace_crop::show_replace_crop(self, ui.ctx());

        // Guided tutorials picker dialog and active lesson card (drawn after all dialogs so
        // open dialog rects are known and the card can wait or stay clear of them).
        tutorials::show_picker_dialog(self, ui.ctx(), &mut requests);
        tutorials::update_and_show(self, ui.ctx(), &mut requests);

        if self.ui.copied_triggers != self.ui.copied_triggers_synced {
            self.ui.copied_triggers_synced = self.ui.copied_triggers.clone();
            if !self.ui.copied_triggers.is_empty() {
                let clip = clipboard_files::of_triggers(self, self.ui.copied_triggers.clone());
                self.ui.copied_triggers_clip = Some(clip.clone());
                clipboard::keep(self, clip);
            }
        }

        if let Some(text) = self.ui.pending_copy_text.take() {
            ui.ctx().copy_text(text);
        }

        properties::flush_pending_color_draft_commit(self, ui.ctx());
        question::flush_stale_multi_draft(self, ui.ctx());
        self.check_revision();

        if !self.timeline_playback.slide_id().is_empty()
            && self.timeline_playback.slide_id() != self.selection.slide
        {
            self.ui.timeline.playhead_ms = 0;
            self.timeline_playback.pause_play();
            ui.ctx().request_repaint();
        }

        eyedropper::paint_overlay(ui.ctx());
        let any_popup_open = egui::Popup::is_any_open(ui.ctx());
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("coursecraft_popup_open_prev_frame"),
                any_popup_open,
            );
        });
        widgets::end_press_guard(ui.ctx());
        if !ui.input(|i| i.pointer.any_down())
            && let Some(layout) = self.layout_changed()
        {
            requests.push(EditorRequest::SaveLayout(layout));
        }
        if self.preview.is_some() {
            ui.ctx().request_repaint();
        }
        requests.append(&mut self.pending_requests);
        requests
    }
}

/// Accent-filled primary action button with white text.
///
/// The fill steps from `accent` at rest to `accent_hover` under the pointer and
/// `accent_pressed` while pressed. Keyboard focus draws the focus ring, and the pointer
/// is a hand.
pub fn primary_button(ui: &mut Ui, label: impl Into<egui::WidgetText>) -> egui::Response {
    primary_button_sized(ui, label, true, "", coursecraft_render::CONTROL_PRIMARY)
}

/// A [`primary_button`] that can be disabled; `disabled_reason` shows on hover when it is.
///
/// A disabled button keeps the same size and shape, drawn faded.
pub fn primary_button_enabled(
    ui: &mut Ui,
    label: impl Into<egui::WidgetText>,
    enabled: bool,
    disabled_reason: &str,
) -> egui::Response {
    primary_button_sized(
        ui,
        label,
        enabled,
        disabled_reason,
        coursecraft_render::CONTROL_PRIMARY,
    )
}

/// A [`primary_button_enabled`] at a given minimum height (for example `CONTROL_COMPACT`).
pub fn primary_button_sized(
    ui: &mut Ui,
    label: impl Into<egui::WidgetText>,
    enabled: bool,
    disabled_reason: &str,
    min_height: f32,
) -> egui::Response {
    let p = coursecraft_render::palette(ui.ctx());
    let galley = label.into().color(egui::Color32::WHITE).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Button,
    );
    let pad = ui.spacing().button_padding;
    let size = egui::vec2(
        galley.size().x + 2.0 * pad.x,
        (galley.size().y + 2.0 * pad.y).max(min_height),
    );
    let resp = ui
        .add_enabled_ui(enabled, |ui| {
            let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
            let text = galley.text().to_owned();
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &text));
            if ui.is_rect_visible(rect) {
                let radius = egui::CornerRadius::same(coursecraft_render::RADIUS_MD as u8);
                let hover = ui.ctx().animate_bool_with_time(
                    resp.id.with("hover"),
                    enabled && resp.hovered(),
                    0.1,
                );
                let fill = if enabled && resp.is_pointer_button_down_on() {
                    p.accent_pressed
                } else {
                    p.accent.lerp_to_gamma(p.accent_hover, hover)
                };
                ui.painter().rect_filled(rect, radius, fill);
                let pos = rect.center() - galley.size() * 0.5;
                ui.painter().galley(pos, galley, egui::Color32::WHITE);
                widgets::paint_focus_ring(ui, rect, radius, &resp);
            }
            resp
        })
        .inner;
    let resp = if disabled_reason.is_empty() {
        resp
    } else {
        resp.on_disabled_hover_text(disabled_reason)
    };
    widgets::with_pointer(resp, enabled)
}

/// In-memory media source borrowing from an editor's media assets.
pub struct MemoryMediaSource<'a> {
    pub media: &'a [(String, std::sync::Arc<[u8]>)],
    pub index: Option<&'a std::collections::HashMap<String, usize>>,
}

impl<'a> MemoryMediaSource<'a> {
    pub(crate) fn from_store(store: &'a MediaStore) -> Self {
        Self {
            media: store.as_slice(),
            index: Some(store.index()),
        }
    }

    fn linear_get(&self, src: &str) -> coursecraft_render::MediaFetch {
        for (name, bytes) in self.media {
            if name == src {
                return coursecraft_render::MediaFetch::Ready(std::sync::Arc::clone(bytes));
            }
        }
        coursecraft_render::MediaFetch::Missing
    }
}

impl coursecraft_render::MediaSource for MemoryMediaSource<'_> {
    fn get(&self, src: &str) -> coursecraft_render::MediaFetch {
        if let Some(index) = self.index {
            return match index.get(src) {
                Some(&idx) => match self.media.get(idx) {
                    Some((name, bytes)) if name == src => {
                        coursecraft_render::MediaFetch::Ready(std::sync::Arc::clone(bytes))
                    }
                    _ => self.linear_get(src),
                },
                None => coursecraft_render::MediaFetch::Missing,
            };
        }
        self.linear_get(src)
    }
}

impl coursecraft_render::MediaSource for Editor {
    fn get(&self, src: &str) -> coursecraft_render::MediaFetch {
        match self.media_get(src) {
            Some(bytes) => coursecraft_render::MediaFetch::Ready(std::sync::Arc::clone(bytes)),
            None => coursecraft_render::MediaFetch::Missing,
        }
    }
}

/// Media source for the authoring canvas: bytes from the editor's store
/// plus timeline video frames from [`TimelinePlayback`].
pub struct TimelineMediaSource<'a> {
    /// Byte source (images, posters).
    pub inner: &'a MemoryMediaSource<'a>,
    /// Timeline playback owning the slide's tracks.
    pub playback: &'a timeline_playback::TimelinePlayback,
    /// The playhead the author sees.
    pub playhead_ms: u32,
    /// The clip played on its own: its object, player and playhead.
    pub clip: Option<(&'a str, &'a timeline_playback::TimelinePlayback, u32)>,
}

impl coursecraft_render::MediaSource for TimelineMediaSource<'_> {
    fn get(&self, src: &str) -> coursecraft_render::MediaFetch {
        self.inner.get(src)
    }

    fn video_frame(&self, object: &str) -> Option<std::sync::Arc<VideoFrame>> {
        match self.clip {
            Some((clip, player, at_ms)) if clip == object => player.video_frame_for(object, at_ms),
            _ => self.playback.video_frame_for(object, self.playhead_ms),
        }
    }

    fn video_error(&self, object: &str) -> Option<&str> {
        self.playback.video_error_for(object)
    }

    fn clip_length_ms(&self, object: &str) -> Option<u64> {
        self.playback.clip_length_for(object)
    }
}

/// Collect all media `src` paths referenced by objects and states across the
/// course: play slides, masters and templates. Used for keeping media on save.
#[must_use]
pub fn referenced_media_srcs(course: &Course) -> std::collections::HashSet<String> {
    let mut set = std::collections::HashSet::new();
    coursecraft_course::visit_course_media(
        course,
        coursecraft_course::MediaScope::AllIncludingTemplates,
        &mut |r| {
            if r.role == coursecraft_course::MediaRole::WebFolder {
                set.insert(format!("{}/{}", r.src, r.web_entry.unwrap_or("")));
            } else if !r.src.is_empty() {
                set.insert(r.src.to_owned());
            }
        },
    );
    set
}

/// Prefixes (`web/<name>/`) of every folder-sourced web object, for keeping
/// the whole folder on save and out of the unused-media filter.
#[must_use]
pub fn web_folder_prefixes(course: &Course) -> Vec<String> {
    let mut prefixes = std::collections::BTreeSet::new();
    coursecraft_course::visit_course_media(
        course,
        coursecraft_course::MediaScope::AllIncludingTemplates,
        &mut |r| {
            if r.role == coursecraft_course::MediaRole::WebFolder {
                prefixes.insert(format!("{}/", r.src));
            }
        },
    );
    prefixes.into_iter().collect()
}

pub(crate) fn rewrite_slide_media_srcs(
    slide: &mut coursecraft_course::Slide,
    renames: &std::collections::HashMap<String, String>,
) {
    if let Some(coursecraft_course::FillStyle::Picture { src, .. }) = &mut slide.background_fill
        && let Some(next) = renames.get(src.as_str())
    {
        next.clone_into(src);
    }
    for layer in &mut slide.background_layers {
        if let Some(coursecraft_course::FillStyle::Picture { src, .. }) = &mut layer.fill_style
            && let Some(next) = renames.get(src.as_str())
        {
            next.clone_into(src);
        }
    }
    if let Some(coursecraft_course::SlideCursor::Picture { src, .. }) = &mut slide.cursor
        && let Some(next) = renames.get(src.as_str())
    {
        next.clone_into(src);
    }
    if let Some(question) = &mut slide.question {
        for choice in &mut question.choices {
            if let Some(picture) = &mut choice.picture
                && let Some(next) = renames.get(picture.src.as_str())
            {
                next.clone_into(&mut picture.src);
            }
        }
    }
    for obj in &mut slide.objects {
        rewrite_object_media_srcs(obj, renames);
    }
    for layer in &mut slide.layers {
        for obj in &mut layer.objects {
            rewrite_object_media_srcs(obj, renames);
        }
    }
}

pub(crate) fn rewrite_object_media_srcs(
    obj: &mut coursecraft_course::Object,
    renames: &std::collections::HashMap<String, String>,
) {
    let remap = |s: &mut String| {
        if let Some(next) = renames.get(s.as_str()) {
            *s = next.clone();
        }
    };
    match &mut obj.kind {
        coursecraft_course::ObjectKind::Image { src, .. }
        | coursecraft_course::ObjectKind::Lottie { src, .. } => remap(src),
        coursecraft_course::ObjectKind::Audio {
            src,
            captions,
            caption_tracks,
            ..
        } => {
            remap(src);
            if let Some(captions) = captions {
                remap(captions);
            }
            for track in caption_tracks {
                remap(&mut track.src);
            }
        }
        coursecraft_course::ObjectKind::Video {
            src,
            captions,
            caption_tracks,
            poster,
            ..
        } => {
            remap(src);
            if let Some(captions) = captions {
                remap(captions);
            }
            for track in caption_tracks {
                remap(&mut track.src);
            }
            if let Some(poster) = poster {
                remap(poster);
            }
        }
        coursecraft_course::ObjectKind::Shape { fill_style, .. }
        | coursecraft_course::ObjectKind::Button { fill_style, .. } => {
            if let Some(coursecraft_course::FillStyle::Picture { src, .. }) = fill_style {
                remap(src);
            }
        }
        coursecraft_course::ObjectKind::Path { path } => {
            if let Some(coursecraft_course::FillStyle::Picture { src, .. }) = &mut path.fill_style {
                remap(src);
            }
        }
        coursecraft_course::ObjectKind::Web {
            source: coursecraft_course::WebSource::Folder { path, .. },
            ..
        } => remap(path),
        _ => {}
    }
    for state in &mut obj.states {
        if let Some(src) = &mut state.src {
            remap(src);
        }
        if let Some(coursecraft_course::FillStyle::Picture { src, .. }) = &mut state.fill_style {
            remap(src);
        }
        for extra in &mut state.extras {
            match &mut extra.kind {
                coursecraft_course::StateExtraKind::Image { src, .. } => remap(src),
                coursecraft_course::StateExtraKind::Shape { fill_style, .. } => {
                    if let Some(coursecraft_course::FillStyle::Picture { src, .. }) = fill_style {
                        remap(src);
                    }
                }
                coursecraft_course::StateExtraKind::Path { path } => {
                    if let Some(coursecraft_course::FillStyle::Picture { src, .. }) =
                        &mut path.fill_style
                    {
                        remap(src);
                    }
                }
                coursecraft_course::StateExtraKind::Text { .. } => {}
            }
        }
    }
}

/// Shortest longer side, in slide pixels, a picture is placed at: a tiny icon
/// is scaled up to this so it can be seen and grabbed.
pub const MIN_PLACED_PICTURE_SIDE: f32 = 48.0;

/// The frame size for a picture of `natural` pixels placed on a slide of
/// `slide` pixels, keeping its aspect ratio: scaled down to fit the slide, or
/// up so its longer side is at least [`MIN_PLACED_PICTURE_SIDE`]. An unknown
/// size gets 320 × 180.
#[must_use]
pub fn placed_picture_size(natural: (f32, f32), slide: (f32, f32)) -> (f32, f32) {
    let (mut w, mut h) = natural;
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return (320.0, 180.0);
    }
    let (slide_w, slide_h) = slide;
    let slide_ok = slide_w.is_finite() && slide_h.is_finite() && slide_w > 0.0 && slide_h > 0.0;
    let scale = if slide_ok && (w > slide_w || h > slide_h) {
        (slide_w / w).min(slide_h / h)
    } else if w.max(h) < MIN_PLACED_PICTURE_SIDE {
        MIN_PLACED_PICTURE_SIDE / w.max(h)
    } else {
        1.0
    };
    if scale.is_finite() && scale > 0.0 {
        w = (w * scale).round().max(1.0);
        h = (h * scale).round().max(1.0);
    }
    (w, h)
}

/// The file name to propose when saving media entry `src` to disk: its last
/// path segment, or `media` when that is empty.
#[must_use]
pub fn media_file_name(src: &str) -> String {
    let segment = src
        .rsplit(['/', '\\'])
        .find(|s| !s.is_empty())
        .unwrap_or("");
    let cleaned: String = segment.chars().filter(|c| !c.is_control()).collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "media".to_owned()
    } else {
        cleaned
    }
}

/// Sanitize a file name into a safe, unique media source key matching `[A-Za-z0-9._-]`.
#[must_use]
/// Whether any text in `object` names the family matched by `matches`.
fn object_uses_font(object: &coursecraft_course::Object, matches: &impl Fn(&str) -> bool) -> bool {
    let text_uses = |style: &coursecraft_course::TextStyle,
                     runs: &[coursecraft_course::TextRun]| {
        matches(&style.font)
            || runs
                .iter()
                .any(|run| run.font.as_deref().is_some_and(matches))
    };
    let base_uses = match &object.kind {
        coursecraft_course::ObjectKind::Text { style, runs, .. } => text_uses(style, runs),
        coursecraft_course::ObjectKind::Shape { text, .. } => text
            .as_ref()
            .is_some_and(|text| text_uses(&text.style, &text.runs)),
        _ => false,
    };
    base_uses
        || object.states.iter().any(|state| {
            state
                .text_style
                .as_ref()
                .is_some_and(|style| matches(&style.font))
                || state.runs.as_deref().is_some_and(|runs| {
                    runs.iter()
                        .any(|run| run.font.as_deref().is_some_and(matches))
                })
                || state.extras.iter().any(|extra| match &extra.kind {
                    coursecraft_course::StateExtraKind::Text { style, runs, .. } => {
                        text_uses(style, runs)
                    }
                    coursecraft_course::StateExtraKind::Shape {
                        text: Some(text), ..
                    } => text_uses(&text.style, &text.runs),
                    coursecraft_course::StateExtraKind::Shape { text: None, .. }
                    | coursecraft_course::StateExtraKind::Image { .. }
                    | coursecraft_course::StateExtraKind::Path { .. } => false,
                })
        })
}

/// Sanitize a font file name into a unique `fonts/<stem>.<ext>` media path.
#[must_use]
pub fn sanitize_font_src(file_name: &str, existing: &[(String, std::sync::Arc<[u8]>)]) -> String {
    let path = std::path::Path::new(file_name);
    let raw_stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("font");
    let raw_ext = path.extension().and_then(|s| s.to_str()).unwrap_or("ttf");
    let clean_stem: String = raw_stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let stem = if clean_stem.trim_matches('-').is_empty() {
        "font"
    } else {
        clean_stem.trim_matches('-')
    };
    let ext = if raw_ext.eq_ignore_ascii_case("otf") {
        "otf"
    } else {
        "ttf"
    };
    let mut counter = 1u32;
    loop {
        let name = if counter == 1 {
            format!("fonts/{stem}.{ext}")
        } else {
            format!("fonts/{stem}-{counter}.{ext}")
        };
        if !existing
            .iter()
            .any(|(src, _)| src.eq_ignore_ascii_case(&name))
        {
            return name;
        }
        counter = counter.saturating_add(1);
    }
}

/// Whether picked bytes are EMF or WMF clip art: by extension, or by content
/// for a file whose extension names no format CourseCraft reads as a picture.
fn is_metafile_import(file_name: &str, bytes: &[u8]) -> bool {
    if coursecraft_media::is_metafile_name(file_name) {
        return true;
    }
    let lower = file_name.to_ascii_lowercase();
    let known = [
        ".png", ".jpg", ".jpeg", ".webp", ".gif", ".svg", ".svgz", ".bmp", ".ico", ".tif", ".tiff",
    ];
    !known.iter().any(|ext| lower.ends_with(ext)) && coursecraft_media::is_metafile(bytes)
}

/// Text faces for metafile import: the course's own fonts, matched by family
/// (any case) and style, else the family's regular face.
struct CourseFonts<'a> {
    faces: &'a [coursecraft_course::FontFace],
    media: &'a media_store::MediaStore,
}

impl coursecraft_media::MetafileFonts for CourseFonts<'_> {
    fn face(&self, family: &str, bold: bool, italic: bool) -> Option<(std::sync::Arc<[u8]>, u32)> {
        let style = match (bold, italic) {
            (false, false) => FontStyle::Regular,
            (true, false) => FontStyle::Bold,
            (false, true) => FontStyle::Italic,
            (true, true) => FontStyle::BoldItalic,
        };
        let family_faces = || {
            self.faces
                .iter()
                .filter(|f| f.family.eq_ignore_ascii_case(family.trim()))
        };
        let face = family_faces()
            .find(|f| f.style == style)
            .or_else(|| family_faces().find(|f| f.style == FontStyle::Regular))?;
        self.media.get(&face.src).map(|bytes| (bytes.clone(), 0))
    }
}

/// True for the video files the editor imports: `.mp4`, `.webm`, `.mov` and `.m4v`, any case.
#[must_use]
pub fn is_video_file_name(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    VIDEO_IMPORT_EXTENSIONS
        .iter()
        .any(|ext| lower.ends_with(&format!(".{ext}")))
}

/// The video file extensions the editor imports, for file pickers.
pub const VIDEO_IMPORT_EXTENSIONS: [&str; 4] = ["mp4", "webm", "mov", "m4v"];

/// The name a video is stored under: `.mov` and `.m4v` become `.mp4`, since both are
/// the same MP4 family of files and the published player and preview servers know a
/// video by its `.mp4` or `.webm` name. Other names are kept.
#[must_use]
pub fn video_storage_name(file_name: &str) -> String {
    let lower = file_name.to_ascii_lowercase();
    for ext in [".mov", ".m4v"] {
        if lower.ends_with(ext) {
            let stem_len = file_name.len().saturating_sub(ext.len());
            let stem = file_name.get(..stem_len).unwrap_or("video");
            return format!("{stem}.mp4");
        }
    }
    file_name.to_owned()
}

pub fn sanitize_media_src(file_name: &str, existing: &[(String, std::sync::Arc<[u8]>)]) -> String {
    let path = std::path::Path::new(file_name);
    let raw_stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    let raw_ext = path.extension().and_then(|s| s.to_str()).unwrap_or("png");

    let clean_stem: String = raw_stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let stem = if clean_stem.trim_matches('-').is_empty() {
        "image"
    } else {
        clean_stem.trim_matches('-')
    };

    let clean_ext: String = raw_ext
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();
    let ext = if clean_ext.is_empty() {
        "png"
    } else {
        &clean_ext
    };

    let base = format!("{stem}.{ext}");
    if !existing.iter().any(|(s, _)| s.eq_ignore_ascii_case(&base)) {
        return base;
    }

    let mut counter = 2;
    loop {
        let candidate = format!("{stem}-{counter}.{ext}");
        if !existing
            .iter()
            .any(|(s, _)| s.eq_ignore_ascii_case(&candidate))
        {
            return candidate;
        }
        counter += 1;
    }
}

fn slide_layout_matches(
    course: &coursecraft_course::Course,
    known: &[(String, Vec<String>)],
) -> bool {
    course.scenes.len() == known.len()
        && course
            .scenes
            .iter()
            .zip(known)
            .all(|(scene, (scene_id, slide_ids))| {
                scene.id == *scene_id
                    && scene.slides.len() == slide_ids.len()
                    && scene
                        .slides
                        .iter()
                        .zip(slide_ids)
                        .all(|(slide, id)| slide.id == *id)
            })
}

/// Extract the canonical trigger path prefix from a validation issue path
/// (e.g. `"/scenes/0/slides/2/triggers/1"` from `"/scenes/0/slides/2/triggers/1/action"`),
/// or `None` if the path does not refer to a specific trigger.
pub(crate) fn trigger_path_key(path: &str) -> Option<&str> {
    let marker = "/triggers/";
    let idx = path.find(marker)?;
    let rest = &path[idx + marker.len()..];
    let seg = rest.split('/').next()?;
    if seg.is_empty() || !seg.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(&path[..idx + marker.len() + seg.len()])
}

fn index_trigger_issues(
    issues: &[ValidationIssueSummary],
) -> std::collections::HashMap<String, Vec<ValidationIssueSummary>> {
    let mut map: std::collections::HashMap<String, Vec<ValidationIssueSummary>> =
        std::collections::HashMap::new();
    for issue in issues {
        if let Some(key) = trigger_path_key(&issue.path) {
            map.entry(key.to_owned()).or_default().push(issue.clone());
        }
    }
    map
}

fn parse_audit_findings(val: &Json, key: &str) -> Vec<AuditFindingSummary> {
    val.get(key)
        .and_then(Json::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| AuditFindingSummary {
                    severity: item
                        .get("severity")
                        .and_then(Json::as_str)
                        .unwrap_or("note")
                        .to_owned(),
                    check: item
                        .get("check")
                        .and_then(Json::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    criterion: item
                        .get("criterion")
                        .and_then(Json::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    slide: item.get("slide").and_then(Json::as_str).map(str::to_owned),
                    object: item.get("object").and_then(Json::as_str).map(str::to_owned),
                    objects: item
                        .get("objects")
                        .and_then(Json::as_array)
                        .map(|ids| {
                            ids.iter()
                                .filter_map(Json::as_str)
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default(),
                    message: item
                        .get("message")
                        .and_then(Json::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    fix: item
                        .get("fix")
                        .and_then(Json::as_str)
                        .unwrap_or("")
                        .to_owned(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_audit_result(val: &Json) -> (Vec<AuditFindingSummary>, Vec<String>) {
    let findings = parse_audit_findings(val, "findings");
    let manual_checks = val
        .get("manual_checks")
        .and_then(Json::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Json::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    (findings, manual_checks)
}

/// Tests only: with `CC_FAILED_LOG` set, append every failed command (test
/// name, id, error, params) to that file, to sweep the suite for silent failures.
#[allow(unused_variables)]
fn log_failed_for_test(id: &str, params: &Json, msg: &str) {
    #[cfg(test)]
    if let Ok(path) = std::env::var("CC_FAILED_LOG") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let name = std::thread::current().name().unwrap_or("").to_owned();
            let _ = writeln!(f, "{name}\t{id}\t{msg}\t{params}");
        }
    }
}

#[cfg(test)]
mod hunt_m116_b_tests;
#[cfg(test)]
mod hunt_m116_c_tests;
#[cfg(test)]
mod m112_s4_tests;
#[cfg(test)]
mod m115_canvas_tests;
#[cfg(test)]
mod m115_content_tests;
#[cfg(test)]
mod m115_dialogs_tests;
#[cfg(test)]
mod m115_media_tests;
#[cfg(test)]
mod m115_properties_tests;
#[cfg(test)]
mod m116_d3_phone_view_tests;
#[cfg(test)]
mod ui_polish_map_tests;
#[cfg(test)]
mod ui_polish_triggers_tests;
