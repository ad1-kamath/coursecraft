//! Harbour: a calm corporate look. Deep blue green, a slim rail down the side of every
//! page and quiet panels.

use coursecraft_course::{Color, ThemeColorSlot as S};

use super::{Colors, MASTER, Pack, Sheet};

pub(super) static PACK: Pack = Pack {
    key: "harbour",
    name: "Harbour",
    about: "A calm corporate look: deep blue green, a slim side rail and quiet panels.",
    heading: "Raleway",
    body: "Lato",
    colors: Colors {
        background: "#FFFFFF",
        text: "#152F38",
        background_2: "#EBF3F4",
        text_2: "#456069",
        accent: "#0D586A",
        accent_2: "#3FA7A3",
        accent_3: "#C49A4A",
        accent_4: "#5C6F9E",
        accent_5: "#5E8A62",
        accent_6: "#A2605C",
        link: "#0B5E7E",
        visited_link: "#5A4A82",
    },
    variants: [
        (
            "Fjord",
            Colors {
                background: "#FFFFFF",
                text: "#17253C",
                background_2: "#ECF1F8",
                text_2: "#47587A",
                accent: "#1F487C",
                accent_2: "#5A94D0",
                accent_3: "#D08A52",
                accent_4: "#4E8C8A",
                accent_5: "#7C6AA6",
                accent_6: "#A55A6E",
                link: "#21538F",
                visited_link: "#5D448A",
            },
        ),
        (
            "Pine",
            Colors {
                background: "#FCFCF9",
                text: "#1B2E24",
                background_2: "#ECF2EB",
                text_2: "#4A6055",
                accent: "#23543E",
                accent_2: "#6FA37A",
                accent_3: "#C08A3E",
                accent_4: "#3E7B86",
                accent_5: "#8A6E4A",
                accent_6: "#8E5668",
                link: "#1F6148",
                visited_link: "#5A4C7A",
            },
        ),
        (
            "Deep water",
            Colors {
                background: "#0C222B",
                text: "#ECF5F5",
                background_2: "#163641",
                text_2: "#BDD3D6",
                accent: "#7CCBD6",
                accent_2: "#3F9A9C",
                accent_3: "#E2BC74",
                accent_4: "#A8B8E8",
                accent_5: "#A5D3A8",
                accent_6: "#E8ABA6",
                link: "#A4DEFF",
                visited_link: "#D3C3F5",
            },
        ),
    ],
    draw,
};

/// Left margin, inside the rail.
const M: f32 = 88.0;
/// Right margin.
const R: f32 = 64.0;
/// Where the text under a page title may start.
const BODY: f32 = 200.0;
/// The width of the rail.
const RAIL: f32 = 20.0;

struct Ink {
    text: Color,
    soft: Color,
    accent: Color,
    quiet: Color,
}

fn ink(s: &Sheet<'_>) -> Ink {
    Ink {
        text: s.slot(S::Text),
        soft: s.ink(S::Text2),
        accent: s.ink(S::Accent),
        quiet: s.slot(S::Background2),
    }
}

/// The rail: a slim strip down the near side, its foot in the second accent.
fn rail(s: &mut Sheet<'_>) {
    let (accent, second) = (s.slot(S::Accent), s.slot(S::Accent2));
    let split = (s.h * 0.74).round();
    s.rule(&accent, 0.0, 0.0, RAIL, split);
    s.rule(&second, 0.0, split, RAIL, s.h);
}

fn short_rule(s: &mut Sheet<'_>, x: f32, y: f32) {
    let brass = s.slot(S::Accent3);
    s.rule(&brass, x, y, x + 64.0, y + 4.0);
}

fn head(s: &mut Sheet<'_>) {
    rail(s);
    short_rule(s, M, 164.0);
}

fn page_title(s: &mut Sheet<'_>, color: &Color) {
    let frame = s.span(M, 56.0, s.w - R, 146.0);
    s.text(frame, 42.0, color).bottom();
}

fn draw(s: &mut Sheet<'_>) {
    openers(s);
    pages(s);
    features(s);
}

/// The master, the covers and the section breaks.
fn openers(s: &mut Sheet<'_>) {
    let i = ink(s);
    let (w, h, tall) = (s.w, s.h, s.tall);
    match s.key {
        MASTER => {
            head(s);
            s.rule(&i.quiet, M, h - 34.0, w - R, h - 30.0);
            page_title(s, &i.text);
            s.text(s.span(M, BODY, w - R, h - 56.0), 27.0, &i.text)
                .spaced(1.25);
        }
        "cover-block" => {
            let p = s.panel(S::Accent);
            let second = s.slot(S::Accent2);
            let (panel, picture) = if tall {
                let split = (h * 0.48).round();
                (s.span(0.0, split, w, h), s.span(0.0, 0.0, w, split))
            } else {
                let split = (w * 0.54).round();
                (s.span(0.0, 0.0, split, h), s.span(split, 0.0, w, h))
            };
            s.block(&p.fill, panel);
            s.rule(&second, 0.0, panel.y, RAIL, panel.y + panel.h);
            let right = panel.x + panel.w - R;
            let line = panel.y + panel.h * 0.72;
            s.rule(&p.text, M, line, M + 64.0, line + 4.0);
            s.text(s.span(M, panel.y + 64.0, right, line - 28.0), 60.0, &p.text)
                .bottom();
            s.text(
                s.span(M, line + 28.0, right, panel.y + panel.h - 40.0),
                24.0,
                &p.text,
            );
            s.picture(picture);
        }
        "cover-band" => {
            let split = (h * if tall { 0.56 } else { 0.62 }).round();
            let picture = s.span(0.0, 0.0, w, split);
            s.block(&i.quiet, s.page());
            let (accent, second) = (s.slot(S::Accent), s.slot(S::Accent2));
            s.rule(&accent, 0.0, split, RAIL, h);
            s.rule(&second, 0.0, split, w, split + 8.0);
            let words = s.ink_on(S::Text, &i.quiet);
            let soft = s.ink_on(S::Text2, &i.quiet);
            if tall {
                let line = h * 0.83;
                s.text(s.span(M, split + 40.0, w - R, line), 52.0, &words)
                    .bottom();
                s.text(s.span(M, line + 20.0, w - R, h - 40.0), 24.0, &soft);
            } else {
                s.text(s.span(M, split + 32.0, w - R, h - 96.0), 48.0, &words)
                    .bottom();
                s.text(s.span(M, h - 80.0, w - R, h - 24.0), 23.0, &soft);
            }
            s.picture(picture);
        }
        "cover-type" => {
            let p = s.panel(S::Accent);
            let second = s.slot(S::Accent2);
            let side = if tall { 40.0 } else { 120.0 };
            let line = (h * if tall { 0.72 } else { 0.7 }).round();
            s.block(&i.quiet, s.span(side, line, w, h));
            s.block(&p.fill, s.span(0.0, 0.0, side, h));
            s.rule(&second, 0.0, line, side, h);
            let left = side + 72.0;
            short_rule(s, left, line - 40.0);
            let soft = s.ink_on(S::Text2, &i.quiet);
            s.text(s.span(left, 80.0, w - R, line - 72.0), 82.0, &i.text)
                .bottom();
            s.text(
                s.span(left, line + 44.0, w - R * 2.0, h - 48.0),
                28.0,
                &soft,
            );
        }
        "section-fill" => {
            let p = s.panel(S::Accent);
            s.block(&p.fill, s.page());
            let second = s.slot(S::Accent2);
            s.rule(&second, 0.0, 0.0, 40.0, h);
            let line = (h * 0.66).round();
            s.rule(&p.text, 112.0, line, w - R, line + 1.5);
            s.text(s.span(112.0, h * 0.2, w - R, line - 32.0), 68.0, &p.text)
                .bottom();
            s.text(s.span(112.0, line + 32.0, w * 0.8, h - 48.0), 26.0, &p.text);
        }
        "section-number" => {
            let (field, left, top) = if tall {
                let split = (h * 0.44).round();
                (s.span(0.0, 0.0, w, split), M, split + 48.0)
            } else {
                let split = (w * 0.4).round();
                (s.span(0.0, 0.0, split, h), split + 72.0, M)
            };
            s.block(&i.quiet, field);
            rail(s);
            let number = s.ink_on(S::Accent, &i.quiet);
            let line = top + (h - M - top) * 0.54;
            short_rule(s, left, line);
            s.text(
                s.span(64.0, 56.0, field.w - 48.0, field.h - 56.0),
                240.0,
                &number,
            )
            .centred()
            .middle();
            s.text(s.span(left, top, w - R, line - 28.0), 54.0, &i.text)
                .bottom();
            s.text(s.span(left, line + 32.0, w - R, h - 56.0), 26.0, &i.soft);
        }
        _ => {}
    }
}

/// Text, cards and columns.
fn pages(s: &mut Sheet<'_>) {
    let i = ink(s);
    let (w, h, tall) = (s.w, s.h, s.tall);
    match s.key {
        "margin-title" => {
            let p = s.panel(S::Accent);
            let second = s.slot(S::Accent2);
            let (field, title, body) = if tall {
                let split = (h * 0.3).round();
                (
                    s.span(0.0, 0.0, w, split),
                    s.span(M, M, w - R, split - 64.0),
                    s.span(M, split + 48.0, w - R, h - M),
                )
            } else {
                let split = (w * 0.34).round();
                (
                    s.span(0.0, 0.0, split, h),
                    s.span(64.0, 64.0, split - 32.0, h - 120.0),
                    s.span(split + 56.0, 64.0, w - R, h - 56.0),
                )
            };
            s.block(&p.fill, field);
            s.rule(&second, 0.0, field.h - 12.0, field.w, field.h);
            s.rule(&p.text, 64.0, 44.0, 128.0, 48.0);
            let put = s.text(title, 44.0, &p.text);
            if tall {
                put.bottom();
            }
            s.text(body, 27.0, &i.text).spaced(1.35);
        }
        "text-panel" => {
            head(s);
            let words = s.ink_on(S::Text, &i.quiet);
            s.block(&i.quiet, s.span(M, BODY, w - R, h - 40.0));
            page_title(s, &i.text);
            s.text(
                s.span(M + 44.0, BODY + 36.0, w - R - 44.0, h - 72.0),
                27.0,
                &words,
            )
            .spaced(1.35);
        }
        "two-cards" | "three-cards" => {
            let n: u8 = if s.key == "three-cards" { 3 } else { 2 };
            head(s);
            let words = s.ink_on(S::Text, &i.quiet);
            let cells = s.cells(n, (M, BODY, w - R, h - 40.0), 24.0);
            for (&(x0, y0, x1, y1), slot) in cells.iter().zip([S::Accent, S::Accent2, S::Accent3]) {
                let color = s.slot(slot);
                s.block(&i.quiet, s.span(x0, y0, x1, y1));
                s.rule(&color, x0, y0, x0 + 6.0, y1);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.text(
                    s.span(x0 + 36.0, y0 + 32.0, x1 - 28.0, y1 - 24.0),
                    25.0,
                    &words,
                )
                .spaced(1.25);
            }
        }
        "two-columns" => {
            head(s);
            let cells = s.cells(2, (M, BODY + 8.0, w - R, h - 56.0), 72.0);
            let second = s.slot(S::Accent2);
            if tall {
                if let Some(&(_, _, _, y1)) = cells.first() {
                    s.rule(&second, M, y1 + 35.0, w - R, y1 + 37.0);
                }
            } else {
                let mid = (M + w - R) * 0.5;
                s.rule(&second, mid - 1.0, BODY + 8.0, mid + 1.0, h - 56.0);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.text(s.span(x0, y0, x1, y1), 27.0, &i.text).spaced(1.3);
            }
        }
        "compare" => {
            head(s);
            let words = s.ink_on(S::Text, &i.quiet);
            let first = s.panel(S::Accent);
            let second = s.panel(S::Accent2);
            let cells = s.cells(2, (M, BODY, w - R, h - 40.0), 24.0);
            for (n, &(x0, y0, x1, y1)) in cells.iter().enumerate() {
                s.block(&i.quiet, s.span(x0, y0, x1, y1));
                let fill = if n == 0 { &first.fill } else { &second.fill };
                s.block(fill, s.span(x0, y0, x1, y0 + 76.0));
            }
            page_title(s, &i.text);
            for (n, (x0, y0, x1, y1)) in cells.into_iter().enumerate() {
                let head = if n == 0 { &first.text } else { &second.text };
                s.text(
                    s.span(x0 + 32.0, y0 + 10.0, x1 - 32.0, y0 + 66.0),
                    30.0,
                    head,
                )
                .middle();
                s.text(
                    s.span(x0 + 32.0, y0 + 104.0, x1 - 28.0, y1 - 20.0),
                    25.0,
                    &words,
                )
                .spaced(1.25);
            }
        }
        _ => {}
    }
}

/// Pictures, quotes, numbers, steps and the closing slide.
fn features(s: &mut Sheet<'_>) {
    let i = ink(s);
    let (w, h, tall) = (s.w, s.h, s.tall);
    match s.key {
        "picture-edge" => {
            let (picture, right, top) = if tall {
                let split = (h * 0.46).round();
                (s.span(0.0, 0.0, w, split), w - R, split)
            } else {
                let split = (w * 0.54).round();
                (s.span(split, 0.0, w, h), split - 56.0, 0.0)
            };
            s.block(&i.quiet, picture);
            let (accent, second) = (s.slot(S::Accent), s.slot(S::Accent2));
            s.rule(&accent, 0.0, top, RAIL, h);
            if tall {
                s.rule(&second, 0.0, top, w, top + 8.0);
            }
            let line = top + (h - top) * 0.42;
            short_rule(s, M, line);
            s.text(s.span(M, top + 40.0, right, line - 24.0), 46.0, &i.text)
                .bottom();
            s.text(s.span(M, line + 32.0, right, h - 48.0), 26.0, &i.soft)
                .spaced(1.3);
            s.picture(picture);
        }
        "picture-top" => {
            let split = (h * if tall { 0.5 } else { 0.57 }).round();
            let picture = s.span(0.0, 0.0, w, split);
            s.block(&i.quiet, picture);
            let (accent, second) = (s.slot(S::Accent), s.slot(S::Accent2));
            s.rule(&accent, 0.0, split, RAIL, h);
            s.rule(&second, 0.0, split, w, split + 8.0);
            if tall {
                let line = split + (h - split) * 0.4;
                s.text(s.span(M, split + 40.0, w - R, line), 40.0, &i.text);
                s.text(s.span(M, line + 20.0, w - R, h - 40.0), 24.0, &i.soft);
            } else {
                let edge = w * 0.4;
                s.text(s.span(M, split + 40.0, edge, h - 76.0), 38.0, &i.text);
                s.block(
                    &i.quiet,
                    s.span(edge + 32.0, split + 32.0, w - 32.0, h - 24.0),
                );
                let words = s.ink_on(S::Text, &i.quiet);
                s.text(
                    s.span(edge + 64.0, split + 52.0, w - R, h - 40.0),
                    24.0,
                    &words,
                )
                .spaced(1.2);
            }
            s.picture(picture);
        }
        "picture-full" => {
            let p = s.panel(S::Accent);
            let right = if tall { w } else { (w * 0.5).round() };
            let top = if tall { (h * 0.56).round() } else { 0.0 };
            let line = (h * if tall { 0.76 } else { 0.56 }).round();
            s.block(&i.quiet, s.page());
            s.picture(s.page());
            s.text(s.span(0.0, top, right, line), 50.0, &p.text)
                .bottom()
                .filled(&p.fill, (M, 40.0, 48.0, 16.0));
            s.text(s.span(0.0, line, right, h), 24.0, &p.text)
                .spaced(1.25)
                .filled(&p.fill, (M, 16.0, 48.0, 48.0));
        }
        "picture-pair" => {
            head(s);
            let words = s.ink_on(S::Text, &i.quiet);
            let cells = s.cells(2, (M, BODY, w - R, h - 32.0), 24.0);
            for (&(x0, y0, x1, y1), slot) in cells.iter().zip([S::Accent, S::Accent2]) {
                let color = s.slot(slot);
                s.block(&i.quiet, s.span(x0, y0, x1, y1));
                s.rule(&color, x0, y1 - 6.0, x1, y1);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.picture(s.span(x0, y0, x1, y1 - 84.0));
                s.text(
                    s.span(x0 + 24.0, y1 - 68.0, x1 - 24.0, y1 - 14.0),
                    22.0,
                    &words,
                );
            }
        }
        "quote" => {
            let words = s.ink_on(S::Text, &i.quiet);
            let name = s.ink_on(S::Accent, &i.quiet);
            rail(s);
            s.block(&i.quiet, s.span(M, 56.0, w - R, h - 56.0));
            let brass = s.slot(S::Accent3);
            let second = s.slot(S::Accent2);
            s.rule(&second, M, 56.0, M + 10.0, h - 56.0);
            let shape = super::super::layouts::quote_mark();
            for x in [M + 64.0, M + 118.0] {
                s.poly(&brass, s.c.rect(x, 100.0, 42.0, 68.0), &shape);
            }
            let line = h - 176.0;
            short_rule(s, M + 64.0, line);
            s.text(
                s.span(M + 64.0, 192.0, w - R - 64.0, line - 28.0),
                48.0,
                &words,
            )
            .middle()
            .bold(false);
            s.text(
                s.span(M + 64.0, line + 28.0, w - R - 64.0, h - 80.0),
                25.0,
                &name,
            )
            .bold(true);
        }
        "big-number" => {
            let words = s.ink_on(S::Text, &i.quiet);
            let soft = s.ink_on(S::Text2, &i.quiet);
            rail(s);
            let (number, field, left, top, right) = if tall {
                let split = (h * 0.44).round();
                (
                    s.span(M, 64.0, w - R, split - 32.0),
                    s.span(RAIL, split, w, h),
                    M,
                    split + 56.0,
                    w - R,
                )
            } else {
                let split = (w * 0.52).round();
                (
                    s.span(64.0, M, split - 40.0, h - M),
                    s.span(split, 0.0, w, h),
                    split + 64.0,
                    M,
                    w - R,
                )
            };
            s.block(&i.quiet, field);
            let line = top + (h - M - top) * 0.6;
            short_rule(s, left, line);
            s.text(number, 240.0, &i.accent).centred().middle();
            s.text(s.span(left, top, right, line - 28.0), 46.0, &words)
                .bottom();
            s.text(s.span(left, line + 32.0, right, h - 48.0), 25.0, &soft);
        }
        "steps-three" | "steps-four" => {
            let n: u8 = if s.key == "steps-four" { 4 } else { 3 };
            head(s);
            let words = s.ink_on(S::Text, &i.quiet);
            let heading = s.ink_on(S::Accent, &i.quiet);
            let gap = 28.0;
            let cells = s.cells(n, (M, BODY, w - R, h - 40.0), gap);
            for (at, &(x0, y0, x1, y1)) in cells.iter().enumerate() {
                let second = s.slot(S::Accent2);
                let accent = s.slot(S::Accent);
                s.block(&i.quiet, s.span(x0, y0, x1, y1));
                s.rule(&accent, x0, y0, x1, y0 + 8.0);
                // A line joins each step to the next one.
                if at + 1 < cells.len() {
                    if tall {
                        let x = x0 + 48.0;
                        s.rule(&second, x, y1, x + 4.0, y1 + gap);
                    } else {
                        s.rule(&second, x1, y0 + 62.0, x1 + gap, y0 + 66.0);
                    }
                }
            }
            page_title(s, &i.text);
            let pad = if n > 3 { 20.0 } else { 28.0 };
            for (x0, y0, x1, y1) in cells {
                let (top, body) = if tall {
                    let split = x0 + (x1 - x0) * 0.36;
                    (
                        s.span(x0 + pad, y0 + 20.0, split - 8.0, y1 - 12.0),
                        s.span(split + 8.0, y0 + 20.0, x1 - pad, y1 - 12.0),
                    )
                } else {
                    (
                        s.span(x0 + pad, y0 + 36.0, x1 - pad, y0 + 96.0),
                        s.span(x0 + pad, y0 + 120.0, x1 - pad, y1 - 20.0),
                    )
                };
                s.text(top, 28.0, &heading).middle();
                let put = s.text(body, 23.0, &words);
                if tall {
                    put.middle();
                }
                put.spaced(1.25);
            }
        }
        "closing" => {
            let p = s.panel(S::Accent);
            let words = s.ink_on(S::Text, &i.quiet);
            let second = s.slot(S::Accent2);
            let (field, title, takeaways, foot) = if tall {
                let split = (h * 0.34).round();
                let foot = (h * 0.79).round();
                (
                    s.span(0.0, 0.0, w, split),
                    s.span(M, M, w - R, split - 48.0),
                    s.span(M, split + 48.0, w - R, foot - 32.0),
                    s.span(M, foot, w - R, h - 40.0),
                )
            } else {
                let split = (w * 0.42).round();
                let foot = (h * 0.72).round();
                (
                    s.span(0.0, 0.0, split, h),
                    s.span(64.0, 64.0, split - 40.0, h - 112.0),
                    s.span(split + 56.0, 64.0, w - R, foot - 32.0),
                    s.span(split + 56.0, foot, w - R, h - 48.0),
                )
            };
            s.block(&p.fill, field);
            s.rule(&second, 0.0, field.h - 12.0, field.w, field.h);
            s.block(&i.quiet, foot);
            s.rule(&second, foot.x, foot.y, foot.x + 6.0, foot.y + foot.h);
            s.text(title, 62.0, &p.text).bottom();
            s.text(takeaways, 27.0, &i.text).spaced(1.35);
            s.text(
                s.span(
                    foot.x + 36.0,
                    foot.y + 20.0,
                    foot.x + foot.w - 24.0,
                    foot.y + foot.h - 20.0,
                ),
                26.0,
                &words,
            )
            .middle();
        }
        _ => {}
    }
}
