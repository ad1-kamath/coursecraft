//! Atlas: an editorial look. Serif headings in regular weight on warm paper, hairlines,
//! a short thick rule over each title, large figures and wide margins.

use coursecraft_course::{Color, ThemeColorSlot as S};

use super::{Colors, MASTER, Pack, Sheet};

pub(super) static PACK: Pack = Pack {
    key: "atlas",
    name: "Atlas",
    about: "An editorial look: serif headings, warm paper, fine rules and wide margins.",
    heading: "Gelasio",
    body: "Source Sans 3",
    colors: Colors {
        background: "#F7F2E8",
        text: "#24201B",
        background_2: "#EDE5D4",
        text_2: "#544C40",
        accent: "#96371F",
        accent_2: "#2B5A61",
        accent_3: "#7D5E14",
        accent_4: "#5B4A72",
        accent_5: "#4D6134",
        accent_6: "#8C3F5B",
        link: "#2A5578",
        visited_link: "#66487A",
    },
    variants: [
        (
            "Indigo",
            Colors {
                background: "#F5F5F1",
                text: "#1B1F2E",
                background_2: "#E7E8E6",
                text_2: "#454B5E",
                accent: "#2E3F8F",
                accent_2: "#8A3B55",
                accent_3: "#7A5A1E",
                accent_4: "#1F6260",
                accent_5: "#566030",
                accent_6: "#6B4385",
                link: "#24508F",
                visited_link: "#5E3F80",
            },
        ),
        (
            "Moss",
            Colors {
                background: "#F4F3E9",
                text: "#1F251C",
                background_2: "#E6E7D5",
                text_2: "#4A5242",
                accent: "#3F5E2A",
                accent_2: "#8B4A1C",
                accent_3: "#235A68",
                accent_4: "#7C3547",
                accent_5: "#6E5B12",
                accent_6: "#54497A",
                link: "#23576E",
                visited_link: "#684374",
            },
        ),
        (
            "Night",
            Colors {
                background: "#1D1A16",
                text: "#F3EDE1",
                background_2: "#2B2721",
                text_2: "#CFC6B4",
                accent: "#EE9A7C",
                accent_2: "#8CC3C4",
                accent_3: "#DDBA69",
                accent_4: "#BFAEDD",
                accent_5: "#B4C78C",
                accent_6: "#E6A0B8",
                link: "#9CC4EA",
                visited_link: "#C9AFE0",
            },
        ),
    ],
    draw,
};

/// Side margin.
const M: f32 = 80.0;
/// Where the text under a page title may start.
const BODY: f32 = 212.0;

/// The colours most designs use.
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

/// The short thick rule that sits over a title.
fn mark(s: &mut Sheet<'_>, x: f32, y: f32) {
    let accent = s.slot(S::Accent);
    s.rule(&accent, x, y, x + 72.0, y + 7.0);
}

fn hair(s: &mut Sheet<'_>, left: f32, top: f32, right: f32) {
    let color = s.slot(S::Text2);
    s.rule(&color, left, top, right, top + 1.5);
}

fn upright(s: &mut Sheet<'_>, x: f32, top: f32, bottom: f32) {
    let color = s.slot(S::Text2);
    s.rule(&color, x, top, x + 1.5, bottom);
}

/// The head of a page: the mark and a hairline around the title, which follows.
fn head(s: &mut Sheet<'_>) {
    mark(s, M, 52.0);
    hair(s, M, 178.0, s.w - M);
}

fn page_title(s: &mut Sheet<'_>, color: &Color) {
    let frame = s.span(M, 76.0, s.w - M, 162.0);
    s.text(frame, 46.0, color).bottom().bold(false);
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
            hair(s, M, h - 40.0, M + 160.0);
            page_title(s, &i.text);
            let body = s.span(M, BODY, w - M, h - 64.0);
            s.text(body, 28.0, &i.text).spaced(1.25);
        }
        "cover-block" => {
            let picture = if tall {
                s.span(0.0, 0.0, w, h * 0.48)
            } else {
                s.span(w * 0.52, 0.0, w, h)
            };
            let (top, right) = if tall {
                (h * 0.48, w - M)
            } else {
                (0.0, w * 0.52 - 56.0)
            };
            let line = if tall { h * 0.82 } else { h * 0.72 };
            mark(s, M, top + 64.0);
            hair(s, M, line, right);
            s.text(s.span(M, top + 96.0, right, line - 28.0), 68.0, &i.text)
                .bottom()
                .bold(false);
            s.text(s.span(M, line + 24.0, right, h - 48.0), 25.0, &i.soft);
            s.picture(picture);
        }
        "cover-band" => {
            let split = (h * if tall { 0.52 } else { 0.62 }).round();
            let picture = s.span(0.0, 0.0, w, split);
            s.block(&i.quiet, picture);
            if tall {
                let line = h * 0.8;
                mark(s, M, split + 40.0);
                hair(s, M, line, w - M);
                s.text(s.span(M, split + 68.0, w - M, line - 24.0), 54.0, &i.text)
                    .bottom()
                    .bold(false);
                s.text(s.span(M, line + 24.0, w - M, h - 56.0), 24.0, &i.soft);
            } else {
                let edge = w * 0.64;
                mark(s, 48.0, split + 36.0);
                upright(s, edge, split + 36.0, h - 48.0);
                s.text(
                    s.span(48.0, split + 60.0, edge - 32.0, h - 40.0),
                    50.0,
                    &i.text,
                )
                .bold(false);
                s.text(
                    s.span(edge + 32.0, split + 36.0, w - 48.0, h - 48.0),
                    24.0,
                    &i.soft,
                )
                .middle();
            }
            s.picture(picture);
        }
        "cover-type" => {
            let text = s.slot(S::Text);
            s.rule(&text, M, 64.0, w - M, 71.0);
            hair(s, M, 79.0, w - M);
            let line = h * if tall { 0.7 } else { 0.68 };
            mark(s, M, line);
            hair(s, M, h - 64.0, w - M);
            let right = if tall { w - M } else { w * 0.82 };
            s.text(s.span(M, 128.0, right, line - 32.0), 92.0, &i.text)
                .bottom()
                .bold(false);
            s.text(
                s.span(M, line + 36.0, right * 0.86, h - 88.0),
                28.0,
                &i.soft,
            );
        }
        "section-fill" => {
            let p = s.panel(S::Accent);
            s.block(&p.fill, s.page());
            for (a, b, c, d) in [
                (32.0, 32.0, w - 32.0, 33.5),
                (32.0, h - 33.5, w - 32.0, h - 32.0),
                (32.0, 33.5, 33.5, h - 33.5),
                (w - 33.5, 33.5, w - 32.0, h - 33.5),
            ] {
                s.rule(&p.text, a, b, c, d);
            }
            let line = (h * 0.6).round();
            s.rule(&p.text, M, line, M + 72.0, line + 4.0);
            s.text(s.span(M, h * 0.2, w - M, line - 32.0), 76.0, &p.text)
                .bottom();
            // Not centred: these words are often a list.
            s.text(s.span(M, line + 32.0, w - M, h - 64.0), 26.0, &p.text);
        }
        "section-number" => {
            let (number, left, top, bottom) = if tall {
                let split = (h * 0.44).round();
                hair(s, M, split, w - M);
                (s.span(M, 64.0, w - M, split - 24.0), M, split + 24.0, h - M)
            } else {
                let split = (w * 0.42).round();
                upright(s, split, M, h - M);
                (s.span(48.0, M, split - 40.0, h - M), split + 64.0, M, h - M)
            };
            let line = top + (bottom - top) * 0.5;
            mark(s, left, line);
            s.text(number, 280.0, &i.accent)
                .centred()
                .middle()
                .bold(false);
            s.text(s.span(left, top, w - M, line - 24.0), 58.0, &i.text)
                .bottom()
                .bold(false);
            s.text(s.span(left, line + 36.0, w - M, bottom), 26.0, &i.soft);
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
                let split = (h * 0.3).round();
                mark(s, M, 64.0);
                hair(s, M, split, w - M);
                (
                    s.span(M, 100.0, w - M, split - 32.0),
                    s.span(M, split + 40.0, w - M, h - M),
                )
            } else {
                let split = (w * 0.34).round();
                mark(s, M, 80.0);
                upright(s, split, 80.0, h - 80.0);
                (
                    s.span(M, 116.0, split - 36.0, h - M),
                    s.span(split + 56.0, 80.0, w - M, h - 64.0),
                )
            };
            s.text(title, 46.0, &i.text).bold(false);
            s.text(body, 28.0, &i.text).spaced(1.3);
        }
        "text-panel" => {
            head(s);
            let accent = s.slot(S::Accent);
            s.block(&i.quiet, s.span(M, BODY, w - M, h - 44.0));
            s.rule(&accent, M, BODY, M + 7.0, h - 44.0);
            let words = s.ink_on(S::Text, &i.quiet);
            page_title(s, &i.text);
            s.text(
                s.span(M + 56.0, BODY + 40.0, w - M - 56.0, h - 76.0),
                28.0,
                &words,
            )
            .spaced(1.3);
        }
        "two-cards" => {
            head(s);
            let words = s.ink_on(S::Text, &i.quiet);
            let cells = s.cells(2, (M, BODY, w - M, h - 48.0), 40.0);
            for (&(x0, y0, x1, y1), strip) in cells.iter().zip([S::Accent, S::Accent2]) {
                let strip = s.slot(strip);
                s.block(&i.quiet, s.span(x0, y0, x1, y1));
                s.rule(&strip, x0, y0, x1, y0 + 5.0);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.text(
                    s.span(x0 + 36.0, y0 + 36.0, x1 - 36.0, y1 - 24.0),
                    26.0,
                    &words,
                )
                .spaced(1.25);
            }
        }
        "three-cards" => {
            head(s);
            let cells = s.cells(3, (M, BODY + 8.0, w - M, h - 48.0), 48.0);
            for (n, (&(x0, y0, _, y1), strip)) in cells
                .iter()
                .zip([S::Accent, S::Accent2, S::Accent3])
                .enumerate()
            {
                let strip = s.slot(strip);
                s.rule(&strip, x0, y0, x0 + 48.0, y0 + 5.0);
                if n > 0 {
                    if tall {
                        hair(s, M, y0 - 25.0, w - M);
                    } else {
                        upright(s, x0 - 25.0, y0, y1);
                    }
                }
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.text(s.span(x0, y0 + 28.0, x1, y1), 25.0, &i.text)
                    .spaced(1.2);
            }
        }
        "two-columns" => {
            head(s);
            let cells = s.cells(2, (M, BODY + 8.0, w - M, h - 56.0), 80.0);
            if tall {
                if let Some(&(_, _, _, y1)) = cells.first() {
                    hair(s, M, y1 + 40.0, w - M);
                }
            } else {
                upright(s, w * 0.5 - 0.75, BODY + 8.0, h - 56.0);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.text(s.span(x0, y0, x1, y1), 28.0, &i.text).spaced(1.25);
            }
        }
        "compare" => {
            head(s);
            let cells = s.cells(2, (M, BODY, w - M, h - 40.0), 32.0);
            if let Some(&(x0, y0, x1, y1)) = cells.get(1) {
                s.block(&i.quiet, s.span(x0, y0, x1, y1));
            }
            for &(x0, y0, x1, _) in &cells {
                hair(s, x0 + 32.0, y0 + 80.0, x1 - 32.0);
            }
            page_title(s, &i.text);
            let paper = s.c.background.clone();
            for (n, (x0, y0, x1, y1)) in cells.into_iter().enumerate() {
                let (under, head_slot) = if n == 0 {
                    (paper.clone(), S::Accent)
                } else {
                    (i.quiet.clone(), S::Accent2)
                };
                let heading = s.ink_on(head_slot, &under);
                let words = s.ink_on(S::Text, &under);
                s.text(
                    s.span(x0 + 32.0, y0 + 18.0, x1 - 32.0, y0 + 68.0),
                    32.0,
                    &heading,
                )
                .middle();
                s.text(
                    s.span(x0 + 32.0, y0 + 104.0, x1 - 32.0, y1 - 16.0),
                    25.0,
                    &words,
                )
                .spaced(1.2);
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
            let (picture, left, top) = if tall {
                (s.span(0.0, 0.0, w, h * 0.46), M, h * 0.46)
            } else {
                (s.span(0.0, 0.0, w * 0.46, h), w * 0.46 + 72.0, 0.0)
            };
            let line = top + (h - top) * 0.44;
            mark(s, left, line);
            s.text(s.span(left, top + 48.0, w - M, line - 24.0), 48.0, &i.text)
                .bottom()
                .bold(false);
            s.text(s.span(left, line + 40.0, w - M, h - 56.0), 27.0, &i.soft)
                .spaced(1.25);
            s.picture(picture);
        }
        "picture-top" => {
            let split = (h * if tall { 0.5 } else { 0.58 }).round();
            // The picture is mounted on a mat, like a plate in a book.
            s.block(&i.quiet, s.span(32.0, 32.0, w - 32.0, split));
            let picture = s.span(56.0, 56.0, w - 56.0, split - 24.0);
            if tall {
                let line = split + (h - split) * 0.38;
                mark(s, M, split + 36.0);
                hair(s, M, line, w - M);
                s.text(s.span(M, split + 64.0, w - M, line - 20.0), 42.0, &i.text)
                    .bold(false);
                s.text(s.span(M, line + 24.0, w - M, h - 56.0), 25.0, &i.soft);
            } else {
                let edge = w * 0.41;
                mark(s, 48.0, split + 32.0);
                upright(s, edge, split + 32.0, h - 44.0);
                s.text(
                    s.span(48.0, split + 56.0, edge - 28.0, h - 36.0),
                    40.0,
                    &i.text,
                )
                .bold(false);
                s.text(
                    s.span(edge + 36.0, split + 32.0, w - 48.0, h - 40.0),
                    25.0,
                    &i.soft,
                )
                .spaced(1.2);
            }
            s.picture(picture);
        }
        "picture-full" => {
            let paper = s.c.background.clone();
            let right = if tall { w - 40.0 } else { w * 0.56 };
            let top = (h * if tall { 0.56 } else { 0.46 }).round();
            let line = (h * if tall { 0.76 } else { 0.72 }).round();
            s.block(&i.quiet, s.page());
            s.picture(s.page());
            s.text(s.span(40.0, top, right, line), 50.0, &i.text)
                .bottom()
                .bold(false)
                .filled(&paper, (40.0, 32.0, 40.0, 10.0));
            s.text(s.span(40.0, line, right, h - 40.0), 25.0, &i.soft)
                .filled(&paper, (40.0, 12.0, 40.0, 28.0));
        }
        "picture-pair" => {
            head(s);
            let cells = s.cells(2, (M, BODY, w - M, h - 36.0), 40.0);
            let caption = if tall { 84.0 } else { 96.0 };
            for &(x0, y0, x1, y1) in &cells {
                s.block(&i.quiet, s.span(x0, y0, x1, y1 - caption));
                hair(s, x0, y1 - caption + 14.0, x1);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.picture(s.span(x0, y0, x1, y1 - caption));
                s.text(s.span(x0, y1 - caption + 28.0, x1, y1), 23.0, &i.soft);
            }
        }
        "quote" => {
            let accent = s.slot(S::Accent);
            let shape = super::super::layouts::quote_mark();
            for x in [w * 0.5 - 62.0, w * 0.5 + 10.0] {
                s.poly(&accent, s.c.rect(x, 64.0, 52.0, 84.0), &shape);
            }
            let line = (h * 0.78).round();
            hair(s, w * 0.5 - 100.0, line, w * 0.5 + 100.0);
            s.text(
                s.span(M * 1.5, 180.0, w - M * 1.5, line - 28.0),
                54.0,
                &i.text,
            )
            .centred()
            .middle()
            .bold(false);
            let name = s.ink(S::Accent2);
            s.text(s.span(M, line + 24.0, w - M, h - 40.0), 25.0, &name)
                .centred();
        }
        "big-number" => {
            let (number, left, top) = if tall {
                let split = (h * 0.44).round();
                hair(s, M, split, w - M);
                (s.span(M, 64.0, w - M, split - 24.0), M, split + 32.0)
            } else {
                let split = (w * 0.53).round();
                upright(s, split, M, h - M);
                (s.span(48.0, M, split - 40.0, h - M), split + 56.0, M)
            };
            let line = top + (h - M - top) * 0.6;
            mark(s, left, line);
            s.text(number, 250.0, &i.accent)
                .centred()
                .middle()
                .bold(false);
            s.text(s.span(left, top, w - M, line - 24.0), 50.0, &i.text)
                .bottom()
                .bold(false);
            s.text(s.span(left, line + 36.0, w - M, h - 48.0), 25.0, &i.soft);
        }
        "steps-three" | "steps-four" => {
            let n: u8 = if s.key == "steps-four" { 4 } else { 3 };
            head(s);
            let gap = if tall { 24.0 } else { 36.0 };
            let cells = s.cells(n, (M, BODY + 8.0, w - M, h - 40.0), gap);
            for &(x0, y0, x1, _) in &cells {
                let accent = s.slot(S::Accent);
                s.rule(&accent, x0, y0, x1, y0 + 5.0);
                if !tall {
                    hair(s, x0, y0 + 90.0, x1);
                }
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                let (head_box, body) = if tall {
                    let split = x0 + (x1 - x0) * 0.36;
                    (
                        s.span(x0, y0 + 20.0, split - 16.0, y1),
                        s.span(split, y0 + 20.0, x1, y1),
                    )
                } else {
                    (
                        s.span(x0, y0 + 24.0, x1, y0 + 76.0),
                        s.span(x0, y0 + 112.0, x1, y1),
                    )
                };
                let put = s.text(head_box, 30.0, &i.accent);
                if !tall {
                    put.middle();
                }
                s.text(body, 24.0, &i.text).spaced(1.2);
            }
        }
        "closing" => {
            let (title, takeaways, next) = if tall {
                let split = (h * 0.34).round();
                let foot = (h * 0.8).round();
                mark(s, M, 64.0);
                hair(s, M, split, w - M);
                hair(s, M, foot, w - M);
                (
                    s.span(M, 100.0, w - M, split - 32.0),
                    s.span(M, split + 40.0, w - M, foot - 32.0),
                    s.span(M, foot + 28.0, w - M, h - 40.0),
                )
            } else {
                let split = (w * 0.44).round();
                let foot = (h * 0.74).round();
                mark(s, M, h * 0.62);
                upright(s, split, M, h - M);
                hair(s, split + 56.0, foot, w - M);
                (
                    s.span(M, M, split - 40.0, h * 0.62 - 28.0),
                    s.span(split + 56.0, M, w - M, foot - 28.0),
                    s.span(split + 56.0, foot + 28.0, w - M, h - 40.0),
                )
            };
            s.text(title, 66.0, &i.text).bottom().bold(false);
            s.text(takeaways, 28.0, &i.text).spaced(1.3);
            s.text(next, 26.0, &i.accent);
        }
        _ => {}
    }
}
