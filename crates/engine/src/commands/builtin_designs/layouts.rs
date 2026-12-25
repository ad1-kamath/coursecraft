//! The twenty designs. Each builder draws one layout in reference units (see
//! [`super::canvas`]). Places are declared in the order they are read.

use coursecraft_course::{Color, Object, PlaceholderKind, Rect};

use super::canvas::{Canvas, Panel};

const TEXT: PlaceholderKind = PlaceholderKind::Text;
const CONTENT: PlaceholderKind = PlaceholderKind::Content;

/// Large quarter circles for an empty picture area, growing from its bottom corner on the
/// near side and its top corner on the far side.
fn geometry(c: &Canvas<'_>, area: Rect, big: &Color, spot: &Color) -> Vec<Object> {
    let d = area.w.min(area.h);
    let s = (d * 0.45).min(area.h / 3.0);
    let mut out = Vec::new();
    out.extend(c.quarter(
        "deco-large",
        "Large quarter circle",
        big,
        c.rect(area.x, area.y + area.h - d, d, d),
        (0.0, 1.0),
    ));
    out.extend(c.quarter(
        "deco-small",
        "Small quarter circle",
        spot,
        c.rect(area.x + area.w - s, area.y, s, s),
        (1.0, 0.0),
    ));
    out
}

// ---------------------------------------------------------------- titles

/// A solid panel carrying the title low down, and a picture beside it (above it on a tall
/// slide). Empty, the picture area shows two quarter discs.
pub(super) fn cover_block(c: &Canvas<'_>) -> Vec<Object> {
    let panel = c.strong();
    let m = c.m;
    let (panel_box, picture) = if c.tall {
        let split = c.h * 0.5;
        (c.span(0.0, split, c.w, c.h), c.span(0.0, 0.0, c.w, split))
    } else {
        let split = c.w * 0.58;
        (c.span(0.0, 0.0, split, c.h), c.span(split, 0.0, c.w, c.h))
    };
    let subtitle_top = c.h - m - 72.0;
    let title_bottom = subtitle_top - 24.0;
    let title_top = (title_bottom - 280.0).max(panel_box.y + m * 0.5);
    let right = panel_box.x + panel_box.w - m;

    let mut out = vec![c.block("deco-panel", "Accent panel", &panel.fill, panel_box)];
    // A panel that fell back to the quiet background keeps a mark of the accent. It is
    // always there, so a redrawn design has the same objects.
    let edge = if panel.fill == c.background_2 {
        c.accent.clone()
    } else {
        panel.fill.clone()
    };
    out.push(c.block(
        "deco-edge",
        "Edge mark",
        &edge,
        c.rect(panel_box.x, panel_box.y, 16.0, panel_box.h),
    ));
    // The geometry: a large disc quarter growing from the panel's edge across the picture
    // area, and a small one in the far corner over a third of it.
    let (big, small) = if c.tall {
        let d = picture.h;
        let s = picture.h / 3.0;
        (
            c.rect(0.0, picture.y + picture.h - d, d, d),
            c.rect(c.w - s, 0.0, s, s),
        )
    } else {
        // Wide as the area, so the arc ends exactly on the slide's edge.
        let d = picture.w.min(c.h);
        let s = picture.w.min(c.h / 3.0);
        (c.rect(picture.x, c.h - d, d, d), c.rect(c.w - s, 0.0, s, s))
    };
    let spot = if panel.fill == c.background_2 {
        c.accent.clone()
    } else {
        panel.fill.clone()
    };
    out.extend(c.quarter(
        "deco-large",
        "Large quarter circle",
        &c.background_2,
        big,
        (0.0, 1.0),
    ));
    out.extend(c.quarter(
        "deco-small",
        "Small quarter circle",
        &spot,
        small,
        (1.0, 0.0),
    ));

    out.push(
        c.text_place(
            c.title(
                c.span(panel_box.x + m, title_top, right, title_bottom),
                60.0,
                &panel.text,
            )
            .bottom(),
        ),
    );
    out.push(c.text_place(c.words(
        "subtitle",
        "Subtitle",
        TEXT,
        c.span(panel_box.x + m, subtitle_top, right, c.h - m),
        24.0,
        &panel.text,
    )));
    out.push(c.picture("picture", "Picture", picture));
    out
}

/// A picture across the top, and an accent band under it with the title beside the subtitle.
pub(super) fn cover_band(c: &Canvas<'_>) -> Vec<Object> {
    let panel = c.strong();
    let m = c.m;
    let split = (c.h * if c.tall { 0.55 } else { 0.6 }).round();
    let picture = c.span(0.0, 0.0, c.w, split);
    let band = c.span(0.0, split, c.w, c.h);
    let mut out = vec![c.block("deco-field", "Picture field", &c.background_2, picture)];
    out.extend(c.quarter(
        "deco-large",
        "Large quarter circle",
        &c.background,
        c.rect(c.w - picture.h, 0.0, picture.h, picture.h),
        (1.0, 1.0),
    ));
    let s = picture.h / 2.0;
    out.push(c.block(
        "deco-block",
        "Accent block",
        &c.accent_2,
        c.rect(m, split - s, s, s),
    ));
    out.push(c.block("deco-band", "Accent band", &panel.fill, band));
    let (title, subtitle) = if c.tall {
        let mid = split + (c.h - split) * 0.64;
        (
            c.span(m, split + 32.0, c.w - m, mid),
            c.span(m, mid + 24.0, c.w - m, c.h - 32.0),
        )
    } else {
        let edge = c.w * 0.63;
        (
            c.span(m, split + 32.0, edge, c.h - 32.0),
            c.span(edge + 48.0, split + 32.0, c.w - m, c.h - 32.0),
        )
    };
    let title = c.title(title, 56.0, &panel.text);
    out.push(c.text_place(if c.tall {
        title.bottom()
    } else {
        title.middle()
    }));
    let subtitle = c.words("subtitle", "Subtitle", TEXT, subtitle, 26.0, &panel.text);
    out.push(c.text_place(if c.tall { subtitle } else { subtitle.middle() }));
    out.push(c.picture("picture", "Picture", picture));
    out
}

/// No picture: a very large title, and a tall accent field with one quarter circle.
pub(super) fn cover_type(c: &Canvas<'_>) -> Vec<Object> {
    let panel = c.strong();
    let m = c.m;
    let ink = c.text.clone();
    let (field, title, subtitle) = if c.tall {
        let top = c.h * 0.64;
        (
            c.span(0.0, top, c.w, c.h),
            c.span(m, m, c.w - m, top - 180.0),
            c.span(m, top - 136.0, c.w - m, top - 40.0),
        )
    } else {
        let edge = c.w * 0.68;
        (
            c.span(edge, 0.0, c.w, c.h),
            c.span(m, m, edge - 56.0, c.h * 0.66 - 12.0),
            c.span(m, c.h * 0.66 + 32.0, edge - 96.0, c.h - m),
        )
    };
    let mut out = vec![c.block("deco-field", "Accent field", &panel.fill, field)];
    let d = field.w.min(field.h);
    out.extend(c.quarter(
        "deco-large",
        "Large quarter circle",
        &c.second(&panel.fill),
        c.rect(field.x + field.w - d, field.y + field.h - d, d, d),
        (1.0, 1.0),
    ));
    out.push(c.block(
        "deco-mark",
        "Accent mark",
        &c.accent,
        c.rect(m, subtitle.y - 24.0, 96.0, 10.0),
    ));
    out.push(c.text_place(c.title(title, 80.0, &ink).bottom()));
    out.push(c.text_place(c.words("subtitle", "Subtitle", TEXT, subtitle, 28.0, &ink)));
    out
}

// ---------------------------------------------------------------- sections

/// The whole slide in the accent, the title low on the near side and one large quarter
/// circle in a second colour.
pub(super) fn section_fill(c: &Canvas<'_>) -> Vec<Object> {
    let panel = c.strong();
    let m = c.m;
    let mut out = vec![c.block(
        "deco-field",
        "Accent field",
        &panel.fill,
        c.rect(0.0, 0.0, c.w, c.h),
    )];
    // Narrow enough to leave the title more than half of the width.
    let d = if c.tall {
        (c.w * 0.8).min(c.h * 0.4)
    } else {
        (c.h * 0.68).min(c.w * 0.45 - 24.0)
    };
    out.extend(c.quarter(
        "deco-large",
        "Large quarter circle",
        &c.second(&panel.fill),
        c.rect(c.w - d, 0.0, d, d),
        (1.0, 0.0),
    ));
    let text_top = c.h - m - 144.0;
    let right = if c.tall { c.w - m } else { c.w - d - 24.0 };
    let title_top = if c.tall { d + 40.0 } else { c.h * 0.24 };
    out.push(
        c.text_place(
            c.title(
                c.span(m, title_top, right, text_top - 24.0),
                72.0,
                &panel.text,
            )
            .bottom(),
        ),
    );
    out.push(c.text_place(c.words(
        "content",
        "Text",
        TEXT,
        c.span(m, text_top, right, c.h - m),
        28.0,
        &panel.text,
    )));
    out
}

/// A square accent field holding a very large number or letter, the title and text beside it.
pub(super) fn section_number(c: &Canvas<'_>) -> Vec<Object> {
    let panel = c.strong();
    let m = c.m;
    let ink = c.text.clone();
    let (field, title, text) = if c.tall {
        let side = (c.w * 0.72).min(c.h * 0.44);
        let top = side + 32.0;
        let split = top + (c.h - m - top) * 0.54;
        (
            c.rect(0.0, 0.0, side, side),
            c.span(m, top, c.w - m, split - 12.0),
            c.span(m, split + 12.0, c.w - m, c.h - m),
        )
    } else {
        let side = (c.w * 0.42).min(c.h * 0.8);
        let top = c.h - side;
        let left = side + 64.0;
        (
            c.rect(0.0, top, side, side),
            c.span(left, top, c.w - m, top + side * 0.45),
            c.span(left, top + side * 0.45 + 24.0, c.w - m, c.h - m),
        )
    };
    let mut out = vec![c.block("deco-field", "Number field", &panel.fill, field)];
    let number = c.span(
        field.x + 40.0,
        field.y + 40.0,
        field.x + field.w - 40.0,
        field.y + field.h - 40.0,
    );
    out.push(
        c.text_place(
            c.words(
                "number",
                "Number",
                TEXT,
                number,
                (number.w * 0.32).min(240.0),
                &panel.text,
            )
            .heading()
            .centred()
            .middle(),
        ),
    );
    out.push(c.text_place(c.title(title, 60.0, &ink).bottom()));
    out.push(c.text_place(c.words("content", "Text", TEXT, text, 28.0, &ink)));
    // A second field closes the far corner.
    if !c.tall {
        let s = c.h - field.h;
        out.push(c.block(
            "deco-corner",
            "Corner block",
            &c.background_2,
            c.rect(0.0, 0.0, field.w, s),
        ));
        out.extend(c.quarter(
            "deco-small",
            "Small quarter circle",
            &c.accent_2,
            c.rect(field.w - s, 0.0, s, s),
            (0.0, 1.0),
        ));
    }
    out
}

// ---------------------------------------------------------------- content

/// The title in a full-height field of its own beside the content, with a band at the edge.
pub(super) fn margin_title(c: &Canvas<'_>) -> Vec<Object> {
    let m = c.m;
    let quiet = c.quiet();
    let ink = c.text.clone();
    let (field, title, content) = if c.tall {
        let split = (c.h * 0.3).round();
        (
            c.span(0.0, 0.0, c.w, split),
            c.span(m, m, c.w - m, split - 40.0),
            c.span(m, split + 56.0, c.w - m, c.h - m),
        )
    } else {
        let split = (c.w * 0.36).round();
        (
            c.span(0.0, 0.0, split, c.h),
            c.span(m, m, split - 40.0, c.h - m),
            c.span(split + 72.0, m, c.w - m, c.h - m),
        )
    };
    vec![
        c.block("deco-field", "Title field", &quiet.fill, field),
        c.block(
            "deco-band",
            "Accent band",
            &c.accent,
            c.rect(0.0, 0.0, 20.0, field.h),
        ),
        c.text_place(c.title(title, 48.0, &quiet.text)),
        c.text_place(
            c.words("content", "Content", CONTENT, content, 28.0, &ink)
                .spaced(1.25),
        ),
    ]
}

/// The title on the page, the content on a field that runs off the far and bottom edges.
pub(super) fn text_panel(c: &Canvas<'_>) -> Vec<Object> {
    let m = c.m;
    let quiet = c.quiet();
    let ink = c.text.clone();
    let top = if c.tall { c.h * 0.26 } else { c.h * 0.38 }.round();
    let left = if c.tall { m * 0.5 } else { c.w * 0.3 };
    vec![
        c.block(
            "deco-field",
            "Text field",
            &quiet.fill,
            c.span(left, top, c.w, c.h),
        ),
        c.block(
            "deco-edge",
            "Accent edge",
            &c.accent,
            c.rect(left, top, c.w - left, 12.0),
        ),
        c.text_place(
            c.title(
                c.span(m, m, if c.tall { c.w - m } else { c.w * 0.75 }, top - 32.0),
                52.0,
                &ink,
            )
            .bottom(),
        ),
        c.text_place(
            c.words(
                "content",
                "Content",
                CONTENT,
                c.span(left + 56.0, top + 60.0, c.w - m, c.h - 56.0),
                28.0,
                &quiet.text,
            )
            .spaced(1.2),
        ),
    ]
}

// ---------------------------------------------------------------- columns

/// The title across the top.
fn top_title(c: &Canvas<'_>) -> Object {
    let m = c.m;
    c.text_place(
        c.title(c.span(m, 56.0, c.w - m, 144.0), 48.0, &c.text)
            .bottom(),
    )
}

/// Whether `n` side-by-side columns would be narrower than `min_col` ref-units, so they
/// should stack into rows instead.
fn stack_cells(c: &Canvas<'_>, n: u8, gap: f32, min_col: f32) -> bool {
    if c.tall {
        return true;
    }
    let count = f32::from(n);
    let col_w = (c.w - 2.0 * c.m - gap * (count - 1.0)) / count;
    col_w < min_col
}

/// `n` equal fields side by side, or stacked when `stacked` is true.
fn cells(c: &Canvas<'_>, n: u8, top: f32, bottom: f32, gap: f32, stacked: bool) -> Vec<Rect> {
    let m = c.m;
    let count = f32::from(n);
    (0..n)
        .map(|i| {
            let i = f32::from(i);
            if stacked {
                let h = (bottom - top - gap * (count - 1.0)) / count;
                c.rect(m, top + (h + gap) * i, c.w - 2.0 * m, h)
            } else {
                let w = (c.w - 2.0 * m - gap * (count - 1.0)) / count;
                c.rect(m + (w + gap) * i, top, w, bottom - top)
            }
        })
        .collect()
}

/// Card `i` (from 0): its field, its strip and its content place.
fn card(c: &Canvas<'_>, i: usize, area: Rect, pad: f32, strip: &Color) -> [Object; 3] {
    const IDS: [(&str, &str, &str, &str, &str, &str); 3] = [
        (
            "deco-card",
            "Card",
            "deco-strip",
            "Card strip",
            "content",
            "First content",
        ),
        (
            "deco-card-2",
            "Card 2",
            "deco-strip-2",
            "Card strip 2",
            "content2",
            "Second content",
        ),
        (
            "deco-card-3",
            "Card 3",
            "deco-strip-3",
            "Card strip 3",
            "content3",
            "Third content",
        ),
    ];
    let (field, field_name, bar, bar_name, id, name) = IDS[i.min(2)];
    let quiet = c.quiet();
    [
        c.block(field, field_name, &quiet.fill, area),
        c.block(bar, bar_name, strip, c.rect(area.x, area.y, area.w, 12.0)),
        c.text_place(c.words(
            id,
            name,
            CONTENT,
            c.span(
                area.x + pad,
                area.y + 12.0 + pad.min(area.h * 0.12),
                area.x + area.w - pad,
                area.y + area.h - pad.min(area.h * 0.12),
            ),
            26.0,
            &quiet.text,
        )),
    ]
}

fn cards(c: &Canvas<'_>, n: u8, pad: f32) -> Vec<Object> {
    let stacked = stack_cells(c, n, 32.0, 200.0);
    let bottom = c.h * if stacked { 0.93 } else { 0.86 };
    let strips = [&c.accent, &c.accent_2, &c.accent_3];
    let mut out = vec![top_title(c)];
    for (i, (area, strip)) in cells(c, n, 176.0, bottom, 32.0, stacked)
        .into_iter()
        .zip(strips)
        .enumerate()
    {
        out.extend(card(c, i, area, pad, strip));
    }
    out
}

pub(super) fn two_cards(c: &Canvas<'_>) -> Vec<Object> {
    cards(c, 2, 40.0)
}

pub(super) fn three_cards(c: &Canvas<'_>) -> Vec<Object> {
    cards(c, 3, 32.0)
}

/// Two content places with one thin rule between them.
pub(super) fn two_columns(c: &Canvas<'_>) -> Vec<Object> {
    let m = c.m;
    let ink = c.text.clone();
    let top = 200.0;
    let (first, rule, second) = if c.tall {
        let mid = (top + c.h - m) * 0.5;
        (
            c.span(m, top, c.w - m, mid - 40.0),
            c.rect(m, mid - 1.5, c.w - 2.0 * m, 3.0),
            c.span(m, mid + 40.0, c.w - m, c.h - m),
        )
    } else {
        let mid = c.w * 0.5;
        (
            c.span(m, top, mid - 56.0, c.h - m),
            c.rect(mid - 1.5, top, 3.0, c.h - m - top),
            c.span(mid + 56.0, top, c.w - m, c.h - m),
        )
    };
    vec![
        top_title(c),
        c.block("deco-rule", "Rule", &c.accent, rule),
        c.text_place(
            c.words("content", "First content", CONTENT, first, 28.0, &ink)
                .spaced(1.2),
        ),
        c.text_place(
            c.words("content2", "Second content", CONTENT, second, 28.0, &ink)
                .spaced(1.2),
        ),
    ]
}

/// The slide split into two field colours, a heading and a content place in each.
pub(super) fn compare(c: &Canvas<'_>) -> Vec<Object> {
    let m = c.m;
    let top = 184.0;
    let (first, second) = if c.tall {
        let mid = ((top + c.h) * 0.5).round();
        (c.span(0.0, top, c.w, mid), c.span(0.0, mid, c.w, c.h))
    } else {
        let mid = (c.w * 0.5).round();
        (c.span(0.0, top, mid, c.h), c.span(mid, top, c.w, c.h))
    };
    let halves: [(Rect, Panel); 2] = [(first, c.quiet()), (second, c.strong())];
    let ids = [
        (
            "deco-half",
            "First field",
            "heading",
            "First heading",
            "content",
            "First content",
        ),
        (
            "deco-half-2",
            "Second field",
            "heading2",
            "Second heading",
            "content2",
            "Second content",
        ),
    ];
    let mut out = vec![top_title(c)];
    for ((area, panel), (field, field_name, head, head_name, id, name)) in
        halves.into_iter().zip(ids)
    {
        out.push(c.block(field, field_name, &panel.fill, area));
        let pad = if c.tall { m } else { 64.0 };
        let (x0, x1) = (area.x + pad, area.x + area.w - pad);
        let head_top = area.y + 40.0;
        let body_top = head_top + 72.0;
        out.push(
            c.text_place(
                c.words(
                    head,
                    head_name,
                    TEXT,
                    c.span(x0, head_top, x1, head_top + 56.0),
                    34.0,
                    &panel.text,
                )
                .heading(),
            ),
        );
        out.push(c.text_place(c.words(
            id,
            name,
            CONTENT,
            c.span(x0, body_top, x1, area.y + area.h - 40.0),
            26.0,
            &panel.text,
        )));
    }
    out
}

// ---------------------------------------------------------------- pictures

/// A picture to the edges on one side (the top on a tall slide), the title sitting on the
/// text beside it. Empty, the picture area shows a quiet field, an accent block and a
/// quarter disc.
pub(super) fn picture_edge(c: &Canvas<'_>) -> Vec<Object> {
    let m = c.m;
    let ink = c.text.clone();
    let (picture, right, line, top) = if c.tall {
        let split = c.h * 0.46;
        let line = split + (c.h - split) * 0.42;
        (c.span(0.0, 0.0, c.w, split), c.w - m, line, split + m * 0.5)
    } else {
        let split = c.w * 0.54;
        (c.span(split, 0.0, c.w, c.h), split - m, c.h * 0.46, m)
    };
    let block_w = picture.w / 3.0;
    let block_h = picture.h / 3.0;
    let disc = (picture.w * 2.0 / 3.0).min(picture.h * 2.0 / 3.0);
    let mut out = vec![
        c.block("deco-field", "Picture field", &c.background_2, picture),
        c.block(
            "deco-block",
            "Accent block",
            &c.accent,
            c.rect(picture.x, picture.y + picture.h - block_h, block_w, block_h),
        ),
    ];
    out.extend(c.quarter(
        "deco-arc",
        "Quarter circle",
        &c.background,
        c.rect(picture.x + picture.w - disc, picture.y, disc, disc),
        (1.0, 0.0),
    ));
    out.push(
        c.text_place(
            c.title(c.span(m, top, right, line - 16.0), 48.0, &ink)
                .bottom(),
        ),
    );
    out.push(c.text_place(c.words(
        "content",
        "Text",
        TEXT,
        c.span(m, line + 16.0, right, c.h - m),
        28.0,
        &ink,
    )));
    out.push(c.picture("picture", "Picture", picture));
    out
}

/// A picture across the top; the title on the near side and the text beside it below.
pub(super) fn picture_top(c: &Canvas<'_>) -> Vec<Object> {
    let m = c.m;
    let ink = c.text.clone();
    let split = (c.h * if c.tall { 0.48 } else { 0.56 }).round();
    let picture = c.span(0.0, 0.0, c.w, split);
    let mut out = vec![c.block("deco-field", "Picture field", &c.background_2, picture)];
    out.extend(geometry(c, picture, &c.background, &c.accent));
    let (title, text, mark) = if c.tall {
        let line = split + (c.h - split) * 0.3;
        (
            c.span(m, split + 56.0, c.w - m, line),
            c.span(m, line + 24.0, c.w - m, c.h - m),
            c.rect(m, split, 160.0, 12.0),
        )
    } else {
        let edge = c.w * 0.4;
        (
            c.span(m, split + 48.0, edge, c.h - 40.0),
            c.span(edge + 40.0, split + 56.0, c.w - m, c.h - 40.0),
            c.rect(m, split, edge - m, 12.0),
        )
    };
    out.push(c.block("deco-mark", "Accent mark", &c.accent, mark));
    out.push(c.text_place(c.title(title, 46.0, &ink)));
    out.push(c.text_place(c.words("content", "Text", TEXT, text, 26.0, &ink)));
    out.push(c.picture("picture", "Picture", picture));
    out
}

/// The picture over the whole slide, with a solid field low on the near side holding the
/// title and text. The text boxes carry the field themselves so that it stays over a picture;
/// the picture is read first, being underneath.
pub(super) fn picture_full(c: &Canvas<'_>) -> Vec<Object> {
    let panel = c.strong();
    let page = c.rect(0.0, 0.0, c.w, c.h);
    let width = if c.tall { c.w } else { (c.w * 0.56).round() };
    let top = (c.h * if c.tall { 0.55 } else { 0.42 }).round();
    let line = (c.h * if c.tall { 0.75 } else { 0.66 }).round();
    let near = if c.tall { c.m } else { 72.0 };
    let mut out = vec![c.block("deco-field", "Picture field", &c.background_2, page)];
    out.extend(geometry(
        c,
        c.span(if c.tall { 0.0 } else { width }, 0.0, c.w, top),
        &c.background,
        &c.accent_2,
    ));
    out.push(c.block(
        "deco-panel",
        "Text field",
        &panel.fill,
        c.span(0.0, top, width, c.h),
    ));
    out.push(c.picture("picture", "Picture", page));
    out.push(
        c.text_place(
            c.title(c.span(0.0, top, width, line), 48.0, &panel.text)
                .bottom()
                .filled(&panel.fill, (near, 40.0, 48.0, 12.0)),
        ),
    );
    out.push(
        c.text_place(
            c.words(
                "content",
                "Text",
                TEXT,
                c.span(0.0, line, width, c.h),
                26.0,
                &panel.text,
            )
            .filled(&panel.fill, (near, 12.0, 48.0, 56.0)),
        ),
    );
    out
}

/// Two pictures side by side, each with a caption under it.
pub(super) fn picture_pair(c: &Canvas<'_>) -> Vec<Object> {
    let ink = c.text.clone();
    let areas = cells(c, 2, 176.0, c.h - 40.0, 40.0, c.tall);
    let names = [
        (
            "deco-field",
            "Picture field",
            "picture",
            "First picture",
            "caption",
            "First caption",
            "deco-mark",
        ),
        (
            "deco-field-2",
            "Picture field 2",
            "picture2",
            "Second picture",
            "caption2",
            "Second caption",
            "deco-mark-2",
        ),
    ];
    let strips = [&c.accent, &c.accent_2];
    let mut out = vec![top_title(c)];
    for ((area, strip), (field, field_name, pic, pic_name, cap, cap_name, mark)) in
        areas.into_iter().zip(strips).zip(names)
    {
        let caption_h = if c.tall { 72.0 } else { 88.0 };
        let split = area.y + area.h - caption_h;
        let picture = c.span(area.x, area.y, area.x + area.w, split);
        out.push(c.block(field, field_name, &c.background_2, picture));
        out.push(c.block(
            mark,
            "Caption mark",
            strip,
            c.rect(area.x, split, area.w, 8.0),
        ));
        out.push(c.picture(pic, pic_name, picture));
        out.push(c.text_place(c.words(
            cap,
            cap_name,
            TEXT,
            c.span(area.x, split + 24.0, area.x + area.w, area.y + area.h),
            24.0,
            &ink,
        )));
    }
    out
}

// ---------------------------------------------------------------- quotes and numbers

/// One opening quotation mark: a disc with a tail curving up, in a 1 by 1 box.
pub(super) fn quote_mark() -> Vec<(f32, f32)> {
    fn curve(out: &mut Vec<(f32, f32)>, from: (f32, f32), via: (f32, f32), to: (f32, f32)) {
        for i in 1u8..=16 {
            let t = f32::from(i) / 16.0;
            let u = 1.0 - t;
            out.push((
                u * u * from.0 + 2.0 * u * t * via.0 + t * t * to.0,
                u * u * from.1 + 2.0 * u * t * via.1 + t * t * to.1,
            ));
        }
    }
    // The disc is 1 wide and 0.62 high in the box, at its foot.
    let (rx, ry, cy) = (0.5, 0.31, 0.69);
    let on_disc = |degrees: f32| {
        let (s, c) = degrees.to_radians().sin_cos();
        (0.5 + rx * c, cy + ry * s)
    };
    let start = on_disc(180.0);
    let tip = (0.9, 0.0);
    let join = on_disc(-75.0);
    let mut out = vec![start];
    curve(&mut out, start, (0.02, 0.16), tip);
    curve(&mut out, tip, (0.56, 0.16), join);
    for i in 1u8..48 {
        out.push(on_disc(-75.0 + 255.0 * f32::from(i) / 48.0));
    }
    out
}

/// A very large quotation with our own mark in the accent, and the name on a field below.
pub(super) fn quote(c: &Canvas<'_>) -> Vec<Object> {
    let m = c.m;
    let quiet = c.quiet();
    let ink = c.text.clone();
    let foot = (c.h * if c.tall { 0.82 } else { 0.76 }).round();
    let mut out = vec![c.block(
        "deco-field",
        "Name field",
        &quiet.fill,
        c.span(0.0, foot, c.w, c.h),
    )];
    out.push(c.block(
        "deco-mark",
        "Accent block",
        &c.accent,
        c.rect(0.0, foot, m - 24.0, c.h - foot),
    ));
    let shape = quote_mark();
    for (id, name, x) in [
        ("deco-quote", "Quotation mark", m),
        ("deco-quote-2", "Quotation mark 2", m + 88.0),
    ] {
        out.extend(c.path(id, name, &c.accent, c.rect(x, 64.0, 72.0, 116.0), &shape));
    }
    out.push(
        c.text_place(
            c.words(
                "quote",
                "Quote",
                TEXT,
                c.span(m, 212.0, c.w - m * 1.5, foot - 40.0),
                56.0,
                &ink,
            )
            .heading()
            .middle(),
        ),
    );
    out.push(
        c.text_place(
            c.words(
                "name",
                "Name",
                TEXT,
                c.span(m, foot + 24.0, c.w - m, c.h - 24.0),
                26.0,
                &quiet.text,
            )
            .middle(),
        ),
    );
    out
}

/// A very large number on an accent field, the statement and text beside it.
pub(super) fn big_number(c: &Canvas<'_>) -> Vec<Object> {
    let panel = c.strong();
    let m = c.m;
    let ink = c.text.clone();
    let (field, title, text, mark) = if c.tall {
        let split = (c.h * 0.44).round();
        let top = split + 32.0;
        let line = top + (c.h - m - top) * 0.52;
        (
            c.span(0.0, 0.0, c.w, split),
            c.span(m, top, c.w - m, line - 18.0),
            c.span(m, line + 28.0, c.w - m, c.h - m),
            c.rect(m, line, 96.0, 10.0),
        )
    } else {
        let split = (c.w * 0.48).round();
        let left = split + 64.0;
        (
            c.span(0.0, 0.0, split, c.h),
            c.span(left, m, c.w - m, c.h * 0.6),
            c.span(left, c.h * 0.6 + 48.0, c.w - m, c.h - m),
            c.rect(left, c.h * 0.6 + 19.0, 96.0, 10.0),
        )
    };
    let mut out = vec![c.block("deco-field", "Number field", &panel.fill, field)];
    let d = field.w.min(field.h) * 0.4;
    out.extend(c.quarter(
        "deco-small",
        "Small quarter circle",
        &c.second(&panel.fill),
        c.rect(field.x, field.y + field.h - d, d, d),
        (0.0, 1.0),
    ));
    let number_box = c.span(
        field.x + 40.0,
        field.y + 40.0,
        field.x + field.w - 40.0,
        field.y + field.h - d,
    );
    let number_size = ((field.w - 80.0) * 0.42)
        .min(number_box.h * 0.78)
        .min(220.0);
    out.push(
        c.text_place(
            c.words(
                "number",
                "Number",
                TEXT,
                number_box,
                number_size,
                &panel.text,
            )
            .heading()
            .centred()
            .middle(),
        ),
    );
    out.push(c.block("deco-mark", "Accent mark", &c.accent, mark));
    out.push(c.text_place(c.title(title, 52.0, &ink).bottom()));
    out.push(c.text_place(c.words("content", "Text", TEXT, text, 28.0, &ink)));
    out
}

// ---------------------------------------------------------------- steps

/// A pointer from one step to the next, in the gap before the next one.
fn pointer(c: &Canvas<'_>, i: usize, before: Rect, after: Rect, stacked: bool) -> Option<Object> {
    const IDS: [(&str, &str); 3] = [
        ("deco-arrow", "Arrow"),
        ("deco-arrow-2", "Arrow 2"),
        ("deco-arrow-3", "Arrow 3"),
    ];
    let (id, name) = IDS[i.min(2)];
    let (frame, points): (Rect, [(f32, f32); 3]) = if stacked {
        let gap = after.y - (before.y + before.h);
        (
            c.rect(before.x + 72.0, before.y + before.h, 40.0, gap),
            [(0.0, 0.0), (1.0, 0.0), (0.5, 1.0)],
        )
    } else {
        let gap = after.x - (before.x + before.w);
        (
            c.rect(before.x + before.w, before.y + 44.0, gap, 40.0),
            [(0.0, 0.0), (1.0, 0.5), (0.0, 1.0)],
        )
    };
    c.path(id, name, &c.accent_2, frame, &points)
}

/// Equal fields in a row (stacked when tall), each with a heading on the accent and a text
/// place, joined by pointers.
fn steps(c: &Canvas<'_>, n: u8) -> Vec<Object> {
    const IDS: [[&str; 8]; 4] = [
        [
            "deco-head",
            "Heading field",
            "deco-body",
            "Step field",
            "heading",
            "First heading",
            "content",
            "First step",
        ],
        [
            "deco-head-2",
            "Heading field 2",
            "deco-body-2",
            "Step field 2",
            "heading2",
            "Second heading",
            "content2",
            "Second step",
        ],
        [
            "deco-head-3",
            "Heading field 3",
            "deco-body-3",
            "Step field 3",
            "heading3",
            "Third heading",
            "content3",
            "Third step",
        ],
        [
            "deco-head-4",
            "Heading field 4",
            "deco-body-4",
            "Step field 4",
            "heading4",
            "Fourth heading",
            "content4",
            "Fourth step",
        ],
    ];
    let panel = c.strong();
    let quiet = c.quiet();
    let stacked = stack_cells(c, n, 32.0, 175.0);
    let gap = if stacked { 28.0 } else { 32.0 };
    let bottom = c.h * if stacked { 0.95 } else { 0.9 };
    let areas = cells(c, n, 184.0, bottom, gap, stacked);
    let pad = if n > 3 && !stacked { 20.0 } else { 28.0 };
    let mut out = vec![top_title(c)];
    for (i, (area, ids)) in areas.iter().zip(IDS).enumerate() {
        let [hf, hf_name, bf, bf_name, head, head_name, id, name] = ids;
        let (head_box, body_box) = if stacked {
            let split = area.x + area.w * 0.36;
            (
                c.span(area.x, area.y, split, area.y + area.h),
                c.span(split, area.y, area.x + area.w, area.y + area.h),
            )
        } else {
            let split = area.y + 128.0;
            (
                c.span(area.x, area.y, area.x + area.w, split),
                c.span(area.x, split, area.x + area.w, area.y + area.h),
            )
        };
        out.push(c.block(hf, hf_name, &panel.fill, head_box));
        out.push(c.block(bf, bf_name, &quiet.fill, body_box));
        let inset = |b: Rect, y: f32| c.span(b.x + pad, b.y + y, b.x + b.w - pad, b.y + b.h - y);
        out.push(
            c.text_place(
                c.words(
                    head,
                    head_name,
                    TEXT,
                    inset(head_box, 16.0),
                    30.0,
                    &panel.text,
                )
                .heading()
                .middle(),
            ),
        );
        let body = c.words(
            id,
            name,
            TEXT,
            inset(body_box, if stacked { 16.0 } else { 28.0 }),
            26.0,
            &quiet.text,
        );
        out.push(c.text_place(if stacked { body.middle() } else { body }));
        if let Some(next) = areas.get(i + 1) {
            out.extend(pointer(c, i, *area, *next, stacked));
        }
    }
    out
}

pub(super) fn steps_three(c: &Canvas<'_>) -> Vec<Object> {
    steps(c, 3)
}

pub(super) fn steps_four(c: &Canvas<'_>) -> Vec<Object> {
    steps(c, 4)
}

// ---------------------------------------------------------------- closing

/// A large title on an accent field, the takeaways beside it and the next step below them.
pub(super) fn closing(c: &Canvas<'_>) -> Vec<Object> {
    let panel = c.strong();
    let quiet = c.quiet();
    let m = c.m;
    let ink = c.text.clone();
    let (field, title, takeaways, foot, next) = if c.tall {
        let split = (c.h * 0.34).round();
        let foot = (c.h * 0.8).round();
        (
            c.span(0.0, 0.0, c.w, split),
            c.span(m, split * 0.4 + 24.0, c.w - m, split - 48.0),
            c.span(m, split + 48.0, c.w - m, foot - 40.0),
            c.span(0.0, foot, c.w, c.h),
            c.span(m, foot + 40.0, c.w - m, c.h - 40.0),
        )
    } else {
        let split = (c.w * 0.42).round();
        let foot = (c.h * 0.74).round();
        (
            c.span(0.0, 0.0, split, c.h),
            c.span(m, split.min(c.h) * 0.4 + 24.0, split - 48.0, c.h - m),
            c.span(split + 64.0, m, c.w - m, foot - 40.0),
            c.span(split, foot, c.w, c.h),
            c.span(split + 64.0, foot + 32.0, c.w - m, c.h - 32.0),
        )
    };
    let d = field.w.min(field.h) * 0.4;
    let mut out = vec![c.block("deco-field", "Accent field", &panel.fill, field)];
    out.extend(c.quarter(
        "deco-small",
        "Small quarter circle",
        &c.second(&panel.fill),
        c.rect(field.x, field.y, d, d),
        (0.0, 0.0),
    ));
    out.push(c.block("deco-foot", "Next step field", &quiet.fill, foot));
    out.push(c.block(
        "deco-mark",
        "Accent mark",
        &c.accent,
        c.rect(foot.x, foot.y, foot.w, 10.0),
    ));
    out.push(c.text_place(c.title(title, 64.0, &panel.text).bottom()));
    out.push(
        c.text_place(
            c.words("content", "Takeaways", CONTENT, takeaways, 28.0, &ink)
                .spaced(1.25),
        ),
    );
    out.push(
        c.text_place(
            c.words("next", "Next step", TEXT, next, 26.0, &quiet.text)
                .middle(),
        ),
    );
    out
}
