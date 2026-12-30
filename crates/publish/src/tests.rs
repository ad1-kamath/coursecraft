use super::*;
use coursecraft_course::{
    BACKGROUND_AUDIO_ID, BackgroundAudio, Object, ObjectKind, PlayerSettings, Rect, Scene, Size,
    Slide, StateDef, Timing, VideoControls,
};
use std::io::Read as _;

const HELLO_COURSE_JSON: &str = include_str!("../../../examples/hello-course/course.json");

pub(crate) fn minimal_course(title: &str) -> Course {
    Course {
        schema_version: 1,
        build_id: None,
        id: "test-course".into(),
        title: title.into(),
        slide_size: Size::default(),
        theme: coursecraft_course::Theme::default(),
        variables: Vec::new(),
        accepted_checks: Vec::new(),
        scenes: vec![Scene {
            id: "scene1".into(),
            title: "Scene 1".into(),
            start_slide: None,
            slides: vec![Slide {
                hide_from_menu: false,
                hide_master_graphics: false,
                hidden_placeholders: Vec::new(),
                component_copies: Vec::new(),
                preserve: false,
                text_levels: Vec::new(),
                cursor: None,
                title_from_slide: None,
                id: "slide1".into(),
                uid: String::new(),
                title: "Slide 1".into(),
                duration_ms: 5000,
                background: None,
                background_fill: None,
                background_layers: Vec::new(),
                objects: Vec::new(),
                layers: Vec::new(),
                triggers: Vec::new(),
                question: None,
                draw: None,
                transition: None,
                notes: String::new(),
                master: None,
                revisit: coursecraft_course::RevisitMode::Auto,
                player: None,
                cue_points: Vec::new(),
                groups: Vec::new(),
                pack: String::new(),
            }],
        }],
        masters: Vec::new(),
        templates: Vec::new(),
        feedback_layouts: None,
        components: Vec::new(),
        banks: Vec::new(),
        start_slide: None,
        quiz: None,
        tracking: Default::default(),
        player: PlayerSettings::default(),
        language: None,
        strings: std::collections::BTreeMap::new(),
        fonts: Vec::new(),
        background_audio: None,
        glossary: Vec::new(),
        quizzes: Vec::new(),
        question_defaults: coursecraft_course::QuestionDefaults::default(),
        editor: Default::default(),
        resources: Vec::new(),
        text_styles: Vec::new(),
        comments: Vec::new(),
        menu: None,
        languages: Vec::new(),
        shown: None,
    }
}

pub(crate) fn fake_player() -> Vec<PackageFile> {
    vec![
        PackageFile {
            path: "index.html".into(),
            bytes: Arc::from(b"<!doctype html><html><head><title>p</title></head><body>fake player</body></html>".as_slice()),
        },
        PackageFile {
            path: "app.js".into(),
            bytes: Arc::from(b"console.log('app');".as_slice()),
        },
        PackageFile {
            path: "app_bg.wasm".into(),
            bytes: Arc::from(b"\0asm fake wasm binary".as_slice()),
        },
        PackageFile {
            path: "course.json".into(),
            bytes: Arc::from(b"{\"stale\": true}".as_slice()),
        },
    ]
}

fn web_object(id: &str, path: &str, entry: &str) -> Object {
    Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: id.into(),
        name: "Site".into(),
        kind: ObjectKind::Web {
            source: coursecraft_course::WebSource::Folder {
                path: path.into(),
                entry: entry.into(),
            },
            trusted: false,
            single_file: false,
        },
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 640.0,
            h: 360.0,
        },
        timing: Timing::default(),
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        states: Vec::<StateDef>::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    }
}

#[test]
fn background_audio_is_packaged() {
    let mut course = minimal_course("Background audio");
    course.background_audio = Some(BackgroundAudio {
        src: "music.mp3".into(),
        volume: 0.5,
        looping: true,
        duck_to: None,
    });
    let player_files = fake_player();
    let course_json = course.to_json().expect("course json");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "music.mp3").then(|| Arc::from(b"audio bytes".as_slice()))
    };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds");
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert!(
        paths.contains(&"media/music.mp3"),
        "background track missing from {paths:?}"
    );
}

#[test]
fn master_placeholders_are_not_packaged() {
    // A master Picture/Media placeholder carries a src on its underlying
    // kind (empty, or even set), but it never draws or plays: publishing
    // must not demand, transcode or package it.
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "ph-publish",
        "title": "Placeholders",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1", "title": "Master 1",
            "objects": [
                { "id": "ph_pic", "placeholder": "picture",
                  "kind": { "type": "image", "src": "", "alt": "" },
                  "frame": { "x": 0, "y": 0, "w": 100, "h": 100 } },
                { "id": "ph_media", "placeholder": "media",
                  "kind": { "type": "video", "src": "clip.mp4" },
                  "frame": { "x": 0, "y": 120, "w": 100, "h": 100 } },
                { "id": "ph_text", "placeholder": "text",
                  "kind": { "type": "text", "text": "" },
                  "frame": { "x": 0, "y": 240, "w": 100, "h": 60 } }
            ]
        }],
        "scenes": [{
            "id": "scene1", "title": "Scene 1",
            "slides": [{ "id": "slide1", "title": "Slide 1", "duration_ms": 5000, "master": "m1" }]
        }]
    }))
    .expect("course");
    let player_files = fake_player();
    let course_json = course.to_json().expect("course json");
    let media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    for files in [
        build_package(&input).expect("SCORM package builds"),
        build_package_standard(&input, PackageStandard::Web).expect("Web package builds"),
    ] {
        assert!(
            files.iter().all(|f| !f.path.contains("clip.mp4")),
            "no placeholder media packaged: {:?}",
            files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>()
        );
    }
}

#[test]
fn missing_background_audio_is_reported() {
    let mut course = minimal_course("Background audio");
    course.background_audio = Some(BackgroundAudio {
        src: "music.mp3".into(),
        volume: 0.5,
        looping: true,
        duck_to: None,
    });
    let player_files = fake_player();
    let course_json = course.to_json().expect("course json");
    let media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let error = build_package(&input).expect_err("missing background audio must fail");
    assert_eq!(
        error,
        PublishError::MissingMedia {
            object: BACKGROUND_AUDIO_ID.into(),
            src: "music.mp3".into(),
        }
    );
}

#[test]
fn cursor_picture_is_packaged_and_missing_cursor_picture_is_reported() {
    let mut course = minimal_course("Cursor picture");
    course.scenes[0].slides[0].cursor = Some(coursecraft_course::SlideCursor::Picture {
        src: "cursor.png".into(),
        hotspot_x: 2,
        hotspot_y: 1,
    });
    let player_files = fake_player();
    let course_json = course.to_json().expect("course json");

    // Present: the picture ships like other media.
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "cursor.png").then(|| Arc::from(b"png bytes".as_slice()))
    };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds");
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert!(
        paths.contains(&"media/cursor.png"),
        "cursor picture missing from {paths:?}"
    );
    let published_json = files
        .iter()
        .find(|file| file.path == "course.json")
        .expect("course.json in package");
    let text = String::from_utf8_lossy(&published_json.bytes);
    assert!(text.contains("\"cursor.png\""), "{text}");

    // Missing: publish fails naming the slide and the picture.
    let missing = |_src: &str| -> Option<Arc<[u8]>> { None };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &missing,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let error = build_package(&input).expect_err("missing cursor picture must fail");
    assert_eq!(
        error,
        PublishError::MissingMedia {
            object: "slide1".into(),
            src: "cursor.png".into(),
        }
    );
}

#[test]
fn choice_picture_is_packaged_and_missing_choice_picture_is_reported() {
    let mut course = minimal_course("Choice picture");
    course.scenes[0].slides[0].question = Some(
        serde_json::from_value(serde_json::json!({
            "kind": "multiple_choice",
            "prompt": "Which?",
            "choices": [
                { "id": "a", "text": "A", "correct": true,
                  "picture": { "src": "apple.png", "alt": "Apple" } },
                { "id": "b", "text": "B" }
            ]
        }))
        .expect("question"),
    );
    let player_files = fake_player();
    let course_json = course.to_json().expect("course json");

    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "apple.png").then(|| Arc::from(b"png bytes".as_slice()))
    };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds");
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert!(
        paths.contains(&"media/apple.png"),
        "answer picture missing from {paths:?}"
    );
    let published_json = files
        .iter()
        .find(|file| file.path == "course.json")
        .expect("course.json in package");
    assert!(String::from_utf8_lossy(&published_json.bytes).contains("\"apple.png\""));

    let missing = |_src: &str| -> Option<Arc<[u8]>> { None };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &missing,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let error = build_package(&input).expect_err("missing answer picture must fail");
    assert_eq!(
        error,
        PublishError::MissingMedia {
            object: "slide1".into(),
            src: "apple.png".into(),
        }
    );
}

#[test]
fn web_folder_files_keep_their_relative_paths_in_the_package() {
    let mut course = minimal_course("Web folder");
    course.scenes[0].slides[0]
        .objects
        .push(web_object("web1", "web/site", "index.html"));
    let player_files = fake_player();
    let course_json = course.to_json().expect("course json");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "web/site/index.html").then(|| Arc::from(b"<html>site</html>".as_slice()))
    };
    let folder = |path: &str| -> Option<Vec<(String, Arc<[u8]>)>> {
        (path == "web/site").then(|| {
            vec![
                (
                    "web/site/index.html".into(),
                    Arc::from(b"<html>site</html>".as_slice()),
                ),
                ("web/site/style.css".into(), Arc::from(b"body{}".as_slice())),
                (
                    "web/site/assets/app.js".into(),
                    Arc::from(b"run()".as_slice()),
                ),
            ]
        })
    };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package_standard_with_folders(
        &input,
        PackageStandard::Scorm(Standard::Scorm12),
        &folder,
    )
    .expect("package builds with folder");
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    for path in [
        "media/web/site/index.html",
        "media/web/site/style.css",
        "media/web/site/assets/app.js",
    ] {
        assert!(paths.contains(&path), "{path} missing from {paths:?}");
    }
    let manifest = files
        .iter()
        .find(|file| file.path == "imsmanifest.xml")
        .expect("manifest");
    let manifest = std::str::from_utf8(&manifest.bytes).expect("manifest utf8");
    assert!(manifest.contains("media/web/site/assets/app.js"));
}

#[test]
fn missing_web_folder_entry_is_reported() {
    let mut course = minimal_course("Web folder");
    course.scenes[0].slides[0]
        .objects
        .push(web_object("web1", "web/site", "index.html"));
    let player_files = fake_player();
    let course_json = course.to_json().expect("course json");
    let media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let folder = |path: &str| -> Option<Vec<(String, Arc<[u8]>)>> {
        (path == "web/site")
            .then(|| vec![("web/site/other.html".into(), Arc::from(b"x".as_slice()))])
    };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let error = build_package_standard_with_folders(
        &input,
        PackageStandard::Scorm(Standard::Scorm12),
        &folder,
    )
    .expect_err("missing entry must fail");
    assert!(
        matches!(error, PublishError::MissingMedia { ref src, .. } if src == "web/site/index.html"),
        "{error:?}"
    );
}

#[test]
fn hello_course_packaged_with_fake_player() {
    let course = Course::from_json(HELLO_COURSE_JSON).expect("valid course");
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };

    let input = PackageInput {
        course: &course,
        course_json: HELLO_COURSE_JSON,
        player_files: &fake_player(),
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let files = build_package(&input).expect("package builds");

    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        vec![
            "app.js",
            "app_bg.wasm",
            "course.json",
            "imsmanifest.xml",
            "index.html"
        ]
    );

    // course.json is ours, replacing the stale one
    let course_file = files
        .iter()
        .find(|f| f.path == "course.json")
        .expect("course.json present");
    assert_eq!(course_file.bytes.as_ref(), HELLO_COURSE_JSON.as_bytes());

    // imsmanifest.xml lists all files and has mastery score 80
    let manifest_file = files
        .iter()
        .find(|f| f.path == "imsmanifest.xml")
        .expect("imsmanifest.xml present");
    let xml = std::str::from_utf8(&manifest_file.bytes).expect("valid utf-8 manifest");

    assert!(xml.contains("<adlcp:masteryscore>80</adlcp:masteryscore>"));
    assert!(xml.contains("<file href=\"app.js\"/>"));
    assert!(xml.contains("<file href=\"app_bg.wasm\"/>"));
    assert!(xml.contains("<file href=\"course.json\"/>"));
    assert!(!xml.contains("<file href=\"imsmanifest.xml\"/>"));
    assert!(xml.contains("<file href=\"index.html\"/>"));
}

#[test]
fn course_with_image_packaged_under_media() {
    let mut course = minimal_course("Image Course");
    course.scenes[0].slides[0].objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "img1".into(),
        name: "Picture".into(),
        kind: ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            crop: None,
            src: "media/pic.png".into(),
            alt: "A picture".into(),
            outline: None,
            shape: None,
            compression: None,
        },
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });

    let fake_png: Arc<[u8]> = Arc::from([0x89, 0x50, 0x4e, 0x47].as_slice());
    let media = |src: &str| -> Option<Arc<[u8]>> {
        if src == "media/pic.png" {
            Some(Arc::clone(&fake_png))
        } else {
            None
        }
    };

    let course_json = course.to_json().expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let files = build_package(&input).expect("package builds");
    let media_file = files
        .iter()
        .find(|f| f.path == "media/media/pic.png")
        .expect("media file packaged");
    assert_eq!(media_file.bytes, fake_png);

    let manifest_file = files
        .iter()
        .find(|f| f.path == "imsmanifest.xml")
        .expect("manifest present");
    let xml = std::str::from_utf8(&manifest_file.bytes).expect("utf8");
    assert!(xml.contains("<file href=\"media/media/pic.png\"/>"));
}

#[test]
fn course_with_svg_image_packaged_under_media() {
    let mut course = minimal_course("SVG Course");
    course.scenes[0].slides[0].objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "svg1".into(),
        name: "Vector".into(),
        kind: ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            crop: None,
            src: "media/logo.svg".into(),
            alt: "Logo".into(),
            outline: None,
            shape: None,
            compression: None,
        },
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });

    let svg: Arc<[u8]> = Arc::from(
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#123456"/></svg>"##
            .as_slice(),
    );
    let media = |src: &str| -> Option<Arc<[u8]>> {
        if src == "media/logo.svg" {
            Some(Arc::clone(&svg))
        } else {
            None
        }
    };

    let course_json = course.to_json().expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds");
    let media_file = files
        .iter()
        .find(|f| f.path == "media/media/logo.svg")
        .expect("SVG packaged under media/");
    assert_eq!(media_file.bytes, svg);

    let manifest = files
        .iter()
        .find(|f| f.path == "imsmanifest.xml")
        .expect("manifest present");
    let xml = std::str::from_utf8(&manifest.bytes).expect("utf8");
    assert!(xml.contains("<file href=\"media/media/logo.svg\"/>"));
}

#[test]
fn course_fonts_ship_as_media() {
    let mut course = minimal_course("Fonts");
    course.fonts.push(coursecraft_course::FontFace {
        weight: None,
        family: "Lato".into(),
        style: coursecraft_course::FontStyle::Regular,
        src: "fonts/lato.ttf".into(),
        fallback: false,
    });
    let font_bytes: Arc<[u8]> = Arc::from(b"font-bytes".as_slice());
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "fonts/lato.ttf").then(|| Arc::clone(&font_bytes))
    };
    let course_json = course.to_json().expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds");
    let packaged = files
        .iter()
        .find(|f| f.path == "media/fonts/lato.ttf")
        .expect("font packaged under media/");
    assert_eq!(packaged.bytes.as_ref(), b"font-bytes");
    let manifest = files
        .iter()
        .find(|f| f.path == "imsmanifest.xml")
        .expect("manifest present");
    assert!(
        std::str::from_utf8(&manifest.bytes)
            .expect("utf8")
            .contains("media/fonts/lato.ttf")
    );
}

#[test]
fn missing_media_errors() {
    let mut course = minimal_course("Missing Media");
    course.scenes[0].slides[0].objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "img-missing".into(),
        name: "Missing Pic".into(),
        kind: ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            crop: None,
            src: "media/pic.png".into(),
            alt: "".into(),
            outline: None,
            shape: None,
            compression: None,
        },
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });

    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let course_json = course.to_json().expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let err = build_package(&input).expect_err("must error on missing media");
    assert_eq!(
        err,
        PublishError::MissingMedia {
            object: "img-missing".into(),
            src: "media/pic.png".into(),
        }
    );
}

#[test]
fn each_unsafe_path_case_errors() {
    let unsafe_cases = [
        "",
        "/abs/file.png",
        "foo\\bar.png",
        "C:file.png",
        "ftp://host/file.png",
        "javascript:alert(1)",
        "foo//bar.png",
        "foo/bar/",
        "foo/./bar.png",
        ".",
        "foo/../bar.png",
        "..",
        "foo\0bar.png",
        "foo\nbar.png",
    ];

    for unsafe_src in unsafe_cases {
        let mut course = minimal_course("Unsafe Path");
        course.scenes[0].slides[0].objects.push(Object {
            former_group: None,
            place: None,
            phone: None,
            button_set: None,
            id: "bad-obj".into(),
            name: "Bad".into(),
            kind: ObjectKind::Image {
                zoomable: false,
                adjust: None,
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                frame: None,
                crop: None,
                src: unsafe_src.into(),
                alt: "".into(),
                outline: None,
                shape: None,
                compression: None,
            },
            frame: Rect {
                x: 0.0,
                y: 0.0,
                w: 10.0,
                h: 10.0,
            },
            timing: Timing::default(),
            states: Vec::new(),
            initial_state: "normal".into(),
            state_transition_ms: 0,
            entrance: None,
            exit: None,
            motion_paths: Vec::new(),
            emphasis: Vec::new(),
            focus_order: None,
            decorative: false,
            description: None,
            group: None,
            panel: None,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
            opacity: 1.0,
            shadow: None,
            backdrop: None,
            glow: None,
            drag: None,
            locked: false,
            editor_hidden: false,
            placeholder: None,
            stretch: false,
        });

        let dummy_media =
            |_src: &str| -> Option<Arc<[u8]>> { Some(Arc::from([1u8, 2, 3].as_slice())) };
        let course_json = course.to_json().expect("serialize");
        let input = PackageInput {
            course: &course,
            course_json: &course_json,
            player_files: &fake_player(),
            media: &dummy_media,
            transcoder: None,
            progress: None,
            cancel: None,
        };

        let err = build_package(&input).expect_err("must reject unsafe path");
        assert_eq!(
            err,
            PublishError::UnsafePath {
                object: "bad-obj".into(),
                src: unsafe_src.into(),
            },
            "failed on case: {unsafe_src:?}"
        );
    }

    // Also test unsafe player file path
    let course = minimal_course("Player Unsafe");
    let course_json = course.to_json().expect("serialize");
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };

    let bad_player_files = vec![
        PackageFile {
            path: "index.html".into(),
            bytes: Arc::from(b"ok".as_slice()),
        },
        PackageFile {
            path: "../escape.js".into(),
            bytes: Arc::from(b"bad".as_slice()),
        },
    ];

    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &bad_player_files,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let err = build_package(&input).expect_err("must reject unsafe player file");
    assert_eq!(
        err,
        PublishError::UnsafePath {
            object: "player".into(),
            src: "../escape.js".into(),
        }
    );
}

#[test]
fn missing_index_html_errors() {
    let course = minimal_course("No Index");
    let course_json = course.to_json().expect("serialize");
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };

    let player_without_index = vec![PackageFile {
        path: "app.js".into(),
        bytes: Arc::from(b"console.log('app');".as_slice()),
    }];

    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_without_index,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let err = build_package(&input).expect_err("missing index.html");
    assert_eq!(err, PublishError::MissingIndexHtml);
}

#[test]
fn read_zip_back_with_zip_archive() {
    let course = Course::from_json(HELLO_COURSE_JSON).expect("valid course");
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };

    let input = PackageInput {
        course: &course,
        course_json: HELLO_COURSE_JSON,
        player_files: &fake_player(),
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let files = build_package(&input).expect("package builds");
    let zip_bytes = zip_package(&files).expect("zip builds");

    let cursor = std::io::Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(cursor).expect("valid zip archive");

    assert_eq!(archive.len(), files.len());
    for file in &files {
        let mut entry = archive.by_name(&file.path).expect("file in zip");
        let mut extracted = Vec::new();
        entry.read_to_end(&mut extracted).expect("read entry");
        assert_eq!(extracted.as_slice(), file.bytes.as_ref());
    }
}

#[test]
fn deterministic_zip() {
    let course = Course::from_json(HELLO_COURSE_JSON).expect("valid course");
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };

    let input = PackageInput {
        course: &course,
        course_json: HELLO_COURSE_JSON,
        player_files: &fake_player(),
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let files = build_package(&input).expect("package builds");
    let zip1 = zip_package(&files).expect("zip1");
    let zip2 = zip_package(&files).expect("zip2");

    assert_eq!(zip1, zip2, "zips must be byte-identical");
}

#[test]
fn dedupes_identical_media_sources() {
    let mut course = minimal_course("Dedupe");
    course.scenes[0].slides[0].objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "img1".into(),
        name: "Pic 1".into(),
        kind: ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            crop: None,
            src: "media/logo.png".into(),
            alt: "".into(),
            outline: None,
            shape: None,
            compression: None,
        },
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        },
        timing: Timing::default(),
        states: vec![StateDef {
            name: "hover".into(),
            fill: None,
            text: None,
            src: Some("media/logo.png".into()),
            ..Default::default()
        }],
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });
    course.scenes[0].slides[0].objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "img2".into(),
        name: "Pic 2".into(),
        kind: ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            crop: None,
            src: "media/logo.png".into(),
            alt: "".into(),
            outline: None,
            shape: None,
            compression: None,
        },
        frame: Rect {
            x: 10.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });

    let resolve_count = std::sync::atomic::AtomicUsize::new(0);
    let media = |src: &str| -> Option<Arc<[u8]>> {
        if src == "media/logo.png" {
            resolve_count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Some(Arc::from([9u8, 9, 9].as_slice()))
        } else {
            None
        }
    };

    let course_json = course.to_json().expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let files = build_package(&input).expect("package builds");
    assert_eq!(
        resolve_count.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "identical media source resolved only once"
    );

    let logo_count = files
        .iter()
        .filter(|f| f.path == "media/media/logo.png")
        .count();
    assert_eq!(logo_count, 1, "packaged exactly once");
}

#[test]
fn skips_remote_http_and_https_sources() {
    let mut course = minimal_course("Remote Media");
    course.scenes[0].slides[0].objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "audio1".into(),
        name: "Remote Audio".into(),
        kind: ObjectKind::Audio {
            src: "https://example.com/stream.mp3".into(),
            autoplay: false,
            captions: None,
            volume: 1.0,
            trim: None,
            cuts: Vec::new(),
            splits: Vec::new(),
            compression: None,
            fade_in_ms: 0,
            fade_out_ms: 0,
            loop_playback: false,
            rate: 1.0,
            caption_tracks: Vec::new(),
            narration: None,
        },
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });
    course.scenes[0].slides[0].objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "video1".into(),
        name: "Remote Video".into(),
        kind: ObjectKind::Video {
            src: "http://example.com/video.mp4".into(),
            autoplay: false,
            captions: None,
            volume: 1.0,
            trim: None,
            cuts: Vec::new(),
            splits: Vec::new(),
            cues: Vec::new(),
            poster: None,
            compression: None,
            new_window: false,
            fade_in_ms: 0,
            fade_out_ms: 0,
            controls: VideoControls::None,
            rate: 1.0,
            loop_playback: false,
            caption_tracks: Vec::new(),
        },
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });

    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let course_json = course.to_json().expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let files = build_package(&input).expect("package builds");
    assert!(!files.iter().any(|f| f.path.contains("example.com")));
}

#[test]
fn detects_duplicate_files_in_player() {
    let course = minimal_course("Duplicates");
    let course_json = course.to_json().expect("serialize");
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };

    let player_files = vec![
        PackageFile {
            path: "index.html".into(),
            bytes: Arc::from(b"1".as_slice()),
        },
        PackageFile {
            path: "app.js".into(),
            bytes: Arc::from(b"2".as_slice()),
        },
        PackageFile {
            path: "app.js".into(),
            bytes: Arc::from(b"3".as_slice()),
        },
    ];

    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let err = build_package(&input).expect_err("duplicate in player files");
    assert_eq!(err, PublishError::DuplicateFile("app.js".into()));
}

#[test]
fn distinct_sources_never_collide_in_package() {
    let mut course = minimal_course("No Collide");
    for (id, src) in [("i1", "a.png"), ("i2", "media/a.png")] {
        course.scenes[0].slides[0].objects.push(Object {
            former_group: None,
            place: None,
            phone: None,
            button_set: None,
            id: id.into(),
            name: id.into(),
            kind: ObjectKind::Image {
                zoomable: false,
                adjust: None,
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                frame: None,
                crop: None,
                src: src.into(),
                alt: "".into(),
                outline: None,
                shape: None,
                compression: None,
            },
            frame: Rect {
                x: 0.0,
                y: 0.0,
                w: 10.0,
                h: 10.0,
            },
            timing: Timing::default(),
            states: Vec::new(),
            initial_state: "normal".into(),
            state_transition_ms: 0,
            entrance: None,
            exit: None,
            motion_paths: Vec::new(),
            emphasis: Vec::new(),
            focus_order: None,
            decorative: false,
            description: None,
            group: None,
            panel: None,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
            opacity: 1.0,
            shadow: None,
            backdrop: None,
            glow: None,
            drag: None,
            locked: false,
            editor_hidden: false,
            placeholder: None,
            stretch: false,
        });
    }
    let media = |src: &str| -> Option<Arc<[u8]>> {
        match src {
            "a.png" => Some(Arc::from([1u8].as_slice())),
            "media/a.png" => Some(Arc::from([2u8].as_slice())),
            _ => None,
        }
    };
    let course_json = course.to_json().expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds");
    let find = |p: &str| files.iter().find(|f| f.path == p).map(|f| f.bytes.to_vec());
    assert_eq!(find("media/a.png"), Some(vec![1]));
    assert_eq!(find("media/media/a.png"), Some(vec![2]));
}

#[test]
fn editor_saved_project_roundtrips_to_publish_package() {
    let mut course = minimal_course("Editor Saved");
    course.scenes[0].slides[0].objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "img1".into(),
        name: "img1".into(),
        kind: ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            crop: None,
            src: "photo.png".into(),
            alt: "A scenic photo".into(),
            outline: None,
            shape: None,
            compression: None,
        },
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });

    let media_bytes = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    let editor_media = vec![("photo.png".to_string(), media_bytes.clone())];

    let archive_bytes =
        coursecraft_format::save_project(&course, &editor_media).expect("save project succeeds");

    let opened = coursecraft_format::open_project(&archive_bytes).expect("open project succeeds");
    assert_eq!(opened.course, course);

    let media_lookup = |src: &str| -> Option<Arc<[u8]>> {
        opened
            .media
            .iter()
            .find(|(s, _)| s == src)
            .map(|(_, b)| Arc::from(b.as_slice()))
    };
    let course_json = opened.course.to_json().expect("serialize course");
    let input = PackageInput {
        course: &opened.course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media_lookup,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds");

    let media_file = files
        .iter()
        .find(|f| f.path == "media/photo.png")
        .expect("media/photo.png packaged");
    assert_eq!(media_file.bytes.as_ref(), media_bytes.as_slice());
}

#[test]
fn course_with_audio_and_video_packaged_under_media() {
    let mut course = minimal_course("Audio and Video Course");
    course.scenes[0].slides[0].objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "aud1".into(),
        name: "Audio".into(),
        kind: ObjectKind::Audio {
            src: "sound.wav".into(),
            autoplay: true,
            captions: None,
            volume: 1.0,
            trim: None,
            cuts: Vec::new(),
            splits: Vec::new(),
            compression: None,
            fade_in_ms: 0,
            fade_out_ms: 0,
            loop_playback: false,
            rate: 1.0,
            caption_tracks: Vec::new(),
            narration: None,
        },
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 48.0,
            h: 48.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });
    course.scenes[0].slides[0].objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "vid1".into(),
        name: "Video".into(),
        kind: ObjectKind::Video {
            src: "clip.mp4".into(),
            autoplay: false,
            captions: None,
            volume: 1.0,
            trim: None,
            cuts: Vec::new(),
            splits: Vec::new(),
            cues: Vec::new(),
            poster: None,
            compression: None,
            new_window: false,
            fade_in_ms: 0,
            fade_out_ms: 0,
            controls: VideoControls::None,
            rate: 1.0,
            loop_playback: false,
            caption_tracks: Vec::new(),
        },
        frame: Rect {
            x: 10.0,
            y: 10.0,
            w: 640.0,
            h: 360.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });

    let wav_bytes: Arc<[u8]> = Arc::from([b'R', b'I', b'F', b'F', 0, 0, 0, 0].as_slice());
    let mp4_bytes: Arc<[u8]> = Arc::from([0, 0, 0, 0x18, b'f', b't', b'y', b'p'].as_slice());

    let media = |src: &str| -> Option<Arc<[u8]>> {
        match src {
            "sound.wav" => Some(Arc::clone(&wav_bytes)),
            "clip.mp4" => Some(Arc::clone(&mp4_bytes)),
            _ => None,
        }
    };

    let course_json = course.to_json().expect("serialize course");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let files = build_package(&input).expect("package builds");

    let aud_file = files
        .iter()
        .find(|f| f.path == "media/sound.wav")
        .expect("media/sound.wav packaged");
    assert_eq!(aud_file.bytes, wav_bytes);

    let vid_file = files
        .iter()
        .find(|f| f.path == "media/clip.mp4")
        .expect("media/clip.mp4 packaged");
    assert_eq!(vid_file.bytes, mp4_bytes);

    let manifest = files
        .iter()
        .find(|f| f.path == "imsmanifest.xml")
        .expect("manifest present");
    let xml = std::str::from_utf8(&manifest.bytes).expect("utf-8 manifest");
    assert!(xml.contains("<file href=\"media/sound.wav\"/>"));
    assert!(xml.contains("<file href=\"media/clip.mp4\"/>"));
}

#[test]
fn course_with_a_lottie_animation_packages_its_file() {
    let mut course = minimal_course("Lottie Course");
    course.scenes[0].slides[0].objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "lot1".into(),
        name: "Animation".into(),
        kind: ObjectKind::Lottie {
            src: "motion.lottie".into(),
            loop_playback: false,
            autoplay: true,
            speed: 1.0,
        },
        frame: Rect {
            x: 10.0,
            y: 10.0,
            w: 320.0,
            h: 180.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });
    let lottie_bytes: Arc<[u8]> = Arc::from(b"PK\x03\x04fake lottie".as_slice());
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "motion.lottie").then(|| Arc::clone(&lottie_bytes))
    };
    let course_json = course.to_json().expect("serialize course");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds");
    let packaged = files
        .iter()
        .find(|f| f.path == "media/motion.lottie")
        .expect("Lottie file packaged");
    assert_eq!(packaged.bytes, lottie_bytes);
    let manifest = files
        .iter()
        .find(|f| f.path == "imsmanifest.xml")
        .expect("manifest present");
    let xml = std::str::from_utf8(&manifest.bytes).expect("utf-8 manifest");
    assert!(xml.contains("<file href=\"media/motion.lottie\"/>"));
}

#[test]
fn scorm12_package_is_unchanged_and_has_no_standard_marker() {
    let course = Course::from_json(HELLO_COURSE_JSON).expect("valid course");
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let input = PackageInput {
        course: &course,
        course_json: HELLO_COURSE_JSON,
        player_files: &fake_player(),
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let legacy = build_package(&input).expect("package builds");
    let explicit = build_package_for(&input, Standard::Scorm12).expect("scorm12 package builds");
    assert_eq!(legacy, explicit, "SCORM 1.2 output must stay unchanged");
    assert!(
        !legacy.iter().any(|f| f.path == PACKAGE_MARKER),
        "1.2 packages must not carry the standard marker"
    );

    let manifest = legacy
        .iter()
        .find(|f| f.path == "imsmanifest.xml")
        .expect("manifest present");
    let xml = std::str::from_utf8(&manifest.bytes).expect("utf-8 manifest");
    assert!(xml.contains("<schemaversion>1.2</schemaversion>"));
    assert!(xml.contains("adlcp:scormtype=\"sco\""));
    assert!(!xml.contains("coursecraft-package.json"));
}

#[test]
fn cmi5_package_has_course_structure_and_marker() {
    let course = Course::from_json(HELLO_COURSE_JSON).expect("valid course");
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let input = PackageInput {
        course: &course,
        course_json: HELLO_COURSE_JSON,
        player_files: &fake_player(),
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let files =
        build_package_standard(&input, PackageStandard::Xapi(Flavor::Cmi5)).expect("cmi5 package");
    assert!(
        !files.iter().any(|f| f.path == "imsmanifest.xml"),
        "cmi5 packages have no imsmanifest"
    );
    let marker = files
        .iter()
        .find(|f| f.path == PACKAGE_MARKER)
        .expect("marker");
    assert_eq!(marker.bytes.as_ref(), b"{\"standard\":\"cmi5\"}".as_slice());

    let cmi5 = files
        .iter()
        .find(|f| f.path == "cmi5.xml")
        .expect("cmi5.xml");
    let xml = std::str::from_utf8(&cmi5.bytes).expect("utf-8");
    assert!(xml.contains("https://w3id.org/xapi/profiles/cmi5/v1/CourseStructure.xsd"));
    assert!(xml.contains("urn:coursecraft:course:hello-course"));
    assert!(xml.contains("urn:coursecraft:au:hello-course"));
    assert!(xml.contains("moveOn=\"Passed\""));
    assert!(xml.contains("masteryScore=\"0.8\""));
    assert!(xml.contains("Workplace Safety Basics"));
}

#[test]
fn xapi_package_has_tincan_xml_and_marker() {
    let course = Course::from_json(HELLO_COURSE_JSON).expect("valid course");
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let input = PackageInput {
        course: &course,
        course_json: HELLO_COURSE_JSON,
        player_files: &fake_player(),
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let files =
        build_package_standard(&input, PackageStandard::Xapi(Flavor::Xapi)).expect("xapi package");
    assert!(
        !files.iter().any(|f| f.path == "imsmanifest.xml"),
        "xAPI packages have no imsmanifest"
    );
    let marker = files
        .iter()
        .find(|f| f.path == PACKAGE_MARKER)
        .expect("marker");
    assert_eq!(marker.bytes.as_ref(), b"{\"standard\":\"xapi\"}".as_slice());

    let tincan = files
        .iter()
        .find(|f| f.path == "tincan.xml")
        .expect("tincan.xml");
    let xml = std::str::from_utf8(&tincan.bytes).expect("utf-8");
    assert!(xml.contains("<tincan xmlns=\"http://projecttincan.com/tincan.xsd\">"));
    assert!(xml.contains("urn:coursecraft:activity:hello-course"));
    assert!(xml.contains("Workplace Safety Basics"));
    assert!(xml.contains("<launch lang=\"en-US\">index.html</launch>"));
}

#[test]
fn lti_package_has_the_marker_no_manifest_and_the_same_media_as_scorm12() {
    let mut course = minimal_course("LTI Course");
    course.scenes[0].slides[0].objects.push(media_object(
        "media1",
        ObjectKind::Audio {
            src: "sound.wav".into(),
            autoplay: false,
            captions: None,
            volume: 1.0,
            trim: None,
            cuts: Vec::new(),
            splits: Vec::new(),
            compression: None,
            fade_in_ms: 0,
            fade_out_ms: 0,
            loop_playback: false,
            rate: 1.0,
            caption_tracks: Vec::new(),
            narration: None,
        },
    ));
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "sound.wav").then(|| Arc::from(b"audio bytes".as_slice()))
    };
    let course_json = course.to_json().expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let lti = build_package_standard(&input, PackageStandard::Lti).expect("lti package");
    let scorm = build_package_standard(&input, PackageStandard::Scorm(Standard::Scorm12))
        .expect("scorm package");

    let lti_paths: Vec<&str> = lti.iter().map(|file| file.path.as_str()).collect();
    let scorm_paths: Vec<&str> = scorm.iter().map(|file| file.path.as_str()).collect();

    let marker = lti
        .iter()
        .find(|file| file.path == PACKAGE_MARKER)
        .expect("LTI marker");
    assert_eq!(marker.bytes.as_ref(), b"{\"standard\":\"lti\"}".as_slice());
    assert!(
        !lti_paths.contains(&"imsmanifest.xml"),
        "LTI packages have no imsmanifest: {lti_paths:?}"
    );

    // The same files as SCORM 1.2, plus the marker and minus the manifest.
    let mut expected: Vec<&str> = scorm_paths
        .into_iter()
        .filter(|path| *path != "imsmanifest.xml")
        .collect();
    expected.push(PACKAGE_MARKER);
    expected.sort_unstable();
    assert_eq!(lti_paths, expected);

    let packaged_media = lti
        .iter()
        .find(|file| file.path == "media/sound.wav")
        .expect("media packaged");
    assert_eq!(packaged_media.bytes.as_ref(), b"audio bytes".as_slice());
}

#[test]
fn web_package_has_marker_index_and_no_manifest() {
    let mut course = minimal_course("Web Course");
    course.scenes[0].slides[0].objects.push(media_object(
        "media1",
        ObjectKind::Audio {
            src: "sound.wav".into(),
            autoplay: false,
            captions: None,
            volume: 1.0,
            trim: None,
            cuts: Vec::new(),
            splits: Vec::new(),
            compression: None,
            fade_in_ms: 0,
            fade_out_ms: 0,
            loop_playback: false,
            rate: 1.0,
            caption_tracks: Vec::new(),
            narration: None,
        },
    ));
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "sound.wav").then(|| Arc::from(b"audio bytes".as_slice()))
    };
    let course_json = course.to_json().expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let web = build_package_standard(&input, PackageStandard::Web).expect("web package");
    let scorm = build_package_standard(&input, PackageStandard::Scorm(Standard::Scorm12))
        .expect("scorm package");

    let web_paths: Vec<&str> = web.iter().map(|file| file.path.as_str()).collect();
    let scorm_paths: Vec<&str> = scorm.iter().map(|file| file.path.as_str()).collect();

    assert!(
        web_paths.contains(&"index.html"),
        "web packages must include index.html: {web_paths:?}"
    );
    let marker = web
        .iter()
        .find(|file| file.path == PACKAGE_MARKER)
        .expect("web marker");
    assert_eq!(marker.bytes.as_ref(), b"{\"standard\":\"web\"}".as_slice());
    assert!(
        !web_paths.contains(&"imsmanifest.xml"),
        "web packages have no imsmanifest: {web_paths:?}"
    );

    // The same files as SCORM 1.2, plus the marker and minus the manifest.
    let mut expected: Vec<&str> = scorm_paths
        .into_iter()
        .filter(|path| *path != "imsmanifest.xml")
        .collect();
    expected.push(PACKAGE_MARKER);
    expected.sort_unstable();
    assert_eq!(web_paths, expected);
}

#[test]
fn scorm12_via_the_standard_entry_point_is_byte_identical() {
    let course = Course::from_json(HELLO_COURSE_JSON).expect("valid course");
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let input = PackageInput {
        course: &course,
        course_json: HELLO_COURSE_JSON,
        player_files: &fake_player(),
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let legacy = build_package(&input).expect("legacy package");
    let explicit = build_package_standard(&input, PackageStandard::Scorm(Standard::Scorm12))
        .expect("standard package");
    assert_eq!(legacy, explicit);
}

#[test]
fn scorm2004_package_adds_marker_and_2004_manifest() {
    let course = Course::from_json(HELLO_COURSE_JSON).expect("valid course");
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let input = PackageInput {
        course: &course,
        course_json: HELLO_COURSE_JSON,
        player_files: &fake_player(),
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let files = build_package_for(&input, Standard::Scorm2004).expect("package builds");
    let marker = files
        .iter()
        .find(|f| f.path == PACKAGE_MARKER)
        .expect("standard marker present");
    assert_eq!(
        marker.bytes.as_ref(),
        b"{\"standard\":\"scorm2004\"}".as_slice()
    );

    let manifest = files
        .iter()
        .find(|f| f.path == "imsmanifest.xml")
        .expect("manifest present");
    let xml = std::str::from_utf8(&manifest.bytes).expect("utf-8 manifest");
    assert!(xml.contains("<schema>ADL SCORM</schema>"));
    assert!(xml.contains("<schemaversion>2004 4th Edition</schemaversion>"));
    assert!(xml.contains("adlcp:scormType=\"sco\""));
    assert!(xml.contains("<file href=\"coursecraft-package.json\"/>"));
    assert!(!xml.contains("masteryscore"));
    assert!(!xml.contains("sequencing"));
    assert!(!xml.contains("adlcp:scormtype"));
}

fn media_object(id: &str, kind: ObjectKind) -> Object {
    Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: id.into(),
        name: id.into(),
        kind,
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 48.0,
            h: 48.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    }
}

#[test]
fn missing_caption_file_fails_publish_for_audio_and_video() {
    for kind in [
        ObjectKind::Audio {
            src: "sound.wav".into(),
            autoplay: false,
            captions: Some("sound.vtt".into()),
            volume: 1.0,
            trim: None,
            cuts: Vec::new(),
            splits: Vec::new(),
            compression: None,
            fade_in_ms: 0,
            fade_out_ms: 0,
            loop_playback: false,
            rate: 1.0,
            caption_tracks: Vec::new(),
            narration: None,
        },
        ObjectKind::Video {
            src: "clip.mp4".into(),
            autoplay: false,
            captions: Some("clip.vtt".into()),
            volume: 1.0,
            trim: None,
            cuts: Vec::new(),
            splits: Vec::new(),
            cues: Vec::new(),
            poster: None,
            compression: None,
            new_window: false,
            fade_in_ms: 0,
            fade_out_ms: 0,
            controls: VideoControls::None,
            rate: 1.0,
            loop_playback: false,
            caption_tracks: Vec::new(),
        },
    ] {
        let mut course = minimal_course("Missing captions");
        course.scenes[0].slides[0]
            .objects
            .push(media_object("media1", kind));
        let media = |src: &str| -> Option<Arc<[u8]>> {
            if src.ends_with(".vtt") {
                None
            } else {
                Some(Arc::from(b"media".as_slice()))
            }
        };
        let input = PackageInput {
            course: &course,
            course_json: "{}",
            player_files: &fake_player(),
            media: &media,
            transcoder: None,
            progress: None,
            cancel: None,
        };
        let err = build_package(&input).expect_err("missing vtt must fail");
        assert!(matches!(
            err,
            PublishError::MissingMedia { ref src, .. } if src.ends_with(".vtt")
        ));
    }
}

#[test]
fn caption_files_are_packaged_under_media_for_audio_and_video() {
    for (kind, vtt) in [
        (
            ObjectKind::Audio {
                src: "sound.wav".into(),
                autoplay: false,
                captions: Some("sound.vtt".into()),
                volume: 1.0,
                trim: None,
                cuts: Vec::new(),
                splits: Vec::new(),
                compression: None,
                fade_in_ms: 0,
                fade_out_ms: 0,
                loop_playback: false,
                rate: 1.0,
                caption_tracks: Vec::new(),
                narration: None,
            },
            "sound.vtt",
        ),
        (
            ObjectKind::Video {
                src: "clip.mp4".into(),
                autoplay: false,
                captions: Some("clip.vtt".into()),
                volume: 1.0,
                trim: None,
                cuts: Vec::new(),
                splits: Vec::new(),
                cues: Vec::new(),
                poster: None,
                compression: None,
                new_window: false,
                fade_in_ms: 0,
                fade_out_ms: 0,
                controls: VideoControls::None,
                rate: 1.0,
                loop_playback: false,
                caption_tracks: Vec::new(),
            },
            "clip.vtt",
        ),
    ] {
        let mut course = minimal_course("Captions");
        course.scenes[0].slides[0]
            .objects
            .push(media_object("media1", kind));
        let media = |src: &str| -> Option<Arc<[u8]>> {
            Some(Arc::from(format!("bytes:{src}").into_bytes()))
        };
        let input = PackageInput {
            course: &course,
            course_json: "{}",
            player_files: &fake_player(),
            media: &media,
            transcoder: None,
            progress: None,
            cancel: None,
        };
        let files = build_package(&input).expect("package builds");
        let caption = files
            .iter()
            .find(|f| f.path == format!("media/{vtt}"))
            .expect("caption file packaged");
        assert_eq!(caption.bytes.as_ref(), format!("bytes:{vtt}").as_bytes());
    }
}

#[test]
fn master_media_is_packaged_templates_are_stripped_and_their_media_is_not() {
    let mut course = minimal_course("Masters");
    let image = |id: &str, src: &str| Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: id.to_owned(),
        name: String::new(),
        kind: ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            crop: None,
            src: src.to_owned(),
            alt: String::new(),
            outline: None,
            shape: None,
            compression: None,
        },
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    };

    let mut master = course.scenes[0].slides[0].clone();
    master.id = "master1".into();
    master.title = "Master".into();
    master.objects = vec![image("mi", "master.png")];
    course.masters.push(master);
    course.scenes[0].slides[0].master = Some("master1".into());

    let mut template = course.scenes[0].slides[0].clone();
    template.id = "template1".into();
    template.title = "Template".into();
    template.objects = vec![image("ti", "template.png")];
    course.templates.push(template);

    let course_json = course.to_json().expect("serialise");
    assert!(course_json.contains("\"templates\""));
    let media = |src: &str| -> Option<Arc<[u8]>> {
        match src {
            "master.png" | "template.png" => Some(Arc::from(src.as_bytes())),
            _ => None,
        }
    };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds");
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert!(paths.contains(&"media/master.png"), "{paths:?}");
    assert!(!paths.contains(&"media/template.png"), "{paths:?}");

    let published = files
        .iter()
        .find(|file| file.path == "course.json")
        .expect("course.json");
    let published: Course =
        Course::from_json(std::str::from_utf8(&published.bytes).expect("utf8")).expect("parses");
    assert!(published.templates.is_empty());
    assert_eq!(published.masters.len(), 1);
}

#[test]
fn feedback_layouts_are_stripped_from_the_published_course_and_their_media_is_not_packaged() {
    let mut course = minimal_course("Layouts");
    let mut layouts = course.scenes[0].slides[0].clone();
    layouts.id = coursecraft_course::FEEDBACK_LAYOUTS_ID.into();
    layouts.title = "Feedback layouts".into();
    layouts.layers = vec![coursecraft_course::Layer {
        id: "correct".into(),
        name: "Correct".into(),
        duration_ms: 5000,
        objects: vec![Object {
            former_group: None,
            place: None,
            phone: None,
            button_set: None,
            id: "li".into(),
            name: String::new(),
            kind: ObjectKind::Image {
                zoomable: false,
                adjust: None,
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                frame: None,
                crop: None,
                src: "layout.png".to_owned(),
                alt: String::new(),
                outline: None,
                shape: None,
                compression: None,
            },
            frame: Rect {
                x: 0.0,
                y: 0.0,
                w: 10.0,
                h: 10.0,
            },
            timing: Timing::default(),
            states: Vec::new(),
            initial_state: "normal".into(),
            state_transition_ms: 0,
            entrance: None,
            exit: None,
            motion_paths: Vec::new(),
            emphasis: Vec::new(),
            focus_order: None,
            decorative: false,
            description: None,
            group: None,
            panel: None,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
            opacity: 1.0,
            shadow: None,
            backdrop: None,
            glow: None,
            drag: None,
            locked: false,
            editor_hidden: false,
            placeholder: None,
            stretch: false,
        }],
        triggers: Vec::new(),
        hide_other_layers: true,
        pause_base_timeline: false,
        prevent_base_clicks: false,
        hide_base_objects: false,
        hidden_base_objects: Vec::new(),
        hide_when_timeline_ends: false,
        allow_seek: coursecraft_course::SeekMode::Auto,
        revisit: coursecraft_course::RevisitMode::Auto,
        cue_points: Vec::new(),
        groups: Vec::new(),
        presentation: coursecraft_course::LayerPresentation::Standard,
        dialog_label: None,
        dialog_description: None,
    }];
    course.feedback_layouts = Some(layouts);
    let course_json = course.to_json().expect("serialise");
    assert!(course_json.contains("\"feedback_layouts\""));
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "layout.png").then(|| Arc::from(src.as_bytes()))
    };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds");
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert!(!paths.contains(&"media/layout.png"), "{paths:?}");
    let published = files
        .iter()
        .find(|file| file.path == "course.json")
        .expect("course.json");
    let text = std::str::from_utf8(&published.bytes).expect("utf8");
    assert!(!text.contains("feedback_layouts"), "{text}");
}

#[test]
fn a_course_without_templates_publishes_the_same_course_json_bytes() {
    let course = Course::from_json(HELLO_COURSE_JSON).expect("valid course");
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let input = PackageInput {
        course: &course,
        course_json: HELLO_COURSE_JSON,
        player_files: &fake_player(),
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds");
    let published = files
        .iter()
        .find(|file| file.path == "course.json")
        .expect("course.json");
    assert_eq!(published.bytes.as_ref(), HELLO_COURSE_JSON.as_bytes());
}

#[test]
fn a_picture_shape_fill_is_packaged_as_media() {
    let mut course = minimal_course("Picture Fill Course");
    course.scenes[0].slides[0].objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "shape1".into(),
        name: "Photo shape".into(),
        kind: ObjectKind::Shape {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            shape: coursecraft_course::ShapeKind::Ellipse,
            fill: coursecraft_course::Color("#D9D9D9".into()),
            fill_style: Some(coursecraft_course::FillStyle::Picture {
                src: "texture.png".into(),
                mode: coursecraft_course::PictureFillMode::Stretch,
                tile_scale: [1.0, 1.0],
            }),
            outline: None,
            text: None,
            adjust: Vec::new(),
        },
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });

    let media = |src: &str| -> Option<Arc<[u8]>> {
        if src == "texture.png" {
            Some(Arc::from([1u8, 2, 3].as_slice()))
        } else {
            None
        }
    };
    let course_json = course.to_json().expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("picture fill packages");
    assert!(
        files.iter().any(|file| file.path == "media/texture.png"),
        "picture fill media is in the package"
    );
}

#[test]
fn a_picture_slide_background_is_packaged_as_media() {
    let mut course = minimal_course("Picture background");
    course.scenes[0].slides[0].background_fill = Some(coursecraft_course::FillStyle::Picture {
        src: "bg.png".into(),
        mode: coursecraft_course::PictureFillMode::Fill,
        tile_scale: [1.0, 1.0],
    });
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "bg.png").then(|| Arc::from([1u8, 2, 3].as_slice()))
    };
    let course_json = course.to_json().expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("picture background packages");
    assert!(
        files.iter().any(|file| file.path == "media/bg.png"),
        "picture background media is in the package"
    );
}

#[test]
fn media_used_only_on_a_bank_slide_is_packaged() {
    let mut course = minimal_course("Bank media");
    let mut bank_slide = course.scenes[0].slides[0].clone();
    bank_slide.id = "bank-slide".into();
    bank_slide.objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "bank-img".into(),
        name: "Bank image".into(),
        kind: ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            src: "bank-only.png".into(),
            alt: "Only on a bank slide".into(),
            crop: None,
            outline: None,
            shape: None,
            compression: None,
        },
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        },
        timing: Timing::default(),
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        states: Vec::<StateDef>::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });
    course.banks.push(coursecraft_course::QuestionBank {
        id: "bank1".into(),
        title: "Bank One".into(),
        slides: vec![bank_slide],
    });
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "bank-only.png").then(|| Arc::from([9u8, 8, 7].as_slice()))
    };
    let course_json = course.to_json().expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("bank media packages");
    assert!(
        files.iter().any(|file| file.path == "media/bank-only.png"),
        "media used only on a bank slide is in the package: {:?}",
        files.iter().map(|f| &f.path).collect::<Vec<_>>()
    );
}

#[test]
fn resource_files_are_packaged_and_links_are_not() {
    let mut course = minimal_course("Resources");
    course.resources = vec![
        coursecraft_course::Resource {
            id: "guide".into(),
            title: "Guide".into(),
            target: coursecraft_course::ResourceTarget::File {
                src: "guide.pdf".into(),
            },
        },
        coursecraft_course::Resource {
            id: "site".into(),
            title: "Site".into(),
            target: coursecraft_course::ResourceTarget::Url {
                url: "https://example.com".into(),
            },
        },
    ];
    let player_files = fake_player();
    let course_json = course.to_json().expect("course json");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "guide.pdf").then(|| Arc::from(b"%PDF-1.7".as_slice()))
    };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds");
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert!(paths.contains(&"media/guide.pdf"), "{paths:?}");

    let missing = |_src: &str| -> Option<Arc<[u8]>> { None };
    let input = PackageInput {
        media: &missing,
        ..input
    };
    assert_eq!(
        build_package(&input).expect_err("missing resource file must fail"),
        PublishError::MissingMedia {
            object: "guide".into(),
            src: "guide.pdf".into(),
        }
    );
}

#[test]
fn zip_package_stores_compressed_media_and_deflates_text() {
    let files = vec![
        PackageFile {
            path: "index.html".into(),
            bytes: Arc::from(vec![b'a'; 4096]),
        },
        PackageFile {
            path: "media/pic.png".into(),
            bytes: Arc::from(vec![1u8; 4096]),
        },
        PackageFile {
            path: "media/clip.mp4".into(),
            bytes: Arc::from(vec![2u8; 4096]),
        },
    ];
    let bytes = zip_package(&files).expect("zip");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes.as_slice())).expect("open");
    for (name, method) in [
        ("index.html", zip::CompressionMethod::Deflated),
        ("media/pic.png", zip::CompressionMethod::Stored),
        ("media/clip.mp4", zip::CompressionMethod::Stored),
    ] {
        assert_eq!(
            archive.by_name(name).expect("entry").compression(),
            method,
            "{name}"
        );
    }
}

#[test]
fn zip_package_to_writes_the_same_bytes_as_zip_package() {
    let files = vec![
        PackageFile {
            path: "index.html".into(),
            bytes: Arc::from(b"<html></html>".as_slice()),
        },
        PackageFile {
            path: "media/pic.png".into(),
            bytes: Arc::from(vec![5u8; 777]),
        },
    ];
    let mut out = std::io::Cursor::new(Vec::new());
    zip_package_to(&files, &mut out).expect("zip to writer");
    assert_eq!(out.into_inner(), zip_package(&files).expect("zip"));
}

#[test]
fn auto_embed_fonts_embeds_allowed_skips_restricted_and_warns_for_unembedded() {
    use coursecraft_course::FontStyle;

    struct FakeProvider;
    impl crate::PublishFontProvider for FakeProvider {
        fn lookup_font(&self, family: &str, style: FontStyle) -> crate::PublishFontLookup {
            match family {
                "OpenDisplay" => crate::PublishFontLookup::Found {
                    weight: None,
                    style,
                    bytes: b"TTF-BYTES".to_vec(),
                    extension: "ttf",
                },
                "RestrictedFont" => crate::PublishFontLookup::Restricted,
                _ => crate::PublishFontLookup::Missing,
            }
        }
    }

    let mut course = minimal_course("Font test");
    let obj: coursecraft_course::Object = serde_json::from_value(serde_json::json!({
        "id": "t1",
        "name": "T1",
        "kind": {
            "type": "text",
            "text": "Hello",
            "style": { "font": "OpenDisplay", "size": 18, "color": "#000000" },
            "runs": [
                { "text": "A", "font": "RestrictedFont" },
                { "text": "B", "font": "AbsentFont" }
            ]
        },
        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 }
    }))
    .expect("valid object");
    course.scenes[0].slides[0].objects.push(obj);

    let res = crate::auto_embed_fonts(&course, Some(&FakeProvider));
    assert_eq!(res.embedded_families, vec!["OpenDisplay".to_string()]);
    assert_eq!(res.course.fonts.len(), 1);
    assert_eq!(res.course.fonts[0].family, "OpenDisplay");
    assert_eq!(res.embedded_files.len(), 1);
    assert!(
        res.warnings
            .contains(&"Learners without RestrictedFont will see Inter.".to_string())
    );
    assert!(
        res.warnings
            .contains(&"Learners without AbsentFont will see Inter.".to_string())
    );
    assert!(
        res.warnings
            .contains(&"Font licences are your responsibility.".to_string())
    );
}

#[test]
fn published_packages_pass_strict_manifest_validation_and_include_poster_and_path_fill() {
    use coursecraft_strict_lms::{PackageStandardKind, validate_package};

    let mut course = minimal_course("Strict Publish Test");
    let video_obj: Object = serde_json::from_value(serde_json::json!({
        "id": "v1",
        "name": "Video",
        "kind": {
            "type": "video",
            "src": "media/clip.mp4",
            "poster": "media/poster.png"
        },
        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 60.0 }
    }))
    .expect("video obj");
    let path_obj: Object = serde_json::from_value(serde_json::json!({
        "id": "p1",
        "name": "Path",
        "kind": {
            "type": "path",
            "points": [
                { "x": 0.0, "y": 0.0 },
                { "x": 50.0, "y": 0.0 },
                { "x": 50.0, "y": 50.0 }
            ],
            "closed": true,
            "outline": { "color": "#000000", "width": 1.0 },
            "fill_style": { "type": "picture", "src": "media/tile.png" }
        },
        "frame": { "x": 0.0, "y": 0.0, "w": 50.0, "h": 50.0 }
    }))
    .expect("path obj");
    course.scenes[0].slides[0].objects.push(video_obj);
    course.scenes[0].slides[0].objects.push(path_obj);

    let media = |src: &str| -> Option<Arc<[u8]>> {
        match src {
            "media/clip.mp4" => Some(Arc::from(b"MP4".as_slice())),
            "media/poster.png" => Some(Arc::from(b"PNG-POSTER".as_slice())),
            "media/tile.png" => Some(Arc::from(b"PNG-TILE".as_slice())),
            _ => None,
        }
    };
    let course_json = serde_json::to_string(&course).expect("serialize course");
    let player_files = fake_player();
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let standards = [
        (
            PackageStandard::Scorm(Standard::Scorm12),
            PackageStandardKind::Scorm12,
        ),
        (
            PackageStandard::Scorm(Standard::Scorm2004),
            PackageStandardKind::Scorm2004,
        ),
        (
            PackageStandard::Xapi(Flavor::Cmi5),
            PackageStandardKind::Cmi5,
        ),
        (
            PackageStandard::Xapi(Flavor::Xapi),
            PackageStandardKind::Xapi,
        ),
        (PackageStandard::Lti, PackageStandardKind::Lti),
        (PackageStandard::Web, PackageStandardKind::Web),
    ];

    for (std, kind) in standards {
        let files = build_package_standard(&input, std).expect("package builds");
        assert!(
            files.iter().any(|f| f.path.ends_with("poster.png")),
            "{std:?} missing poster.png"
        );
        assert!(
            files.iter().any(|f| f.path.ends_with("tile.png")),
            "{std:?} missing tile.png"
        );
        let refs: Vec<(&str, &[u8])> = files
            .iter()
            .map(|f| (f.path.as_str(), f.bytes.as_ref()))
            .collect();
        let violations = validate_package(kind, &refs);
        assert!(
            violations.is_empty(),
            "{std:?} manifest violations: {violations:?}"
        );
    }
}

#[test]
fn publish_bundles_state_src_and_state_fill_style_picture_media() {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("valid course");
    let img_obj: coursecraft_course::Object = serde_json::from_value(serde_json::json!({
        "id": "img-state",
        "name": "Image State",
        "kind": { "type": "image", "src": "base.png", "alt": "Base" },
        "frame": { "x": 0.0, "y": 0.0, "w": 50.0, "h": 50.0 },
        "states": [{
            "name": "hover",
            "src": "hover-only.png"
        }]
    }))
    .expect("img obj");
    let shp_obj: coursecraft_course::Object = serde_json::from_value(serde_json::json!({
        "id": "shp-state",
        "name": "Shape State",
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
        "frame": { "x": 60.0, "y": 0.0, "w": 50.0, "h": 50.0 },
        "states": [{
            "name": "hover",
            "fill_style": { "type": "picture", "src": "state-fill-only.png" }
        }]
    }))
    .expect("shp obj");
    course.scenes[0].slides[0].objects.push(img_obj);
    course.scenes[0].slides[0].objects.push(shp_obj);

    let media = |src: &str| -> Option<Arc<[u8]>> {
        match src {
            "base.png" => Some(Arc::from(b"BASE".as_slice())),
            "hover-only.png" => Some(Arc::from(b"HOVER".as_slice())),
            "state-fill-only.png" => Some(Arc::from(b"FILL".as_slice())),
            _ => None,
        }
    };
    let course_json = serde_json::to_string(&course).expect("serialize");
    let player_files = fake_player();
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package_standard(&input, PackageStandard::Web).expect("publish");
    assert!(files.iter().any(|f| f.path == "media/hover-only.png"));
    assert!(files.iter().any(|f| f.path == "media/state-fill-only.png"));
    let refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|f| (f.path.as_str(), f.bytes.as_ref()))
        .collect();
    let violations = coursecraft_strict_lms::validate_package(
        coursecraft_strict_lms::PackageStandardKind::Web,
        &refs,
    );
    assert!(violations.is_empty(), "violations: {violations:?}");
}

#[test]
fn publish_rejects_missing_or_unsafe_state_fill_style_media() {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("valid course");
    let shp_obj: coursecraft_course::Object = serde_json::from_value(serde_json::json!({
        "id": "shp-missing",
        "name": "Shape Missing",
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
        "frame": { "x": 60.0, "y": 0.0, "w": 50.0, "h": 50.0 },
        "states": [{
            "name": "hover",
            "fill_style": { "type": "picture", "src": "missing-state.png" }
        }]
    }))
    .expect("shp obj");
    course.scenes[0].slides[0].objects.push(shp_obj);

    let media = |_: &str| -> Option<Arc<[u8]>> { None };
    let course_json = serde_json::to_string(&course).expect("serialize");
    let player_files = fake_player();
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let err = build_package_standard(&input, PackageStandard::Web).expect_err("missing media");
    assert!(
        matches!(
            &err,
            PublishError::MissingMedia { object, src }
                if object == "shp-missing" && src == "missing-state.png"
        ),
        "expected MissingMedia, got {err:?}"
    );

    // Unsafe path
    course.scenes[0].slides[0]
        .objects
        .last_mut()
        .expect("obj")
        .states[0]
        .fill_style = Some(coursecraft_course::FillStyle::Picture {
        src: "../secret.png".into(),
        mode: Default::default(),
        tile_scale: [1.0, 1.0],
    });
    let course_json = serde_json::to_string(&course).expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let err = build_package_standard(&input, PackageStandard::Web).expect_err("unsafe path");
    assert!(
        matches!(err, PublishError::UnsafePath { .. }),
        "expected UnsafePath, got {err:?}"
    );
}

#[test]
fn fonts_used_only_in_feedback_layouts_are_not_collected() {
    let mut course = Course::from_json(HELLO_COURSE_JSON).expect("valid course");
    // A layouts slide holding one text object in Georgia (and nothing else
    // non-bundled): reuse a scene slide as its shell.
    let mut layouts = course.scenes[0].slides[0].clone();
    layouts.id = coursecraft_course::FEEDBACK_LAYOUTS_ID.to_owned();
    layouts.objects.clear();
    layouts.question = None;
    let source = layouts
        .layers
        .iter()
        .flat_map(|l| l.objects.iter())
        .find(|o| matches!(o.kind, ObjectKind::Text { .. }))
        .cloned()
        .expect("a text object to reuse");
    let mut layer = layouts.layers.first().expect("a layer to reuse").clone();
    layer.id = "correct".to_owned();
    layer.name = "Correct".to_owned();
    let mut text_object = source;
    if let ObjectKind::Text { style, .. } = &mut text_object.kind {
        style.font = "Georgia".to_owned();
    }
    layer.objects = vec![text_object];
    layouts.layers = vec![layer];
    course.feedback_layouts = Some(layouts);

    let weights = collect_used_font_weights(&course);
    assert!(
        !weights.iter().any(|(family, _, _)| family == "Georgia"),
        "a font used only in authoring-only feedback layouts is not published: {weights:?}"
    );
    let res = auto_embed_fonts(&course, None);
    assert!(
        !res.warnings.iter().any(|w| w.contains("Georgia")),
        "no spurious missing-font warning: {:?}",
        res.warnings
    );
}

#[test]
fn collect_used_font_faces_includes_fonts_used_only_in_state_text_style_and_runs() {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("valid course");
    let obj: coursecraft_course::Object = serde_json::from_value(serde_json::json!({
        "id": "btn-font",
        "name": "Button Font",
        "kind": { "type": "button", "label": "Next" },
        "frame": { "x": 0.0, "y": 0.0, "w": 120.0, "h": 40.0 },
        "states": [{
            "name": "hover",
            "text_style": { "font": "Lora", "size": 16.0, "color": "#111111", "bold": true },
            "runs": [
                { "text": "A", "font": "JetBrains Mono", "italic": true }
            ]
        }]
    }))
    .expect("btn obj");
    course.scenes[0].slides[0].objects.push(obj);

    let faces = collect_used_font_faces(&course);
    assert!(
        faces.contains(&("Lora".to_string(), coursecraft_course::FontStyle::Bold)),
        "expected Lora Bold in {faces:?}"
    );
    assert!(
        faces.contains(&(
            "JetBrains Mono".to_string(),
            coursecraft_course::FontStyle::BoldItalic
        )),
        "expected JetBrains Mono BoldItalic in {faces:?}"
    );
}

#[test]
fn publish_bundles_state_extra_image_shape_and_path_media() {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("valid course");
    let obj: coursecraft_course::Object = serde_json::from_value(serde_json::json!({
        "id": "btn-extra-media",
        "name": "Button Extra Media",
        "kind": { "type": "button", "label": "Next" },
        "frame": { "x": 0.0, "y": 0.0, "w": 120.0, "h": 40.0 },
        "states": [{
            "name": "hover",
            "extras": [
                {
                    "id": "ex-img",
                    "kind": { "type": "image", "src": "ex-img.png" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 20.0, "h": 20.0 }
                },
                {
                    "id": "ex-shp",
                    "kind": {
                        "type": "shape",
                        "shape": "rectangle",
                        "fill": "#112233",
                        "fill_style": { "type": "picture", "src": "ex-shp.png" }
                    },
                    "frame": { "x": 0.0, "y": 0.0, "w": 20.0, "h": 20.0 }
                },
                {
                    "id": "ex-path",
                    "kind": {
                        "type": "path",
                        "points": [{ "x": 0.0, "y": 0.0 }, { "x": 1.0, "y": 0.0 }, { "x": 1.0, "y": 1.0 }],
                        "closed": true,
                        "outline": { "color": "#000000", "width": 1.0 },
                        "fill_style": { "type": "picture", "src": "ex-path.png" }
                    },
                    "frame": { "x": 0.0, "y": 0.0, "w": 20.0, "h": 20.0 }
                }
            ]
        }]
    }))
    .expect("btn obj");
    course.scenes[0].slides[0].objects.push(obj);

    let media = |src: &str| -> Option<Arc<[u8]>> {
        if matches!(src, "ex-img.png" | "ex-shp.png" | "ex-path.png") {
            Some(Arc::from([1u8, 2, 3, 4].as_slice()))
        } else {
            None
        }
    };
    let course_json = serde_json::to_string(&course).expect("serialize");
    let player_files = fake_player();
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package_standard(&input, PackageStandard::Web).expect("build package");
    for expected in ["media/ex-img.png", "media/ex-shp.png", "media/ex-path.png"] {
        assert!(
            files.iter().any(|f| f.path == expected),
            "missing {expected} in published package"
        );
    }
    let refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|f| (f.path.as_str(), f.bytes.as_ref()))
        .collect();
    let violations = coursecraft_strict_lms::validate_package(
        coursecraft_strict_lms::PackageStandardKind::Web,
        &refs,
    );
    assert!(violations.is_empty(), "violations: {violations:?}");
}

#[test]
fn publish_rejects_missing_or_unsafe_state_extra_media() {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("valid course");
    let obj: coursecraft_course::Object = serde_json::from_value(serde_json::json!({
        "id": "btn-missing-extra",
        "name": "Button Missing Extra",
        "kind": { "type": "button", "label": "Next" },
        "frame": { "x": 0.0, "y": 0.0, "w": 120.0, "h": 40.0 },
        "states": [{
            "name": "hover",
            "extras": [{
                "id": "ex-img",
                "kind": { "type": "image", "src": "missing-extra.png" },
                "frame": { "x": 0.0, "y": 0.0, "w": 20.0, "h": 20.0 }
            }]
        }]
    }))
    .expect("btn obj");
    course.scenes[0].slides[0].objects.push(obj);

    let media = |_: &str| -> Option<Arc<[u8]>> { None };
    let course_json = serde_json::to_string(&course).expect("serialize");
    let player_files = fake_player();
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let err = build_package_standard(&input, PackageStandard::Web).expect_err("missing media");
    assert!(
        matches!(
            &err,
            PublishError::MissingMedia { object, src }
                if object == "btn-missing-extra" && src == "missing-extra.png"
        ),
        "expected MissingMedia, got {err:?}"
    );

    course.scenes[0].slides[0]
        .objects
        .last_mut()
        .expect("obj")
        .states[0]
        .extras[0]
        .kind = coursecraft_course::StateExtraKind::Image {
        src: "../secret.png".into(),
        alt: String::new(),
        crop: None,
        outline: None,
        shape: None,
    };
    let course_json = serde_json::to_string(&course).expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let err = build_package_standard(&input, PackageStandard::Web).expect_err("unsafe path");
    assert!(
        matches!(err, PublishError::UnsafePath { .. }),
        "expected UnsafePath, got {err:?}"
    );
}

#[test]
fn collect_used_font_faces_includes_fonts_used_only_in_state_extra_text() {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("valid course");
    let obj: coursecraft_course::Object = serde_json::from_value(serde_json::json!({
        "id": "btn-extra-font",
        "name": "Button Extra Font",
        "kind": { "type": "button", "label": "Next" },
        "frame": { "x": 0.0, "y": 0.0, "w": 120.0, "h": 40.0 },
        "states": [{
            "name": "hover",
            "extras": [
                {
                    "id": "ex-txt",
                    "kind": {
                        "type": "text",
                        "text": "Hi",
                        "style": { "font": "Merriweather", "size": 14.0, "color": "#111111", "bold": true },
                        "runs": [{ "text": "Hi", "font": "IBM Plex Mono", "italic": true }]
                    },
                    "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 20.0 }
                },
                {
                    "id": "ex-shp",
                    "kind": {
                        "type": "shape",
                        "shape": "rectangle",
                        "fill": "#112233",
                        "text": {
                            "text": "Yo",
                            "style": { "font": "Rubik", "size": 14.0, "color": "#111111" }
                        }
                    },
                    "frame": { "x": 0.0, "y": 24.0, "w": 40.0, "h": 20.0 }
                }
            ]
        }]
    }))
    .expect("btn obj");
    course.scenes[0].slides[0].objects.push(obj);

    let faces = collect_used_font_faces(&course);
    assert!(
        faces.contains(&(
            "Merriweather".to_string(),
            coursecraft_course::FontStyle::Bold
        )),
        "expected Merriweather Bold in {faces:?}"
    );
    assert!(
        faces.contains(&(
            "IBM Plex Mono".to_string(),
            coursecraft_course::FontStyle::BoldItalic
        )),
        "expected IBM Plex Mono BoldItalic in {faces:?}"
    );
    assert!(
        faces.contains(&("Rubik".to_string(), coursecraft_course::FontStyle::Regular)),
        "expected Rubik Regular in {faces:?}"
    );
}

#[test]
fn m31_12_empty_state_src_builds_and_zips_with_base_image() {
    let mut course = minimal_course("Empty state src");
    course.scenes[0].slides[0].objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "img1".into(),
        name: "Photo".into(),
        kind: ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            crop: None,
            src: "photo.png".into(),
            alt: "Photo".into(),
            outline: None,
            shape: None,
            compression: None,
        },
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        },
        timing: Timing::default(),
        states: vec![StateDef {
            name: "hover".into(),
            fill: None,
            text: None,
            src: Some(String::new()),
            ..Default::default()
        }],
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });
    assert!(
        course.is_playable(),
        "course with empty state.src must be playable"
    );

    let player_files = fake_player();
    let course_json = course.to_json().expect("course json");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        (src == "photo.png").then(|| Arc::from(b"png bytes".as_slice()))
    };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds with empty state.src");
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert!(
        paths.contains(&"media/photo.png"),
        "base image missing from {paths:?}"
    );
    let zip_bytes = zip_package(&files).expect("zip builds cleanly");
    assert!(!zip_bytes.is_empty(), "zip output must be non-empty");
}

#[test]
fn m31_20_package_zipper_matches_zip_package_across_chunk_sizes() {
    // Mix of deflated text/wasm, precompressed media, and empty files, > 1 MiB total.
    let mut big_wasm = Vec::with_capacity(600 * 1024);
    for i in 0..(600 * 1024 / 4) {
        big_wasm.extend_from_slice(&(i as u32).to_le_bytes());
    }
    let mut big_png = Vec::with_capacity(700 * 1024);
    for i in 0..(700 * 1024) {
        big_png.push((i % 251) as u8);
    }
    let files = vec![
        PackageFile {
            path: "course.json".to_string(),
            bytes: Arc::from(br#"{"title":"Chunked"}"#.repeat(200)),
        },
        PackageFile {
            path: "coursecraft_player_bg.wasm".to_string(),
            bytes: Arc::from(big_wasm),
        },
        PackageFile {
            path: "empty.txt".to_string(),
            bytes: Arc::from(Vec::<u8>::new()),
        },
        PackageFile {
            path: "index.html".to_string(),
            bytes: Arc::from(b"<!doctype html><html></html>".as_slice()),
        },
        PackageFile {
            path: "media/photo.png".to_string(),
            bytes: Arc::from(big_png),
        },
    ];
    let expected = zip_package(&files).expect("reference zip_package");
    let expected_total: u64 = files.iter().map(|f| f.bytes.len() as u64).sum();

    for chunk_size in [1024_usize, 64 * 1024, 256 * 1024] {
        let mut zipper = PackageZipper::new(files.clone());
        let mut steps = 0usize;
        let mut prev_done = 0u64;
        let result = loop {
            steps += 1;
            match zipper.step(chunk_size).expect("step") {
                ZipStep::InProgress {
                    bytes_done,
                    bytes_total,
                } => {
                    assert_eq!(bytes_total, expected_total);
                    assert!(bytes_done >= prev_done, "progress must be monotonic");
                    assert!(bytes_done <= bytes_total);
                    prev_done = bytes_done;
                }
                ZipStep::Done(bytes) => break bytes,
            }
        };
        assert!(
            steps > 1,
            "multi-MB payload at chunk_size={chunk_size} must take > 1 step"
        );
        assert_eq!(
            result, expected,
            "PackageZipper output must be byte-identical to zip_package at chunk_size={chunk_size}"
        );
    }

    // Empty package edge case.
    let empty_expected = zip_package(&[]).expect("empty zip");
    let mut empty_zipper = PackageZipper::new(Vec::new());
    match empty_zipper.step(256 * 1024).expect("empty step") {
        ZipStep::Done(bytes) => assert_eq!(bytes, empty_expected),
        ZipStep::InProgress { .. } => panic!("empty package must finish in one step"),
    }
}

/// R2-03 (strengthened G-04): `build_package_standard_with_folders` shares
/// `Arc<[u8]>` buffers with zero copies (`Arc::ptr_eq`) for course media,
/// web-folder files, and `player_files`, emits compact `course.json` without
/// pretty-print newlines (including when stripping templates), and zips
/// identically through `zip_package` and `zip_package_to`.
#[test]
fn r2_03_zero_copy_publish_shares_media_web_and_player_arcs() {
    let mut course = minimal_course("Zero Copy Shared");
    course.scenes[0].slides[0].objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "img1".into(),
        name: "Hero".into(),
        kind: ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            crop: None,
            src: "hero.png".into(),
            alt: "Hero image".into(),
            outline: None,
            shape: None,
            compression: None,
        },
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 200.0,
            h: 120.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });
    course.scenes[0].slides[0]
        .objects
        .push(web_object("web1", "web/widget", "index.html"));

    // Add a template so template-stripping also exercises compact re-serialization.
    let mut template = course.scenes[0].slides[0].clone();
    template.id = "tpl1".into();
    template.title = "Template".into();
    template.objects.clear();
    course.templates.push(template);

    let hero_arc: Arc<[u8]> = Arc::from(vec![0x89, b'P', b'N', b'G', 1, 2, 3, 4]);
    let web_index_arc: Arc<[u8]> = Arc::from(b"<!doctype html><html>widget</html>".to_vec());

    let compact_json = course.to_json_compact().expect("compact json");
    assert!(
        !compact_json.contains('\n'),
        "Course::to_json_compact must not emit newlines"
    );

    let player_files = fake_player();
    let resolve_media =
        |src: &str| -> Option<Arc<[u8]>> { (src == "hero.png").then(|| Arc::clone(&hero_arc)) };
    let resolve_folder = |folder: &str| -> Option<Vec<(String, Arc<[u8]>)>> {
        (folder == "web/widget")
            .then(|| vec![("web/widget/index.html".into(), Arc::clone(&web_index_arc))])
    };

    let input = PackageInput {
        course: &course,
        course_json: &compact_json,
        player_files: &player_files,
        media: &resolve_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package_standard_with_folders(
        &input,
        PackageStandard::Scorm(Standard::Scorm12),
        &resolve_folder,
    )
    .expect("build_package_standard_with_folders succeeds");

    // Zero-copy guarantee: output Arcs point to the exact same allocation as input Arcs.
    let packaged_hero = files
        .iter()
        .find(|f| f.path == "media/hero.png")
        .expect("media/hero.png present");
    assert!(
        Arc::ptr_eq(&packaged_hero.bytes, &hero_arc),
        "media/hero.png must share the input Arc without copying"
    );

    let packaged_web = files
        .iter()
        .find(|f| f.path == "media/web/widget/index.html")
        .expect("web folder entry present");
    assert!(
        Arc::ptr_eq(&packaged_web.bytes, &web_index_arc),
        "web folder file must share the input Arc without copying"
    );

    // M89: index.html is the one player file publish rewrites (it gains the standard
    // meta tag); every other player file still shares the input allocation.
    for player_path in ["app.js", "app_bg.wasm"] {
        let input_player = player_files
            .iter()
            .find(|f| f.path == player_path)
            .expect("input player file present");
        let packaged_player = files
            .iter()
            .find(|f| f.path == player_path)
            .expect("packaged player file present");
        assert!(
            Arc::ptr_eq(&packaged_player.bytes, &input_player.bytes),
            "player file {player_path} must share the input Arc without copying"
        );
    }

    // Published course.json is compact (no pretty-print newlines) and round-trips.
    let packaged_course = files
        .iter()
        .find(|f| f.path == "course.json")
        .expect("course.json present");
    let published_json = std::str::from_utf8(&packaged_course.bytes).expect("utf8 course.json");
    assert!(
        !published_json.contains('\n'),
        "published course.json must be compact without pretty-print newlines"
    );
    let round_tripped = Course::from_json(published_json).expect("round-trip course.json");
    let mut expected_course = course.clone();
    expected_course.templates.clear();
    assert_eq!(round_tripped, expected_course);

    // zip_package and zip_package_to match byte-for-byte (including against freshly copied buffers).
    let copied_files: Vec<PackageFile> = files
        .iter()
        .map(|f| PackageFile {
            path: f.path.clone(),
            bytes: Arc::from(f.bytes.to_vec()),
        })
        .collect();
    let expected_zip = zip_package(&copied_files).expect("zip_package copied");
    let shared_zip = zip_package(&files).expect("zip_package shared");
    assert_eq!(shared_zip, expected_zip);

    let mut streamed = std::io::Cursor::new(Vec::new());
    zip_package_to(&files, &mut streamed).expect("zip_package_to");
    assert_eq!(streamed.into_inner(), expected_zip);
}

#[test]
fn r1_02_publish_media_walker_golden_and_errors() {
    let json = r##"{
        "schema_version": 1,
        "id": "r1-02-publish",
        "title": "R1-02 Publish Media",
        "slide_size": { "w": 1280, "h": 720 },
        "fonts": [
            { "family": "Lato", "style": "regular", "src": "fonts/lato.ttf" }
        ],
        "background_audio": { "src": "bgm.mp3" },
        "player": { "logo": "logo.png" },
        "resources": [
            { "id": "res-file", "title": "Guide", "target": { "kind": "file", "src": "handout.pdf" } },
            { "id": "res-url", "title": "Site", "target": { "kind": "url", "url": "https://example.com" } }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "master": "m1",
                "objects": [
                    {
                        "id": "obj-img",
                        "name": "Hero",
                        "kind": { "type": "image", "src": "hero.png", "alt": "" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                    },
                    {
                        "id": "obj-lot",
                        "name": "Anim",
                        "kind": { "type": "lottie", "src": "anim.json" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                    },
                    {
                        "id": "obj-aud",
                        "name": "Voice",
                        "kind": { "type": "audio", "src": "voice.mp3", "captions": "voice.vtt" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
                    },
                    {
                        "id": "obj-vid",
                        "name": "Clip",
                        "kind": {
                            "type": "video",
                            "src": "clip.mp4",
                            "captions": "clip.vtt",
                            "poster": "clip-poster.png"
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                    },
                    {
                        "id": "obj-vid-empty-poster",
                        "name": "ClipEmptyPoster",
                        "kind": {
                            "type": "video",
                            "src": "clip2.mp4",
                            "poster": ""
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                    },
                    {
                        "id": "obj-shp",
                        "name": "ShapePic",
                        "kind": {
                            "type": "shape",
                            "shape": "rectangle",
                            "fill": "#ffffff",
                            "fill_style": { "type": "picture", "src": "shape-fill.png" }
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                    },
                    {
                        "id": "obj-shp-empty",
                        "name": "ShapeEmptyPic",
                        "kind": {
                            "type": "shape",
                            "shape": "rectangle",
                            "fill": "#ffffff",
                            "fill_style": { "type": "picture", "src": "" }
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                    },
                    {
                        "id": "obj-btn",
                        "name": "BtnPic",
                        "kind": {
                            "type": "button",
                            "label": "Go",
                            "fill_style": { "type": "picture", "src": "btn-fill.png" }
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 120.0, "h": 44.0 }
                    },
                    {
                        "id": "obj-path",
                        "name": "PathPic",
                        "kind": {
                            "type": "path",
                            "points": [
                                { "x": 0.0, "y": 0.0 },
                                { "x": 1.0, "y": 0.0 },
                                { "x": 0.5, "y": 1.0 }
                            ],
                            "closed": true,
                            "fill": "#ffffff",
                            "fill_style": { "type": "picture", "src": "path-fill.png" },
                            "outline": { "color": "#000000", "width": 1.0 }
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                    },
                    {
                        "id": "obj-web",
                        "name": "DemoWeb",
                        "kind": {
                            "type": "web",
                            "source": { "type": "folder", "path": "web/demo", "entry": "index.html" }
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 300.0 }
                    },
                    {
                        "id": "obj-st",
                        "name": "Stateful",
                        "kind": { "type": "image", "src": "base-state.png", "alt": "" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 },
                        "states": [
                            {
                                "name": "hover",
                                "src": "state-img.png",
                                "fill_style": { "type": "picture", "src": "state-fill.png" },
                                "extras": [
                                    {
                                        "id": "ex-img",
                                        "kind": { "type": "image", "src": "extra-img.png" },
                                        "frame": { "x": 0.0, "y": 0.0, "w": 24.0, "h": 24.0 }
                                    },
                                    {
                                        "id": "ex-shp",
                                        "kind": {
                                            "type": "shape",
                                            "shape": "ellipse",
                                            "fill": "#ffffff",
                                            "fill_style": { "type": "picture", "src": "extra-shape-fill.png" }
                                        },
                                        "frame": { "x": 0.0, "y": 0.0, "w": 24.0, "h": 24.0 }
                                    },
                                    {
                                        "id": "ex-path",
                                        "kind": {
                                            "type": "path",
                                            "points": [
                                                { "x": 0.0, "y": 0.0 },
                                                { "x": 1.0, "y": 0.0 },
                                                { "x": 0.5, "y": 1.0 }
                                            ],
                                            "closed": true,
                                            "fill": "#ffffff",
                                            "fill_style": { "type": "picture", "src": "extra-path-fill.png" },
                                            "outline": { "color": "#000000", "width": 1.0 }
                                        },
                                        "frame": { "x": 0.0, "y": 0.0, "w": 24.0, "h": 24.0 }
                                    },
                                    {
                                        "id": "ex-txt",
                                        "kind": { "type": "text", "text": "Plain" },
                                        "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 20.0 }
                                    }
                                ]
                            },
                            {
                                "name": "empty_optional",
                                "src": "",
                                "fill_style": { "type": "picture", "src": "" },
                                "extras": [{
                                    "id": "ex-empty-img",
                                    "kind": { "type": "image", "src": "" },
                                    "frame": { "x": 0.0, "y": 0.0, "w": 24.0, "h": 24.0 }
                                }]
                            }
                        ]
                    }
                ],
                "layers": [{
                    "id": "l1",
                    "name": "Layer 1",
                    "objects": [{
                        "id": "l-img",
                        "name": "LayerPic",
                        "kind": { "type": "image", "src": "layer-pic.png", "alt": "" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 60.0, "h": 60.0 }
                    }]
                }]
            }]
        }],
        "masters": [{
            "id": "m1",
            "title": "Master 1",
            "duration_ms": 5000,
            "objects": [{
                "id": "m-img",
                "name": "MasterBg",
                "kind": { "type": "image", "src": "master-base.png", "alt": "" },
                "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
            }],
            "layers": [{
                "id": "ml1",
                "name": "Master Layer",
                "objects": [{
                    "id": "ml-img",
                    "name": "MasterLayerIgnored",
                    "kind": { "type": "image", "src": "master-layer-ignored.png", "alt": "" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
                }]
            }]
        }],
        "templates": [{
            "id": "t1",
            "title": "Template 1",
            "duration_ms": 5000,
            "objects": [{
                "id": "t-img",
                "name": "TemplateIgnored",
                "kind": { "type": "image", "src": "tpl-missing.png", "alt": "" },
                "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
            }]
        }],
        "banks": [{
            "id": "b1",
            "title": "Bank 1",
            "slides": [{
                "id": "bs1",
                "title": "Bank Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "b-img",
                    "name": "BankPic",
                    "kind": { "type": "image", "src": "bank-base.png", "alt": "" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                }],
                "layers": [{
                    "id": "bl1",
                    "name": "Bank Layer",
                    "objects": [{
                        "id": "bl-img",
                        "name": "BankLayerPic",
                        "kind": { "type": "image", "src": "bank-layer.png", "alt": "" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 50.0, "h": 50.0 }
                    }]
                }]
            }]
        }]
    }"##;
    let course = Course::from_json(json).expect("valid R1-02 course");
    let course_json = course.to_json_compact().expect("compact json");
    let player_files = fake_player();

    let all_media: std::collections::HashMap<&str, Arc<[u8]>> = [
        ("fonts/lato.ttf", Arc::from(b"font-bytes".as_slice())),
        ("bgm.mp3", Arc::from(b"bgm-bytes".as_slice())),
        ("logo.png", Arc::from(b"logo-bytes".as_slice())),
        ("handout.pdf", Arc::from(b"pdf-bytes".as_slice())),
        ("hero.png", Arc::from(b"hero-bytes".as_slice())),
        ("anim.json", Arc::from(b"{}".as_slice())),
        ("voice.mp3", Arc::from(b"voice-bytes".as_slice())),
        ("voice.vtt", Arc::from(b"WEBVTT".as_slice())),
        ("clip.mp4", Arc::from(b"clip-bytes".as_slice())),
        ("clip.vtt", Arc::from(b"WEBVTT clip".as_slice())),
        ("clip-poster.png", Arc::from(b"poster-bytes".as_slice())),
        ("clip2.mp4", Arc::from(b"clip2-bytes".as_slice())),
        ("shape-fill.png", Arc::from(b"shape-bytes".as_slice())),
        ("btn-fill.png", Arc::from(b"btn-bytes".as_slice())),
        ("path-fill.png", Arc::from(b"path-bytes".as_slice())),
        ("base-state.png", Arc::from(b"base-state-bytes".as_slice())),
        ("state-img.png", Arc::from(b"state-img-bytes".as_slice())),
        ("state-fill.png", Arc::from(b"state-fill-bytes".as_slice())),
        ("extra-img.png", Arc::from(b"extra-img-bytes".as_slice())),
        (
            "extra-shape-fill.png",
            Arc::from(b"extra-shape-bytes".as_slice()),
        ),
        (
            "extra-path-fill.png",
            Arc::from(b"extra-path-bytes".as_slice()),
        ),
        ("layer-pic.png", Arc::from(b"layer-bytes".as_slice())),
        ("master-base.png", Arc::from(b"master-bytes".as_slice())),
        ("bank-base.png", Arc::from(b"bank-base-bytes".as_slice())),
        ("bank-layer.png", Arc::from(b"bank-layer-bytes".as_slice())),
    ]
    .into_iter()
    .collect();

    let resolve_media = |src: &str| -> Option<Arc<[u8]>> { all_media.get(src).cloned() };
    let resolve_folder = |folder: &str| -> Option<Vec<(String, Arc<[u8]>)>> {
        (folder == "web/demo").then(|| {
            vec![
                (
                    "web/demo/index.html".into(),
                    Arc::from(b"<h1>Demo</h1>".as_slice()),
                ),
                (
                    "web/demo/app.js".into(),
                    Arc::from(b"console.log(1);".as_slice()),
                ),
            ]
        })
    };

    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &resolve_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files1 = build_package_standard_with_folders(
        &input,
        PackageStandard::Scorm(Standard::Scorm12),
        &resolve_folder,
    )
    .expect("publish succeeds with all media present");
    let files2 = build_package_standard_with_folders(
        &input,
        PackageStandard::Scorm(Standard::Scorm12),
        &resolve_folder,
    )
    .expect("second publish succeeds");

    let zip1 = zip_package(&files1).expect("zip1");
    let zip2 = zip_package(&files2).expect("zip2");
    assert_eq!(zip1, zip2, "published zip must be deterministic");

    let media_paths: Vec<&str> = files1
        .iter()
        .map(|f| f.path.as_str())
        .filter(|p| p.starts_with("media/"))
        .collect();
    assert_eq!(
        media_paths,
        vec![
            "media/anim.json",
            "media/bank-base.png",
            "media/bank-layer.png",
            "media/base-state.png",
            "media/bgm.mp3",
            "media/btn-fill.png",
            "media/clip-poster.png",
            "media/clip.mp4",
            "media/clip.vtt",
            "media/clip2.mp4",
            "media/extra-img.png",
            "media/extra-path-fill.png",
            "media/extra-shape-fill.png",
            "media/fonts/lato.ttf",
            "media/handout.pdf",
            "media/hero.png",
            "media/layer-pic.png",
            "media/logo.png",
            "media/master-base.png",
            "media/path-fill.png",
            "media/shape-fill.png",
            "media/state-fill.png",
            "media/state-img.png",
            "media/voice.mp3",
            "media/voice.vtt",
            "media/web/demo/app.js",
            "media/web/demo/index.html",
        ]
    );

    // Error-selection parity: empty primary src on every required slot triggers UnsafePath
    // with the exact expected object id.
    let run_expect_unsafe = |mutated: &Course, expected_object: &str| {
        let json_str = mutated.to_json_compact().expect("json");
        let inp = PackageInput {
            course: mutated,
            course_json: &json_str,
            player_files: &player_files,
            media: &|_| Some(Arc::from([1u8].as_slice())),
            transcoder: None,
            progress: None,
            cancel: None,
        };
        let err = build_package(&inp).expect_err("empty primary src must fail");
        assert_eq!(
            err,
            PublishError::UnsafePath {
                object: expected_object.to_string(),
                src: String::new(),
            },
            "mismatch for {expected_object}"
        );
    };

    let mut base_empty = minimal_course("Empty checks");
    let make_obj = |id: &str, kind: ObjectKind| Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: id.into(),
        name: id.into(),
        kind,
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
        },
        timing: Timing::default(),
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    };

    {
        let mut c = base_empty.clone();
        c.scenes[0].slides[0].objects.push(make_obj(
            "img-empty",
            ObjectKind::Image {
                zoomable: false,
                adjust: None,
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                frame: None,
                src: String::new(),
                alt: String::new(),
                crop: None,
                outline: None,
                shape: None,
                compression: None,
            },
        ));
        run_expect_unsafe(&c, "img-empty");
    }
    {
        let mut c = base_empty.clone();
        c.scenes[0].slides[0].objects.push(make_obj(
            "lot-empty",
            ObjectKind::Lottie {
                src: String::new(),
                loop_playback: true,
                autoplay: true,
                speed: 1.0,
            },
        ));
        run_expect_unsafe(&c, "lot-empty");
    }
    {
        let mut c = base_empty.clone();
        c.scenes[0].slides[0].objects.push(make_obj(
            "aud-empty",
            ObjectKind::Audio {
                src: String::new(),
                autoplay: false,
                captions: None,
                volume: 1.0,
                trim: None,
                cuts: Vec::new(),
                splits: Vec::new(),
                compression: None,
                fade_in_ms: 0,
                fade_out_ms: 0,
                loop_playback: false,
                rate: 1.0,
                caption_tracks: Vec::new(),
                narration: None,
            },
        ));
        run_expect_unsafe(&c, "aud-empty");
    }
    {
        let mut c = base_empty.clone();
        c.scenes[0].slides[0].objects.push(make_obj(
            "aud-cap-empty",
            ObjectKind::Audio {
                src: "ok.mp3".into(),
                autoplay: false,
                captions: Some(String::new()),
                volume: 1.0,
                trim: None,
                cuts: Vec::new(),
                splits: Vec::new(),
                compression: None,
                fade_in_ms: 0,
                fade_out_ms: 0,
                loop_playback: false,
                rate: 1.0,
                caption_tracks: Vec::new(),
                narration: None,
            },
        ));
        run_expect_unsafe(&c, "aud-cap-empty");
    }
    {
        let mut c = base_empty.clone();
        c.scenes[0].slides[0].objects.push(make_obj(
            "vid-empty",
            ObjectKind::Video {
                src: String::new(),
                autoplay: false,
                captions: None,
                volume: 1.0,
                trim: None,
                cuts: Vec::new(),
                splits: Vec::new(),
                cues: Vec::new(),
                poster: None,
                compression: None,
                new_window: false,
                fade_in_ms: 0,
                fade_out_ms: 0,
                controls: VideoControls::None,
                rate: 1.0,
                loop_playback: false,
                caption_tracks: Vec::new(),
            },
        ));
        run_expect_unsafe(&c, "vid-empty");
    }
    {
        let mut c = base_empty.clone();
        c.scenes[0].slides[0].objects.push(make_obj(
            "vid-cap-empty",
            ObjectKind::Video {
                src: "ok.mp4".into(),
                autoplay: false,
                captions: Some(String::new()),
                volume: 1.0,
                trim: None,
                cuts: Vec::new(),
                splits: Vec::new(),
                cues: Vec::new(),
                poster: None,
                compression: None,
                new_window: false,
                fade_in_ms: 0,
                fade_out_ms: 0,
                controls: VideoControls::None,
                rate: 1.0,
                loop_playback: false,
                caption_tracks: Vec::new(),
            },
        ));
        run_expect_unsafe(&c, "vid-cap-empty");
    }
    {
        let mut c = base_empty.clone();
        c.background_audio = Some(BackgroundAudio {
            src: String::new(),
            volume: 0.5,
            looping: true,
            duck_to: None,
        });
        run_expect_unsafe(&c, BACKGROUND_AUDIO_ID);
    }
    {
        let mut c = base_empty.clone();
        c.fonts.push(FontFace {
            weight: None,
            family: "Lato".into(),
            style: FontStyle::Regular,
            src: String::new(),
            fallback: false,
        });
        run_expect_unsafe(&c, "font");
    }
    {
        let mut c = base_empty.clone();
        c.player.logo = Some(String::new());
        run_expect_unsafe(&c, "player-logo");
    }
    {
        let mut c = base_empty.clone();
        c.resources.push(coursecraft_course::Resource {
            id: "res-empty".into(),
            title: "Empty".into(),
            target: coursecraft_course::ResourceTarget::File { src: String::new() },
        });
        run_expect_unsafe(&c, "res-empty");
    }

    // Missing-media error ordering: slide object reported before background_audio,
    // and background_audio reported before font.
    base_empty.background_audio = Some(BackgroundAudio {
        src: "missing-bgm.mp3".into(),
        volume: 0.5,
        looping: true,
        duck_to: None,
    });
    base_empty.fonts.push(FontFace {
        weight: None,
        family: "Lato".into(),
        style: FontStyle::Regular,
        src: "fonts/missing.ttf".into(),
        fallback: false,
    });
    {
        let mut c = base_empty.clone();
        c.scenes[0].slides[0].objects.push(make_obj(
            "obj-missing",
            ObjectKind::Image {
                zoomable: false,
                adjust: None,
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                frame: None,
                src: "missing-slide.png".into(),
                alt: String::new(),
                crop: None,
                outline: None,
                shape: None,
                compression: None,
            },
        ));
        let json_str = c.to_json_compact().expect("json");
        let inp = PackageInput {
            course: &c,
            course_json: &json_str,
            player_files: &player_files,
            media: &|_| None,
            transcoder: None,
            progress: None,
            cancel: None,
        };
        assert_eq!(
            build_package(&inp),
            Err(PublishError::MissingMedia {
                object: "obj-missing".into(),
                src: "missing-slide.png".into(),
            })
        );
    }
    {
        let json_str = base_empty.to_json_compact().expect("json");
        let inp = PackageInput {
            course: &base_empty,
            course_json: &json_str,
            player_files: &player_files,
            media: &|_| None,
            transcoder: None,
            progress: None,
            cancel: None,
        };
        assert_eq!(
            build_package(&inp),
            Err(PublishError::MissingMedia {
                object: BACKGROUND_AUDIO_ID.into(),
                src: "missing-bgm.mp3".into(),
            })
        );
    }
}

#[test]
fn r2_01_shared_package_zipper_matches_zip_package_across_chunk_sizes() {
    let mut course = minimal_course("Shared Zipper Parity");
    course.scenes[0].slides[0].objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "hero-img".into(),
        name: "Hero".into(),
        kind: ObjectKind::Image {
            zoomable: false,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            frame: None,
            crop: None,
            src: "hero.png".into(),
            alt: "Hero image".into(),
            outline: None,
            shape: None,
            compression: None,
        },
        frame: Rect {
            x: 0.0,
            y: 0.0,
            w: 200.0,
            h: 120.0,
        },
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });
    course.background_audio = Some(BackgroundAudio {
        src: "audio.mp3".into(),
        volume: 0.8,
        looping: true,
        duck_to: None,
    });
    course.resources.push(coursecraft_course::Resource {
        id: "empty-res".into(),
        title: "Empty".into(),
        target: coursecraft_course::ResourceTarget::File {
            src: "empty.txt".into(),
        },
    });

    let hero_png: Arc<[u8]> = Arc::from(vec![0x89u8; 4096]);
    let audio_mp3: Arc<[u8]> = Arc::from(
        (0..70_000usize)
            .map(|i| (i % 251) as u8)
            .collect::<Vec<_>>(),
    );
    let empty_bytes: Arc<[u8]> = Arc::from(Vec::<u8>::new());

    let course_json = course.to_json_compact().expect("course json");
    let player_files = fake_player();
    let resolve = |src: &str| -> Option<Arc<[u8]>> {
        match src {
            "hero.png" => Some(Arc::clone(&hero_png)),
            "audio.mp3" => Some(Arc::clone(&audio_mp3)),
            "empty.txt" => Some(Arc::clone(&empty_bytes)),
            _ => None,
        }
    };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &resolve,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let files = build_package_standard_with_folders(
        &input,
        PackageStandard::Scorm(Standard::Scorm12),
        &|_| None,
    )
    .expect("build package");

    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    for expected_path in [
        "index.html",
        "course.json",
        "imsmanifest.xml",
        "media/hero.png",
        "media/audio.mp3",
        "media/empty.txt",
    ] {
        assert!(
            paths.contains(&expected_path),
            "{expected_path} missing from {paths:?}"
        );
    }

    let expected = zip_package(&files).expect("zip_package");

    for chunk_size in [1, 17, 1024, 65_536, 262_144] {
        let mut zipper = PackageZipper::new(files.clone());
        let zipped = loop {
            match zipper.step(chunk_size).expect("zipper step") {
                ZipStep::InProgress {
                    bytes_done,
                    bytes_total,
                } => {
                    assert!(bytes_done <= bytes_total);
                }
                ZipStep::Done(bytes) => break bytes,
            }
        };
        assert_eq!(
            zipped, expected,
            "PackageZipper mismatch for chunk_size={chunk_size}"
        );
        assert!(
            matches!(zipper.step(chunk_size), Err(PublishError::Zip(_))),
            "calling step after Done must return Err(PublishError::Zip(_))"
        );
    }

    let expected_empty = zip_package(&[]).expect("zip_package empty");
    let mut empty_zipper = PackageZipper::new(Vec::new());
    let done = empty_zipper.step(1024).expect("empty zipper step");
    assert_eq!(done, ZipStep::Done(expected_empty));
    assert!(matches!(empty_zipper.step(1024), Err(PublishError::Zip(_))));
}

#[test]
fn m37_golden_published_course_json() {
    fn fnv1a64(bytes: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    let course = Course::from_json(HELLO_COURSE_JSON).expect("parse hello-course");
    let course_json = course.to_json_compact().expect("compact serialize");
    let player_files = fake_player();
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let scorm_files = build_package(&input).expect("publish SCORM 1.2");
    let web_files = build_package_standard(&input, PackageStandard::Web).expect("publish Web");

    let scorm_course = scorm_files
        .iter()
        .find(|f| f.path == "course.json")
        .expect("SCORM package has course.json");
    let web_course = web_files
        .iter()
        .find(|f| f.path == "course.json")
        .expect("Web package has course.json");
    assert_eq!(
        scorm_course.bytes.as_ref(),
        web_course.bytes.as_ref(),
        "SCORM and Web published course.json must match"
    );

    let bytes = scorm_course.bytes.as_ref();
    let text = std::str::from_utf8(bytes).expect("utf8 published course.json");
    assert!(
        !text.contains("\"point_text\""),
        "published course.json must not emit point_text"
    );
    assert!(
        !text.contains("\"groups\""),
        "published course.json must not emit groups"
    );
    assert_eq!(
        Course::from_json(text).expect("reparse published course.json"),
        course
    );

    const EXPECTED_LEN: usize = 7_780;
    const EXPECTED_HASH: u64 = 0xc902_6bd7_bb0d_b69f;
    let hash = fnv1a64(bytes);
    assert_eq!(
        (bytes.len(), hash),
        (EXPECTED_LEN, EXPECTED_HASH),
        "published course.json changed (len={}, hash=0x{hash:016x})",
        bytes.len()
    );
}

fn tr_12_find_text<'a>(files: &'a [PackageFile], path: &str) -> &'a str {
    let file = files
        .iter()
        .find(|f| f.path == path)
        .unwrap_or_else(|| panic!("missing {path} in package"));
    std::str::from_utf8(&file.bytes).expect("utf8 file")
}

fn tr_12_strict_files(files: &[PackageFile]) -> Vec<(&str, &[u8])> {
    files
        .iter()
        .map(|f| (f.path.as_str(), f.bytes.as_ref()))
        .collect()
}

#[test]
fn tr_12_default_tracking_manifests_and_strict_lms() {
    use coursecraft_strict_lms::{PackageStandardKind, validate_package};

    let player_files = fake_player();
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };

    let hello = Course::from_json(HELLO_COURSE_JSON).expect("parse hello-course");
    assert!(hello.tracking.is_default());
    let hello_json = hello.to_json_compact().expect("compact hello");
    let hello_input = PackageInput {
        course: &hello,
        course_json: &hello_json,
        player_files: &player_files,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let hello_scorm12 =
        build_package_standard(&hello_input, PackageStandard::Scorm(Standard::Scorm12))
            .expect("hello scorm12");
    let hello_scorm2004 =
        build_package_standard(&hello_input, PackageStandard::Scorm(Standard::Scorm2004))
            .expect("hello scorm2004");
    let hello_cmi5 = build_package_standard(&hello_input, PackageStandard::Xapi(Flavor::Cmi5))
        .expect("hello cmi5");

    assert!(
        validate_package(
            PackageStandardKind::Scorm12,
            &tr_12_strict_files(&hello_scorm12)
        )
        .is_empty()
    );
    assert!(
        validate_package(
            PackageStandardKind::Scorm2004,
            &tr_12_strict_files(&hello_scorm2004)
        )
        .is_empty()
    );
    assert!(
        validate_package(PackageStandardKind::Cmi5, &tr_12_strict_files(&hello_cmi5)).is_empty()
    );

    let hello_cmi5_xml = tr_12_find_text(&hello_cmi5, "cmi5.xml");
    let expected_cmi5 = cmi5_xml(&PackageSpec {
        course_id: hello.id.clone(),
        title: hello.title.clone(),
        mastery_score: hello.quiz.map(|q| q.passing_percent),
        move_on: MoveOn::Auto,
        language: hello.language.clone(),
    });
    assert_eq!(hello_cmi5_xml, expected_cmi5);
    assert!(hello_cmi5_xml.contains("moveOn=\"Passed\""));
    assert!(hello_cmi5_xml.contains("masteryScore=\"0.8\""));

    let expected_scorm12_files: Vec<String> = hello_scorm12
        .iter()
        .filter(|f| f.path != "imsmanifest.xml")
        .map(|f| f.path.clone())
        .collect();
    let expected_scorm12 = coursecraft_scorm::manifest_scorm12(&coursecraft_scorm::ManifestSpec {
        identifier: format!("coursecraft.{}", hello.id),
        title: hello.title.clone(),
        launch: "index.html".to_string(),
        files: expected_scorm12_files,
        mastery_score: hello.quiz.map(|q| q.passing_percent),
    })
    .expect("expected scorm12 manifest");
    let hello_scorm12_xml = tr_12_find_text(&hello_scorm12, "imsmanifest.xml");
    assert_eq!(hello_scorm12_xml, expected_scorm12);
    assert!(hello_scorm12_xml.contains("<adlcp:masteryscore>80</adlcp:masteryscore>"));

    let expected_scorm2004_files: Vec<String> = hello_scorm2004
        .iter()
        .filter(|f| f.path != "imsmanifest.xml")
        .map(|f| f.path.clone())
        .collect();
    let expected_scorm2004 =
        coursecraft_scorm::manifest_scorm2004(&coursecraft_scorm::ManifestSpec {
            identifier: format!("coursecraft.{}", hello.id),
            title: hello.title.clone(),
            launch: "index.html".to_string(),
            files: expected_scorm2004_files,
            mastery_score: hello.quiz.map(|q| q.passing_percent),
        })
        .expect("expected scorm2004 manifest");
    assert_eq!(
        tr_12_find_text(&hello_scorm2004, "imsmanifest.xml"),
        expected_scorm2004
    );

    for pkg in [&hello_scorm12, &hello_scorm2004, &hello_cmi5] {
        let published_json = tr_12_find_text(pkg, "course.json");
        assert_eq!(published_json, hello_json);
        assert!(!published_json.contains("\"tracking\""));
    }
}

#[test]
fn tr_12_slides_viewed_only_omits_mastery_and_preserves_tracking() {
    use coursecraft_course::{QuizSettings, SlidesViewedTracking, TrackingSettings};
    use coursecraft_strict_lms::{PackageStandardKind, validate_cmi5_xml, validate_package};

    let player_files = fake_player();
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };

    let mut slides_only = minimal_course("Slides Only With Quiz");
    slides_only.quiz = Some(QuizSettings {
        passing_percent: 80,
        ..QuizSettings::default()
    });
    slides_only.tracking = TrackingSettings {
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: None,
        ..Default::default()
    };
    let slides_only_json = slides_only.to_json_compact().expect("compact slides_only");
    let slides_only_input = PackageInput {
        course: &slides_only,
        course_json: &slides_only_json,
        player_files: &player_files,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let so_cmi5 = build_package_standard(&slides_only_input, PackageStandard::Xapi(Flavor::Cmi5))
        .expect("slides_only cmi5");
    let so_cmi5_xml = tr_12_find_text(&so_cmi5, "cmi5.xml");
    assert!(
        so_cmi5_xml.contains("moveOn=\"Completed\""),
        "{so_cmi5_xml}"
    );
    assert!(!so_cmi5_xml.contains("masteryScore"), "{so_cmi5_xml}");
    assert!(validate_cmi5_xml(so_cmi5_xml).is_empty());
    assert!(validate_package(PackageStandardKind::Cmi5, &tr_12_strict_files(&so_cmi5)).is_empty());

    let so_scorm12 = build_package_standard(
        &slides_only_input,
        PackageStandard::Scorm(Standard::Scorm12),
    )
    .expect("slides_only scorm12");
    let so_scorm12_manifest = tr_12_find_text(&so_scorm12, "imsmanifest.xml");
    assert!(
        !so_scorm12_manifest.contains("masteryscore"),
        "{so_scorm12_manifest}"
    );
    assert!(
        validate_package(
            PackageStandardKind::Scorm12,
            &tr_12_strict_files(&so_scorm12)
        )
        .is_empty()
    );

    let so_scorm2004 = build_package_standard(
        &slides_only_input,
        PackageStandard::Scorm(Standard::Scorm2004),
    )
    .expect("slides_only scorm2004");
    let so_scorm2004_manifest = tr_12_find_text(&so_scorm2004, "imsmanifest.xml");
    assert!(
        !so_scorm2004_manifest.contains("minNormalizedMeasure"),
        "{so_scorm2004_manifest}"
    );
    assert!(
        validate_package(
            PackageStandardKind::Scorm2004,
            &tr_12_strict_files(&so_scorm2004)
        )
        .is_empty()
    );

    let reparsed =
        Course::from_json(tr_12_find_text(&so_cmi5, "course.json")).expect("reparse course");
    assert_eq!(reparsed.tracking, slides_only.tracking);
}

#[test]
fn tr_12_slides_viewed_and_quiz_uses_completed_or_passed() {
    use coursecraft_course::{QuizSettings, QuizTracking, SlidesViewedTracking, TrackingSettings};
    use coursecraft_strict_lms::{PackageStandardKind, validate_cmi5_xml, validate_package};

    let player_files = fake_player();
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };

    let mut both = minimal_course("Both Tracking");
    both.quiz = Some(QuizSettings {
        passing_percent: 80,
        ..QuizSettings::default()
    });
    both.tracking = TrackingSettings {
        slides_viewed: Some(SlidesViewedTracking::AtLeast { count: 1 }),
        quiz: Some(QuizTracking { slide: None }),
        ..Default::default()
    };
    let both_json = both.to_json_compact().expect("compact both");
    let both_input = PackageInput {
        course: &both,
        course_json: &both_json,
        player_files: &player_files,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let both_cmi5 = build_package_standard(&both_input, PackageStandard::Xapi(Flavor::Cmi5))
        .expect("both cmi5");
    let both_cmi5_xml = tr_12_find_text(&both_cmi5, "cmi5.xml");
    assert!(
        both_cmi5_xml.contains("moveOn=\"CompletedOrPassed\""),
        "{both_cmi5_xml}"
    );
    assert!(
        both_cmi5_xml.contains("masteryScore=\"0.8\""),
        "{both_cmi5_xml}"
    );
    assert!(validate_cmi5_xml(both_cmi5_xml).is_empty());
    assert!(
        validate_package(PackageStandardKind::Cmi5, &tr_12_strict_files(&both_cmi5)).is_empty()
    );

    let both_scorm12 =
        build_package_standard(&both_input, PackageStandard::Scorm(Standard::Scorm12))
            .expect("both scorm12");
    assert!(tr_12_find_text(&both_scorm12, "imsmanifest.xml").contains("masteryscore"));
    assert!(
        validate_package(
            PackageStandardKind::Scorm12,
            &tr_12_strict_files(&both_scorm12)
        )
        .is_empty()
    );

    let both_scorm2004 =
        build_package_standard(&both_input, PackageStandard::Scorm(Standard::Scorm2004))
            .expect("both scorm2004");
    assert!(
        validate_package(
            PackageStandardKind::Scorm2004,
            &tr_12_strict_files(&both_scorm2004)
        )
        .is_empty()
    );

    let reparsed_both =
        Course::from_json(tr_12_find_text(&both_scorm12, "course.json")).expect("reparse both");
    assert_eq!(reparsed_both.tracking, both.tracking);
}

#[test]
fn a_quiz_result_that_waits_needs_a_pass_and_declares_no_scorm_mastery_score() {
    use coursecraft_course::{
        QuizSettings, QuizTracking, SlidesViewedTracking, TrackingMode, TrackingSettings,
    };

    let player_files = fake_player();
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let mut course = minimal_course("All Tracking");
    course.quiz = Some(QuizSettings {
        time_limit_s: None,
        review_hide_correct: false,
        review_only_wrong: false,
        passing_percent: 80,
        ..QuizSettings::default()
    });
    course.tracking = TrackingSettings {
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking { slide: None }),
        mode: TrackingMode::All,
        ..Default::default()
    };
    let json = course.to_json_compact().expect("compact");
    let input = PackageInput {
        course: &course,
        course_json: &json,
        player_files: &player_files,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let cmi5 = build_package_standard(&input, PackageStandard::Xapi(Flavor::Cmi5)).expect("cmi5");
    let xml = tr_12_find_text(&cmi5, "cmi5.xml");
    assert!(xml.contains("moveOn=\"CompletedAndPassed\""), "{xml}");
    assert!(xml.contains("masteryScore=\"0.8\""), "{xml}");
    let scorm =
        build_package_standard(&input, PackageStandard::Scorm(Standard::Scorm12)).expect("scorm12");
    assert!(!tr_12_find_text(&scorm, "imsmanifest.xml").contains("masteryscore"));
}

#[test]
fn tr_12_quiz_only_and_no_quiz_settings_tracking_manifests() {
    use coursecraft_course::{QuizSettings, QuizTracking, SlidesViewedTracking, TrackingSettings};
    use coursecraft_strict_lms::{PackageStandardKind, validate_cmi5_xml, validate_package};

    let player_files = fake_player();
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };

    // Quiz-only tracking with passing_percent set -> Passed + masteryScore + SCORM masteryscore.
    let mut quiz_with_pass = minimal_course("Quiz Only With Pass");
    quiz_with_pass.quiz = Some(QuizSettings {
        passing_percent: 75,
        ..QuizSettings::default()
    });
    quiz_with_pass.tracking = TrackingSettings {
        slides_viewed: None,
        quiz: Some(QuizTracking { slide: None }),
        ..Default::default()
    };
    let quiz_with_pass_json = quiz_with_pass.to_json_compact().expect("compact");
    let quiz_with_pass_input = PackageInput {
        course: &quiz_with_pass,
        course_json: &quiz_with_pass_json,
        player_files: &player_files,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let qp_cmi5 =
        build_package_standard(&quiz_with_pass_input, PackageStandard::Xapi(Flavor::Cmi5))
            .expect("qp cmi5");
    let qp_cmi5_xml = tr_12_find_text(&qp_cmi5, "cmi5.xml");
    assert!(qp_cmi5_xml.contains("moveOn=\"Passed\""), "{qp_cmi5_xml}");
    assert!(
        qp_cmi5_xml.contains("masteryScore=\"0.75\""),
        "{qp_cmi5_xml}"
    );
    assert!(validate_cmi5_xml(qp_cmi5_xml).is_empty());
    assert!(validate_package(PackageStandardKind::Cmi5, &tr_12_strict_files(&qp_cmi5)).is_empty());

    let qp_scorm12 = build_package_standard(
        &quiz_with_pass_input,
        PackageStandard::Scorm(Standard::Scorm12),
    )
    .expect("qp scorm12");
    assert!(
        tr_12_find_text(&qp_scorm12, "imsmanifest.xml")
            .contains("<adlcp:masteryscore>75</adlcp:masteryscore>")
    );
    assert!(
        validate_package(
            PackageStandardKind::Scorm12,
            &tr_12_strict_files(&qp_scorm12)
        )
        .is_empty()
    );

    // Quiz-only tracking without course.quiz -> Completed without masteryScore or masteryscore.
    let mut quiz_no_pass = minimal_course("Quiz Only No Pass");
    quiz_no_pass.quiz = None;
    quiz_no_pass.tracking = TrackingSettings {
        slides_viewed: None,
        quiz: Some(QuizTracking { slide: None }),
        ..Default::default()
    };
    let quiz_no_pass_json = quiz_no_pass.to_json_compact().expect("compact");
    let quiz_no_pass_input = PackageInput {
        course: &quiz_no_pass,
        course_json: &quiz_no_pass_json,
        player_files: &player_files,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let qn_cmi5 = build_package_standard(&quiz_no_pass_input, PackageStandard::Xapi(Flavor::Cmi5))
        .expect("qn cmi5");
    let qn_cmi5_xml = tr_12_find_text(&qn_cmi5, "cmi5.xml");
    assert!(
        qn_cmi5_xml.contains("moveOn=\"Completed\""),
        "{qn_cmi5_xml}"
    );
    assert!(!qn_cmi5_xml.contains("masteryScore"), "{qn_cmi5_xml}");
    assert!(validate_cmi5_xml(qn_cmi5_xml).is_empty());
    assert!(validate_package(PackageStandardKind::Cmi5, &tr_12_strict_files(&qn_cmi5)).is_empty());

    let qn_scorm12 = build_package_standard(
        &quiz_no_pass_input,
        PackageStandard::Scorm(Standard::Scorm12),
    )
    .expect("qn scorm12");
    assert!(!tr_12_find_text(&qn_scorm12, "imsmanifest.xml").contains("masteryscore"));
    assert!(
        validate_package(
            PackageStandardKind::Scorm12,
            &tr_12_strict_files(&qn_scorm12)
        )
        .is_empty()
    );

    // Slides viewed + quiz without course.quiz -> CompletedOrPassed without masteryScore.
    let mut both_no_pass = minimal_course("Both No Pass");
    both_no_pass.quiz = None;
    both_no_pass.tracking = TrackingSettings {
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking { slide: None }),
        ..Default::default()
    };
    let both_no_pass_json = both_no_pass.to_json_compact().expect("compact");
    let both_no_pass_input = PackageInput {
        course: &both_no_pass,
        course_json: &both_no_pass_json,
        player_files: &player_files,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let bn_cmi5 = build_package_standard(&both_no_pass_input, PackageStandard::Xapi(Flavor::Cmi5))
        .expect("bn cmi5");
    let bn_cmi5_xml = tr_12_find_text(&bn_cmi5, "cmi5.xml");
    assert!(
        bn_cmi5_xml.contains("moveOn=\"CompletedOrPassed\""),
        "{bn_cmi5_xml}"
    );
    assert!(!bn_cmi5_xml.contains("masteryScore"), "{bn_cmi5_xml}");
    assert!(validate_cmi5_xml(bn_cmi5_xml).is_empty());
    assert!(validate_package(PackageStandardKind::Cmi5, &tr_12_strict_files(&bn_cmi5)).is_empty());
}

#[test]
fn m39_collect_used_font_faces_includes_the_theme_heading_font() {
    let mut course = minimal_course("Heading font");
    course.theme.heading_font = Some("Lora".into());
    let faces = collect_used_font_faces(&course);
    assert!(
        faces.contains(&("Lora".to_string(), coursecraft_course::FontStyle::Regular)),
        "{faces:?}"
    );
    course.theme.heading_font = None;
    assert!(
        !collect_used_font_faces(&course)
            .iter()
            .any(|(family, _)| family == "Lora")
    );
}

#[test]
fn m39_publish_ships_the_heading_font_face() {
    let mut course = minimal_course("Heading font");
    course.fonts.push(coursecraft_course::FontFace {
        weight: None,
        family: "Lora".into(),
        style: coursecraft_course::FontStyle::Regular,
        src: "fonts/lora.ttf".into(),
        fallback: false,
    });
    course.theme.heading_font = Some("Lora".into());
    let bytes: Arc<[u8]> = Arc::from(b"lora".as_slice());
    let media =
        |src: &str| -> Option<Arc<[u8]>> { (src == "fonts/lora.ttf").then(|| Arc::clone(&bytes)) };
    let course_json = course.to_json().expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds");
    assert!(files.iter().any(|f| f.path == "media/fonts/lora.ttf"));
}

#[test]
fn m100_51_publish_embeds_theme_font_weights() {
    struct ThemeProvider;
    impl PublishFontProvider for ThemeProvider {
        fn lookup_font(&self, _family: &str, _style: FontStyle) -> PublishFontLookup {
            PublishFontLookup::Missing
        }

        fn lookup_font_weighted(
            &self,
            family: &str,
            weight: u16,
            italic: bool,
        ) -> PublishFontLookup {
            PublishFontLookup::Found {
                style: font_style_for(weight >= 600, italic),
                weight: Some(weight),
                bytes: format!("{family}-{weight}-{italic}").into_bytes(),
                extension: "ttf",
            }
        }
    }

    let mut course = minimal_course("Theme weights");
    course.theme.font = "Brand".into();
    course.theme.font_weight = Some(300);
    course.theme.heading_font_weight = Some(800);
    course.scenes[0].slides[0].objects.push(
        serde_json::from_value(serde_json::json!({
            "id": "quote", "name": "Quote",
            "kind": {"type": "text", "text": "Quote", "style": {"italic": true}},
            "frame": {"x": 0, "y": 0, "w": 100, "h": 40}
        }))
        .unwrap(),
    );

    for heading in [None, Some("Display".to_owned()), Some(" ".to_owned())] {
        course.theme.heading_font = heading;
        let result = auto_embed_fonts(&course, Some(&ThemeProvider));
        let faces: Vec<_> = result
            .embedded_files
            .iter()
            .map(|(face, bytes)| {
                (
                    face.family.as_str(),
                    face.weight_value(),
                    face.style.is_italic(),
                    bytes.as_slice(),
                )
            })
            .collect();
        let heading_family = course.theme.heading_font_or_body();
        let heading_bytes = format!("{heading_family}-800-false");
        assert_eq!(
            faces,
            [
                ("Brand", 300, false, b"Brand-300-false".as_slice()),
                (heading_family, 800, false, heading_bytes.as_bytes()),
                ("Brand", 300, true, b"Brand-300-true".as_slice())
            ]
        );
    }
}

#[test]
fn auto_embed_fonts_embeds_the_face_of_each_weight_used() {
    use coursecraft_course::FontStyle;

    struct WeightedProvider;
    impl crate::PublishFontProvider for WeightedProvider {
        fn lookup_font(&self, _family: &str, _style: FontStyle) -> crate::PublishFontLookup {
            crate::PublishFontLookup::Missing
        }
        fn lookup_font_weighted(
            &self,
            _family: &str,
            weight: u16,
            italic: bool,
        ) -> crate::PublishFontLookup {
            crate::PublishFontLookup::Found {
                style: if weight >= 600 {
                    FontStyle::Bold
                } else {
                    FontStyle::Regular
                },
                weight: Some(weight),
                bytes: format!("TTF-{weight}-{italic}").into_bytes(),
                extension: "ttf",
            }
        }
    }

    let mut course = minimal_course("Weights");
    let obj: coursecraft_course::Object = serde_json::from_value(serde_json::json!({
        "id": "t1",
        "name": "T1",
        "kind": {
            "type": "text",
            "text": "Light Heavy",
            "style": { "font": "Brand", "size": 18, "color": "#000000", "weight": 300 },
            "runs": [
                { "text": "Light " },
                { "text": "Heavy", "weight": 800, "bold": true }
            ]
        },
        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 }
    }))
    .expect("valid object");
    course.scenes[0].slides[0].objects.push(obj);

    assert_eq!(
        crate::collect_used_font_weights(&course),
        [
            ("Brand".to_owned(), 300, false),
            ("Brand".to_owned(), 800, false)
        ]
    );
    let res = crate::auto_embed_fonts(&course, Some(&WeightedProvider));
    let faces: Vec<(FontStyle, Option<u16>, &str)> = res
        .course
        .fonts
        .iter()
        .map(|f| (f.style, f.weight, f.src.as_str()))
        .collect();
    assert_eq!(
        faces,
        [
            (
                FontStyle::Regular,
                Some(300),
                "fonts/brand-regular-w300.ttf"
            ),
            (FontStyle::Bold, Some(800), "fonts/brand-bold-w800.ttf"),
        ]
    );
    assert!(
        !res.course
            .validate()
            .iter()
            .any(|i| i.severity == coursecraft_course::Severity::Error)
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[path = "../../media/src/test_font.rs"]
mod m100_font_fixture;

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m100_51_publish_embeds_thin_and_extralight_from_index() {
    use coursecraft_course::FontStyle;
    use coursecraft_media::system_fonts::SystemFontIndex;

    struct IndexedProvider(SystemFontIndex);
    impl crate::PublishFontProvider for IndexedProvider {
        fn lookup_font(&self, family: &str, style: FontStyle) -> crate::PublishFontLookup {
            self.lookup_font_weighted(
                family,
                if style.is_bold() { 700 } else { 400 },
                style.is_italic(),
            )
        }

        fn lookup_font_weighted(
            &self,
            family: &str,
            weight: u16,
            italic: bool,
        ) -> crate::PublishFontLookup {
            let Some((_, face)) = self.0.resolve_weighted(family, weight, italic) else {
                return crate::PublishFontLookup::Missing;
            };
            let Some(bytes) = self.0.load_face_bytes(face) else {
                return crate::PublishFontLookup::Missing;
            };
            crate::PublishFontLookup::Found {
                style: FontStyle::Regular,
                weight: Some(face.weight),
                bytes: bytes.to_vec(),
                extension: "ttf",
            }
        }
    }

    let folder = m100_font_fixture::FontFixtureFolder::new(env!("CARGO_MANIFEST_DIR"));
    let fixtures = [(100, "Thin"), (200, "ExtraLight"), (300, "Light")].map(|(weight, name)| {
        let stored = if weight < 300 { 250 } else { weight };
        let bytes = m100_font_fixture::weighted_font(stored, &[(1, "Brand"), (2, name)]);
        std::fs::write(folder.0.join(format!("{name}.ttf")), &bytes).unwrap();
        (weight, bytes)
    });
    let index = SystemFontIndex::from_folders(std::slice::from_ref(&folder.0));
    let mut course = minimal_course("Light weights");
    course.scenes[0].slides[0].objects.push(
        serde_json::from_value(serde_json::json!({
            "id": "t1",
            "kind": {
                "type": "text", "text": "Thin ExtraLight Light",
                "style": {"font":"Brand", "weight":100},
                "runs": [
                    {"text":"Thin "},
                    {"text":"ExtraLight ", "weight":200},
                    {"text":"Light", "weight":300}
                ]
            },
            "frame": {"x":0.0, "y":0.0, "w":300.0, "h":40.0}
        }))
        .unwrap(),
    );

    let result = crate::auto_embed_fonts(&course, Some(&IndexedProvider(index)));
    assert_eq!(result.embedded_files.len(), 3);
    let media = |src: &str| {
        result
            .embedded_files
            .iter()
            .find(|(face, _)| face.src == src)
            .map(|(_, bytes)| Arc::<[u8]>::from(bytes.as_slice()))
    };
    let registered = crate::auto_embed_fonts(&result.course, None);
    assert!(registered.embedded_files.is_empty());
    assert!(registered.warnings.is_empty());
    let course_json = registered.course.to_json().unwrap();
    let package = build_package(&PackageInput {
        course: &registered.course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    })
    .unwrap();
    for (weight, bytes) in &fixtures {
        let face = registered
            .course
            .fonts
            .iter()
            .find(|face| face.weight == Some(*weight))
            .unwrap();
        let path = format!("media/{}", face.src);
        let file = package.iter().find(|file| file.path == path).unwrap();
        assert_eq!(file.bytes.as_ref(), bytes.as_slice());
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m101_58_publish_embeds_aptos_display_faces() {
    use coursecraft_course::FontStyle;
    use coursecraft_media::system_fonts::SystemFontIndex;

    struct IndexedProvider(SystemFontIndex);
    impl crate::PublishFontProvider for IndexedProvider {
        fn lookup_font(&self, family: &str, style: FontStyle) -> crate::PublishFontLookup {
            self.lookup_font_weighted(
                family,
                if style.is_bold() { 700 } else { 400 },
                style.is_italic(),
            )
        }

        fn lookup_font_weighted(
            &self,
            family: &str,
            weight: u16,
            italic: bool,
        ) -> crate::PublishFontLookup {
            let Some((_, face)) = self.0.resolve_weighted(family, weight, italic) else {
                return crate::PublishFontLookup::Missing;
            };
            let Some(bytes) = self.0.load_face_bytes(face) else {
                return crate::PublishFontLookup::Missing;
            };
            crate::PublishFontLookup::Found {
                style: if face.italic {
                    FontStyle::Italic
                } else {
                    FontStyle::Regular
                },
                weight: Some(face.weight),
                bytes: bytes.to_vec(),
                extension: "ttf",
            }
        }
    }

    let folder = m100_font_fixture::FontFixtureFolder::new(env!("CARGO_MANIFEST_DIR"));
    let aptos_regular = m100_font_fixture::weighted_font(
        400,
        &[(1, "Aptos"), (2, "Regular"), (16, "Aptos"), (17, "Regular")],
    );
    let aptos_bold = m100_font_fixture::weighted_font(
        700,
        &[(1, "Aptos"), (2, "Bold"), (16, "Aptos"), (17, "Bold")],
    );
    let display_regular = m100_font_fixture::weighted_font(
        400,
        &[
            (1, "Aptos Display"),
            (2, "Regular"),
            (16, "Aptos"),
            (17, "Display"),
            (21, "Aptos Display"),
            (22, "Regular"),
        ],
    );
    let display_bold = m100_font_fixture::weighted_font(
        700,
        &[
            (1, "Aptos Display"),
            (2, "Bold"),
            (16, "Aptos"),
            (17, "Display Bold"),
            (21, "Aptos Display"),
            (22, "Bold"),
        ],
    );
    std::fs::write(folder.0.join("Aptos.ttf"), &aptos_regular).unwrap();
    std::fs::write(folder.0.join("Aptos-Bold.ttf"), &aptos_bold).unwrap();
    std::fs::write(folder.0.join("Aptos-Display.ttf"), &display_regular).unwrap();
    std::fs::write(folder.0.join("Aptos-Display-Bold.ttf"), &display_bold).unwrap();

    let index = SystemFontIndex::from_folders(std::slice::from_ref(&folder.0));
    let mut course = minimal_course("Aptos Display test");
    course.theme.font = "Aptos".into();
    course.theme.heading_font = Some("Aptos Display".into());
    course.theme.heading_font_weight = Some(700);
    course.scenes[0].slides[0].objects.push(
        serde_json::from_value(serde_json::json!({
            "id": "t1",
            "kind": {
                "type": "text",
                "text": "Display heading",
                "style": { "font": "Aptos Display", "weight": 400 }
            },
            "frame": { "x": 0.0, "y": 0.0, "w": 300.0, "h": 40.0 }
        }))
        .unwrap(),
    );

    let result = crate::auto_embed_fonts(&course, Some(&IndexedProvider(index)));
    let media = |src: &str| {
        result
            .embedded_files
            .iter()
            .find(|(face, _)| face.src == src)
            .map(|(_, bytes)| Arc::<[u8]>::from(bytes.as_slice()))
    };
    let course_json = result.course.to_json().unwrap();
    let package = build_package(&PackageInput {
        course: &result.course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    })
    .unwrap();

    let find_bytes = |family: &str, weight: u16| -> Vec<u8> {
        let face = result
            .course
            .fonts
            .iter()
            .find(|f| f.family == family && f.weight_value() == weight)
            .unwrap_or_else(|| {
                panic!(
                    "missing embedded face {family} {weight}: {:?}",
                    result.course.fonts
                )
            });
        let path = format!("media/{}", face.src);
        package
            .iter()
            .find(|file| file.path == path)
            .unwrap()
            .bytes
            .to_vec()
    };

    assert_eq!(find_bytes("Aptos", 400), aptos_regular);
    assert_eq!(find_bytes("Aptos Display", 400), display_regular);
    assert_eq!(find_bytes("Aptos Display", 700), display_bold);
    assert_ne!(find_bytes("Aptos", 400), find_bytes("Aptos Display", 400));
}

#[test]
fn m50_s4_xapi_cmi5_and_tincan_use_course_language() {
    let mut course = minimal_course("Bonjour");
    course.language = Some("fr".into());
    let course_json = course.to_json().expect("serialize");
    let media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let player_files = fake_player();
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let cmi5_files =
        build_package_standard(&input, PackageStandard::Xapi(Flavor::Cmi5)).expect("cmi5 builds");
    let cmi5_xml_str = tr_12_find_text(&cmi5_files, "cmi5.xml");
    assert!(cmi5_xml_str.contains(r#"<langstring lang="fr">"#));
    assert!(!cmi5_xml_str.contains(r#"lang="en-US""#));

    let xapi_files =
        build_package_standard(&input, PackageStandard::Xapi(Flavor::Xapi)).expect("xapi builds");
    let tincan_xml_str = tr_12_find_text(&xapi_files, "tincan.xml");
    assert!(tincan_xml_str.contains(r#"<name lang="fr">"#));
    assert!(!tincan_xml_str.contains(r#"lang="en-US""#));
}

/// A noisy 64×64 picture encoded as a JPEG at `quality`.
pub(crate) fn noisy_jpeg(quality: u8) -> Vec<u8> {
    let mut seed: u32 = 0x1234_5678;
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64u8 {
        for x in 0..64u8 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 24) as u8;
            rgba.extend_from_slice(&[x.wrapping_mul(4) ^ noise, y.wrapping_mul(4), noise, 255]);
        }
    }
    coursecraft_media::encode_jpeg_rgba(64, 64, &rgba, quality).expect("encode")
}

#[test]
fn publish_reencodes_slide_jpegs_at_the_chosen_quality_but_not_resource_files() {
    let mut course = minimal_course("Quality");
    let picture: Object = serde_json::from_value(serde_json::json!({
        "id": "img1",
        "kind": { "type": "image", "src": "pic.jpg", "alt": "A picture" },
        "frame": { "x": 0, "y": 0, "w": 100, "h": 100 }
    }))
    .expect("object");
    course.scenes[0].slides[0].objects.push(picture);
    course.resources.push(
        serde_json::from_value(serde_json::json!({
            "id": "r1",
            "title": "Handout",
            "target": { "kind": "file", "src": "handout.jpg" }
        }))
        .expect("resource"),
    );
    let bytes: Arc<[u8]> = Arc::from(noisy_jpeg(100));
    let media = |src: &str| -> Option<Arc<[u8]>> {
        matches!(src, "pic.jpg" | "handout.jpg").then(|| Arc::clone(&bytes))
    };
    let package = |course: &Course| {
        let course_json = course.to_json().expect("serialize");
        let input = PackageInput {
            course,
            course_json: &course_json,
            player_files: &fake_player(),
            media: &media,
            transcoder: None,
            progress: None,
            cancel: None,
        };
        build_package(&input).expect("package builds")
    };
    let size_of = |files: &[PackageFile], path: &str| {
        files
            .iter()
            .find(|f| f.path == path)
            .map(|f| f.bytes.len())
            .expect("file packaged")
    };

    // Without a quality, every picture ships as it is.
    let files = package(&course);
    assert_eq!(size_of(&files, "media/pic.jpg"), bytes.len());

    course.editor.last_publish = Some(coursecraft_course::PublishSettings {
        standard: "scorm12".into(),
        lms_status: coursecraft_course::LmsStatus::Auto,
        image_quality: Some(30),
        output: None,
        external_lrs: None,
        offline: false,
    });
    let files = package(&course);
    assert!(size_of(&files, "media/pic.jpg") < bytes.len());
    assert_eq!(
        size_of(&files, "media/handout.jpg"),
        bytes.len(),
        "a resource file is a download and keeps its bytes"
    );
}

#[test]
fn m66_publish_collects_button_only_font_face() {
    let mut course = minimal_course("Button font");
    course.fonts.push(coursecraft_course::FontFace {
        weight: Some(700),
        family: "ButtonOnlyFont".into(),
        style: coursecraft_course::FontStyle::Italic,
        src: "fonts/btn.ttf".into(),
        fallback: false,
    });
    course.scenes[0].slides[0]
        .objects
        .push(coursecraft_course::Object {
            former_group: None,
            place: None,
            phone: None,
            button_set: None,
            id: "b1".into(),
            name: "Button".into(),
            kind: coursecraft_course::ObjectKind::Button {
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                icon: None,
                label: "Go".into(),
                fill: coursecraft_course::Color("#2F6FEB".into()),
                fill_style: None,
                style: Some(coursecraft_course::TextStyle {
                    font: "ButtonOnlyFont".into(),
                    bold: true,
                    italic: true,
                    ..coursecraft_course::TextStyle::default()
                }),
                outline: None,
            },
            frame: coursecraft_course::Rect {
                x: 10.0,
                y: 10.0,
                w: 160.0,
                h: 48.0,
            },
            timing: Default::default(),
            entrance: None,
            exit: None,
            motion_paths: Vec::new(),
            emphasis: Vec::new(),
            states: Vec::new(),
            initial_state: "normal".into(),
            state_transition_ms: 0,
            focus_order: None,
            decorative: false,
            description: None,
            group: None,
            panel: None,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
            opacity: 1.0,
            shadow: None,
            backdrop: None,
            glow: None,
            drag: None,
            locked: false,
            editor_hidden: false,
            placeholder: None,
            stretch: false,
        });
    let faces = collect_used_font_faces(&course);
    assert!(
        faces.contains(&(
            "ButtonOnlyFont".to_string(),
            coursecraft_course::FontStyle::BoldItalic
        )),
        "{faces:?}"
    );
    let weights = collect_used_font_weights(&course);
    assert!(
        weights.contains(&("ButtonOnlyFont".to_string(), 700, true)),
        "{weights:?}"
    );
}

/// M69 S2: a state picture that is only spaces is not a media file, so it
/// neither fails the publish nor adds a package entry.
#[test]
fn whitespace_only_state_src_is_not_a_missing_media_file() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "c-ws-state",
        "title": "Whitespace state",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [{
                    "id": "img",
                    "name": "Picture",
                    "frame": { "x": 0, "y": 0, "w": 100, "h": 100 },
                    "kind": { "type": "image", "src": "pic.png" },
                    "states": [{ "name": "blank", "src": "   " }]
                }]
            }]
        }]
    }))
    .expect("course");
    let fake_png: Arc<[u8]> = Arc::from([0x89, 0x50, 0x4e, 0x47].as_slice());
    let media = |src: &str| -> Option<Arc<[u8]>> { (src == "pic.png").then(|| fake_png.clone()) };
    let course_json = course.to_json().expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds without MissingMedia");
    assert!(files.iter().any(|f| f.path == "media/pic.png"));
    assert!(!files.iter().any(|f| f.path.starts_with("media/ ")));
}

#[test]
fn m76_s3_publish_includes_pdf_web_object_file() {
    let mut course = minimal_course("Web PDF");
    course.scenes[0].slides[0]
        .objects
        .push(web_object("pdf1", "web/handout", "handout.pdf"));

    let pdf_bytes: Arc<[u8]> = Arc::from(b"%PDF-1.4\n%handout\n".as_slice());
    let player_files = fake_player();
    let resolve_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let resolve_folder = |folder: &str| -> Option<Vec<(String, Arc<[u8]>)>> {
        (folder == "web/handout")
            .then(|| vec![("web/handout/handout.pdf".into(), Arc::clone(&pdf_bytes))])
    };
    let course_json = course.to_json_compact().expect("compact json");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &resolve_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package_standard_with_folders(
        &input,
        PackageStandard::Scorm(Standard::Scorm12),
        &resolve_folder,
    )
    .expect("publish succeeds for pdf web object");

    assert!(
        files
            .iter()
            .any(|f| f.path == "media/web/handout/handout.pdf"
                && f.bytes.as_ref() == pdf_bytes.as_ref()),
        "published package must contain media/web/handout/handout.pdf"
    );
    let manifest = files
        .iter()
        .find(|f| f.path == "imsmanifest.xml")
        .expect("imsmanifest.xml");
    let manifest_str = std::str::from_utf8(&manifest.bytes).expect("utf-8 manifest");
    assert!(
        manifest_str.contains("media/web/handout/handout.pdf"),
        "manifest must list media/web/handout/handout.pdf"
    );
}

fn published_web_flags(folder_files: &[(&str, &str)], entry: &str) -> Vec<bool> {
    published_web_flags_preset(folder_files, entry, false)
}

fn published_web_flags_preset(
    folder_files: &[(&str, &str)],
    entry: &str,
    preset: bool,
) -> Vec<bool> {
    let mut course = minimal_course("Web pdf");
    let mut object = web_object("web1", "web/doc", entry);
    if let ObjectKind::Web { single_file, .. } = &mut object.kind {
        *single_file = preset;
    }
    course.scenes[0].slides[0].objects.push(object);
    let player_files = fake_player();
    let course_json = course.to_json().expect("course json");
    let media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let owned: Vec<(String, Arc<[u8]>)> = folder_files
        .iter()
        .map(|(name, body)| {
            (
                (*name).to_owned(),
                Arc::from(body.as_bytes().to_vec().into_boxed_slice()),
            )
        })
        .collect();
    let folder = |path: &str| -> Option<Vec<(String, Arc<[u8]>)>> {
        (path == "web/doc").then(|| owned.clone())
    };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package_standard_with_folders(
        &input,
        PackageStandard::Scorm(Standard::Scorm12),
        &folder,
    )
    .expect("package builds");
    let json = files
        .iter()
        .find(|f| f.path == "course.json")
        .expect("course.json");
    let published = Course::from_json(std::str::from_utf8(&json.bytes).expect("utf8"))
        .expect("published course parses");
    published
        .slides()
        .flat_map(|s| s.objects.iter())
        .filter_map(|o| match &o.kind {
            ObjectKind::Web { single_file, .. } => Some(*single_file),
            _ => None,
        })
        .collect()
}

#[test]
fn a_folder_holding_only_a_pdf_is_published_as_a_single_file() {
    assert_eq!(
        published_web_flags(&[("web/doc/Guide.PDF", "%PDF")], "Guide.PDF"),
        vec![true]
    );
}

#[test]
fn a_pdf_with_other_files_or_a_page_is_not_a_single_file() {
    assert_eq!(
        published_web_flags(
            &[("web/doc/guide.pdf", "%PDF"), ("web/doc/notes.txt", "n")],
            "guide.pdf"
        ),
        vec![false]
    );
    assert_eq!(
        published_web_flags(&[("web/doc/index.html", "<p>")], "index.html"),
        vec![false]
    );
}

#[test]
fn a_hand_set_single_file_flag_is_cleared_when_the_folder_has_other_files() {
    assert_eq!(
        published_web_flags_preset(
            &[("web/doc/guide.pdf", "%PDF"), ("web/doc/page.html", "<p>")],
            "guide.pdf",
            true
        ),
        vec![false]
    );
}

/// M76: an open font's licence sits beside its faces in the project media and travels
/// with them into the package.
#[test]
fn published_package_carries_the_ofl_text_beside_open_fonts() {
    let mut course = minimal_course("Open fonts");
    course.fonts.push(coursecraft_course::FontFace {
        weight: None,
        family: "Calibri".into(),
        style: coursecraft_course::FontStyle::Regular,
        src: "fonts/calibri/regular.ttf".into(),
        fallback: false,
    });
    course.fonts.push(coursecraft_course::FontFace {
        weight: None,
        family: "Calibri".into(),
        style: coursecraft_course::FontStyle::Bold,
        src: "fonts/calibri/bold.ttf".into(),
        fallback: false,
    });
    // A font straight under fonts/ has no folder licence to carry.
    course.fonts.push(coursecraft_course::FontFace {
        weight: None,
        family: "Lato".into(),
        style: coursecraft_course::FontStyle::Regular,
        src: "fonts/lato.ttf".into(),
        fallback: false,
    });
    let font_bytes: Arc<[u8]> = Arc::from(b"font-bytes".as_slice());
    let licence: Arc<[u8]> = Arc::from(b"SIL OPEN FONT LICENSE Version 1.1".as_slice());
    let media = |src: &str| -> Option<Arc<[u8]>> {
        match src {
            "fonts/calibri/regular.ttf" | "fonts/calibri/bold.ttf" | "fonts/lato.ttf" => {
                Some(Arc::clone(&font_bytes))
            }
            "fonts/calibri/OFL.txt" | "fonts/OFL.txt" => Some(Arc::clone(&licence)),
            _ => None,
        }
    };
    let course_json = course.to_json().expect("serialize");
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package(&input).expect("package builds");
    let licences: Vec<&PackageFile> = files
        .iter()
        .filter(|f| f.path.ends_with("OFL.txt"))
        .collect();
    assert_eq!(licences.len(), 1, "one licence, once");
    assert_eq!(licences[0].path, "media/fonts/calibri/OFL.txt");
    assert_eq!(licences[0].bytes.as_ref(), licence.as_ref());
    let manifest = files
        .iter()
        .find(|f| f.path == "imsmanifest.xml")
        .expect("manifest present");
    assert!(
        std::str::from_utf8(&manifest.bytes)
            .expect("utf8")
            .contains("media/fonts/calibri/OFL.txt")
    );

    // No licence in the media: the faces publish alone.
    let no_licence =
        |src: &str| -> Option<Arc<[u8]>> { src.ends_with(".ttf").then(|| Arc::clone(&font_bytes)) };
    let input = PackageInput {
        media: &no_licence,
        ..input
    };
    let files = build_package(&input).expect("package builds");
    assert!(!files.iter().any(|f| f.path.ends_with("OFL.txt")));
}

#[test]
fn m43_s4_publish_writes_external_lrs_for_scorm_and_web() {
    let mut course = minimal_course("LRS Publish");
    course.editor.last_publish = Some(coursecraft_course::PublishSettings {
        standard: "scorm12".to_owned(),
        external_lrs: Some(coursecraft_course::ExternalLrsSettings {
            enabled: true,
            endpoint: "https://lrs.example.com/xapi/".to_owned(),
            key: "write-key".to_owned(),
            secret: "write-secret".to_owned(),
            activity_id_base: String::new(),
        }),
        ..Default::default()
    });
    let course_json = course.to_json_compact().expect("serialize");
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };

    for standard in [
        PackageStandard::Scorm(Standard::Scorm12),
        PackageStandard::Scorm(Standard::Scorm2004),
        PackageStandard::Web,
    ] {
        assert_eq!(publish_lrs_warning(&course, standard), None);
        let input = PackageInput {
            course: &course,
            course_json: &course_json,
            player_files: &fake_player(),
            media: &no_media,
            transcoder: None,
            progress: None,
            cancel: None,
        };
        let files = build_package_standard(&input, standard).expect("package builds");
        if standard == PackageStandard::Scorm(Standard::Scorm12) {
            assert!(
                !files.iter().any(|f| f.path == PACKAGE_MARKER),
                "SCORM 1.2 must not add coursecraft-package.json"
            );
        }
        let published_json = files
            .iter()
            .find(|f| f.path == "course.json")
            .expect("course.json present");
        let parsed = Course::from_json(
            std::str::from_utf8(&published_json.bytes).expect("utf8 course.json"),
        )
        .expect("parse published course.json");
        let lrs = parsed
            .editor
            .last_publish
            .as_ref()
            .and_then(|p| p.external_lrs.as_ref())
            .expect("external_lrs kept for SCORM/Web");
        assert!(lrs.enabled);
        assert_eq!(lrs.endpoint, "https://lrs.example.com/xapi/");
        assert_eq!(lrs.key, "write-key");
        assert_eq!(lrs.secret, "write-secret");
        assert_eq!(lrs.activity_id_base, activity_id_for(&course.id));
    }
}

#[test]
fn m43_s4_publish_omits_external_lrs_for_cmi5_xapi_and_invalid_config() {
    let mut course = minimal_course("LRS Omit");
    course.editor.last_publish = Some(coursecraft_course::PublishSettings {
        standard: "cmi5".to_owned(),
        external_lrs: Some(coursecraft_course::ExternalLrsSettings {
            enabled: true,
            endpoint: "https://lrs.example.com/xapi/".to_owned(),
            key: "write-key".to_owned(),
            secret: "write-secret".to_owned(),
            activity_id_base: "https://example.org/base".to_owned(),
        }),
        ..Default::default()
    });
    let course_json = course.to_json_compact().expect("serialize");
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };

    for standard in [
        PackageStandard::Xapi(coursecraft_xapi::Flavor::Cmi5),
        PackageStandard::Xapi(coursecraft_xapi::Flavor::Xapi),
        PackageStandard::Lti,
    ] {
        assert_eq!(publish_lrs_warning(&course, standard), None);
        let input = PackageInput {
            course: &course,
            course_json: &course_json,
            player_files: &fake_player(),
            media: &no_media,
            transcoder: None,
            progress: None,
            cancel: None,
        };
        let files = build_package_standard(&input, standard).expect("package builds");
        let published_json = files
            .iter()
            .find(|f| f.path == "course.json")
            .expect("course.json present");
        let parsed = Course::from_json(
            std::str::from_utf8(&published_json.bytes).expect("utf8 course.json"),
        )
        .expect("parse published course.json");
        assert!(
            parsed
                .editor
                .last_publish
                .as_ref()
                .and_then(|p| p.external_lrs.as_ref())
                .is_none(),
            "cmi5/xAPI/LTI must strip external_lrs"
        );
    }

    // Invalid URL or empty key returns warning and strips external_lrs on SCORM/Web.
    for bad_lrs in [
        coursecraft_course::ExternalLrsSettings {
            enabled: true,
            endpoint: "not-a-url".to_owned(),
            key: "write-key".to_owned(),
            secret: String::new(),
            activity_id_base: String::new(),
        },
        coursecraft_course::ExternalLrsSettings {
            enabled: true,
            endpoint: "https://lrs.example.com/xapi/".to_owned(),
            key: String::new(),
            secret: String::new(),
            activity_id_base: String::new(),
        },
    ] {
        course.editor.last_publish = Some(coursecraft_course::PublishSettings {
            standard: "scorm12".to_owned(),
            external_lrs: Some(bad_lrs),
            ..Default::default()
        });
        let bad_json = course.to_json_compact().expect("serialize");
        let standard = PackageStandard::Scorm(Standard::Scorm12);
        assert!(
            publish_lrs_warning(&course, standard).is_some(),
            "invalid config must warn"
        );
        let input = PackageInput {
            course: &course,
            course_json: &bad_json,
            player_files: &fake_player(),
            media: &no_media,
            transcoder: None,
            progress: None,
            cancel: None,
        };
        let files = build_package_standard(&input, standard).expect("package builds");
        let published_json = files
            .iter()
            .find(|f| f.path == "course.json")
            .expect("course.json present");
        let parsed = Course::from_json(
            std::str::from_utf8(&published_json.bytes).expect("utf8 course.json"),
        )
        .expect("parse published course.json");
        assert!(
            parsed
                .editor
                .last_publish
                .as_ref()
                .and_then(|p| p.external_lrs.as_ref())
                .is_none(),
            "invalid external_lrs must be stripped from published course.json"
        );
    }
}

#[test]
fn m43_s4_publish_trims_external_lrs_fields_and_strips_disabled_credentials() {
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };

    // Untrimmed endpoint/key with explicit activity_id_base ships trimmed values.
    let mut course = minimal_course("LRS Trim");
    course.editor.last_publish = Some(coursecraft_course::PublishSettings {
        standard: "scorm12".to_owned(),
        external_lrs: Some(coursecraft_course::ExternalLrsSettings {
            enabled: true,
            endpoint: "  https://lrs.example.com/xapi/  ".to_owned(),
            key: "  write-key  ".to_owned(),
            secret: "write-secret".to_owned(),
            activity_id_base: "https://example.org/custom-base".to_owned(),
        }),
        ..Default::default()
    });
    let course_json = course.to_json_compact().expect("serialize");
    for standard in [
        PackageStandard::Scorm(Standard::Scorm12),
        PackageStandard::Web,
    ] {
        let input = PackageInput {
            course: &course,
            course_json: &course_json,
            player_files: &fake_player(),
            media: &no_media,
            transcoder: None,
            progress: None,
            cancel: None,
        };
        let files = build_package_standard(&input, standard).expect("package builds");
        let published_json = files
            .iter()
            .find(|f| f.path == "course.json")
            .expect("course.json present");
        let parsed = Course::from_json(
            std::str::from_utf8(&published_json.bytes).expect("utf8 course.json"),
        )
        .expect("parse published course.json");
        let lrs = parsed
            .editor
            .last_publish
            .as_ref()
            .and_then(|p| p.external_lrs.as_ref())
            .expect("external_lrs kept");
        assert_eq!(lrs.endpoint, "https://lrs.example.com/xapi/");
        assert_eq!(lrs.key, "write-key");
        assert_eq!(lrs.secret, "write-secret");
        assert_eq!(lrs.activity_id_base, "https://example.org/custom-base");
    }

    // Disabled external_lrs with stored credentials is stripped from published course.json.
    course.editor.last_publish = Some(coursecraft_course::PublishSettings {
        standard: "scorm12".to_owned(),
        external_lrs: Some(coursecraft_course::ExternalLrsSettings {
            enabled: false,
            endpoint: "https://lrs.example.com/xapi/".to_owned(),
            key: "secret-key".to_owned(),
            secret: "top-secret".to_owned(),
            activity_id_base: "https://example.org/base".to_owned(),
        }),
        ..Default::default()
    });
    let disabled_json = course.to_json_compact().expect("serialize");
    let standard = PackageStandard::Scorm(Standard::Scorm12);
    assert_eq!(publish_lrs_warning(&course, standard), None);
    let input = PackageInput {
        course: &course,
        course_json: &disabled_json,
        player_files: &fake_player(),
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let files = build_package_standard(&input, standard).expect("package builds");
    let published_json = files
        .iter()
        .find(|f| f.path == "course.json")
        .expect("course.json present");
    let parsed =
        Course::from_json(std::str::from_utf8(&published_json.bytes).expect("utf8 course.json"))
            .expect("parse published course.json");
    assert!(
        parsed
            .editor
            .last_publish
            .as_ref()
            .and_then(|p| p.external_lrs.as_ref())
            .is_none(),
        "disabled external_lrs credentials must be stripped from published course.json"
    );
}

#[test]
fn m89_scorm12_mastery_score_follows_status_mode() {
    use coursecraft_course::{LmsStatus, PublishSettings, QuizSettings};

    let player_files = fake_player();
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let cases = [
        (LmsStatus::Auto, true),
        (LmsStatus::AutoKeepCompleted, true),
        (LmsStatus::PassedIncomplete, true),
        (LmsStatus::PassedFailed, true),
        (LmsStatus::CompletedIncomplete, false),
        (LmsStatus::CompletedFailed, false),
    ];
    for (mode, expect_mastery) in cases {
        let mut course = minimal_course("Status Mode");
        course.quiz = Some(QuizSettings {
            passing_percent: 80,
            ..QuizSettings::default()
        });
        course.editor.last_publish = Some(PublishSettings {
            standard: "scorm12".into(),
            lms_status: mode,
            ..PublishSettings::default()
        });
        let json = course.to_json_compact().expect("compact");
        let input = PackageInput {
            course: &course,
            course_json: &json,
            player_files: &player_files,
            media: &no_media,
            transcoder: None,
            progress: None,
            cancel: None,
        };
        let files = build_package_standard(&input, PackageStandard::Scorm(Standard::Scorm12))
            .expect("scorm12");
        let xml = tr_12_find_text(&files, "imsmanifest.xml");
        assert_eq!(
            xml.contains("masteryscore"),
            expect_mastery,
            "{mode:?}: {xml}"
        );
    }
}

#[test]
fn m89_launch_page_states_the_package_standard() {
    let player_files = fake_player();
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let course = minimal_course("Meta");
    let json = course.to_json_compact().expect("compact");
    let input = PackageInput {
        course: &course,
        course_json: &json,
        player_files: &player_files,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let cases = [
        (PackageStandard::Scorm(Standard::Scorm12), "scorm12"),
        (PackageStandard::Scorm(Standard::Scorm2004), "scorm2004"),
        (PackageStandard::Xapi(Flavor::Cmi5), "cmi5"),
        (PackageStandard::Xapi(Flavor::Xapi), "xapi"),
        (PackageStandard::Lti, "lti"),
        (PackageStandard::Web, "web"),
    ];
    for (standard, id) in cases {
        let files = build_package_standard(&input, standard).expect("build");
        let index = tr_12_find_text(&files, "index.html");
        let meta = format!("<meta name=\"coursecraft-standard\" content=\"{id}\">");
        assert!(index.contains(&meta), "{id}: {index}");
        assert!(
            index.find(&meta).unwrap_or(usize::MAX) < index.find("</head>").unwrap_or(0),
            "{id}: meta must sit inside head: {index}"
        );
    }
}

#[test]
fn m105_s3_publishing_strips_comments_from_every_standard() {
    let mut course = minimal_course("With comments");
    course.comments.push(coursecraft_course::Comment {
        id: "c1".to_owned(),
        reply_to: None,
        slide_id: "slide1".to_owned(),
        layer_id: None,
        x: Some(10.0),
        y: Some(20.0),
        time_ms: Some(300),
        reviewer: "Sam".to_owned(),
        date: "2026-01-01T09:00:00Z".to_owned(),
        text: "secret review note".to_owned(),
        status: coursecraft_course::CommentStatus::Open,
        round: 1,
        source_course_id: "test-course".to_owned(),
        source_course_version: String::new(),
    });
    let player_files = fake_player();
    let course_json = course.to_json().expect("course json");
    assert!(
        course_json.contains("secret review note"),
        "the authoring course_json carries the comment"
    );
    let media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let standards = [
        PackageStandard::Scorm(Standard::Scorm12),
        PackageStandard::Scorm(Standard::Scorm2004),
        PackageStandard::Xapi(Flavor::Cmi5),
        PackageStandard::Xapi(Flavor::Xapi),
        PackageStandard::Lti,
        PackageStandard::Web,
    ];
    for standard in standards {
        let files = build_package_standard(&input, standard).expect("package builds");
        for file in &files {
            let text = String::from_utf8_lossy(&file.bytes);
            assert!(
                !text.contains("secret review note"),
                "{standard:?} package leaks the comment in {}",
                file.path
            );
        }
        let published = files
            .iter()
            .find(|f| f.path == "course.json")
            .expect("course.json in package");
        let text = String::from_utf8_lossy(&published.bytes);
        assert!(
            !text.contains("\"comments\""),
            "{standard:?} published course.json keeps comments: {text}"
        );
    }
}

#[test]
fn m89_meta_injection_skips_pages_without_a_head() {
    assert!(inject_standard_meta(b"<html><body>x</body></html>", "web").is_none());
    assert!(inject_standard_meta(&[0xff, 0xfe, 0x00], "web").is_none());
    let out = inject_standard_meta(b"<HTML><HEAD><title>t</title></HEAD></HTML>", "cmi5")
        .expect("upper case head");
    let text = String::from_utf8(out).expect("utf8");
    assert!(text.contains("content=\"cmi5\">\n</HEAD>"), "{text}");
}

#[test]
fn m90_t2_published_index_keeps_course_json_preload() {
    let html = include_bytes!("../../../apps/coursecraft-player/index.html");
    let out = inject_standard_meta(html, "scorm2004").expect("head present");
    let text = String::from_utf8(out).expect("utf8");
    assert!(
        text.contains(
            "<link rel=\"preload\" href=\"course.json\" as=\"fetch\" crossorigin=\"anonymous\">"
        ),
        "missing preload link with matching CORS credentials mode: {text}"
    );
    assert!(
        text.contains("<meta name=\"coursecraft-standard\" content=\"scorm2004\">"),
        "missing standard meta tag: {text}"
    );
}

#[test]
fn m104_s1_published_page_lang_and_dir_follow_course_language() {
    let template =
        b"<!doctype html><html lang=\"en\"><head><title>t</title></head><body>x</body></html>";
    for (language, lang_attr, dir_attr) in [
        ("ar", "ar", "rtl"),
        ("he-IL", "he-IL", "rtl"),
        ("fa", "fa", "rtl"),
        ("ur", "ur", "rtl"),
        ("en", "en", "ltr"),
        ("ja", "ja", "ltr"),
        ("hi", "hi", "ltr"),
    ] {
        let out = inject_language_dir(template, Some(language)).expect("html tag present");
        let text = String::from_utf8(out).expect("utf8");
        assert!(
            text.contains(&format!("<html lang=\"{lang_attr}\" dir=\"{dir_attr}\">")),
            "{language}: {text}"
        );
    }
    // No language, a bare tag and a hostile tag all fall back to en/ltr.
    for (page, language) in [
        (template.as_slice(), None),
        (b"<html><head></head></html>".as_slice(), Some("ar")),
        (template.as_slice(), Some("../../x")),
        (template.as_slice(), Some("")),
    ] {
        let out = inject_language_dir(page, language).expect("html tag present");
        let text = String::from_utf8(out).expect("utf8");
        assert!(text.contains("dir=\""), "{language:?}: {text}");
        if language == Some("ar") {
            assert!(text.contains("<html lang=\"ar\" dir=\"rtl\">"), "{text}");
        } else {
            assert!(text.contains("<html lang=\"en\" dir=\"ltr\">"), "{text}");
        }
    }
    // A page without an `<html>` tag, or not UTF-8, is left alone.
    assert!(inject_language_dir(b"<body>x</body>", Some("ar")).is_none());
    assert!(inject_language_dir(&[0xff, 0xfe], Some("ar")).is_none());
    // Upper-case markup keeps working byte-for-byte outside the values.
    let out = inject_language_dir(b"<HTML LANG=\"en\"><HEAD></HEAD></HTML>", Some("fa"))
        .expect("html tag present");
    let text = String::from_utf8(out).expect("utf8");
    assert!(text.contains("LANG=\"fa\""), "{text}");
    assert!(text.contains("dir=\"rtl\""), "{text}");
}

#[test]
fn m104_s1_launch_page_carries_language_dir_and_standard_meta() {
    let file = PackageFile {
        path: "index.html".to_owned(),
        bytes: Arc::from(
            b"<!doctype html><html lang=\"en\"><head><title>t</title></head><body>x</body></html>"
                .as_slice(),
        ),
    };
    let mut course = minimal_course("t");
    course.language = Some("ar".into());
    let bytes = launch_page_bytes(&file, PackageStandard::Web, &course);
    let text = String::from_utf8(bytes.to_vec()).expect("utf8");
    assert!(text.contains("<html lang=\"ar\" dir=\"rtl\">"), "{text}");
    assert!(
        text.contains("<meta name=\"coursecraft-standard\" content=\"web\">"),
        "{text}"
    );
    course.language = None;
    let bytes = launch_page_bytes(&file, PackageStandard::Web, &course);
    let text = String::from_utf8(bytes.to_vec()).expect("utf8");
    assert!(text.contains("<html lang=\"en\" dir=\"ltr\">"), "{text}");
}

#[test]
fn m90_t5_publish_and_export_scoped_single_slide() {
    let course = Course::from_json(HELLO_COURSE_JSON).expect("hello course");
    let first_id = course.scenes[0].slides[0].id.clone();
    let scoped = course
        .scoped_for_publish(&coursecraft_course::PublishScope::Slide(first_id.clone()))
        .expect("scoped single slide");
    assert_eq!(scoped.play_slide_count(), 1);

    let player_files = fake_player();
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let json = scoped.to_json_compact().expect("compact");
    let input = PackageInput {
        course: &scoped,
        course_json: &json,
        player_files: &player_files,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let web_files = build_package_standard(&input, PackageStandard::Web).expect("web publish");
    assert!(web_files.iter().any(|f| f.path == "index.html"));
    assert!(web_files.iter().any(|f| f.path == "course.json"));

    let scorm_files = build_package_standard(&input, PackageStandard::Scorm(Standard::Scorm12))
        .expect("scorm12 publish");
    assert!(scorm_files.iter().any(|f| f.path == "imsmanifest.xml"));
    let course_json = tr_12_find_text(&scorm_files, "course.json");
    let published: Course = Course::from_json(course_json).expect("published course.json");
    assert_eq!(published.play_slide_count(), 1);
    assert_eq!(published.scenes[0].slides[0].id, first_id);
}

#[test]
fn m90b_6_master_background_and_layout_placeholder_reach_publish() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m90b-6-publish",
        "title": "Publish Master Propagation",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [
            {
                "id": "m1",
                "title": "Parent",
                "background": "#224466",
                "objects": []
            },
            {
                "id": "l1",
                "title": "Title",
                "master": "m1",
                "objects": [
                    {
                        "id": "ph_title",
                        "placeholder": "title",
                        "kind": { "type": "text", "text": "", "style": { "size": 36, "color": "#FFFFFF" } },
                        "frame": { "x": 210, "y": 150, "w": 600, "h": 90 }
                    }
                ]
            }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "master": "l1",
                "objects": [{
                    "id": "ph_title",
                    "kind": { "type": "text", "text": "Slide Title", "style": { "size": 36, "color": "#FFFFFF" } },
                    "frame": { "x": 210, "y": 150, "w": 600, "h": 90 }
                }]
            }]
        }]
    }))
    .expect("valid course");

    let player_files = fake_player();
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };
    let json = course.to_json_compact().expect("compact");
    let input = PackageInput {
        course: &course,
        course_json: &json,
        player_files: &player_files,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let web_files = build_package_standard(&input, PackageStandard::Web).expect("web publish");
    let course_json = tr_12_find_text(&web_files, "course.json");
    let published: Course = Course::from_json(course_json).expect("published course.json");

    let parent = published.master("m1").expect("m1");
    assert_eq!(
        parent.background.as_ref().map(|c| c.0.as_str()),
        Some("#224466")
    );
    let slide = published.slide("s1").expect("s1");
    assert_eq!(published.slide_background(slide).0, "#224466");
    let obj = slide.object("ph_title").expect("ph_title").0;
    assert_eq!(obj.frame.x, 210.0);
    assert_eq!(obj.frame.y, 150.0);
    match &obj.kind {
        coursecraft_course::ObjectKind::Text { text, .. } => assert_eq!(text, "Slide Title"),
        other => panic!("expected text, got {other:?}"),
    }
}

#[test]
fn m100_s15a_publish_embeds_question_only_theme_fonts() {
    struct QuestionFontProvider;
    impl PublishFontProvider for QuestionFontProvider {
        fn lookup_font(&self, _family: &str, _style: FontStyle) -> PublishFontLookup {
            PublishFontLookup::Missing
        }

        fn lookup_font_weighted(
            &self,
            family: &str,
            weight: u16,
            italic: bool,
        ) -> PublishFontLookup {
            PublishFontLookup::Found {
                style: font_style_for(weight >= 600, italic),
                weight: Some(weight),
                bytes: format!("{family}-{weight}-{italic}").into_bytes(),
                extension: "ttf",
            }
        }
    }

    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m100-s15a-pub",
        "title": "Publish Q Fonts",
        "theme": {
            "font": "Lato",
            "font_weight": 400,
            "heading_font": "Montserrat",
            "heading_font_weight": 700
        },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "q1",
                "title": "Q1",
                "objects": [],
                "question": {
                    "kind": "multiple_choice",
                    "prompt": "Question prompt",
                    "choices": [
                        { "id": "a", "text": "One", "correct": true },
                        { "id": "b", "text": "Two", "correct": false }
                    ]
                }
            }]
        }]
    }))
    .expect("valid course");

    let result = auto_embed_fonts(&course, Some(&QuestionFontProvider));
    let faces: Vec<_> = result
        .embedded_files
        .iter()
        .map(|(face, _)| {
            (
                face.family.as_str(),
                face.weight_value(),
                face.style.is_italic(),
            )
        })
        .collect();
    assert!(
        faces.contains(&("Lato", 400, false)),
        "expected Lato 400 embedded: {faces:?}"
    );
    assert!(
        faces.contains(&("Montserrat", 700, false)),
        "expected Montserrat 700 embedded: {faces:?}"
    );

    // Also verify when `heading_font_weight` is omitted (None): before s15a,
    // `used_font_weights` did not emit bold heading_font without an explicit
    // weight or a Text object, so `collect_question_faces` must ensure it is
    // still embedded at default bold weight 700.
    let mut default_weight_course = course;
    default_weight_course.theme.heading_font_weight = None;
    let default_result = auto_embed_fonts(&default_weight_course, Some(&QuestionFontProvider));
    let default_faces: Vec<_> = default_result
        .embedded_files
        .iter()
        .map(|(face, _)| {
            (
                face.family.as_str(),
                face.weight_value(),
                face.style.is_italic(),
            )
        })
        .collect();
    assert!(
        default_faces.contains(&("Lato", 400, false)),
        "expected Lato 400 embedded: {default_faces:?}"
    );
    assert!(
        default_faces.contains(&("Montserrat", 700, false)),
        "expected Montserrat 700 embedded when heading_font_weight is None: {default_faces:?}"
    );
}

#[test]
fn m100_s17c_publish_auto_embeds_svg_fonts_respects_licence_and_warns_missing() {
    fn b64_encode(bytes: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
        for chunk in bytes.chunks(3) {
            let b0 = u32::from(chunk[0]);
            let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
            let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
            let n = (b0 << 16) | (b1 << 8) | b2;
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push(if chunk.len() > 1 {
                TABLE[((n >> 6) & 0x3f) as usize] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                TABLE[(n & 0x3f) as usize] as char
            } else {
                '='
            });
        }
        out
    }

    struct SvgFontProvider;
    impl PublishFontProvider for SvgFontProvider {
        fn lookup_font(&self, family: &str, style: FontStyle) -> PublishFontLookup {
            if family.eq_ignore_ascii_case("EmbedBrand") {
                PublishFontLookup::Found {
                    style,
                    weight: None,
                    bytes: b"embed-brand-ttf".to_vec(),
                    extension: "ttf",
                }
            } else if family.eq_ignore_ascii_case("FallbackFound") {
                PublishFontLookup::Found {
                    style,
                    weight: None,
                    bytes: b"fallback-found-ttf".to_vec(),
                    extension: "ttf",
                }
            } else if family.eq_ignore_ascii_case("RestrictedBrand") {
                PublishFontLookup::Restricted
            } else {
                PublishFontLookup::Missing
            }
        }
    }

    const DM_SERIF: &[u8] =
        include_bytes!("../../../examples/healthy-habits/media/fonts/dm-serif-display-regular.ttf");
    let embedded_b64 = b64_encode(DM_SERIF);
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="200">
            <style>
                @font-face {{ font-family: "SvgEmbedded"; src: url("data:font/ttf;base64,{embedded_b64}"); }}
                @font-face {{ font-family: "BrokenWoff2"; src: url("data:font/woff2;base64,d09GMgAAAAA="); }}
            </style>
            <text x="10" y="20" font-family="EmbedBrand">One</text>
            <text x="10" y="40" font-family="RestrictedBrand">Two</text>
            <text x="10" y="60" font-family="SvgEmbedded">Three</text>
            <text x="10" y="80" font-family="MissingBrand">Four</text>
            <text x="10" y="100" font-family="MissingBeforeFallback, FallbackFound, sans-serif">Five</text>
            <text x="10" y="120" font-family="MissingFirstOnly, MissingSecondOnly, sans-serif">Six</text>
            <text x="10" y="140" font-family="BrokenWoff2">Seven</text>
        </svg>"##
    );

    let mut course = minimal_course("SVG Publish Fonts");
    let mut pic = course.scenes[0].slides[0]
        .objects
        .first()
        .cloned()
        .unwrap_or_else(|| Object {
            former_group: None,
            place: None,
            phone: None,
            button_set: None,
            id: "pic1".into(),
            name: "Picture".into(),
            kind: ObjectKind::Image {
                zoomable: false,
                adjust: None,
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                frame: None,
                crop: None,
                src: "pictures/diagram.svg".into(),
                alt: "Diagram".into(),
                outline: None,
                shape: None,
                compression: None,
            },
            frame: Rect {
                x: 0.0,
                y: 0.0,
                w: 300.0,
                h: 200.0,
            },
            timing: Timing::default(),
            states: Vec::new(),
            initial_state: "normal".into(),
            state_transition_ms: 0,
            entrance: None,
            exit: None,
            motion_paths: Vec::new(),
            emphasis: Vec::new(),
            focus_order: None,
            decorative: false,
            description: None,
            group: None,
            panel: None,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
            opacity: 1.0,
            shadow: None,
            backdrop: None,
            glow: None,
            drag: None,
            locked: false,
            editor_hidden: false,
            placeholder: None,
            stretch: false,
        });
    pic.id = "pic1".into();
    pic.kind = ObjectKind::Image {
        zoomable: false,
        adjust: None,
        reflection: None,
        soft_edge: None,
        effect_3d: None,
        frame: None,
        crop: None,
        src: "pictures/diagram.svg".into(),
        alt: "Diagram".into(),
        outline: None,
        shape: None,
        compression: None,
    };
    course.scenes[0].slides[0].objects.push(pic);

    let media = vec![(
        "pictures/diagram.svg".to_owned(),
        Arc::<[u8]>::from(svg.into_bytes()),
    )];

    let res = crate::auto_embed_fonts_with_media(&course, &media, Some(&SvgFontProvider));

    assert!(
        res.course
            .fonts
            .iter()
            .any(|f| f.family.eq_ignore_ascii_case("EmbedBrand")),
        "EmbedBrand must be embedded"
    );
    assert!(
        res.course
            .fonts
            .iter()
            .any(|f| f.family.eq_ignore_ascii_case("FallbackFound")),
        "FallbackFound must be embedded when MissingBeforeFallback is missing"
    );
    assert!(
        !res.course
            .fonts
            .iter()
            .any(|f| f.family.eq_ignore_ascii_case("RestrictedBrand")),
        "RestrictedBrand must not be embedded"
    );
    assert!(
        !res.course
            .fonts
            .iter()
            .any(|f| f.family.eq_ignore_ascii_case("SvgEmbedded")),
        "SVG-embedded @font-face font must not be re-embedded"
    );

    assert!(
        res.warnings
            .contains(&"Learners without RestrictedBrand will see Inter.".to_owned()),
        "warnings: {:?}",
        res.warnings
    );
    assert!(
        res.warnings
            .contains(&"Learners without MissingBrand will see Inter.".to_owned()),
        "warnings: {:?}",
        res.warnings
    );
    assert!(
        res.warnings
            .contains(&"Learners without MissingFirstOnly will see Inter.".to_owned()),
        "warnings: {:?}",
        res.warnings
    );
    assert!(
        !res.warnings
            .contains(&"Learners without MissingSecondOnly will see Inter.".to_owned()),
        "only the first missing name in a fallback list may warn: {:?}",
        res.warnings
    );
    assert!(
        !res.warnings
            .contains(&"Learners without MissingBeforeFallback will see Inter.".to_owned()),
        "must not warn when a later fallback family was found: {:?}",
        res.warnings
    );
    assert!(
        !res.warnings.iter().any(|w| w.contains("SvgEmbedded")),
        "must not warn for SVG-embedded @font-face font: {:?}",
        res.warnings
    );
    assert!(
        res.warnings
            .contains(&"Learners without BrokenWoff2 will see Inter.".to_owned()),
        "unreadable WOFF2 @font-face must be reported as missing: {:?}",
        res.warnings
    );
    assert!(
        res.warnings
            .contains(&"Font licences are your responsibility.".to_owned()),
        "warnings: {:?}",
        res.warnings
    );
}

#[test]
fn m101_t1a_sidecar_preserved_in_format_and_excluded_from_publish() {
    // Publish half: a transcript sidecar in the media store is never packaged,
    // even when the media callback would happily hand it out.
    let mut course = minimal_course("Sidecar publish");
    let audio: Object = serde_json::from_value(serde_json::json!({
        "id": "aud1", "name": "Narration",
        "kind": { "type": "audio", "src": "n.wav" },
        "frame": { "x": 0, "y": 0, "w": 10, "h": 10 }
    }))
    .expect("audio object");
    course.scenes[0].slides[0].objects.push(audio);
    let player_files = fake_player();
    let course_json = course.to_json().expect("course json");
    let media = |src: &str| -> Option<Arc<[u8]>> {
        match src {
            "n.wav" => Some(Arc::from(b"WAV".as_slice())),
            "n.wav.transcript.json" => Some(Arc::from(b"{}".as_slice())),
            _ => None,
        }
    };
    let input = PackageInput {
        course: &course,
        course_json: &course_json,
        player_files: &player_files,
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    for files in [
        build_package(&input).expect("SCORM package builds"),
        build_package_standard(&input, PackageStandard::Web).expect("Web package builds"),
    ] {
        assert!(
            files.iter().any(|f| f.path.contains("n.wav")),
            "audio itself is packaged: {:?}",
            files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>()
        );
        assert!(
            files.iter().all(|f| !f.path.contains(".transcript.json")),
            "sidecar must not ship: {:?}",
            files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>()
        );
    }
}

// ---------------------------------------------------------------------------
// M104 s5: publish embeds fallback fonts, subset to the glyphs used.
// The fake covering provider returns a real font file from this repo (Lato
// in coursecraft-open-fonts), never a font installed on the test machine.

fn m104_s5_lato_bytes() -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../open-fonts/fonts/lato/regular.ttf"),
    )
    .unwrap()
}

fn m104_s5_course_with_text(text: &str) -> Course {
    let mut course = minimal_course("M104 s5");
    course.tracking.slides_viewed = Some(coursecraft_course::SlidesViewedTracking::All);
    course.scenes[0].slides[0].objects.push(
        serde_json::from_value(serde_json::json!({
            "id": "t1",
            "kind": {"type": "text", "text": text},
            "frame": {"x": 0.0, "y": 0.0, "w": 600.0, "h": 80.0}
        }))
        .unwrap(),
    );
    course
}

#[derive(Clone, Copy, PartialEq)]
enum M104S5CoveringMode {
    Found,
    Restricted,
    Garbage,
}

struct M104S5CoveringProvider {
    mode: M104S5CoveringMode,
    family: String,
}

impl PublishFontProvider for M104S5CoveringProvider {
    fn lookup_font(&self, _family: &str, _style: FontStyle) -> PublishFontLookup {
        PublishFontLookup::Missing
    }

    fn lookup_covering(&self, _ch: char, _prefer: Option<&str>) -> PublishCoveringLookup {
        match self.mode {
            M104S5CoveringMode::Found => PublishCoveringLookup::Found(PublishCoveringFont {
                family: self.family.clone(),
                style: FontStyle::Regular,
                weight: None,
                bytes: Arc::from(m104_s5_lato_bytes()),
                extension: "ttf",
                face_index: 0,
            }),
            M104S5CoveringMode::Restricted => PublishCoveringLookup::Restricted {
                family: self.family.clone(),
            },
            M104S5CoveringMode::Garbage => PublishCoveringLookup::Found(PublishCoveringFont {
                family: self.family.clone(),
                style: FontStyle::Regular,
                weight: None,
                bytes: Arc::from(&b"not a font at all"[..]),
                extension: "ttf",
                face_index: 0,
            }),
        }
    }
}

fn m104_s5_provider(mode: M104S5CoveringMode, family: &str) -> M104S5CoveringProvider {
    M104S5CoveringProvider {
        mode,
        family: family.to_owned(),
    }
}

/// Counting provider for M106 s5: reports nothing installed, so publish
/// must ask once per distinct uncovered character and embed nothing.
struct M106S5CountingProvider {
    covering_calls: std::cell::Cell<usize>,
    covering_all_calls: std::cell::Cell<usize>,
}

impl PublishFontProvider for M106S5CountingProvider {
    fn lookup_font(&self, _family: &str, _style: FontStyle) -> PublishFontLookup {
        PublishFontLookup::Missing
    }

    fn lookup_covering(&self, _ch: char, _prefer: Option<&str>) -> PublishCoveringLookup {
        self.covering_calls.set(self.covering_calls.get() + 1);
        PublishCoveringLookup::Missing
    }

    fn lookup_covering_all(&self, _chars: &[char], _prefer: Option<&str>) -> PublishCoveringLookup {
        self.covering_all_calls
            .set(self.covering_all_calls.get() + 1);
        PublishCoveringLookup::Missing
    }
}

#[test]
fn m106_s5_publish_asks_once_per_distinct_uncovered_char() {
    // 3,000 distinct characters no bundled or course font draws, each
    // written twice: publish tries one whole-run face, then asks per
    // distinct character exactly once, and embeds nothing.
    let mut text: String = (0..3000)
        .filter_map(|i| char::from_u32(0x10f000 + i))
        .collect();
    let doubled = text.clone();
    text.push_str(&doubled);
    let course = m104_s5_course_with_text(&text);
    let provider = M106S5CountingProvider {
        covering_calls: std::cell::Cell::new(0),
        covering_all_calls: std::cell::Cell::new(0),
    };
    let result = auto_embed_fonts_with_media(&course, &[], Some(&provider));
    assert!(result.fallback_files.is_empty());
    assert_eq!(provider.covering_all_calls.get(), 1);
    assert_eq!(provider.covering_calls.get(), 3000);
}

#[test]
fn m104_s5_subset_face_contains_exactly_the_requested_glyphs() {
    use skrifa::MetadataProvider as _;
    use skrifa::raw::TableProvider as _;
    let bytes = m104_s5_lato_bytes();
    let subset = subset_face(&bytes, 0, &['a', 'b', 'z']).expect("subset succeeds");
    assert!(
        subset.len() < bytes.len(),
        "subset is smaller than the face"
    );
    let font = skrifa::FontRef::new(&subset).expect("subset parses");
    let charmap = font.charmap();
    let mapped: Vec<char> = charmap
        .mappings()
        .filter_map(|(cp, _)| char::from_u32(cp))
        .collect();
    assert_eq!(mapped, ['a', 'b', 'z'], "cmap holds exactly the used chars");
    // Glyph 0 (.notdef) is always kept: maxp counts it plus the three glyphs.
    let maxp = font.maxp().expect("subset has a maxp table");
    assert_eq!(maxp.num_glyphs(), 4);
}

#[test]
fn m104_s5_existing_lato_needs_fallback_for_inter_and_chrome() {
    let mut course = m104_s5_course_with_text("ƀ");
    course.fonts.push(FontFace {
        family: "Lato".into(),
        style: FontStyle::Regular,
        weight: None,
        src: "lato.ttf".into(),
        fallback: false,
    });
    let bytes = m104_s5_lato_bytes();
    let result = auto_embed_fonts_with_media(
        &course,
        &[("lato.ttf".into(), Arc::from(bytes.clone()))],
        Some(&m104_s5_provider(M104S5CoveringMode::Found, "Lato")),
    );
    assert_eq!(result.fallback_files.len(), 1);
    assert_inter_draws(&result.course, &result.fallback_files[0].1, "ƀ");
}

fn assert_inter_draws(course: &Course, bytes: &[u8], text: &str) {
    struct Media(Arc<[u8]>);
    impl coursecraft_render::MediaSource for Media {
        fn get(&self, _: &str) -> coursecraft_render::MediaFetch {
            coursecraft_render::MediaFetch::Ready(self.0.clone())
        }
    }
    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    coursecraft_render::install_course_fonts(&ctx, course, &Media(Arc::from(bytes)));
    let id = egui::FontId::new(18.0, egui::FontFamily::Name("inter".into()));
    // Chrome must work immediately, without a per-run system lookup.
    let chrome = egui::FontId::proportional(18.0);
    ctx.run_ui(Default::default(), |_| {})
        .drop_without_applying_deltas();
    ctx.fonts_mut(|fonts| {
        for ch in text.chars() {
            assert!(fonts.has_glyph(&id, ch), "{ch}");
            assert!(fonts.has_glyph(&chrome, ch), "{ch}");
        }
    });
}

#[test]
fn m104_s5_publish_subsets_fallback_for_undrawable_latin_chars() {
    // U+0180/U+0183 are in Lato but no bundled font draws them.
    // Changed expectation (M106 s9, M12): skera subsets keep GPOS/GSUB, so
    // the fallback is subset (not embedded whole) with no warning, at a
    // fraction of the size, keeping the editor's spacing.
    let course = m104_s5_course_with_text("ƀƃ test");
    let provider = m104_s5_provider(M104S5CoveringMode::Found, "Lato");
    let result = auto_embed_fonts(&course, Some(&provider));

    assert_eq!(result.fallback_files.len(), 1, "one fallback face embedded");
    let (face, bytes) = &result.fallback_files[0];
    assert!(face.fallback, "registered as a fallback face");
    assert_inter_draws(&result.course, bytes, "ƀƃ");
    assert!(
        bytes.as_slice() != m104_s5_lato_bytes().as_slice(),
        "subset, not the whole face"
    );
    assert!(
        bytes.len() < m104_s5_lato_bytes().len(),
        "subset is smaller than the whole face"
    );
    assert!(font_has_table(bytes, 0, b"GPOS"), "GPOS survives publish");
    assert!(font_has_table(bytes, 0, b"GSUB"), "GSUB survives publish");
    assert!(
        !result
            .warning_details
            .iter()
            .any(|w| matches!(w, FontWarning::Shaping(_))),
        "no whole-face shaping warning: {:?}",
        result.warning_details
    );
    let font = skrifa::FontRef::new(bytes).expect("whole face parses");
    let mapped: Vec<char> = {
        use skrifa::MetadataProvider as _;
        font.charmap()
            .mappings()
            .filter_map(|(cp, _)| char::from_u32(cp))
            .collect()
    };
    assert!(mapped.contains(&'ƀ') && mapped.contains(&'ƃ'));

    let json = result.course.to_json().unwrap();
    assert!(
        json.contains("\"fallback\": true"),
        "published JSON: {json}"
    );
    assert!(json.contains(&face.src), "published JSON names the file");

    let media = |src: &str| {
        result
            .fallback_files
            .iter()
            .find(|(entry, _)| entry.src == src)
            .map(|(_, bytes)| Arc::<[u8]>::from(bytes.as_slice()))
    };
    let package = build_package(&PackageInput {
        course: &result.course,
        course_json: &json,
        player_files: &fake_player(),
        media: &media,
        transcoder: None,
        progress: None,
        cancel: None,
    })
    .unwrap();
    assert!(
        package
            .iter()
            .any(|file| file.path == format!("media/{}", face.src)),
        "subset fallback face ships in the package"
    );
}

#[test]
fn m104_s5_shaping_guard_preserves_bytes_only() {
    // This fake exercises the decision only. Lato has no Arabic or Indic
    // glyphs, so no character maps into the face: the skera subset has
    // nothing to keep, subsetting fails, and the whole face ships (M106
    // s9: SubsetFailed, not the old shaping guard).
    let course = m104_s5_course_with_text("مرحبا بالعالم नमस्ते दुनिया");
    let provider = m104_s5_provider(M104S5CoveringMode::Found, "Lato");
    let result = auto_embed_fonts(&course, Some(&provider));

    assert_eq!(result.fallback_files.len(), 1);
    let (face, bytes) = &result.fallback_files[0];
    assert!(face.fallback);
    assert_eq!(face.family, "Lato");
    assert_eq!(
        result.warning_details[0],
        FontWarning::SubsetFailed("Lato".into())
    );
    assert_eq!(
        bytes.as_slice(),
        m104_s5_lato_bytes().as_slice(),
        "shaping scripts embed the whole face (the fake's bytes)"
    );
    assert!(
        result
            .warnings
            .iter()
            .any(|w| w.contains("Lato") && w.contains("embedded whole")),
        "whole-face warning reported: {:?}",
        result.warnings
    );
    let json = result.course.to_json().unwrap();
    assert!(json.contains("\"fallback\": true"));
}

#[test]
fn m104_s10_aat_shaping_tables_keep_the_whole_face() {
    // A synthetic table directory holding only `morx` (Apple AAT shaping,
    // as in Geeza Pro) counts as shaping even with no GSUB/GPOS.
    let mut synthetic: Vec<u8> = Vec::new();
    synthetic.extend_from_slice(&[0u8, 1, 0, 0]); // scaler type
    synthetic.extend_from_slice(&1u16.to_be_bytes()); // one table record
    synthetic.extend_from_slice(&[0u8; 6]); // search/range fields
    synthetic.extend_from_slice(b"morx");
    synthetic.extend_from_slice(&[0u8; 12]);
    assert!(font_has_table(&synthetic, 0, b"morx"));
    assert!(!font_has_table(&synthetic, 0, b"GSUB"));
    assert!(font_has_shaping_table(&synthetic, 0));
    for tag in [b"mort", b"kerx", b"GDEF"] {
        let mut bytes = synthetic.clone();
        bytes[12..16].copy_from_slice(tag);
        assert!(
            font_has_shaping_table(&bytes, 0),
            "{} counts as shaping",
            String::from_utf8_lossy(tag)
        );
    }
    let mut plain = synthetic.clone();
    plain[12..16].copy_from_slice(b"XXXX");
    assert!(!font_has_shaping_table(&plain, 0));

    // End to end: rename Lato's GSUB to morx and its GPOS away, and Arabic
    // text still embeds the (renamed) face whole with a Shaping warning.
    let mut bytes = m104_s5_lato_bytes();
    let mut renamed = 0usize;
    for record in bytes[12..].as_chunks_mut::<16>().0.iter_mut() {
        if &record[..4] == b"GSUB" {
            record[..4].copy_from_slice(b"morx");
            renamed += 1;
        } else if &record[..4] == b"GPOS" {
            record[..4].copy_from_slice(b"zzzz");
            renamed += 1;
        }
    }
    assert_eq!(renamed, 2, "GSUB and GPOS records renamed");
    let course = m104_s5_course_with_text("مرحبا بالعالم");
    let mut state = EmbedState::new(&course);
    state.embed_fallback_group(
        PublishCoveringFont {
            family: "Geeza Pro".into(),
            style: FontStyle::Regular,
            weight: None,
            bytes: Arc::from(bytes.clone()),
            extension: "ttf",
            face_index: 0,
        },
        &['\u{0645}', '\u{0631}'],
    );
    assert_eq!(state.fallback_files.len(), 1);
    assert_eq!(
        state.fallback_files[0].1, bytes,
        "embedded whole, not subset"
    );
    assert_eq!(
        state.fallback_warnings,
        [FontWarning::Shaping("Geeza Pro".into())]
    );
}

#[test]
fn m104_s10_one_covering_face_for_the_whole_run_embeds_once() {
    // The s5 fake provider returns the same face for every character, so
    // the s10 batch lookup groups the whole Arabic run into one embed.
    let course = m104_s5_course_with_text("مرحبا بالعالم");
    let provider = m104_s5_provider(M104S5CoveringMode::Found, "Lato");
    let result = auto_embed_fonts(&course, Some(&provider));
    assert_eq!(result.fallback_files.len(), 1, "one fallback face");
    assert!(result.fallback_files[0].0.fallback);
}

#[test]
fn m104_s5_embedding_flags_and_failed_subset() {
    let mut bytes = m104_s5_lato_bytes();
    let record = bytes[12..]
        .as_chunks::<16>()
        .0
        .iter()
        .find(|r| &r[..4] == b"OS/2")
        .unwrap();
    let at = be_u32(record, 8).unwrap() as usize + 8;
    // The middle case changed again with M106 s9 (M12): skera subsets keep
    // GPOS/GSUB, so there is no whole-for-spacing path; a character the
    // face does not map (界 in Lato) makes the subset fail, and the whole
    // face ships with the SubsetFailed warning.
    for (flags, ch, reason) in [
        (0x100u16, 'ƀ', FontWarning::NoSubsetting("Lato".into())),
        (0, '界', FontWarning::SubsetFailed("Lato".into())),
        (2, 'ƀ', FontWarning::Missing("Lato".into())),
    ] {
        bytes[at..at + 2].copy_from_slice(&flags.to_be_bytes());
        let mut state = EmbedState::new(&minimal_course("T"));
        state.embed_fallback_group(
            PublishCoveringFont {
                family: "Lato".into(),
                style: FontStyle::Regular,
                weight: None,
                bytes: Arc::from(bytes.clone()),
                extension: "ttf",
                face_index: 0,
            },
            &[ch],
        );
        if flags == 2 {
            assert!(state.fallback_files.is_empty());
            assert_eq!(state.unembedded_families, ["Lato"]);
        } else {
            assert_eq!(state.fallback_files[0].1, bytes);
            assert_eq!(state.fallback_warnings, [reason]);
        }
    }
}

#[test]
fn m104_s5_marker_and_variable_glyphs_ship() {
    use coursecraft_course::{Action, Event, Trigger, Value, ValueSource, VariableDef};
    let mut course = m104_s5_course_with_text("%word%");
    course.variables.push(VariableDef {
        name: "word".into(),
        value: Value::Text("ƃ".into()),
        random_start: None,
        empty_when_zero: false,
    });
    let slide = &mut course.scenes[0].slides[0];
    if let ObjectKind::Text { paragraphs, .. } = &mut slide.objects[0].kind {
        paragraphs.push(coursecraft_course::Paragraph {
            list: coursecraft_course::ListKind::Bullet,
            bullet: Some("ƀ".into()),
            ..Default::default()
        });
    }
    slide.triggers.push(Trigger {
        action: Action::SetVariable {
            variable: "word".into(),
            op: Default::default(),
            value: Some(ValueSource::Constant(Value::Text("ƈ".into()))),
        },
        when: Event::TimelineStarts { layer: None },
        condition: None,
        disabled: false,
    });
    let result = auto_embed_fonts(
        &course,
        Some(&m104_s5_provider(M104S5CoveringMode::Found, "Lato")),
    );
    assert_eq!(
        coursecraft_media::font_covers_chars(&result.fallback_files[0].1, 0, &['ƀ', 'ƃ', 'ƈ']),
        [true; 3]
    );
}

#[test]
fn m104_s5_restricted_covering_font_is_reported_not_embedded() {
    let course = m104_s5_course_with_text("مرحبا بالعالم");
    let provider = m104_s5_provider(M104S5CoveringMode::Restricted, "Geeza Pro");
    let result = auto_embed_fonts(&course, Some(&provider));

    assert!(result.fallback_files.is_empty());
    assert!(
        result.course.fonts.is_empty(),
        "no fallback face registered: {:?}",
        result.course.fonts
    );
    assert!(
        result
            .warnings
            .iter()
            .any(|w| w == "Learners without Geeza Pro will see Inter."),
        "restricted font reported: {:?}",
        result.warnings
    );
}

#[test]
fn m104_s5_corrupt_covering_font_falls_back_without_failing() {
    let course = m104_s5_course_with_text("ƀ test");
    let provider = m104_s5_provider(M104S5CoveringMode::Garbage, "Broken");
    let result = auto_embed_fonts(&course, Some(&provider));

    assert!(
        result.fallback_files.is_empty(),
        "garbage is never embedded"
    );
    assert!(
        result
            .warnings
            .iter()
            .any(|w| w == "Learners without Broken will see Inter."),
        "corrupt font reported: {:?}",
        result.warnings
    );
}

#[test]
fn m104_s5_latin_only_course_publishes_byte_identical() {
    let course = m104_s5_course_with_text("Hello world, plain Latin text.");
    let provider = m104_s5_provider(M104S5CoveringMode::Found, "Lato");
    let before = course.to_json_compact().unwrap();
    let result = auto_embed_fonts(&course, Some(&provider));

    assert!(result.embedded_files.is_empty());
    assert!(result.fallback_files.is_empty());
    assert!(
        result.warnings.is_empty(),
        "no warnings: {:?}",
        result.warnings
    );
    assert_eq!(result.course.to_json_compact().unwrap(), before);

    let no_media = |_: &str| -> Option<Arc<[u8]>> { None };
    let build = |course: &Course, json: &str| {
        build_package(&PackageInput {
            course,
            course_json: json,
            player_files: &fake_player(),
            media: &no_media,
            transcoder: None,
            progress: None,
            cancel: None,
        })
        .unwrap()
    };
    let after = result.course.to_json_compact().unwrap();
    assert_eq!(build(&result.course, &after), build(&course, &before));
}

#[test]
fn m104_s5_fontface_fallback_round_trips_and_stays_omitted_by_default() {
    let plain = m104_s5_course_with_text("Plain");
    let plain_json = plain.to_json().unwrap();
    assert!(
        !plain_json.contains("fallback"),
        "default omitted: {plain_json}"
    );

    let mut fallback_course = m104_s5_course_with_text("ƀ");
    fallback_course.fonts.push(FontFace {
        family: "Lato".into(),
        style: FontStyle::Regular,
        weight: None,
        src: "fonts/lato-fallback.ttf".into(),
        fallback: true,
    });
    let json = fallback_course.to_json().unwrap();
    assert!(json.contains("\"fallback\": true"), "{json}");
    let loaded = Course::from_json(&json).unwrap();
    assert_eq!(loaded.fonts.len(), 1);
    assert!(loaded.fonts[0].fallback);
}

#[test]
fn hunt0180_publish_same_family_name_skips_fallback() {
    let mut course = m104_s5_course_with_text("ƀ");
    set_lato(&mut course);
    course.fonts.push(FontFace {
        family: "Lato".into(),
        style: FontStyle::Regular,
        weight: None,
        src: "fonts/author-lato.ttf".into(),
        fallback: false,
    });
    let lato = partial_lato('A');
    assert_eq!(
        coursecraft_media::font_covers_chars(&lato, 0, &['ƀ']),
        [false]
    );
    let media = [(
        "fonts/author-lato.ttf".to_owned(),
        Arc::from(lato.as_slice()),
    )];
    let provider = m104_s5_provider(M104S5CoveringMode::Found, "Lato");
    let result = auto_embed_fonts_with_media(&course, &media, Some(&provider));
    assert!(
        !result.fallback_files.is_empty(),
        "a covering face with the same family name as an author face must still be embedded: {:?}",
        result.course.fonts
    );
    assert!(
        result.course.validate().is_empty(),
        "{:?}",
        result.course.validate()
    );
    assert_eq!(
        coursecraft_media::font_covers_chars(&result.fallback_files[0].1, 0, &['ƀ']),
        [true]
    );
    let mut duplicate = course.fonts[0].clone();
    duplicate.src = "fonts/other.ttf".into();
    course.fonts.push(duplicate);
    assert!(
        course
            .validate()
            .iter()
            .any(|issue| issue.message.contains("duplicate font face"))
    );
}

fn set_lato(course: &mut Course) {
    if let coursecraft_course::ObjectKind::Text { style, .. } =
        &mut course.scenes[0].slides[0].objects[0].kind
    {
        style.font = "Lato".into();
    }
}

fn partial_lato(ch: char) -> Vec<u8> {
    use skrifa::MetadataProvider as _;
    let bytes = m104_s5_lato_bytes();
    let gid = skrifa::FontRef::new(&bytes)
        .unwrap()
        .charmap()
        .map(ch)
        .unwrap();
    rebuild_font_with_cmap(&bytes, build_cmap_format12(&[(ch, gid.to_u32())]).unwrap()).unwrap()
}

#[test]
fn complementary_fallback_files_keep_their_family() {
    struct Partial;
    impl PublishFontProvider for Partial {
        fn lookup_font(&self, _: &str, _: FontStyle) -> PublishFontLookup {
            PublishFontLookup::Missing
        }
        fn lookup_covering(&self, ch: char, _: Option<&str>) -> PublishCoveringLookup {
            PublishCoveringLookup::Found(PublishCoveringFont {
                family: "Lato".into(),
                style: FontStyle::Regular,
                weight: None,
                bytes: Arc::from(partial_lato(ch)),
                extension: "ttf",
                face_index: 0,
            })
        }
    }
    let result = auto_embed_fonts(&m104_s5_course_with_text("ƀƃ"), Some(&Partial));
    assert_eq!(result.fallback_files.len(), 2);
    assert!(
        result.course.validate().is_empty(),
        "{:?}",
        result.course.validate()
    );
    let media: Vec<_> = result
        .fallback_files
        .iter()
        .map(|(f, bytes)| (f.src.clone(), Arc::from(bytes.as_slice())))
        .collect();
    assert!(!course_needs_fallback_fonts(&result.course, &media));
}

#[test]
fn hunt0180_publish_missing_covering_font_warns() {
    struct NoCoverage;
    impl PublishFontProvider for NoCoverage {
        fn lookup_font(&self, _family: &str, _style: FontStyle) -> PublishFontLookup {
            PublishFontLookup::Missing
        }
    }
    let course = m104_s5_course_with_text("A\u{10FFFF}");
    for provider in [None, Some(&NoCoverage as &dyn PublishFontProvider)] {
        let result = auto_embed_fonts(&course, provider);
        assert_eq!(
            result
                .warnings
                .iter()
                .filter(|w| w.contains("10FFFF"))
                .count(),
            1
        );
    }
}

#[test]
fn hunt0180_publish_subset_drops_kerning_tables() {
    // Japanese and Latin fonts keep kerning/palt in GPOS. Subsetting drops GPOS,
    // so published text lays out slightly differently from the editor
    // (APNG-diff proof in findings-C: 19k pixels, up to 3 px drift).
    //
    // Changed expectation (M106 s9, M12): skera subsets keep GPOS/GSUB, so
    // the hunter's original assertion stands at the subset level: a raw
    // subset of the face keeps its kerning table, and publish ships that
    // subset (smaller, no whole-face warning) instead of embedding whole.
    let bytes = m104_s5_lato_bytes();
    let subset = subset_face(&bytes, 0, &['a', 'v']).expect("skera subset succeeds");
    assert!(
        font_has_table(&subset, 0, b"GPOS"),
        "subset lost GPOS kerning/shaping table"
    );
    assert!(
        font_has_table(&subset, 0, b"GSUB"),
        "subset lost GSUB shaping table"
    );
    assert!(
        subset.len() < bytes.len(),
        "subset is smaller than the face"
    );

    let mut state = EmbedState::new(&minimal_course("T"));
    state.embed_fallback_group(
        PublishCoveringFont {
            family: "Lato".into(),
            style: FontStyle::Regular,
            weight: None,
            bytes: Arc::from(bytes.clone()),
            extension: "ttf",
            face_index: 0,
        },
        &['a', 'v'],
    );
    assert_eq!(state.fallback_files.len(), 1, "one fallback face embedded");
    let published = &state.fallback_files[0].1;
    assert!(
        font_has_table(published, 0, b"GPOS"),
        "published fallback lost GPOS kerning/shaping table"
    );
    assert_eq!(
        published.as_slice(),
        subset.as_slice(),
        "publish ships the skera subset, spacing tables kept"
    );
    assert!(
        state.fallback_warnings.is_empty(),
        "no warning: {:?}",
        state.fallback_warnings
    );
}

#[test]
fn m106_s6_covering_embedded_font_gets_no_fallback_warning() {
    // A course whose own embedded font already draws the text needs no
    // fallback face and no fallback warning (M106 s6, M17 at publish level).
    let mut course = m104_s5_course_with_text("ƀƃ");
    set_lato(&mut course);
    course.fonts.push(FontFace {
        family: "Lato".into(),
        style: FontStyle::Regular,
        weight: None,
        src: "fonts/author-lato.ttf".into(),
        fallback: false,
    });
    let bytes = m104_s5_lato_bytes();
    let media = [(
        "fonts/author-lato.ttf".to_owned(),
        Arc::from(bytes.as_slice()),
    )];
    let result = auto_embed_fonts_with_media(
        &course,
        &media,
        Some(&m104_s5_provider(M104S5CoveringMode::Found, "Lato")),
    );
    assert!(result.fallback_files.is_empty(), "no fallback face needed");
    assert!(
        result.warnings.is_empty(),
        "no fallback warning for text the embedded font draws: {:?}",
        result.warnings
    );
    let mut mixed_runs = course.clone();
    if let coursecraft_course::ObjectKind::Text { runs, .. } =
        &mut mixed_runs.scenes[0].slides[0].objects[0].kind
    {
        *runs = serde_json::from_value(serde_json::json!([
            {"text": "ƀ"}, {"text": "ƃ", "font": "Inter"}
        ]))
        .unwrap();
    }
    assert_eq!(fallback_chars_needed(&mixed_runs, &media, &[]), ['ƃ']);

    let mut inter = course.scenes[0].slides[0].objects[0].clone();
    inter.id = "inter".into();
    if let coursecraft_course::ObjectKind::Text { style, .. } = &mut inter.kind {
        style.font = "Inter".into();
    }
    course.scenes[0].slides[0].objects.push(inter);
    assert!(course_needs_fallback_fonts(&course, &media));
    course.strings.insert("next".into(), "ƀ".into());
    let result = auto_embed_fonts_with_media(
        &course,
        &media,
        Some(&m104_s5_provider(M104S5CoveringMode::Found, "Lato")),
    );
    assert_eq!(result.fallback_files.len(), 1);
    assert_inter_draws(&result.course, &result.fallback_files[0].1, "ƀƃ");
    course.scenes[0].slides[0].objects.pop();
    assert!(course_needs_fallback_fonts(&course, &media));
}

/// Records weighted covering asks and answers Cyrillic with a regular or
/// bold face of one fake family, by the weight asked for.
struct M108B11Provider {
    asks: std::cell::RefCell<Vec<(Option<String>, u16, bool)>>,
}

impl PublishFontProvider for M108B11Provider {
    fn lookup_font(&self, _family: &str, _style: FontStyle) -> PublishFontLookup {
        PublishFontLookup::Missing
    }

    fn lookup_covering(&self, ch: char, prefer: Option<&str>) -> PublishCoveringLookup {
        self.lookup_covering_weighted(ch, prefer, 400, false)
    }

    fn lookup_covering_weighted(
        &self,
        ch: char,
        prefer: Option<&str>,
        weight: u16,
        italic: bool,
    ) -> PublishCoveringLookup {
        self.asks
            .borrow_mut()
            .push((prefer.map(ToOwned::to_owned), weight, italic));
        if ch != 'Ж' {
            return PublishCoveringLookup::Missing;
        }
        let bold = weight >= 600;
        let bytes = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
                "../open-fonts/fonts/lato/{}.ttf",
                if bold { "bold" } else { "regular" }
            )),
        )
        .unwrap_or_default();
        PublishCoveringLookup::Found(PublishCoveringFont {
            family: "Fake Sans".into(),
            style: if bold {
                FontStyle::Bold
            } else {
                FontStyle::Regular
            },
            weight: Some(if bold { 700 } else { 400 }),
            bytes: Arc::from(bytes),
            extension: "ttf",
            face_index: 0,
        })
    }
}

#[test]
fn m108_b11_published_package_embeds_regular_and_bold_fallbacks() {
    let mut course = m104_s5_course_with_text("ЖЖ");
    if let coursecraft_course::ObjectKind::Text { runs, style, .. } =
        &mut course.scenes[0].slides[0].objects[0].kind
    {
        style.font = "Inter".into();
        *runs = serde_json::from_value(serde_json::json!([
            {"text": "Ж"}, {"text": "Ж", "bold": true}
        ]))
        .unwrap();
    }
    let provider = M108B11Provider {
        asks: std::cell::RefCell::new(Vec::new()),
    };
    let result = auto_embed_fonts(&course, Some(&provider));

    assert_eq!(
        result.fallback_files.len(),
        2,
        "regular and bold fallback faces both embed: {:?}",
        result
            .fallback_files
            .iter()
            .map(|(face, _)| face)
            .collect::<Vec<_>>()
    );
    let mut weights: Vec<u16> = result
        .fallback_files
        .iter()
        .map(|(face, _)| face.weight_value())
        .collect();
    weights.sort_unstable();
    assert_eq!(weights, [400, 700]);
    assert!(
        result.fallback_files.iter().all(|(face, _)| face.fallback),
        "both registered as fallback faces"
    );
    for (_, bytes) in &result.fallback_files {
        assert!(
            coursecraft_media::font_covers_chars(bytes, 0, &['Ж']) == [true],
            "each embedded subset draws the Cyrillic character"
        );
    }
    let asks = provider.asks.borrow();
    assert!(
        asks.iter().any(|(prefer, weight, italic)| {
            prefer.as_deref() == Some("Inter") && *weight == 700 && !*italic
        }),
        "bold text asked for its own family at bold weight: {asks:?}"
    );
    assert!(
        asks.iter().any(|(prefer, weight, italic)| {
            prefer.as_deref() == Some("Inter") && *weight == 400 && !*italic
        }),
        "regular text asked at regular weight: {asks:?}"
    );
}

#[test]
fn m108_b11_multiple_weights_sharing_one_fallback_face_embed_once() {
    struct SharedBoldProvider {
        bytes: Arc<[u8]>,
    }

    impl PublishFontProvider for SharedBoldProvider {
        fn lookup_font(&self, _family: &str, _style: FontStyle) -> PublishFontLookup {
            PublishFontLookup::Missing
        }

        fn lookup_covering(&self, ch: char, prefer: Option<&str>) -> PublishCoveringLookup {
            self.lookup_covering_weighted(ch, prefer, 400, false)
        }

        fn lookup_covering_weighted(
            &self,
            ch: char,
            _prefer: Option<&str>,
            weight: u16,
            italic: bool,
        ) -> PublishCoveringLookup {
            if !matches!(ch, 'А' | 'Б') || weight < 600 || italic {
                return PublishCoveringLookup::Missing;
            }
            PublishCoveringLookup::Found(PublishCoveringFont {
                family: "Shared Sans".into(),
                style: FontStyle::Bold,
                weight: Some(700),
                bytes: Arc::clone(&self.bytes),
                extension: "ttf",
                face_index: 0,
            })
        }
    }

    let mut course = m104_s5_course_with_text("АБ");
    if let coursecraft_course::ObjectKind::Text { runs, style, .. } =
        &mut course.scenes[0].slides[0].objects[0].kind
    {
        style.font = "Inter".into();
        *runs = serde_json::from_value(serde_json::json!([
            {"text": "А", "weight": 600},
            {"text": "Б", "weight": 700}
        ]))
        .unwrap();
    }
    let bytes = include_bytes!("../../open-fonts/fonts/liberation-sans/bold.ttf");
    let provider = SharedBoldProvider {
        bytes: Arc::from(bytes.as_slice()),
    };
    let result = auto_embed_fonts(&course, Some(&provider));
    assert_eq!(
        result.fallback_files.len(),
        1,
        "semibold and bold sharing one 700 face must embed once: {:?}",
        result
            .fallback_files
            .iter()
            .map(|(face, _)| face)
            .collect::<Vec<_>>()
    );
    let (_, subset_bytes) = &result.fallback_files[0];
    assert_eq!(
        coursecraft_media::font_covers_chars(subset_bytes, 0, &['А', 'Б']),
        [true, true],
        "the single subset must cover both 'А' and 'Б'"
    );
}

#[test]
fn m108_b11_legacy_open_sans_publish_asks_for_inter_not_open_sans() {
    let course = m104_s5_course_with_text("Ж");
    assert!(
        course.fonts.is_empty(),
        "course has no Open Sans faces of its own"
    );
    let provider = M108B11Provider {
        asks: std::cell::RefCell::new(Vec::new()),
    };
    let _ = auto_embed_fonts(&course, Some(&provider));
    let asks = provider.asks.borrow();
    assert!(
        !asks.is_empty(),
        "Cyrillic text must query the fallback provider"
    );
    assert!(
        asks.iter()
            .all(|(prefer, _, _)| prefer.as_deref() == Some("Inter")),
        "legacy default Open Sans must ask for Inter, not Open Sans: {asks:?}"
    );
}

#[test]
fn m108_b11_subsetted_ttc_fallback_uses_ttf_extension() {
    let mut face0 = m104_s5_lato_bytes();
    let mut face1 = m104_s5_lato_bytes();
    let header_len = 12u32 + 2 * 4;
    let off0 = header_len;
    let off1 = off0 + face0.len() as u32;
    let shift_offsets = |sfnt: &mut [u8], delta: u32| {
        let num_tables = u16::from_be_bytes([sfnt[4], sfnt[5]]) as usize;
        for i in 0..num_tables {
            let entry = 12 + i * 16;
            let orig = u32::from_be_bytes([
                sfnt[entry + 8],
                sfnt[entry + 9],
                sfnt[entry + 10],
                sfnt[entry + 11],
            ]);
            let shifted = (orig + delta).to_be_bytes();
            sfnt[entry + 8..entry + 12].copy_from_slice(&shifted);
        }
    };
    shift_offsets(&mut face0, off0);
    shift_offsets(&mut face1, off1);
    let mut ttc = Vec::new();
    ttc.extend_from_slice(b"ttcf");
    ttc.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    ttc.extend_from_slice(&2u32.to_be_bytes());
    ttc.extend_from_slice(&off0.to_be_bytes());
    ttc.extend_from_slice(&off1.to_be_bytes());
    ttc.extend_from_slice(&face0);
    ttc.extend_from_slice(&face1);

    let mut state = EmbedState::new(&minimal_course("TTC Subset Ext"));
    state.embed_fallback_group(
        PublishCoveringFont {
            family: "Collection Sans".into(),
            style: FontStyle::Regular,
            weight: Some(400),
            bytes: Arc::from(ttc.as_slice()),
            extension: "ttc",
            face_index: 1,
        },
        &['Ж'],
    );
    assert_eq!(state.fallback_files.len(), 1);
    let (face, subset) = &state.fallback_files[0];
    assert!(subset.len() < ttc.len(), "TTC face was subsetted");
    assert!(!subset.starts_with(b"ttcf"), "subset is a single-face TTF");
    assert!(
        face.src.ends_with(".ttf"),
        "subsetted TrueType face from a .ttc must get a .ttf extension, got {}",
        face.src
    );
    assert_eq!(
        coursecraft_media::font_covers_chars(subset, 0, &['Ж']),
        [true]
    );
}

#[test]
fn m106_s6_large_shaping_font_subsets_without_spacing_warning() {
    // Changed expectation (M106 s9, M12): skera subsets keep GPOS/GSUB, so
    // a large face with shaping tables is subset at any size with no
    // spacing warning; the 8 MiB whole-embed rule is gone.
    let mut bytes = m104_s5_lato_bytes();
    bytes.resize(8 * 1024 * 1024 + 1, 0);
    let mut state = EmbedState::new(&minimal_course("T"));
    state.embed_fallback_group(
        PublishCoveringFont {
            family: "Lato".into(),
            style: FontStyle::Regular,
            weight: None,
            bytes: Arc::from(bytes.clone()),
            extension: "ttf",
            face_index: 0,
        },
        &['\u{0180}'],
    );
    assert_eq!(state.fallback_files.len(), 1);
    let (face, published) = &state.fallback_files[0];
    assert!(face.fallback);
    assert!(
        published.len() < bytes.len(),
        "the oversized face is subset, not embedded whole"
    );
    assert!(
        state.fallback_warnings.is_empty(),
        "no spacing warning: skera keeps the layout tables: {:?}",
        state.fallback_warnings
    );
    assert!(
        font_has_table(published, 0, b"GPOS"),
        "the subset keeps GPOS"
    );
    assert!(
        coursecraft_media::font_covers_chars(published, 0, &['\u{0180}'])[0],
        "the subset still draws the needed character"
    );
}

/// Shape `text` with `bytes` installed as the course's Lato face, through
/// the same egui path the editor uses. Returns (char, advance) per glyph.
fn m106_s9_shaped_glyphs(bytes: &[u8], text: &str) -> Vec<(char, f32)> {
    struct Media(Arc<[u8]>);
    impl coursecraft_render::MediaSource for Media {
        fn get(&self, _: &str) -> coursecraft_render::MediaFetch {
            coursecraft_render::MediaFetch::Ready(self.0.clone())
        }
    }
    let mut course = minimal_course("M106 s9 shaping");
    course.fonts.push(FontFace {
        family: "Lato".into(),
        style: FontStyle::Regular,
        weight: None,
        src: "fonts/test-face.ttf".into(),
        fallback: false,
    });
    let ctx = egui::Context::default();
    coursecraft_render::install_fonts(&ctx);
    coursecraft_render::install_course_fonts(&ctx, &course, &Media(Arc::from(bytes)));
    ctx.run_ui(Default::default(), |_| {})
        .drop_without_applying_deltas();
    let family = coursecraft_render::font::course_weight_family("Lato", 400, false);
    let id = egui::FontId::new(20.0, family);
    ctx.fonts_mut(|fonts| {
        let galley = fonts.layout_job(egui::text::LayoutJob::simple(
            text.to_owned(),
            id,
            egui::Color32::BLACK,
            f32::INFINITY,
        ));
        galley
            .rows
            .iter()
            .flat_map(|row| {
                row.glyphs
                    .iter()
                    .map(|glyph| (glyph.chr, glyph.advance_width))
            })
            .collect()
    })
}

#[test]
fn m106_s9_subset_shapes_like_the_full_face() {
    let bytes = m104_s5_lato_bytes();
    for text in ["fi", "Hello, World!", "To Wa"] {
        checked_subset(&bytes, text);
    }
    let subset = checked_subset(&bytes, "AV");
    // The equality above is only meaningful if the full face kerns: the
    // "AV" pair must be narrower than its parts in both faces.
    for face in [&bytes, &subset] {
        let pair: f32 = m106_s9_shaped_glyphs(face, "AV")
            .iter()
            .map(|(_, advance)| *advance)
            .sum();
        let parts: f32 = m106_s9_shaped_glyphs(face, "A")
            .iter()
            .chain(m106_s9_shaped_glyphs(face, "V").iter())
            .map(|(_, advance)| *advance)
            .sum();
        assert!(pair < parts, "AV kerns ({pair} < {parts})");
    }
}

// egui exposes advances but only the source character. Inspect actual
// glyphs with the same HarfRust shaper before comparing editor layouts.
fn shaped_ids(bytes: &[u8], text: &str) -> Vec<u32> {
    let font = harfrust::FontRef::new(bytes).unwrap();
    let data = harfrust::ShaperData::new(&font);
    let shaper = data.shaper(&font).build();
    let mut buffer = harfrust::UnicodeBuffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    shaper
        .shape(buffer, harfrust::ShapeOptions::new())
        .glyph_infos()
        .iter()
        .map(|g| g.glyph_id)
        .collect()
}

fn checked_subset(bytes: &[u8], text: &str) -> Vec<u8> {
    let mut ids = HashMap::new();
    let subset = subset_with_plan(bytes, 0, &text.chars().collect::<Vec<_>>(), |plan| {
        ids.extend(
            plan.old_to_new_glyph_mapping()
                .map(|(a, b)| (a.to_u32(), b.to_u32())),
        );
    })
    .unwrap();
    let full = shaped_ids(bytes, text);
    assert!(!full.is_empty() && !full.contains(&0));
    let expected: Vec<_> = full.iter().map(|id| ids[id]).collect();
    assert_eq!(shaped_ids(&subset, text), expected, "{text}");
    assert_eq!(
        m106_s9_shaped_glyphs(bytes, text),
        m106_s9_shaped_glyphs(&subset, text)
    );
    subset
}

#[test]
fn m106_s9_complex_scripts() {
    let hindi = include_bytes!("../../open-fonts/fonts/poppins/regular.ttf");
    // Noto Project Authors, OFL 1.1, from craft-libs crates/ui/tests/fonts.
    let arabic = include_bytes!("../tests/fonts/NotoSansArabic-test.ttf");
    for (bytes, text) in [(hindi.as_slice(), "क्षि"), (arabic.as_slice(), "بب")] {
        let isolated: Vec<_> = text
            .chars()
            .flat_map(|ch| shaped_ids(bytes, &ch.to_string()))
            .collect();
        assert_ne!(shaped_ids(bytes, text), isolated);
        checked_subset(bytes, text);
    }
}

#[test]
fn m106_s9_gsub_closure_keeps_the_ligature_glyph() {
    use skrifa::MetadataProvider as _;
    let bytes = m104_s5_lato_bytes();
    let fi = skrifa::FontRef::new(&bytes)
        .unwrap()
        .charmap()
        .map('ﬁ')
        .unwrap();
    assert_eq!(shaped_ids(&bytes, "fi"), [fi.to_u32()]);
    let subset = checked_subset(&bytes, "fi");
    let mut disabled = subset.clone();
    let offset = disabled.windows(4).position(|tag| tag == b"GSUB").unwrap();
    disabled[offset..offset + 4].copy_from_slice(b"NONE");
    assert_eq!(shaped_ids(&disabled, "fi").len(), 2);
}

#[test]
fn m106_s9_subset_keeps_layout_tables_and_is_deterministic() {
    let bytes = m104_s5_lato_bytes();
    let chars = ['a', 'v', 'A', 'V', 'f', 'i', ' '];
    let first = subset_face(&bytes, 0, &chars).expect("skera subset succeeds");
    let second = subset_face(&bytes, 0, &chars).expect("skera subset succeeds again");
    assert_eq!(first, second, "publishing twice gives identical bytes");
    assert!(
        first.len() < bytes.len(),
        "subset ({} bytes) is smaller than the whole face ({} bytes)",
        first.len(),
        bytes.len()
    );
    for tag in [
        b"GPOS", b"GSUB", b"cmap", b"glyf", b"loca", b"hmtx", b"hhea", b"OS/2", b"name", b"post",
        b"maxp", b"head",
    ] {
        assert!(
            font_has_table(&first, 0, tag),
            "subset keeps {}",
            String::from_utf8_lossy(tag)
        );
    }
}

#[test]
fn m106_s9_hostile_and_truncated_fonts_do_not_subset() {
    let bytes = m104_s5_lato_bytes();
    assert_eq!(subset_face(&bytes[..bytes.len() / 2], 0, &['a']), None);
    assert_eq!(subset_face(&bytes[..200], 0, &['a']), None);
    assert_eq!(subset_face(b"not a font at all", 0, &['a']), None);
    assert_eq!(subset_face(&[], 0, &['a']), None);
    assert_eq!(subset_face(&bytes, 0, &[]), None);
}

struct AuthorFont(Vec<u8>);

impl PublishFontProvider for AuthorFont {
    fn lookup_font(&self, _: &str, _: FontStyle) -> PublishFontLookup {
        PublishFontLookup::Found {
            style: FontStyle::Regular,
            weight: None,
            bytes: self.0.clone(),
            extension: "ttf",
        }
    }
}

fn lato_course(text: &str, caps: coursecraft_course::TextCaps) -> Course {
    let mut course = m104_s5_course_with_text(text);
    if let ObjectKind::Text { style, .. } = &mut course.scenes[0].slides[0].objects[0].kind {
        style.font = "Lato".into();
        style.caps = caps;
    }
    course
}

fn assert_lato_layout(bytes: &[u8], displayed: &str) {
    assert!(
        coursecraft_media::font_covers_chars(bytes, 0, &displayed.chars().collect::<Vec<_>>())
            .iter()
            .all(|covered| *covered)
    );
    assert_eq!(
        m106_s9_shaped_glyphs(bytes, displayed),
        m106_s9_shaped_glyphs(&m104_s5_lato_bytes(), displayed)
    );
}

#[test]
fn m106_s9_caps() {
    use coursecraft_course::TextCaps;
    let provider = AuthorFont(m104_s5_lato_bytes());
    for caps in [TextCaps::AllCaps, TextCaps::SmallCaps] {
        for text in ["av", "ß"] {
            let result = auto_embed_fonts(&lato_course(text, caps), Some(&provider));
            let bytes = &result.embedded_files[0].1;
            assert!(bytes.len() < provider.0.len());
            assert_lato_layout(bytes, &text.to_uppercase());
        }
    }
}

#[test]
fn m106_s9_encoded_small_caps() {
    use coursecraft_media::text_metrics::smcp_encoded_char;
    // Give Montserrat's a.sc glyph a private-use encoding, as required
    // by the renderer to draw the alternate at full size.
    let font = include_bytes!("../../open-fonts/fonts/montserrat/regular.ttf");
    let cmap = build_cmap_format12(&[('a', 399), ('\u{e000}', 744)]).unwrap();
    let bytes = rebuild_font_with_cmap(font, cmap).unwrap();
    assert_eq!(smcp_encoded_char(&bytes, 'a'), Some('\u{e000}'));
    let course = lato_course("a", coursecraft_course::TextCaps::SmallCaps);
    let result = auto_embed_fonts(&course, Some(&AuthorFont(bytes.clone())));
    let subset = &result.embedded_files[0].1;
    assert!(subset.len() < bytes.len());
    assert_eq!(smcp_encoded_char(subset, 'a'), Some('\u{e000}'));
}

#[test]
fn m106_s9_runtime_substitutions() {
    use coursecraft_course::{Value, VariableDef};
    use coursecraft_logic::{Input, Player};
    let provider = AuthorFont(m104_s5_lato_bytes());
    for (name, initial, value, expected) in [
        ("score", Value::Number(0.0), Value::Number(-12.5), "-12.5"),
        ("passed", Value::Bool(false), Value::Bool(true), "true"),
        (
            "name",
            Value::Text(String::new()),
            Value::Text("Zoë".into()),
            "Zoë",
        ),
    ] {
        let label = format!("Score %{name}%");
        let mut course = lato_course(&label, Default::default());
        course.variables.push(VariableDef {
            name: name.into(),
            value: initial,
            random_start: None,
            empty_when_zero: false,
        });
        let result = auto_embed_fonts(&course, Some(&provider));
        let bytes = &result.embedded_files[0].1;
        let mut player = Player::new(&result.course).unwrap();
        player.handle(&Input::Start);
        player.handle(&Input::SetVariable {
            variable: name.into(),
            value,
        });
        let displayed = player.display_text(&label);
        assert_eq!(displayed, format!("Score {expected}"));
        assert_lato_layout(bytes, &displayed);
        if name == "name" {
            assert_eq!(bytes, &provider.0);
        } else {
            assert!(bytes.len() < provider.0.len());
        }
    }
    let course = lato_course("%Course.SlideNumber%", Default::default());
    let result = auto_embed_fonts(&course, Some(&provider));
    assert_lato_layout(&result.embedded_files[0].1, "0123456789");
}

fn font_package(course: &Course, media: &[(String, Arc<[u8]>)]) -> Vec<PackageFile> {
    build_package(&PackageInput {
        course,
        course_json: &course.to_json().unwrap(),
        player_files: &fake_player(),
        media: &|src| {
            media
                .iter()
                .find(|(key, _)| key == src)
                .map(|(_, bytes)| bytes.clone())
        },
        transcoder: None,
        progress: None,
        cancel: None,
    })
    .unwrap()
}

#[test]
fn m106_s9_existing_media() {
    let mut course = lato_course("AV", Default::default());
    let src = "fonts/lato.ttf";
    course.fonts.push(FontFace {
        family: "Lato".into(),
        style: FontStyle::Regular,
        weight: None,
        src: src.into(),
        fallback: false,
    });
    let media = [(src.into(), Arc::from(m104_s5_lato_bytes()))];
    let mut files = font_package(&course, &media);
    let zip = zip_package(&files).unwrap();
    assert_eq!(zip, zip_package(&font_package(&course, &media)).unwrap());
    let font = files
        .iter_mut()
        .find(|f| f.path == "media/fonts/lato.ttf")
        .unwrap();
    assert!(font.bytes.len() < media[0].1.len());
    assert_lato_layout(&font.bytes, "AV");
    font.bytes = media[0].1.clone();
    assert!(zip.len() < zip_package(&files).unwrap().len());
    assert_eq!(&*media[0].1, m104_s5_lato_bytes());
    course.resources.push(coursecraft_course::Resource {
        id: "download".into(),
        title: "Font".into(),
        target: coursecraft_course::ResourceTarget::File { src: src.into() },
    });
    assert!(
        font_package(&course, &media)
            .iter()
            .any(|file| file.bytes == media[0].1)
    );
}

#[test]
fn m106_s9_shared_svg() {
    let mut course = lato_course("A", Default::default());
    course.scenes[0].slides[0].objects.push(
        serde_json::from_value(serde_json::json!({
            "id": "logo", "kind": {"type":"image", "src":"logo.svg", "alt":"Logo"},
            "frame":{"x":0,"y":0,"w":100,"h":100}
        }))
        .unwrap(),
    );
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><text x="5" y="50" font-size="40" font-family="Lato">Z</text></svg>"#;
    let mut media = vec![("logo.svg".into(), Arc::from(svg.as_slice()))];
    let provider = AuthorFont(m104_s5_lato_bytes());
    let result = auto_embed_fonts_with_media(&course, &media, Some(&provider));
    let (face, bytes) = &result.embedded_files[0];
    media.push((face.src.clone(), Arc::from(bytes.as_slice())));
    let files = font_package(&result.course, &media);
    let font = files
        .iter()
        .find(|f| f.path == format!("media/{}", face.src))
        .unwrap();
    assert_lato_layout(&font.bytes, "AZ");
    let render = |bytes| {
        coursecraft_media::decode_svg_with_fonts(
            svg,
            (100, 100),
            &Default::default(),
            &coursecraft_media::SvgFontSet {
                course_fonts: vec![bytes],
                ..Default::default()
            },
        )
        .unwrap()
        .pixels
    };
    let original = render(Arc::from(provider.0));
    assert!(original.iter().any(|p| *p != 0));
    assert_eq!(render(font.bytes.clone()), original);
}

#[test]
fn m106_s9_legacy_kern_with_mark_positioning() {
    use skrifa::MetadataProvider as _;
    let mut bytes = include_bytes!("../../open-fonts/fonts/liberation-serif/regular.ttf").to_vec();
    let table = |data: &[u8], tag: &[u8]| {
        let record = data[12..]
            .as_chunks::<16>()
            .0
            .iter()
            .find(|r| &r[..4] == tag)
            .unwrap();
        be_u32(record, 8).unwrap() as usize
    };
    // Empty the GPOS kern feature, leaving both mark features in place.
    let gpos = table(&bytes, b"GPOS");
    let features = gpos + usize::from(be_u16(&bytes, gpos + 6).unwrap());
    assert_eq!(&bytes[features + 2..features + 6], b"kern");
    let kern = features + usize::from(be_u16(&bytes, features + 6).unwrap());
    bytes[kern + 2..kern + 4].fill(0);
    let pair = |data: &[u8]| {
        let cmap = skrifa::FontRef::new(data).unwrap().charmap();
        let gid = |ch| cmap.map(ch).unwrap().to_u32();
        let start = table(data, b"kern") + 18;
        let record = data[start..]
            .as_chunks::<6>()
            .0
            .iter()
            .find(|r| be_u32(&r[..], 0) == Some(gid('A') << 16 | gid('V')))
            .unwrap();
        i16::from_be_bytes([record[4], record[5]])
    };
    assert_eq!(pair(&bytes), -264);
    let course = lato_course("AV", Default::default());
    let author = auto_embed_fonts(&course, Some(&AuthorFont(bytes.clone())));
    let mut state = EmbedState::new(&course);
    state.embed_fallback_group(
        PublishCoveringFont {
            family: "Test".into(),
            style: FontStyle::Regular,
            weight: None,
            bytes: Arc::from(bytes),
            extension: "ttf",
            face_index: 0,
        },
        &['A', 'V'],
    );
    for output in [&author.embedded_files[0].1, &state.fallback_files[0].1] {
        assert_eq!(pair(output), -264);
    }
}

#[test]
fn m106_s9_author_font_subsets_at_publish() {
    let provider = AuthorFont(m104_s5_lato_bytes());
    let mut course = m104_s5_course_with_text("AV fi");
    if let coursecraft_course::ObjectKind::Text { style, .. } =
        &mut course.scenes[0].slides[0].objects[0].kind
    {
        style.font = "Brand".into();
    }
    let result = auto_embed_fonts(&course, Some(&provider));
    let publish_again = auto_embed_fonts(&course, Some(&provider));
    assert_eq!(result.embedded_files.len(), 1, "the Brand face embeds");
    let (_, bytes) = &result.embedded_files[0];
    assert!(
        bytes.len() < m104_s5_lato_bytes().len(),
        "author face is subset, not whole ({} bytes)",
        bytes.len()
    );
    assert!(
        font_has_table(bytes, 0, b"GPOS"),
        "author subset keeps GPOS"
    );
    assert_eq!(
        bytes, &publish_again.embedded_files[0].1,
        "publishing twice gives identical author bytes"
    );
    assert!(
        coursecraft_media::font_covers_chars(bytes, 0, &['A', 'V', 'f', 'i', ' '])
            .iter()
            .all(|covered| *covered),
        "the subset still draws every used character"
    );
}

#[test]
fn m106_s6_validate_and_publish_share_the_same_fallback_answer() {
    // Validate and publish both run this same scan over the same media
    // (the CLI now collects it through one shared function), so they name
    // the same fallback font and reason (M106 s6, M17/L2). The embedded
    // Lato draws ƀ; only the Arabic remainder needs a fallback, named
    // Geeza Pro by the provider in both runs. Changed expectation (M106
    // s9, M12): the fake Geeza bytes are Lato, which maps ƀ in the
    // uncovered set, so the fallback subsets cleanly and neither run
    // warns about a whole-face embed; both runs agree exactly.
    let mut course = m104_s5_course_with_text("ƀ مرحبا");
    course.fonts.push(FontFace {
        family: "Lato".into(),
        style: FontStyle::Regular,
        weight: None,
        src: "fonts/author-lato.ttf".into(),
        fallback: false,
    });
    let bytes = m104_s5_lato_bytes();
    let media = [(
        "fonts/author-lato.ttf".to_owned(),
        Arc::from(bytes.as_slice()),
    )];
    let provider = m104_s5_provider(M104S5CoveringMode::Found, "Geeza Pro");
    let validate_side = auto_embed_fonts_with_media(&course, &media, Some(&provider));
    let publish_side = auto_embed_fonts_with_media(&course, &media, Some(&provider));
    assert_eq!(validate_side.warnings, publish_side.warnings);
    assert_eq!(validate_side.fallback_files.len(), 1);
    assert_eq!(publish_side.fallback_files[0].0.family, "Geeza Pro");
    assert!(
        !validate_side
            .warnings
            .iter()
            .any(|w| w.contains("Geeza Pro")),
        "both runs subset the fallback silently: {:?}",
        validate_side.warnings
    );
    assert!(
        validate_side.fallback_files[0].1.len() < bytes.len(),
        "the shared fallback answer is a subset, not the whole face"
    );
}

#[test]
fn hunt0180_d_valid_long_language_tag_publishes_in_rtl() {
    // A 38-character BCP 47 tag is accepted by the validator (64 cap).
    let tag = "ar-abcdefgh-abcdefgh-abcdefgh-abcdefgh";
    assert_eq!(tag.len(), 38);
    let mut course = minimal_course("Long tag");
    course.language = Some(tag.to_owned());
    assert!(
        coursecraft_course::is_language_tag_valid(tag),
        "the validator accepts this tag"
    );
    let issues = course.validate();
    assert!(
        !issues
            .iter()
            .any(|i| i.path.contains("language")
                && i.severity == coursecraft_course::Severity::Error),
        "validator must not reject the tag: {issues:?}"
    );
    let template =
        b"<!doctype html><html lang=\"en\"><head><title>t</title></head><body>x</body></html>";
    let out = inject_language_dir(template, course.language.as_deref()).expect("html tag");
    let text = String::from_utf8(out).expect("utf8");
    assert!(
        text.contains("dir=\"rtl\"") && text.contains(&format!("lang=\"{tag}\"")),
        "valid Arabic tag must publish its language and rtl direction, got: {text}"
    );
}

#[test]
fn hunt0180_d_explicit_latin_script_publishes_ltr() {
    let template =
        b"<!doctype html><html lang=\"en\"><head><title>t</title></head><body>x</body></html>";
    let rtl = inject_language_dir(template, Some("ar-x-Latn")).unwrap();
    assert!(String::from_utf8(rtl).unwrap().contains("dir=\"rtl\""));
    for tag in ["fa-Latn", "ar-Latn", "ar-aao-Latn"] {
        let out = inject_language_dir(template, Some(tag)).expect("html tag");
        let text = String::from_utf8(out).expect("utf8");
        assert!(
            text.contains("dir=\"ltr\""),
            "{tag} names Latin script, must be ltr, got: {text}"
        );
    }
}

#[test]
fn m112_s2_scorm12_all_omits_masteryscore_and_cmi5_completed_and_passed() {
    use coursecraft_course::{
        QuizSettings, QuizTracking, SlidesViewedTracking, TrackingMode, TrackingSettings,
    };
    use coursecraft_strict_lms::{PackageStandardKind, validate_cmi5_xml, validate_package};

    let player_files = fake_player();
    let no_media = |_src: &str| -> Option<Arc<[u8]>> { None };

    let mut all_course = minimal_course("All Tracking");
    all_course.quiz = Some(QuizSettings {
        passing_percent: 80,
        ..Default::default()
    });
    all_course.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking { slide: None }),
        variable: None,
    };
    let all_json = all_course.to_json_compact().expect("compact");
    let input = PackageInput {
        course: &all_course,
        course_json: &all_json,
        player_files: &player_files,
        media: &no_media,
        transcoder: None,
        progress: None,
        cancel: None,
    };

    let s12 = build_package_standard(&input, PackageStandard::Scorm(Standard::Scorm12))
        .expect("scorm12 all");
    let s12_xml = tr_12_find_text(&s12, "imsmanifest.xml");
    assert!(
        !s12_xml.contains("masteryscore"),
        "SCORM 1.2 ALL with non-quiz rule must omit masteryscore: {s12_xml}"
    );
    assert!(validate_package(PackageStandardKind::Scorm12, &tr_12_strict_files(&s12)).is_empty());

    let cmi5 = build_package_standard(&input, PackageStandard::Xapi(Flavor::Cmi5)).expect("cmi5");
    let cmi5_manifest = tr_12_find_text(&cmi5, "cmi5.xml");
    assert!(
        cmi5_manifest.contains("moveOn=\"CompletedAndPassed\""),
        "{cmi5_manifest}"
    );
    assert!(
        cmi5_manifest.contains("masteryScore=\"0.8\""),
        "{cmi5_manifest}"
    );
    assert!(validate_cmi5_xml(cmi5_manifest).is_empty());
    assert!(validate_package(PackageStandardKind::Cmi5, &tr_12_strict_files(&cmi5)).is_empty());
}
