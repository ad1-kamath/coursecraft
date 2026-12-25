//! Ledger: a sober, dense look for compliance courses. Ruled lines, labels made with size
//! and weight, and one restrained accent.

use coursecraft_course::{Color, ThemeColorSlot as S};

use super::{Colors, MASTER, Pack, Sheet};

pub(super) static PACK: Pack = Pack {
    key: "ledger",
    name: "Ledger",
    about: "A sober, compact look for compliance courses: ruled lines and one quiet accent.",
    heading: "Merriweather",
    body: "Carlito",
    colors: Colors {
        background: "#FCFCFA",
        text: "#1C1F24",
        background_2: "#EFEFEA",
        text_2: "#4B515B",
        accent: "#7C1F2D",
        accent_2: "#3F4A5A",
        accent_3: "#8C7B58",
        accent_4: "#2F6157",
        accent_5: "#5F4B73",
        accent_6: "#8A5A2B",
        link: "#22508A",
        visited_link: "#633F79",
    },
    variants: [
        (
            "Navy",
            Colors {
                background: "#FFFFFF",
                text: "#181D29",
                background_2: "#EEF0F4",
                text_2: "#464F62",
                accent: "#1E3866",
                accent_2: "#54606F",
                accent_3: "#8D7748",
                accent_4: "#2C615F",
                accent_5: "#6C3D5C",
                accent_6: "#7E5530",
                link: "#1F4F93",
                visited_link: "#5C3D82",
            },
        ),
        (
            "Forest",
            Colors {
                background: "#FBFAF5",
                text: "#1B211C",
                background_2: "#EDEDE2",
                text_2: "#49534A",
                accent: "#1F4F34",
                accent_2: "#515B4C",
                accent_3: "#8B6D3A",
                accent_4: "#2C5368",
                accent_5: "#6E3F4A",
                accent_6: "#5A4B7A",
                link: "#1F5270",
                visited_link: "#64406F",
            },
        ),
        (
            "Night",
            Colors {
                background: "#181A1F",
                text: "#EEEEE9",
                background_2: "#262930",
                text_2: "#C3C6CD",
                accent: "#EE9BA4",
                accent_2: "#AAB6C8",
                accent_3: "#D3BF92",
                accent_4: "#95CDBF",
                accent_5: "#C7B1DD",
                accent_6: "#DDB184",
                link: "#A8CAF5",
                visited_link: "#D2BCE8",
            },
        ),
    ],
    draw,
};

/// Side margin.
const M: f32 = 56.0;
/// Where the text under a page title may start.
const BODY: f32 = 172.0;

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

/// A rule of `weight` in the colour of `slot`.
fn rule(s: &mut Sheet<'_>, slot: S, left: f32, top: f32, right: f32, weight: f32) {
    let color = s.slot(slot);
    s.rule(&color, left, top, right, top + weight);
}

fn upright(s: &mut Sheet<'_>, x: f32, top: f32, bottom: f32) {
    let color = s.slot(S::Text2);
    s.rule(&color, x, top, x + 1.5, bottom);
}

/// A thick rule with a thin one under it.
fn double(s: &mut Sheet<'_>, left: f32, top: f32, right: f32) {
    rule(s, S::Text, left, top, right, 6.0);
    rule(s, S::Text, left, top + 10.0, right, 1.5);
}

fn head(s: &mut Sheet<'_>) {
    let w = s.w;
    double(s, M, 32.0, w - M);
    rule(s, S::Accent, M, 144.0, w - M, 2.5);
    let h = s.h;
    rule(s, S::Text2, M, h - 30.0, w - M, 1.0);
}

fn page_title(s: &mut Sheet<'_>, color: &Color) {
    let frame = s.span(M, 58.0, s.w - M, 132.0);
    s.text(frame, 36.0, color).bottom();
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
            page_title(s, &i.text);
            s.text(s.span(M, BODY, w - M, h - 48.0), 28.0, &i.text)
                .spaced(1.15);
        }
        "cover-block" => {
            let (picture, top, right) = if tall {
                let split = (h * 0.44).round();
                (s.span(0.0, 0.0, w, split), split, w - M)
            } else {
                let split = (w * 0.58).round();
                (s.span(split, 0.0, w, h), 0.0, split - M)
            };
            s.block(&i.quiet, picture);
            double(s, M, top + M, right);
            let line = if tall { h - 232.0 } else { h - 216.0 };
            rule(s, S::Accent, M, line, right, 2.5);
            rule(s, S::Text2, M, h - M, right, 1.0);
            s.text(s.span(M, top + 104.0, right, line - 24.0), 54.0, &i.text)
                .bottom();
            s.text(s.span(M, line + 24.0, right, h - M - 56.0), 27.0, &i.soft);
            s.picture(picture);
        }
        "cover-band" => {
            let split = (h * if tall { 0.54 } else { 0.58 }).round();
            let picture = s.span(0.0, 0.0, w, split);
            s.block(&i.quiet, picture);
            rule(s, S::Accent, 0.0, split, w, 10.0);
            let line = h - if tall { 180.0 } else { 108.0 };
            rule(s, S::Text2, M, line, w - M, 1.5);
            rule(s, S::Text, M, h - 32.0, w - M, 4.0);
            s.text(s.span(M, split + 32.0, w - M, line - 14.0), 46.0, &i.text)
                .bottom();
            s.text(s.span(M, line + 16.0, w - M, h - 44.0), 26.0, &i.soft);
            s.picture(picture);
        }
        "cover-type" => {
            double(s, 40.0, 40.0, w - 40.0);
            rule(s, S::Text, 40.0, h - 46.0, w - 40.0, 6.0);
            rule(s, S::Text, 40.0, h - 51.5, w - 40.0, 1.5);
            upright(s, 40.0, 51.5, h - 51.5);
            upright(s, w - 41.5, 51.5, h - 51.5);
            let line = (h * 0.64).round();
            rule(s, S::Accent, w * 0.5 - 120.0, line, w * 0.5 + 120.0, 4.0);
            let side = if tall { 80.0 } else { 144.0 };
            s.text(s.span(side, 104.0, w - side, line - 32.0), 66.0, &i.text)
                .bottom()
                .centred();
            s.text(s.span(side, line + 32.0, w - side, h - 80.0), 29.0, &i.soft)
                .centred();
        }
        "section-fill" => {
            let p = s.panel(S::Accent);
            let split = (h * 0.66).round();
            s.block(&p.fill, s.span(0.0, 0.0, w, split));
            s.rule(&p.text, M, M, w - M, M + 2.0);
            s.rule(&p.text, M, split - M, w - M, split - M + 2.0);
            rule(s, S::Accent, M, split + 12.0, w - M, 2.5);
            rule(s, S::Text2, M, h - M, w - M, 1.0);
            s.text(s.span(M, M + 40.0, w - M, split - M - 28.0), 62.0, &p.text)
                .bottom();
            s.text(s.span(M, split + 44.0, w - M, h - M - 16.0), 29.0, &i.text);
        }
        "section-number" => {
            let (cell, left, top, bottom) = if tall {
                let side = h * 0.36;
                ((M, M, w - M, M + side), M, M + side + 56.0, h - M)
            } else {
                let split = (w * 0.36).round();
                ((M, M, split, h - M), split + 48.0, M, h - M)
            };
            let (x0, y0, x1, y1) = cell;
            s.block(&i.quiet, s.span(x0, y0, x1, y1));
            rule(s, S::Accent, x0, y0, x1, 8.0);
            rule(s, S::Text, x0, y1 - 2.0, x1, 2.0);
            double(s, left, top, w - M);
            let line = top + (bottom - top) * 0.55;
            rule(s, S::Accent, left, line, w - M, 2.5);
            rule(s, S::Text2, left, bottom - 1.0, w - M, 1.0);
            let number = s.ink_on(S::Accent, &i.quiet);
            s.text(
                s.span(x0 + 24.0, y0 + 40.0, x1 - 24.0, y1 - 32.0),
                200.0,
                &number,
            )
            .centred()
            .middle();
            s.text(s.span(left, top + 40.0, w - M, line - 20.0), 50.0, &i.text)
                .bottom();
            s.text(
                s.span(left, line + 28.0, w - M, bottom - 20.0),
                29.0,
                &i.soft,
            );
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
            let (title, body) = if tall {
                let split = (h * 0.26).round();
                double(s, M, 40.0, w - M);
                rule(s, S::Accent, M, split, w - M, 2.5);
                (
                    s.span(M, 80.0, w - M, split - 24.0),
                    s.span(M, split + 32.0, w - M, h - M),
                )
            } else {
                let split = (w * 0.3).round();
                double(s, M, 40.0, w - M);
                upright(s, split, 68.0, h - 40.0);
                rule(s, S::Accent, M, 68.0, split - 24.0, 8.0);
                (
                    s.span(M, 100.0, split - 24.0, h - 48.0),
                    s.span(split + 32.0, 76.0, w - M, h - 48.0),
                )
            };
            rule(s, S::Text2, M, h - 30.0, w - M, 1.0);
            let put = s.text(title, 36.0, &i.text);
            if tall {
                put.bottom();
            }
            s.text(body, 28.0, &i.text).spaced(1.2);
        }
        "text-panel" => {
            head(s);
            let words = s.ink_on(S::Text, &i.quiet);
            s.block(&i.quiet, s.span(M, BODY - 8.0, w - M, h - 48.0));
            rule(s, S::Text, M, h - 50.0, w - M, 2.0);
            page_title(s, &i.text);
            s.text(
                s.span(M + 24.0, BODY + 12.0, w - M - 24.0, h - 64.0),
                28.0,
                &words,
            )
            .spaced(1.2);
        }
        "two-cards" | "three-cards" => {
            let n: u8 = if s.key == "three-cards" { 3 } else { 2 };
            head(s);
            let words = s.ink_on(S::Text, &i.quiet);
            let cells = s.cells(n, (M, BODY - 8.0, w - M, h - 48.0), 12.0);
            for &(x0, y0, x1, y1) in &cells {
                s.block(&i.quiet, s.span(x0, y0, x1, y1));
                rule(s, S::Accent, x0, y0, x1, 7.0);
                rule(s, S::Text, x0, y1 - 2.0, x1, 2.0);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.text(
                    s.span(x0 + 22.0, y0 + 26.0, x1 - 22.0, y1 - 14.0),
                    27.0,
                    &words,
                )
                .spaced(1.15);
            }
        }
        "two-columns" => {
            head(s);
            let cells = s.cells(2, (M, BODY, w - M, h - 48.0), 56.0);
            if tall {
                if let Some(&(_, _, _, y1)) = cells.first() {
                    rule(s, S::Text2, M, y1 + 28.0, w - M, 1.5);
                }
            } else {
                upright(s, w * 0.5 - 0.75, BODY, h - 48.0);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.text(s.span(x0, y0, x1, y1), 28.0, &i.text).spaced(1.15);
            }
        }
        "compare" => {
            head(s);
            let first = s.panel(S::Accent);
            let second = s.panel(S::Accent2);
            let cells = s.cells(2, (M, BODY - 8.0, w - M, h - 48.0), 12.0);
            for (n, &(x0, y0, x1, y1)) in cells.iter().enumerate() {
                let fill = if n == 0 { &first.fill } else { &second.fill };
                s.block(fill, s.span(x0, y0, x1, y0 + 56.0));
                rule(s, S::Text, x0, y1 - 2.0, x1, 2.0);
                if n > 0 && !tall {
                    upright(s, x0 - 7.0, y0 + 56.0, y1 - 2.0);
                }
            }
            page_title(s, &i.text);
            for (n, (x0, y0, x1, y1)) in cells.into_iter().enumerate() {
                let label = if n == 0 { &first.text } else { &second.text };
                s.text(
                    s.span(x0 + 20.0, y0 + 6.0, x1 - 20.0, y0 + 50.0),
                    24.0,
                    label,
                )
                .middle()
                .bold(true);
                s.text(
                    s.span(x0 + 20.0, y0 + 76.0, x1 - 20.0, y1 - 14.0),
                    27.0,
                    &i.text,
                )
                .spaced(1.15);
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
                let split = (h * 0.44).round();
                rule(s, S::Accent, 0.0, split, w, 8.0);
                (s.span(0.0, 0.0, w, split), w - M, split)
            } else {
                let split = (w * 0.56).round();
                rule_upright(s, split - 8.0, 0.0, h);
                (s.span(split, 0.0, w, h), split - 48.0, 0.0)
            };
            s.block(&i.quiet, picture);
            double(s, M, top + 40.0, right);
            let line = top + (h - top) * 0.36;
            rule(s, S::Accent, M, line, right, 2.5);
            rule(s, S::Text2, M, h - 40.0, right, 1.0);
            s.text(s.span(M, top + 68.0, right, line - 16.0), 40.0, &i.text)
                .bottom();
            s.text(s.span(M, line + 24.0, right, h - 56.0), 28.0, &i.text)
                .spaced(1.15);
            s.picture(picture);
        }
        "picture-top" => {
            let split = (h * if tall { 0.48 } else { 0.58 }).round();
            s.block(&i.quiet, s.span(M, 40.0, w - M, split));
            let picture = s.span(M + 12.0, 52.0, w - M - 12.0, split - 12.0);
            double(s, M, split + 16.0, w - M);
            rule(s, S::Text2, M, h - 30.0, w - M, 1.0);
            if tall {
                let line = split + (h - split) * 0.36;
                s.text(s.span(M, split + 40.0, w - M, line), 36.0, &i.text);
                rule(s, S::Accent, M, line + 10.0, w - M, 2.5);
                s.text(s.span(M, line + 26.0, w - M, h - 44.0), 27.0, &i.text);
            } else {
                let edge = w * 0.36;
                upright(s, edge, split + 40.0, h - 44.0);
                s.text(
                    s.span(M, split + 42.0, edge - 24.0, h - 40.0),
                    32.0,
                    &i.text,
                );
                s.text(
                    s.span(edge + 28.0, split + 44.0, w - M, h - 40.0),
                    27.0,
                    &i.text,
                )
                .spaced(1.15);
            }
            s.picture(picture);
        }
        "picture-full" => {
            let paper = s.c.background.clone();
            let right = if tall { w - 32.0 } else { w * 0.56 };
            let top = (h * if tall { 0.56 } else { 0.46 }).round();
            let line = (h * if tall { 0.76 } else { 0.72 }).round();
            s.block(&i.quiet, s.page());
            s.picture(s.page());
            let p = s.panel(S::Accent);
            s.text(s.span(32.0, top, right, line), 42.0, &p.text)
                .bottom()
                .filled(&p.fill, (28.0, 24.0, 28.0, 20.0));
            s.text(s.span(32.0, line, right, h - 32.0), 27.0, &i.text)
                .filled(&paper, (28.0, 18.0, 28.0, 18.0));
        }
        "picture-pair" => {
            head(s);
            let cells = s.cells(2, (M, BODY - 8.0, w - M, h - 40.0), 16.0);
            for &(x0, y0, x1, y1) in &cells {
                s.block(&i.quiet, s.span(x0, y0, x1, y1 - 80.0));
                rule(s, S::Accent, x0, y1 - 80.0, x1, 6.0);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.picture(s.span(x0 + 10.0, y0 + 10.0, x1 - 10.0, y1 - 90.0));
                s.text(s.span(x0, y1 - 64.0, x1, y1), 25.0, &i.text);
            }
        }
        "quote" => {
            double(s, M, 40.0, w - M);
            let line = h - 156.0;
            let accent = s.slot(S::Accent);
            s.rule(&accent, M, 112.0, M + 8.0, line - 40.0);
            rule(s, S::Text2, M, line, w - M, 1.5);
            rule(s, S::Text, M, h - 46.0, w - M, 6.0);
            s.text(
                s.span(M + 40.0, 112.0, w - M * 2.0, line - 40.0),
                44.0,
                &i.text,
            )
            .middle()
            .bold(false);
            s.text(s.span(M, line + 24.0, w - M, h - 62.0), 28.0, &i.accent)
                .bold(true);
        }
        "big-number" => {
            let (number, left, top) = if tall {
                let split = (h * 0.42).round();
                rule(s, S::Accent, M, split, w - M, 2.5);
                double(s, M, 40.0, w - M);
                (s.span(M, 72.0, w - M, split - 24.0), M, split + 32.0)
            } else {
                let split = (w * 0.48).round();
                double(s, M, 40.0, w - M);
                upright(s, split, 80.0, h - 64.0);
                (s.span(M, 80.0, split - 32.0, h - 64.0), split + 40.0, 80.0)
            };
            rule(s, S::Text, M, h - 46.0, w - M, 6.0);
            let line = top + (h - 64.0 - top) * 0.55;
            rule(s, S::Accent, left, line, w - M, 2.5);
            s.text(number, 220.0, &i.accent).centred().middle();
            s.text(s.span(left, top, w - M, line - 20.0), 46.0, &i.text)
                .bottom();
            s.text(s.span(left, line + 28.0, w - M, h - 64.0), 29.0, &i.soft);
        }
        "steps-three" | "steps-four" => {
            // A register: one ruled row to each step, its label beside it.
            let n = if s.key == "steps-four" { 4.0 } else { 3.0 };
            head(s);
            let (top, bottom) = (BODY - 8.0, h - 44.0);
            let row = (bottom - top) / n;
            let split = M + (w - 2.0 * M) * if tall { 0.36 } else { 0.26 };
            let count: u8 = if s.key == "steps-four" { 4 } else { 3 };
            let rows: Vec<f32> = (0..count).map(|k| top + row * f32::from(k)).collect();
            for &y in &rows {
                s.block(&i.quiet, s.span(M, y + 4.0, split - 8.0, y + row - 4.0));
                let accent = s.slot(S::Accent);
                s.rule(&accent, M, y + 4.0, M + 7.0, y + row - 4.0);
                rule(s, S::Text2, M, y + row - 0.5, w - M, 1.0);
            }
            page_title(s, &i.text);
            let label = s.ink_on(S::Accent, &i.quiet);
            for y in rows {
                s.text(
                    s.span(M + 26.0, y + 12.0, split - 24.0, y + row - 12.0),
                    24.0,
                    &label,
                )
                .middle();
                s.text(
                    s.span(split + 16.0, y + 12.0, w - M, y + row - 12.0),
                    27.0,
                    &i.text,
                )
                .middle();
            }
        }
        "closing" => {
            let words = s.ink_on(S::Text, &i.quiet);
            double(s, M, 40.0, w - M);
            let (title, takeaways, foot) = if tall {
                let split = (h * 0.28).round();
                let foot = (h * 0.8).round();
                rule(s, S::Accent, M, split, w - M, 2.5);
                (
                    s.span(M, 88.0, w - M, split - 24.0),
                    s.span(M, split + 32.0, w - M, foot - 24.0),
                    (M, foot, w - M, h - 40.0),
                )
            } else {
                let split = (w * 0.38).round();
                let foot = (h * 0.74).round();
                upright(s, split, 80.0, foot - 24.0);
                (
                    s.span(M, 84.0, split - 32.0, foot - 24.0),
                    s.span(split + 40.0, 84.0, w - M, foot - 24.0),
                    (M, foot, w - M, h - 40.0),
                )
            };
            let (x0, y0, x1, y1) = foot;
            s.block(&i.quiet, s.span(x0, y0, x1, y1));
            rule(s, S::Accent, x0, y0, x1, 7.0);
            s.text(title, 50.0, &i.text);
            s.text(takeaways, 28.0, &i.text).spaced(1.2);
            s.text(
                s.span(x0 + 24.0, y0 + 20.0, x1 - 24.0, y1 - 14.0),
                29.0,
                &words,
            )
            .middle()
            .bold(true);
        }
        _ => {}
    }
}

/// The accent bar that closes the near side of a picture.
fn rule_upright(s: &mut Sheet<'_>, x: f32, top: f32, bottom: f32) {
    let color = s.slot(S::Accent);
    s.rule(&color, x, top, x + 8.0, bottom);
}
