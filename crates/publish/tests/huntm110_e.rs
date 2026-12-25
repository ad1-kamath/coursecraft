//! Adversarial tests for M110 Area E: publishing, unused masters, fonts, and review.

use std::sync::Arc;

use coursecraft_course::{Course, FontStyle};
use coursecraft_publish::{
    PackageFile, PackageInput, PackageStandard, PublishFontLookup, PublishFontProvider,
    ReviewOptions, auto_embed_fonts_with_media, build_package_standard, build_review_files,
};
use coursecraft_scorm::Standard;
use coursecraft_xapi::Flavor;
use serde_json::{Value, json};
use skrifa::MetadataProvider as _;

fn read_open_font(rel: &str) -> Arc<[u8]> {
    let path = format!("{}/../open-fonts/fonts/{rel}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).expect("open font file exists");
    Arc::from(bytes)
}

fn font_has_char(bytes: &[u8], ch: char) -> bool {
    let font = skrifa::FontRef::new(bytes).expect("valid font");
    font.charmap().map(ch).is_some()
}

fn dummy_player() -> Vec<PackageFile> {
    vec![
        PackageFile {
            path: "index.html".to_owned(),
            bytes: Arc::from(
                b"<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>CourseCraft player</title><script type=\"module\">import init from './app-abc.js';</script></head><body><canvas id=\"coursecraft_canvas\"></canvas></body></html>".as_slice(),
            ),
        },
        PackageFile {
            path: "app-abc.js".to_owned(),
            bytes: Arc::from(
                b"let wasm;\nfunction initSync(module) { return module; }\nasync function __wbg_init(module) { return module; }\nexport { initSync, __wbg_init as default };\n".as_slice(),
            ),
        },
        PackageFile {
            path: "app-abc_bg.wasm".to_owned(),
            bytes: Arc::from(b"\0asm\x01\0\0\0".as_slice()),
        },
    ]
}

fn publish_std(
    course: &Course,
    standard: PackageStandard,
    media: &dyn Fn(&str) -> Option<Arc<[u8]>>,
) -> Vec<PackageFile> {
    let player = dummy_player();
    let json = course.to_json_compact().expect("serialize");
    build_package_standard(
        &PackageInput {
            course,
            course_json: &json,
            player_files: &player,
            media,
            transcoder: None,
            progress: None,
            cancel: None,
        },
        standard,
    )
    .expect("publish succeeds")
}

/// A course using the Atlas pack font pair (`Gelasio` heading + `Source Sans 3` body)
/// where a slide has a short text box in each font and a question slide uses default
/// prompt/choice styling (`prompt_style: None`, `answer_style: None`).
/// `author_subset` only sees glyphs collected by `visit_text_runs`, which hardcodes
/// `"Inter"` for `out.emit(...)` (question prompts, choices, accepted answers, etc.),
/// so characters unique to the question are stripped from the published pack fonts.
#[test]
fn huntm110_e_pack_question_prompt_and_choices_glyphs_stripped() {
    let gelasio_bold = read_open_font("gelasio/bold.ttf");
    let source_sans_reg = read_open_font("source-sans-3/regular.ttf");
    assert!(font_has_char(&gelasio_bold, 'Q'));
    assert!(font_has_char(&gelasio_bold, '?'));
    assert!(font_has_char(&source_sans_reg, 'Z'));
    assert!(font_has_char(&source_sans_reg, 'x'));

    let value = json!({
        "schema_version": 1,
        "id": "atlas-q",
        "title": "Atlas Quiz",
        "theme": {
            "background": "#FFFFFF",
            "background_2": "#F4F1EC",
            "text": "#1E242B",
            "accent": "#2E5E8A",
            "font": "Source Sans 3",
            "heading_font": "Gelasio"
        },
        "fonts": [
            { "family": "Gelasio", "style": "bold", "src": "fonts/gelasio/bold.ttf" },
            { "family": "Source Sans 3", "style": "regular", "src": "fonts/source-sans-3/regular.ttf" }
        ],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [
                {
                    "id": "s1",
                    "title": "Intro",
                    "objects": [
                        {
                            "id": "h",
                            "kind": { "type": "text", "text": "Hi", "style": { "font": "Gelasio", "bold": true, "size": 32.0 } },
                            "frame": { "x": 40, "y": 40, "w": 400, "h": 60 }
                        },
                        {
                            "id": "b",
                            "kind": { "type": "text", "text": "Hi", "style": { "font": "Source Sans 3", "size": 18.0 } },
                            "frame": { "x": 40, "y": 120, "w": 400, "h": 60 }
                        }
                    ]
                },
                {
                    "id": "s2",
                    "title": "Quiz",
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "Quartz?",
                        "choices": [
                            { "id": "a", "text": "Zebra", "correct": true },
                            { "id": "b", "text": "Jinx" }
                        ]
                    }
                }
            ]
        }]
    });
    let course = Course::from_json(&value.to_string()).expect("course");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        match src {
            "fonts/gelasio/bold.ttf" => Some(Arc::clone(&gelasio_bold)),
            "fonts/source-sans-3/regular.ttf" => Some(Arc::clone(&source_sans_reg)),
            _ => None,
        }
    };
    let files = publish_std(&course, PackageStandard::Web, &media);
    let pub_gelasio = files
        .iter()
        .find(|f| f.path == "media/fonts/gelasio/bold.ttf")
        .expect("gelasio embedded");
    let pub_source = files
        .iter()
        .find(|f| f.path == "media/fonts/source-sans-3/regular.ttf")
        .expect("source sans embedded");

    let missing_prompt: Vec<char> = "Quartz?"
        .chars()
        .filter(|&ch| !font_has_char(&pub_gelasio.bytes, ch))
        .collect();
    let missing_choices: Vec<char> = "ZebraJinx"
        .chars()
        .filter(|&ch| !font_has_char(&pub_source.bytes, ch))
        .collect();
    assert!(
        missing_prompt.is_empty() && missing_choices.is_empty(),
        "published pack fonts lost question glyphs: Gelasio bold missing {missing_prompt:?} (from \"Quartz?\"), Source Sans 3 missing {missing_choices:?} (from \"ZebraJinx\")"
    );
}

/// Unstyled buttons, checkboxes, radio options, and text-entry placeholders are
/// drawn in `theme.font` (`question_body_font`), yet `author_face_chars` omits them
/// because `walk_object` emits `TextStyle::default()` (`"Inter"`) or `out.emit(...)`.
#[test]
fn huntm110_e_pack_button_and_controls_glyphs_stripped() {
    let source_sans_reg = read_open_font("source-sans-3/regular.ttf");
    let value = json!({
        "schema_version": 1,
        "id": "atlas-ctrl",
        "title": "Atlas Controls",
        "theme": {
            "background": "#FFFFFF",
            "background_2": "#F4F1EC",
            "text": "#1E242B",
            "accent": "#2E5E8A",
            "font": "Source Sans 3",
            "heading_font": "Gelasio"
        },
        "fonts": [
            { "family": "Source Sans 3", "style": "regular", "src": "fonts/source-sans-3/regular.ttf" }
        ],
        "variables": [{ "name": "ans", "value": "" }],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Controls",
                "objects": [
                    {
                        "id": "b",
                        "kind": { "type": "text", "text": "Hi", "style": { "font": "Source Sans 3", "size": 18.0 } },
                        "frame": { "x": 40, "y": 40, "w": 400, "h": 40 }
                    },
                    {
                        "id": "btn",
                        "kind": { "type": "button", "label": "Quartz" },
                        "frame": { "x": 40, "y": 100, "w": 160, "h": 48 }
                    },
                    {
                        "id": "chk",
                        "kind": { "type": "checkbox", "label": "Zebra", "variable": "ans" },
                        "frame": { "x": 40, "y": 160, "w": 200, "h": 40 }
                    },
                    {
                        "id": "rad",
                        "kind": { "type": "radio_group", "variable": "ans", "options": [
                            { "label": "Jinx", "value": "j" }
                        ]},
                        "frame": { "x": 40, "y": 210, "w": 200, "h": 60 }
                    }
                ]
            }]
        }]
    });
    let course = Course::from_json(&value.to_string()).expect("course");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "fonts/source-sans-3/regular.ttf").then(|| Arc::clone(&source_sans_reg))
    };
    let files = publish_std(&course, PackageStandard::Web, &media);
    let pub_source = files
        .iter()
        .find(|f| f.path == "media/fonts/source-sans-3/regular.ttf")
        .expect("source sans embedded");

    let missing: Vec<char> = "QuartzZebraJinx"
        .chars()
        .filter(|&ch| !font_has_char(&pub_source.bytes, ch))
        .collect();
    assert!(
        missing.is_empty(),
        "published Source Sans 3 lost control glyphs: {missing:?} (from button/checkbox/radio drawn in theme.font)"
    );
}

/// A review copy keeps a master that has a review comment pinned on it
/// (`published_view(..., for_review = true, ...)`), yet `auto_embed_fonts_with_media`
/// passes `&[]` to `without_unused_masters`, so fonts used only on that commented
/// master are never auto-embedded (and no missing-font warning is emitted).
#[test]
fn huntm110_e_review_auto_embed_misses_commented_master_font() {
    struct Provider(Arc<[u8]>);
    impl PublishFontProvider for Provider {
        fn lookup_font(&self, family: &str, style: FontStyle) -> PublishFontLookup {
            if family.eq_ignore_ascii_case("Review Only Face") && style == FontStyle::Regular {
                PublishFontLookup::Found {
                    style,
                    weight: Some(400),
                    bytes: self.0.to_vec(),
                    extension: "ttf",
                }
            } else {
                PublishFontLookup::Missing
            }
        }
    }
    let font_bytes = read_open_font("source-sans-3/regular.ttf");
    let value = json!({
        "schema_version": 1,
        "id": "rev-font",
        "title": "Review Font",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{ "id": "s1", "title": "One" }] }],
        "masters": [
            { "id": "m1", "title": "Master" },
            {
                "id": "l_commented",
                "title": "Commented Design",
                "master": "m1",
                "objects": [{
                    "id": "t",
                    "kind": { "type": "text", "text": "Hello", "style": { "font": "Review Only Face" } },
                    "frame": { "x": 10, "y": 10, "w": 200, "h": 40 }
                }]
            }
        ],
        "comments": [
            { "id": "c1", "slide_id": "l_commented", "reviewer": "R", "text": "Check this font" }
        ]
    });
    let course = Course::from_json(&value.to_string()).expect("course");
    let provider = Provider(font_bytes);
    let auto = auto_embed_fonts_with_media(&course, &[], Some(&provider));

    // Confirm review publish actually keeps `l_commented`.
    let player = dummy_player();
    let json = auto.course.to_json_compact().expect("json");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        auto.embedded_files
            .iter()
            .find(|(f, _)| f.src == src)
            .map(|(_, b)| Arc::from(b.as_slice()))
    };
    let review = build_review_files(
        &PackageInput {
            course: &auto.course,
            course_json: &json,
            player_files: &player,
            media: &media,
            transcoder: None,
            progress: None,
            cancel: None,
        },
        &|_| None,
        &ReviewOptions::default(),
    )
    .expect("review build");
    let html = String::from_utf8(
        review
            .files
            .iter()
            .find(|f| f.path == "review.html")
            .expect("review.html")
            .bytes
            .to_vec(),
    )
    .expect("utf8");
    assert!(
        html.contains("l_commented"),
        "review.html keeps the commented master"
    );
    assert!(
        auto.course
            .fonts
            .iter()
            .any(|f| f.family == "Review Only Face"),
        "auto_embed_fonts_with_media dropped font needed by commented master kept in review copy (embedded: {:?}, warnings: {:?})",
        auto.embedded_families,
        auto.warnings
    );
}

/// Publishing a course with an embedded pack font, master media, master triggers,
/// a parent master, a bank/question slide master, an unused layout, and OFL.txt
/// licences across all 6 formats keeps everything learners need and drops unused
/// designs and their media.
#[test]
fn huntm110_e_all_six_formats_with_pack_keep_needed_masters_media_and_licences() {
    let gelasio = read_open_font("gelasio/bold.ttf");
    let source = read_open_font("source-sans-3/regular.ttf");
    let ofl: Arc<[u8]> = Arc::from(b"SIL Open Font License 1.1".as_slice());

    let value: Value = json!({
        "schema_version": 1,
        "id": "all-fmt",
        "title": "All Formats",
        "theme": {
            "background": "#FFFFFF",
            "background_2": "#F4F1EC",
            "text": "#1E242B",
            "accent": "#2E5E8A",
            "font": "Source Sans 3",
            "heading_font": "Gelasio"
        },
        "fonts": [
            { "family": "Gelasio", "style": "bold", "src": "fonts/gelasio/bold.ttf" },
            { "family": "Source Sans 3", "style": "regular", "src": "fonts/source-sans-3/regular.ttf" }
        ],
        "variables": [{ "name": "hits", "value": 0 }],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [
                { "id": "s1", "title": "One", "master": "l_used" },
                { "id": "s2", "title": "Draw", "draw": { "bank": "b1", "count": 1 } }
            ]
        }],
        "banks": [{
            "id": "b1",
            "title": "Bank",
            "slides": [{
                "id": "q1",
                "title": "Q1",
                "master": "l_bank",
                "question": {
                    "kind": "true_false",
                    "prompt": "Ok?",
                    "choices": [
                        { "id": "t", "text": "True", "correct": true },
                        { "id": "f", "text": "False" }
                    ]
                }
            }]
        }],
        "templates": [{
            "id": "tpl1",
            "title": "Tpl",
            "master": "l_tpl",
            "objects": [{
                "id": "tpl_img",
                "kind": { "type": "image", "src": "tpl.png", "alt": "T" },
                "frame": { "x": 0, "y": 0, "w": 40, "h": 40 }
            }]
        }],
        "masters": [
            {
                "id": "m_parent",
                "title": "Parent",
                "objects": [
                    { "id": "pm", "kind": { "type": "image", "src": "parent.png", "alt": "P" },
                      "frame": { "x": 0, "y": 0, "w": 40, "h": 40 } },
                    { "id": "mb", "kind": { "type": "button", "label": "Go" },
                      "frame": { "x": 50, "y": 10, "w": 80, "h": 30 } }
                ],
                "triggers": [{
                    "when": { "event": "click", "object": "mb" },
                    "action": { "action": "set_variable", "variable": "hits", "value": 1 }
                }]
            },
            {
                "id": "l_used",
                "title": "Used",
                "master": "m_parent",
                "objects": [
                    { "id": "um", "kind": { "type": "image", "src": "used.png", "alt": "U" },
                      "frame": { "x": 0, "y": 50, "w": 40, "h": 40 } }
                ]
            },
            {
                "id": "l_unused",
                "title": "Unused",
                "master": "m_parent",
                "objects": [
                    { "id": "xm", "kind": { "type": "image", "src": "unused.png", "alt": "X" },
                      "frame": { "x": 0, "y": 50, "w": 40, "h": 40 } }
                ]
            },
            {
                "id": "l_bank",
                "title": "Bank Layout",
                "master": "m_parent",
                "objects": [
                    { "id": "bm", "kind": { "type": "image", "src": "bank.png", "alt": "B" },
                      "frame": { "x": 0, "y": 50, "w": 40, "h": 40 } }
                ]
            },
            {
                "id": "l_tpl",
                "title": "Template Layout",
                "master": "m_parent",
                "objects": [
                    { "id": "tm", "kind": { "type": "image", "src": "tpl_layout.png", "alt": "TL" },
                      "frame": { "x": 0, "y": 50, "w": 40, "h": 40 } }
                ]
            }
        ]
    });
    let course = Course::from_json(&value.to_string()).expect("course");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        match src {
            "fonts/gelasio/bold.ttf" => Some(Arc::clone(&gelasio)),
            "fonts/source-sans-3/regular.ttf" => Some(Arc::clone(&source)),
            "fonts/gelasio/OFL.txt" | "fonts/source-sans-3/OFL.txt" => Some(Arc::clone(&ofl)),
            _ => Some(Arc::from(src.as_bytes())),
        }
    };

    for std in [
        PackageStandard::Scorm(Standard::Scorm12),
        PackageStandard::Scorm(Standard::Scorm2004),
        PackageStandard::Xapi(Flavor::Cmi5),
        PackageStandard::Xapi(Flavor::Xapi),
        PackageStandard::Web,
    ] {
        let files = publish_std(&course, std, &media);
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        let cj = String::from_utf8(
            files
                .iter()
                .find(|f| f.path == "course.json")
                .expect("course.json")
                .bytes
                .to_vec(),
        )
        .expect("utf8");
        let parsed = Course::from_json(&cj).expect("parses");
        let mids: Vec<&str> = parsed.masters.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(mids, ["m_parent", "l_used", "l_bank"], "{std:?}");
        for expected in [
            "media/parent.png",
            "media/used.png",
            "media/bank.png",
            "media/fonts/gelasio/bold.ttf",
            "media/fonts/gelasio/OFL.txt",
            "media/fonts/source-sans-3/regular.ttf",
            "media/fonts/source-sans-3/OFL.txt",
        ] {
            assert!(paths.contains(&expected), "{std:?} missing {expected}");
        }
        for dropped in ["media/unused.png", "media/tpl.png", "media/tpl_layout.png"] {
            assert!(!paths.contains(&dropped), "{std:?} leaked {dropped}");
        }
        // Master trigger survives publish.
        let m_parent = parsed
            .masters
            .iter()
            .find(|m| m.id == "m_parent")
            .expect("m_parent");
        assert_eq!(m_parent.triggers.len(), 1, "{std:?}");
    }

    // Review copy too.
    let player = dummy_player();
    let json = course.to_json_compact().expect("json");
    let review = build_review_files(
        &PackageInput {
            course: &course,
            course_json: &json,
            player_files: &player,
            media: &media,
            transcoder: None,
            progress: None,
            cancel: None,
        },
        &|_| None,
        &ReviewOptions::default(),
    )
    .expect("review build");
    for expected in [
        "parent.png",
        "used.png",
        "bank.png",
        "fonts/gelasio/bold.ttf",
        "fonts/gelasio/OFL.txt",
        "fonts/source-sans-3/regular.ttf",
        "fonts/source-sans-3/OFL.txt",
    ] {
        assert!(
            review.inlined_media.iter().any(|m| m == expected),
            "review missing {expected}"
        );
    }
}

/// Publishing the repository's own M110 sample course (`examples/slide-designs`)
/// strips `?` from `media/fonts/raleway/bold.ttf` because `?` only appears in the
/// question prompt `"What do you do first when you see a spill?"`, which
/// `visit_text_runs` emits as `"Inter"` instead of `theme.heading_font` (`"Raleway"`).
#[test]
fn huntm110_e_sample_slide_designs_course_loses_prompt_question_mark() {
    let dir = format!(
        "{}/../../examples/slide-designs",
        env!("CARGO_MANIFEST_DIR")
    );
    let course_json = std::fs::read_to_string(format!("{dir}/course.json")).expect("sample course");
    let course = Course::from_json(&course_json).expect("parses");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        std::fs::read(format!("{dir}/media/{src}"))
            .ok()
            .map(Arc::from)
    };
    let files = publish_std(&course, PackageStandard::Web, &media);
    let raleway_bold = files
        .iter()
        .find(|f| f.path == "media/fonts/raleway/bold.ttf")
        .expect("raleway bold in package");
    assert!(
        font_has_char(&raleway_bold.bytes, '?'),
        "published sample course stripped '?' from media/fonts/raleway/bold.ttf (needed by the quiz prompt)"
    );
}

/// Text boxes with `style.font == ""` inherit `theme.font` when drawn, yet
/// `visit_text_runs` emits `""` instead of `theme.font`, so `author_subset`
/// strips their unique characters from the embedded pack body font.
#[test]
fn huntm110_e_pack_empty_font_name_text_box_glyphs_stripped() {
    let source_sans_reg = read_open_font("source-sans-3/regular.ttf");
    let value = json!({
        "schema_version": 1,
        "id": "empty-font",
        "title": "Empty Font",
        "theme": {
            "background": "#FFFFFF",
            "background_2": "#F4F1EC",
            "text": "#1E242B",
            "accent": "#2E5E8A",
            "font": "Source Sans 3"
        },
        "fonts": [
            { "family": "Source Sans 3", "style": "regular", "src": "fonts/source-sans-3/regular.ttf" }
        ],
        "scenes": [{
            "id": "sc", "title": "S",
            "slides": [{
                "id": "s1", "title": "One",
                "objects": [
                    {
                        "id": "t1",
                        "kind": { "type": "text", "text": "Hi", "style": { "font": "Source Sans 3", "size": 20.0 } },
                        "frame": { "x": 40, "y": 40, "w": 300, "h": 40 }
                    },
                    {
                        "id": "t2",
                        "kind": { "type": "text", "text": "Quartz", "style": { "font": "", "size": 20.0 } },
                        "frame": { "x": 40, "y": 100, "w": 300, "h": 40 }
                    }
                ]
            }]
        }]
    });
    let course = Course::from_json(&value.to_string()).expect("course");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "fonts/source-sans-3/regular.ttf").then(|| Arc::clone(&source_sans_reg))
    };
    let files = publish_std(&course, PackageStandard::Web, &media);
    let pub_source = files
        .iter()
        .find(|f| f.path == "media/fonts/source-sans-3/regular.ttf")
        .expect("source sans embedded");
    let missing: Vec<char> = "Quartz"
        .chars()
        .filter(|&ch| !font_has_char(&pub_source.bytes, ch))
        .collect();
    assert!(
        missing.is_empty(),
        "published Source Sans 3 stripped glyphs from empty-font text box: {missing:?}"
    );
}

/// A text variable (`%name%`) displayed inside a button label or question prompt
/// should disable subsetting of `theme.font` / `theme.heading_font` (since any
/// character can appear at runtime), yet `author_face_chars` never sees it and
/// subsets the pack font down to static glyphs only.
#[test]
fn huntm110_e_pack_variable_in_button_or_prompt_still_subsets_font() {
    let source_sans_reg = read_open_font("source-sans-3/regular.ttf");
    let value = json!({
        "schema_version": 1,
        "id": "var-btn",
        "title": "Var Btn",
        "variables": [{ "name": "learner", "value": "Zoe" }],
        "theme": {
            "background": "#FFFFFF",
            "background_2": "#F4F1EC",
            "text": "#1E242B",
            "accent": "#2E5E8A",
            "font": "Source Sans 3"
        },
        "fonts": [
            { "family": "Source Sans 3", "style": "regular", "src": "fonts/source-sans-3/regular.ttf" }
        ],
        "scenes": [{
            "id": "sc", "title": "S",
            "slides": [{
                "id": "s1", "title": "One",
                "objects": [
                    {
                        "id": "t1",
                        "kind": { "type": "text", "text": "Hi", "style": { "font": "Source Sans 3", "size": 20.0 } },
                        "frame": { "x": 40, "y": 40, "w": 300, "h": 40 }
                    },
                    {
                        "id": "b1",
                        "kind": { "type": "button", "label": "Continue, %learner%" },
                        "frame": { "x": 40, "y": 100, "w": 300, "h": 50 }
                    }
                ]
            }]
        }]
    });
    let course = Course::from_json(&value.to_string()).expect("course");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "fonts/source-sans-3/regular.ttf").then(|| Arc::clone(&source_sans_reg))
    };
    let files = publish_std(&course, PackageStandard::Web, &media);
    let pub_source = files
        .iter()
        .find(|f| f.path == "media/fonts/source-sans-3/regular.ttf")
        .expect("source sans embedded");
    assert!(
        font_has_char(&pub_source.bytes, 'Z')
            && font_has_char(&pub_source.bytes, 'o')
            && font_has_char(&pub_source.bytes, 'e'),
        "published Source Sans 3 was subsetted even though an unstyled button displays text variable %learner% (missing Z/o/e)"
    );
}

/// An unstyled button displaying a variable `%learner%` whose initial value is
/// `""` (filled by a `TextEntry` at runtime) still gets `theme.font` subsetted
/// down to static text-box glyphs, so any name the learner types loses glyphs.
#[test]
fn huntm110_e_pack_empty_var_in_button_still_subsets_font() {
    let source_sans_reg = read_open_font("source-sans-3/regular.ttf");
    let value = json!({
        "schema_version": 1,
        "id": "empty-var-btn",
        "title": "Empty Var Btn",
        "variables": [{ "name": "learner", "value": "" }],
        "theme": {
            "background": "#FFFFFF",
            "background_2": "#F4F1EC",
            "text": "#1E242B",
            "accent": "#2E5E8A",
            "font": "Source Sans 3"
        },
        "fonts": [
            { "family": "Source Sans 3", "style": "regular", "src": "fonts/source-sans-3/regular.ttf" }
        ],
        "scenes": [{
            "id": "sc", "title": "S",
            "slides": [{
                "id": "s1", "title": "One",
                "objects": [
                    {
                        "id": "t1",
                        "kind": { "type": "text", "text": "Hi", "style": { "font": "Source Sans 3", "size": 20.0 } },
                        "frame": { "x": 40, "y": 40, "w": 300, "h": 40 }
                    },
                    {
                        "id": "in1",
                        "kind": { "type": "text_entry", "variable": "learner", "placeholder": "Name" },
                        "frame": { "x": 40, "y": 100, "w": 300, "h": 40 }
                    },
                    {
                        "id": "b1",
                        "kind": { "type": "button", "label": "Continue, %learner%" },
                        "frame": { "x": 40, "y": 160, "w": 300, "h": 50 }
                    }
                ]
            }]
        }]
    });
    let course = Course::from_json(&value.to_string()).expect("course");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "fonts/source-sans-3/regular.ttf").then(|| Arc::clone(&source_sans_reg))
    };
    let files = publish_std(&course, PackageStandard::Web, &media);
    let pub_source = files
        .iter()
        .find(|f| f.path == "media/fonts/source-sans-3/regular.ttf")
        .expect("source sans embedded");
    assert!(
        font_has_char(&pub_source.bytes, 'Z')
            && font_has_char(&pub_source.bytes, 'o')
            && font_has_char(&pub_source.bytes, 'e'),
        "published Source Sans 3 was subsetted even though an unstyled button displays text variable %learner% (missing Z/o/e for learner input)"
    );
}

/// A text box using the legacy default font `"Open Sans"` is drawn in
/// `theme.font` (`"Source Sans 3"` when the Atlas pack is applied), yet
/// `visit_text_runs` emits `"Open Sans"`, so `author_subset` strips its unique
/// characters from the published `Source Sans 3` font file.
#[test]
fn huntm110_e_pack_open_sans_text_box_glyphs_stripped() {
    let source_sans_reg = read_open_font("source-sans-3/regular.ttf");
    let value = json!({
        "schema_version": 1,
        "id": "open-sans-theme",
        "title": "Open Sans Theme",
        "theme": {
            "background": "#FFFFFF",
            "background_2": "#F4F1EC",
            "text": "#1E242B",
            "accent": "#2E5E8A",
            "font": "Source Sans 3"
        },
        "fonts": [
            { "family": "Source Sans 3", "style": "regular", "src": "fonts/source-sans-3/regular.ttf" }
        ],
        "scenes": [{
            "id": "sc", "title": "S",
            "slides": [{
                "id": "s1", "title": "One",
                "objects": [
                    {
                        "id": "t1",
                        "kind": { "type": "text", "text": "Hi", "style": { "font": "Source Sans 3", "size": 20.0 } },
                        "frame": { "x": 40, "y": 40, "w": 300, "h": 40 }
                    },
                    {
                        "id": "t2",
                        "kind": { "type": "text", "text": "Quartz", "style": { "font": "Open Sans", "size": 20.0 } },
                        "frame": { "x": 40, "y": 100, "w": 300, "h": 40 }
                    }
                ]
            }]
        }]
    });
    let course = Course::from_json(&value.to_string()).expect("course");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "fonts/source-sans-3/regular.ttf").then(|| Arc::clone(&source_sans_reg))
    };
    let files = publish_std(&course, PackageStandard::Web, &media);
    let pub_source = files
        .iter()
        .find(|f| f.path == "media/fonts/source-sans-3/regular.ttf")
        .expect("source sans embedded");
    let missing: Vec<char> = "Quartz"
        .chars()
        .filter(|&ch| !font_has_char(&pub_source.bytes, ch))
        .collect();
    assert!(
        missing.is_empty(),
        "published Source Sans 3 stripped glyphs from legacy \"Open Sans\" text box: {missing:?}"
    );
}

/// Review copies keep masters with review comments pinned on them, yet
/// `embed_fallback_faces` calls `without_unused_masters(&[])`, so non-Latin
/// fallback faces needed only by a commented master are neither embedded nor
/// warned about by `auto_embed_fonts_with_media`.
#[test]
fn huntm110_e_review_auto_embed_misses_commented_master_fallback() {
    use coursecraft_publish::{PublishCoveringFont, PublishCoveringLookup};
    struct FallbackProvider(Arc<[u8]>);
    impl PublishFontProvider for FallbackProvider {
        fn lookup_font(&self, _family: &str, _style: FontStyle) -> PublishFontLookup {
            PublishFontLookup::Missing
        }
        fn lookup_covering(&self, ch: char, _prefer: Option<&str>) -> PublishCoveringLookup {
            if ('\u{0600}'..='\u{06FF}').contains(&ch) {
                PublishCoveringLookup::Found(PublishCoveringFont {
                    family: "Test Arabic".to_owned(),
                    style: FontStyle::Regular,
                    weight: Some(400),
                    bytes: Arc::clone(&self.0),
                    extension: "ttf",
                    face_index: 0,
                })
            } else {
                PublishCoveringLookup::Missing
            }
        }
    }
    let dummy_ttf = read_open_font("source-sans-3/regular.ttf");
    let value = json!({
        "schema_version": 1,
        "id": "rev-fb",
        "title": "Review Fallback",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{ "id": "s1", "title": "One" }] }],
        "masters": [
            { "id": "m1", "title": "Master" },
            {
                "id": "l_commented",
                "title": "Commented Design",
                "master": "m1",
                "objects": [{
                    "id": "t",
                    "kind": { "type": "text", "text": "\u{0645}\u{0631}\u{062D}\u{0628}\u{0627}" },
                    "frame": { "x": 10, "y": 10, "w": 200, "h": 40 }
                }]
            }
        ],
        "comments": [
            { "id": "c1", "slide_id": "l_commented", "reviewer": "R", "text": "Check Arabic" }
        ]
    });
    let course = Course::from_json(&value.to_string()).expect("course");
    let auto = auto_embed_fonts_with_media(&course, &[], Some(&FallbackProvider(dummy_ttf)));
    assert!(
        auto.course.fonts.iter().any(|f| f.fallback) || !auto.warnings.is_empty(),
        "auto_embed_fonts_with_media skipped fallback check for commented master kept in review copy (fonts: {:?}, warnings: {:?})",
        auto.course.fonts,
        auto.warnings
    );
}

/// Render the published `examples/slide-designs` quiz slide (`check`) with
/// the published `media/fonts/raleway/bold.ttf` vs the original font bytes,
/// showing the actual pixel difference on the prompt line (`?` missing/fallback).
#[test]
fn huntm110_e_sample_slide_designs_prompt_render_diff_after_publish() {
    let dir = format!(
        "{}/../../examples/slide-designs",
        env!("CARGO_MANIFEST_DIR")
    );
    let course_json = std::fs::read_to_string(format!("{dir}/course.json")).expect("sample course");
    let course = Course::from_json(&course_json).expect("parses");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        std::fs::read(format!("{dir}/media/{src}"))
            .ok()
            .map(Arc::from)
    };
    let files = publish_std(&course, PackageStandard::Web, &media);
    let pub_raleway_bold = files
        .iter()
        .find(|f| f.path == "media/fonts/raleway/bold.ttf")
        .expect("raleway bold in package")
        .bytes
        .clone();

    struct SliceMedia<'a>(&'a str, Arc<[u8]>);
    impl<'a> coursecraft_render::media::MediaSource for SliceMedia<'a> {
        fn get(&self, src: &str) -> coursecraft_render::media::MediaFetch {
            if src == "fonts/raleway/bold.ttf" {
                return coursecraft_render::media::MediaFetch::Ready(Arc::clone(&self.1));
            }
            std::fs::read(format!("{}/media/{src}", self.0))
                .ok()
                .map_or(coursecraft_render::media::MediaFetch::Missing, |b| {
                    coursecraft_render::media::MediaFetch::Ready(Arc::from(b))
                })
        }
    }
    let opts = coursecraft_render::offscreen::RenderOptions {
        width: 1280,
        mode: coursecraft_render::offscreen::RenderMode::Player,
        ..Default::default()
    };
    let orig_bytes: Arc<[u8]> =
        Arc::from(std::fs::read(format!("{dir}/media/fonts/raleway/bold.ttf")).expect("orig"));
    let orig_img = coursecraft_render::offscreen::render_slide_rgba_with_provider(
        &course,
        "check",
        &opts,
        &SliceMedia(&dir, orig_bytes),
        None,
    )
    .expect("orig render");
    let pub_img = coursecraft_render::offscreen::render_slide_rgba_with_provider(
        &course,
        "check",
        &opts,
        &SliceMedia(&dir, pub_raleway_bold),
        None,
    )
    .expect("pub render");
    let mut diffs = 0usize;
    for (a, b) in orig_img
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(pub_img.pixels.as_chunks::<4>().0)
    {
        if (0..4).any(|c| a[c].abs_diff(b[c]) > 2) {
            diffs += 1;
        }
    }
    assert_eq!(
        diffs, 0,
        "published examples/slide-designs quiz slide renders differently due to stripped '?' in Raleway bold: {diffs} px differ"
    );
}

/// Every visible character in `examples/slide-designs` must survive publish font subsetting
/// in the font family that draws it.
#[test]
fn huntm110_e_sample_slide_designs_keeps_every_character_in_published_fonts() {
    let dir = format!(
        "{}/../../examples/slide-designs",
        env!("CARGO_MANIFEST_DIR")
    );
    let course_json = std::fs::read_to_string(format!("{dir}/course.json")).expect("sample course");
    let course = Course::from_json(&course_json).expect("parses");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        std::fs::read(format!("{dir}/media/{src}"))
            .ok()
            .map(Arc::from)
    };
    let files = publish_std(&course, PackageStandard::Web, &media);
    let mut missing = Vec::new();
    coursecraft_course::visit_text_runs(&course, |loc, text, family, _, _| {
        let Some(face) = course
            .fonts
            .iter()
            .find(|f| !f.fallback && f.family.trim().eq_ignore_ascii_case(family.trim()))
        else {
            return;
        };
        let path = format!("media/{}", face.src);
        let Some(file) = files.iter().find(|f| f.path == path) else {
            return;
        };
        for ch in text.chars() {
            if !ch.is_control() && !ch.is_whitespace() && !font_has_char(&file.bytes, ch) {
                missing.push((family.to_owned(), loc.field.clone(), ch));
            }
        }
    });
    assert!(
        missing.is_empty(),
        "examples/slide-designs lost characters in published fonts: {missing:?}"
    );
}

/// Covers learner-input questions (`FillIn`), `TextEntry`, `Timer` digits, numbered lists,
/// custom `caption_style.font` `.vtt` captions, `Path.text`, and style-only states.
#[test]
fn huntm110_e_subsetting_covers_learner_input_timers_lists_captions_paths_and_states() {
    let source_sans_reg = read_open_font("source-sans-3/regular.ttf");
    let gelasio_reg = read_open_font("gelasio/regular.ttf");
    let vtt: Arc<[u8]> = Arc::from(b"WEBVTT\n\n00:00.000 --> 00:02.000\nQuizzical!\n".as_slice());

    // 1. Caption font + Timer + numbered Roman list + Path.text + style-only state.
    let value = json!({
        "schema_version": 1,
        "id": "e-full-coverage",
        "title": "Coverage",
        "theme": {
            "background": "#FFFFFF",
            "text": "#111111",
            "accent": "#2E5E8A",
            "font": "Source Sans 3",
            "heading_font": "Gelasio"
        },
        "player": {
            "caption_style": { "font": "Gelasio" }
        },
        "fonts": [
            { "family": "Source Sans 3", "style": "regular", "src": "fonts/source-sans-3/regular.ttf" },
            { "family": "Gelasio", "style": "regular", "src": "fonts/gelasio/regular.ttf" }
        ],
        "scenes": [{
            "id": "sc",
            "title": "S",
            "slides": [{
                "id": "s1",
                "title": "One",
                "objects": [
                    {
                        "id": "list_box",
                        "kind": {
                            "type": "text",
                            "text": "Hi",
                            "style": { "font": "Source Sans 3", "size": 20.0 },
                            "paragraphs": [{ "list": "number", "number_scheme": "roman_uc_period" }]
                        },
                        "frame": { "x": 40, "y": 40, "w": 300, "h": 40 },
                        "states": [
                            { "name": "hover", "text_style": { "font": "Gelasio", "size": 20.0 } }
                        ]
                    },
                    {
                        "id": "tm",
                        "kind": {
                            "type": "timer",
                            "duration_ms": 60000,
                            "style": { "font": "Source Sans 3", "size": 24.0 }
                        },
                        "frame": { "x": 40, "y": 100, "w": 200, "h": 40 }
                    },
                    {
                        "id": "pth",
                        "kind": {
                            "type": "path",
                            "points": [{ "x": 0.0, "y": 0.0 }, { "x": 1.0, "y": 1.0 }],
                            "outline": { "color": "#111111", "width": 2.0 },
                            "text": { "text": "Zephyr", "style": { "font": "Source Sans 3", "size": 20.0 } }
                        },
                        "frame": { "x": 40, "y": 160, "w": 200, "h": 60 }
                    },
                    {
                        "id": "aud",
                        "kind": { "type": "audio", "src": "audio/clip.mp3", "captions": "audio/clip.vtt" },
                        "frame": { "x": 40, "y": 240, "w": 40, "h": 40 }
                    }
                ]
            }]
        }]
    });
    let course = Course::from_json(&value.to_string()).expect("course");
    let dummy_mp3: Arc<[u8]> = Arc::from(b"ID3\x03\x00\x00\x00\x00\x00\x00".as_slice());
    let media = |src: &str| -> Option<Arc<[u8]>> {
        match src {
            "fonts/source-sans-3/regular.ttf" => Some(Arc::clone(&source_sans_reg)),
            "fonts/gelasio/regular.ttf" => Some(Arc::clone(&gelasio_reg)),
            "audio/clip.vtt" => Some(Arc::clone(&vtt)),
            "audio/clip.mp3" => Some(Arc::clone(&dummy_mp3)),
            _ => None,
        }
    };
    let files = publish_std(&course, PackageStandard::Web, &media);
    let pub_source = files
        .iter()
        .find(|f| f.path == "media/fonts/source-sans-3/regular.ttf")
        .expect("source sans");
    let pub_gelasio = files
        .iter()
        .find(|f| f.path == "media/fonts/gelasio/regular.ttf")
        .expect("gelasio");

    for ch in "0123456789:.IVXLCDMZephyr".chars() {
        assert!(
            font_has_char(&pub_source.bytes, ch),
            "Source Sans 3 missing {ch:?}"
        );
    }
    for ch in "HiQuizzical!".chars() {
        assert!(
            font_has_char(&pub_gelasio.bytes, ch),
            "Gelasio missing {ch:?} (from state text_style / VTT captions)"
        );
    }

    // 2. FillIn question keeps the full answer font (learner input is unbounded).
    let fill_in = json!({
        "schema_version": 1,
        "id": "e-fillin",
        "title": "FillIn",
        "theme": {
            "background": "#FFFFFF",
            "text": "#111111",
            "accent": "#2E5E8A",
            "font": "Source Sans 3"
        },
        "fonts": [
            { "family": "Source Sans 3", "style": "regular", "src": "fonts/source-sans-3/regular.ttf" }
        ],
        "scenes": [{
            "id": "sc",
            "title": "S",
            "slides": [{
                "id": "s1",
                "title": "Quiz",
                "question": {
                    "kind": "fill_in",
                    "prompt": "Type it",
                    "choices": [],
                    "accepted": ["ok"]
                }
            }]
        }]
    });
    let c2 = Course::from_json(&fill_in.to_string()).expect("fill_in course");
    let files2 = publish_std(&c2, PackageStandard::Web, &media);
    let pub_s2 = files2
        .iter()
        .find(|f| f.path == "media/fonts/source-sans-3/regular.ttf")
        .expect("source sans");
    for ch in "QuartzJinxZebra".chars() {
        assert!(
            font_has_char(&pub_s2.bytes, ch),
            "FillIn learner input font was subsetted and lost {ch:?}"
        );
    }
}
