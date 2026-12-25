//! M110 Part B review (R7) publishing tests: font subsetting across every example course,
//! package size sanity, Word Bank / Matching / Numeric / CorrectAnswer glyph coverage,
//! and literal `%...%` variable values.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use coursecraft_course::Course;
use coursecraft_publish::{
    PackageFile, PackageInput, PackageStandard, build_package_standard_with_folders,
};
use serde_json::json;

fn read_open_font(rel: &str) -> Arc<[u8]> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../open-fonts/fonts")
        .join(rel);
    Arc::from(std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display())))
}

fn font_has_char(bytes: &[u8], ch: char) -> bool {
    use skrifa::MetadataProvider as _;
    let Ok(font) = skrifa::FontRef::new(bytes) else {
        return false;
    };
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

fn strip_media_cuts(course: &mut Course) {
    for slide in course
        .scenes
        .iter_mut()
        .flat_map(|s| s.slides.iter_mut())
        .chain(course.masters.iter_mut())
    {
        for obj in slide
            .objects
            .iter_mut()
            .chain(slide.layers.iter_mut().flat_map(|l| l.objects.iter_mut()))
        {
            match &mut obj.kind {
                coursecraft_course::ObjectKind::Video { cuts, .. }
                | coursecraft_course::ObjectKind::Audio { cuts, .. } => cuts.clear(),
                _ => {}
            }
        }
    }
}

fn publish_web(course: &Course, media_map: &BTreeMap<String, Arc<[u8]>>) -> Vec<PackageFile> {
    let player = dummy_player();
    let media = |src: &str| -> Option<Arc<[u8]>> {
        media_map
            .get(src)
            .or_else(|| src.strip_prefix("media/").and_then(|s| media_map.get(s)))
            .cloned()
    };
    let web_folder = |folder: &str| -> Option<Vec<(String, Arc<[u8]>)>> {
        let prefix = format!("{}/", folder.trim_end_matches('/'));
        let files: Vec<(String, Arc<[u8]>)> = media_map
            .iter()
            .filter(|(k, _)| k.starts_with(&prefix))
            .map(|(k, v)| (k.clone(), Arc::clone(v)))
            .collect();
        (!files.is_empty()).then_some(files)
    };
    let json = course.to_json_compact().expect("serialize");
    match build_package_standard_with_folders(
        &PackageInput {
            course,
            course_json: &json,
            player_files: &player,
            media: &media,
            transcoder: None,
            progress: None,
            cancel: None,
        },
        PackageStandard::Web,
        &web_folder,
    ) {
        Ok(files) => files,
        Err(coursecraft_publish::PublishError::CutEncode { .. }) => {
            let mut copy = course.clone();
            strip_media_cuts(&mut copy);
            let json = copy.to_json_compact().expect("serialize");
            build_package_standard_with_folders(
                &PackageInput {
                    course: &copy,
                    course_json: &json,
                    player_files: &player,
                    media: &media,
                    transcoder: None,
                    progress: None,
                    cancel: None,
                },
                PackageStandard::Web,
                &web_folder,
            )
            .expect("publish web without cuts")
        }
        Err(e) => panic!("publish web: {e}"),
    }
}

#[test]
fn m110_r7_subsetting_word_bank_matching_numeric_and_literal_percent_variable() {
    let font_bytes = read_open_font("source-sans-3/regular.ttf");
    let value = json!({
        "schema_version": 1,
        "id": "r7-subset",
        "title": "Subset",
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
        "variables": [
            { "name": "unused_pct", "value": "Literal %not_a_ref% text" }
        ],
        "scenes": [{
            "id": "sc",
            "title": "S",
            "slides": [
                {
                    "id": "s_wb",
                    "title": "Word Bank",
                    "question": {
                        "kind": "word_bank",
                        "prompt": "Complete:",
                        "choices": [],
                        "word_bank_text": "The {quokka} jumped.",
                        "word_bank_distractors": ["zephyr"]
                    }
                },
                {
                    "id": "s_match",
                    "title": "Match",
                    "question": {
                        "kind": "matching",
                        "prompt": "Pair:",
                        "choices": [],
                        "pairs": [{ "id": "p1", "left": "Oak", "right": "Acorn" }]
                    }
                },
                {
                    "id": "s_num",
                    "title": "Num",
                    "question": {
                        "kind": "numeric",
                        "prompt": "Count:",
                        "choices": [],
                        "numeric_answers": [{ "condition": "between", "value": 1.0, "upper": 5.0 }]
                    }
                }
            ]
        }]
    });
    let course = Course::from_json(&value.to_string()).expect("course");
    let mut media_map = BTreeMap::new();
    media_map.insert(
        "fonts/source-sans-3/regular.ttf".to_owned(),
        Arc::clone(&font_bytes),
    );
    let files = publish_web(&course, &media_map);
    let pub_font = files
        .iter()
        .find(|f| f.path == "media/fonts/source-sans-3/regular.ttf")
        .expect("published font");

    // Font MUST still be subsetted (literal `%not_a_ref%` in variable value must NOT disable subsetting).
    assert!(
        pub_font.bytes.len() < font_bytes.len() / 2,
        "font was not subsetted (got {} bytes vs full {} bytes)",
        pub_font.bytes.len(),
        font_bytes.len()
    );

    // Glyphs from word_bank_text, word_bank_distractors, '_', Matching 'Choose…', and CorrectAnswer
    // must all be present in the subsetted font.
    for ch in ['q', 'k', 'z', 'y', '_', '…', 'C', 'h', 'w'] {
        assert!(
            font_has_char(&pub_font.bytes, ch),
            "published font missing character {ch:?}"
        );
    }
}

struct MapMedia(BTreeMap<String, Arc<[u8]>>);

impl coursecraft_render::media::MediaSource for MapMedia {
    fn get(&self, src: &str) -> coursecraft_render::media::MediaFetch {
        self.0
            .get(src)
            .or_else(|| src.strip_prefix("media/").and_then(|s| self.0.get(s)))
            .map_or(coursecraft_render::media::MediaFetch::Missing, |b| {
                coursecraft_render::media::MediaFetch::Ready(Arc::clone(b))
            })
    }
}

fn load_dir_media(dir: &Path) -> BTreeMap<String, Arc<[u8]>> {
    fn walk(root: &Path, cur: &Path, out: &mut BTreeMap<String, Arc<[u8]>>) {
        let Ok(rd) = std::fs::read_dir(cur) else {
            return;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if path.is_file()
                && let Ok(rel) = path.strip_prefix(root)
                && let Ok(bytes) = std::fs::read(&path)
            {
                let key = rel.to_string_lossy().replace('\\', "/");
                out.insert(key, Arc::from(bytes));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(&dir.join("media"), &dir.join("media"), &mut out);
    out
}

#[test]
fn m110_r7_every_example_course_draws_identical_published_vs_unpublished() {
    let examples_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&examples_dir)
        .expect("read examples")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("course.json").is_file())
        .collect();
    dirs.sort();
    assert!(!dirs.is_empty(), "expected example courses");

    let opts = coursecraft_render::offscreen::RenderOptions {
        width: 640,
        mode: coursecraft_render::offscreen::RenderMode::Player,
        ..Default::default()
    };

    let mut checked_courses = 0usize;
    let mut checked_slides = 0usize;

    for dir in dirs {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let raw_json = std::fs::read_to_string(dir.join("course.json")).expect("read course.json");
        let course =
            Course::from_json(&raw_json).unwrap_or_else(|e| panic!("parse example {name}: {e}"));
        let orig_media = load_dir_media(&dir);

        let files = publish_web(&course, &orig_media);
        let pub_course_file = files
            .iter()
            .find(|f| f.path == "course.json")
            .unwrap_or_else(|| panic!("{name}: missing published course.json"));
        let pub_course = Course::from_json(
            std::str::from_utf8(&pub_course_file.bytes).expect("utf8 course.json"),
        )
        .unwrap_or_else(|e| panic!("{name}: parse published course.json: {e}"));

        let mut pub_media: BTreeMap<String, Arc<[u8]>> = BTreeMap::new();
        for f in &files {
            if let Some(rel) = f.path.strip_prefix("media/") {
                pub_media.insert(rel.to_owned(), Arc::clone(&f.bytes));
            }
        }

        // For slide-designs, verify fonts were subsetted significantly smaller than original.
        if name == "slide-designs" {
            for (k, orig_bytes) in &orig_media {
                if k.starts_with("fonts/")
                    && k.ends_with(".ttf")
                    && let Some(pub_bytes) = pub_media.get(k)
                {
                    assert!(
                        pub_bytes.len() < orig_bytes.len() / 2,
                        "slide-designs font {k} should be subsetted: pub {} vs orig {}",
                        pub_bytes.len(),
                        orig_bytes.len()
                    );
                }
            }
        }

        // Draw every slide of every example course with original vs published (subsetted) media.
        let orig_src = MapMedia(orig_media.clone());
        let pub_src = MapMedia(pub_media.clone());
        for slide in course.slides() {
            let sid = &slide.id;
            let a = coursecraft_render::offscreen::render_slide_rgba_with_provider(
                &course, sid, &opts, &orig_src, None,
            )
            .unwrap_or_else(|e| panic!("{name}/{sid} orig render: {e}"));
            let b = coursecraft_render::offscreen::render_slide_rgba_with_provider(
                &pub_course,
                sid,
                &opts,
                &pub_src,
                None,
            )
            .unwrap_or_else(|e| panic!("{name}/{sid} pub render: {e}"));
            assert_eq!(
                (a.width, a.height),
                (b.width, b.height),
                "{name}/{sid} size mismatch"
            );
            let diff_pixels = a
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .zip(b.pixels.as_chunks::<4>().0)
                .filter(|(p, q)| (0..4).any(|c| p[c].abs_diff(q[c]) > 2))
                .count();
            assert_eq!(
                diff_pixels, 0,
                "{name}/{sid} rendered differently after publish ({diff_pixels} pixels differ)"
            );
            checked_slides += 1;
        }
        checked_courses += 1;
    }

    assert!(
        checked_courses >= 10,
        "expected >=10 example courses, got {checked_courses}"
    );
    assert!(
        checked_slides >= 30,
        "expected >=30 slides rendered, got {checked_slides}"
    );
}
