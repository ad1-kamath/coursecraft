//! JSON builders for the slides and objects the conversion makes. Everything is plain
//! `serde_json` so the finished course goes through `Course::from_json` and `validate`.

use coursecraft_course::{ListKind, Size};
use serde_json::{Value, json};

use crate::html::{Piece, Run};

/// Outer margin of a built slide, in pixels.
pub(crate) const MARGIN: f64 = 48.0;

/// A slide with the given objects. The caller gives it its id.
pub(crate) fn slide(title: &str, objects: Vec<Value>) -> Value {
    json!({ "id": "", "title": title, "objects": objects })
}

fn frame(x: f64, y: f64, w: f64, h: f64) -> Value {
    json!({ "x": x, "y": y, "w": w, "h": h })
}

/// A frame of `w` by `h` centred on the slide and kept inside it.
fn centred(size: Size, w: f64, h: f64) -> Value {
    let sw = f64::from(size.w);
    let sh = f64::from(size.h);
    let w = w.min(sw);
    let h = h.min(sh);
    frame((sw - w) / 2.0, (sh - h) / 2.0, w, h)
}

/// A text object. `style` is one of the built-in text styles (`h1`, `h2`, `h3`, `normal`).
pub(crate) fn text_object(
    id: &str,
    text: &str,
    frame_at: (f64, f64, f64, f64),
    style: &str,
) -> Value {
    let (x, y, w, h) = frame_at;
    let size = match style {
        "h1" => 40,
        "h2" => 32,
        "h3" => 26,
        _ => 22,
    };
    json!({
        "id": id,
        "kind": {
            "type": "text",
            "text": text,
            "style": { "size": size, "bold": style != "normal" },
            "text_style": style,
        },
        "frame": frame(x, y, w, h),
    })
}

/// The title slide: one centred text object holding `title`.
pub(crate) fn title_slide(size: Size, title: &str) -> Value {
    let sw = f64::from(size.w);
    let sh = f64::from(size.h);
    let h = 120.0_f64.min(sh);
    let object = json!({
        "id": "title",
        "kind": {
            "type": "text",
            "text": title,
            "style": { "size": 48, "bold": true, "align": "center", "valign": "middle" },
        },
        "frame": frame(MARGIN.min(sw / 4.0), (sh - h) / 2.0, sw - 2.0 * MARGIN.min(sw / 4.0), h),
    });
    slide(title, vec![object])
}

/// A slide that shows `title` at the top and `message` under it.
pub(crate) fn message_slide(size: Size, title: &str, message: &str) -> Value {
    let sw = f64::from(size.w);
    let sh = f64::from(size.h);
    let m = MARGIN.min(sw / 4.0).min(sh / 4.0);
    let head_h = 80.0_f64.min(sh / 3.0);
    let objects = vec![
        text_object("title", title, (m, m, sw - 2.0 * m, head_h), "h1"),
        text_object(
            "message",
            message,
            (
                m,
                m + head_h + 16.0,
                sw - 2.0 * m,
                (sh - 2.0 * m - head_h - 16.0).max(40.0),
            ),
            "normal",
        ),
    ];
    slide(title, objects)
}

/// A picture centred on the slide, 640 by 360.
pub(crate) fn picture_object(size: Size, src: &str, alt: &str) -> Value {
    json!({
        "id": "picture",
        "kind": { "type": "image", "src": src, "alt": alt },
        "frame": centred(size, 640.0, 360.0),
    })
}

/// An audio player centred on the slide, 560 by 64.
pub(crate) fn audio_object(size: Size, src: &str) -> Value {
    json!({
        "id": "audio",
        "kind": { "type": "audio", "src": src },
        "frame": centred(size, 560.0, 64.0),
    })
}

/// A video centred on the slide, 720 by 405.
pub(crate) fn video_object(size: Size, src: &str) -> Value {
    json!({
        "id": "video",
        "kind": { "type": "video", "src": src },
        "frame": centred(size, 720.0, 405.0),
    })
}

/// A web object over the whole slide, playing the folder `path` from `entry`.
pub(crate) fn web_object(size: Size, path: &str, entry: &str) -> Value {
    json!({
        "id": "web",
        "kind": { "type": "web", "source": { "type": "folder", "path": path, "entry": entry } },
        "frame": frame(0.0, 0.0, f64::from(size.w), f64::from(size.h)),
    })
}

/// Height of the title text of a page slide.
const HEADING_H: f64 = 56.0;
/// Space under the title text.
const HEADING_GAP: f64 = 8.0;
/// Space kept free under the body text.
const BOTTOM: f64 = 32.0;

/// The title text at the top of a page slide, in the built-in text style `style`.
pub(crate) fn heading_object(size: Size, text: &str, style: &str) -> Value {
    let sw = f64::from(size.w);
    let m = MARGIN.min(sw / 4.0);
    text_object(
        "title",
        text,
        (m, m.min(f64::from(size.h) / 4.0), sw - 2.0 * m, HEADING_H),
        style,
    )
}

fn run_json(run: &Run, force_bold: bool) -> Value {
    let mut v = json!({ "text": run.text });
    if run.bold || force_bold {
        v["bold"] = Value::from(true);
    }
    if run.italic {
        v["italic"] = Value::from(true);
    }
    if run.underline {
        v["underline"] = Value::from(true);
    }
    if let Some(url) = &run.link {
        v["link"] = json!({ "type": "url", "url": url });
    }
    v
}

/// The body text of a page slide: the text and heading pieces as `\n`-separated paragraphs
/// with their runs and list kinds, in the `normal` text style under the title.
pub(crate) fn rich_text_object(size: Size, pieces: &[Piece]) -> Value {
    let sw = f64::from(size.w);
    let sh = f64::from(size.h);
    let m = MARGIN.min(sw / 4.0).min(sh / 4.0);
    let y = m + HEADING_H + HEADING_GAP;
    let mut text = String::new();
    let mut runs: Vec<Value> = Vec::new();
    let mut paragraphs: Vec<Value> = Vec::new();
    let mut any_list = false;
    let mut first = true;
    for piece in pieces {
        let (piece_runs, list, heading) = match piece {
            Piece::Heading { runs, .. } => (runs, None, true),
            Piece::Paragraph { runs, list } => (runs, *list, false),
            _ => continue,
        };
        if !first {
            text.push('\n');
            runs.push(json!({ "text": "\n" }));
        }
        first = false;
        for run in piece_runs {
            text.push_str(&run.text);
            runs.push(run_json(run, heading));
        }
        match list {
            Some(ListKind::Bullet) => {
                any_list = true;
                paragraphs.push(json!({ "list": "bullet" }));
            }
            Some(ListKind::Number) => {
                any_list = true;
                paragraphs.push(json!({ "list": "number" }));
            }
            _ => paragraphs.push(json!({})),
        }
    }
    let mut kind = json!({
        "type": "text",
        "text": text,
        "style": { "size": 22 },
        "runs": runs,
        "text_style": "normal",
    });
    if any_list {
        kind["paragraphs"] = Value::from(paragraphs);
    }
    json!({
        "id": "body",
        "kind": kind,
        "frame": frame(m, y, sw - 2.0 * m, (sh - y - BOTTOM).max(40.0)),
    })
}
