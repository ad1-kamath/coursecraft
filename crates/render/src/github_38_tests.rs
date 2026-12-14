//! GitHub #38: a font whose own metrics put its line gap below the glyphs ("Lato Web",
//! USE_TYPO_METRICS with a small typo ascender) sits where Windows apps put it, not high
//! in its line.

use std::sync::Arc;

use coursecraft_course::{Align, Autofit, Baseline, Course, VAlign};
use coursecraft_media::text_metrics::INTER_REGULAR;
use egui::{Color32, Rect, pos2};

use crate::compose::ResolvedTextRun;
use crate::media::{MediaFetch, MediaSource};
use crate::text_layout::layout_text;

/// Inter with "Lato Web"-style vertical metrics: USE_TYPO_METRICS on, a typo ascender
/// 0.18 em below its win ascent and a 0.2 em typo line gap.
pub(crate) fn inter_with_web_metrics() -> Vec<u8> {
    let mut bytes = INTER_REGULAR.to_vec();
    let num_tables = usize::from(u16::from_be_bytes([bytes[4], bytes[5]]));
    let (mut os2, mut head) = (None, None);
    for i in 0..num_tables {
        let rec = 12 + 16 * i;
        let off = u32::from_be_bytes([
            bytes[rec + 8],
            bytes[rec + 9],
            bytes[rec + 10],
            bytes[rec + 11],
        ]) as usize;
        match &bytes[rec..rec + 4] {
            b"OS/2" => os2 = Some(off),
            b"head" => head = Some(off),
            _ => {}
        }
    }
    let (os2, head) = (os2.expect("OS/2 table"), head.expect("head table"));
    let upem = f32::from(u16::from_be_bytes([bytes[head + 18], bytes[head + 19]]));
    let win_ascent = f32::from(u16::from_be_bytes([bytes[os2 + 74], bytes[os2 + 75]]));
    let put = |b: &mut Vec<u8>, at: usize, v: i16| b[at..at + 2].copy_from_slice(&v.to_be_bytes());
    put(
        &mut bytes,
        os2 + 68,
        (win_ascent - 0.18 * upem).round() as i16,
    ); // typo ascender
    put(&mut bytes, os2 + 72, (0.2 * upem).round() as i16); // typo line gap
    let fs = u16::from_be_bytes([bytes[os2 + 62], bytes[os2 + 63]]) | 0x80; // USE_TYPO_METRICS
    bytes[os2 + 62..os2 + 64].copy_from_slice(&fs.to_be_bytes());
    bytes
}

struct WebFont(Arc<[u8]>);

impl MediaSource for WebFont {
    fn get(&self, src: &str) -> MediaFetch {
        if src == "fonts/web.ttf" {
            MediaFetch::Ready(self.0.clone())
        } else {
            MediaFetch::Missing
        }
    }
}

fn run(font: Option<&str>) -> ResolvedTextRun {
    ResolvedTextRun {
        weight: None,
        highlight: None,
        shadow: false,
        text: "X".to_owned(),
        size: 100.0,
        color: Color32::BLACK,
        bold: false,
        italic: false,
        underline: false,
        link: None,
        font: font.map(str::to_owned),
        strikethrough: false,
        baseline: Baseline::Normal,
        letter_spacing: 0.0,
        caps: coursecraft_course::TextCaps::None,
        underline_style: None,
        underline_color: None,
    }
}

#[test]
fn web_metrics_font_has_a_baseline_shift_and_inter_none() {
    let web = inter_with_web_metrics();
    let shift = coursecraft_media::baseline_shift_fraction(&web, 0);
    assert!((shift - 0.18).abs() < 0.01, "shift {shift}");
    assert_eq!(
        coursecraft_media::baseline_shift_fraction(INTER_REGULAR, 0),
        0.0
    );
    assert_eq!(
        coursecraft_media::baseline_shift_fraction(b"not a font", 0),
        0.0
    );
}

#[test]
fn web_metrics_font_text_moves_down_by_its_shift() {
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let course = Course::from_json(
        r#"{"schema_version":1,"id":"w","title":"W","slide_size":{"w":1280,"h":720},
          "fonts":[{"family":"Web Face","style":"regular","src":"fonts/web.ttf"}],
          "scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"S","objects":[]}]}]}"#,
    )
    .expect("course parses");
    crate::install_course_fonts(&ctx, &course, &WebFont(Arc::from(inter_with_web_metrics())));
    ctx.run_ui(egui::RawInput::default(), |_ui| {})
        .drop_without_applying_deltas();

    let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 400.0));
    let top_of = |font: Option<&str>| {
        let laid = layout_text(
            &ctx,
            rect,
            1.0,
            &[run(font)],
            &[],
            Align::Left,
            VAlign::Top,
            Autofit::None,
        );
        laid.paragraphs.first().expect("a paragraph").pos.y
    };
    let font = crate::slide_font_named(&ctx, Some("Web Face"), false, false, 100.0);
    let shift = crate::baseline_shift(&ctx, &font);
    assert!((shift - 18.0).abs() < 1.0, "shift {shift}");
    assert!((top_of(Some("Web Face")) - shift).abs() < 0.01);
    // Inter has no shift: its paragraph starts at the top of the box.
    assert_eq!(top_of(None), 0.0);
}
