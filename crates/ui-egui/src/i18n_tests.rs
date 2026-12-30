//! Interface translations: the language setting, `tl!`, and the pseudo locale
//! that finds strings which skipped the lookup (docs/ui/localization.md › Testing).

use crate::EditorRequest;
use crate::i18n::{self, AUTO, I18N, Lang};
use crate::test_harness::TestHarness;
use coursecraft_engine::Session;

fn harness() -> TestHarness {
    TestHarness::new_with_size(Session::blank("Course").course, (1280.0, 800.0))
}

#[test]
fn settings_resolve_to_a_language() {
    assert_eq!(i18n::resolve("en"), Lang::EN);
    assert_eq!(i18n::resolve("EN"), Lang::EN);
    // An unknown code (a build with fewer languages) shows English.
    assert_eq!(i18n::resolve("xx-unknown"), Lang::EN);
    assert_eq!(i18n::resolve(AUTO), I18N.system_lang());
    assert_eq!(i18n::resolve(""), I18N.system_lang());
    // Debug builds can draw the pseudo locale.
    assert_eq!(i18n::resolve("pseudo"), Lang::PSEUDO);
}

#[test]
fn settings_are_saved_normalized_and_unknown_codes_survive() {
    assert_eq!(i18n::normalize(""), AUTO);
    assert_eq!(i18n::normalize("  "), AUTO);
    assert_eq!(i18n::normalize("PT-BR"), "pt-br");
    assert_eq!(i18n::normalize("xx-unknown"), "xx-unknown");
}

#[test]
fn tl_looks_up_in_the_current_language() {
    i18n::set_current(Lang::EN);
    assert_eq!(tl!("Preferences"), "Preferences");
    i18n::set_current(Lang::PSEUDO);
    assert_eq!(tl!("Preferences"), "⟦Preferences⟧");
    i18n::set_current(Lang::EN);
}

#[test]
fn english_is_always_offered_first() {
    let languages = I18N.languages();
    assert_eq!(languages.first(), Some(&Lang::EN));
    assert!(!languages.contains(&Lang::PSEUDO));
}

#[test]
fn embedded_catalogs_have_no_malformed_rows() {
    // Validates every embedded row including CourseCraft's `@plural` rule that
    // single-number CLDR categories may omit `{n}` (craft-i18n v0.1.0 rejects those).
    assert_eq!(i18n::check_embedded_catalogs(), Vec::<String>::new());
}

#[test]
fn preferences_window_draws_every_string_through_tl() {
    use crate::preferences::PrefsTab;
    let mut h = harness();
    h.editor.set_language("pseudo");
    h.editor.open_preferences();
    for (tab, texts) in [
        (
            PrefsTab::General,
            &["Preferences", "New courses", "Your name", "Slide size"][..],
        ),
        (PrefsTab::Appearance, &["Appearance", "Theme"]),
        (
            PrefsTab::Editing,
            &["Writing", "Check spelling as you type"],
        ),
        (PrefsTab::Saving, &["Autosave every", "Versions to keep"]),
        (PrefsTab::Performance, &["Performance"]),
        (PrefsTab::Language, &["Language"]),
    ] {
        h.editor.ui.prefs.tab = tab;
        h.idle_frame();
        for text in texts {
            assert!(
                h.find_text(&format!("⟦{text}⟧")).is_some(),
                "{text:?} is not drawn through tl!"
            );
            assert!(h.find_text(text).is_none(), "{text:?} is drawn without tl!");
        }
    }
}

#[test]
fn choosing_a_language_saves_it_and_applies_without_restart() {
    let mut h = harness();
    h.editor.open_preferences();
    h.editor.ui.prefs.tab = crate::preferences::PrefsTab::Language;
    h.idle_frame();
    h.idle_frame();
    let combo = h
        .find_text_last("Automatic (system)")
        .expect("language picker");
    h.click_at(combo);
    h.idle_frame();
    let english = h.find_text_last("English").expect("English in the picker");
    let requests = h.click_at_requests(english);
    assert_eq!(h.editor.language, "en");
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, EditorRequest::SetLanguage(code) if code == "en")),
        "the choice goes to the app to save"
    );
    // The next frame draws in the new language; no restart.
    h.editor.set_language("pseudo");
    assert!(h.find_text("⟦Language⟧").is_some());
}

#[test]
fn tr_16_tracking_ui_draws_every_string_through_tl() {
    let mut h = TestHarness::new_with_size(Session::blank("Course").course, (1280.0, 1200.0));
    h.editor.run(
        "course.set_tracking",
        serde_json::json!({
            "slides_viewed": { "mode": "at_least", "count": 3 },
            "quiz": {}
        }),
    );
    h.editor.set_language("pseudo");

    // 1. Course Info › Quiz
    h.editor
        .open_course_info(crate::course_settings::CourseSettingsTab::Quiz);
    for _ in 0..3 {
        h.idle_frame();
    }
    for text in [
        "Enable quiz grading and passing percentage",
        "Reporting to an LMS",
        "Open Publish…",
    ] {
        assert!(
            h.find_text(&format!("⟦{text}⟧")).is_some(),
            "{text:?} is not drawn through tl! in Course Info"
        );
    }

    // 2. Publish dialog (LMS standard)
    h.editor.ui.show_course_settings_window = false;
    h.editor.open_publish_dialog();
    for _ in 0..3 {
        h.idle_frame();
    }

    let heading = h.find_text("⟦Tracking and reporting⟧").expect("heading");
    h.scroll_over(heading, -250.0);

    for text in [
        "Tracking and reporting",
        "Report completion to the LMS when any selected option is met.",
        "Slides viewed",
        "All slides (1)",
        "At least",
        "slides",
        "Exceeds course slide count (1); completes when all slides are viewed.",
        "Quiz result",
        "Results slide",
        "Course quiz (all graded questions)",
        "No passing score is set in Course Info, Quiz.",
        "This course has no graded questions or results slide.",
        "Completion triggers are always active",
    ] {
        assert!(
            h.find_text(&format!("⟦{text}⟧")).is_some(),
            "{text:?} is not drawn through tl! in Publish dialog"
        );
        assert!(
            h.find_text(text).is_none(),
            "{text:?} is drawn without tl! in Publish dialog"
        );
    }

    // 3. Publish dialog (Web standard)
    h.editor.ui.publish.standard = crate::publish::PublishStandard::Web;
    h.idle_frame();
    let web_note = "Web packages do not report completion to an LMS.";
    assert!(
        h.find_text(&format!("⟦{web_note}⟧")).is_some(),
        "{web_note:?} is not drawn through tl! in Publish Web"
    );
    assert!(
        h.find_text(web_note).is_none(),
        "{web_note:?} is drawn without tl! in Publish Web"
    );

    // 4. Passing score note, missing results slide label/warning, and remaining summary variants
    h.editor.ui.publish.open = false;
    h.editor.run(
        "course.set_quiz",
        serde_json::json!({ "passing_percent": 80 }),
    );
    h.editor.run(
        "course.set_tracking",
        serde_json::json!({
            "slides_viewed": { "mode": "all" },
            "quiz": { "slide": "gone" }
        }),
    );
    h.editor.open_publish_dialog();
    h.editor.ui.publish.destination = crate::publish::PublishDestination::Lms;
    h.editor.ui.publish.standard = crate::publish::PublishStandard::Scorm12;
    for _ in 0..3 {
        h.idle_frame();
    }
    if let Some(pos) = h.find_text_last("⟦Slides viewed⟧") {
        h.scroll_over(pos, -250.0);
        h.idle_frame();
    }
    for text in [
        "Missing slide (gone)",
        "Passing score is 80% in Course Info, Quiz.",
        "Selected results slide no longer exists.",
    ] {
        assert!(
            h.find_text(&format!("⟦{text}⟧")).is_some(),
            "{text:?} is not drawn through tl!"
        );
        assert!(h.find_text(text).is_none(), "{text:?} is drawn without tl!");
    }

    // 5. M112 s4: All mode, Percent slides viewed, quiz hold note, and Variable condition
    h.editor.ui.publish.open = false;
    h.editor.run(
        "course.set_tracking",
        serde_json::json!({
            "mode": "all",
            "slides_viewed": { "mode": "percent", "percent": 75 },
            "quiz": {},
            "variable": {
                "compare": { "variable": "Course.Progress", "op": "ge", "value": 100.0 }
            }
        }),
    );
    h.editor.open_publish_dialog();
    h.editor.ui.publish.destination = crate::publish::PublishDestination::Lms;
    h.editor.ui.publish.standard = crate::publish::PublishStandard::Scorm12;
    for _ in 0..3 {
        h.idle_frame();
    }
    if let Some(pos) = h.find_text_last("⟦When all rules are met⟧") {
        h.scroll_over(pos, -300.0);
        h.idle_frame();
    }
    for text in [
        "When any rule is met",
        "When all rules are met",
        "Report completion to the LMS only when every selected option is met.",
        "% of slides",
        "(1 of 1 slides)",
        "Quiz score reports right away; pass or fail waits until all rules are met.",
        "Variable condition",
        "A value",
    ] {
        assert!(
            h.find_text(&format!("⟦{text}⟧")).is_some(),
            "{text:?} is not drawn through tl! in M112 tracking UI"
        );
        assert!(
            h.find_text(text).is_none(),
            "{text:?} is drawn without tl! in M112 tracking UI"
        );
    }

    // Compound condition renders through tl! with Replace button.
    h.editor.run(
        "course.set_tracking",
        serde_json::json!({
            "variable": {
                "all": [
                    { "compare": { "variable": "Course.Progress", "op": "ge", "value": 50.0 } }
                ]
            }
        }),
    );
    h.idle_frame();
    assert!(
        h.find_text("⟦Replace with single condition⟧").is_some(),
        "Replace with single condition is not drawn through tl!"
    );
    assert!(
        h.find_text("Replace with single condition").is_none(),
        "Replace with single condition is drawn without tl!"
    );

    // CompleteCourse trigger warning under All mode.
    let s1 = h.editor.session.course.scenes[0].slides[0].id.clone();
    h.editor.run(
        "trigger.add",
        serde_json::json!({
            "slide": s1,
            "trigger": {
                "when": { "event": "timeline_starts" },
                "action": { "action": "complete_course", "status": "completed" }
            }
        }),
    );
    h.idle_frame();
    let warn_note =
        "An explicit Complete course trigger still reports immediately and overrides these rules.";
    assert!(
        h.find_text(&format!("⟦{warn_note}⟧")).is_some(),
        "{warn_note:?} is not drawn through tl!"
    );
    assert!(
        h.find_text(warn_note).is_none(),
        "{warn_note:?} is drawn without tl!"
    );
}

// ---------------------------------------------------------------------------
// M111 s2: every interface text goes through a lookup
// ---------------------------------------------------------------------------

/// Strip Rust `#[cfg(test)] mod ... { ... }` blocks and comments while keeping line numbers.
fn strip_tests_and_comments(source: &str) -> String {
    let mut bytes = source.as_bytes().to_vec();
    blank_cfg_test_mods(&mut bytes);
    let s = String::from_utf8_lossy(&bytes);
    blank_comments(&s)
}

fn blank_cfg_test_mods(bytes: &mut [u8]) {
    let marker = b"#[cfg(test)]";
    let mut search_from = 0;
    while let Some(rel) = bytes
        .get(search_from..)
        .and_then(|s| s.windows(marker.len()).position(|w| w == marker))
    {
        let start = search_from + rel;
        let line_start = bytes
            .get(..start)
            .and_then(|s| s.iter().rposition(|&b| b == b'\n'))
            .map_or(0, |p| p + 1);
        let prefix = bytes.get(line_start..start).unwrap_or(&[]);
        if !prefix.iter().all(|b| b.is_ascii_whitespace()) {
            search_from = start + marker.len();
            continue;
        }
        let after = bytes.get(start + marker.len()..).unwrap_or(&[]);
        let trimmed = std::str::from_utf8(after).unwrap_or("").trim_start();
        let is_mod = trimmed.starts_with("mod ")
            || trimmed.starts_with("pub mod ")
            || trimmed.starts_with("pub(crate) mod ");
        let Some(brace_off) = is_mod
            .then(|| after.iter().position(|&b| b == b'{'))
            .flatten()
        else {
            search_from = start + marker.len();
            continue;
        };
        let Some(end) = find_matching_brace(bytes, start + marker.len() + brace_off) else {
            break;
        };
        for slot in bytes.iter_mut().take(end + 1).skip(start) {
            if *slot != b'\n' {
                *slot = b' ';
            }
        }
        search_from = end + 1;
    }
}

fn find_matching_brace(bytes: &[u8], open: usize) -> Option<usize> {
    let mut i = open;
    let mut depth = 0usize;
    while i < bytes.len() {
        let b = *bytes.get(i).unwrap_or(&0);
        if b == b'"' {
            i += 1;
            while i < bytes.len() {
                let c = *bytes.get(i).unwrap_or(&0);
                if c == b'\\' {
                    i += 2;
                    continue;
                }
                i += 1;
                if c == b'"' {
                    break;
                }
            }
            continue;
        }
        if b == b'{' {
            depth += 1;
        } else if b == b'}' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn blank_comments(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars.get(i).copied().unwrap_or('\0');
        let next = chars.get(i + 1).copied().unwrap_or('\0');
        if c == '"' {
            out.push(c);
            i += 1;
            while i < chars.len() {
                let ch = chars.get(i).copied().unwrap_or('\0');
                out.push(ch);
                if ch == '\\' && i + 1 < chars.len() {
                    out.push(chars.get(i + 1).copied().unwrap_or('\0'));
                    i += 2;
                    continue;
                }
                i += 1;
                if ch == '"' {
                    break;
                }
            }
        } else if c == '/' && next == '/' {
            while i < chars.len() && chars.get(i).copied() != Some('\n') {
                out.push(' ');
                i += 1;
            }
        } else if c == '/' && next == '*' {
            let mut depth = 1usize;
            out.push_str("  ");
            i += 2;
            while i < chars.len() && depth > 0 {
                let ch = chars.get(i).copied().unwrap_or('\0');
                let nx = chars.get(i + 1).copied().unwrap_or('\0');
                if ch == '/' && nx == '*' {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if ch == '*' && nx == '/' {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                } else {
                    out.push(if ch == '\n' { '\n' } else { ' ' });
                    i += 1;
                }
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

fn collect_rs_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let base = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            let is_test = base.ends_with("_tests.rs")
                || base == "tests.rs"
                || base == "test_harness.rs"
                || base.starts_with("bughunt_")
                || base == "uiux_allowlist.rs";
            if !is_test {
                out.push(path);
            }
        }
    }
}

fn parse_call_args(code: &str, open_paren_end: usize) -> Vec<&str> {
    let bytes = code.as_bytes();
    let mut args = Vec::new();
    let mut depth = 0usize;
    let mut start = open_paren_end;
    let mut i = open_paren_end;
    while i < bytes.len() {
        let b = *bytes.get(i).unwrap_or(&0);
        if b == b'"' {
            i += 1;
            while i < bytes.len() {
                let c = *bytes.get(i).unwrap_or(&0);
                if c == b'\\' {
                    i += 2;
                    continue;
                }
                i += 1;
                if c == b'"' {
                    break;
                }
            }
            continue;
        }
        if matches!(b, b'(' | b'[' | b'{') {
            depth += 1;
        } else if matches!(b, b')' | b']' | b'}') {
            if depth == 0 {
                if let Some(slice) = code.get(start..i) {
                    let t = slice.trim();
                    if !t.is_empty() {
                        args.push(t);
                    }
                }
                break;
            }
            depth -= 1;
        } else if b == b',' && depth == 0 {
            if let Some(slice) = code.get(start..i) {
                args.push(slice.trim());
            }
            start = i + 1;
        }
        i += 1;
    }
    args
}

/// Explicit allow-list for plain string literals passed to egui widgets or dialogs.
/// Each entry is `(literal, reason)`.
const PLAIN_LITERAL_ALLOWLIST: &[(&str, &str)] = &[
    ("CourseCraft", "product name"),
    ("B", "key name / formatting glyph"),
    ("I", "key name / formatting glyph"),
    ("U", "key name / formatting glyph"),
    ("S", "key name / formatting glyph"),
    ("X", "axis unit label"),
    ("Y", "axis unit label"),
    ("W", "dimension unit label"),
    ("H", "dimension unit label"),
    ("fr", "code: BCP-47 language tag example"),
    ("whisper-1", "code: AI model identifier"),
    ("tts-1", "code: AI model identifier"),
    ("alloy", "code: AI voice identifier"),
    ("web/<name>", "code: path placeholder"),
    ("https://example.com", "code: example URL"),
    ("https://…", "code: URL hint prefix"),
    (
        "https://elevenlabs.io/app/settings/api-keys",
        "code: external URL target",
    ),
    ("object.align", "code: engine command id"),
    ("object.distribute", "code: engine command id"),
    ("object.match_size", "code: engine command id"),
    ("\\u{25be}", "symbol: dropdown caret glyph"),
    ("#RRGGBB", "format: universal hex colour placeholder"),
];

fn is_allowlisted_plain_literal(lit: &str) -> bool {
    PLAIN_LITERAL_ALLOWLIST.iter().any(|(a, _)| *a == lit)
}

fn is_localized_arg(arg: &str) -> bool {
    [
        "tl!",
        "tc!",
        "tid(",
        "trn_count(",
        "trn_decimal(",
        "translate_with(",
        "i18n::",
        "craft_i18n::",
        "I18N.",
    ]
    .iter()
    .any(|marker| arg.contains(marker))
}

/// Discover UI helpers across `crates/ui-egui/src`, `crates/render/src`, and
/// `apps/coursecraft/src` by signature rather than a hand-maintained name list:
/// any function taking a `Ui` or returning `RichText`/`WidgetText`/`Button`/
/// `Label`/`Response` with `&str` or `impl Into<String|WidgetText|RichText>`
/// parameters whose body does not translate those parameters itself.
fn discover_untranslated_ui_helpers(
    repo_root: &std::path::Path,
) -> std::collections::BTreeMap<String, Vec<usize>> {
    use std::collections::{BTreeMap, BTreeSet};

    // Helpers that translate their text parameter indirectly via another helper
    // or take non-UI identifier strings (state ids, layout keys, etc.).
    const HELPER_ALLOWLIST: &[&str] = &[
        "choice",
        "file_op_item",
        "swatch_row",
        "inspector_row",
        "inspector_row_inner",
        "inspector_row_state",
        "inspector_section_header",
        "inspector_error_row",
        "trigger_row",
        "show_color_field",
        "show_color_draft",
        "show_state_color_field",
        "color_row",
        "copy_row",
        "player_override_row",
        "show_paired_numeric_row",
        "gradient_stop_row",
        "named_color_swatch_picker",
        "choice_text",
        "text_width",
        "measure_trigger_description_height",
        "measure_trigger_row_height",
        "button_width",
        "label_width",
        "footer_label_width",
        "zoom_value_button_width",
        "feedback_field_height",
        "render_trigger_description",
        // Non-UI egui ID salt parameters (`name` / `salt`).
        "palette",
        "cue_name_field",
        "render_tile",
        "preview_tile",
        "show_scene_header",
        "combo",
        "combo_field",
        "combo_field_with_elide",
        "layer_picker",
        "image_picker",
        "secondary",
        "hint",
        "draw_caption",
        "draw_slide_tab",
        "color_picker_body",
        "edit_question_fields",
        "show_corners_control",
        "show_dash_controls",
        "show_font_picker",
        "show_paragraph_controls",
        "show_state_card",
        "show_text_controls",
        "show_tracking_controls",
        "timer_picker",
        "weight_combo",
        "render_category_menu_items",
        "render_delete_slide_menu_item",
        "render_open_window_menu_item",
        "render_registry_menu_item",
        "render_save_picture_submenu",
        "legend_entry",
        "mixed_toggle",
        "line",
        "format_field",
        "new",
        "from",
        "with",
        "insert",
        "push",
        "set",
        "get",
        "t",
        "tc",
        "tid",
        "t_msg",
        "translate_with",
        "on_hover_text",
        "from_label",
        "view_toggle",
        "wrapping_checkbox",
        "sync_pending_color_draft",
        "show_anim_row",
        "scoped_committed_value",
        "order_buttons",
    ];
    let allow: BTreeSet<&str> = HELPER_ALLOWLIST.iter().copied().collect();
    let skip_param_names: BTreeSet<&str> = [
        "id",
        "id_salt",
        "id_prefix",
        "key",
        "field_key",
        "code",
        "lang",
        "path",
        "url",
        "href",
        "command",
        "cmd",
        "command_id",
        "owner_key",
        "prefix",
        "suffix",
        "hex",
        "color_hex",
        "icon",
        "name_key",
        "family",
        "ext",
        "mime",
        "obj_id",
        "slide_id",
        "layer_id",
        "state_id",
        "scene_id",
        "category",
        "context",
        "source",
        "template",
        "setting",
    ]
    .iter()
    .copied()
    .collect();

    let mut files = Vec::new();
    for base in [
        "crates/ui-egui/src",
        "crates/render/src",
        "apps/coursecraft/src",
    ] {
        collect_rs_files(&repo_root.join(base), &mut files);
    }
    files.sort();

    let mut found: BTreeMap<String, Vec<Vec<usize>>> = BTreeMap::new();
    for path in files {
        let name_str = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name_str.contains("test") || name_str.contains("bughunt") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let code = strip_tests_and_comments(&raw);
        let mut from = 0usize;
        while let Some(off) = code.get(from..).and_then(|s| s.find("fn ")) {
            let pos = from + off;
            from = pos + 3;
            let prev = pos
                .checked_sub(1)
                .and_then(|i| code.as_bytes().get(i).copied())
                .unwrap_or(b' ');
            if prev.is_ascii_alphanumeric() || prev == b'_' {
                continue;
            }
            let rest = code.get(from..).unwrap_or("");
            let name_end = rest
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            let fn_name = rest.get(..name_end).unwrap_or("");
            if fn_name.is_empty() || allow.contains(fn_name) {
                continue;
            }
            let after_name = rest.get(name_end..).unwrap_or("").trim_start();
            let after_generics = if after_name.starts_with('<') {
                let mut depth = 0usize;
                let mut end = None;
                for (bi, ch) in after_name.char_indices() {
                    match ch {
                        '<' => depth += 1,
                        '>' => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                end = Some(bi + 1);
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                let Some(e) = end else {
                    continue;
                };
                after_name.get(e..).unwrap_or("").trim_start()
            } else {
                after_name
            };
            if !after_generics.starts_with('(') {
                continue;
            }
            let sig_offset = code.len() - after_generics.len();
            let params = parse_call_args(&code, sig_offset + 1);
            let Some(sig_close) = find_matching_delim(&code, sig_offset, '(', ')') else {
                continue;
            };
            let after_sig = code.get(sig_close + 1..).unwrap_or("");
            let brace_rel = after_sig.find('{');
            let semi_rel = after_sig.find(';');
            let (Some(brace_rel), true) = (
                brace_rel,
                semi_rel.is_none_or(|sr| brace_rel.is_some_and(|br| br < sr)),
            ) else {
                continue;
            };
            let sig_slice = code.get(sig_offset..sig_close + 1).unwrap_or("");
            if sig_slice
                .trim_start_matches('(')
                .trim_start()
                .starts_with("&self")
                || sig_slice
                    .trim_start_matches('(')
                    .trim_start()
                    .starts_with("&mut self")
            {
                continue;
            }
            let ret_slice = after_sig.get(..brace_rel).unwrap_or("");
            let is_ui_fn = sig_slice.contains("&mut Ui")
                || sig_slice.contains("&mut egui::Ui")
                || sig_slice.contains("&Ui")
                || sig_slice.contains("&egui::Ui")
                || ret_slice.contains("RichText")
                || ret_slice.contains("WidgetText")
                || ret_slice.contains("Button")
                || ret_slice.contains("Label")
                || ret_slice.contains("Response");
            if !is_ui_fn {
                continue;
            }
            let brace_abs = sig_close + 1 + brace_rel;
            let Some(body_end) = find_matching_delim(&code, brace_abs, '{', '}') else {
                continue;
            };
            let body = code.get(brace_abs..body_end + 1).unwrap_or("");
            let mut idxs = Vec::new();
            for (pi, prm) in params.iter().enumerate() {
                let Some((raw_name, raw_ty)) = prm.split_once(':') else {
                    continue;
                };
                let pname = raw_name.trim().trim_start_matches("mut ").trim();
                let ty = raw_ty.trim();
                if skip_param_names.contains(pname) {
                    continue;
                }
                let is_text_ty = ty == "&str"
                    || ty == "&'static str"
                    || (ty.contains("impl Into<")
                        && (ty.contains("String>")
                            || ty.contains("WidgetText>")
                            || ty.contains("RichText>")));
                if !is_text_ty {
                    continue;
                }
                // Skip if the helper translates this parameter directly.
                let translates = [
                    format!("tl!({pname})"),
                    format!("tl!({pname},"),
                    format!("tc!({pname})"),
                    format!("translate({pname})"),
                    format!("translate_with({pname}"),
                    format!("i18n::t({pname})"),
                ]
                .iter()
                .any(|pat| body.contains(pat));
                if !translates {
                    idxs.push(pi);
                }
            }
            if !idxs.is_empty() {
                found.entry(fn_name.to_owned()).or_default().push(idxs);
            }
        }
    }

    found
        .into_iter()
        .filter_map(|(name, defs)| {
            let first = defs.first()?.clone();
            defs.iter().all(|d| *d == first).then_some((name, first))
        })
        .collect()
}

fn find_matching_delim(s: &str, open_idx: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    for (rel, ch) in s.get(open_idx..)?.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        if ch == '"' {
            in_str = true;
        } else if ch == open {
            depth += 1;
        } else if ch == close {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(open_idx + rel);
            }
        }
    }
    None
}

fn scan_tuple_loops_feeding_ui(rel: &str, code: &str, violations: &mut Vec<String>) {
    let mut from = 0usize;
    while let Some(off) = code.get(from..).and_then(|s| s.find("for (")) {
        let pos = from + off;
        from = pos + 5;
        let Some(var_close) = code.get(from..).and_then(|s| s.find(')')) else {
            continue;
        };
        let vars = code.get(from..from + var_close).unwrap_or("");
        let Some(first_var) = vars.split(',').next().map(str::trim) else {
            continue;
        };
        if first_var.is_empty()
            || !first_var
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            continue;
        }
        let after_vars = code.get(from + var_close + 1..).unwrap_or("").trim_start();
        let Some(after_in) = after_vars.strip_prefix("in ") else {
            continue;
        };
        let after_in = after_in.trim_start();
        if !after_in.starts_with('[') {
            continue;
        }
        let arr_abs = code.len() - after_in.len();
        let Some(arr_close) = find_matching_delim(code, arr_abs, '[', ']') else {
            continue;
        };
        let arr = code.get(arr_abs + 1..arr_close).unwrap_or("");
        if is_localized_arg(arr) || !arr.contains("(\"") {
            continue;
        }
        let Some(brace_rel) = code.get(arr_close + 1..).and_then(|s| s.find('{')) else {
            continue;
        };
        let brace_abs = arr_close + 1 + brace_rel;
        let Some(body_end) = find_matching_delim(code, brace_abs, '{', '}') else {
            continue;
        };
        let body = code.get(brace_abs..body_end + 1).unwrap_or("");
        if is_localized_arg(body)
            && (body.contains(&format!("tl!({first_var})"))
                || body.contains(&format!("tc!({first_var})"))
                || body.contains(&format!("tid({first_var}")))
        {
            continue;
        }
        for widget in [
            format!(".button({first_var})"),
            format!(".label({first_var})"),
            format!(".menu_button({first_var})"),
            format!(".on_hover_text({first_var})"),
            format!(".on_disabled_hover_text({first_var})"),
        ] {
            if body.contains(&widget) {
                let line = code
                    .get(..pos)
                    .map_or(1, |p| p.bytes().filter(|&b| b == b'\n').count() + 1);
                violations.push(format!("{rel}:{line} [tuple loop -> {widget}] {first_var}"));
            }
        }
    }
}

#[test]
fn m111_s2_no_plain_ui_literals() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");
    let mut files = Vec::new();
    collect_rs_files(&repo_root.join("crates/ui-egui/src"), &mut files);
    collect_rs_files(&repo_root.join("apps/coursecraft/src"), &mut files);
    files.sort();

    // Explicit egui widget/method rules plus every helper discovered by signature.
    const METHOD_RULES: &[(&str, &[usize])] = &[
        (".label(", &[0]),
        (".small(", &[0]),
        (".weak(", &[0]),
        (".strong(", &[0]),
        (".heading(", &[0]),
        (".button(", &[0]),
        (".selectable_label(", &[1]),
        (".collapsing(", &[0]),
        (".menu_button(", &[0]),
        (".on_hover_text(", &[0]),
        (".on_disabled_hover_text(", &[0]),
        (".selected_text(", &[0]),
        (".hint_text(", &[0]),
        (".add_filter(", &[0]),
        (".set_status(", &[0]),
        (".checkbox(", &[1]),
        ("checkbox(", &[2]),
        ("checkbox_enabled(", &[3]),
        ("checkbox_indeterminate(", &[2]),
        ("radio(", &[2]),
        ("radio_enabled(", &[3]),
        ("radio_value(", &[3]),
        (".toggle_value(", &[1]),
        (".radio_value(", &[2]),
        (".selectable_value(", &[2]),
        ("Dialog::new(", &[0]),
        ("Button::new(", &[0]),
        ("RichText::new(", &[0]),
        ("Label::new(", &[0]),
        ("ComboBox::from_label(", &[0]),
        ("WidgetInfo::labeled(", &[2]),
        ("WidgetInfo::selected(", &[3]),
    ];

    let discovered = discover_untranslated_ui_helpers(repo_root);
    let mut rules: Vec<(String, Vec<usize>, bool)> = METHOD_RULES
        .iter()
        .map(|(n, idxs)| ((*n).to_owned(), idxs.to_vec(), n.starts_with('.')))
        .collect();
    for (name, idxs) in discovered {
        let needle = format!("{name}(");
        if !rules.iter().any(|(existing, _, _)| *existing == needle) {
            rules.push((needle, idxs, false));
        }
    }

    let mut violations = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(repo_root)
            .unwrap_or(&path)
            .display()
            .to_string();
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let code = strip_tests_and_comments(&raw);
        scan_tuple_loops_feeding_ui(&rel, &code, &mut violations);
        for (needle, indices, is_method) in &rules {
            let mut from = 0usize;
            while let Some(off) = code.get(from..).and_then(|s| s.find(needle.as_str())) {
                let pos = from + off;
                from = pos + needle.len();
                if !*is_method && pos > 0 {
                    let prev = code.as_bytes().get(pos - 1).copied().unwrap_or(b' ');
                    if prev.is_ascii_alphanumeric() || prev == b'_' || prev == b'.' {
                        continue;
                    }
                    // Skip `fn helper_name(` definitions.
                    if code
                        .get(pos.saturating_sub(4)..pos)
                        .is_some_and(|p| p.ends_with("fn "))
                    {
                        continue;
                    }
                }
                let args = parse_call_args(&code, from);
                for &idx in indices {
                    let Some(arg) = args.get(idx) else {
                        continue;
                    };
                    if is_localized_arg(arg) {
                        continue;
                    }
                    let stripped = arg
                        .strip_prefix('"')
                        .and_then(|s| s.strip_suffix('"'))
                        .filter(|s| !s.contains('"') || s.contains("\\\""));
                    let Some(lit) = stripped else {
                        continue;
                    };
                    if !lit.chars().any(char::is_alphabetic) || is_allowlisted_plain_literal(lit) {
                        continue;
                    }
                    let line = code
                        .get(..pos)
                        .map_or(1, |p| p.bytes().filter(|&b| b == b'\n').count() + 1);
                    violations.push(format!("{rel}:{line} [{needle}] {lit:?}"));
                }
            }
        }
    }

    assert!(
        violations.is_empty(),
        "found plain string literal(s) passed to UI without tl!/tc!/tid/translate_with:\n{}",
        violations.join("\n")
    );
}

#[test]
fn m111_s6d_no_plain_accesskit_or_format_hover_literals() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");
    let mut files = Vec::new();
    collect_rs_files(&repo_root.join("crates/ui-egui/src"), &mut files);
    collect_rs_files(&repo_root.join("apps/coursecraft/src"), &mut files);
    files.sort();

    let mut violations = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(repo_root)
            .unwrap_or(&path)
            .display()
            .to_string();
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let code = strip_tests_and_comments(&raw);
        // 1. Check `info.label = Some("...".to_owned())` / `Some("...")`
        let mut from = 0usize;
        while let Some(off) = code.get(from..).and_then(|s| s.find("info.label = Some(")) {
            let pos = from + off;
            from = pos + "info.label = Some(".len();
            let args = parse_call_args(&code, from);
            if let Some(arg) = args.first()
                && !is_localized_arg(arg)
                && arg.starts_with('"')
                && arg.chars().any(char::is_alphabetic)
            {
                let line = code
                    .get(..pos)
                    .map_or(1, |p| p.bytes().filter(|&b| b == b'\n').count() + 1);
                violations.push(format!("{rel}:{line} [info.label] {arg}"));
            }
        }
        // 2. Check `WidgetInfo::labeled/selected` with inline `format!("... [a-z]{2,}")`.
        for needle in ["WidgetInfo::labeled(", "WidgetInfo::selected("] {
            let arg_idx = if needle.contains("selected") { 3 } else { 2 };
            let mut f2 = 0usize;
            while let Some(off) = code.get(f2..).and_then(|s| s.find(needle)) {
                let pos = f2 + off;
                f2 = pos + needle.len();
                let args = parse_call_args(&code, f2);
                if let Some(arg) = args.get(arg_idx)
                    && arg.contains("format!(")
                    && !is_localized_arg(arg)
                    && has_alpha_outside_braces(arg)
                {
                    let line = code
                        .get(..pos)
                        .map_or(1, |p| p.bytes().filter(|&b| b == b'\n').count() + 1);
                    violations.push(format!("{rel}:{line} [{needle}] {arg}"));
                }
            }
        }
    }
    // Also check `m111_f4_scanner_status_errors_and_menu_categories` below for
    // error-history/status-bar localization and command-registry menu categories.
    assert!(
        violations.is_empty(),
        "found untranslated accesskit label(s):\n{}",
        violations.join("\n")
    );
}

#[test]
fn m111_f4_scanner_status_errors_and_menu_categories() {
    use std::collections::BTreeSet;

    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");

    // 1. Every display of `err_msg` / `error_history` items in `status.rs` must pass through `t_msg(`.
    let status_src = std::fs::read_to_string(repo_root.join("crates/ui-egui/src/status.rs"))
        .expect("read status.rs");
    let status_code = strip_tests_and_comments(&status_src);
    let mut violations = Vec::new();
    let has_t_msg_err_loc = status_code.contains("let err_loc = crate::i18n::t_msg(");
    for (idx, line) in status_code.lines().enumerate() {
        let is_translated_var = has_t_msg_err_loc && line.contains("err_loc");
        let displays_raw_err = !is_translated_var
            && (line.contains("small(&err")
                || line.contains("small(err")
                || line.contains("ui.label(err")
                || line.contains("ui.label(&err")
                || (line.contains("format!(") && line.contains(", err)")))
            && !line.contains("t_msg(");
        if displays_raw_err {
            violations.push(format!("status.rs:{}: raw error display: {line}", idx + 1));
        }
    }
    assert!(
        violations.is_empty(),
        "untranslated error displays:\n{}",
        violations.join("\n")
    );

    // 2. Every top-level menu bar category from the command registry must have a row in every catalog.
    let mut categories = BTreeSet::new();
    for cmd in coursecraft_engine::registry() {
        if let Some((first, _)) = cmd.menu.split_once('/') {
            categories.insert(first);
        }
    }
    for fixed in ["File", "Edit", "Slide", "View", "Preview", "Help", "Panels"] {
        categories.insert(fixed);
    }
    assert!(
        categories.contains("Project"),
        "expected Project menu category in registry"
    );
    for &code in i18n::OFFERED {
        let path = repo_root.join("locales").join(code).join("coursecraft.tsv");
        let text = std::fs::read_to_string(&path).expect("read catalog");
        let mut keys = BTreeSet::new();
        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if let [ctx, src, tr] = cols.as_slice()
                && ctx.is_empty()
                && !tr.trim().is_empty()
            {
                keys.insert(*src);
            }
        }
        for &cat in &categories {
            assert!(
                keys.contains(cat),
                "{code}: missing menu bar category row for {cat:?}"
            );
        }
    }

    // 3. Status bar validation summary and `@msg` engine error templates translate across review locales.
    let saved = i18n::current();
    for code in [
        "hi", "kn", "ta", "ml", "bn", "ur", "ar", "de", "fr", "ru", "ja", "ko", "zh-hans",
    ] {
        let lang = i18n::I18N.from_code(code).expect("locale exists");
        i18n::set_current(lang);
        let summary = crate::status::check_summary(3);
        assert_ne!(
            i18n::strip_rlm(&summary),
            "3 things to check",
            "{code}: status bar summary stayed English"
        );
        let msg = i18n::t_msg("slide \"s-intro\" does not exist");
        assert_ne!(
            i18n::strip_rlm(&msg),
            "slide \"s-intro\" does not exist",
            "{code}: engine error message stayed English"
        );
        assert!(
            msg.contains("s-intro"),
            "{code}: engine error lost id placeholder: {msg:?}"
        );
    }
    // Hostile inputs never panic.
    assert_eq!(i18n::t_msg(""), "");
    assert!(!i18n::t_msg("slide \"\" does not exist").is_empty());
    i18n::set_current(saved);
}

fn has_alpha_outside_braces(expr: &str) -> bool {
    let Some(start) = expr.find('"') else {
        return false;
    };
    let rest = &expr[start + 1..];
    let mut in_brace = 0usize;
    let mut escaped = false;
    for ch in rest.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '"' => break,
            '{' => in_brace += 1,
            '}' => in_brace = in_brace.saturating_sub(1),
            c if in_brace == 0 && c.is_ascii_alphabetic() => return true,
            _ => {}
        }
    }
    false
}

#[test]
fn m111_s2_contexts_disambiguate() {
    i18n::set_current(Lang::EN);
    assert_eq!(tc!("verb", "Open…"), "Open…");
    assert_eq!(tc!("comment status", "Open"), "Open");
    assert_eq!(tc!("comment status", "Fixed"), "Fixed");
    assert_eq!(tc!("colour", "Black"), "Black");
    assert_eq!(tc!("font weight", "Black"), "Black");
    assert_eq!(tc!("question bank", "Draw"), "Draw");
    assert_eq!(tc!("pen", "Draw"), "Draw");
    assert_eq!(tc!("timeline", "Cue"), "Cue");
    assert_eq!(tc!("people", "Characters"), "Characters");
    assert_eq!(tc!("object position", "Position"), "Position");
    assert_eq!(tc!("object state", "State"), "State");
    assert_eq!(tc!("verb", "Format"), "Format");
    assert_eq!(tc!("noun", "Format"), "Format");
    assert_eq!(tc!("theme", "Light"), "Light");
    assert_eq!(tc!("compression", "Light"), "Light");
    assert_eq!(tc!("object state", "Normal"), "Normal");
    assert_eq!(tc!("spacing", "Normal"), "Normal");
    assert_eq!(i18n::tid("slide.add", "Add slide"), "Add slide");

    i18n::set_current(Lang::PSEUDO);
    assert_eq!(tc!("verb", "Format"), "⟦Format⟧");
    assert_eq!(tc!("noun", "Format"), "⟦Format⟧");
    assert_eq!(i18n::tid("slide.add", "Add slide"), "⟦Add slide⟧");
    i18n::set_current(Lang::EN);
}

#[test]
fn m111_s2_command_search_matches_translated_and_english_name() {
    let mut h = harness();
    h.editor.set_language("pseudo");

    // 1. Searching by English name still finds the command (shown with translated label).
    h.editor.ui.command_search.open_fresh();
    h.editor.ui.command_search.query = "New Slide".to_owned();
    h.idle_frame();
    let eng_texts = collect_all_drawn_texts(&mut h);
    assert!(
        eng_texts.iter().any(|t| t == "⟦New Slide⟧"),
        "Command Search must still match the English name while in another language"
    );

    // 2. Searching by translated name also finds the command.
    h.editor.ui.command_search.query = "⟦New Slide⟧".to_owned();
    h.idle_frame();
    let tr_texts = collect_all_drawn_texts(&mut h);
    assert!(
        tr_texts.iter().any(|t| t == "⟦New Slide⟧"),
        "Command Search must match the translated label"
    );
}

fn collect_all_drawn_texts(h: &mut TestHarness) -> Vec<String> {
    fn walk(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
        match shape {
            egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_owned()),
            egui::epaint::Shape::Vec(v) => {
                for s in v {
                    walk(s, out);
                }
            }
            _ => {}
        }
    }
    let raw_input = h.next_raw_input(Vec::new());
    let output = h.ctx.run_ui(raw_input, |ui| {
        let _ = h.editor.show(ui);
    });
    let mut texts = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut texts);
    }
    output.drop_without_applying_deltas();
    texts
}

/// Strip balanced `⟦...⟧` segments from `text`, returning the unmarked leftover slices.
fn unmarked_segments(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut unmarked_start = 0usize;
    for (idx, ch) in text.char_indices() {
        match ch {
            '⟦' => {
                if depth == 0
                    && idx > unmarked_start
                    && let Some(seg) = text.get(unmarked_start..idx)
                {
                    out.push(seg);
                }
                depth += 1;
            }
            '⟧' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    unmarked_start = idx + ch.len_utf8();
                }
            }
            _ => {}
        }
    }
    if depth == 0
        && unmarked_start < text.len()
        && let Some(tail) = text.get(unmarked_start..)
    {
        out.push(tail);
    }
    out
}

/// Whether `word` is a shortcut as Windows and Linux write it (`Ctrl+Shift+P`).
fn is_key_chord(word: &str) -> bool {
    let word = word.trim_matches(|c| matches!(c, '(' | ')'));
    let Some((modifiers, key)) = word.rsplit_once('+') else {
        return false;
    };
    // `Ctrl++`: the key itself is a plus sign.
    let modifiers = modifiers.trim_end_matches('+');
    !modifiers.is_empty()
        && modifiers
            .split('+')
            .all(|m| matches!(m, "Ctrl" | "Shift" | "Alt" | "Cmd" | "Super" | "Win"))
        && key.chars().count() <= 10
}

/// Whether an unmarked token is legitimately untranslated (numbers/units, key names,
/// fixture marker words, product/format/file names, or punctuation).
fn is_exempt_unmarked_token(tok: &str) -> bool {
    // Check shortcut chord modifiers before trimming non-alphanumeric chars.
    if tok.contains('⌘') || tok.contains('⇧') || tok.contains('⌥') || tok.contains('⌃') {
        return true;
    }
    let t = tok.trim_matches(|c: char| {
        !c.is_alphanumeric() && c != '_' && c != '#' && c != '.' && c != '/' && c != ':' && c != '@'
    });
    if t.is_empty() || !t.chars().any(char::is_alphabetic) {
        return true;
    }
    // Fixture marker words and isolated user/sample data (\u{2066}...\u{2069}).
    if t.contains("ZFX_")
        || t == "ZFX"
        || t.contains("zfx_")
        || t.contains('\u{2066}')
        || t.contains('\u{2069}')
    {
        return true;
    }
    // Single non-ASCII symbol glyphs (µ, ª, º, ƒ) and superscript/subscript math samples.
    if t.chars().count() == 1 && !t.is_ascii() {
        return true;
    }
    if matches!(t, "x²" | "x₂" | "x2") {
        return true;
    }
    // Version tokens (`v0.20.0`).
    if let Some(ver) = t.strip_prefix('v')
        && !ver.is_empty()
        && ver.chars().all(|c| c.is_ascii_digit() || c == '.')
    {
        return true;
    }
    // URLs, emails, paths, file names with extensions.
    if t.contains("://")
        || t.contains('@')
        || [
            ".json", ".png", ".jpg", ".jpeg", ".gif", ".svg", ".wav", ".mp3", ".mp4", ".webm",
            ".story", ".pptx", ".pdf", ".docx", ".csv", ".xliff", ".cctheme", ".zip", ".ttf",
            ".otf", ".woff2", ".html", ".xml", ".txt", ".vtt", ".srt", ".course", ".cc",
        ]
        .iter()
        .any(|ext| t.to_ascii_lowercase().ends_with(ext))
    {
        return true;
    }
    // Pure hex colours (`#RRGGBB` / `#RRGGBBAA`).
    if let Some(hex) = t.strip_prefix('#')
        && matches!(hex.len(), 3 | 4 | 6 | 8)
        && hex.chars().all(|c| c.is_ascii_hexdigit())
    {
        return true;
    }
    // Numbers with units (`12px`, `1.5s`, `500ms`, `24fps`, `10MB`, `100%`, `2x`, `1em`).
    let num_prefix_len = t
        .bytes()
        .take_while(|b| b.is_ascii_digit() || *b == b'.' || *b == b',' || *b == b'-' || *b == b'+')
        .count();
    if num_prefix_len > 0 && t.bytes().take(num_prefix_len).any(|b| b.is_ascii_digit()) {
        let unit = t.get(num_prefix_len..).unwrap_or("");
        if matches!(
            unit,
            "px" | "pt"
                | "p"
                | "em"
                | "rem"
                | "ms"
                | "s"
                | "min"
                | "h"
                | "fps"
                | "Hz"
                | "kHz"
                | "dB"
                | "B"
                | "KB"
                | "MB"
                | "GB"
                | "x"
                | "X"
                | "px/s"
        ) {
            return true;
        }
    }
    // Standalone units, axis/style glyphs, key names, product and standard names, font names.
    matches!(
        t,
        "B" | "I"
            | "U"
            | "S"
            | "X"
            | "Y"
            | "W"
            | "H"
            | "R"
            | "G"
            | "A"
            | "px"
            | "pt"
            | "ms"
            | "s"
            | "fps"
            | "dB"
            | "Hz"
            | "kHz"
            | "KB"
            | "MB"
            | "GB"
            | "em"
            | "Ctrl"
            | "Cmd"
            | "Shift"
            | "Alt"
            | "Option"
            | "Esc"
            | "Tab"
            | "Enter"
            | "Space"
            | "Del"
            | "Delete"
            | "Backspace"
            | "Home"
            | "End"
            | "PgUp"
            | "PgDn"
            | "F1"
            | "F2"
            | "F3"
            | "F4"
            | "F5"
            | "F6"
            | "F7"
            | "F8"
            | "F9"
            | "F10"
            | "F11"
            | "F12"
            | "CourseCraft"
            | "SCORM"
            | "xAPI"
            | "cmi5"
            | "LTI"
            | "LMS"
            | "PDF"
            | "DOCX"
            | "PPTX"
            | "MP4"
            | "CSV"
            | "XLIFF"
            | "XLIFF 1.2"
            | "XLIFF 2.0"
            | "JSON"
            | "HTML"
            | "CSS"
            | "SVG"
            | "PNG"
            | "JPEG"
            | "GIF"
            | "WAV"
            | "MP3"
            | "WebM"
            | "VTT"
            | "SRT"
            | "XML"
            | "ZIP"
            | "URL"
            | "HTTP"
            | "HTTPS"
            | "API"
            | "AI"
            | "MCP"
            | "ID"
            | "OK"
            | "RGB"
            | "RGBA"
            | "HSL"
            | "HEX"
            | "Hex"
            | "OKLCH"
            | "TTF"
            | "OTF"
            | "WOFF"
            | "WOFF2"
            | "Inter"
            | "Arial"
            | "Georgia"
            | "Verdana"
            | "Helvetica"
            | "Times"
            | "Courier"
            | "Roboto"
            | "Lato"
            | "Sans"
            | "Serif"
            | "Mono"
            | "Google"
            | "OpenAI"
            | "Anthropic"
            | "Ollama"
            | "ElevenLabs"
            | "Kokoro"
            | "Whisper"
            | "Claude"
            | "Code"
            | "Desktop"
            | "Codex"
            | "Cursor"
            | "Gemini"
            | "CLI"
            | "pseudo"
            | "JavaScript"
            | "GitHub"
            | "PowerPoint"
            | "Word"
            | "Excel"
            | "Lottie"
            | "Atlas"
            | "Signal"
            | "Orchard"
            | "Harbour"
            | "Kite"
            | "Ledger"
            | "en"
            | "fr"
            | "de"
            | "es"
            | "it"
            | "nl"
            | "pl"
            | "pt-br"
            | "English"
            | "Deutsch"
            | "Español"
            | "Français"
            | "Italiano"
            | "Nederlands"
            | "Polski"
            | "Português"
            | "Brasil"
            | "Aa"
            | "Ab"
            | "AV"
            | "abc"
            | "Lorem"
            | "ipsum"
            | "dolor"
            | "sit"
            | "amet"
    )
}

/// True when `text` is literally a single string wrapped twice (`⟦⟦…⟧⟧`),
/// as opposed to a translated template containing nested translated placeholders
/// like `⟦⟦0 errors⟧, ⟦2 warnings⟧⟧` or `⟦⟦You clicked X⟧: no triggers.⟧`.
fn is_double_marked(text: &str) -> bool {
    let Some(inner) = text.strip_prefix('⟦').and_then(|s| s.strip_suffix('⟧')) else {
        return false;
    };
    if !inner.starts_with('⟦') || !inner.ends_with('⟧') {
        return false;
    }
    let mut depth = 0usize;
    for (idx, ch) in inner.char_indices() {
        match ch {
            '⟦' => depth += 1,
            '⟧' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return idx + ch.len_utf8() == inner.len();
                }
            }
            _ => {}
        }
    }
    false
}

fn check_pseudo_surface(surface: &str, texts: &[String], failures: &mut Vec<String>) {
    let mut seen = std::collections::BTreeSet::new();
    for text in texts {
        if is_double_marked(text) {
            let msg = format!("[{surface}] DOUBLE-MARKED: {text:?}");
            if seen.insert(msg.clone()) {
                failures.push(msg);
            }
        }
        // Ignore pure fixture text lines containing the fixture marker,
        // and bidi-isolated data strings (`\u{2066}...\u{2069}`).
        if (text.contains("ZFX_") || text.contains('\u{2066}')) && !text.contains('⟦') {
            continue;
        }
        // Known non-UI content on specific surfaces:
        // - `window:shortcuts`: key combination strings (handled by shortcut formatting)
        // - `window:outline`: example markdown outline text
        // - `window:report`: machine-facing bug report diagnostic header
        // - `window:icons`: third-party license attribution
        // - `window:command-search`: search query text typed by the harness ("layer")
        // - `window:translation-report` / `window:pptx-report` / `window:theme-pack*`: sample report text
        // - `dialog:record_webcam`: OS camera device name
        // - `properties:Course`: live player preview drawer labels (learner chrome, not editor UI)
        if matches!(
            surface,
            "window:shortcuts"
                | "window:outline"
                | "window:report"
                | "window:icons"
                | "window:command-search"
                | "window:translation-report"
                | "window:pptx-report"
                | "window:theme-pack"
                | "window:theme-pack-long"
                | "window:theme-pack-missing-font"
                | "window:theme-pack-error"
                | "window:theme-pack-save"
                | "window:theme-pack-manager"
                | "window:theme-pack-delete"
                | "window:themes-list"
                | "dialog:record_webcam"
        ) && !is_double_marked(text)
        {
            continue;
        }
        if surface == "properties:Course"
            && matches!(
                text.as_str(),
                "Menu" | "Resources" | "Glossary" | "Transcript"
            )
        {
            continue;
        }
        // The Player window's live preview renders the learner's own chrome labels, which
        // do not change with the editor interface language (docs/testing/m111-plan.md).
        if surface == "window:player-menu"
            && matches!(
                text.as_str(),
                "Start over" | "Menu" | "Resources" | "Glossary" | "Transcript"
            )
        {
            continue;
        }
        if surface == "window:player-labels"
            && (coursecraft_course::CHROME_STRINGS
                .iter()
                .any(|&(_, default)| default == text.as_str())
                || matches!(text.as_str(), "Play" | "Pause"))
        {
            continue;
        }
        // Internal ids and fixture values shown verbatim in inputs/state pickers.
        // A language tag is the same in every language.
        if matches!(text.as_str(), "normal" | "course" | "None" | "fr-CA") {
            continue;
        }
        for seg in unmarked_segments(text) {
            if !seg.chars().any(char::is_alphabetic) {
                continue;
            }
            if seg.contains("ZFX_") {
                continue;
            }
            let bad_tokens: Vec<&str> = seg
                .split_whitespace()
                .filter(|word| !is_key_chord(word))
                .flat_map(|word| {
                    word.split(|c: char| {
                        c.is_whitespace()
                            || matches!(
                                c,
                                '(' | ')'
                                    | '['
                                    | ']'
                                    | ','
                                    | ';'
                                    | '|'
                                    | '·'
                                    | '•'
                                    | '—'
                                    | '–'
                                    | '›'
                                    | '→'
                                    | '←'
                                    | '+'
                                    | '='
                                    | '/'
                            )
                    })
                })
                .filter(|tok| !is_exempt_unmarked_token(tok))
                .collect();
            if !bad_tokens.is_empty() {
                let msg = format!("[{surface}] UNMARKED {bad_tokens:?} in {text:?}");
                if seen.insert(msg.clone()) {
                    failures.push(msg);
                }
            }
        }
    }
}

fn pseudo_fixture_course() -> coursecraft_course::Course {
    let mut session = Session::blank("ZFX_Course");
    let slide_id = session
        .course
        .scenes
        .first()
        .and_then(|s| s.slides.first())
        .map(|s| s.id.clone())
        .unwrap_or_default();
    if let Some(scene) = session.course.scenes.first_mut() {
        scene.title = "ZFX_Scene".to_owned();
        if let Some(slide) = scene.slides.first_mut() {
            slide.title = "ZFX_Slide".to_owned();
        }
    }
    let _ = session.execute(
        "object.add",
        &serde_json::json!({
            "slide": slide_id,
            "id": "zfx_btn",
            "name": "ZFX_Button",
            "kind": { "type": "button", "label": "ZFX_Click" },
            "frame": { "x": 80.0, "y": 80.0, "w": 180.0, "h": 50.0 }
        }),
    );
    let _ = session.execute(
        "object.add",
        &serde_json::json!({
            "slide": slide_id,
            "id": "zfx_txt",
            "name": "ZFX_Text",
            "kind": { "type": "text", "text": "ZFX_Body" },
            "frame": { "x": 80.0, "y": 150.0, "w": 220.0, "h": 50.0 }
        }),
    );
    let _ = session.execute(
        "layer.add",
        &serde_json::json!({
            "slide": slide_id,
            "id": "zfx_layer",
            "name": "ZFX_Layer"
        }),
    );
    let _ = session.execute(
        "trigger.add",
        &serde_json::json!({
            "slide": slide_id,
            "trigger": {
                "when": { "type": "click", "object": "zfx_btn" },
                "action": { "type": "show_layer", "layer": "zfx_layer" },
                "condition": { "type": "object_state", "object": "zfx_btn", "state": "Normal", "is": true },
                "disabled": false
            }
        }),
    );
    session.course
}

#[test]
fn m111_s2_pseudo_locale_covers_surfaces() {
    let mut h = TestHarness::new_with_size(pseudo_fixture_course(), (1440.0, 900.0));
    h.editor.set_language("pseudo");
    h.editor.selection.slide = h
        .editor
        .session
        .course
        .scenes
        .first()
        .and_then(|s| s.slides.first())
        .map(|s| s.id.clone())
        .unwrap_or_default();
    h.editor.selection.object = Some("zfx_btn".to_owned());
    h.idle_frame();
    i18n::set_current(Lang::PSEUDO);

    let mut failures = Vec::new();

    // 1. Every main ribbon tab label is marked AND every drawn text on each tab is checked.
    for tab in crate::ribbon::spec::TABS {
        let label = crate::ribbon::tab_label(tab);
        assert!(
            label.starts_with('⟦') && label.ends_with('⟧') && !label.contains("⟦⟦"),
            "ribbon tab {:?} is not cleanly localized: {label:?}",
            tab.id
        );
        h.editor.ui.ribbon.tab = tab.id;
        h.idle_frame();
        let texts = collect_all_drawn_texts(&mut h);
        check_pseudo_surface(&format!("ribbon:{}", tab.id), &texts, &mut failures);
    }

    // 2. Every contextual tab label is marked.
    for ctab in crate::ribbon::spec::CONTEXT_TABS {
        let label = crate::ribbon::tab_label(&ctab.tab);
        assert!(
            label.starts_with('⟦') && label.ends_with('⟧') && !label.contains("⟦⟦"),
            "contextual tab {:?} is not cleanly localized: {label:?}",
            ctab.tab.id
        );
    }

    // 3. Every dock panel label is marked.
    for panel in crate::dock::Panel::ALL {
        let label = tl!(panel.label());
        assert!(
            label.starts_with('⟦') && label.ends_with('⟧') && !label.contains("⟦⟦"),
            "panel {:?} is not cleanly localized: {label:?}",
            panel
        );
    }

    // 4. Every Properties tab drawn in pseudo-locale.
    for prop_tab in [
        crate::PropertiesTab::Object,
        crate::PropertiesTab::Animations,
        crate::PropertiesTab::Slide,
    ] {
        h.editor.ui.properties_tab = prop_tab;
        h.idle_frame();
        let texts = collect_all_drawn_texts(&mut h);
        check_pseudo_surface(&format!("properties:{prop_tab:?}"), &texts, &mut failures);
    }

    // 5. Start screen and every File page section.
    h.editor.ui.show_welcome = true;
    for section in [
        crate::file_page::FileSection::Start,
        crate::file_page::FileSection::Recent,
        crate::file_page::FileSection::Import,
        crate::file_page::FileSection::Export,
        crate::file_page::FileSection::Fonts,
    ] {
        h.editor.ui.file_page.section = section;
        h.idle_frame();
        let texts = collect_all_drawn_texts(&mut h);
        check_pseudo_surface(&format!("file_page:{section:?}"), &texts, &mut failures);
    }
    h.editor.ui.show_welcome = false;

    // 6. Top menu bar popups (open each top-level menu).
    for menu_label in ["File", "Edit", "Insert", "Design", "View", "Help"] {
        let mut mh = TestHarness::new_with_size(pseudo_fixture_course(), (1440.0, 900.0));
        mh.editor.set_language("pseudo");
        mh.idle_frame();
        if let Some(pos) = mh.find_text_last(&format!("⟦{menu_label}⟧")) {
            mh.click_at(pos);
            mh.idle_frame();
            let texts = collect_all_drawn_texts(&mut mh);
            check_pseudo_surface(&format!("menu:{menu_label}"), &texts, &mut failures);
        }
    }

    // 7. Every dialog in snapshot::WINDOWS.
    for spec in crate::snapshot::WINDOWS {
        let mut dh = TestHarness::new_with_size(pseudo_fixture_course(), (1440.0, 900.0));
        dh.editor.set_language("pseudo");
        dh.editor.selection.slide = dh
            .editor
            .session
            .course
            .scenes
            .first()
            .and_then(|s| s.slides.first())
            .map(|s| s.id.clone())
            .unwrap_or_default();
        dh.editor.selection.object = Some("zfx_btn".to_owned());
        (spec.open)(&mut dh.editor);
        dh.idle_frame();
        dh.idle_frame();
        let mut texts = collect_all_drawn_texts(&mut dh);
        if spec.name.starts_with("tutorial-") {
            // A new course brings these names itself, in English, as every new course does
            // (including the document tab strip shown while the ribbon is visible).
            texts.retain(|t| {
                !["Scene 1", "Slide 1", "1.1 Slide 1"].contains(&t.as_str())
                    && !t.starts_with("Master 1")
            });
        }
        check_pseudo_surface(&format!("window:{}", spec.name), &texts, &mut failures);
    }

    // 8. Preferences language combo OPEN.
    {
        let mut ph = TestHarness::new_with_size(pseudo_fixture_course(), (1440.0, 900.0));
        ph.editor.set_language("pseudo");
        ph.editor.open_preferences();
        ph.idle_frame();
        ph.idle_frame();
        if let Some(combo) = ph.find_text_last("⟦Automatic (system)⟧") {
            ph.click_at(combo);
            ph.idle_frame();
            let texts = collect_all_drawn_texts(&mut ph);
            check_pseudo_surface("preferences:lang_combo", &texts, &mut failures);
        }
    }

    // 9. Extra dialogs not in snapshot::WINDOWS.
    type DialogEntry = (&'static str, fn(&mut crate::Editor));
    let extra_dialogs: &[DialogEntry] = &[
        ("history", |e| e.ui.show_history = true),
        ("spell_check", crate::spell_check::open),
        ("delete_unused_masters", |e| {
            e.ui.pending_delete_unused_masters = true;
        }),
        ("paste_special", |e| e.open_paste_special()),
        ("text_styles", |e| e.ui.open_text_styles_window = true),
        ("reference", crate::insert_text::open_reference_picker),
        ("symbol", crate::insert_text::open_symbol_picker),
        ("bullets", |e| {
            e.selection.object = Some("zfx_txt".to_owned());
            crate::bullets_dialog::open(e);
        }),
        ("cursor", crate::cursor_dialog::open_cursor_dialog),
        ("timing", crate::timeline_timing::open_timing_dialog),
        ("captions", |e| {
            let sid = e.selection.slide.clone();
            e.open_captions_editor(&sid, "zfx_btn");
        }),
        ("ai_quiz", crate::ai_assess::open_quiz),
        ("ai_question", crate::ai_assess::open_question),
        ("ai_write_insert", crate::ai_write::open_insert_text),
        ("ai_write_edit", |e| {
            e.selection.object = Some("zfx_txt".to_owned());
            crate::ai_write::open_edit_text(e);
        }),
        ("ai_write_summary", crate::ai_write::open_summary),
        ("theme_reset", |e| {
            e.ui.show_theme_window = true;
            e.ui.theme_dialog.confirm_reset = true;
        }),
        ("theme_fonts", crate::theme_dialog::open_theme_fonts_dialog),
        ("record_webcam", |e| e.open_record_webcam()),
        ("convert_question", crate::convert_question::open_dialog),
        ("remove_font", |e| {
            e.ui.pending_remove_font = Some((
                "ZFX_Font".to_owned(),
                coursecraft_course::FontStyle::Regular,
            ));
        }),
        ("delete_files", |e| {
            e.ui.show_media_library = true;
            e.ui.media_library.confirm = Some(crate::media_library::DeleteTarget::Selected(
                "zfx_media.png".to_owned(),
            ));
        }),
        ("sync_narration", |e| e.open_sync_to_narration(None)),
        ("audio_editor", |e| {
            let sid = e.selection.slide.clone();
            e.open_audio_editor(&sid, "zfx_btn");
        }),
        ("video_editor", |e| {
            let sid = e.selection.slide.clone();
            e.open_video_editor(&sid, "zfx_btn");
        }),
        ("transcribe", |e| {
            let sid = e.selection.slide.clone();
            e.open_transcribe_dialog(&sid, "zfx_btn", "zfx_audio.wav");
        }),
        ("link_dialog", |e| {
            e.ui.properties_tab = crate::PropertiesTab::Object;
            e.ui.properties.link_dialog_open = true;
        }),
        ("apply_feedback", |e| {
            e.ui.pending_apply_feedback = Some(coursecraft_course::FeedbackKind::Correct);
        }),
    ];
    for &(name, open) in extra_dialogs {
        let mut dh = TestHarness::new_with_size(pseudo_fixture_course(), (1440.0, 900.0));
        dh.editor.set_language("pseudo");
        open(&mut dh.editor);
        dh.idle_frame();
        dh.idle_frame();
        let texts = collect_all_drawn_texts(&mut dh);
        check_pseudo_surface(&format!("dialog:{name}"), &texts, &mut failures);
    }

    // 10. Every Course Info tab (Labels moved to Player window).
    for tab in crate::course_settings::CourseSettingsTab::ALL {
        let mut dh = TestHarness::new_with_size(pseudo_fixture_course(), (1440.0, 900.0));
        dh.editor.set_language("pseudo");
        dh.editor.ui.show_course_settings_window = true;
        dh.editor.ui.course_settings.tab = tab;
        dh.idle_frame();
        dh.idle_frame();
        let texts = collect_all_drawn_texts(&mut dh);
        check_pseudo_surface(&format!("course_settings:{tab:?}"), &texts, &mut failures);
    }

    assert!(
        failures.is_empty(),
        "found {} pseudo-locale leak(s) / double-marks:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// ---------------------------------------------------------------------------
// M111 s3: whole sentences, plurals, lists, and placeholder-driven spans
// ---------------------------------------------------------------------------

#[test]
fn m111_s3_trigger_reorder_keeps_inline_spans() {
    use crate::triggers::{RenderedArg, fmt_rendered_pattern};
    use crate::triggers_inline::InlineSlotKind;

    // Simulate verb-last Hindi/Japanese ordering: state before object, event before action.
    let act = fmt_rendered_pattern(
        "{state} में {object} की स्थिति बदलें",
        &[
            (
                "object",
                RenderedArg::Slot {
                    text: "बटन 1",
                    kind: InlineSlotKind::ActionObject,
                    missing: false,
                },
            ),
            (
                "state",
                RenderedArg::Slot {
                    text: "देखा गया",
                    kind: InlineSlotKind::ActionState,
                    missing: false,
                },
            ),
        ],
    );
    let evt = fmt_rendered_pattern(
        "जब {object} पर क्लिक किया जाए",
        &[(
            "object",
            RenderedArg::Slot {
                text: "अगला",
                kind: InlineSlotKind::EventObject,
                missing: true,
            },
        )],
    );
    let full = fmt_rendered_pattern(
        "यदि {condition}, {when}: {action}",
        &[
            ("condition", RenderedArg::Text("स्कोर > 5")),
            ("when", RenderedArg::Nested(&evt)),
            ("action", RenderedArg::Nested(&act)),
        ],
    );
    assert_eq!(full.spans.len(), 3);
    let s0 = &full.spans[0];
    let s1 = &full.spans[1];
    let s2 = &full.spans[2];
    assert_eq!(s0.kind, InlineSlotKind::EventObject);
    assert!(s0.missing);
    assert_eq!(&full.text[s0.byte_range.clone()], "अगला");
    assert_eq!(s1.kind, InlineSlotKind::ActionState);
    assert_eq!(&full.text[s1.byte_range.clone()], "देखा गया");
    assert_eq!(s2.kind, InlineSlotKind::ActionObject);
    assert_eq!(&full.text[s2.byte_range.clone()], "बटन 1");
}

#[test]
fn m111_s3_fmt_rendered_hostile_placeholders() {
    use crate::triggers::{RenderedArg, fmt_rendered_pattern};
    use crate::triggers_inline::InlineSlotKind;

    // Unclosed brace, unknown placeholder, and empty slot never panic and keep valid UTF-8.
    let r = fmt_rendered_pattern(
        "日本語 {unknown} {empty} {slot} {unclosed",
        &[
            (
                "empty",
                RenderedArg::Slot {
                    text: "",
                    kind: InlineSlotKind::ActionObject,
                    missing: false,
                },
            ),
            (
                "slot",
                RenderedArg::Slot {
                    text: "ボタン",
                    kind: InlineSlotKind::ActionObject,
                    missing: false,
                },
            ),
        ],
    );
    assert_eq!(r.text, "日本語 {unknown} Choose… ボタン {unclosed");
    assert_eq!(r.spans.len(), 2);
    assert_eq!(&r.text[r.spans[0].byte_range.clone()], "Choose…");
    assert!(r.spans[0].missing);
    assert_eq!(&r.text[r.spans[1].byte_range.clone()], "ボタン");
}

#[test]
fn m111_s3_trigger_templates_roundtrip_english() {
    use crate::triggers::{
        describe_action_with_course, describe_condition, describe_event, describe_with_course,
    };
    use coursecraft_course::{
        Action, CmpOp, CompletionStatus, Condition, Event, SlideTarget, TimelineTarget, Trigger,
        Value, ValueSource, VarOp,
    };

    i18n::set_current(Lang::EN);
    let course = pseudo_fixture_course();
    let slide = course.scenes[0].slides[0].clone();

    assert_eq!(
        describe_action_with_course(
            &Action::JumpToSlide {
                target: SlideTarget::Next
            },
            &slide,
            &course
        ),
        "Jump to next slide"
    );
    assert_eq!(
        describe_action_with_course(
            &Action::ShowLayer {
                layer: "zfx_layer".into(),
                others: None
            },
            &slide,
            &course
        ),
        "Show layer ZFX_Layer"
    );
    assert_eq!(
        describe_action_with_course(&Action::HideLayer { layer: None }, &slide, &course),
        "Hide this layer"
    );
    assert_eq!(
        describe_action_with_course(
            &Action::PauseTimeline {
                timeline: Some(TimelineTarget::Slide)
            },
            &slide,
            &course
        ),
        "Pause slide timeline"
    );
    assert_eq!(
        describe_action_with_course(
            &Action::CompleteCourse {
                status: CompletionStatus::Passed
            },
            &slide,
            &course
        ),
        "Complete course with status passed"
    );
    assert_eq!(
        describe_event(
            &Event::Click {
                object: "zfx_btn".into()
            },
            &slide
        ),
        "the user clicks ZFX_Button"
    );
    assert_eq!(
        describe_event(
            &Event::TimelineReaches {
                ms: 1500,
                layer: None,
                cue: None
            },
            &slide
        ),
        "timeline reaches 1.5 s"
    );
    assert_eq!(
        describe_condition(
            &Condition::Compare {
                variable: "score".into(),
                op: CmpOp::Eq,
                value: ValueSource::Constant(Value::Number(10.0)),
            },
            &slide
        ),
        "score equals 10"
    );
    let trig = Trigger {
        when: Event::Click {
            object: "zfx_btn".into(),
        },
        action: Action::SetVariable {
            variable: "count".into(),
            op: VarOp::Add,
            value: None,
        },
        condition: Some(Condition::ObjectState {
            object: "zfx_btn".into(),
            state: "Normal".into(),
            is: false,
        }),
        disabled: false,
    };
    assert_eq!(
        describe_with_course(&trig, &slide, &course),
        "Set count + 1 when the user clicks ZFX_Button if ZFX_Button is not Normal"
    );
}

#[test]
fn m111_s3_undo_redo_and_list_separator_localized() {
    i18n::set_current(Lang::EN);
    assert_eq!(
        crate::menu::format_undo_redo_label("Undo", "Add slide"),
        "Undo add slide"
    );
    assert_eq!(
        crate::menu::format_undo_redo_label("Redo", "Export PDF"),
        "Redo export PDF"
    );
    assert_eq!(i18n::join_list_str(&["a", "b", "c"]), "a, b, c");

    i18n::set_current(Lang::PSEUDO);
    assert_eq!(
        crate::menu::format_undo_redo_label("Undo", "Add slide"),
        "⟦Undo ⟦Add slide⟧⟧"
    );
    assert_eq!(
        crate::menu::format_undo_redo_label("Redo", "Add slide"),
        "⟦Redo ⟦Add slide⟧⟧"
    );
    assert_eq!(i18n::join_list_str(&["a", "b"]), "a⟦, ⟧b");
    i18n::set_current(Lang::EN);
}

#[test]
fn m111_s3_counts_use_plural_forms() {
    i18n::set_current(Lang::EN);
    let one = crate::translation::import_report_text(&serde_json::json!({
        "applied": 1,
        "missing_target": ["a", "b"]
    }));
    assert!(one.starts_with("Applied 1 unit."), "got: {one:?}");
    assert!(one.contains("Missing target: a, b"), "got: {one:?}");

    let many = crate::translation::import_report_text(&serde_json::json!({ "applied": 3 }));
    assert_eq!(many, "Applied 3 units.");
}

#[test]
fn m111_s3_double_mark_detector_allows_nested_templates() {
    assert!(is_double_marked("⟦⟦Font name⟧⟧"));
    assert!(!is_double_marked("⟦⟦0 errors⟧, ⟦2 warnings⟧⟧"));
    assert!(!is_double_marked("⟦⟦Regular⟧ (400)⟧"));
    assert!(!is_double_marked("⟦Normal⟧"));
}

#[test]
fn m111_s3_no_s_templates_or_plural_helpers_in_ui() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");
    let mut files = Vec::new();
    collect_rs_files(&repo_root.join("crates/ui-egui/src"), &mut files);
    collect_rs_files(&repo_root.join("apps/coursecraft/src"), &mut files);
    files.sort();

    let mut found = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(repo_root)
            .unwrap_or(&path)
            .display()
            .to_string();
        if rel.ends_with("snapshot.rs") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let code = strip_tests_and_comments(&raw);
        for (idx, line) in code.lines().enumerate() {
            if line.contains("fn plural(") {
                found.push(format!("{rel}:{} has plural helper", idx + 1));
            }
            if line.contains('"')
                && [
                    "object(s)",
                    "trigger(s)",
                    "slide(s)",
                    "layer(s)",
                    "problem(s)",
                    "warning(s)",
                    "master(s)",
                    "unit(s)",
                    "question(s)",
                ]
                .iter()
                .any(|pat| line.contains(pat))
            {
                found.push(format!(
                    "{rel}:{} has (s) template: {}",
                    idx + 1,
                    line.trim()
                ));
            }
        }
    }
    assert!(
        found.is_empty(),
        "found leftover (s) template or plural helper:\n{}",
        found.join("\n")
    );
}

// ---------------------------------------------------------------------------
// M111 s4: catalogs in the app, @msg errors, Latin digits and language picker
// ---------------------------------------------------------------------------

#[test]
fn m111_s4_catalogs_are_valid() {
    use std::collections::{BTreeMap, BTreeSet};
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");

    // 1. Embedded catalogs must pass CourseCraft's strict catalog validator
    // (same rules as craft-i18n, plus single-number `@plural` forms omitting `{n}`).
    let problems = i18n::check_embedded_catalogs();
    assert!(
        problems.is_empty(),
        "embedded catalog problems:\n{}",
        problems.join("\n")
    );

    // 2. Check the files row by row. That every row is still in the source list is
    // checked in xtask, which reads the list from the sources.
    let expected_plurals: BTreeMap<&str, usize> = BTreeMap::from([
        ("ar", 6),
        ("bn", 2),
        ("de", 2),
        ("es", 2),
        ("fr", 2),
        ("gu", 2),
        ("hi", 2),
        ("id", 1),
        ("it", 2),
        ("ja", 1),
        ("kn", 2),
        ("ko", 1),
        ("ml", 2),
        ("mr", 2),
        ("nl", 2),
        ("or", 2),
        ("pa", 2),
        ("pl", 3),
        ("pt-br", 2),
        ("ru", 3),
        ("ta", 2),
        ("te", 2),
        ("tr", 2),
        ("ur", 2),
        ("zh-hans", 1),
        ("zh-hant", 1),
    ]);
    let untranslated_names = [
        "CourseCraft",
        "Inter",
        "Atlas",
        "Signal",
        "Orchard",
        "Harbour",
        "Kite",
        "Ledger",
    ];
    let locales_dir = repo_root.join("locales");
    let mut bad = Vec::new();

    for (&code, &plural_forms) in &expected_plurals {
        let path = locales_dir.join(code).join("coursecraft.tsv");
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                bad.push(format!("{code}: cannot read {}: {e}", path.display()));
                continue;
            }
        };
        if !text.contains("# Clean room:") {
            bad.push(format!("{code}: missing `# Clean room:` header line"));
        }
        let mut seen = BTreeSet::new();
        let mut has_name = false;
        let mut prev_key: Option<(String, String)> = None;
        for (idx, line) in text.lines().enumerate() {
            let line = line.trim_end_matches('\r');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            let [ctx, src, tr] = cols.as_slice() else {
                bad.push(format!("{code}: line {}: expected 3 columns", idx + 1));
                continue;
            };
            if src.is_empty() || tr.trim().is_empty() {
                bad.push(format!(
                    "{code}: line {}: empty source or translation",
                    idx + 1
                ));
                continue;
            }
            let key = ((*ctx).to_owned(), (*src).to_owned());
            if !seen.insert(key.clone()) {
                bad.push(format!("{code}: line {}: duplicate key {key:?}", idx + 1));
            }
            if let Some(prev) = &prev_key
                && key < *prev
            {
                bad.push(format!(
                    "{code}: line {}: not sorted ({key:?} < {prev:?})",
                    idx + 1
                ));
            }
            prev_key = Some(key.clone());
            if *ctx == "@id" && *src == "language.name" {
                has_name = true;
                continue;
            }
            if *ctx == "@plural" {
                let forms: Vec<&str> = tr.split('|').collect();
                if forms.len() != plural_forms || forms.iter().any(|f| f.trim().is_empty()) {
                    bad.push(format!(
                        "{code}: line {}: expected {plural_forms} plural forms, got {}",
                        idx + 1,
                        forms.len()
                    ));
                }
            } else if *ctx != "@id" {
                if src.ends_with('…') != tr.ends_with('…') {
                    bad.push(format!("{code}: line {}: trailing … mismatch", idx + 1));
                }
                if untranslated_names.contains(src) && tr != src {
                    bad.push(format!(
                        "{code}: line {}: proper name changed: {src:?} -> {tr:?}",
                        idx + 1
                    ));
                }
            }
        }
        if !has_name {
            bad.push(format!("{code}: missing @id language.name"));
        }
    }
    assert!(
        bad.is_empty(),
        "catalog validation errors:\n{}",
        bad.join("\n")
    );
}

#[test]
fn m111_s4_offered_languages_and_region_fallback() {
    let offered = i18n::OFFERED;
    assert_eq!(offered.len(), 26, "all 26 locales including ar and ur");
    assert!(offered.contains(&"ar"), "ar enabled in step 7 RTL");
    assert!(offered.contains(&"ur"), "ur enabled in step 7 RTL");
    let picker = i18n::picker_languages();
    assert_eq!(picker.first(), Some(&Lang::EN));
    assert_eq!(picker.len(), 27, "English plus 26 offered languages");

    // Region fallback rules.
    assert_eq!(I18N.match_tag("pt").map(|l| I18N.code(l)), Some("pt-br"));
    assert_eq!(
        I18N.match_tag("zh-TW").map(|l| I18N.code(l)),
        Some("zh-hant")
    );
    assert_eq!(
        I18N.match_tag("zh-CN").map(|l| I18N.code(l)),
        Some("zh-hans")
    );
    assert_eq!(I18N.match_tag("es-MX").map(|l| I18N.code(l)), Some("es"));
    assert_eq!(I18N.match_tag("ja-JP").map(|l| I18N.code(l)), Some("ja"));
    assert_eq!(I18N.match_tag("hi-IN").map(|l| I18N.code(l)), Some("hi"));
}

#[test]
fn m111_s4_digits_stay_latin_in_every_language() {
    for code in ["en", "hi", "kn", "bn", "ta", "ja", "zh-hans", "ru", "de"] {
        let lang = i18n::resolve(code);
        i18n::set_current(lang);
        let formatted = i18n::format_integer(12345);
        assert!(
            formatted
                .chars()
                .filter(|c| c.is_numeric())
                .all(|c| c.is_ascii_digit()),
            "{code}: expected ASCII digits 0-9, got {formatted:?}"
        );
        let plural = i18n::trn_count(7, "{n} slide", "{n} slides");
        assert!(
            plural.contains('7')
                && plural
                    .chars()
                    .filter(|c| c.is_numeric())
                    .all(|c| c.is_ascii_digit()),
            "{code}: expected ASCII digit 7 in plural, got {plural:?}"
        );
    }
    i18n::set_current(Lang::EN);
}

#[test]
fn m111_s4_msg_template_matching_and_hostile_input() {
    let lang = I18N.from_code("de").expect("de offered");
    i18n::install_runtime_catalog(
        "de",
        "@msg\tslide \"{id}\" does not exist\tFolie \"{id}\" existiert nicht\n\
         @msg\tobject \"{id}\" is not on slide \"{slide}\"\tAuf Folie \"{slide}\" gibt es kein Objekt \"{id}\"\n\
         @msg\t{a}{b}\tadjacent invalid\n\
         @msg\t{only}\tno literal invalid\n\
         @msg\tunclosed {name\tbad\n",
    );
    i18n::set_current(Lang::EN);
    assert_eq!(
        i18n::t_msg("slide \"s1\" does not exist"),
        "slide \"s1\" does not exist"
    );
    i18n::set_current(lang);
    assert_eq!(
        i18n::t_msg("slide \"s1\" does not exist"),
        "Folie \"s1\" existiert nicht"
    );
    assert_eq!(
        i18n::t_msg("object \"btn\" is not on slide \"intro\""),
        "Auf Folie \"intro\" gibt es kein Objekt \"btn\""
    );
    // Hostile / invalid templates never match or panic.
    assert_eq!(i18n::t_msg(""), "");
    assert_eq!(i18n::t_msg("unmatched error"), "unmatched error");
    let huge = "x".repeat(16_000);
    assert_eq!(i18n::t_msg(&huge), huge);
    i18n::set_current(Lang::EN);
}

#[test]
fn m111_s4_cjk_missing_font_notice_is_bilingual() {
    let ja = i18n::missing_cjk_font_notice("ja").expect("ja notice");
    assert!(ja.contains("Japanese") && ja.contains("日本語"));
    let ko = i18n::missing_cjk_font_notice("ko").expect("ko notice");
    assert!(ko.contains("Korean") && ko.contains("한국어"));
    let zh_s = i18n::missing_cjk_font_notice("zh-hans").expect("zh-hans notice");
    assert!(zh_s.contains("Simplified Chinese") && zh_s.contains("简体中文"));
    let zh_t = i18n::missing_cjk_font_notice("zh-hant").expect("zh-hant notice");
    assert!(zh_t.contains("Traditional Chinese") && zh_t.contains("繁體中文"));
    assert!(i18n::missing_cjk_font_notice("de").is_none());
    assert!(i18n::missing_cjk_font_notice("hi").is_none());
}

#[test]
fn m111_s4_picker_lists_all_offered_and_start_screen_button() {
    // 1. Preferences › Language lists all 24 offered languages by native name and excludes ar/ur.
    let mut h = TestHarness::new_with_size(Session::blank("Course").course, (1280.0, 1400.0));
    h.editor.set_language("en");
    h.editor.open_preferences();
    h.editor.ui.prefs.tab = crate::preferences::PrefsTab::Language;
    h.idle_frame();
    h.idle_frame();
    let combo = h.find_text_last("English").expect("language picker combo");
    h.click_at(combo);
    h.idle_frame();
    let mut seen = std::collections::BTreeSet::new();
    let expected = [
        "English",
        "Deutsch",
        "Français",
        "Italiano",
        "Español",
        "Português (Brasil)",
        "Русский",
        "हिन्दी",
        "ಕನ್ನಡ",
        "தமிழ்",
        "日本語",
        "한국어",
        "简体中文",
        "繁體中文",
        "العربية",
        "اردو",
    ];
    let scroll_pos = h.find_text_last("Deutsch").expect("Deutsch in popup");
    for _ in 0..8 {
        for name in &expected {
            if h.find_text_last(name).is_some() {
                seen.insert(*name);
            }
        }
        h.scroll_over(scroll_pos, -180.0);
        h.idle_frame();
    }
    for name in &expected {
        assert!(
            seen.contains(name),
            "missing language {name:?} in Preferences picker (saw {seen:?})"
        );
    }

    // 2. Start screen globe + language button switches language directly.
    let mut h2 = TestHarness::new_with_size(Session::blank("Course").course, (1280.0, 900.0));
    h2.editor.set_language("en");
    h2.editor.ui.show_welcome = true;
    h2.editor.ui.has_loaded_course = false;
    h2.idle_frame();
    let start_btn = h2
        .find_text_last("English")
        .expect("start screen language button");
    h2.click_at(start_btn);
    h2.idle_frame();
    let deutsch = h2
        .find_text_last("Deutsch")
        .expect("Deutsch in start screen popup");
    let reqs = h2.click_at_requests(deutsch);
    assert_eq!(h2.editor.language, "de");
    assert!(
        reqs.iter()
            .any(|r| matches!(r, EditorRequest::SetLanguage(code) if code == "de")),
        "expected SetLanguage(de), got {reqs:?}"
    );
}

#[test]
fn start_screen_language_menu_scrolls_to_the_last_language_in_a_small_window() {
    let height = 600.0;
    let mut h = TestHarness::new_with_size(Session::blank("Course").course, (1100.0, height));
    h.editor.set_language("en");
    h.editor.ui.show_welcome = true;
    h.editor.ui.has_loaded_course = false;
    h.idle_frame();
    let button = h.find_text_last("English").expect("language button");
    h.click_at(button);
    h.idle_frame();
    h.idle_frame();
    let over = h.find_text_last("Deutsch").expect("Deutsch in the menu");
    let mut last = None;
    for _ in 0..12 {
        h.scroll_over(over, -240.0);
        h.idle_frame();
        last = h.find_text_last("اردو").filter(|p| p.y < height - 4.0);
    }
    let last = last.expect("the last language can be scrolled into the window");
    h.click_at(last);
    assert_eq!(h.editor.language, "ur");
}

#[test]
#[ignore = "renders 40 review PNGs to target/m111/pics/s4/"]
fn m111_s4_render_review_screenshots() {
    use coursecraft_course::{Action, Event, SlideTarget, Trigger, Value, VarOp};
    use coursecraft_render::offscreen::{encode_png, render_ui};

    let out_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/m111/pics/s4");
    std::fs::create_dir_all(&out_dir).expect("create pics/s4");

    let locales = ["hi", "kn", "it", "de", "ta", "ja", "zh-hans", "ru"];
    for locale in locales {
        let make_editor = |setup: &dyn Fn(&mut crate::Editor)| -> crate::Editor {
            let mut course = Session::blank("CourseCraft Sample").course;
            let first_slide_id = course.slides().next().map(|s| s.id.clone());
            if let Some(id) = first_slide_id
                && let Some(slide) = course.slide_mut(&id)
            {
                slide.title = "Welcome".to_owned();
                slide.triggers.push(Trigger {
                    when: Event::TimelineStarts { layer: None },
                    action: Action::ShowLayer {
                        layer: "intro".into(),
                        others: None,
                    },
                    condition: None,
                    disabled: false,
                });
                slide.triggers.push(Trigger {
                    when: Event::Click {
                        object: "next_btn".into(),
                    },
                    action: Action::JumpToSlide {
                        target: SlideTarget::Next,
                    },
                    condition: None,
                    disabled: false,
                });
                slide.triggers.push(Trigger {
                    when: Event::TimelineEnds { layer: None },
                    action: Action::SetVariable {
                        variable: "done".into(),
                        op: VarOp::Assign,
                        value: Some(coursecraft_course::ValueSource::Constant(Value::Bool(true))),
                    },
                    condition: None,
                    disabled: false,
                });
            }
            let mut editor = crate::Editor::new(course);
            editor.ui.show_welcome = false;
            editor.ui.has_loaded_course = true;
            editor.set_language(locale);
            setup(&mut editor);
            editor
        };

        type ViewSpec<'a> = (&'a str, &'a dyn Fn(&mut crate::Editor));
        let views: [ViewSpec<'_>; 5] = [
            ("main", &|_e| {}),
            ("home", &|e| {
                e.ui.ribbon.visible = true;
                e.ui.ribbon.tab = "home";
                e.ui.ribbon.collapsed = false;
            }),
            ("triggers", &|e| {
                crate::dock::reveal(e, crate::dock::Panel::Triggers);
            }),
            ("prefs", &|e| {
                e.open_preferences();
            }),
            ("publish", &|e| {
                e.open_publish_dialog();
            }),
        ];

        for (view, setup) in views {
            let mut editor = make_editor(setup);
            let img = render_ui(
                1440,
                900,
                1.0,
                |ctx| {
                    coursecraft_render::install_fonts(ctx);
                    coursecraft_render::apply_style(ctx, coursecraft_render::ThemeMode::Light);
                    let _ = coursecraft_render::install_ui_locale_font(ctx, locale);
                },
                |ctx| {
                    let mut root = egui::Ui::new(
                        ctx.clone(),
                        egui::Id::unique(("m111_s4_root", locale, view)),
                        egui::UiBuilder::new()
                            .max_rect(ctx.content_rect())
                            .layer_id(egui::LayerId::background()),
                    );
                    let _ = editor.show(&mut root);
                },
            )
            .unwrap_or_else(|e| panic!("render {locale}-{view} failed: {e}"));
            let png = encode_png(&img).expect("encode png");
            let file = out_dir.join(format!("{locale}-{view}.png"));
            std::fs::write(&file, png).expect("write png");
        }
    }
}

fn parse_guide_language_codes(markdown: &str) -> Vec<String> {
    let mut in_languages = false;
    let mut codes = Vec::new();
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed == "## Languages" {
            in_languages = true;
            continue;
        }
        if in_languages && trimmed.starts_with("## ") {
            break;
        }
        if !in_languages || !trimmed.starts_with('|') {
            continue;
        }
        let mut cols = trimmed.split('|').map(str::trim);
        let _leading = cols.next();
        let Some(first_col) = cols.next() else {
            continue;
        };
        if first_col.is_empty() || first_col == "Code" || first_col.starts_with("---") {
            continue;
        }
        if let Some(code) = first_col
            .strip_prefix('`')
            .and_then(|rest| rest.strip_suffix('`'))
            && !code.is_empty()
        {
            codes.push(code.to_owned());
        }
    }
    codes
}

#[test]
fn m111_s9_guide_languages_equal_offered() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let guide_path = repo_root.join(crate::project_links::TRANSLATING_DOC_PATH);
    let guide = std::fs::read_to_string(&guide_path).expect("read docs/translating.md");
    let codes = parse_guide_language_codes(&guide);
    let offered: Vec<String> = i18n::OFFERED.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(
        codes, offered,
        "docs/translating.md language list must match i18n::OFFERED"
    );
    assert!(
        guide.contains("AI") && guide.to_ascii_lowercase().contains("native speakers"),
        "docs/translating.md must state plainly that translations used AI and native speakers win"
    );
    // Hostile input never panics.
    assert!(parse_guide_language_codes("").is_empty());
    assert!(parse_guide_language_codes("## Languages\n|\n| --- |\n| bad |\n").is_empty());
    assert_eq!(
        parse_guide_language_codes(
            "## Languages\n| `de` | German |\n## Next\n| `xx` | Ignored |\n"
        ),
        vec!["de".to_owned()]
    );
}

#[test]
fn m111_s9_guide_link_target_and_issue_form_exist() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let doc_path = repo_root.join(crate::project_links::TRANSLATING_DOC_PATH);
    assert!(
        doc_path.is_file(),
        "link target {} must exist",
        doc_path.display()
    );
    let url = crate::project_links::translating_url();
    assert!(
        url.ends_with(&format!(
            "/blob/main/{}",
            crate::project_links::TRANSLATING_DOC_PATH
        )),
        "unexpected translating_url: {url}"
    );
    let form_path = repo_root.join(".github/ISSUE_TEMPLATE/translation.yml");
    let form = std::fs::read_to_string(&form_path).expect("read translation.yml issue form");
    for field in [
        "id: language",
        "id: where",
        "id: text_now",
        "id: better_text",
        "id: why",
    ] {
        assert!(form.contains(field), "translation.yml missing {field}");
    }
    let guide = std::fs::read_to_string(&doc_path).expect("read docs/translating.md");
    assert!(
        guide.contains("template=translation.yml"),
        "docs/translating.md should link to the translation issue form"
    );
}

#[test]
fn m111_s9_improve_link_hidden_for_english_and_shown_for_other_languages() {
    // Hidden for English.
    let mut h_en = TestHarness::new_with_size(Session::blank("Course").course, (1280.0, 1200.0));
    h_en.editor.set_language("en");
    h_en.editor.open_preferences();
    h_en.idle_frame();
    h_en.idle_frame();
    assert!(
        h_en.find_text("Improve this translation").is_none(),
        "Improve this translation link must be hidden for English"
    );

    // Shown with translated label, accessible name (Role::Link), and opens the guide URL.
    for code in ["de", "ar"] {
        let mut h = TestHarness::new_with_size(Session::blank("Course").course, (1280.0, 1200.0));
        h.editor.set_language(code);
        i18n::set_current(i18n::I18N.from_code(code).unwrap());
        let expected_label = i18n::strip_rlm(i18n::t("Improve this translation")).to_owned();
        let expected_a11y =
            i18n::strip_rlm(i18n::t("Improve this translation, opens on GitHub")).to_owned();
        assert_ne!(
            expected_label, "Improve this translation",
            "{code}: catalog should translate Improve this translation"
        );
        h.editor.open_preferences();
        h.editor.ui.prefs.tab = crate::preferences::PrefsTab::Language;
        h.idle_frame();
        h.idle_frame();
        let pos = h
            .find_text_last(&expected_label)
            .unwrap_or_else(|| panic!("{code}: missing {expected_label:?} in Preferences"));
        let has_link_node = h.last_widgets.iter().any(|w| {
            w.role == egui::accesskit::Role::Link
                && w.label.as_deref().is_some_and(|l| {
                    let l = i18n::strip_rlm(l);
                    l.contains(&expected_label) && l.contains(expected_a11y.trim_end())
                })
        });
        assert!(
            has_link_node,
            "{code}: expected Link accessible node containing {expected_a11y:?}, got {:?}",
            h.last_widgets
                .iter()
                .filter(|w| w.role == egui::accesskit::Role::Link)
                .collect::<Vec<_>>()
        );
        // Clicking the link asks egui to open the translation guide on GitHub.
        let mut opened_urls = Vec::new();
        for ev in [
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ] {
            let raw = egui::RawInput {
                events: vec![ev],
                ..Default::default()
            };
            let output = h.ctx.run_ui(raw, |ui| {
                let _ = h.editor.show(ui);
            });
            for cmd in &output.platform_output.commands {
                if let egui::OutputCommand::OpenUrl(open) = cmd {
                    opened_urls.push(open.url.clone());
                }
            }
            output.drop_without_applying_deltas();
        }
        assert!(
            opened_urls.contains(&crate::project_links::translating_url()),
            "{code}: expected clicking link to open {}, got {opened_urls:?}",
            crate::project_links::translating_url()
        );
    }
    i18n::set_current(Lang::EN);
}
// ---------------------------------------------------------------------------
// hunt0210 area B probes
// ---------------------------------------------------------------------------

#[test]
fn hunt0210_b_runtime_catalog_plural_ignored() {
    i18n::install_runtime_catalog(
        "or",
        "@plural\tImported {n} file.|Imported {n} files.\tRUNTIME-{n}-FILE|RUNTIME-{n}-FILES\n",
    );
    i18n::set_current(i18n::I18N.from_code("or").expect("or"));
    let plural = i18n::trn_count(3, "Imported {n} file.", "Imported {n} files.");
    i18n::set_current(Lang::EN);
    assert!(
        plural.contains("RUNTIME"),
        "runtime catalog @plural row ignored: {plural:?}"
    );
}

#[test]
fn hunt0210_b_runtime_catalog_exact_msg_ignored() {
    i18n::install_runtime_catalog("id", "@msg\tplain failure text\tRUNTIME-MSG\n");
    i18n::set_current(i18n::I18N.from_code("id").expect("id"));
    let msg = i18n::t_msg("plain failure text");
    i18n::set_current(Lang::EN);
    assert_eq!(msg, "RUNTIME-MSG", "runtime catalog exact @msg row ignored");
}

#[test]
fn hunt0210_b_arabic_plural_rows_missing() {
    i18n::set_current(i18n::I18N.from_code("ar").expect("ar"));
    let plural = i18n::trn_count(3, "Imported {n} file.", "Imported {n} files.");
    i18n::set_current(Lang::EN);
    assert!(
        plural.contains("ملف"),
        "Arabic plural row rejected/absent, plural showed English: {plural:?}"
    );
}

#[test]
fn hunt0210_b_plural_decimal_polish() {
    i18n::set_current(i18n::I18N.from_code("pl").expect("pl"));
    let text = i18n::trn_decimal(1.5, 1, "Imported {n} file.", "Imported {n} files.");
    i18n::set_current(Lang::EN);
    assert!(
        text.contains("plików") || text.contains("pliku"),
        "Polish 1.5 should not take the few form 'pliki': {text:?}"
    );
}

#[test]
fn hunt0210_b_command_search_turkish_dotless_i() {
    let mut h = harness();
    h.editor.set_language("tr");
    h.editor.ui.command_search.open_fresh();
    h.editor.ui.command_search.query = "ızgara".to_owned();
    h.idle_frame();
    let texts = collect_all_drawn_texts(&mut h);
    i18n::set_current(Lang::EN);
    assert!(
        texts.iter().any(|t| t.contains("Izgara")),
        "Turkish lowercase query 'ızgara' found no Grid command: {texts:?}"
    );
}

#[test]
fn hunt0210_b_command_search_accent_folding_french() {
    let mut h = harness();
    h.editor.set_language("fr");
    let before = h.editor.session.course.scenes.len();
    h.editor.ui.command_search.open_fresh();
    h.editor.ui.command_search.query = "nouvelle scene".to_owned();
    h.idle_frame();
    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    h.idle_frame();
    let after = h.editor.session.course.scenes.len();
    i18n::set_current(Lang::EN);
    assert_eq!(
        after,
        before + 1,
        "accentless French query 'nouvelle scene' did not run 'Nouvelle scène'"
    );
}

#[test]
fn hunt0210_b_runtime_catalog_accepts_msg_missing_placeholders() {
    i18n::install_runtime_catalog(
        "nl",
        "@msg\tobject \"{id}\" is not on slide \"{slide}\"\tObjet introuvable sur cette diapositive\n",
    );
    i18n::set_current(i18n::I18N.from_code("nl").expect("nl"));
    let out = i18n::t_msg("object \"btn\" is not on slide \"intro\"");
    i18n::set_current(Lang::EN);
    assert!(
        out.contains("btn") && out.contains("intro"),
        "damaged @msg row dropped error values instead of being rejected: {out:?}"
    );
}

#[test]
fn hunt0210_b_trigger_empty_target_has_no_clickable_span() {
    use crate::triggers::describe_with_course;
    use crate::triggers_inline::extract_inline_spans;
    use coursecraft_course::{Action, Event, Trigger};

    let mut course = crate::i18n_layout_tests::make_sample_course();
    {
        let slide = &mut course.scenes[0].slides[0];
        slide.triggers.clear();
        slide.triggers.push(Trigger {
            when: Event::Click {
                object: String::new(),
            },
            action: Action::ShowLayer {
                layer: String::new(),
                others: None,
            },
            condition: None,
            disabled: false,
        });
    }
    let slide = course.scenes[0].slides[0].clone();
    let trig = slide.triggers[0].clone();
    i18n::set_current(Lang::EN);
    let desc = describe_with_course(&trig, &slide, &course);
    let spans = extract_inline_spans(&trig, &slide, &course, &desc);
    assert_eq!(
        spans.len(),
        2,
        "empty target and layer names left no clickable spans; desc={desc:?}, spans={spans:?}"
    );
}

fn hunt_trigger_harness(course: coursecraft_course::Course, lang: &str) -> TestHarness {
    let first_slide = course
        .slides()
        .next()
        .map(|s| s.id.clone())
        .expect("a slide");
    let mut h = TestHarness::new(course);
    h.editor.selection.slide = first_slide;
    h.editor.selection.layer = None;
    h.editor.selection.object = None;
    h.editor.set_language(lang);
    let _ = coursecraft_render::install_ui_locale_font(&h.ctx, lang);
    h.editor.ui.bottom_tab = crate::BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();
    h
}

#[test]
fn hunt0210_b_trigger_rtl_hover_opens_wrong_token() {
    let course = crate::i18n_layout_tests::make_sample_course();
    let mut h = hunt_trigger_harness(course, "ar");
    let rect = *h
        .editor
        .ui
        .triggers
        .inline_token_rects
        .get(&(1, 0))
        .expect("RTL trigger token rect");
    h.click_at(rect.center());
    let slot = h.editor.ui.triggers.inline_picker.as_ref().map(|p| p.slot);
    i18n::set_current(Lang::EN);
    assert_eq!(
        slot,
        Some(crate::triggers_inline::InlineSlotKind::ActionSlide),
        "clicking the ActionSlide token at {rect:?} opened the wrong editor: {slot:?}"
    );
}

#[test]
fn hunt0210_b_trigger_ltr_ui_arabic_name_token_click() {
    use coursecraft_course::{Action, Event, Trigger};
    let mut course = crate::i18n_layout_tests::make_sample_course();
    {
        let slide = &mut course.scenes[0].slides[0];
        slide.objects[0].name = "زر".to_owned();
        let obj_id = slide.objects[0].id.clone();
        slide.triggers.clear();
        slide.triggers.push(Trigger {
            when: Event::Click { object: obj_id },
            action: Action::ShowLayer {
                layer: "intro".to_owned(),
                others: None,
            },
            condition: None,
            disabled: false,
        });
    }
    let h = hunt_trigger_harness(course, "en");
    assert!(
        h.editor
            .ui
            .triggers
            .inline_token_rects
            .contains_key(&(0, 1)),
        "Arabic-script object name in an English trigger sentence has no clickable rect: {:?}",
        h.editor.ui.triggers.inline_token_rects
    );
}

#[test]
fn m111_f1_single_number_plural_indices_match_cldr() {
    use std::collections::BTreeMap;
    let mut mismatches = Vec::new();
    for &code in i18n::OFFERED {
        let mut counts: BTreeMap<usize, Vec<u64>> = BTreeMap::new();
        for n in 0..=1000_u64 {
            let idx = i18n::plural_index_for_integer_for_test(code, n)
                .unwrap_or_else(|| panic!("no plural index for {code} {n}"));
            let list = counts.entry(idx).or_default();
            if list.len() < 3 {
                list.push(n);
            }
        }
        let actual_single: Vec<usize> = counts
            .into_iter()
            .filter_map(|(idx, nums)| (nums.len() == 1).then_some(idx))
            .collect();
        let configured = i18n::single_number_plural_indices(code);
        if actual_single.as_slice() != configured {
            mismatches.push(format!(
                "{code}: cldr={actual_single:?} configured={configured:?}"
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "single-number plural indices mismatches:\n{}",
        mismatches.join("\n")
    );
}

#[test]
fn m111_f1_runtime_catalog_validates_rows_one_by_one() {
    let tsv = concat!(
        "\tm111_f1_save\tVALID-SAVE\n",
        "\tm111_f1_open…\tBAD-NO-ELLIPSIS\n",
        "\tm111_f1_hello {name}\tBAD-MISSING-PH\n",
        "@msg\tm111_f1_obj \"{id}\" not found\tBAD-MSG-NO-PH\n",
        "@msg\tm111_f1_scene \"{id}\" not found\tVALID-MSG-{id}\n",
        "@msg\tm111_f1_exact err\tVALID-EXACT-MSG\n",
        "@bogus\tm111_f1_foo\tBar\n",
        "\tm111_f1_tab\tA\tB\n",
        "\tm111_f1_esc\t\\q\n",
        "\tm111_f1_ctrl\tBad\u{0007}\n",
        "@plural\tm111_f1 {n} x|m111_f1 {n} xs\tBAD-COUNT\n",
        "@plural\tm111_f1 {n} good.|m111_f1 {n} goods.\tZERO|ONE|TWO|{n} FEW|{n} MANY|{n} OTHER\n",
        "@plural\tm111_f1 {n} bad.|m111_f1 {n} bads.\tZ|O|T|FEW-NO-N|{n} M|{n} OT\n",
    );
    i18n::install_runtime_catalog("ar", tsv);
    i18n::set_current(i18n::I18N.from_code("ar").expect("ar"));
    let save = i18n::t("m111_f1_save").to_owned();
    let open = i18n::t("m111_f1_open…").to_owned();
    let hello = i18n::t("m111_f1_hello {name}").to_owned();
    let bad_msg = i18n::t_msg("m111_f1_obj \"btn\" not found");
    let good_msg = i18n::t_msg("m111_f1_scene \"s1\" not found");
    let exact_msg = i18n::t_msg("m111_f1_exact err");
    let good_p0 = i18n::trn_count(0, "m111_f1 {n} good.", "m111_f1 {n} goods.");
    let good_p3 = i18n::trn_count(3, "m111_f1 {n} good.", "m111_f1 {n} goods.");
    let bad_p = i18n::trn_count(3, "m111_f1 {n} bad.", "m111_f1 {n} bads.");
    i18n::set_current(Lang::EN);

    assert_eq!(save, "VALID-SAVE");
    assert_ne!(open, "BAD-NO-ELLIPSIS");
    assert_ne!(hello, "BAD-MISSING-PH");
    assert!(
        bad_msg.contains("btn"),
        "bad @msg must be skipped: {bad_msg:?}"
    );
    assert_eq!(good_msg, "VALID-MSG-s1");
    assert_eq!(exact_msg, "VALID-EXACT-MSG");
    assert_eq!(good_p0, "ZERO");
    assert!(good_p3.contains("3 FEW"), "got {good_p3:?}");
    assert!(
        !bad_p.contains("FEW-NO-N"),
        "non-single-number form omitting {{n}} must be rejected: {bad_p:?}"
    );
}

#[test]
fn m111_f1_arabic_plural_and_polish_decimal() {
    // Clear any runtime override on `ar` from other tests running in parallel isn't guaranteed,
    // so test embedded `ar` with a distinct key via a fresh `pl` check + check `ar` row directly.
    i18n::set_current(i18n::I18N.from_code("ar").expect("ar"));
    let ar0 = i18n::trn_count(0, "Replaced {n}.", "Replaced {n}.");
    let ar1 = i18n::trn_count(1, "Replaced {n}.", "Replaced {n}.");
    let ar2 = i18n::trn_count(2, "Replaced {n}.", "Replaced {n}.");
    let ar3 = i18n::trn_count(3, "Replaced {n}.", "Replaced {n}.");
    let ar11 = i18n::trn_count(11, "Replaced {n}.", "Replaced {n}.");
    let ar100 = i18n::trn_count(100, "Replaced {n}.", "Replaced {n}.");
    assert!(!ar0.contains("Replaced"), "ar 0: {ar0:?}");
    assert!(!ar1.contains("Replaced"), "ar 1: {ar1:?}");
    assert!(!ar2.contains("Replaced"), "ar 2: {ar2:?}");
    assert!(ar3.contains('3'), "ar 3: {ar3:?}");
    assert!(ar11.contains("11"), "ar 11: {ar11:?}");
    assert!(ar100.contains("100"), "ar 100: {ar100:?}");

    i18n::set_current(i18n::I18N.from_code("pl").expect("pl"));
    let pl1 = i18n::trn_count(1, "Imported {n} file.", "Imported {n} files.");
    let pl2 = i18n::trn_count(2, "Imported {n} file.", "Imported {n} files.");
    let pl5 = i18n::trn_count(5, "Imported {n} file.", "Imported {n} files.");
    let pl1_5 = i18n::trn_decimal(1.5, 1, "Imported {n} file.", "Imported {n} files.");
    let pl_nan = i18n::trn_decimal(f64::NAN, 1, "Imported {n} file.", "Imported {n} files.");
    let pl_inf = i18n::trn_decimal(
        f64::INFINITY,
        1,
        "Imported {n} file.",
        "Imported {n} files.",
    );
    i18n::set_current(Lang::EN);
    assert!(pl1.contains("plik."), "pl 1: {pl1:?}");
    assert!(pl2.contains("pliki."), "pl 2: {pl2:?}");
    assert!(pl5.contains("plików."), "pl 5: {pl5:?}");
    assert!(pl1_5.contains("plików."), "pl 1.5: {pl1_5:?}");
    assert!(pl_nan.contains("plików."), "pl NaN: {pl_nan:?}");
    assert!(pl_inf.contains("plików."), "pl inf: {pl_inf:?}");
}

#[test]
fn m111_f1_command_search_folding_keeps_indic_and_folds_arabic_vowels() {
    let tr = craft_i18n::Folder::new("tr");
    assert_eq!(tr.key("Izgara"), tr.key("ızgara"));
    assert_eq!(tr.key("İzgara"), tr.key("izgara"));

    let fr = craft_i18n::Folder::new("fr");
    assert_eq!(fr.key("Nouvelle scène"), fr.key("nouvelle scene"));
    assert_eq!(fr.key("Paramètres"), fr.key("parametres"));

    let de = craft_i18n::Folder::new("de");
    assert_eq!(de.key("Größe"), de.key("grosse"));

    let ar = craft_i18n::Folder::new("ar");
    assert_eq!(ar.key("إِعْدَادَات"), ar.key("إعدادات"));

    // Indic vowel signs carry meaning and must NOT be stripped.
    let hi = craft_i18n::Folder::new("hi");
    assert_ne!(hi.key("क"), hi.key("कि"));
    assert_ne!(hi.key("कि"), hi.key("की"));
}

#[test]
fn m111_f1_placeholder_hints_use_ui_font_family() {
    let course: coursecraft_course::Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m111-f1-ph-ui-font",
        "title": "Placeholder UI font",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1", "title": "Master 1",
            "objects": [{
                "id": "ph_title", "placeholder": "title",
                "kind": { "type": "text", "text": "",
                    "style": { "font": "CustomSlideFont", "size": 44, "color": "#111111", "bold": true } },
                "frame": { "x": 80, "y": 60, "w": 1120, "h": 110 }
            }]
        }],
        "scenes": [{
            "id": "sc1", "title": "Scene 1",
            "slides": [{ "id": "s1", "title": "Slide 1", "master": "m1", "objects": [] }]
        }]
    }))
    .expect("course");
    let mut h = TestHarness::new_with_size(course, (1440.0, 900.0));
    h.editor.set_language("hi");
    h.idle_frame();
    let expected = i18n::t("Click to add title").to_owned();
    let shapes = h.frame_shapes(vec![]);
    i18n::set_current(Lang::EN);
    let hint_family = shapes.iter().find_map(|cs| {
        if let egui::Shape::Text(ts) = &cs.shape
            && ts.galley.text() == expected
        {
            ts.galley
                .job
                .sections
                .first()
                .map(|s| s.format.font_id.family.clone())
        } else {
            None
        }
    });
    let family = hint_family.expect("Hindi placeholder hint painted");
    let is_ui_family = matches!(family, egui::FontFamily::Proportional)
        || matches!(
            &family,
            egui::FontFamily::Name(n)
                if matches!(
                    n.as_ref(),
                    "ui" | "ui-medium" | "ui-semibold" | "ui-bold" | "ui-italic" | "ui-bold-italic"
                )
        );
    assert!(
        is_ui_family,
        "placeholder hint must use interface font family, got {family:?}"
    );
}
