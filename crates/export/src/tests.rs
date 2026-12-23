//! Tests for the MP4 exporter and the pure audio helpers.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use coursecraft_course::{Action, Course, SlideTarget};
use coursecraft_render::{MediaFetch, MediaSource};

use crate::audio_mix::{mix_add, resample_to_stereo};
use crate::docx::{export_docx, write_docx};
use crate::mp4::{ExportMedia, branch_slides, exceeds_max_total};
use crate::pages::{ReviewOptions, review_pages, review_pages_with_provider};
use crate::pdf::{encode_winansi, export_pdf, write_pdf};

struct NoMedia;

impl ExportMedia for NoMedia {
    fn bytes(&self, _src: &str) -> Option<Arc<[u8]>> {
        None
    }
}

struct NoRenderMedia;

impl MediaSource for NoRenderMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

fn hello_course() -> Course {
    Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course parses")
}

#[test]
fn m100_50_video_export_respects_paragraph_starts() {
    let course = Course::from_json(
        r##"{
            "schema_version": 1, "id": "course", "title": "Course",
            "slide_size": {"w": 400, "h": 300},
            "scenes": [{"id": "scene", "title": "Scene", "slides": [{
                "id": "slide", "title": "Slide", "background": "#FFFFFF", "duration_ms": 2000,
                "objects": [{
                    "id": "bullets", "kind": {"type": "text", "text": "First\nSecond",
                        "style": {"color": "#000000", "size": 36, "valign": "top"}},
                    "frame": {"x": 10, "y": 10, "w": 380, "h": 200},
                    "entrance": {"effect": {"type": "appear"}, "duration_ms": 10,
                        "sequence": "by_paragraph", "paragraph_starts_ms": [200, 700]}
                }]
            }]}]
        }"##,
    )
    .unwrap();
    let mut exporter = crate::mp4::Exporter::new(&course, 400).unwrap();
    exporter.player.handle(&coursecraft_logic::Input::Start);
    let mut previous = 0;
    let mut ink = 0;
    for (time, should_change) in [(100, false), (300, true), (600, false), (800, true)] {
        exporter.player.handle(&coursecraft_logic::Input::Tick {
            ms: time - previous,
        });
        let frame = exporter
            .render_frame(u64::from(time), 400, &NoMedia)
            .unwrap();
        let current_ink = frame
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|rgba| rgba[0] < 220)
            .count();
        if should_change {
            assert!(current_ink > ink);
        } else {
            assert_eq!(current_ink, ink);
        }
        ink = current_ink;
        previous = time;
    }
}

#[test]
fn resampler_44100_to_48000_keeps_a_constant_signal_constant() {
    let input = vec![1000i16; 4410 * 2];
    let out = resample_to_stereo(&input, 2, 44_100);
    assert_eq!(out.len(), 4800 * 2, "one second at 48 kHz stereo");
    assert!(
        out.iter().all(|sample| *sample == 1000),
        "linear interpolation of a constant signal must not change it"
    );
}

#[test]
fn resampler_refuses_an_absurdly_low_source_rate() {
    // 100k samples at 1 Hz would otherwise become 4.8 billion samples.
    let input = vec![1i16; 100_000];
    let started = std::time::Instant::now();
    assert!(resample_to_stereo(&input, 1, 1).is_empty());
    // Hang guard only (measured near-instant here): the empty result above
    // is what proves the absurd rate is refused before any allocation.
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}

#[test]
fn mix_add_saturates_instead_of_wrapping() {
    let mut dst = [i16::MAX, i16::MIN, 0, 100];
    mix_add(&mut dst, &[1000, -1000, 32_000, -50]);
    assert_eq!(dst, [i16::MAX, i16::MIN, 32_000, 50]);
}

#[test]
fn branch_scan_finds_a_jump_away_from_next() {
    let course = hello_course();
    assert!(
        branch_slides(&course).is_empty(),
        "hello-course only jumps to Next"
    );

    let mut course = course;
    course.scenes[0].slides[0].triggers[0].action = Action::JumpToSlide {
        target: SlideTarget::Id("s-tabs".to_owned()),
    };
    assert_eq!(branch_slides(&course), vec!["s-intro".to_owned()]);
}

#[test]
fn max_total_ms_is_a_hard_limit() {
    assert!(!exceeds_max_total(0, 0));
    assert!(!exceeds_max_total(100, 100));
    assert!(exceeds_max_total(101, 100));
    let options = crate::mp4::Mp4Options::default();
    assert_eq!(options.max_total_ms, 2 * 60 * 60 * 1000);
}

// ---------------------------------------------------------------- review pages and PDF

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn find_last(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).rposition(|w| w == needle)
}

/// Walk the xref table, check every object offset and every stream length,
/// and return the `/Count` from the page tree.
fn check_pdf(pdf: &[u8]) -> usize {
    assert!(pdf.starts_with(b"%PDF-1.4"), "PDF header");
    assert!(pdf.ends_with(b"%%EOF"), "PDF trailer marker");

    let startxref = find_last(pdf, b"startxref").expect("startxref");
    let mut cursor = startxref + b"startxref".len();
    while pdf.get(cursor).is_some_and(u8::is_ascii_whitespace) {
        cursor += 1;
    }
    let digits = cursor;
    while pdf.get(cursor).is_some_and(u8::is_ascii_digit) {
        cursor += 1;
    }
    let xref_offset: usize = std::str::from_utf8(&pdf[digits..cursor])
        .expect("xref offset is ASCII")
        .parse()
        .expect("xref offset is a number");
    assert!(
        pdf.get(xref_offset..)
            .is_some_and(|rest| rest.starts_with(b"xref\n")),
        "startxref points at the xref table"
    );

    let mut cursor = xref_offset + b"xref\n".len();
    let header_end = find(&pdf[cursor..], b"\n").expect("xref header line") + cursor;
    let header = std::str::from_utf8(&pdf[cursor..header_end]).expect("xref header");
    let mut fields = header.split_whitespace();
    assert_eq!(fields.next(), Some("0"));
    let count: usize = fields
        .next()
        .expect("object count")
        .parse()
        .expect("object count is a number");
    cursor = header_end + 1;

    let mut offsets = vec![0usize; count];
    for (number, slot) in offsets.iter_mut().enumerate() {
        assert!(cursor + 20 <= pdf.len(), "xref entry {number} is complete");
        let entry = &pdf[cursor..cursor + 20];
        if number == 0 {
            assert_eq!(&entry[10..18], b" 65535 f", "object 0 is free");
        } else {
            assert_eq!(&entry[10..18], b" 00000 n", "xref entry {number} kind");
        }
        *slot = std::str::from_utf8(&entry[..10])
            .expect("offset is ASCII")
            .parse()
            .expect("offset is a number");
        cursor += 20;
    }
    assert_eq!(offsets[0], 0, "object 0 is free");

    for number in 1..count {
        let offset = offsets[number];
        let expected = format!("{number} 0 obj\n");
        assert!(
            pdf.get(offset..)
                .is_some_and(|rest| rest.starts_with(expected.as_bytes())),
            "object {number} starts at its xref offset"
        );
        let end = if number + 1 < count {
            offsets[number + 1]
        } else {
            xref_offset
        };
        let object = &pdf[offset..end];

        if let Some(length_at) = find(object, b"/Length ") {
            let mut index = length_at + b"/Length ".len();
            let digits = index;
            while object.get(index).is_some_and(u8::is_ascii_digit) {
                index += 1;
            }
            let length: usize = std::str::from_utf8(&object[digits..index])
                .expect("stream length is ASCII")
                .parse()
                .expect("stream length is a number");
            let stream_at = find(&object[index..], b">>\nstream\n").expect("stream keyword")
                + index
                + b">>\nstream\n".len();
            let after = stream_at + length;
            assert!(
                object
                    .get(after..)
                    .is_some_and(|rest| rest.starts_with(b"\nendstream")),
                "object {number} stream length matches"
            );
        }
    }

    let pages_object = &pdf[offsets[2]..offsets[3]];
    let count_at = find(pages_object, b"/Count ").expect("page count");
    let mut index = count_at + b"/Count ".len();
    let digits = index;
    while pages_object.get(index).is_some_and(u8::is_ascii_digit) {
        index += 1;
    }
    std::str::from_utf8(&pages_object[digits..index])
        .expect("page count is ASCII")
        .parse()
        .expect("page count is a number")
}

#[test]
fn review_pages_follow_play_order_with_jpeg_pictures() {
    let course = hello_course();
    let pages =
        review_pages(&course, &NoRenderMedia, &ReviewOptions::default()).expect("review pages");
    assert_eq!(pages.len(), 4, "one page per play-order slide");
    let headings: Vec<&str> = pages.iter().map(|page| page.heading.as_str()).collect();
    assert_eq!(
        headings,
        [
            "1. Welcome",
            "2. Three hazards",
            "3. Check your knowledge",
            "4. Results"
        ]
    );
    for page in &pages {
        assert!(
            page.jpeg.starts_with(&[0xFF, 0xD8]),
            "{} is a JPEG",
            page.heading
        );
        assert!(
            page.width > 0 && page.height > 0,
            "{} has a size",
            page.heading
        );
    }
    assert_eq!(
        pages[0].text.first().map(String::as_str),
        Some("Workplace Safety Basics"),
        "text is ordered by frame y"
    );
    let quiz = &pages[2];
    assert!(
        quiz.text
            .iter()
            .any(|line| line == "You see a spill in the corridor. What do you do first?"),
        "{:?}",
        quiz.text
    );
    assert!(
        quiz.text
            .iter()
            .any(|line| line == "Clean it or mark it, then report it"),
        "{:?}",
        quiz.text
    );
}

#[test]
fn review_pages_adds_a_page_for_every_layer() {
    let course = hello_course();
    let options = ReviewOptions {
        include_layers: true,
        ..ReviewOptions::default()
    };
    let pages = review_pages(&course, &NoRenderMedia, &options).expect("review pages with layers");
    assert_eq!(pages.len(), 10, "4 slides plus 6 layer pages");
    let headings: Vec<&str> = pages.iter().map(|page| page.heading.as_str()).collect();
    assert!(headings.contains(&"1. Welcome ▸ About"), "{headings:?}");
    assert!(
        headings.contains(&"2. Three hazards ▸ Slips"),
        "{headings:?}"
    );
    assert!(
        headings.contains(&"3. Check your knowledge ▸ Correct"),
        "{headings:?}"
    );
    assert!(
        headings.contains(&"3. Check your knowledge ▸ Incorrect"),
        "{headings:?}"
    );
}

#[test]
fn winansi_encoder_replaces_unknown_chars_and_escapes() {
    assert_eq!(
        encode_winansi("Hi ☃ (there) \\ ok"),
        b"Hi ? \\(there\\) \\\\ ok".to_vec()
    );
    assert_eq!(
        encode_winansi("\u{201C}quoted\u{201D}"),
        vec![0x93, b'q', b'u', b'o', b't', b'e', b'd', 0x94],
        "CP1252 punctuation maps into WinAnsi"
    );
}

#[test]
fn pdf_has_a_valid_xref_and_matching_stream_lengths() {
    let course = hello_course();
    let options = ReviewOptions::default();
    let pdf = export_pdf(&course, &NoRenderMedia, &options).expect("export pdf");
    assert!(pdf.starts_with(b"%PDF-1.4"));
    assert!(pdf.ends_with(b"%%EOF"));
    let count = check_pdf(&pdf);
    assert_eq!(count, 4, "one PDF page per review page");
}

#[test]
fn pdf_page_count_matches_the_page_list() {
    let course = hello_course();
    let pages =
        review_pages(&course, &NoRenderMedia, &ReviewOptions::default()).expect("review pages");
    let pdf = write_pdf(&course, &pages).expect("write pdf");
    assert_eq!(check_pdf(&pdf), pages.len());
}

#[test]
fn long_notes_overflow_onto_a_continuation_page() {
    let course = hello_course();
    let mut pages =
        review_pages(&course, &NoRenderMedia, &ReviewOptions::default()).expect("review pages");
    pages.truncate(1);
    pages[0].notes = "A long note for the reviewer. ".repeat(400);
    let pdf = write_pdf(&course, &pages).expect("write pdf");
    let count = check_pdf(&pdf);
    assert!(
        count > pages.len(),
        "{count} pages for {} review page",
        pages.len()
    );
    assert!(
        find(&pdf, b"continued").is_some(),
        "the continuation page is headed (continued)"
    );
}

// ---------------------------------------------------------------- Word

fn read_zip_part(bytes: &[u8], name: &str) -> Vec<u8> {
    use std::io::Read as _;

    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("valid zip");
    let mut file = archive.by_name(name).expect("part exists");
    let mut out = Vec::new();
    file.read_to_end(&mut out).expect("read part");
    out
}

fn zip_part_names(bytes: &[u8]) -> Vec<String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("valid zip");
    let mut names = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        let file = archive.by_index(index).expect("part");
        names.push(file.name().expect("part name").into_owned());
    }
    names.sort();
    names
}

fn parse_xml(bytes: &[u8]) {
    let text = std::str::from_utf8(bytes).expect("part is UTF-8");
    let mut reader = quick_xml::reader::Reader::from_str(text);
    loop {
        let event = reader.read_event().expect("part parses");
        if matches!(event, quick_xml::events::Event::Eof) {
            break;
        }
    }
}

const DOCX_XML_PARTS: [&str; 5] = [
    "[Content_Types].xml",
    "_rels/.rels",
    "word/document.xml",
    "word/_rels/document.xml.rels",
    "word/styles.xml",
];

#[test]
fn docx_is_a_zip_with_exactly_the_review_parts() {
    let course = hello_course();
    let pages =
        review_pages(&course, &NoRenderMedia, &ReviewOptions::default()).expect("review pages");
    let docx =
        export_docx(&course, &NoRenderMedia, &ReviewOptions::default()).expect("export docx");
    assert!(docx.starts_with(b"PK"), "the document is a zip");

    let mut expected = DOCX_XML_PARTS
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    for index in 1..=pages.len() {
        expected.push(format!("word/media/slide{index}.jpg"));
    }
    expected.sort();
    assert_eq!(zip_part_names(&docx), expected);
}

#[test]
fn docx_xml_parts_parse_with_quick_xml() {
    let course = hello_course();
    let pages =
        review_pages(&course, &NoRenderMedia, &ReviewOptions::default()).expect("review pages");
    let docx = write_docx(&course, &pages).expect("write docx");
    for name in DOCX_XML_PARTS {
        parse_xml(&read_zip_part(&docx, name));
    }
}

#[test]
fn docx_has_one_picture_per_page_and_every_embed_has_a_relationship() {
    let course = hello_course();
    let pages =
        review_pages(&course, &NoRenderMedia, &ReviewOptions::default()).expect("review pages");
    let docx = write_docx(&course, &pages).expect("write docx");

    let document = String::from_utf8(read_zip_part(&docx, "word/document.xml"))
        .expect("document.xml is UTF-8");
    let mut reader = quick_xml::reader::Reader::from_str(&document);
    let mut embeds = Vec::new();
    loop {
        let event = reader.read_event().expect("document.xml parses");
        match event {
            quick_xml::events::Event::Start(event) | quick_xml::events::Event::Empty(event) => {
                if event.name().as_ref().ends_with(b":blip") {
                    for attribute in event.attributes() {
                        let attribute = attribute.expect("attribute");
                        if attribute.key.as_ref() == b"r:embed" {
                            embeds.push(
                                String::from_utf8(attribute.value.into_owned())
                                    .expect("relationship id is UTF-8"),
                            );
                        }
                    }
                }
            }
            quick_xml::events::Event::Eof => break,
            _ => {}
        }
    }
    assert_eq!(embeds.len(), pages.len(), "one picture per review page");

    let rels = String::from_utf8(read_zip_part(&docx, "word/_rels/document.xml.rels"))
        .expect("document rels are UTF-8");
    let mut reader = quick_xml::reader::Reader::from_str(&rels);
    let mut ids = Vec::new();
    loop {
        let event = reader.read_event().expect("rels parse");
        match event {
            quick_xml::events::Event::Start(event) | quick_xml::events::Event::Empty(event) => {
                if event.name().as_ref() == b"Relationship"
                    || event.name().as_ref().ends_with(b":Relationship")
                {
                    for attribute in event.attributes() {
                        let attribute = attribute.expect("attribute");
                        if attribute.key.as_ref() == b"Id" {
                            ids.push(
                                String::from_utf8(attribute.value.into_owned())
                                    .expect("id is UTF-8"),
                            );
                        }
                    }
                }
            }
            quick_xml::events::Event::Eof => break,
            _ => {}
        }
    }
    for embed in &embeds {
        assert!(ids.contains(embed), "{embed} has a relationship");
    }
}

#[test]
fn docx_escapes_special_characters() {
    let course = hello_course();
    let mut pages =
        review_pages(&course, &NoRenderMedia, &ReviewOptions::default()).expect("review pages");
    pages.truncate(1);
    pages[0].heading = "1. A & B <C> \"D\" 'E'".to_owned();
    pages[0].notes = "A note with & and <tags>.".to_owned();
    pages[0].text = vec!["Text with & and <tags> and \"quotes\" and 'apostrophes'.".to_owned()];

    let docx = write_docx(&course, &pages).expect("write docx");
    let document = String::from_utf8(read_zip_part(&docx, "word/document.xml"))
        .expect("document.xml is UTF-8");
    assert!(
        document.contains("1. A &amp; B &lt;C&gt; &quot;D&quot; &apos;E&apos;"),
        "{document}"
    );
    assert!(
        document.contains("A note with &amp; and &lt;tags&gt;."),
        "{document}"
    );
    assert!(
        document.contains(
            "Text with &amp; and &lt;tags&gt; and &quot;quotes&quot; and &apos;apostrophes&apos;."
        ),
        "{document}"
    );
    assert!(!document.contains("1. A & B"), "no raw ampersand");
}

#[test]
fn docx_is_byte_identical_on_two_runs() {
    let course = hello_course();
    let pages =
        review_pages(&course, &NoRenderMedia, &ReviewOptions::default()).expect("review pages");
    let first = write_docx(&course, &pages).expect("first write");
    let second = write_docx(&course, &pages).expect("second write");
    assert_eq!(first, second, "deterministic zip");
}

#[test]
fn pdf_and_docx_export_succeed_at_all_aspect_presets_and_tiny() {
    let sizes = [
        (1920u32, 1080u32),
        (1280, 720),
        (1280, 800),
        (960, 720),
        (1024, 768),
        (1080, 1080),
        (1080, 1920),
        (100, 100),
    ];
    let opts = ReviewOptions {
        image_width: 240,
        ..ReviewOptions::default()
    };
    for (w, h) in sizes {
        let mut course = hello_course();
        course.slide_size = coursecraft_course::Size { w, h };
        let pages = review_pages(&course, &NoRenderMedia, &opts)
            .unwrap_or_else(|e| panic!("review_pages failed at {w}x{h}: {e}"));
        assert!(!pages.is_empty(), "expected pages at {w}x{h}");

        let pdf = write_pdf(&course, &pages)
            .unwrap_or_else(|e| panic!("write_pdf failed at {w}x{h}: {e}"));
        assert!(check_pdf(&pdf) >= pages.len(), "PDF page count at {w}x{h}");

        let docx = write_docx(&course, &pages)
            .unwrap_or_else(|e| panic!("write_docx failed at {w}x{h}: {e}"));
        let archive = zip::ZipArchive::new(std::io::Cursor::new(&docx))
            .unwrap_or_else(|e| panic!("invalid docx zip at {w}x{h}: {e}"));
        assert!(
            archive.len() >= 4,
            "expected docx entries at {w}x{h}, got {}",
            archive.len()
        );
    }
}

mod encoder {
    use super::{NoMedia, hello_course};
    use crate::mp4::{ExportError, Mp4Options, export_mp4};
    use coursecraft_video::VideoFile;

    fn test_options() -> Mp4Options {
        Mp4Options {
            width: 320,
            fps: 10,
            slide_tail_ms: 0,
            max_total_ms: 60_000,
        }
    }

    #[test]
    fn exports_hello_course_and_reports_every_slide() {
        let course = hello_course();
        let dir = tempfile::tempdir().expect("temp dir");
        let out = dir.path().join("hello.mp4");
        let mut seen = std::collections::BTreeSet::new();
        let mut calls = 0u64;
        let report = export_mp4(&course, &NoMedia, &out, &test_options(), &mut |progress| {
            calls += 1;
            seen.insert(progress.slide_index);
            true
        })
        .expect("export succeeds");

        assert!(out.is_file(), "the MP4 file was written");
        assert!(report.frames > 0);
        assert!(calls >= 4, "progress was called at least once per slide");
        assert_eq!(seen, (0..4).collect(), "every slide was drawn");

        let expected: u64 = course
            .scenes
            .iter()
            .flat_map(|scene| scene.slides.iter())
            .map(|slide| u64::from(slide.duration_ms))
            .sum();
        let video = VideoFile::open(&out).expect("the MP4 reads back");
        let duration = video.duration_ms();
        assert!(
            duration.abs_diff(expected) <= 500,
            "expected about {expected} ms, got {duration} ms"
        );

        assert_eq!(report.skipped_questions, vec!["s-quiz".to_owned()]);
        assert!(report.branch_slides.is_empty());
    }

    #[test]
    fn restart_ends_the_video_without_a_frame_of_the_restarted_start() {
        // M76: s2 restarts the course at 500 ms. The video stops there, like at an exit,
        // with no frame of the restarted s1 after s2.
        let json = r#"{"schema_version":1,"id":"r","title":"R","scenes":[{"id":"sc","title":"S","slides":[
            {"id":"s1","title":"One","duration_ms":1000,"objects":[]},
            {"id":"s2","title":"Two","duration_ms":1000,"objects":[],"triggers":[{"when":{"event":"timeline_reaches","ms":500},"action":{"action":"restart_course"}}]}
        ]}]}"#;
        let course = coursecraft_course::Course::from_json(json).expect("course");
        let dir = tempfile::tempdir().expect("temp dir");
        let mut drawn = Vec::new();
        let report = export_mp4(
            &course,
            &NoMedia,
            &dir.path().join("restart.mp4"),
            &test_options(),
            &mut |progress| {
                drawn.push(progress.slide_index);
                true
            },
        )
        .expect("export with restart");
        assert!(drawn.contains(&1), "s2 was drawn: {drawn:?}");
        assert_eq!(
            drawn.last(),
            Some(&1),
            "no frame after the restart: {drawn:?}"
        );
        assert!(report.skipped_questions.is_empty(), "{report:?}");
    }

    #[test]
    fn cancelling_leaves_no_file() {
        let course = hello_course();
        let dir = tempfile::tempdir().expect("temp dir");
        let out = dir.path().join("cancelled.mp4");
        let mut calls = 0u64;
        let error = export_mp4(&course, &NoMedia, &out, &test_options(), &mut |_| {
            calls += 1;
            calls < 2
        })
        .expect_err("the second progress call cancels");

        assert!(matches!(error, ExportError::Cancelled));
        assert!(!out.exists(), "a cancelled export removes its partial file");
    }

    #[test]
    fn mp4_export_succeeds_at_all_aspect_presets_and_tiny() {
        let sizes = [
            (1920u32, 1080u32),
            (1280, 720),
            (1280, 800),
            (960, 720),
            (1024, 768),
            (1080, 1080),
            (1080, 1920),
            (100, 100),
        ];
        let dir = tempfile::tempdir().expect("temp dir");
        let opts = Mp4Options {
            width: 160,
            fps: 5,
            slide_tail_ms: 0,
            max_total_ms: 60_000,
        };
        for (w, h) in sizes {
            let mut course = hello_course();
            course.slide_size = coursecraft_course::Size { w, h };
            course.scenes.truncate(1);
            course.scenes[0].slides.truncate(1);
            course.scenes[0].slides[0].duration_ms = 200;
            course.scenes[0].slides[0].triggers.clear();
            let out = dir.path().join(format!("out_{w}x{h}.mp4"));
            let report = export_mp4(&course, &NoMedia, &out, &opts, &mut |_| true)
                .unwrap_or_else(|e| panic!("export_mp4 failed at {w}x{h}: {e}"));
            assert!(out.is_file(), "MP4 missing at {w}x{h}");
            assert!(report.frames > 0, "expected frames at {w}x{h}");
        }
    }

    struct SingleFileMedia {
        name: &'static str,
        bytes: std::sync::Arc<[u8]>,
    }

    impl crate::mp4::ExportMedia for SingleFileMedia {
        fn bytes(&self, src: &str) -> Option<std::sync::Arc<[u8]>> {
            (src == self.name).then(|| std::sync::Arc::clone(&self.bytes))
        }
    }

    #[test]
    #[ignore = "m90 benchmark: run in release"]
    fn m90_t1_bench_mp4_export_video_slide() {
        let video_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/showcase/media/intro.mp4");
        let video_bytes: std::sync::Arc<[u8]> =
            std::fs::read(&video_path).expect("read intro.mp4").into();
        let media = SingleFileMedia {
            name: "intro.mp4",
            bytes: video_bytes,
        };

        let json = r##"{
            "schema_version": 1,
            "id": "m90-bench-mp4",
            "title": "M90 MP4 Bench",
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [
                    {
                        "id": "s1",
                        "title": "Static",
                        "duration_ms": 2000,
                        "objects": [
                            {
                                "id": "txt1",
                                "name": "Title",
                                "kind": {"type": "text", "text": "Slide 1"},
                                "frame": {"x": 80, "y": 60, "w": 600, "h": 80}
                            },
                            {
                                "id": "shp1",
                                "name": "Box",
                                "kind": {"type": "shape", "shape": "rectangle", "fill": "#2563EB"},
                                "frame": {"x": 80, "y": 180, "w": 400, "h": 240}
                            }
                        ]
                    },
                    {
                        "id": "s2",
                        "title": "Video",
                        "duration_ms": 2000,
                        "objects": [
                            {
                                "id": "vid1",
                                "name": "Intro Video",
                                "kind": {"type": "video", "src": "intro.mp4", "autoplay": true},
                                "frame": {"x": 80, "y": 80, "w": 640, "h": 360}
                            }
                        ]
                    }
                ]
            }]
        }"##;
        let course = coursecraft_course::Course::from_json(json).expect("bench course parses");
        let dir = tempfile::tempdir().expect("temp dir");
        let out = dir.path().join("bench.mp4");
        let opts = Mp4Options {
            width: 640,
            fps: 24,
            slide_tail_ms: 0,
            max_total_ms: 60_000,
        };

        let started = std::time::Instant::now();
        let report =
            export_mp4(&course, &media, &out, &opts, &mut |_| true).expect("export_mp4 succeeds");
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        assert!(out.is_file());
        assert!(report.frames > 0);
        println!(
            "m90-bench mp4_export_video_slide: {:.1} ms ({} frames)",
            elapsed_ms, report.frames
        );
        let _ = std::fs::remove_file(&out);
    }
}

// ------------------------------------------------------- mp4 frame size, no encoder

#[test]
fn mp4_frame_height_is_even_and_matches_the_renderer() {
    for (w, h, width, expected_even) in [
        (1200u32, 800u32, 1280u32, 852u32),
        (720, 1280, 1920, 3412),
        (1280, 720, 1280, 720),
        (1920, 1080, 1280, 720),
    ] {
        let mut course = hello_course();
        course.slide_size = coursecraft_course::Size { w, h };
        let even = crate::mp4::frame_height(&course, width).expect("height");
        assert_eq!(even, expected_even, "{w}x{h} at {width}");
        assert_eq!(even % 2, 0);
        let rendered = ((width as f32 * h as f32 / w as f32).round() as u32).clamp(16, 4096);
        assert!(
            rendered - even <= 1,
            "the encoder frame is at most one row short"
        );
    }
}

#[test]
fn mp4_odd_rendered_height_is_cropped_to_the_encoder_height() {
    let image = coursecraft_render::RgbaImage {
        width: 4,
        height: 3,
        pixels: vec![7; 4 * 3 * 4],
    };
    assert_eq!(crate::mp4::even_rows(&image).len(), 4 * 2 * 4);
    let even = coursecraft_render::RgbaImage {
        width: 4,
        height: 4,
        pixels: vec![7; 4 * 4 * 4],
    };
    assert_eq!(crate::mp4::even_rows(&even).len(), 4 * 4 * 4);
}

#[test]
fn mp4_partial_file_keeps_the_extension_last() {
    let partial = crate::mp4::partial_path(std::path::Path::new("dir/video.mp4"));
    assert_eq!(partial, std::path::Path::new("dir/video.partial.mp4"));
}

#[test]
fn review_pictures_of_tall_slides_fit_on_a_landscape_page() {
    // 16:9 keeps the full text width; 9:16 and 4:3 get narrower, never taller than the cap.
    let (wide, high) = crate::pdf::image_size(1600, 900);
    assert!((wide - 770.0).abs() < 0.01 && high < 440.0, "{wide}x{high}");
    for (w, h) in [(720u32, 1280u32), (1600, 1200), (100, 1000)] {
        let (width, height) = crate::pdf::image_size(w, h);
        assert!(height <= 440.0 + 0.01, "pdf {w}x{h} -> {height}");
        assert!(width <= 770.0 + 0.01);
        let ratio = (width / height) - (w as f32 / h as f32);
        assert!(ratio.abs() < 0.01, "aspect kept: {ratio}");

        let page = crate::pages::ReviewPage {
            heading: String::new(),
            jpeg: Vec::new(),
            width: w,
            height: h,
            notes: String::new(),
            text: Vec::new(),
        };
        let (cx, cy) = crate::docx::picture_extent(&page);
        // 635 EMU per twip; a page is 11906 twips tall with 720-twip margins.
        assert!(cy <= 8_800 * 635, "docx {w}x{h} -> {cy}");
        assert!(cx <= (16_838 - 1440) * 635);
    }
}

#[test]
fn m53_b33_mp4_slide_finished_advances_when_nav_is_hidden_or_locked() {
    let mut course = hello_course();
    assert!(course.scenes[0].slides.len() >= 2);
    course.player.show_nav = false;
    course.player.show_bar = false;
    course.scenes[0].slides[0].duration_ms = 100;

    let mut exporter = crate::mp4::Exporter::new(&course, 640).expect("exporter");
    let _ = exporter.player.handle(&coursecraft_logic::Input::Start);
    let _ = exporter
        .player
        .handle(&coursecraft_logic::Input::Tick { ms: 150 });
    assert_eq!(exporter.player.state().slide, 0);

    // With tail_ms = 0, slide_finished advances immediately without recording a spurious nav warning.
    assert!(!exporter.slide_finished(150, 0, &NoMedia));
    assert_eq!(
        exporter.player.state().slide,
        1,
        "export must advance past slide 0 even when nav is hidden"
    );
    assert!(
        exporter.warnings.is_empty(),
        "fallback advance must not emit spurious nav warnings: {:?}",
        exporter.warnings
    );

    // Locked navigation via next_requires variable gate must also advance cleanly.
    let mut locked = hello_course();
    locked.variables.push(coursecraft_course::VariableDef {
        name: "gate".to_owned(),
        value: coursecraft_course::Value::Bool(false),
    });
    locked.player.next_requires = coursecraft_course::NextRequirement::Variable {
        name: "gate".to_owned(),
    };
    locked.scenes[0].slides[0].duration_ms = 100;

    let mut exporter = crate::mp4::Exporter::new(&locked, 640).expect("locked exporter");
    let _ = exporter.player.handle(&coursecraft_logic::Input::Start);
    let _ = exporter
        .player
        .handle(&coursecraft_logic::Input::Tick { ms: 150 });
    assert!(!exporter.slide_finished(150, 0, &NoMedia));
    assert_eq!(
        exporter.player.state().slide,
        1,
        "export must advance past slide 0 when next_requires blocks Input::Next"
    );
    assert!(
        exporter.warnings.is_empty(),
        "locked-nav fallback must not emit spurious warnings: {:?}",
        exporter.warnings
    );
}

#[test]
fn m53_b33_audio_mixer_pause_resumes_from_paused_offset() {
    let mut mixer = crate::audio_mix::AudioMixer::new();
    // 100 ms of 48 kHz stereo: first 50 ms = 100, second 50 ms = 500.
    let samples_per_50ms = 48 * 50 * 2;
    let mut pcm = vec![100i16; samples_per_50ms];
    pcm.extend(vec![500i16; samples_per_50ms]);
    mixer.insert_test_audio("clip.wav", pcm);

    let mut warnings = Vec::new();
    mixer.play(
        "a1",
        "clip.wav",
        1.0,
        0,
        &NoMedia,
        &mut warnings,
        coursecraft_course::ClipMap::new(None, &[], None),
    );
    assert!(warnings.is_empty());

    // Mix [0, 50) ms -> all samples should be 100.
    let ended = mixer.mix_step(0, 50);
    assert!(ended.is_empty());
    assert_eq!(mixer.samples().first().copied(), Some(100));

    // Pause at t = 50 ms; paused position remains 50 ms even as t advances.
    mixer.pause("a1", 50);
    assert_eq!(mixer.position_ms("a1", 50), Some(50));
    assert_eq!(mixer.position_ms("a1", 200), Some(50));

    // While paused, mix_step [50, 100) produces silence and keeps the voice.
    let ended = mixer.mix_step(50, 100);
    assert!(ended.is_empty());
    assert!(mixer.samples().iter().all(|&s| s == 0));

    // Resume at t = 200 ms; must continue from 50 ms (sample value 500), not restart at 0 (100).
    mixer.play(
        "a1",
        "clip.wav",
        1.0,
        200,
        &NoMedia,
        &mut warnings,
        coursecraft_course::ClipMap::new(None, &[], None),
    );
    let ended = mixer.mix_step(200, 250);
    assert_eq!(mixer.samples().first().copied(), Some(500));
    assert_eq!(ended, vec!["a1".to_owned()]);
}

#[test]
fn m109_s4_mixer_emits_no_sample_of_a_removed_part() {
    use coursecraft_course::{ClipMap, MediaCut};
    let mut mixer = crate::audio_mix::AudioMixer::new();
    // 300 ms in 100 ms bands: 100, then 999 (removed), then 200.
    let band = 48 * 100 * 2;
    let mut pcm = vec![100i16; band];
    pcm.extend(vec![999i16; band]);
    pcm.extend(vec![200i16; band]);
    mixer.insert_test_audio("clip.wav", pcm);
    let mut warnings = Vec::new();
    mixer.play(
        "a1",
        "clip.wav",
        1.0,
        0,
        &NoMedia,
        &mut warnings,
        ClipMap::new(
            None,
            &[MediaCut {
                start_ms: 100,
                end_ms: 200,
            }],
            Some(300),
        ),
    );
    assert!(warnings.is_empty());
    let ended = mixer.mix_step(0, 100);
    assert!(ended.is_empty());
    assert!(mixer.samples().iter().all(|&s| s == 100));
    // The next export frame is file 200..300 exactly: the removed band's
    // samples never appear, and the voice ends at the kept end.
    let ended = mixer.mix_step(100, 200);
    assert_eq!(ended, vec!["a1".to_owned()]);
    assert!(
        mixer.samples().iter().all(|&s| s == 200),
        "no sample of the removed part is mixed"
    );
    assert_eq!(
        mixer.position_ms("a1", 150),
        None,
        "voice is gone after its end"
    );
}

#[test]
fn m109_s4_mixer_merges_overlapping_cuts_and_tolerates_hostile_maps() {
    use coursecraft_course::{ClipMap, MediaCut};
    let mut mixer = crate::audio_mix::AudioMixer::new();
    // Six 50 ms bands valued 10, 20, ..., 60.
    let mut pcm = Vec::new();
    for value in [10i16, 20, 30, 40, 50, 60] {
        pcm.extend(vec![value; 48 * 50 * 2]);
    }
    mixer.insert_test_audio("clip.wav", pcm);
    let mut warnings = Vec::new();
    // Unsorted, overlapping cuts merge to the removed part 100..250.
    mixer.play(
        "a1",
        "clip.wav",
        1.0,
        0,
        &NoMedia,
        &mut warnings,
        ClipMap::new(
            None,
            &[
                MediaCut {
                    start_ms: 150,
                    end_ms: 250,
                },
                MediaCut {
                    start_ms: 100,
                    end_ms: 200,
                },
            ],
            Some(300),
        ),
    );
    let _ = mixer.mix_step(0, 100);
    assert!(mixer.samples().iter().all(|&s| s == 10 || s == 20));
    // From export time 100 the kept audio is file 250..300 (value 60 for
    // 50 ms), then silence; bands 30/40/50 never sound.
    let ended = mixer.mix_step(100, 200);
    assert_eq!(mixer.samples()[0], 60);
    assert!(mixer.samples()[48 * 50 * 2..].iter().all(|&s| s == 0));
    assert_eq!(ended, vec!["a1".to_owned()]);

    // Hostile maps never panic and never emit out-of-range gains/samples.
    let mut hostile = crate::audio_mix::AudioMixer::new();
    hostile.insert_test_audio("clip.wav", vec![7i16; 48 * 10 * 2]);
    let mut warnings = Vec::new();
    hostile.play(
        "a1",
        "clip.wav",
        1.0,
        0,
        &NoMedia,
        &mut warnings,
        ClipMap::new(
            None,
            &[MediaCut {
                start_ms: u64::MAX,
                end_ms: u64::MAX,
            }],
            Some(u64::MAX),
        ),
    );
    let _ = hostile.mix_step(0, u64::MAX);
}

#[test]
fn m109_s4_tracked_media_ids_include_clips_with_cuts_only() {
    let course = Course::from_json(
        r##"{
            "schema_version": 1, "id": "course", "title": "Course",
            "slide_size": {"w": 400, "h": 300},
            "scenes": [{"id": "scene", "title": "Scene", "slides": [{
                "id": "slide", "title": "Slide", "background": "#FFFFFF", "duration_ms": 2000,
                "objects": [
                    {"id": "cut", "kind": {"type": "audio", "src": "a.wav",
                        "cuts": [{"start_ms": 100, "end_ms": 200}]},
                     "frame": {"x": 0, "y": 0, "w": 10, "h": 10}},
                    {"id": "plain", "kind": {"type": "audio", "src": "b.wav"},
                     "frame": {"x": 0, "y": 0, "w": 10, "h": 10}},
                    {"id": "vid", "kind": {"type": "video", "src": "v.mp4",
                        "cuts": [{"start_ms": 0, "end_ms": 100}]},
                     "frame": {"x": 0, "y": 0, "w": 10, "h": 10}}
                ]
            }]}]
        }"##,
    )
    .unwrap();
    let slide = &course.scenes[0].slides[0];
    let tracked = crate::mp4::tracked_media_ids(slide);
    assert_eq!(tracked, vec!["cut".to_owned(), "vid".to_owned()]);
}

#[test]
fn m109_s4_exporter_fires_cues_at_trim_end_and_trailing_cut_before_media_ends() {
    use coursecraft_course::Value;

    // 1. Trimmed video [0, 5000) with 10 s audio and cues at 4990 ms and 5000 ms:
    // stepping across 4980..5013 must fire both cues BEFORE MediaEnds.
    let trimmed = Course::from_json(
        r##"{
            "schema_version": 1, "id": "trimmed-cues", "title": "Trimmed Cues",
            "slide_size": {"w": 400, "h": 300},
            "variables": [
                {"name": "c_near", "value": 0},
                {"name": "c_end", "value": 0},
                {"name": "ended_after_cues", "value": 0},
                {"name": "ended_count", "value": 0}
            ],
            "scenes": [{"id": "scene", "title": "Scene", "slides": [{
                "id": "slide", "title": "Slide", "background": "#FFFFFF", "duration_ms": 10000,
                "objects": [{
                    "id": "vid",
                    "kind": {
                        "type": "video", "src": "clip.mp4", "autoplay": true,
                        "trim": {"start_ms": 0, "end_ms": 5000},
                        "cues": [
                            {"id": "near", "at_ms": 4990.0, "name": "Near End"},
                            {"id": "at_end", "at_ms": 5000.0, "name": "At End"}
                        ]
                    },
                    "frame": {"x": 0, "y": 0, "w": 100, "h": 100}
                }],
                "triggers": [
                    {
                        "when": {"event": "cue_reached", "object": "vid", "cue": "near"},
                        "action": {"action": "set_variable", "variable": "c_near", "value": 1}
                    },
                    {
                        "when": {"event": "cue_reached", "object": "vid", "cue": "at_end"},
                        "action": {"action": "set_variable", "variable": "c_end", "value": 1}
                    },
                    {
                        "when": {"event": "media_ends", "object": "vid"},
                        "condition": {
                            "all": [
                                {"compare": {"variable": "c_near", "op": "eq", "value": 1}},
                                {"compare": {"variable": "c_end", "op": "eq", "value": 1}}
                            ]
                        },
                        "action": {"action": "set_variable", "variable": "ended_after_cues", "value": 1}
                    },
                    {
                        "when": {"event": "media_ends", "object": "vid"},
                        "action": {"action": "set_variable", "variable": "ended_count", "value": 1}
                    }
                ]
            }]}]
        }"##,
    )
    .expect("trimmed course parses");

    let mut exporter = crate::mp4::Exporter::new_with_provider(&trimmed, 400, None).expect("exp");
    // 10 s of 48 kHz stereo PCM (longer than trim.end_ms = 5000).
    exporter.insert_test_audio("clip.mp4", vec![100i16; 48 * 10_000 * 2]);
    exporter.start_for_test(&NoMedia);
    exporter.step_for_test(0, 4980, &NoMedia);
    assert_eq!(
        exporter.player.state().variables.get("c_near"),
        Some(&Value::Number(0.0))
    );
    assert_eq!(
        exporter.player.state().variables.get("c_end"),
        Some(&Value::Number(0.0))
    );
    assert_eq!(
        exporter.player.state().variables.get("ended_count"),
        Some(&Value::Number(0.0))
    );
    // Frame straddling trim.end_ms (4980..5013): both cues fire before MediaEnds.
    exporter.step_for_test(4980, 5013, &NoMedia);
    assert_eq!(
        exporter.player.state().variables.get("c_near"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        exporter.player.state().variables.get("c_end"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        exporter.player.state().variables.get("ended_count"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        exporter.player.state().variables.get("ended_after_cues"),
        Some(&Value::Number(1.0)),
        "cues at trim.end_ms - 10 and trim.end_ms must fire before MediaEnds"
    );

    // 2. Untrimmed video with trailing cut [8000, 10000) on 10 s audio and cue at 7990 ms:
    // stepping across 7980..8013 fires the 7990 ms cue before MediaEnds (and never fires a cue at 8000 ms).
    let trailing = Course::from_json(
        r##"{
            "schema_version": 1, "id": "trailing-cues", "title": "Trailing Cues",
            "slide_size": {"w": 400, "h": 300},
            "variables": [
                {"name": "c_near", "value": 0},
                {"name": "c_cut", "value": 0},
                {"name": "ended_after_cue", "value": 0},
                {"name": "ended_count", "value": 0}
            ],
            "scenes": [{"id": "scene", "title": "Scene", "slides": [{
                "id": "slide", "title": "Slide", "background": "#FFFFFF", "duration_ms": 12000,
                "objects": [{
                    "id": "vid",
                    "kind": {
                        "type": "video", "src": "clip.mp4", "autoplay": true,
                        "cuts": [{"start_ms": 8000, "end_ms": 10000}],
                        "cues": [
                            {"id": "near", "at_ms": 7990.0, "name": "Near Cut"},
                            {"id": "in_cut", "at_ms": 8000.0, "name": "In Cut"}
                        ]
                    },
                    "frame": {"x": 0, "y": 0, "w": 100, "h": 100}
                }],
                "triggers": [
                    {
                        "when": {"event": "cue_reached", "object": "vid", "cue": "near"},
                        "action": {"action": "set_variable", "variable": "c_near", "value": 1}
                    },
                    {
                        "when": {"event": "cue_reached", "object": "vid", "cue": "in_cut"},
                        "action": {"action": "set_variable", "variable": "c_cut", "value": 1}
                    },
                    {
                        "when": {"event": "media_ends", "object": "vid"},
                        "condition": {"compare": {"variable": "c_near", "op": "eq", "value": 1}},
                        "action": {"action": "set_variable", "variable": "ended_after_cue", "value": 1}
                    },
                    {
                        "when": {"event": "media_ends", "object": "vid"},
                        "action": {"action": "set_variable", "variable": "ended_count", "value": 1}
                    }
                ]
            }]}]
        }"##,
    )
    .expect("trailing course parses");

    let mut exporter = crate::mp4::Exporter::new_with_provider(&trailing, 400, None).expect("exp");
    exporter.insert_test_audio("clip.mp4", vec![100i16; 48 * 10_000 * 2]);
    exporter.start_for_test(&NoMedia);
    exporter.step_for_test(0, 7980, &NoMedia);
    exporter.step_for_test(7980, 8013, &NoMedia);
    assert_eq!(
        exporter.player.state().variables.get("c_near"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        exporter.player.state().variables.get("c_cut"),
        Some(&Value::Number(0.0))
    );
    assert_eq!(
        exporter.player.state().variables.get("ended_count"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        exporter.player.state().variables.get("ended_after_cue"),
        Some(&Value::Number(1.0)),
        "kept cue before trailing cut must fire before MediaEnds"
    );
}

#[test]
fn m109_s4_silent_trailing_cut_video_never_decodes_removed_frames_and_ends_at_cut_start() {
    use coursecraft_course::MediaCut;
    use coursecraft_video::mp4::{Mp4Settings, Mp4Writer};

    // Build a tiny 10,000 ms silent MP4 (32x32, 2 fps = 20 frames).
    let dir = tempfile::tempdir().expect("tempdir");
    let mp4_path = dir.path().join("silent_10s.mp4");
    let settings = Mp4Settings {
        width: 32,
        height: 32,
        fps: 2,
        audio: None,
        video_bitrate_bps: 0,
    };
    let mut writer = Mp4Writer::create(&mp4_path, settings).expect("create mp4");
    let frame = vec![0x80u8; 32 * 32 * 4];
    for i in 0u64..20 {
        writer.write_frame(&frame, i * 500).expect("write frame");
    }
    writer.finish().expect("finish mp4");
    let bytes: std::sync::Arc<[u8]> = std::fs::read(&mp4_path).expect("read mp4").into();

    struct OneVideo(std::sync::Arc<[u8]>);
    impl crate::mp4::ExportMedia for OneVideo {
        fn bytes(&self, src: &str) -> Option<std::sync::Arc<[u8]>> {
            (src == "silent.mp4").then(|| std::sync::Arc::clone(&self.0))
        }
    }
    let media = OneVideo(bytes);
    let mut playback = crate::mp4::VideoPlayback::new(32);
    let mut warnings = Vec::new();
    playback.play(
        "vid",
        "silent.mp4",
        &media,
        0,
        &mut warnings,
        None,
        &[MediaCut {
            start_ms: 8000,
            end_ms: 10_000,
        }],
    );
    assert!(warnings.is_empty(), "{warnings:?}");

    // Before 8000 ms, decode timestamps stay strictly < 8000 ms and video has not ended.
    for t in [0u64, 4000, 7500, 7999] {
        let decode_ms = playback.decode_time_ms_for_test("vid", t);
        assert!(
            decode_ms.is_some_and(|ms| ms < 8000),
            "at t={t}, expected decode time < 8000, got {decode_ms:?}"
        );
        playback.update(t, &mut warnings);
        assert!(playback.take_ended_at(t).is_empty());
    }
    let held_pts = playback
        .frames()
        .get("vid")
        .map(|f| f.pts_ms)
        .expect("kept frame decoded before 8000 ms");
    assert!(
        held_pts < 8000,
        "kept frame pts must be < 8000, got {held_pts}"
    );

    // At t = 8000 and beyond, decode_time_ms returns None (never requests >= 8000),
    // update holds the last kept frame, and take_ended_at ends the silent video cleanly.
    assert_eq!(playback.decode_time_ms_for_test("vid", 8000), None);
    assert_eq!(playback.decode_time_ms_for_test("vid", 9500), None);
    playback.update(8000, &mut warnings);
    assert_eq!(
        playback.frames().get("vid").map(|f| f.pts_ms),
        Some(held_pts),
        "update at t=8000 must hold the last kept frame, not a removed frame"
    );
    assert_eq!(playback.take_ended_at(8000), vec!["vid".to_owned()]);
    assert!(
        playback.take_ended_at(8500).is_empty(),
        "ended video must not fire MediaEnded twice"
    );
}

/// A video trimmed to end at 5000 ms, with a cue just before that and a
/// media-ends counter: the cue must fire before the single end.
fn m109_s6_trim_end_course(cue_ms: u64) -> Course {
    Course::from_json(&format!(
        r##"{{
            "schema_version": 1, "id": "trim-end", "title": "Trim End",
            "slide_size": {{"w": 400, "h": 300}},
            "variables": [
                {{"name": "c_near", "value": 0}},
                {{"name": "ended_count", "value": 0}},
                {{"name": "ended_after_cue", "value": 0}}
            ],
            "scenes": [{{"id": "scene", "title": "Scene", "slides": [{{
                "id": "slide", "title": "Slide", "background": "#FFFFFF", "duration_ms": 12000,
                "objects": [{{
                    "id": "vid",
                    "kind": {{
                        "type": "video", "src": "clip.mp4", "autoplay": true,
                        "trim": {{"start_ms": 0, "end_ms": 5000}},
                        "cues": [{{"id": "near", "at_ms": {cue_ms}.0, "name": "Near End"}}]
                    }},
                    "frame": {{"x": 0, "y": 0, "w": 100, "h": 100}}
                }}],
                "triggers": [
                    {{
                        "when": {{"event": "cue_reached", "object": "vid", "cue": "near"}},
                        "action": {{"action": "set_variable", "variable": "c_near", "op": "add", "value": 1}}
                    }},
                    {{
                        "when": {{"event": "media_ends", "object": "vid"}},
                        "condition": {{"compare": {{"variable": "c_near", "op": "eq", "value": 1}}}},
                        "action": {{"action": "set_variable", "variable": "ended_after_cue", "op": "add", "value": 1}}
                    }},
                    {{
                        "when": {{"event": "media_ends", "object": "vid"}},
                        "action": {{"action": "set_variable", "variable": "ended_count", "op": "add", "value": 1}}
                    }}
                ]
            }}]}}]
        }}"##
    ))
    .expect("trim end course parses")
}

#[test]
fn m109_s6_audio_shorter_than_trim_end_fires_cue_then_media_ends_once() {
    use coursecraft_course::Value;

    // 4980 ms of sound against a trim end of 5000 ms: the file ends first,
    // so the clip must end at the file's end, after the 4970 ms cue.
    let course = m109_s6_trim_end_course(4970);
    let mut exporter = crate::mp4::Exporter::new_with_provider(&course, 400, None).expect("exp");
    exporter.insert_test_audio("clip.mp4", vec![100i16; 48 * 4980 * 2]);
    exporter.start_for_test(&NoMedia);
    exporter.step_for_test(0, 4970, &NoMedia);
    exporter.step_for_test(4970, 5003, &NoMedia);
    assert_eq!(
        exporter.player.state().variables.get("c_near"),
        Some(&Value::Number(1.0)),
        "cue at 4970 ms must fire before the clip ends at the file end"
    );
    assert_eq!(
        exporter.player.state().variables.get("ended_after_cue"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        exporter.player.state().variables.get("ended_count"),
        Some(&Value::Number(1.0)),
        "media ends exactly once at the file end, not waiting for 5000 ms"
    );
    exporter.step_for_test(5003, 6000, &NoMedia);
    assert_eq!(
        exporter.player.state().variables.get("ended_count"),
        Some(&Value::Number(1.0)),
        "media ends must not fire twice"
    );
}

#[test]
fn m109_s6_audio_longer_than_trim_end_still_ends_exactly_once() {
    use coursecraft_course::Value;

    // 10 s of sound against a trim end of 5000 ms: the runtime's own clock
    // governs the end, and it must still fire exactly once.
    let course = m109_s6_trim_end_course(4970);
    let mut exporter = crate::mp4::Exporter::new_with_provider(&course, 400, None).expect("exp");
    exporter.insert_test_audio("clip.mp4", vec![100i16; 48 * 10_000 * 2]);
    exporter.start_for_test(&NoMedia);
    exporter.step_for_test(0, 4970, &NoMedia);
    exporter.step_for_test(4970, 5003, &NoMedia);
    exporter.step_for_test(5003, 6000, &NoMedia);
    assert_eq!(
        exporter.player.state().variables.get("c_near"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        exporter.player.state().variables.get("ended_after_cue"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        exporter.player.state().variables.get("ended_count"),
        Some(&Value::Number(1.0)),
        "a clip longer than its trim end ends exactly once"
    );
}

#[test]
fn m109_s6_silent_video_shorter_than_trim_end_fires_cue_then_media_ends_once() {
    use coursecraft_course::Value;
    use coursecraft_video::mp4::{Mp4Settings, Mp4Writer};

    // A silent 4000 ms MP4 (32x32, 2 fps = 8 frames) trimmed to end at
    // 5000 ms: the file ends first, so the clip ends at the file's end.
    let dir = tempfile::tempdir().expect("tempdir");
    let mp4_path = dir.path().join("silent_4s.mp4");
    let settings = Mp4Settings {
        width: 32,
        height: 32,
        fps: 2,
        audio: None,
        video_bitrate_bps: 0,
    };
    let mut writer = Mp4Writer::create(&mp4_path, settings).expect("create mp4");
    let frame = vec![0x80u8; 32 * 32 * 4];
    for i in 0u64..8 {
        writer.write_frame(&frame, i * 500).expect("write frame");
    }
    writer.finish().expect("finish mp4");
    let bytes: Arc<[u8]> = std::fs::read(&mp4_path).expect("read mp4").into();

    struct OneVideo(Arc<[u8]>);
    impl ExportMedia for OneVideo {
        fn bytes(&self, src: &str) -> Option<Arc<[u8]>> {
            (src == "clip.mp4").then(|| Arc::clone(&self.0))
        }
    }
    let media = OneVideo(bytes);
    let course = m109_s6_trim_end_course(3900);
    let mut exporter = crate::mp4::Exporter::new_with_provider(&course, 400, None).expect("exp");
    exporter.start_for_test(&media);
    exporter.step_for_test(0, 3980, &media);
    exporter.step_for_test(3980, 4100, &media);
    assert_eq!(
        exporter.player.state().variables.get("c_near"),
        Some(&Value::Number(1.0)),
        "cue at 3900 ms must fire before the clip ends at the file end"
    );
    assert_eq!(
        exporter.player.state().variables.get("ended_after_cue"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        exporter.player.state().variables.get("ended_count"),
        Some(&Value::Number(1.0)),
        "silent video shorter than its trim end ends at the file end, exactly once"
    );
    exporter.step_for_test(4100, 6100, &media);
    assert_eq!(
        exporter.player.state().variables.get("ended_count"),
        Some(&Value::Number(1.0)),
        "media ends must not fire twice"
    );
}

#[test]
fn m53_b34_pages_extracts_rich_text_runs_and_marker_text() {
    let mut course = hello_course();
    course.scenes[0].slides.truncate(1);
    let slide = &mut course.scenes[0].slides[0];
    let template = slide
        .objects
        .iter()
        .find(|o| matches!(o.kind, coursecraft_course::ObjectKind::Text { .. }))
        .expect("hello course has a text object")
        .clone();
    slide.objects.clear();

    let make_run = |s: &str| coursecraft_course::TextRun {
        text: s.to_owned(),
        bold: None,
        italic: None,
        underline: None,
        strikethrough: None,
        baseline: None,
        letter_spacing: None,
        size: None,
        color: None,
        link: None,
        font: None,
        highlight: None,
        shadow: None,
        weight: None,
        caps: None,
        underline_style: None,
        underline_color: None,
    };

    let mut text_obj = template.clone();
    text_obj.id = "t1".to_owned();
    text_obj.name = "t1".to_owned();
    text_obj.frame.y = 10.0;
    if let coursecraft_course::ObjectKind::Text { text, runs, .. } = &mut text_obj.kind {
        *text = "stale plain".to_owned();
        *runs = vec![make_run("Rich "), make_run("Run")];
    }

    let mut marker_obj = template;
    marker_obj.id = "m1".to_owned();
    marker_obj.name = "m1".to_owned();
    marker_obj.frame.y = 50.0;
    marker_obj.kind = coursecraft_course::ObjectKind::Marker {
        title: "Marker Title".to_owned(),
        body: "stale body".to_owned(),
        runs: vec![make_run("Marker "), make_run("Body")],
        paragraphs: Vec::new(),
        icon: coursecraft_course::MarkerIcon::Info,
        color: None,
        label_width: None,
        label_side: None,
    };

    slide.objects.push(text_obj);
    slide.objects.push(marker_obj);

    let pages =
        review_pages(&course, &NoRenderMedia, &ReviewOptions::default()).expect("review pages");
    assert_eq!(pages.len(), 1);
    assert_eq!(
        pages[0].text,
        vec![
            "Rich Run".to_owned(),
            "Marker Title".to_owned(),
            "Marker Body".to_owned(),
        ]
    );
}

#[test]
fn m53_b34_docx_emits_br_for_newlines_and_pdf_encodes_unicode_title_utf16be() {
    let mut course = hello_course();
    course.title = "Café 日本語".to_owned();
    course.scenes[0].slides.truncate(1);

    let page = crate::pages::ReviewPage {
        heading: "Slide 1".to_owned(),
        jpeg: Vec::new(),
        width: 100,
        height: 100,
        notes: "Note 1\r\nNote 2".to_owned(),
        text: vec!["Line A\nLine B".to_owned()],
    };

    let docx = write_docx(&course, std::slice::from_ref(&page)).expect("write docx");
    let doc_xml = String::from_utf8(read_zip_part(&docx, "word/document.xml")).expect("utf8");
    assert!(
        doc_xml.contains("Line A</w:t><w:br/><w:t xml:space=\"preserve\">Line B"),
        "paragraph newlines should become <w:br/>: {doc_xml}"
    );
    assert!(
        doc_xml.contains("Note 1</w:t><w:br/><w:t xml:space=\"preserve\">Note 2"),
        "notes CRLF should become <w:br/>: {doc_xml}"
    );

    let pdf = write_pdf(&course, &[page]).expect("write pdf");
    let expected_hex: String = course
        .title
        .encode_utf16()
        .map(|u| format!("{u:04X}"))
        .collect();
    let expected_title = format!("/Title <FEFF{expected_hex}>");
    assert!(
        find(&pdf, expected_title.as_bytes()).is_some(),
        "PDF info dictionary should encode Unicode title as UTF-16BE hex"
    );
}

#[test]
fn m90_t1_mp4_export_with_video_and_static_slides_matches_reference() {
    let video_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/showcase/media/intro.mp4");
    let video_bytes: std::sync::Arc<[u8]> =
        std::fs::read(&video_path).expect("read intro.mp4").into();

    struct VideoTestMedia {
        bytes: std::sync::Arc<[u8]>,
    }

    impl crate::mp4::ExportMedia for VideoTestMedia {
        fn bytes(&self, src: &str) -> Option<std::sync::Arc<[u8]>> {
            (src == "intro.mp4").then(|| std::sync::Arc::clone(&self.bytes))
        }
    }

    let media = VideoTestMedia {
        bytes: std::sync::Arc::clone(&video_bytes),
    };

    let json = r##"{
        "schema_version": 1,
        "id": "m90-mp4-ref-test",
        "title": "M90 MP4 Reference Test",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Static",
                    "duration_ms": 400,
                    "objects": [
                        {
                            "id": "txt1",
                            "name": "Title",
                            "kind": {"type": "text", "text": "Slide 1"},
                            "frame": {"x": 80, "y": 60, "w": 600, "h": 80}
                        },
                        {
                            "id": "shp1",
                            "name": "Box",
                            "kind": {"type": "shape", "shape": "rectangle", "fill": "#2563EB"},
                            "frame": {"x": 80, "y": 180, "w": 400, "h": 240}
                        }
                    ]
                },
                {
                    "id": "s2",
                    "title": "Video",
                    "duration_ms": 600,
                    "objects": [
                        {
                            "id": "vid1",
                            "name": "Intro Video",
                            "kind": {"type": "video", "src": "intro.mp4", "autoplay": true},
                            "frame": {"x": 80, "y": 80, "w": 320, "h": 180}
                        }
                    ]
                }
            ]
        }]
    }"##;
    let course = coursecraft_course::Course::from_json(json).expect("course parses");

    let dir = tempfile::tempdir().expect("temp dir");
    let out = dir.path().join("ref.mp4");
    let opts = crate::mp4::Mp4Options {
        width: 320,
        fps: 10,
        slide_tail_ms: 0,
        max_total_ms: 60_000,
    };
    let report = crate::mp4::export_mp4(&course, &media, &out, &opts, &mut |_| true)
        .expect("export_mp4 succeeds");
    assert!(out.is_file());
    assert!(
        report.frames >= 10,
        "expected >= 10 frames, got {}",
        report.frames
    );
    let mp4_bytes = std::fs::read(&out).expect("read exported mp4");
    assert!(mp4_bytes.len() > 256);
    assert_eq!(&mp4_bytes[4..8], b"ftyp");

    // Verify persistent OffscreenRenderer produces byte-identical frames to fresh render_player_rgba
    // on both the static slide and the video slide, and that video frames differ across timestamps.
    struct FrameMedia {
        frame: Option<std::sync::Arc<coursecraft_playback::VideoFrame>>,
    }

    impl coursecraft_render::MediaSource for FrameMedia {
        fn get(&self, _src: &str) -> coursecraft_render::MediaFetch {
            coursecraft_render::MediaFetch::Missing
        }

        fn video_frame(
            &self,
            object: &str,
        ) -> Option<std::sync::Arc<coursecraft_playback::VideoFrame>> {
            (object == "vid1").then(|| self.frame.clone()).flatten()
        }
    }

    let mut player = coursecraft_logic::Player::new(&course).expect("player");
    player.handle(&coursecraft_logic::Input::Start);
    let mut renderer = coursecraft_render::OffscreenRenderer::new();

    // Static slide frames
    let empty_media = FrameMedia { frame: None };
    for ms in [0u32, 100, 200] {
        if ms > 0 {
            player.handle(&coursecraft_logic::Input::Tick { ms: 100 });
        }
        let t = f64::from(ms) / 1000.0;
        let persistent = renderer
            .render_player(&player, opts.width, &[], &empty_media, Some(t))
            .expect("persistent static");
        let fresh =
            coursecraft_render::render_player_rgba(&player, opts.width, &[], &empty_media, Some(t))
                .expect("fresh static");
        assert_eq!(persistent.pixels, fresh.pixels);
    }

    // Video slide frames from intro.mp4
    player.handle(&coursecraft_logic::Input::Next);
    let mut video = coursecraft_video::VideoFile::open(&video_path).expect("open intro.mp4");
    let mut rendered_video_frames = Vec::new();
    for (idx, ms) in [0u64, 250, 500].iter().enumerate() {
        let decoded = video.frame_at(*ms).expect("decode").expect("frame");
        let frame_arc = std::sync::Arc::new(coursecraft_playback::VideoFrame {
            pts_ms: decoded.pts_ms,
            width: decoded.width,
            height: decoded.height,
            rgba: decoded.rgba,
        });
        let vid_media = FrameMedia {
            frame: Some(frame_arc),
        };
        let t = 0.4 + (*ms as f64 / 1000.0);
        let persistent = renderer
            .render_player(&player, opts.width, &[], &vid_media, Some(t))
            .expect("persistent video");
        let fresh =
            coursecraft_render::render_player_rgba(&player, opts.width, &[], &vid_media, Some(t))
                .expect("fresh video");
        assert_eq!(
            persistent.pixels, fresh.pixels,
            "video frame {idx} mismatch"
        );
        rendered_video_frames.push(persistent.pixels.clone());
    }
    assert!(
        rendered_video_frames.windows(2).any(|w| w[0] != w[1]),
        "video slide frames should differ across timestamps"
    );
}

#[test]
fn m90_t5_publish_and_export_scoped_single_slide() {
    let course = hello_course();
    let first_id = course.scenes[0].slides[0].id.clone();
    let scoped = course
        .scoped_for_publish(&coursecraft_course::PublishScope::Slide(first_id))
        .expect("scoped single slide");
    assert_eq!(scoped.play_slide_count(), 1);

    let docx = export_docx(&scoped, &NoRenderMedia, &ReviewOptions::default())
        .expect("scoped docx review");
    assert!(docx.starts_with(b"PK"));

    let dir = tempfile::tempdir().expect("temp dir");
    let out = dir.path().join("scoped.mp4");
    let opts = crate::mp4::Mp4Options {
        width: 320,
        fps: 10,
        slide_tail_ms: 0,
        max_total_ms: 10_000,
    };
    let report = crate::mp4::export_mp4(&scoped, &NoMedia, &out, &opts, &mut |_| true)
        .expect("scoped mp4 export");
    assert!(report.frames > 0);
    assert!(out.exists());
}

fn off_slide_export_course() -> Course {
    Course::from_json(
        r##"{
            "schema_version": 1, "id": "s14a-export", "title": "S14a export",
            "slide_size": {"w": 400, "h": 300},
            "scenes": [{"id": "scene", "title": "Scene", "slides": [{
                "id": "slide", "title": "Slide", "background": "#FFFFFF", "duration_ms": 200,
                "objects": [
                    { "id": "off", "kind": {"type": "shape", "shape": "rectangle", "fill": "#FF0000"},
                      "frame": {"x": -100, "y": 50, "w": 80, "h": 80} },
                    { "id": "on", "kind": {"type": "shape", "shape": "rectangle", "fill": "#0000FF"},
                      "frame": {"x": 300, "y": 20, "w": 40, "h": 40} }
                ]
            }]}]
        }"##,
    )
    .expect("export course")
}

fn red_count(pixels: &[u8]) -> usize {
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 200 && p[1] < 80 && p[2] < 80)
        .count()
}

#[test]
fn m100_s14a_learners_never_see_off_slide_in_print_pdf_word_export() {
    let course = off_slide_export_course();
    let opts = coursecraft_render::RenderOptions {
        width: 400,
        mode: coursecraft_render::RenderMode::Authoring,
        layers: Vec::new(),
        at_ms: None,
    };
    let slide_img = coursecraft_render::render_slide_rgba(&course, "slide", &opts, &NoRenderMedia)
        .expect("slide picture");
    assert_eq!(
        red_count(&slide_img.pixels),
        0,
        "print/PDF/Word slide picture clips the off-slide object"
    );

    let pages =
        review_pages(&course, &NoRenderMedia, &ReviewOptions::default()).expect("review pages");
    assert_eq!(pages.len(), 1);
    let page = &pages[0];
    let decoded =
        coursecraft_media::decode_image(&page.jpeg, &coursecraft_media::Limits::default())
            .expect("decode page jpeg");
    assert_eq!(
        red_count(&decoded.pixels),
        0,
        "the review-page picture embedded by PDF and Word clips the off-slide object"
    );
    assert!(
        decoded.pixels.as_chunks::<4>().0.iter().any(|p| p[2] > 200),
        "the on-slide blue object is still in the exported page"
    );
    let pdf = write_pdf(&course, &pages).expect("write pdf");
    assert!(pdf.starts_with(b"%PDF"));
    let docx = write_docx(&course, &pages).expect("write docx");
    assert!(docx.starts_with(b"PK"));
}

#[test]
fn m100_s14a_learners_never_see_off_slide_in_video_export() {
    let course = off_slide_export_course();
    let mut exporter = crate::mp4::Exporter::new(&course, 400).expect("exporter");
    exporter.player.handle(&coursecraft_logic::Input::Start);
    let frame = exporter
        .render_frame(0, 400, &NoMedia)
        .expect("export frame");
    assert_eq!(frame.width, 400);
    assert_eq!(
        red_count(&frame.pixels),
        0,
        "video export must not show an object parked off the slide"
    );
    assert!(
        frame.pixels.as_chunks::<4>().0.iter().any(|p| p[2] > 200),
        "the on-slide object is rendered in the exported video frame"
    );
}

/// An installed Liberation Sans face, not embedded in the course.
struct LiberationSans;

impl coursecraft_render::SystemFontProvider for LiberationSans {
    fn load_face(
        &self,
        family: &str,
        _style: coursecraft_course::FontStyle,
    ) -> Option<(
        coursecraft_course::FontStyle,
        coursecraft_render::SystemFontData,
    )> {
        family.eq_ignore_ascii_case("liberation sans").then(|| {
            (
                coursecraft_course::FontStyle::Regular,
                coursecraft_render::SystemFontData {
                    bytes: Arc::from(
                        &include_bytes!("../../open-fonts/fonts/liberation-sans/regular.ttf")[..],
                    ),
                    face_index: 0,
                },
            )
        })
    }

    fn weights(&self, family: &str, italic: bool) -> Vec<u16> {
        if family.eq_ignore_ascii_case("liberation sans") && !italic {
            vec![400]
        } else {
            Vec::new()
        }
    }
}

fn installed_font_course() -> Course {
    Course::from_json(
        r##"{
          "schema_version": 1, "id": "c", "title": "C",
          "slide_size": { "w": 640, "h": 360 },
          "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s1", "title": "S1", "duration_ms": 1000, "background": "#FFFFFF",
            "objects": [{
              "id": "t1",
              "kind": { "type": "text", "text": "MWMWMW mmmm",
                "style": { "font": "Liberation Sans", "size": 48.0, "color": "#000000" } },
              "frame": { "x": 20.0, "y": 60.0, "w": 600.0, "h": 120.0 }
            }]
          }] }]
        }"##,
    )
    .expect("course")
}

#[test]
fn m108_b6_mp4_exporter_uses_the_installed_font_provider() {
    let course = installed_font_course();
    let provider: Arc<dyn coursecraft_render::SystemFontProvider> = Arc::new(LiberationSans);

    let mut plain = crate::mp4::Exporter::new_with_provider(&course, 640, None).expect("exporter");
    plain.player.handle(&coursecraft_logic::Input::Start);
    let plain_frame = plain
        .render_frame(0, 640, &NoMedia)
        .expect("plain frame")
        .pixels
        .clone();

    let mut installed =
        crate::mp4::Exporter::new_with_provider(&course, 640, Some(provider)).expect("exporter");
    installed.player.handle(&coursecraft_logic::Input::Start);
    let installed_frame = installed
        .render_frame(0, 640, &NoMedia)
        .expect("installed frame")
        .pixels
        .clone();

    assert_ne!(
        plain_frame, installed_frame,
        "the MP4 exporter must draw an installed family with its own face, not the bundled one"
    );
}

fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}:{}", bytes.len())
}

#[test]
fn m108_b10_western_document_is_byte_identical() {
    let mut course = hello_course();
    course.title = "Café".to_owned();
    let page = crate::pages::ReviewPage {
        heading: "1. Café".to_owned(),
        jpeg: Vec::new(),
        width: 0,
        height: 0,
        notes: "Crème brûlée – naïve façade.".to_owned(),
        text: vec!["Plain western text 123.".to_owned()],
    };
    let pdf = write_pdf(&course, std::slice::from_ref(&page)).expect("write pdf");
    assert_eq!(check_pdf(&pdf), 1);
    assert!(find(&pdf, b"/DeviceGray").is_none(), "no raster text");
    assert!(find(&pdf, b"ActualText").is_none(), "no marked content");
    assert_eq!(fnv1a_hex(&pdf), "ade3042da34a7ffc:993");
}

fn count_occurrences(haystack: &[u8], needle: &[u8]) -> usize {
    let mut count = 0;
    let mut start = 0usize;
    while let Some(at) = find(&haystack[start.min(haystack.len())..], needle) {
        count += 1;
        start = start.saturating_add(at).saturating_add(needle.len());
        if start >= haystack.len() {
            break;
        }
    }
    count
}

fn actual_text_needle(text: &str) -> String {
    let hex: String = text.encode_utf16().map(|u| format!("{u:04X}")).collect();
    format!("/ActualText <FEFF{hex}>")
}

/// Runs the test with no installed-font provider, so the bundled faces
/// alone must draw every script (as in the web player, and on a machine
/// without fonts for the script).
struct NoInstalledFonts;

impl NoInstalledFonts {
    fn new() -> Self {
        crate::pdf::set_no_installed_text_fonts_for_test(true);
        Self
    }
}

impl Drop for NoInstalledFonts {
    fn drop(&mut self) {
        crate::pdf::set_no_installed_text_fonts_for_test(false);
    }
}

fn plain_page(heading: &str, notes: &str, text: &[&str]) -> crate::pages::ReviewPage {
    crate::pages::ReviewPage {
        heading: heading.to_owned(),
        jpeg: Vec::new(),
        width: 0,
        height: 0,
        notes: notes.to_owned(),
        text: text.iter().map(|line| (*line).to_owned()).collect(),
    }
}

/// The `(width, height, x, bottom)` operands of the `cm` before the first
/// `Do` for `name` (such as `/Im1`) in the content streams.
fn placement_before(pdf: &[u8], name: &[u8]) -> (f32, f32, f32, f32) {
    let do_at = find(pdf, name).expect("picture is drawn");
    let cm_at = find_last(&pdf[..do_at], b" cm").expect("placement matrix");
    let start = find_last(&pdf[..cm_at], b"q ").expect("placement start") + 2;
    let operands = std::str::from_utf8(&pdf[start..cm_at]).expect("operands are ASCII");
    let values: Vec<f32> = operands
        .split_whitespace()
        .map(|token| token.parse().expect("operand is a number"))
        .collect();
    assert_eq!(values.len(), 6, "cm operands: {operands}");
    (values[0], values[3], values[4], values[5])
}

#[test]
fn m108_b10_polish_lines_are_drawn_without_question_marks() {
    let course = hello_course();
    let notes = "Zażółć gęślą jaźń";
    let page = plain_page("1. Slide", notes, &["Zaźółć jaźń gęślą"]);
    let pdf = write_pdf(&course, std::slice::from_ref(&page)).expect("write pdf");
    assert_eq!(check_pdf(&pdf), 1);
    assert!(
        find(&pdf, actual_text_needle(notes).as_bytes()).is_some(),
        "the Polish notes line is carried as searchable text"
    );
    assert!(
        find(&pdf, &encode_winansi(notes)).is_none(),
        "the Polish line is not written as WinAnsi question marks"
    );
    assert!(
        count_occurrences(&pdf, b"/DeviceGray") >= 2,
        "both Polish lines are drawn as pictures"
    );
}

#[test]
fn m108_b10_other_scripts_are_drawn_without_question_marks() {
    let course = hello_course();
    for no_fonts in [false, true] {
        let _no_fonts = no_fonts.then(NoInstalledFonts::new);
        for line in [
            "Привет мир",
            "مرحبا بالعالم",
            "नमस्ते दुनिया",
            "Γειά σου κόσμε",
            "你好世界",
            "שלום עולם",
            "สวัสดีชาวโลก",
            "こんにちは世界",
            "안녕하세요 세계",
            "İstanbul'da şeker ğüöçı",
        ] {
            let page = plain_page("1. Slide", line, &[]);
            let pdf = write_pdf(&course, std::slice::from_ref(&page)).expect("write pdf");
            assert_eq!(check_pdf(&pdf), 1, "{line} (no_fonts={no_fonts})");
            assert!(
                find(&pdf, b"/DeviceGray").is_some(),
                "{line} is drawn as a picture (no_fonts={no_fonts})"
            );
            assert!(
                find(&pdf, actual_text_needle(line).as_bytes()).is_some(),
                "{line} is carried as searchable text (no_fonts={no_fonts})"
            );
            assert!(
                find(&pdf, &encode_winansi(line)).is_none(),
                "{line} is not written as WinAnsi question marks (no_fonts={no_fonts})"
            );
        }
    }
}

#[test]
fn m108_b10_rtl_line_sits_at_the_right_margin() {
    let course = hello_course();
    for no_fonts in [false, true] {
        let _no_fonts = no_fonts.then(NoInstalledFonts::new);
        let page = plain_page("1. Slide", "مرحبا بالعالم", &["नमस्ते दुनिया"]);
        let pdf = write_pdf(&course, std::slice::from_ref(&page)).expect("write pdf");
        // The notes line is the first text picture on the page.
        let (width, _height, x, _bottom) = placement_before(&pdf, b"/Im1 Do");
        let right_margin = 842.0 - 36.0;
        assert!(
            (x + width - right_margin).abs() < 0.6,
            "right-to-left line ends at the right margin (no_fonts={no_fonts}): x={x} w={width}"
        );
        // The Hindi line after it is left-to-right and starts at the left margin.
        let (lwidth, _lheight, lx, _lbottom) = placement_before(&pdf, b"/Im2 Do");
        assert!(lwidth > 0.0);
        assert!(
            (lx - 36.0).abs() < 0.6,
            "left-to-right line starts at the left margin (no_fonts={no_fonts}): x={lx}"
        );
    }
}

#[test]
fn m108_b10_mixed_line_is_one_picture() {
    let course = hello_course();
    let line = "Hello مرحبا world 123";
    let page = plain_page("1. Slide", line, &[]);
    let pdf = write_pdf(&course, std::slice::from_ref(&page)).expect("write pdf");
    assert_eq!(check_pdf(&pdf), 1);
    assert_eq!(
        count_occurrences(&pdf, b"/DeviceGray"),
        1,
        "the whole mixed line is one picture, not half and half"
    );
    assert!(
        find(&pdf, actual_text_needle(line).as_bytes()).is_some(),
        "the mixed line is carried whole as searchable text"
    );
    assert!(
        find(&pdf, b"(Hello ????? world 123)").is_none(),
        "the Latin half is not drawn separately as text"
    );
}

#[test]
fn m108_b10_long_nonlatin_notes_flow_over_pages() {
    let course = hello_course();
    let page = plain_page(
        "1. Slide",
        &"مرحبا بالعالم هذا نص طويل للمراجعة. ".repeat(300),
        &[],
    );
    let pdf = write_pdf(&course, std::slice::from_ref(&page)).expect("write pdf");
    let count = check_pdf(&pdf);
    assert!(count > 1, "{count} pages for long notes");
    assert!(
        find(&pdf, b"continued").is_some(),
        "the continuation page is headed (continued)"
    );
    assert!(
        find(&pdf, b"/DeviceGray").is_some(),
        "the notes are drawn as pictures"
    );
}

#[test]
fn m108_b10_title_is_utf16be_in_the_pdf_information() {
    let mut course = hello_course();
    course.title = "مرحبا नमस्ते".to_owned();
    let page = plain_page("1. Slide", "notes", &[]);
    let pdf = write_pdf(&course, std::slice::from_ref(&page)).expect("write pdf");
    let hex: String = course
        .title
        .encode_utf16()
        .map(|u| format!("{u:04X}"))
        .collect();
    assert!(
        find(&pdf, format!("/Title <FEFF{hex}>").as_bytes()).is_some(),
        "the course title is a UTF-16BE string in the info dictionary"
    );
}

#[test]
fn m108_b10_very_long_word_stays_bounded() {
    let course = hello_course();
    // One unbroken word far longer than a line, well past any page.
    let page = plain_page("1. Slide", &"مرحبا".repeat(2000), &[]);
    let pdf = write_pdf(&course, std::slice::from_ref(&page)).expect("write pdf");
    let pages = check_pdf(&pdf);
    assert!(pages > 1 && pages <= 20, "{pages} pages for one long word");
    // Every text picture is a sane size, whatever the input claimed.
    let mut at = 0usize;
    let mut pictures = 0usize;
    while let Some(found) = find(&pdf[at..], b"/DeviceGray") {
        let start = at + found;
        let window = &pdf[start.saturating_sub(80)..start];
        let width_at = find_last(window, b"/Width ").expect("picture width") + 7;
        let digits: String = window[width_at..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .map(|b| *b as char)
            .collect();
        let width: u32 = digits.parse().expect("picture width is a number");
        assert!(width <= 2600, "text picture width stays bounded: {width}");
        pictures += 1;
        at = start + b"/DeviceGray".len();
    }
    assert!(pictures > 0 && pictures <= 2000, "{pictures} pictures");
}

#[test]
fn m108_b10_nonlatin_heading_is_drawn() {
    let course = hello_course();
    let heading = "1. Zażółć gęślą";
    let page = plain_page(heading, "plain notes", &[]);
    let pdf = write_pdf(&course, std::slice::from_ref(&page)).expect("write pdf");
    assert_eq!(check_pdf(&pdf), 1);
    assert!(
        find(&pdf, actual_text_needle(heading).as_bytes()).is_some(),
        "the heading is carried as searchable text"
    );
    assert!(
        find(&pdf, &encode_winansi(heading)).is_none(),
        "the heading is not written as WinAnsi question marks"
    );
}

#[test]
fn m108_b10_docx_keeps_nonlatin_text() {
    let course = hello_course();
    let page = plain_page("1. Zażółć", "مرحبا بالعالم", &["नमस्ते दुनिया", "Привет мир"]);
    let docx = write_docx(&course, std::slice::from_ref(&page)).expect("write docx");
    let document = String::from_utf8(read_zip_part(&docx, "word/document.xml")).expect("utf8");
    for expected in ["Zażółć", "مرحبا بالعالم", "नमस्ते दुनिया", "Привет мир"]
    {
        assert!(document.contains(expected), "Word keeps {expected:?}");
    }
}

#[test]
fn m108_b10_actual_text_marked_content_has_valid_pdf_syntax() {
    let course = hello_course();
    for no_fonts in [false, true] {
        let _no_fonts = no_fonts.then(NoInstalledFonts::new);
        let page = plain_page("1. Zażółć gęślą", "مرحبا بالعالم", &["こんにちは世界"]);
        let pdf = write_pdf(&course, std::slice::from_ref(&page)).expect("write pdf");
        assert_eq!(check_pdf(&pdf), 1, "no_fonts={no_fonts}");
        assert!(
            find(&pdf, b">>>>").is_none(),
            "PDF content streams must never contain stray `>>>>` brackets (no_fonts={no_fonts})"
        );

        let needle = b"/ActualText <FEFF";
        let mut start = 0usize;
        let mut checked = 0usize;
        while let Some(offset) = find(&pdf[start..], needle) {
            let mut cursor = start + offset + needle.len();
            let hex_start = cursor;
            while pdf.get(cursor).is_some_and(u8::is_ascii_hexdigit) {
                cursor += 1;
            }
            assert!(
                cursor > hex_start && (cursor - hex_start).is_multiple_of(4),
                "ActualText payload must be UTF-16BE hex (no_fonts={no_fonts})"
            );
            assert!(
                pdf.get(cursor..)
                    .is_some_and(|rest| rest.starts_with(b"> >> BDC\n")),
                "every /ActualText marked-content operator must end with `> >> BDC\\n` (no_fonts={no_fonts})"
            );
            checked += 1;
            start = cursor;
        }
        assert_eq!(
            checked, 3,
            "expected 3 rasterised lines (heading, notes, text) (no_fonts={no_fonts})"
        );
    }
}

/// Collect every `(width, height, x, bottom)` from `q ... cm /Im... Do Q`
/// placements across all PDF content streams.
fn all_image_placements(pdf: &[u8]) -> Vec<(f32, f32, f32, f32)> {
    let mut out = Vec::new();
    let mut start = 0usize;
    while let Some(offset) = find(&pdf[start..], b" cm /Im") {
        let cm_at = start + offset;
        let q_at = find_last(&pdf[..cm_at], b"q ").expect("placement start") + 2;
        let operands = std::str::from_utf8(&pdf[q_at..cm_at]).expect("operands are ASCII");
        let values: Vec<f32> = operands
            .split_whitespace()
            .map(|token| token.parse().expect("operand is a number"))
            .collect();
        assert_eq!(values.len(), 6, "cm operands: {operands}");
        out.push((values[0], values[3], values[4], values[5]));
        start = cm_at + b" cm /Im".len();
    }
    out
}

/// Collect every `(x, y)` from `1 0 0 1 x y Tm` text matrices across all PDF
/// content streams.
fn all_text_positions(pdf: &[u8]) -> Vec<(f32, f32)> {
    let needle = b" 1 0 0 1 ";
    let mut out = Vec::new();
    let mut start = 0usize;
    while let Some(offset) = find(&pdf[start..], needle) {
        let coords_start = start + offset + needle.len();
        let tm_rel = find(&pdf[coords_start..], b" Tm").expect("Tm operator");
        let coords = std::str::from_utf8(&pdf[coords_start..coords_start + tm_rel])
            .expect("Tm coords are ASCII");
        let values: Vec<f32> = coords
            .split_whitespace()
            .map(|token| token.parse().expect("coord is a number"))
            .collect();
        assert_eq!(values.len(), 2, "Tm coords: {coords}");
        out.push((values[0], values[1]));
        start = coords_start + tm_rel + b" Tm".len();
    }
    out
}

#[test]
fn m108_b10_long_nonlatin_heading_stays_on_page_and_spacing_is_ordered() {
    let course = hello_course();
    let notes = (1..=20)
        .map(|i| format!("Reviewer note line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let long_page = crate::pages::ReviewPage {
        heading: "مرحبا بالعالم عنوان طويل ".repeat(150),
        jpeg: vec![0xFF, 0xD8, 0xFF, 0xD9],
        width: 1280,
        height: 720,
        notes,
        text: Vec::new(),
    };
    let pdf = write_pdf(&course, std::slice::from_ref(&long_page)).expect("write pdf");
    let pages = check_pdf(&pdf);
    assert!(
        pages <= 3,
        "long non-Latin heading must not explode continuation pages, got {pages} pages"
    );
    let image_placements = all_image_placements(&pdf);
    assert!(
        !image_placements.is_empty(),
        "expected slide and heading placements"
    );
    for (w, h, x, y) in &image_placements {
        assert!(
            *y >= 36.0,
            "image placement fell below bottom margin: w={w} h={h} x={x} y={y}"
        );
    }
    let text_positions = all_text_positions(&pdf);
    assert_eq!(text_positions.len(), 20, "all 20 note lines were placed");
    for (x, y) in &text_positions {
        assert!(
            *y >= 36.0,
            "text placement fell below bottom margin: x={x} y={y}"
        );
    }

    // A 2-line heading uses tighter spacing between its two lines (HEADING_SIZE + 4)
    // than below its second line (HEADING_SIZE + 8, matching a 1-line heading).
    let one_line_page = crate::pages::ReviewPage {
        heading: "مرحبا بالعالم عنوان".to_owned(),
        jpeg: vec![0xFF, 0xD8, 0xFF, 0xD9],
        width: 1280,
        height: 720,
        notes: String::new(),
        text: Vec::new(),
    };
    let one_pdf = write_pdf(&course, std::slice::from_ref(&one_line_page)).expect("write pdf");
    let (_, one_img_h, _, one_img_y) = placement_before(&one_pdf, b"/Im0 Do");
    let (_, _, _, one_head_bottom) = placement_before(&one_pdf, b"/Im1 Do");
    let one_gap_below = one_head_bottom - (one_img_y + one_img_h);

    let two_line_page = crate::pages::ReviewPage {
        heading: "مرحبا بالعالم عنوان ".repeat(10),
        jpeg: vec![0xFF, 0xD8, 0xFF, 0xD9],
        width: 1280,
        height: 720,
        notes: String::new(),
        text: Vec::new(),
    };
    let two_pdf = write_pdf(&course, std::slice::from_ref(&two_line_page)).expect("write pdf");
    let (_, two_img_h, _, two_img_y) = placement_before(&two_pdf, b"/Im0 Do");
    let (_, _, _, line1_bottom) = placement_before(&two_pdf, b"/Im1 Do");
    let (_, _, _, line2_bottom) = placement_before(&two_pdf, b"/Im2 Do");
    let inter_line_step = line1_bottom - line2_bottom;
    let two_gap_below = line2_bottom - (two_img_y + two_img_h);
    assert!(
        (inter_line_step - 20.0).abs() < 1.5,
        "2-line heading inter-line step should be ~20 pt (HEADING_SIZE + 4), got {inter_line_step}"
    );
    assert!(
        (two_gap_below - one_gap_below).abs() < 1.5,
        "gap below line 2 ({two_gap_below}) should match 1-line heading gap ({one_gap_below}), not shrink by 4 pt"
    );
}

#[test]
fn m108_b10_no_ink_non_winansi_lines_do_not_emit_question_marks() {
    let course = hello_course();
    let page = plain_page(
        "\u{200B}",
        "\u{200B}\n\u{200F}\n\u{FEFF}\n\u{200C}\u{200D}",
        &["\u{200B}", "\u{200C}\u{200D}", "Visible line"],
    );
    let pdf = write_pdf(&course, std::slice::from_ref(&page)).expect("write pdf");
    assert_eq!(check_pdf(&pdf), 1);
    assert!(
        find(&pdf, b"(?) Tj").is_none(),
        "no-ink non-WinAnsi lines must not fall back to `(?) Tj`"
    );
    assert!(
        find(&pdf, b"(??) Tj").is_none(),
        "no-ink non-WinAnsi lines must not fall back to `(??) Tj`"
    );
    assert!(
        find(&pdf, b"(Visible line) Tj").is_some(),
        "visible lines after no-ink lines still render"
    );
}

#[test]
fn m108_b6_review_pages_use_the_installed_font_provider() {
    let course = installed_font_course();
    let provider: Arc<dyn coursecraft_render::SystemFontProvider> = Arc::new(LiberationSans);
    let options = ReviewOptions::default();

    let plain =
        review_pages_with_provider(&course, &NoRenderMedia, &options, None).expect("plain pages");
    let installed = review_pages_with_provider(&course, &NoRenderMedia, &options, Some(provider))
        .expect("installed pages");

    assert_ne!(
        plain[0].jpeg, installed[0].jpeg,
        "PDF/Word review pictures must draw an installed family with its own face, not the bundled one"
    );
}

#[test]
fn m108_b12_pdf_without_installed_fonts_draws_scripts_across_weights() {
    let _no_fonts = NoInstalledFonts::new();
    let course = hello_course();
    for (heading, notes, text) in [
        ("1. Привет мир", "مرحبا بالعالم", "नमस्ते दुनिया"),
        ("2. Γειά σου κόσμε", "你好世界", "שלום עולם"),
        ("3. こんにちは世界", "안녕하세요 세계", "สวัสดีชาวโลก"),
        (
            "4. İstanbul'da şeker ğüöçı",
            "Zażółć gęślą jaźń",
            "Hello مرحبا 123",
        ),
    ] {
        let page = plain_page(heading, notes, &[text]);
        let pdf = write_pdf(&course, std::slice::from_ref(&page)).expect("write pdf");
        assert_eq!(check_pdf(&pdf), 1, "{heading}");
        assert_eq!(
            count_occurrences(&pdf, b"/DeviceGray"),
            3,
            "bold heading, regular notes, and regular slide text must all rasterise without installed fonts: {heading}"
        );
        for line in [heading, notes, text] {
            assert!(
                find(&pdf, actual_text_needle(line).as_bytes()).is_some(),
                "{line} is carried as searchable ActualText"
            );
            assert!(
                find(&pdf, &encode_winansi(line)).is_none(),
                "{line} must not fall back to WinAnsi question marks"
            );
        }
        assert!(
            find(&pdf, b">>>>").is_none(),
            "ActualText syntax stays valid without installed fonts"
        );
        let placements = all_image_placements(&pdf);
        assert_eq!(placements.len(), 3, "three text pictures placed: {heading}");
        for (w, h, _x, _bottom) in placements {
            assert!(
                w > 0.0 && h > 0.0,
                "rasterised text has visible bounds: {heading}"
            );
        }
    }
}
