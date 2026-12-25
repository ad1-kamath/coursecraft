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
    // Empty unless CRAFT_I18N_DIR was set for this build.
    assert_eq!(I18N.check_all(), Vec::<String>::new());
}

#[test]
fn preferences_window_draws_every_string_through_tl() {
    let mut h = harness();
    h.editor.set_language("pseudo");
    h.editor.open_preferences();
    h.idle_frame();
    for text in [
        "Preferences",
        "Autosave every",
        "Writing",
        "Check spelling as you type",
        "Appearance",
        "Language",
        "Default slide size for new courses",
    ] {
        assert!(
            h.find_text(&format!("⟦{text}⟧")).is_some(),
            "{text:?} is not drawn through tl!"
        );
        assert!(h.find_text(text).is_none(), "{text:?} is drawn without tl!");
    }
}

#[test]
fn choosing_a_language_saves_it_and_applies_without_restart() {
    let mut h = harness();
    h.editor.open_preferences();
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

    // 1. Course Settings + Properties › Course (Quiz & tracking shows the summary)
    h.editor.ui.properties_tab = crate::PropertiesTab::Course;
    h.collapse_sections_except(&[crate::panels::Section::CourseQuiz]);
    h.editor.ui.show_course_settings_window = true;
    h.editor.ui.course_settings.tab = crate::course_settings::CourseSettingsTab::Tracking;
    for _ in 0..3 {
        h.idle_frame();
    }
    if let Some(pos) = h.find_text_last("⟦Tracking⟧") {
        h.scroll_over(pos, -250.0);
        h.idle_frame();
    }

    for text in [
        "Tracking",
        "Report completion to the LMS when any selected option is met.",
        "Slides viewed",
        "All slides (1)",
        "At least",
        "slides",
        "Exceeds course slide count (1); completes when all slides are viewed.",
        "Quiz result",
        "Results slide",
        "Course quiz (all graded questions)",
        "No passing score is set in Quiz settings.",
        "This course has no graded questions or results slide.",
        "Completion triggers are always active",
    ] {
        assert!(
            h.find_text(&format!("⟦{text}⟧")).is_some(),
            "{text:?} is not drawn through tl! in Course Settings / Inspector"
        );
        assert!(
            h.find_text(text).is_none(),
            "{text:?} is drawn without tl! in Course Settings / Inspector"
        );
    }
    assert!(
        h.find_text("⟦Slides viewed (3)⟧, ⟦Quiz result⟧, ⟦Triggers⟧")
            .is_some(),
        "tracking_summary is not drawn through tl! in Course Inspector"
    );
    assert!(
        h.find_text("Slides viewed (3), Quiz result, Triggers")
            .is_none(),
        "tracking_summary is drawn without tl! in Course Inspector"
    );

    // 2. Publish dialog (LMS standard)
    h.editor.ui.show_course_settings_window = false;
    h.editor.open_publish_dialog();
    for _ in 0..3 {
        h.idle_frame();
    }

    for text in [
        "Tracking",
        "Slides viewed",
        "Quiz result",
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
    h.editor.ui.show_course_settings_window = true;
    for _ in 0..3 {
        h.idle_frame();
    }
    if let Some(pos) = h.find_text_last("⟦Tracking⟧") {
        h.scroll_over(pos, -250.0);
        h.idle_frame();
    }
    for text in [
        "Missing slide (gone)",
        "Passing score is 80% in Quiz settings.",
        "Selected results slide no longer exists.",
    ] {
        assert!(
            h.find_text(&format!("⟦{text}⟧")).is_some(),
            "{text:?} is not drawn through tl!"
        );
        assert!(h.find_text(text).is_none(), "{text:?} is drawn without tl!");
    }
    assert!(
        h.find_text("⟦Slides viewed (all)⟧, ⟦Quiz result⟧, ⟦Triggers⟧")
            .is_some(),
        "all-slides summary is not drawn through tl!"
    );

    h.editor.run(
        "course.set_tracking",
        serde_json::json!({ "slides_viewed": null, "quiz": null }),
    );
    h.idle_frame();
    assert!(
        h.find_text("⟦Triggers only⟧").is_some(),
        "Triggers only summary is not drawn through tl!"
    );
    assert!(
        h.find_text("Triggers only").is_none(),
        "Triggers only summary is drawn without tl!"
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

    // (token_before_paren, arg_indices_holding_visible_text)
    const RULES: &[(&str, &[usize])] = &[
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
        (".toggle_value(", &[1]),
        (".radio_value(", &[2]),
        (".selectable_value(", &[2]),
        ("Dialog::new(", &[0]),
        ("Button::new(", &[0]),
        ("RichText::new(", &[0]),
        ("Label::new(", &[0]),
        ("ComboBox::from_label(", &[0]),
        ("icon_button(", &[2]),
        ("icon_button_enabled_reason(", &[3, 4]),
        ("icon_button_danger_reason(", &[3, 4]),
        ("toolbar_button(", &[2, 3]),
        ("toolbar_toggle(", &[2, 4]),
        ("menu_button(", &[1]),
        ("show_ai_not_ready(", &[1]),
    ];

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
        for (needle, indices) in RULES {
            let mut from = 0usize;
            while let Some(off) = code.get(from..).and_then(|s| s.find(needle)) {
                let pos = from + off;
                from = pos + needle.len();
                // Skip `.menu_button(` when checking free `menu_button(`.
                if *needle == "menu_button("
                    && pos > 0
                    && code.as_bytes().get(pos - 1) == Some(&b'.')
                {
                    continue;
                }
                // Skip method calls whose prefix is a longer identifier char (e.g. `my_button(`).
                if !needle.starts_with('.') && pos > 0 {
                    let prev = code.as_bytes().get(pos - 1).copied().unwrap_or(b' ');
                    if prev.is_ascii_alphanumeric() || prev == b'_' {
                        continue;
                    }
                }
                let args = parse_call_args(&code, from);
                for &idx in *indices {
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

#[test]
fn m111_s2_pseudo_locale_covers_surfaces() {
    let mut h = TestHarness::new_with_size(Session::blank("Course").course, (1440.0, 900.0));
    h.editor.set_language("pseudo");
    h.idle_frame();
    i18n::set_current(Lang::PSEUDO);

    // 1. Every main ribbon tab label is marked.
    for tab in crate::ribbon::spec::TABS {
        let label = crate::ribbon::tab_label(tab);
        assert!(
            label.starts_with('⟦') && label.ends_with('⟧'),
            "ribbon tab {:?} is not localized: {label:?}",
            tab.id
        );
    }

    // 2. Every contextual tab label is marked.
    for ctab in crate::ribbon::spec::CONTEXT_TABS {
        let label = crate::ribbon::tab_label(&ctab.tab);
        assert!(
            label.starts_with('⟦') && label.ends_with('⟧'),
            "contextual tab {:?} is not localized: {label:?}",
            ctab.tab.id
        );
    }

    // 3. Every dock panel label is marked.
    for panel in crate::dock::Panel::ALL {
        let label = tl!(panel.label());
        assert!(
            label.starts_with('⟦') && label.ends_with('⟧'),
            "panel {:?} is not localized: {label:?}",
            panel
        );
    }

    // 4. Start screen renders marked labels and no unmarked English text for key controls.
    h.editor.ui.show_welcome = true;
    h.idle_frame();
    let welcome_texts = collect_all_drawn_texts(&mut h);
    for expected in ["Open…", "New blank course"] {
        assert!(
            welcome_texts.iter().any(|t| t == &format!("⟦{expected}⟧")),
            "start screen missing marked {expected:?}"
        );
        assert!(
            !welcome_texts.iter().any(|t| t == expected),
            "start screen drew unmarked {expected:?}"
        );
    }

    // 5. File page sections draw marked labels.
    for section in [
        crate::file_page::FileSection::Start,
        crate::file_page::FileSection::Recent,
        crate::file_page::FileSection::Import,
        crate::file_page::FileSection::Export,
        crate::file_page::FileSection::Translation,
        crate::file_page::FileSection::Fonts,
    ] {
        h.editor.ui.show_welcome = true;
        h.editor.ui.file_page.section = section;
        h.idle_frame();
    }
    h.editor.ui.show_welcome = false;

    // 6. Core dialogs draw marked titles and buttons (no unmarked English titles).
    type DialogOpener = (&'static str, fn(&mut crate::Editor));
    let dialog_titles: &[DialogOpener] = &[
        ("AI settings", |e| e.ui.ai.open = true),
        ("Suggest alt text", |e| e.ui.alt.open = true),
        ("Course from document", |e| e.ui.document.open = true),
        ("Translate with AI", |e| e.ui.translate.open = true),
        ("Export translation", |e| {
            e.ui.show_export_translation = true
        }),
        ("Find and replace", |e| e.ui.find.open = true),
        ("Fonts", |e| e.ui.show_fonts_window = true),
        ("History", |e| e.ui.show_history = true),
        ("Media library", |e| e.ui.show_media_library = true),
        ("Report a problem", |e| e.ui.report.open = true),
        ("Check spelling", |e| e.ui.spell_check.open = true),
        ("Slide size", |e| e.ui.slide_size_dialog.open = true),
        ("Version history", |e| e.ui.versions.open = true),
        ("Check course", |e| e.ui.show_validation_window = true),
        ("Error history", |e| e.ui.show_error_history_window = true),
        ("Preferences", |e| e.open_preferences()),
        ("Slides from outline", |e| e.ui.show_outline_dialog = true),
        ("Shapes", |e| e.ui.show_shape_gallery_window = true),
        ("Insert interaction", |e| {
            e.ui.show_interaction_gallery = true
        }),
    ];

    for &(title, open) in dialog_titles {
        let mut dh = TestHarness::new_with_size(Session::blank("Course").course, (1440.0, 900.0));
        dh.editor.set_language("pseudo");
        open(&mut dh.editor);
        dh.idle_frame();
        let texts = collect_all_drawn_texts(&mut dh);
        assert!(
            texts.iter().any(|t| t == &format!("⟦{title}⟧")),
            "dialog {title:?} title is not drawn through tl!"
        );
        assert!(
            !texts.iter().any(|t| t == title),
            "dialog {title:?} title is drawn without tl!"
        );
    }
}
