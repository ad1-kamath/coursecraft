//! CourseCraft slide compositor (L3).
//!
//! Draws the current slide of a running [`coursecraft_logic::Player`] with egui
//! and turns pointer input into runtime [`coursecraft_logic::Input`]s. It holds
//! only presentational state (hover, pressed); every play-time decision belongs
//! to `coursecraft-logic`. Rules are in `docs/spec/triggers.md`.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

pub mod access;
pub mod button_icon;
pub mod chrome;
pub mod color;
pub mod compose;
mod count_field;
pub mod cursor;
pub mod design;
pub mod drawer;
pub mod focus;
pub mod font;
pub mod frame_layout;
pub mod icons;
pub mod layout;
pub mod line_breaking;
pub mod lottie;
pub mod media;
pub mod media_driver;
mod mesh_post;
pub mod offscreen;
pub mod paint;
pub mod path_geometry;
pub mod phone;
mod phone_order;
mod phone_view;
pub mod picture_adjust;
pub mod picture_compare;
pub mod player_frame;
mod quiz_time;
mod results_page;
pub mod sample_picture;
pub mod sequence;
pub mod shape_fill;
pub mod shape_geometry;
pub mod snapshot;
pub mod spotlight;
mod stacked_text;
pub mod text_layout;
pub mod text_scroll;
pub mod ticker;
pub mod vector_icon;
pub mod video_controls;
pub mod view;

#[cfg(test)]
mod audit_fix_focus_tests;
#[cfg(test)]
mod background_level_tests;
#[cfg(test)]
mod bh1212_a_tests;
#[cfg(test)]
mod bh1212_b_tests;
#[cfg(test)]
mod bughunt_m26_render;
#[cfg(test)]
mod chart_tests;
#[cfg(test)]
mod github_38_tests;
#[cfg(test)]
mod hunt0170_e_shape_tests;
#[cfg(test)]
mod hunt0180_a_tests;
#[cfg(test)]
mod hunt0180_b_tests;
#[cfg(test)]
mod hunt0191_d_tests;
#[cfg(test)]
mod hunt0220_d_tests;
#[cfg(test)]
mod icon_render_tests;
#[cfg(test)]
mod issue45_button_label_tests;
#[cfg(test)]
mod justify_tests;
#[cfg(test)]
mod languages_tests;
#[cfg(test)]
mod m100_52_link_render_tests;
#[cfg(test)]
mod m100_media_tests;
#[cfg(test)]
mod m100_s14a_tests;
#[cfg(test)]
mod m100_s15a_tests;
#[cfg(test)]
mod m100_s16a_tests;
#[cfg(test)]
mod m100_s16b_tests;
#[cfg(test)]
mod m100_s17b_tests;
#[cfg(test)]
mod m100_s17d_lottie_tests;
#[cfg(test)]
mod m104_s1_tests;
#[cfg(test)]
mod m104_s2_tests;
#[cfg(test)]
mod m104_s3_tests;
#[cfg(test)]
mod m104_s4_tests;
#[cfg(test)]
mod m104_s5_tests;
#[cfg(test)]
mod m104_s6_tests;
#[cfg(test)]
mod m104_s9_tests;
#[cfg(test)]
mod m110_r6_tests;
#[cfg(test)]
mod m111_s1_tests;
#[cfg(test)]
mod m111_s1b_tests;
#[cfg(test)]
mod m111_s1d_tests;
#[cfg(test)]
mod m112_f3_chart_tests;
#[cfg(test)]
mod m112_s6_chart_tests;
#[cfg(test)]
mod m115_player_tests;
#[cfg(test)]
mod m29_state_extras_tests;
#[cfg(test)]
mod m29_state_resolver_tests;
#[cfg(test)]
mod m39_t_tests;
#[cfg(test)]
mod m41_choice_picture_tests;
#[cfg(test)]
mod m41_cursor_tests;
#[cfg(test)]
mod m46_anim_render_tests;
#[cfg(test)]
mod m48_nofill_effects_tests;
#[cfg(test)]
mod m49_group_anim_tests;
#[cfg(test)]
mod m49_master_anim_tests;
#[cfg(test)]
mod m57_right_click_tests;
#[cfg(test)]
mod m60_backdrop_cache_tests;
#[cfg(test)]
mod m60_effects_render_tests;
#[cfg(test)]
mod m69_marker_tests;
#[cfg(test)]
mod m76_master_click_tests;
#[cfg(test)]
mod m77_question_layout_tests;
#[cfg(test)]
mod m83_frames_render_tests;
#[cfg(test)]
mod m83_picture_adjust_render_tests;
#[cfg(test)]
mod m83_picture_effects_render_tests;
#[cfg(test)]
mod m83b_bullet_tests;
#[cfg(test)]
mod m83c_button_icon_tests;
#[cfg(test)]
mod m83c_zoom_tests;
#[cfg(test)]
mod m85_video_window_tests;
#[cfg(test)]
mod m87_state_scale_tests;
#[cfg(test)]
mod m88_button_border_render_tests;
#[cfg(test)]
mod m88_effect_3d_render_tests;
#[cfg(test)]
mod m88_layout_tests;
#[cfg(test)]
mod m88_shape_effects_render_tests;
#[cfg(test)]
mod m89_media_failure_tests;
#[cfg(test)]
mod m91_hotspot_tests;
#[cfg(test)]
mod m92_video_controls_tests;
#[cfg(test)]
mod m93_state_frame_tests;
#[cfg(test)]
mod m93_state_text_tests;
#[cfg(test)]
mod m94_t3_focus_tests;
#[cfg(test)]
mod m94_t3_view_tests;
#[cfg(test)]
mod m95_t6_hidden_base_render_tests;
#[cfg(test)]
mod m96_drag_over_render_tests;
#[cfg(test)]
mod m97_dialog_focus_access_tests;
#[cfg(test)]
mod m97_dialog_render_tests;
#[cfg(test)]
mod m97_slider_handle_tests;
#[cfg(test)]
mod m98_events_render_tests;
#[cfg(test)]
mod m98_focus_fixes_tests;
#[cfg(test)]
mod m98_hidden_base_render_tests;
#[cfg(test)]
mod m99_rotated_picture_aa_tests;
#[cfg(test)]
mod neon_render_tests;
#[cfg(test)]
mod outline_tests;
#[cfg(test)]
mod question_frame_tests;
#[cfg(test)]
mod question_kinds_tests;
#[cfg(test)]
mod quiz_options_tests;
#[cfg(test)]
mod review_tests;
#[cfg(test)]
mod shape_qa_tests;
#[cfg(test)]
mod shape_tests;
#[cfg(test)]
mod shaped_picture_tests;
#[cfg(test)]
mod spotlight_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod u19_state_hover_tests;
#[cfg(test)]
mod u23_hand_pointer_tests;
#[cfg(test)]
mod uiux_player_tests;
#[cfg(test)]
mod word_bank_flow_tests;

pub use access::{
    ANSWER_REQUIRED_ANNOUNCEMENT, AccessNode, AccessRole, AccessTree, AnnouncementPiece,
    DomKeyAction, QuestionAnswerSummary, access_aria_description, access_aria_pressed,
    announcement, announcement_pieces, build_access_tree, dom_description_id, dom_element_id,
    dom_key_action, dom_parent_key, drag_is_held, is_container_role, is_range_slider, map_dom_key,
    returned_item_announcement,
};
pub use chrome::{
    DEFAULT_BAR_COLOR, DEFAULT_BAR_TEXT_COLOR, course_is_rtl, dialog_scrim_color, drawer_rect_for,
    format_ms, mirror_rect_x, nav_limits, player_is_rtl, progress_fraction,
};
pub use color::parse_color;
pub use compose::{
    AnimLook, AuthoringPreviewOverride, DEFAULT_BUTTON_COLOR, DEFAULT_TEXT_COLOR, DrawItem,
    GroupAnim, Hit, ItemOwner, ObjectFx, OverlayGeometry, PlacedMask, ResolvedButtonTextStyle,
    ResolvedCellText, ResolvedChart, ResolvedLinkRect, ResolvedOutline, ResolvedPath,
    ResolvedShapeText, ResolvedTable, ResolvedTableCell, ResolvedTableRow, ResolvedTextRun,
    ReviewMark, Visual, adjust_question_prompt_layout, apply_sample_to_items, chart_drawn_colors,
    chart_ground, compose, compose_at_rest, compose_authoring, compose_authoring_layers,
    compose_authoring_layers_opts, compose_authoring_layers_with_override, compose_object,
    compose_object_items, compose_object_with_theme, compose_object_with_value,
    compose_with_pointer, flip_point, item_bounds, item_corners, item_hit_test,
    item_hit_test_scaled, item_link_at, item_local_point, mirror_video_bars,
    overlay_screen_geometry, overlay_screen_rect, overlay_visible_clip, question_prompt_rect,
    question_prompt_rect_in, resolve_text_runs, rotate_point, slide_background_with_override,
    stamp_authoring_chart_context,
};
pub use cursor::{
    CursorPictureLayout, ResolvedCursor, builtin_cursor_icon, cursor_natural_size,
    cursor_picture_layout, resolve_cursor,
};
pub use design::{
    CONTROL_COMPACT, CONTROL_PRIMARY, CONTROL_TOOLBAR, ICON_SM, ICON_TOOLBAR, PANEL_MARGIN,
    PLAYER_GROUND, PaintQuality, Palette, PerfProfile, PerformanceMode, RADIUS_LG, RADIUS_MD,
    RADIUS_SM, RADIUS_XL, RESIZE_GRAB_RADIUS_SIDE, SIZE_BODY, SIZE_BODY_STRONG, SIZE_CAPTION,
    SIZE_DISPLAY, SIZE_HEADING, SIZE_MONO, SIZE_SMALL, SIZE_TITLE, SPACE_6, SPACE_20, SPACE_24,
    SPACE_32, SPACE_48, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XL, SPACE_XS, TOOLTIP_DELAY_SECONDS,
    ThemeMode, ThemePref, apply_style, body, body_strong, button_rest_fill,
    button_rest_fill_raised, caption, contrast_ratio, dialog_shadow, display, heading,
    paint_quality, palette, popover_shadow, raised_widget_visuals, relative_luminance,
    set_render_profile, slide_shadow, small, space, theme_mode, title,
};
pub use drawer::{
    DrawerTab, DrawerView, available_tabs, menu_row_label, visible_glossary, visible_menu_rows,
};
pub use focus::{
    ChromeButton, ExternalFocus, FocusCandidate, FocusManager, FocusTarget, KeyboardDragVisual,
    LearnerSetting, build_list, fill_in_id, focus_order_candidates, input_text_id,
};
#[cfg(not(target_arch = "wasm32"))]
pub use font::IndexFontProvider;
pub use font::{
    CoverageFace, CoveringFace, SystemFontData, SystemFontProvider, UiLocaleFontStatus,
    UiPickerFontReport, UndrawableChar, base_row_height, baseline_shift, course_face_family,
    course_has_font_weight, course_has_open_sans_faces, course_weight_family, coverage_faces,
    ensure_family_coverage, ensure_interface_faces, font_epoch, font_weights, install_course_fonts,
    install_fonts, install_line_breaker, install_ui_fallback_font, install_ui_locale_font,
    install_ui_locale_font_with_provider, install_ui_picker_fonts,
    install_ui_picker_fonts_with_provider, is_legacy_default_font, measure_ui_line_height_extra,
    measure_ui_vertical_extents, picker_font_family, set_system_font_provider,
    set_ui_line_height_extra, set_ui_vertical_metrics, slide_font, slide_font_named,
    slide_font_styled, slide_font_weighted, slide_font_weighted_loaded, system_face_family,
    system_weight_family, ui_fallback_font_installed, ui_fonts_pending_apply, ui_line_height,
    ui_line_height_extra, ui_locale_font_status, undrawable_chars, undrawable_chars_for_ctx,
    undrawable_chars_with_provider, with_vertical_metrics, without_bng2_vatu,
};
pub use frame_layout::{
    FrameMetrics, MIN_CONTENT_FRACTION, frame_content_rect, frame_metrics, frame_outer_for_content,
    frame_overhang, seed_for_id,
};
pub use icons::{Icon, icon, icon_fill, icon_text};
pub use layout::SlideTransform;
pub use line_breaking::{CourseLineBreaker, course_line_breaker};
pub use lottie::{LottieInfo, MAX_LOTTIE_BYTES, frame_at, info_of, parse_composition, parse_info};
#[cfg(debug_assertions)]
pub use media::test_counts;
pub use media::{LottieView, MediaCache, MediaEntry, MediaFetch, MediaSource, MediaView};
pub use media_driver::{
    CaptionFrame, CaptionStore, MediaDriver, MediaSignal, PlaybackMediaSource, collect_video_ids,
    find_media_target, slide_has_captions,
};
pub use offscreen::{
    DEFAULT_RENDER_WIDTH, MAX_RENDER_WIDTH, MAX_TEXT_LINE_CHARS, MAX_TEXT_LINE_LINES,
    MIN_RENDER_WIDTH, OffscreenRenderer, RenderError, RenderMode, RenderOptions, RgbaImage,
    SAVE_PICTURE_MAX_PIXELS, SAVE_PICTURE_MAX_SIDE, SavePictureSpec, TEXT_LINE_SCALE,
    TextLinePicture, TextLineRasterizer, WrappedTextLine, decode_png, encode_png,
    render_objects_picture_png, render_objects_picture_png_with_provider, render_player_rgba,
    render_player_rgba_with_provider, render_slide_picture_png,
    render_slide_picture_png_with_provider, render_slide_rgba, render_slide_rgba_with_provider,
    render_ui,
};
pub use paint::{
    AxisScale, DEFAULT_BACKGROUND_COLOR, DEFAULT_SHAPE_MESH_CACHE_MAX, Highlight, MarkerCardLayout,
    PaintClip, clear_shape_mesh_cache, compute_axis_scale, dial_point, fill_marker_card_rects,
    layout_marker_card, paint, paint_hotspot_shape, paint_items_with_clip, paint_outline,
    paint_shape, paint_with_clip, set_shape_mesh_cache_limit, slider_fill_rect,
    slider_handle_radius, slider_thumb_center, slider_track_rect, value_fraction,
};
pub use path_geometry::{
    CONNECTOR_MIN_LEAD, PathMeshSpec, arc_points, connector_site, connector_site_direction,
    flatten as flatten_path, line_end_size, path_closest, path_contains, path_distance, path_mesh,
    route_connector,
};
pub use phone::{PhoneScroll, PhoneStage};
pub use phone_view::{PhoneViewFrame, PhoneWindow, compose_phone_view};
pub use player_frame::{
    CAPTION_LANGUAGE_HEADER_KEY, CaptionMenuView, ChromePalette, FrameOutput, FrameOverlays,
    LanguageChoice, LanguagePicker, PlayerFrame, caption_menu_choice_keys,
    caption_menu_header_keys, is_choice_index_selected, layout_docks_sidebar, show_loading,
    show_loading_text,
};
pub use results_page::results_page;
pub use shape_fill::{
    StrokeJoin, even_odd_area, fill_contours, stroke_contours, stroke_contours_pattern,
    stroke_contours_with_join, stroke_path, stroke_path_pattern, stroke_path_with_join,
};
pub use shape_geometry::{
    Pt as ShapePoint, adjust_from_point, adjust_handle_name, adjust_handles, arc, arc_with_detail,
    regular_polygon, rounded_polygon, scale, shape_contours, shape_contours_adjusted,
    shape_contours_with_detail, shape_text_rect, star, stroke_polyline, translate,
};
pub use snapshot::{
    PHONE_VIEWPORT, PlayerSnapshotSelect, snapshot_player, snapshot_player_with_provider,
};
pub use stacked_text::layout_stacked_text;
pub use text_layout::{
    AUTOFIT_MIN_SCALE, DEFAULT_TEXT_LAYOUT_CACHE_MAX, INDENT_STEP, IconMarker, LaidLink,
    LaidMarker, LaidParagraph, LaidText, UnderlinePrimitive, UnderlineSpec, caret_screen_rect,
    clear_text_layout_cache, fill_item_links, grapheme_boundaries, in_slides_language,
    inline_edit_galley, inline_edit_galley_at, inline_edit_layout_job,
    inline_edit_layout_job_with_wrap, inline_edit_markers, justify_galley, justify_galley_snapped,
    layout_text, layout_text_with_columns, layout_text_with_wrap, layout_with_text_language,
    layout_with_text_language_rtl, next_word_boundary, paint_marker, paint_underlines,
    prefix_within_byte_limit, previous_word_boundary, selection_rects, set_text_language,
    set_text_layout_cache_limit, text_language, text_needs_dictionary_word_breaks,
    underline_primitives, with_text_language, word_boundaries, word_range_at,
};
pub use ticker::Ticker;
pub use video_controls::{
    VideoBarColors, VideoBarLayout, VideoBarView, VideoControlKind, paint_video_bar_preview_rtl,
    seek_ms_from_pos_rtl, video_controls_layout_rtl,
};
pub use view::{
    LIGHTBOX_BACKDROP, LIGHTBOX_FADE_SECONDS, LIGHTBOX_SCALE, PointerState, SlideOverlayOcclusion,
    SlideView, ValueDrag, VideoWindowLayout, ZOOM_BACKDROP, ZOOM_FIT, ZoomLayout, compose_as_drawn,
    compute_slide_overlay_occlusions, hit_test, lightbox_box_rect, lightbox_close_rect,
    paint_transition, video_window_layout, zoom_layout, zoom_picture_rect,
};
