//! M104 s9: the language sample courses lay out in the offscreen renderer
//! with the right language and direction inputs, and no text overflows its
//! box (judged with the bundled fonts' metrics, so no installed font is
//! needed).

use coursecraft_course::{Course, Object, ObjectKind, ParagraphDirection, Severity};
use egui::epaint::text::TextDirection as JobDirection;
use egui::{Color32, Rect, pos2, vec2};

use crate::compose::resolve_text_runs;
use crate::media::{MediaFetch, MediaSource};
use crate::offscreen::{RenderOptions, render_slide_rgba};

const ARABIC_JSON: &str = include_str!("../../../examples/languages-arabic/course.json");
const HINDI_JSON: &str = include_str!("../../../examples/languages-hindi/course.json");
const JAPANESE_JSON: &str = include_str!("../../../examples/languages-japanese/course.json");

struct NoMedia;
impl MediaSource for NoMedia {
    fn get(&self, _src: &str) -> MediaFetch {
        MediaFetch::Missing
    }
}

fn text_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let output = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    output.drop_without_applying_deltas();
    ctx
}

/// Every text object of a course, base layer and layers, with its slide id.
fn text_objects(course: &Course) -> Vec<(String, &Object)> {
    let mut out = Vec::new();
    for scene in &course.scenes {
        for slide in &scene.slides {
            for object in &slide.objects {
                if matches!(object.kind, ObjectKind::Text { .. }) {
                    out.push((slide.id.clone(), object));
                }
            }
            for layer in &slide.layers {
                for object in &layer.objects {
                    if matches!(object.kind, ObjectKind::Text { .. }) {
                        out.push((slide.id.clone(), object));
                    }
                }
            }
        }
    }
    out
}

/// The (left, right) screen edges of a paragraph's first-row glyphs.
fn first_row_edges(paragraph: &crate::text_layout::LaidParagraph) -> (f32, f32) {
    let row = paragraph.galley.rows.first().expect("one row");
    let mut left = f32::INFINITY;
    let mut right = f32::NEG_INFINITY;
    for glyph in &row.glyphs {
        left = left.min(paragraph.pos.x + row.pos.x + glyph.pos.x);
        right = right.max(paragraph.pos.x + row.pos.x + glyph.pos.x + glyph.advance_width);
    }
    (left, right)
}

fn check_sample(json: &str, label: &str, language: &str) -> (Course, egui::Context) {
    let course = Course::from_json(json).unwrap_or_else(|e| panic!("{label} must load: {e}"));
    assert_eq!(course.language.as_deref(), Some(language), "{label}");
    let errors: Vec<String> = course
        .validate()
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect();
    assert!(errors.is_empty(), "{label} must validate clean: {errors:?}");

    let ctx = text_ctx();
    crate::text_layout::set_text_language(&ctx, Some(language));

    let objects = text_objects(&course);
    assert!(
        objects.len() >= 7,
        "{label} must have several text objects, got {}",
        objects.len()
    );

    for (slide_id, object) in &objects {
        let ObjectKind::Text {
            text,
            style,
            runs,
            paragraphs,
            autofit,
            ..
        } = &object.kind
        else {
            panic!("{}:{} must be a text object", slide_id, object.id);
        };
        let frame = object.frame;
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(frame.w, frame.h));
        let resolved = resolve_text_runs(
            text,
            style,
            runs,
            None,
            Color32::BLACK,
            Color32::BLACK,
            Some(&course.theme),
        );
        let laid = crate::text_layout::layout_text(
            &ctx,
            rect,
            1.0,
            &resolved,
            paragraphs,
            style.align,
            style.valign,
            *autofit,
        );
        assert!(
            laid.fits(rect),
            "{label} {}:{} must fit its box {}x{} (laid out {}x{}, text {:?})",
            slide_id,
            object.id,
            frame.w,
            frame.h,
            laid.width,
            laid.height,
            text
        );
        // Every laid-out paragraph carries the course language and the job
        // direction its paragraph style asks for.
        for (index, paragraph) in laid.paragraphs.iter().enumerate() {
            assert_eq!(
                paragraph.galley.job.language.as_deref(),
                Some(language),
                "{label} {}:{} paragraph {index} language",
                slide_id,
                object.id
            );
            let expected = paragraphs
                .get(index)
                .map_or(ParagraphDirection::Auto, |p| p.direction);
            let expected_job = match expected {
                ParagraphDirection::Auto => JobDirection::Auto,
                ParagraphDirection::Ltr => JobDirection::LeftToRight,
                ParagraphDirection::Rtl => JobDirection::RightToLeft,
            };
            assert_eq!(
                paragraph.galley.job.direction, expected_job,
                "{label} {}:{} paragraph {index} job direction",
                slide_id, object.id
            );
            assert!(
                !paragraph.galley.rows.is_empty(),
                "{label} {}:{} paragraph {index} must have a row",
                slide_id,
                object.id
            );
        }
        // Laying out must not drop or reorder the text.
        let laid_text: Vec<String> = laid
            .paragraphs
            .iter()
            .map(|p| p.galley.text().to_owned())
            .collect();
        assert_eq!(
            laid_text.join("\n"),
            text.as_str(),
            "{label} {}:{} laid-out text must equal the source text",
            slide_id,
            object.id
        );
    }

    // The offscreen renderer draws every slide without a panic and at the
    // requested width (slide aspect kept).
    for scene in &course.scenes {
        for slide in &scene.slides {
            let opts = RenderOptions {
                width: 320,
                ..RenderOptions::default()
            };
            let img = render_slide_rgba(&course, &slide.id, &opts, &NoMedia)
                .unwrap_or_else(|e| panic!("{label} {} must render offscreen: {e}", slide.id));
            assert_eq!(img.width, 320, "{label} {} render width", slide.id);
            assert_eq!(img.height, 180, "{label} {} render height", slide.id);
        }
    }
    (course, ctx)
}

#[test]
fn m104_s9_arabic_sample_lays_out_rtl_with_bullets_on_the_right() {
    let (course, ctx) = check_sample(ARABIC_JSON, "arabic", "ar");
    // The title is an explicit RTL paragraph aligned to the start (right).
    let slide = course.slide("s-intro").expect("intro slide");
    let (title, _) = slide.object("title").expect("title object");
    let ObjectKind::Text {
        text,
        style,
        runs,
        paragraphs,
        autofit,
        ..
    } = &title.kind
    else {
        panic!("title must be text");
    };
    let resolved = resolve_text_runs(
        text,
        style,
        runs,
        None,
        Color32::BLACK,
        Color32::BLACK,
        Some(&course.theme),
    );
    let laid = crate::text_layout::layout_text(
        &ctx,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(title.frame.w, title.frame.h)),
        1.0,
        &resolved,
        paragraphs,
        style.align,
        style.valign,
        *autofit,
    );
    let (_, right) = first_row_edges(&laid.paragraphs[0]);
    assert!(
        (right - title.frame.w).abs() < 1.5,
        "Arabic title right edge at the box edge {}, got {right}",
        title.frame.w
    );

    // Each bullet sits to the right of its text, one indent step in.
    let slide = course.slide("s-list").expect("list slide");
    let (habits, _) = slide.object("habits").expect("habits object");
    let ObjectKind::Text {
        text,
        style,
        runs,
        paragraphs,
        autofit,
        ..
    } = &habits.kind
    else {
        panic!("habits must be text");
    };
    let resolved = resolve_text_runs(
        text,
        style,
        runs,
        None,
        Color32::BLACK,
        Color32::BLACK,
        Some(&course.theme),
    );
    let laid = crate::text_layout::layout_text(
        &ctx,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(habits.frame.w, habits.frame.h)),
        1.0,
        &resolved,
        paragraphs,
        style.align,
        style.valign,
        *autofit,
    );
    assert_eq!(laid.paragraphs.len(), 3, "three bulleted paragraphs");
    for paragraph in &laid.paragraphs {
        let (_, text_right) = first_row_edges(paragraph);
        assert!(
            (text_right - (habits.frame.w - 24.0)).abs() < 1.5,
            "bullet text right edge at right inset minus indent, got {text_right}"
        );
        let marker = paragraph.marker.as_ref().expect("bullet marker");
        assert!(
            marker.pos.x > text_right,
            "marker {} must sit right of the text edge {text_right}",
            marker.pos.x
        );
    }
}

#[test]
fn m104_s9_hindi_sample_numbered_list_lays_out_ltr_and_fits() {
    let (course, ctx) = check_sample(HINDI_JSON, "hindi", "hi");
    let slide = course.slide("s-list").expect("list slide");
    let (steps, _) = slide.object("steps").expect("steps object");
    let ObjectKind::Text {
        text,
        style,
        runs,
        paragraphs,
        autofit,
        ..
    } = &steps.kind
    else {
        panic!("steps must be text");
    };
    assert!(text.contains("क्ष"), "conjuncts present in the source text");
    let resolved = resolve_text_runs(
        text,
        style,
        runs,
        None,
        Color32::BLACK,
        Color32::BLACK,
        Some(&course.theme),
    );
    let laid = crate::text_layout::layout_text(
        &ctx,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(steps.frame.w, steps.frame.h)),
        1.0,
        &resolved,
        paragraphs,
        style.align,
        style.valign,
        *autofit,
    );
    assert_eq!(laid.paragraphs.len(), 3, "three numbered paragraphs");
    for (index, paragraph) in laid.paragraphs.iter().enumerate() {
        let marker = paragraph.marker.as_ref().expect("number marker");
        assert!(
            marker.pos.x < steps.frame.w,
            "number marker of paragraph {index} sits inside the box"
        );
        let (left, _) = first_row_edges(paragraph);
        assert!(
            left >= 0.0 && marker.pos.x <= left + 0.5,
            "numbered paragraph {index} marker {} is left of its text at {left}",
            marker.pos.x
        );
    }
}

#[test]
fn m104_s9_japanese_sample_wraps_with_kinsoku_and_no_line_starts_with_punctuation() {
    let (course, ctx) = check_sample(JAPANESE_JSON, "japanese", "ja");
    let slide = course.slide("s-paragraph").expect("paragraph slide");
    let (long_text, _) = slide.object("long-text").expect("long text object");
    let ObjectKind::Text {
        text,
        style,
        runs,
        paragraphs,
        autofit,
        ..
    } = &long_text.kind
    else {
        panic!("long-text must be text");
    };
    let resolved = resolve_text_runs(
        text,
        style,
        runs,
        None,
        Color32::BLACK,
        Color32::BLACK,
        Some(&course.theme),
    );
    let laid = crate::text_layout::layout_text(
        &ctx,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(long_text.frame.w, long_text.frame.h)),
        1.0,
        &resolved,
        paragraphs,
        style.align,
        style.valign,
        *autofit,
    );
    let paragraph = &laid.paragraphs[0];
    assert!(
        paragraph.galley.rows.len() > 1,
        "the long paragraph must wrap in its {}px-wide box, got {} row(s)",
        long_text.frame.w,
        paragraph.galley.rows.len()
    );
    // Kinsoku: no row may start with closing punctuation.
    for (row_index, row) in paragraph.galley.rows.iter().enumerate() {
        if let Some(first) = row.glyphs.first() {
            assert!(
                !matches!(first.chr, '、' | '。' | '！' | '？' | '）' | '」' | '』'),
                "row {row_index} must not start with {:?}",
                first.chr
            );
        }
    }
}
