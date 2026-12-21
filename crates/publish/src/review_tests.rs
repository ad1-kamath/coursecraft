//! M105 s4: the self-contained review copy.

use super::*;
use crate::tests::minimal_course;
use coursecraft_course::{BackgroundAudio, Comment, CommentStatus, Course};
use std::sync::Arc;

fn review_player() -> Vec<PackageFile> {
    let wasm: &[u8] = b"\0asm review wasm bytes";
    vec![
        PackageFile {
            path: "index.html".into(),
            bytes: Arc::from(
                b"<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>CourseCraft player</title><link rel=\"preload\" href=\"course.json\" as=\"fetch\"><script type=\"module\">import init from './app-abc.js';</script><style>html{margin:0}</style><link rel=\"modulepreload\" href=\"./app-abc.js\"></head><body><canvas id=\"coursecraft_canvas\"></canvas><div id=\"coursecraft_loading\"><p id=\"coursecraft_loading_text\">Loading</p></div><script src=\"loading_guard.js\"></script></body></html>".as_slice(),
            ),
        },
        PackageFile {
            path: "app-abc.js".into(),
            bytes: Arc::from(
                b"import { egui_text_agent_activate } from './snippets/eframe-test/inline0.js';\nimport * as import1 from \"./snippets/eframe-test/inline0.js\";\nfunction getImports() { return { \"./snippets/eframe-test/inline0.js\": import1, activate: egui_text_agent_activate }; }\nconst fallback = new URL('app_bg.wasm', import.meta.url);\nlet wasm;\nfunction initSync(module) { return module; }\nasync function __wbg_init(module) { return module; }\nexport { initSync, __wbg_init as default };\n".as_slice(),
            ),
        },
        PackageFile {
            path: "snippets/eframe-test/inline0.js".into(),
            bytes: Arc::from(
                b"export function egui_text_agent_activate(session, active) { session.active = active; }\n".as_slice(),
            ),
        },
        PackageFile {
            path: "loading_guard.js".into(),
            bytes: Arc::from(b"window.__loadingGuardInstalled = true;\n".as_slice()),
        },
        PackageFile {
            path: "app-abc_bg.wasm".into(),
            bytes: Arc::from(wasm),
        },
        PackageFile {
            path: "course.json".into(),
            bytes: Arc::from(b"{\"stale\": true}".as_slice()),
        },
    ]
}

fn course_with_comment_and_audio(title: &str, audio_src: &str) -> Course {
    let mut course = minimal_course(title);
    course.comments.push(Comment {
        id: "c1".to_owned(),
        reply_to: None,
        slide_id: "slide1".to_owned(),
        layer_id: None,
        x: Some(10.0),
        y: Some(20.0),
        time_ms: Some(300),
        reviewer: "Sam".to_owned(),
        date: "2026-01-01T09:00:00Z".to_owned(),
        text: "earlier round note".to_owned(),
        status: CommentStatus::Open,
        round: 1,
        source_course_id: "test-course".to_owned(),
        source_course_version: String::new(),
    });
    course.background_audio = Some(BackgroundAudio {
        src: audio_src.to_owned(),
        volume: 0.5,
        looping: false,
    });
    course
}

fn review_input<'a>(
    course: &'a Course,
    player_files: &'a [PackageFile],
    course_json: &'a str,
    media: &'a dyn Fn(&str) -> Option<Arc<[u8]>>,
) -> PackageInput<'a> {
    PackageInput {
        course,
        course_json,
        player_files,
        media,
        transcoder: None,
        progress: None,
        cancel: None,
    }
}

fn file_text<'a>(build: &'a ReviewBuild, path: &str) -> &'a str {
    let file = build
        .files
        .iter()
        .find(|f| f.path == path)
        .expect("file in review build");
    std::str::from_utf8(&file.bytes).expect("utf8 file")
}

#[test]
fn m105_s4_review_html_is_self_contained_and_keeps_comments() {
    let course = course_with_comment_and_audio("Review me", "music.mp3");
    let player_files = review_player();
    let course_json = course.to_json().expect("course json");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "music.mp3").then(|| Arc::from(b"audio bytes".as_slice()))
    };
    let input = review_input(&course, &player_files, &course_json, &media);
    let build =
        build_review_files(&input, &|_| None, &ReviewOptions::default()).expect("review build");

    let paths: Vec<&str> = build.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["README.txt", "review.html"], "{paths:?}");
    assert_eq!(build.inlined_media, ["music.mp3"]);
    assert!(build.external_media.is_empty());
    assert_eq!(build.inlined_bytes, 11);

    let html = file_text(&build, "review.html");
    // No external references of any kind.
    for forbidden in [
        "<script src",
        "<link",
        "type=\"module\"",
        "modulepreload",
        "src=\"",
        "href=\"",
        "import {",
        "import.meta",
    ] {
        assert!(
            !html.contains(forbidden),
            "review.html must not contain {forbidden:?}:\n{html}"
        );
    }
    // One classic bundle: snippet bundled, exports on the bindings object,
    // the wasm handed over as bytes, and no module syntax left.
    assert!(
        html.contains("function egui_text_agent_activate("),
        "{html}"
    );
    assert!(
        html.contains("const import1 = { egui_text_agent_activate }"),
        "{html}"
    );
    assert!(
        html.contains("window.__coursecraftBindings[\"default\"] = __wbg_init;"),
        "{html}"
    );
    assert!(
        html.contains(&base64_encode(b"\0asm review wasm bytes")),
        "{html}"
    );
    assert!(html.contains("data:audio/mpeg;base64,"), "{html}");
    assert!(
        html.contains("window.__loadingGuardInstalled = true;"),
        "{html}"
    );
    // The course, comments included, travels inside the file.
    assert!(html.contains("earlier round note"), "{html}");
    assert!(html.contains("content=\"review\""), "{html}");
    assert!(html.contains("<title>Review me</title>"), "{html}");

    // The same course as a Web package still strips its comments.
    let web_files =
        crate::build_package_standard(&input, crate::PackageStandard::Web).expect("web package");
    let published = web_files
        .iter()
        .find(|f| f.path == "course.json")
        .expect("course.json");
    assert!(
        !String::from_utf8_lossy(&published.bytes).contains("earlier round note"),
        "web package must not carry comments"
    );

    // Deterministic: building again gives the same bytes.
    let again = build_review_files(&input, &|_| None, &ReviewOptions::default())
        .expect("review build again");
    assert_eq!(build, again);
}

#[test]
fn m105_s4_review_cap_leaves_large_media_beside_the_html() {
    let mut course = course_with_comment_and_audio("Cap test", "a.mp3");
    course.background_audio = Some(BackgroundAudio {
        src: "a.mp3".to_owned(),
        volume: 0.5,
        looping: false,
    });
    // A second track through a slide object would need a fuller course; the
    // background track plus a tiny cap still proves the accounting, and the
    // web-folder case below proves what always stays outside.
    let player_files = review_player();
    let course_json = course.to_json().expect("course json");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "a.mp3").then(|| Arc::from(b"AAAAAA".as_slice()))
    };
    let input = review_input(&course, &player_files, &course_json, &media);

    let snug = ReviewOptions {
        inline_cap_bytes: 10,
    };
    let build = build_review_files(&input, &|_| None, &snug).expect("review build");
    assert_eq!(build.inlined_media, ["a.mp3"]);
    assert_eq!(build.inlined_bytes, 6);
    assert!(build.external_media.is_empty());

    let tight = ReviewOptions {
        inline_cap_bytes: 3,
    };
    let build = build_review_files(&input, &|_| None, &tight).expect("review build");
    assert!(build.inlined_media.is_empty());
    assert_eq!(build.inlined_bytes, 0);
    assert_eq!(build.external_media, ["a.mp3"]);
    let paths: Vec<&str> = build.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        ["README.txt", "media/a.mp3", "review.html"],
        "{paths:?}"
    );
    let html = file_text(&build, "review.html");
    assert!(html.contains("\"externalMedia\": [\"a.mp3\"]"), "{html}");
    assert!(
        !html.contains(&base64_encode(b"AAAAAA")),
        "external media bytes must not be inlined:\n{html}"
    );
    let readme = file_text(&build, "README.txt");
    assert!(readme.contains("media/a.mp3"), "{readme}");
}

#[test]
fn m105_s4_review_html_escapes_hostile_course_text() {
    let title = "Tester </title><script>alert(1)</script> \"Course\"";
    // Double quotes and angle brackets are rejected as unsafe media paths;
    // spaces, #, %, an apostrophe and non-ASCII are the hostile-but-valid set.
    let audio_src = "my 'quoted' clip #2 100% caf\u{e9}.mp3";
    let mut course = course_with_comment_and_audio(title, audio_src);
    if let Some(comment) = course.comments.first_mut() {
        comment.text = "</script><script>alert(2)</script> fix this".to_owned();
    }
    let player_files = review_player();
    let course_json = course.to_json().expect("course json");
    let bytes: Arc<[u8]> = Arc::from(b"hostile-name audio".as_slice());
    let media = |src: &str| -> Option<Arc<[u8]>> { (src == audio_src).then(|| Arc::clone(&bytes)) };
    let input = review_input(&course, &player_files, &course_json, &media);
    let build =
        build_review_files(&input, &|_| None, &ReviewOptions::default()).expect("review build");

    let html = file_text(&build, "review.html");
    assert!(
        !html.contains("</title><script>"),
        "hostile title broke out of the title:\n{html}"
    );
    assert!(
        html.contains("&lt;/title&gt;&lt;script&gt;alert(1)&lt;/script&gt;"),
        "title is not escaped:\n{html}"
    );
    assert!(
        !html.contains("<script>alert(2)</script>"),
        "hostile comment broke out of its script:\n{html}"
    );
    assert_eq!(
        html.matches("<script>").count(),
        html.matches("</script>").count(),
        "script tags unbalanced:\n{html}"
    );
    assert_eq!(html.matches("<script>").count(), 4, "{html}");
    // The hostile file name is a media key, data URL and all.
    let data = data_url(audio_src, b"hostile-name audio");
    assert!(
        html.contains(&js_string(&data)),
        "media data URL missing:\n{html}"
    );
    assert!(html.contains("caf\u{e9}.mp3"), "{html}");
    assert_eq!(build.inlined_media, [audio_src.to_owned()]);
}

#[test]
fn m105_s4_review_web_folder_files_stay_outside_the_html() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "web-review",
        "title": "Webby",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene1", "title": "Scene 1",
            "slides": [{
                "id": "slide1", "title": "Slide 1", "duration_ms": 5000,
                "objects": [{
                    "id": "web1",
                    "kind": { "type": "web", "source": { "type": "folder", "path": "web/site", "entry": "index.html" } },
                    "frame": { "x": 0, "y": 0, "w": 640, "h": 360 }
                }]
            }]
        }]
    }))
    .expect("course");
    let player_files = review_player();
    let course_json = course.to_json().expect("course json");
    let media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let input = review_input(&course, &player_files, &course_json, &media);
    let web_folder = |path: &str| -> Option<Vec<(String, Arc<[u8]>)>> {
        (path == "web/site").then(|| {
            vec![
                (
                    "web/site/index.html".to_owned(),
                    Arc::from(b"<html>site</html>".as_slice()),
                ),
                (
                    "web/site/style.css".to_owned(),
                    Arc::from(b"body{color:red}".as_slice()),
                ),
            ]
        })
    };
    let build =
        build_review_files(&input, &web_folder, &ReviewOptions::default()).expect("review build");
    assert!(build.inlined_media.is_empty(), "{build:?}");
    assert_eq!(
        build.external_media,
        ["web/site/index.html", "web/site/style.css"]
    );
    let paths: Vec<&str> = build.files.iter().map(|f| f.path.as_str()).collect();
    assert!(paths.contains(&"media/web/site/index.html"), "{paths:?}");
    assert!(paths.contains(&"review.html"), "{paths:?}");
}

#[test]
fn m105_s5_review_page_serves_picked_folder_media_by_object_url() {
    let course = course_with_comment_and_audio("Folder media", "a.mp3");
    let player_files = review_player();
    let course_json = course.to_json().expect("course json");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "a.mp3").then(|| Arc::from(b"AAAAAA".as_slice()))
    };
    let input = review_input(&course, &player_files, &course_json, &media);
    let build = build_review_files(
        &input,
        &|_| None,
        &ReviewOptions {
            inline_cap_bytes: 3,
        },
    )
    .expect("review build");
    let html = file_text(&build, "review.html");
    assert!(html.contains("\"folderMedia\": {}"), "{html}");
    assert!(
        html.contains("review.folderMedia[key]"),
        "fetch answers must serve picked folder media:\n{html}"
    );
    assert!(html.contains("\"externalMedia\": [\"a.mp3\"]"), "{html}");
}

#[test]
fn m105_s4_review_bundle_rejects_unbundlable_player_scripts() {
    let mut player = review_player();
    // A second main script makes the bundle ambiguous.
    player.push(PackageFile {
        path: "other.js".into(),
        bytes: Arc::from(b"console.log(2);".as_slice()),
    });
    let course = minimal_course("Ambiguous");
    let course_json = course.to_json().expect("course json");
    let media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let input = review_input(&course, &player, &course_json, &media);
    let err = build_review_files(&input, &|_| None, &ReviewOptions::default())
        .expect_err("two player scripts must fail");
    assert!(
        err.to_string().contains("exactly one player script"),
        "{err}"
    );
}
