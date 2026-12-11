//! Editor frame-time measurements on a 300-slide course. Ignored by default:
//! timings only mean something in a release build. Run with
//! `cargo test --release -p coursecraft-ui-egui perf_tests -- --ignored --nocapture`.
//! Budgets: idle frame at most 16 ms, interaction frame at most 33 ms.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::canvas;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::{Event, Key, Modifiers, RawInput, pos2};

const SLIDES: usize = 300;
const SUITE: &str = "editor";

/// Deterministic pixel source for the PNG writer below, copied from the
/// big-course test so these pictures really have to be decoded by the editor.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 11
    }
    fn fill(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let bytes = self.next().to_le_bytes();
            for (d, s) in chunk.iter_mut().zip(bytes) {
                *d = s;
            }
        }
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *slot = c;
    }
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc = table[((crc ^ u32::from(b)) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
}

/// A valid RGB PNG of random pixels in stored (uncompressed) deflate blocks.
fn random_png(rng: &mut Lcg, side: usize) -> Vec<u8> {
    random_png_rect(rng, side, side)
}

/// A valid RGB PNG of deterministic pixels with arbitrary dimensions.
fn distinct_png(seed: u64, width: usize, height: usize) -> Vec<u8> {
    let mut rng = Lcg(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(1));
    random_png_rect(&mut rng, width, height)
}

fn random_png_rect(rng: &mut Lcg, width: usize, height: usize) -> Vec<u8> {
    let stride = width * 3 + 1;
    let mut raw = vec![0u8; height * stride];
    rng.fill(&mut raw);
    for row in raw.chunks_mut(stride) {
        if let Some(first) = row.first_mut() {
            *first = 0; // filter: none
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut blocks = raw.chunks(65535).peekable();
    while let Some(b) = blocks.next() {
        z.push(u8::from(blocks.peek().is_none()));
        z.extend_from_slice(&(b.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
        z.extend_from_slice(b);
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(width as u32).to_be_bytes());
    ihdr.extend_from_slice(&(height as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut png, b"IHDR", &ihdr);
    chunk(&mut png, b"IDAT", &z);
    chunk(&mut png, b"IEND", &[]);
    png
}

/// Where the timing suites append their machine-readable results. Never panics:
/// if the target folder cannot be found or written, the run just has no TSV row.
fn results_path() -> Option<PathBuf> {
    let target = if let Ok(dir) = std::env::var("CARGO_TARGET_DIR") {
        if dir.is_empty() {
            None
        } else {
            Some(PathBuf::from(dir))
        }
    } else {
        None
    }
    .or_else(|| {
        let mut here = Path::new(env!("CARGO_MANIFEST_DIR"));
        loop {
            if here.join("Cargo.toml").is_file() && here.join("target").is_dir() {
                return Some(here.join("target"));
            }
            here = here.parent()?;
        }
    })?;
    let dir = target.join("perf");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("results.tsv"))
}

fn append_tsv(stage: &str, median_ms: f64, p95_ms: f64, budget_ms: f64, note: &str) {
    use std::io::Write;
    let Some(path) = results_path() else {
        return;
    };
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    else {
        return;
    };
    let _ = writeln!(
        file,
        "{SUITE}\t{stage}\t{median_ms:.3}\t{p95_ms:.3}\t{budget_ms}\t{note}"
    );
}

/// Interpolated q-th value of an already sorted slice.
fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let index = q * (sorted.len() - 1) as f64;
    let lo = index.floor() as usize;
    let hi = index.ceil() as usize;
    if lo == hi {
        sorted[lo]
    } else {
        sorted[lo] + (sorted[hi] - sorted[lo]) * (index - lo as f64)
    }
}

/// Current resident memory in MB (0 off unix, where neither `/proc/self/statm`
/// nor `ps` is available).
fn rss_mb() -> f64 {
    #[cfg(target_os = "linux")]
    if let Ok(statm) = std::fs::read_to_string("/proc/self/statm")
        && let Some(pages) = statm
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<f64>().ok())
        && pages > 0.0
    {
        return (pages * 4096.0) / 1_048_576.0;
    }
    let pid = std::process::id().to_string();
    std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.trim().parse::<f64>().ok())
        .map_or(0.0, |k| k / 1024.0)
}

/// The same shape as the big-course speed test (`slides_count` slides across 10 scenes).
/// The pictures name files the editor does not have, which stubs the media out.
fn big_course_n(slides_count: usize) -> Course {
    let mut scenes = Vec::new();
    let per_scene = slides_count.div_ceil(10).max(1);
    for scene in 0..10 {
        let start = scene * per_scene;
        let end = ((scene + 1) * per_scene).min(slides_count);
        if start >= end {
            continue;
        }
        let mut slides = Vec::new();
        for n in start..end {
            let target = if n + 1 < slides_count {
                "\"next\"".to_string()
            } else {
                "{\"id\":\"s-0\"}".to_string()
            };
            let extra = if n % 10 == 0 {
                format!(
                    r#","layers":[{{"id":"lay{n}","name":"Hint","objects":[{{"id":"lt{n}","kind":{{"type":"text","text":"A hint, teh."}},"frame":{{"x":300,"y":200,"w":500,"h":100}}}}]}}],
                    "question":{{"kind":"multiple_choice","prompt":"Pick","choices":[{{"id":"a","text":"Wrong"}},{{"id":"b","text":"Right","correct":true}}],"points":10,"attempts":2}}"#
                )
            } else {
                String::new()
            };
            slides.push(format!(
                r##"{{"id":"s-{n}","title":"Slide {n}","duration_ms":3000,"objects":[
                {{"id":"t{n}","kind":{{"type":"text","text":"Slide {n} title","style":{{"size":44,"bold":true}}}},"frame":{{"x":60,"y":40,"w":1100,"h":80}}}},
                {{"id":"a{n}","kind":{{"type":"text","text":"First paragraph of body text."}},"frame":{{"x":60,"y":140,"w":500,"h":160}}}},
                {{"id":"b{n}","kind":{{"type":"text","text":"Second paragraph of body text."}},"frame":{{"x":60,"y":320,"w":500,"h":160}}}},
                {{"id":"p{n}","kind":{{"type":"image","src":"img/p{n}.png","alt":"Test picture"}},"frame":{{"x":600,"y":140,"w":560,"h":340}}}},
                {{"id":"h{n}","kind":{{"type":"shape","shape":"rounded_rectangle","fill":"#2E8B57"}},"frame":{{"x":60,"y":520,"w":200,"h":80}}}},
                {{"id":"btn{n}","kind":{{"type":"button","label":"Next"}},"frame":{{"x":1000,"y":600,"w":200,"h":60}}}}],
                "triggers":[{{"action":{{"action":"jump_to_slide","target":{target}}},"when":{{"event":"click","object":"btn{n}"}}}}]{extra}}}"##
            ));
        }
        scenes.push(format!(
            r#"{{"id":"sc{scene}","title":"Scene {scene}","slides":[{}]}}"#,
            slides.join(",")
        ));
    }
    let json = format!(
        r#"{{"schema_version":1,"id":"big","title":"Big","slide_size":{{"w":1280,"h":720}},"scenes":[{}]}}"#,
        scenes.join(",")
    );
    Course::from_json(&json).expect("the generated big course parses")
}

fn big_course() -> Course {
    big_course_n(SLIDES)
}

/// A ~2,000-character paragraph with a few misspellings for the typing stage.
fn paragraph_with_typos() -> String {
    let sentence = "This paragraf describes how the teh team recieves an adress and then reviews the adress again before the recieve deadline, while the quick brown fox jumps over the lazy dog and the editors check every detail for the next release. ";
    let mut text = String::new();
    while text.len() < 2_000 {
        text.push_str(sentence);
    }
    text.truncate(2_000);
    text
}

/// A one-slide course holding the long paragraph on a text object.
fn typing_course(text: &str) -> Course {
    let json = format!(
        r##"{{"schema_version":1,"id":"typing","title":"Typing","slide_size":{{"w":1280,"h":720}},"scenes":[{{"id":"sc0","title":"Scene 0","slides":[{{"id":"s-type","title":"Type","objects":[{{"id":"txt","kind":{{"type":"text","text":"{text}","style":{{"size":18}}}},"frame":{{"x":60,"y":40,"w":1100,"h":600}}}}]}}]}}]}}"##
    );
    Course::from_json(&json).expect("the generated typing course parses")
}

/// One frame with events, timed through layout and tessellation.
fn timed(h: &mut TestHarness, events: Vec<Event>) -> Duration {
    let raw = RawInput {
        screen_rect: Some(h.screen_rect),
        events,
        ..Default::default()
    };
    let t = Instant::now();
    let output = h.ctx.run_ui(raw, |ui| {
        let _ = h.editor.show(ui);
    });
    let _meshes = h
        .ctx
        .tessellate(output.shapes.clone(), output.pixels_per_point);
    let took = t.elapsed();
    output.drop_without_applying_deltas();
    took
}

fn report_note(name: &str, budget_ms: f64, samples: &[Duration], note: &str) -> f64 {
    let mut ms: Vec<f64> = samples.iter().map(|d| d.as_secs_f64() * 1000.0).collect();
    ms.sort_by(f64::total_cmp);
    let median = percentile(&ms, 0.5);
    let p95 = percentile(&ms, 0.95);
    println!(
        "| {name:<32} | median {median:>7.2} ms | p95 {p95:>7.2} ms | budget {budget_ms} ms | {note}"
    );
    append_tsv(name, median, p95, budget_ms, note);
    p95
}

fn report(name: &str, budget_ms: f64, samples: &[Duration]) -> f64 {
    report_note(name, budget_ms, samples, "")
}

/// A stage with a single measurement (open, save, first frame): median and p95
/// are the same number.
fn report_one(name: &str, budget_ms: f64, took: Duration, note: &str) {
    let ms = took.as_secs_f64() * 1000.0;
    println!("| {name:<32} | {ms:>9.2} ms | budget {budget_ms} ms | {note}");
    append_tsv(name, ms, ms, budget_ms, note);
}

#[test]
#[ignore = "timing test: run in release with --ignored --nocapture"]
fn editor_frame_times_on_a_300_slide_course() {
    let mut h = TestHarness::new(big_course());
    h.editor.selection.slide = "s-0".into();
    for _ in 0..5 {
        h.idle_frame();
    }

    let idle: Vec<_> = (0..60).map(|_| timed(&mut h, Vec::new())).collect();
    report("idle", 16.0, &idle);

    let select: Vec<_> = (0..60)
        .map(|i| {
            h.editor.selection.slide = format!("s-{}", 150 + i % 2);
            timed(&mut h, Vec::new())
        })
        .collect();
    report("select slide 150", 33.0, &select);

    let list_pos = h
        .find_text_containing("Slide 1")
        .unwrap_or(pos2(90.0, 400.0));
    h.frame(vec![Event::PointerMoved(list_pos)]);
    let scroll: Vec<_> = (0..60)
        .map(|i| {
            let dy = if i % 2 == 0 { -240.0 } else { 240.0 };
            timed(
                &mut h,
                vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, dy),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Modifiers::NONE,
                }],
            )
        })
        .collect();
    report("scroll slide list", 33.0, &scroll);

    // Typing: focus the button label field in Properties, then type a letter a frame.
    h.editor.selection.slide = "s-150".into();
    h.editor.selection.object = Some("btn150".into());
    for _ in 0..3 {
        h.idle_frame();
    }
    let rect = h.editor.ui.properties.btn_label_rect;
    assert!(rect.is_some(), "the button label field should be laid out");
    if let Some(rect) = rect {
        h.click_at(rect.center());
    }
    let typing: Vec<_> = (0..60)
        .map(|_| {
            timed(
                &mut h,
                vec![
                    Event::Text("x".into()),
                    Event::Key {
                        key: Key::X,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    },
                ],
            )
        })
        .collect();
    report("typing in a text field", 33.0, &typing);
}

#[test]
#[ignore = "timing test: run in release with --ignored --nocapture"]
fn type_on_canvas_with_spell_check() {
    let paragraph = paragraph_with_typos();
    let mut h = TestHarness::new(typing_course(&paragraph));
    h.editor.set_spell_preferences(true, Vec::new());
    h.editor.selection.slide = "s-type".into();
    h.editor.ui.inline_edit = Some(canvas::InlineEdit {
        slide: "s-type".into(),
        object: "txt".into(),
        buffer: paragraph.clone(),
        original: paragraph.clone(),
        is_button: false,
        is_shape: false,
        cell: None,
        just_entered: true,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: 0,
        state_name: None,
        extra_id: None,
    });
    // First frame selects all and focuses, the second clears `just_entered`,
    // then one arrow key collapses the selection to the end of the paragraph.
    h.idle_frame();
    h.idle_frame();
    h.press(Key::ArrowRight, Modifiers::NONE);
    let samples: Vec<_> = (0..60)
        .map(|_| timed(&mut h, vec![Event::Text("x".into())]))
        .collect();
    assert!(
        h.editor
            .ui
            .inline_edit
            .as_ref()
            .is_some_and(|edit| edit.buffer.len() > paragraph.len()),
        "typing one letter per frame should grow the in-place buffer"
    );
    report("type on canvas with spell check", 33.0, &samples);
}

#[test]
#[ignore = "timing test: run in release with --ignored --nocapture"]
fn check_spelling_whole_course() {
    let mut h = TestHarness::new(big_course());
    h.editor.selection.slide = "s-0".into();
    let t = Instant::now();
    crate::spell_check::open(&mut h.editor);
    h.idle_frame();
    report_one("check spelling, open", 250.0, t.elapsed(), "");

    let mut steps = Vec::new();
    for _ in 0..20 {
        let index = h.editor.ui.spell_check.index;
        let t = Instant::now();
        crate::spell_check::ignore_issue(&mut h.editor, index, false);
        h.idle_frame();
        steps.push(t.elapsed());
    }
    report_note("check spelling, ignore step", 33.0, &steps, "20 issues");
}

const INTERACTION_KINDS: &[&str] = &[
    "tabs",
    "accordion",
    "flip_cards",
    "hotspot_reveal",
    "process_steps",
    "timeline",
    "reveal_grid",
    "scenario_choice",
];

#[test]
#[ignore = "timing test: run in release with --ignored --nocapture"]
fn insert_interaction_and_undo() {
    let mut h = TestHarness::new(big_course());
    h.editor.selection.slide = "s-150".into();
    h.idle_frame();
    let mut samples = Vec::new();
    for kind in INTERACTION_KINDS {
        let t = Instant::now();
        let inserted = h.editor.run(
            "interaction.insert",
            serde_json::json!({ "slide": "s-150", "kind": kind }),
        );
        assert!(inserted.is_some(), "insert {kind} should succeed");
        let _ = h.editor.run("edit.undo", serde_json::json!({}));
        samples.push(t.elapsed());
    }
    report_note("insert interaction + undo", 100.0, &samples, "8 kinds");
}

#[test]
#[ignore = "timing test: run in release with --ignored --nocapture"]
fn undo_redo_move() {
    let mut h = TestHarness::new(big_course());
    h.editor.selection.slide = "s-150".into();
    h.editor.selection.object = Some("t150".into());
    h.idle_frame();
    let key = |pressed| Event::Key {
        key: Key::ArrowRight,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let mut samples = Vec::new();
    for _ in 0..30 {
        let t = Instant::now();
        let _ = timed(&mut h, vec![key(true)]);
        let _ = timed(&mut h, vec![key(false)]);
        let _ = h.editor.run("edit.undo", serde_json::json!({}));
        let _ = h.editor.run("edit.redo", serde_json::json!({}));
        samples.push(t.elapsed());
    }
    let x = h
        .editor
        .session
        .course
        .slide("s-150")
        .and_then(|slide| slide.object("t150"))
        .map(|(object, _)| object.frame.x);
    assert!(x.is_some_and(|x| x > 60.0), "the redone move should stick");
    report_note("undo / redo move", 33.0, &samples, "30 cycles");
}

#[test]
#[ignore = "timing test: run in release with --ignored --nocapture"]
fn visit_every_slide() {
    let mut h = TestHarness::new(big_course());
    let rss_before = rss_mb();
    let mut samples = Vec::new();
    for n in 0..SLIDES {
        h.editor.selection.slide = format!("s-{n}");
        samples.push(timed(&mut h, Vec::new()));
    }
    let rss_after = rss_mb();
    report_note(
        "visit every slide",
        33.0,
        &samples,
        &format!("rss {rss_before:.0} -> {rss_after:.0} MB"),
    );
}

#[test]
#[ignore = "timing test: run in release with --ignored --nocapture"]
fn first_frame() {
    let t = Instant::now();
    let mut h = TestHarness::new(big_course());
    let _ = h.frame(Vec::new());
    report_one("first frame", 500.0, t.elapsed(), "");
}

/// The same 300-slide course, but with a real 1280×720 PNG behind every
/// picture. The source bytes are shared between slides (one decode per slide
/// still happens, because each slide has its own cache key), so the resident
/// memory this stage records is decoded textures, not PNG bytes.
#[test]
#[ignore = "timing test: run in release with --ignored --nocapture"]
fn visit_every_slide_with_real_pictures() {
    let mut h = TestHarness::new(big_course());
    let png = Arc::from(random_png(&mut Lcg(0x5EED), 1280));
    let media: Vec<_> = (0..SLIDES)
        .map(|n| (format!("img/p{n}.png"), Arc::clone(&png)))
        .collect();
    h.editor.set_media(media);
    let rss_before = rss_mb();
    let mut samples = Vec::new();
    for n in 0..SLIDES {
        h.editor.selection.slide = format!("s-{n}");
        samples.push(timed(&mut h, Vec::new()));
    }
    let rss_after = rss_mb();
    let pictures = h.editor.media_cache.decoded_picture_count();
    let media_mib = h.editor.media_cache.total_bytes() as f64 / (1024.0 * 1024.0);
    report_note(
        "visit every slide, real pictures",
        33.0,
        &samples,
        &format!(
            "rss {rss_before:.0} -> {rss_after:.0} MB, media {media_mib:.1} MiB, {pictures} decoded pictures"
        ),
    );
}

/// PF-05: 300-slide low-end benchmark with distinct 1280×720 PNGs, linear-gradient
/// shapes, and overflowing `Autofit::Shrink` text boxes under a 64 MiB media ceiling.
#[test]
#[ignore = "timing test: run in release with --ignored --nocapture"]
fn low_end_lite_mode_300_slides() {
    const DISTINCT_IMAGES: usize = 31;
    let mut scenes = Vec::with_capacity(10);
    for scene in 0..10 {
        let mut slides = Vec::with_capacity(30);
        for n in scene * 30..(scene + 1) * 30 {
            slides.push(format!(
                r##"{{"id":"s-{n}","title":"Slide {n}","duration_ms":3000,"objects":[
                {{"id":"t{n}","kind":{{"type":"text","text":"Slide {n} overflowing text block with repeated words so autofit shrink always searches for a smaller font size inside this compact frame. Additional copy to guarantee overflow across multiple lines.","style":{{"size":24}},"autofit":"shrink"}},"frame":{{"x":60,"y":40,"w":320,"h":60}}}},
                {{"id":"p{n}","kind":{{"type":"image","src":"img/p{n}.png","alt":"Slide {n} picture"}},"frame":{{"x":420,"y":120,"w":640,"h":360}}}},
                {{"id":"g{n}","kind":{{"type":"shape","shape":"rounded_rectangle","fill":"#2E8B57","fill_style":{{"type":"linear","angle":45.0,"stops":[{{"position":0.0,"color":"#1D4ED8"}},{{"position":1.0,"color":"#10B981"}}]}}}},"frame":{{"x":60,"y":520,"w":240,"h":90}}}}]}}"##
            ));
        }
        scenes.push(format!(
            r#"{{"id":"sc{scene}","title":"Scene {scene}","slides":[{}]}}"#,
            slides.join(",")
        ));
    }
    let json = format!(
        r#"{{"schema_version":1,"id":"low-end-300","title":"Low-End 300","slide_size":{{"w":1280,"h":720}},"scenes":[{}]}}"#,
        scenes.join(",")
    );
    let course = Course::from_json(&json).expect("low-end 300-slide course parses");
    let distinct_pngs: Vec<Arc<[u8]>> = (0..DISTINCT_IMAGES)
        .map(|seed| Arc::from(distinct_png(seed as u64 + 1, 1280, 720)))
        .collect();
    let media: Vec<(String, Arc<[u8]>)> = (0..SLIDES)
        .map(|n| {
            (
                format!("img/p{n}.png"),
                Arc::clone(&distinct_pngs[n % DISTINCT_IMAGES]),
            )
        })
        .collect();

    let mut h = TestHarness::new(course);
    h.editor.set_media(media);
    h.editor
        .set_performance_mode(coursecraft_render::PerformanceMode::Lite);

    let mut samples = Vec::with_capacity(60);
    for step in 0..60 {
        let slide_idx = step * 5;
        h.editor.selection.slide = format!("s-{slide_idx}");
        samples.push(timed(&mut h, Vec::new()));
    }
    assert!(
        h.editor.media_cache.total_bytes() <= 64 * 1024 * 1024,
        "Lite mode media cache must stay within 64 MiB ceiling, got {} bytes",
        h.editor.media_cache.total_bytes()
    );
    let media_mib = h.editor.media_cache.total_bytes() as f64 / (1024.0 * 1024.0);
    let undo_kib = h.editor.session.undo_estimated_bytes() as f64 / 1024.0;
    report_note(
        "low-end lite 300 slides",
        33.0,
        &samples,
        &format!("media {media_mib:.1} MiB, undo {undo_kib:.1} KiB"),
    );
}

/// A small ceiling keeps the editor cache bounded while walking 100 slides
/// with different pictures, and a slide revisited later still shows its image.
#[test]
fn picture_budget_bounds_editor_cache() {
    let mut h = TestHarness::new(big_course());
    let png = Arc::from(random_png(&mut Lcg(0x5EED), 8));
    let media: Vec<_> = (0..100)
        .map(|n| (format!("img/p{n}.png"), Arc::clone(&png)))
        .collect();
    h.editor.set_media(media);
    h.editor.media_cache.set_picture_budget(20 * 8 * 8 * 4);

    for n in 0..100 {
        h.editor.selection.slide = format!("s-{n}");
        h.idle_frame();
        let count = h.editor.media_cache.decoded_picture_count();
        assert!(
            count <= 20,
            "cache grew to {count} picture entries on slide {n}"
        );
    }
    assert!(h.editor.media_cache.is_loaded_image("img/p99.png"));
    assert!(h.editor.media_cache.texture_id("img/p99.png").is_some());

    h.editor.selection.slide = "s-0".into();
    h.idle_frame();
    assert!(h.editor.media_cache.is_loaded_image("img/p0.png"));
    assert!(h.editor.media_cache.texture_id("img/p0.png").is_some());
    assert!(h.editor.media_cache.decoded_picture_count() <= 20);
}

/// M50 s7: Command Search keystroke latency on a 300-slide × 50-object course
/// (15,000 objects total) must stay under one 16 ms frame in release mode.
#[test]
#[ignore = "timing test: run in release with --ignored --nocapture"]
fn m50_s7_command_search_300_slides_50_objects_under_16ms() {
    let mut scenes = Vec::with_capacity(10);
    for scene in 0..10 {
        let mut slides = Vec::with_capacity(30);
        for n in scene * 30..(scene + 1) * 30 {
            let mut objs = Vec::with_capacity(50);
            for k in 0..50 {
                let x = (k % 10) * 110 + 40;
                let y = (k / 10) * 120 + 40;
                objs.push(format!(
                    r##"{{"id":"o-{n}-{k}","name":"Obj {n}-{k}","kind":{{"type":"shape","shape":"rectangle","fill":"#3B82F6"}},"frame":{{"x":{x},"y":{y},"w":90,"h":80}}}}"##
                ));
            }
            slides.push(format!(
                r#"{{"id":"s-{n}","title":"Slide {n}","duration_ms":3000,"objects":[{}]}}"#,
                objs.join(",")
            ));
        }
        scenes.push(format!(
            r#"{{"id":"sc{scene}","title":"Scene {scene}","slides":[{}]}}"#,
            slides.join(",")
        ));
    }
    let json = format!(
        r#"{{"schema_version":1,"id":"cs-300x50","title":"CS 300x50","slide_size":{{"w":1280,"h":720}},"scenes":[{}]}}"#,
        scenes.join(",")
    );
    let course = Course::from_json(&json).expect("300x50 course parses");
    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "s-0".into();
    for _ in 0..3 {
        h.idle_frame();
    }

    h.editor.ui.command_search.open_fresh();
    h.idle_frame();

    let mut samples = Vec::new();
    for query in ["align", "slide 250", "obj", "duplicate", "theme", "o-0-49"] {
        h.editor.ui.command_search.query.clear();
        for ch in query.chars() {
            samples.push(timed(&mut h, vec![Event::Text(ch.to_string())]));
        }
        assert_eq!(
            h.editor.ui.command_search.query, query,
            "Command Search input must stay focused and receive every keystroke"
        );
    }

    let p95 = report("command search 300x50", 16.0, &samples);
    assert!(
        p95 < 16.0,
        "Command Search keystroke p95 ({p95:.2} ms) must be strictly under 16.0 ms"
    );
}

#[test]
#[ignore = "timing test: run in release with --ignored --nocapture"]
fn m50_s9_hover_preview_300_slides_fast_and_zero_course_clones() {
    let course = big_course();
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection.slide = "s-10".into();
    for _ in 0..3 {
        h.idle_frame();
    }

    let design_tab = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Design"))
        .map(|w| w.bounds.center())
        .expect("Design tab");
    h.click_at(design_tab);
    let lagoon_pos = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Lagoon"))
        .map(|w| w.bounds.center())
        .expect("Lagoon theme tile");
    h.hover_at(lagoon_pos);
    h.advance_time(0.20);
    h.frame(vec![Event::PointerMoved(lagoon_pos)]);

    crate::guard_counters::reset();
    let mut samples = Vec::new();
    for _ in 0..10 {
        h.advance_time(0.016);
        samples.push(timed(&mut h, vec![Event::PointerMoved(lagoon_pos)]));
    }
    assert_eq!(crate::guard_counters::course_copies(), 0);

    let transitions_tab = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Transitions"))
        .map(|w| w.bounds.center())
        .expect("Transitions tab");
    h.click_at(transitions_tab);
    let push_pos = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Push"))
        .map(|w| w.bounds.center())
        .expect("Push transition tile");
    h.hover_at(push_pos);
    h.advance_time(0.20);
    h.frame(vec![Event::PointerMoved(push_pos)]);

    crate::guard_counters::reset();
    for _ in 0..10 {
        h.advance_time(0.016);
        samples.push(timed(&mut h, vec![Event::PointerMoved(push_pos)]));
    }
    assert_eq!(crate::guard_counters::course_copies(), 0);

    let p95 = report("hover preview 300 slides", 16.0, &samples);
    assert!(
        p95 < 16.0,
        "Hover preview p95 ({p95:.2} ms) must be strictly under 16.0 ms"
    );
}

#[test]
#[ignore = "timing test: run in release with --ignored --nocapture"]
fn m51_preview_closed_panels_frame_time() {
    let mut h = TestHarness::new_with_size(big_course(), (1280.0, 800.0));
    h.editor.open_preview();
    for _ in 0..5 {
        h.advance_time(0.016);
        h.idle_frame();
    }

    let preview = h.editor.preview.as_ref().expect("preview open");
    assert!(!preview.show_log);
    assert!(!preview.show_variables);
    assert!(!preview.show_why);
    assert!(!preview.show_lms);
    assert!(!preview.has_lms_bridge());

    let mut samples = Vec::with_capacity(30);
    for _ in 0..30 {
        h.advance_time(0.016);
        samples.push(timed(&mut h, Vec::new()));
    }

    let p95 = report("preview_closed_panels", 16.0, &samples);
    assert!(
        p95 < 16.0,
        "Preview closed panels p95 ({p95:.2} ms) must be strictly under 16.0 ms"
    );
}

#[test]
#[ignore = "m90 benchmark: run in release"]
fn m90_t1_bench_200_slide_edit_latency() {
    let mut h = TestHarness::new(big_course_n(200));
    h.editor.selection.slide = "s-100".into();
    h.editor.selection.object = Some("t100".into());
    for _ in 0..3 {
        h.idle_frame();
    }

    let mut ms_samples = Vec::with_capacity(30);
    for i in 0..30u32 {
        let t = Instant::now();
        let _ = h.editor.run(
            "object.set_frame",
            serde_json::json!({
                "slide": "s-100",
                "object": "t100",
                "frame": { "x": 61.0 + (i as f32), "y": 40.0, "w": 1100.0, "h": 80.0 }
            }),
        );
        let _ = timed(&mut h, Vec::new());
        ms_samples.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    let x = h
        .editor
        .session
        .course
        .slide("s-100")
        .and_then(|slide| slide.object("t100"))
        .map(|(object, _)| object.frame.x);
    assert_eq!(x, Some(90.0), "30th edit must leave t100 at x=90");

    ms_samples.sort_by(f64::total_cmp);
    let median = percentile(&ms_samples, 0.5);
    let worst = ms_samples.last().copied().unwrap_or(0.0);
    println!("m90-bench edit_200_slides: median {median:.2} ms, worst {worst:.2} ms");
}
