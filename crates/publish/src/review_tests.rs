//! M105 s4: the self-contained review copy.

use super::*;
use crate::output_conflicts_with_course;
use crate::output_folder_contains_course;
use crate::tests::minimal_course;
use coursecraft_course::{BackgroundAudio, Comment, CommentStatus, Course};
use std::sync::Arc;

/// Optional browser regression. Set COURSECRAFT_TEST_CHROME to a Chrome executable.
#[test]
fn offline_review_browser_requests_and_resources() {
    let Some(chrome) = std::env::var_os("COURSECRAFT_TEST_CHROME") else {
        return;
    };
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("request recorder");
    listener.set_nonblocking(true).expect("nonblocking");
    let dir = std::env::temp_dir().join(format!("coursecraft-review-{}", std::process::id()));
    std::fs::create_dir(&dir).expect("fresh profile");
    let page = dir.join("review.html");
    let shell = review_shell("<html><head></head><body>", "Review").expect("shell");
    let script = r#"
      const remote = 'http://RECORDER/attempt';
      const frame = document.createElement('iframe');
      frame.src = remote;
      document.body.append(frame);
      const review = window.__coursecraftReview;
      const key = 'files/資料 1.pdf';
      const path = 'media/' + encodeURI(key);
      review.media[key] = 'data:application/pdf;base64,JVBERg==';
      const small = review.resolve(path);
      const picked = URL.createObjectURL(new Blob(['picked']));
      review.folderMedia[key] = picked;
      if (small.startsWith('blob:') && review.resolve(path) === picked) document.body.id = 'resources-ok';
      fetch(remote).catch(() => document.body.className = 'fetch-blocked');
      window.addEventListener('message', event => {
        if (event.data === 'rgb(255, 0, 0)') document.body.title = 'folder-ok';
      });
      const site = document.createElement('iframe');
      site.sandbox = 'allow-scripts';
      document.body.append(site);
      review.media['site/index.html'] = 'data:text/html;base64,' + btoa('<link rel="stylesheet" href="style.css"><script src="app.js"><\/script>');
      review.media['site/style.css'] = 'data:text/css;base64,' + btoa('body{color:red}');
      review.media['site/app.js'] = 'data:text/javascript;base64,' + btoa("onload=()=>parent.postMessage(getComputedStyle(document.body).color,'*')");
      review.mount(site, 'media/site/index.html', 'offline');
    "#.replace("RECORDER",&listener.local_addr().expect("address").to_string());
    std::fs::write(&page,format!("{shell}<script>window.__coursecraftReview={{media:{{}},folderMedia:{{}}}};{REVIEW_FETCH_SCRIPT}\n{script}</script></body></html>")).expect("page");
    let output = std::process::Command::new(chrome)
        .args([
            "--headless",
            "--disable-background-networking",
            "--no-first-run",
            "--virtual-time-budget=2500",
            "--dump-dom",
        ])
        .arg(format!("--user-data-dir={}", dir.join("profile").display()))
        .arg(format!("file://{}", page.display()))
        .output()
        .expect("headless Chrome");
    let _ = std::fs::remove_dir_all(dir);
    let dom = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success()
            && dom.contains("id=\"resources-ok\"")
            && dom.contains("class=\"fetch-blocked\"")
            && dom.contains("title=\"folder-ok\""),
        "{dom} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(matches!(listener.accept(),Err(e) if e.kind() == std::io::ErrorKind::WouldBlock));
}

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
fn m109_s6_review_copy_renders_cut_clip_and_streams_it_beside_the_page() {
    struct CutFake;
    impl crate::MediaTranscoder for CutFake {
        fn transcode(
            &self,
            _job: &crate::TranscodeJob<'_>,
        ) -> Result<Option<crate::Encoded>, crate::PublishError> {
            Ok(Some(crate::Encoded {
                bytes: vec![9u8; 32],
                ext: "m4a",
            }))
        }
    }

    let mut course = minimal_course("Review cuts");
    course.scenes[0].slides[0].objects.push(
        serde_json::from_value(serde_json::json!({
            "id": "a1",
            "kind": { "type": "audio", "src": "voice.wav",
                "cuts": [{ "start_ms": 1000, "end_ms": 2000 }] },
            "frame": { "x": 0, "y": 0, "w": 10, "h": 10 }
        }))
        .expect("audio object"),
    );
    let player_files = review_player();
    let course_json = course.to_json().expect("course json");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "voice.wav").then(|| Arc::from(b"audio bytes".as_slice()))
    };
    let mut input = review_input(&course, &player_files, &course_json, &media);
    let fake = CutFake;
    input.transcoder = Some(&fake);
    // Nothing fits inline, so the rendered clip streams from media/ beside
    // review.html instead of inside it.
    let build = build_review_files(
        &input,
        &|_| None,
        &ReviewOptions {
            inline_cap_bytes: 0,
        },
    )
    .expect("review build");
    assert_eq!(build.external_media, ["voice.m4a"]);
    assert!(
        build.files.iter().any(|f| f.path == "media/voice.m4a"),
        "the rendered clip is streamed beside the page"
    );
    assert!(
        !build.files.iter().any(|f| f.path == "media/voice.wav"),
        "the original must not ship"
    );
    let html = file_text(&build, "review.html");
    assert!(
        html.contains("voice.m4a"),
        "the embedded course names the rendered clip"
    );
    assert!(
        !html.contains("\"cuts\""),
        "the embedded course carries no removed parts"
    );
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
    assert_eq!(
        paths,
        ["README.txt", "coursecraft-review.json", "review.html"],
        "{paths:?}"
    );
    assert_eq!(
        file_text(&build, "coursecraft-review.json"),
        "{\"standard\":\"review\"}"
    );
    assert_eq!(build.inlined_media, ["music.mp3"]);
    assert!(build.external_media.is_empty());
    assert_eq!(build.inlined_bytes, 11);

    let html = file_text(&build, "review.html");
    assert!(html.contains("default-src 'none'"));
    assert!(html.contains("connect-src blob: data:"));
    // The only pass-through to the real fetch is for local blob/data URLs
    // (finding D4: the rest of the offline page must never reach it).
    assert!(html.contains("return originalFetch(input, init);"));
    assert!(html.contains("Promise.reject"));
    let files =
        crate::build_package_standard_with_folders(&input, crate::PackageStandard::Review, &|_| {
            None
        })
        .expect("editor review");
    assert!(
        files
            .iter()
            .any(|file| file.path == "review.html" && file.bytes.as_ref() == html.as_bytes())
    );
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
        [
            "README.txt",
            "coursecraft-review.json",
            "media/a.mp3",
            "review.html"
        ],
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
fn m105_s4_review_web_folder_files_follow_cap() {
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
                    Arc::from(br#"<link rel="stylesheet" href="style.css"><script src="app.js"></script>"#.as_slice()),
                ),
                (
                    "web/site/app.js".to_owned(), Arc::from(b"document.body.append('offline')".as_slice()),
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
    assert_eq!(
        build.inlined_media,
        [
            "web/site/app.js",
            "web/site/index.html",
            "web/site/style.css"
        ]
    );
    assert!(build.external_media.is_empty());
    let html = file_text(&build, "review.html");
    assert!(html.contains("frame.srcdoc = template.innerHTML"));
    assert!(html.contains("review.resolve(sheet)"));
    let build = build_review_files(
        &input,
        &web_folder,
        &ReviewOptions {
            inline_cap_bytes: 0,
        },
    )
    .expect("external");
    assert_eq!(build.external_media.len(), 3);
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
fn m105_b2_review_csp_allows_the_run_javascript_wrapper() {
    // H5: a review page runs Run JavaScript triggers exactly as a web
    // package does. The player builds its CourseCraft wrapper with the
    // Function constructor, so the review CSP must allow eval for it
    // while still refusing every network load.
    let shell = review_shell("<html><head></head><body>", "Review").expect("shell");
    assert!(
        shell.contains("script-src 'unsafe-inline' 'unsafe-eval'"),
        "review CSP must permit the Run JavaScript wrapper:\n{shell}"
    );
    assert!(
        shell.contains("default-src 'none'"),
        "the review page still loads nothing from the network:\n{shell}"
    );
}

#[test]
fn m105_s11_review_cap_boundaries_are_exact() {
    // One 6-byte track: a cap of exactly its size still inlines it, one byte
    // less leaves it beside the page.
    let course = course_with_comment_and_audio("Exact cap", "a.mp3");
    let player_files = review_player();
    let course_json = course.to_json().expect("course json");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "a.mp3").then(|| Arc::from(b"AAAAAA".as_slice()))
    };
    let input = review_input(&course, &player_files, &course_json, &media);

    let exact = build_review_files(
        &input,
        &|_| None,
        &ReviewOptions {
            inline_cap_bytes: 6,
        },
    )
    .expect("review build at the cap");
    assert_eq!(exact.inlined_media, ["a.mp3"]);
    assert_eq!(exact.inlined_bytes, 6);
    assert!(exact.external_media.is_empty());

    let under = build_review_files(
        &input,
        &|_| None,
        &ReviewOptions {
            inline_cap_bytes: 5,
        },
    )
    .expect("review build under the cap");
    assert!(under.inlined_media.is_empty());
    assert_eq!(under.inlined_bytes, 0);
    assert_eq!(under.external_media, ["a.mp3"]);

    // A zero-byte file fits even a zero cap.
    let empty_media =
        |src: &str| -> Option<Arc<[u8]>> { (src == "a.mp3").then(|| Arc::from(Vec::<u8>::new())) };
    let input = review_input(&course, &player_files, &course_json, &empty_media);
    let zero = build_review_files(
        &input,
        &|_| None,
        &ReviewOptions {
            inline_cap_bytes: 0,
        },
    )
    .expect("review build with a zero cap");
    assert_eq!(zero.inlined_media, ["a.mp3"]);
    assert_eq!(zero.inlined_bytes, 0);
    assert!(zero.external_media.is_empty());
}

#[test]
fn m105_s11_review_cap_is_cumulative_in_path_order() {
    // Two web-folder files of 4 and 6 bytes (sorted a, then b): the cap is
    // spent in that order, and a file that fills it exactly still inlines.
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "web-cap",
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
                ("web/site/a.txt".to_owned(), Arc::from(b"AAAA".as_slice())),
                ("web/site/b.txt".to_owned(), Arc::from(b"BBBBBB".as_slice())),
                // The entry page itself, zero bytes so the caps below only
                // count a.txt and b.txt.
                (
                    "web/site/index.html".to_owned(),
                    Arc::from(Vec::<u8>::new()),
                ),
            ]
        })
    };
    let build = |cap: u64| {
        build_review_files(
            &input,
            &web_folder,
            &ReviewOptions {
                inline_cap_bytes: cap,
            },
        )
        .expect("review build")
    };

    let both = build(10);
    assert_eq!(
        both.inlined_media,
        ["web/site/a.txt", "web/site/b.txt", "web/site/index.html"]
    );
    assert_eq!(both.inlined_bytes, 10);
    assert!(both.external_media.is_empty());

    let first_only = build(9);
    assert_eq!(
        first_only.inlined_media,
        ["web/site/a.txt", "web/site/index.html"]
    );
    assert_eq!(first_only.inlined_bytes, 4);
    assert_eq!(first_only.external_media, ["web/site/b.txt"]);

    let neither = build(3);
    assert_eq!(neither.inlined_media, ["web/site/index.html"]);
    assert_eq!(neither.inlined_bytes, 0);
    assert_eq!(neither.external_media, ["web/site/a.txt", "web/site/b.txt"]);
}

#[test]
fn hunt0190_b_review_mime_handles_media_names_with_query_or_hash_after_extension() {
    // `?` and `#` are legal characters in a course media path, but `mime_for`
    // looks at everything after the last `.`, so it returns octet-stream and
    // Chrome refuses to play the streamed media data URL.
    assert_eq!(mime_for("tone.wav?draft"), "audio/wav");
    assert_eq!(mime_for("clip.mp4#1"), "video/mp4");
    let url = data_url("tone.wav?draft", b"RIFF");
    assert!(url.starts_with("data:audio/wav;base64,"), "{url}");
}

#[test]
fn m105_b3_review_mime_ignores_case_spaces_and_suffixes_and_sniffs_unknown() {
    assert_eq!(mime_for("TONE.WAV?draft=1"), "audio/wav");
    assert_eq!(mime_for("clip.MP4#t=3"), "video/mp4");
    assert_eq!(mime_for("sound.wav "), "audio/wav");
    assert_eq!(mime_for("sound.wav?draft#1"), "audio/wav");
    assert_eq!(mime_for("media/clip.mp4 "), "video/mp4");
    assert_eq!(mime_for("folder.with.dots/clip.webm"), "video/webm");
    // No extension, or a dot only in a folder name: no claimed type, so
    // the browser sniffs the bytes instead of refusing octet-stream data.
    assert_eq!(mime_for("sound"), "");
    assert_eq!(mime_for("folder.name/sound"), "");
    assert_eq!(mime_for("sound.mystery"), "");
    let url = data_url("sound.mystery", b"RIFF");
    assert!(url.starts_with("data:;base64,"), "{url}");
}

#[test]
fn hunt0190_b_review_mount_does_not_set_placeholder_srcdoc_before_resolving() {
    // Chrome ignores a second `iframe.srcdoc` assignment once the first
    // navigation has begun (verified in probes/B/mount_probe.out): the page
    // keeps showing the offline label and never runs the mounted web object.
    let entry = REVIEW_FETCH_SCRIPT
        .find("var entry = review.resolve(path);")
        .expect("resolve entry");
    let placeholder = REVIEW_FETCH_SCRIPT
        .find("frame.srcdoc = label.outerHTML;")
        .expect("placeholder srcdoc");
    assert!(
        placeholder > entry,
        "review.mount sets frame.srcdoc to the offline placeholder before resolving the media; in Chrome the later srcdoc assignment is ignored, so every web-object folder shows the offline label instead of its content"
    );
}

#[test]
fn m105_b1_output_conflicts_detect_a_hard_link_to_the_course() {
    let dir = std::env::temp_dir().join(format!("coursecraft-b1-identity-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("course/media")).expect("course dirs");
    let course_path = dir.join("course/course.json");
    std::fs::write(&course_path, "{}").expect("course file");
    let link = dir.join("copy.json");
    std::fs::hard_link(&course_path, &link).expect("hard link");
    assert!(
        output_conflicts_with_course(&course_path, &link),
        "a hard link to the course must count as the course file"
    );
    assert!(output_conflicts_with_course(&course_path, &course_path));
    assert!(output_conflicts_with_course(
        &dir.join("course"),
        &dir.join("course")
    ));
    assert!(output_folder_contains_course(
        &course_path,
        &dir.join("course")
    ));
    assert!(output_folder_contains_course(&course_path, &dir));
    // A folder inside the course project root conflicts (see the
    // `rel0190_f1` test): the project's media folder is the course's own.
    assert!(output_folder_contains_course(
        &course_path,
        &dir.join("course/media")
    ));
    assert!(!output_conflicts_with_course(
        &course_path,
        &dir.join("elsewhere.zip")
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rel0190_f1_missing_intermediate_parent_dotdot_still_conflicts_with_the_course() {
    let dir = std::env::temp_dir().join(format!("coursecraft-rel0190-f1-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("course/media")).expect("course dirs");
    let course_path = dir.join("course/course.json");
    std::fs::write(&course_path, "{}").expect("course file");
    // `nonexistent` does not exist yet, so canonicalizing the whole path (or
    // its parent) fails; the check must still see through the `..`.
    assert!(
        output_conflicts_with_course(&course_path, &dir.join("course/nonexistent/../course.json")),
        "a missing intermediate folder plus `..` must not hide the course file"
    );
    assert!(
        output_folder_contains_course(&course_path, &dir.join("course/nonexistent/..")),
        "a missing intermediate folder plus `..` must not hide the course folder"
    );
    assert!(
        output_folder_contains_course(&course_path, &dir.join("course/media")),
        "a folder inside the course project root (its media folder) conflicts too"
    );
    assert!(
        output_folder_contains_course(&dir.join("course"), &dir.join("course/new-subdir")),
        "a not-yet-existing folder inside a project-folder course conflicts too"
    );
    assert!(
        !output_folder_contains_course(&course_path, &dir.join("course/out")),
        "an ordinary sister folder beside a bare course.json stays publishable"
    );
    assert!(
        !output_folder_contains_course(&course_path, &dir.join("beside")),
        "a sibling folder beside the course folder must stay publishable"
    );
    assert_eq!(
        crate::resolve_for_compare(&dir.join("nonexistent/..")),
        std::fs::canonicalize(&dir).expect("canonical dir"),
        "resolve_for_compare must canonicalize the resolved prefix after popping `..`"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn rel0190_f1_symlinked_media_folder_conflicts_with_course() {
    let dir = std::env::temp_dir().join(format!(
        "coursecraft-rel0190-f1-symlink-media-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let proj = dir.join("proj");
    let ext_media = dir.join("ext_media");
    std::fs::create_dir_all(&proj).expect("proj dir");
    std::fs::create_dir_all(&ext_media).expect("ext_media dir");
    let course_path = proj.join("course.json");
    std::fs::write(&course_path, "{}").expect("course file");
    std::os::unix::fs::symlink(&ext_media, proj.join("media")).expect("symlink media");

    assert!(
        output_folder_contains_course(&course_path, &ext_media),
        "publishing into the target of a symlinked project media/ folder must be refused"
    );
    assert!(
        output_folder_contains_course(&proj, &ext_media),
        "publishing a project folder into its symlinked media/ target must be refused"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rel0190_f2_review_page_never_tells_an_offline_reviewer_to_check_a_connection() {
    let course = course_with_comment_and_audio("Offline words", "a.mp3");
    let player_files = review_player();
    let course_json = course.to_json().expect("course json");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "a.mp3").then(|| Arc::from(b"AAAAAA".as_slice()))
    };
    let input = review_input(&course, &player_files, &course_json, &media);
    let build = build_review_files(&input, &|_| None, &ReviewOptions::default()).expect("build");
    let html = file_text(&build, "review.html");
    assert!(
        !html.contains("Check your connection"),
        "an offline file:// page has no connection to check:\n{html}"
    );
    // The embedded wasm string is dropped once decoded, and a local blob or
    // data URL fetch goes to the real fetch instead of the offline rejection.
    assert!(
        html.contains("__coursecraftReviewWasm = undefined"),
        "the base64 wasm string must be released after decoding"
    );
    assert!(
        html.contains("startsWith(\"blob:\")") && html.contains("startsWith(\"data:\")"),
        "the review fetch must forward local blob/data URLs"
    );
    // Folder-picked sub-assets become data URLs for the sandboxed srcdoc
    // frame, which cannot load the parent page's blob URLs in every browser.
    assert!(
        html.contains("readAsDataURL"),
        "folder sub-assets must be converted for srcdoc embedding:\n{html}"
    );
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
