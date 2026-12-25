//! Orchard: a friendly look. Heavy rounded headings on cream, large soft shapes with
//! generous corners and two warm accents.

use coursecraft_course::{Color, ThemeColorSlot as S};

use super::{Colors, MASTER, Pack, Sheet};

pub(super) static PACK: Pack = Pack {
    key: "orchard",
    name: "Orchard",
    about: "A friendly look: cream pages, soft rounded shapes and two warm accents.",
    heading: "Nunito",
    body: "Nunito",
    colors: Colors {
        background: "#FFF6E7",
        text: "#3D2A1E",
        background_2: "#FBE6C3",
        text_2: "#5E4636",
        accent: "#F59447",
        accent_2: "#9C2F53",
        accent_3: "#F6C453",
        accent_4: "#5E7A34",
        accent_5: "#C4532B",
        accent_6: "#7A4C86",
        link: "#8A3A12",
        visited_link: "#6E2F6A",
    },
    variants: [
        (
            "Plum",
            Colors {
                background: "#FCF4F2",
                text: "#35213A",
                background_2: "#F3E0E8",
                text_2: "#58405E",
                accent: "#F2A641",
                accent_2: "#6C2C78",
                accent_3: "#F08A8A",
                accent_4: "#47705A",
                accent_5: "#A8466B",
                accent_6: "#4D4E93",
                link: "#62267A",
                visited_link: "#7C2D4E",
            },
        ),
        (
            "Cherry",
            Colors {
                background: "#FFF5F0",
                text: "#3A1F1E",
                background_2: "#FDE0D6",
                text_2: "#623937",
                accent: "#FF9070",
                accent_2: "#A31F35",
                accent_3: "#FFC65C",
                accent_4: "#50753C",
                accent_5: "#C13B4A",
                accent_6: "#754A7C",
                link: "#951A30",
                visited_link: "#6D2A5E",
            },
        ),
        (
            "Dusk",
            Colors {
                background: "#2E1F27",
                text: "#FFF0DC",
                background_2: "#432F39",
                text_2: "#E5D0BF",
                accent: "#F9A45C",
                accent_2: "#F4A6BF",
                accent_3: "#F7CB62",
                accent_4: "#BCD390",
                accent_5: "#E98565",
                accent_6: "#D3AEE0",
                link: "#FFC79A",
                visited_link: "#E4BDEB",
            },
        ),
    ],
    draw,
};

/// Side margin.
const M: f32 = 72.0;
/// Where the text under a page title may start.
const BODY: f32 = 196.0;
/// The corner of a large card.
const R: f32 = 40.0;

struct Ink {
    text: Color,
    soft: Color,
    quiet: Color,
}

fn ink(s: &Sheet<'_>) -> Ink {
    Ink {
        text: s.slot(S::Text),
        soft: s.ink(S::Text2),
        quiet: s.slot(S::Background2),
    }
}

/// A small rounded stroke.
fn pill(s: &mut Sheet<'_>, slot: S, x: f32, y: f32, width: f32) {
    let color = s.slot(slot);
    s.round(&color, s.c.rect(x, y, width, 14.0), 7.0);
}

fn page_title(s: &mut Sheet<'_>, color: &Color) {
    let frame = s.span(M, 40.0, s.w - M, 144.0);
    s.text(frame, 48.0, color).bottom();
}

fn head(s: &mut Sheet<'_>) {
    pill(s, S::Accent, M, 158.0, 88.0);
    pill(s, S::Accent2, M + 100.0, 158.0, 14.0);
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
            let honey = s.slot(S::Accent3);
            s.quarter(&honey, s.c.rect(w - 72.0, 0.0, 72.0, 72.0), (1.0, 0.0));
            page_title(s, &i.text);
            s.text(s.span(M, BODY, w - M, h - 56.0), 28.0, &i.text)
                .spaced(1.2);
        }
        "cover-block" => {
            let berry = s.panel(S::Accent2);
            let honey = s.slot(S::Accent3);
            let (card, picture) = if tall {
                let split = (h * 0.46).round();
                (
                    s.span(28.0, split + 28.0, w - 28.0, h - 28.0),
                    s.span(0.0, 0.0, w, split),
                )
            } else {
                let split = (w * 0.56).round();
                (
                    s.span(28.0, 28.0, split - 28.0, h - 28.0),
                    s.span(split, 0.0, w, h),
                )
            };
            s.round(&berry.fill, card, 56.0);
            let (x0, y0, x1, y1) = (
                card.x + 48.0,
                card.y,
                card.x + card.w - 40.0,
                card.y + card.h,
            );
            s.disc(&honey, x0, y0 + 44.0, 72.0);
            let tangerine = s.slot(S::Accent);
            s.disc(&tangerine, x0 + 52.0, y0 + 80.0, 36.0);
            s.text(s.span(x0, y0 + 148.0, x1, y1 - 152.0), 66.0, &berry.text)
                .bottom();
            s.text(s.span(x0, y1 - 128.0, x1, y1 - 40.0), 25.0, &berry.text);
            s.picture(picture);
        }
        "cover-band" => {
            let tangerine = s.panel(S::Accent);
            let split = (h * if tall { 0.52 } else { 0.56 }).round();
            let picture = s.span(0.0, 0.0, w, split);
            s.block(&i.quiet, picture);
            let card = s.span(28.0, split + 24.0, w - 28.0, h - 28.0);
            s.round(&tangerine.fill, card, 48.0);
            if tall {
                let line = h * 0.82;
                s.text(s.span(M, split + 64.0, w - M, line), 58.0, &tangerine.text)
                    .bottom();
                s.text(
                    s.span(M, line + 20.0, w - M, h - 56.0),
                    25.0,
                    &tangerine.text,
                );
            } else {
                let edge = w * 0.64;
                s.text(
                    s.span(M, split + 48.0, edge - 24.0, h - 52.0),
                    52.0,
                    &tangerine.text,
                )
                .middle();
                s.text(
                    s.span(edge + 24.0, split + 56.0, w - M, h - 56.0),
                    24.0,
                    &tangerine.text,
                )
                .middle();
            }
            s.picture(picture);
        }
        "cover-type" => {
            let honey = s.slot(S::Accent3);
            let tangerine = s.slot(S::Accent);
            let berry = s.slot(S::Accent2);
            let (title, subtitle) = if tall {
                let d = (w * 0.62).min(h * 0.35);
                s.quarter(&honey, s.c.rect(w - d, h - d, d, d), (1.0, 1.0));
                s.disc(&tangerine, M, h - 200.0, 112.0);
                s.disc(&berry, M + 132.0, h - 140.0, 52.0);
                (
                    s.span(M, 96.0, w - M, h * 0.46),
                    s.span(M, h * 0.46 + 36.0, w - M, h - d - 24.0),
                )
            } else {
                let d = (h * 0.62).min(w * 0.34);
                s.quarter(&honey, s.c.rect(w - d, h - d, d, d), (1.0, 1.0));
                s.disc(&tangerine, w - 250.0, 72.0, 150.0);
                s.disc(&berry, w - 130.0, 214.0, 58.0);
                (
                    s.span(M, 96.0, w * 0.64, h * 0.66),
                    s.span(M, h * 0.66 + 40.0, w * 0.6, h - 56.0),
                )
            };
            pill(s, S::Accent, M, subtitle.y - 26.0, 120.0);
            s.text(title, 88.0, &i.text).bottom();
            s.text(subtitle, 28.0, &i.soft);
        }
        "section-fill" => {
            let berry = s.panel(S::Accent2);
            s.block(&berry.fill, s.page());
            let tangerine = s.slot(S::Accent);
            let honey = s.slot(S::Accent3);
            let d = if tall {
                (w * 0.7).min(h * 0.4)
            } else {
                h * 0.66
            };
            s.quarter(&tangerine, s.c.rect(w - d, 0.0, d, d), (1.0, 0.0));
            let (dx, dy) = if tall {
                (M, 120.0)
            } else {
                (w - d - 40.0, 56.0)
            };
            s.disc(&honey, dx, dy, 88.0);
            let right = if tall { w - M } else { w - d - 16.0 };
            let top = if tall { d + 40.0 } else { h * 0.3 };
            s.text(s.span(M, top, right, h - 248.0), 76.0, &berry.text)
                .bottom();
            let white = berry.text.clone();
            s.round(&white, s.c.rect(M, h - 226.0, 88.0, 14.0), 7.0);
            s.text(s.span(M, h - 194.0, w - M, h - 32.0), 28.0, &berry.text);
        }
        "section-number" => {
            let tangerine = s.panel(S::Accent);
            let honey = s.slot(S::Accent3);
            let (disc, left, top, bottom) = if tall {
                let d = (w * 0.72).min(h * 0.42);
                ((w * 0.14, 56.0, d), M, d + 112.0, h - M)
            } else {
                let d = (h * 0.76).min(w * 0.42);
                ((M, (h - d) * 0.5, d), M + d + 72.0, M, h - M)
            };
            let (x, y, d) = disc;
            s.disc(&honey, x + d * 0.76, y, d * 0.24);
            s.disc(&tangerine.fill, x, y, d);
            let line = top + (bottom - top) * 0.55;
            pill(s, S::Accent2, left, line, 88.0);
            let inset = d * 0.17;
            s.text(
                s.span(x + inset, y + inset, x + d - inset, y + d - inset),
                d * 0.46,
                &tangerine.text,
            )
            .centred()
            .middle();
            s.text(s.span(left, top, w - M, line - 20.0), 58.0, &i.text)
                .bottom();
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
            let words = s.ink_on(S::Text, &i.quiet);
            let (card, title, body) = if tall {
                let split = (h * 0.3).round();
                (
                    s.span(24.0, 24.0, w - 24.0, split),
                    s.span(M, 124.0, w - M, split - 24.0),
                    s.span(M, split + 40.0, w - M, h - M),
                )
            } else {
                let split = (w * 0.36).round();
                (
                    s.span(24.0, 24.0, split, h - 24.0),
                    s.span(64.0, 136.0, split - 32.0, h - 64.0),
                    s.span(split + 56.0, 64.0, w - M, h - 48.0),
                )
            };
            s.round(&i.quiet, card, R);
            let tangerine = s.slot(S::Accent);
            s.disc(&tangerine, card.x + 40.0, card.y + 36.0, 44.0);
            s.text(title, 46.0, &words);
            s.text(body, 28.0, &i.text).spaced(1.3);
        }
        "text-panel" => {
            head(s);
            let words = s.ink_on(S::Text, &i.quiet);
            s.round(&i.quiet, s.span(40.0, BODY, w - 40.0, h - 32.0), R);
            page_title(s, &i.text);
            s.text(s.span(M + 16.0, BODY + 40.0, w - M, h - 64.0), 28.0, &words)
                .spaced(1.3);
        }
        "two-cards" | "three-cards" => {
            let n: u8 = if s.key == "three-cards" { 3 } else { 2 };
            head(s);
            let words = s.ink_on(S::Text, &i.quiet);
            let cells = s.cells(n, (48.0, BODY, w - 48.0, h - 36.0), 24.0);
            for (&(x0, y0, x1, y1), slot) in cells.iter().zip([S::Accent, S::Accent2, S::Accent3]) {
                s.round(&i.quiet, s.span(x0, y0, x1, y1), R);
                pill(s, slot, x0 + 36.0, y0 + 30.0, 56.0);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                let pad = if n == 3 { 32.0 } else { 36.0 };
                s.text(
                    s.span(x0 + pad, y0 + 62.0, x1 - pad, y1 - 24.0),
                    26.0,
                    &words,
                )
                .spaced(1.2);
            }
        }
        "two-columns" => {
            head(s);
            let cells = s.cells(2, (M, BODY + 12.0, w - M, h - 56.0), 104.0);
            let dots = [S::Accent, S::Accent3, S::Accent2];
            for (n, slot) in dots.into_iter().enumerate() {
                let color = s.slot(slot);
                let step = 32.0 * (n as f32 - 1.0);
                if tall {
                    let y = cells.first().map_or(0.0, |c| c.3) + 43.0;
                    s.disc(&color, w * 0.5 - 8.0 + step, y, 16.0);
                } else {
                    s.disc(&color, w * 0.5 - 8.0, BODY + 56.0 + step, 16.0);
                }
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.text(s.span(x0, y0, x1, y1), 28.0, &i.text).spaced(1.25);
            }
        }
        "compare" => {
            head(s);
            let quiet_words = s.ink_on(S::Text, &i.quiet);
            let berry = s.panel(S::Accent2);
            let cells = s.cells(2, (40.0, BODY, w - 40.0, h - 32.0), 20.0);
            for (n, &(x0, y0, x1, y1)) in cells.iter().enumerate() {
                let fill = if n == 0 { &i.quiet } else { &berry.fill };
                s.round(fill, s.span(x0, y0, x1, y1), R);
            }
            page_title(s, &i.text);
            for (n, (x0, y0, x1, y1)) in cells.into_iter().enumerate() {
                let words = if n == 0 { &quiet_words } else { &berry.text };
                s.text(
                    s.span(x0 + 40.0, y0 + 24.0, x1 - 40.0, y0 + 76.0),
                    34.0,
                    words,
                )
                .middle();
                s.text(
                    s.span(x0 + 40.0, y0 + 96.0, x1 - 40.0, y1 - 24.0),
                    26.0,
                    words,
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
            let honey = s.slot(S::Accent3);
            let (picture, left, top) = if tall {
                (s.span(0.0, 0.0, w, h * 0.46), M, h * 0.46)
            } else {
                (s.span(0.0, 0.0, w * 0.46, h), w * 0.46 + 64.0, 0.0)
            };
            s.quarter(
                &honey,
                s.c.rect(w - 104.0, h - 104.0, 104.0, 104.0),
                (1.0, 1.0),
            );
            let line = top + (h - top) * 0.42;
            pill(s, S::Accent, left, line, 88.0);
            s.text(s.span(left, top + 40.0, w - M, line - 20.0), 50.0, &i.text)
                .bottom();
            s.text(
                s.span(left, line + 40.0, w - M - 40.0, h - 56.0),
                27.0,
                &i.soft,
            )
            .spaced(1.25);
            s.picture(picture);
        }
        "picture-top" => {
            let split = (h * if tall { 0.5 } else { 0.58 }).round();
            s.round(&i.quiet, s.span(28.0, 28.0, w - 28.0, split), R);
            let picture = s.span(60.0, 52.0, w - 60.0, split - 24.0);
            if tall {
                let line = split + (h - split) * 0.4;
                pill(s, S::Accent, M, split + 36.0, 88.0);
                s.text(s.span(M, split + 68.0, w - M, line), 44.0, &i.text);
                s.text(s.span(M, line + 20.0, w - M, h - 48.0), 25.0, &i.soft);
            } else {
                let edge = w * 0.42;
                pill(s, S::Accent, M, split + 32.0, 88.0);
                s.text(
                    s.span(M, split + 58.0, edge - 24.0, h - 24.0),
                    40.0,
                    &i.text,
                );
                s.text(
                    s.span(edge + 24.0, split + 34.0, w - M, h - 28.0),
                    25.0,
                    &i.soft,
                )
                .spaced(1.2);
            }
            s.picture(picture);
        }
        "picture-full" => {
            let berry = s.panel(S::Accent2);
            let paper = s.c.background.clone();
            let right = if tall { w - 32.0 } else { w * 0.58 };
            let top = (h * if tall { 0.56 } else { 0.46 }).round();
            let line = (h * if tall { 0.76 } else { 0.73 }).round();
            s.block(&i.quiet, s.page());
            s.picture(s.page());
            s.text(s.span(32.0, top, right, line), 48.0, &berry.text)
                .bottom()
                .filled(&berry.fill, (44.0, 28.0, 36.0, 22.0));
            s.text(s.span(32.0, line, right, h - 32.0), 25.0, &i.text)
                .filled(&paper, (44.0, 22.0, 36.0, 20.0));
        }
        "picture-pair" => {
            head(s);
            let words = s.ink_on(S::Text, &i.quiet);
            let cells = s.cells(2, (48.0, BODY - 4.0, w - 48.0, h - 24.0), 24.0);
            for &(x0, y0, x1, y1) in &cells {
                s.round(&i.quiet, s.span(x0, y0, x1, y1), R);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.picture(s.span(x0 + 20.0, y0 + 20.0, x1 - 20.0, y1 - 92.0));
                s.text(
                    s.span(x0 + 32.0, y1 - 76.0, x1 - 32.0, y1 - 14.0),
                    23.0,
                    &words,
                )
                .centred();
            }
        }
        "quote" => {
            let words = s.ink_on(S::Text, &i.quiet);
            let name = s.ink_on(S::Accent2, &i.quiet);
            let tangerine = s.panel(S::Accent);
            let card = s.span(48.0, 88.0, w - 48.0, h - 40.0);
            s.round(&i.quiet, card, 64.0);
            s.disc(&tangerine.fill, w * 0.5 - 56.0, 36.0, 112.0);
            let shape = super::super::layouts::quote_mark();
            for x in [w * 0.5 - 34.0, w * 0.5 + 4.0] {
                s.poly(&tangerine.text, s.c.rect(x, 70.0, 30.0, 46.0), &shape);
            }
            s.text(
                s.span(M + 56.0, 180.0, w - M - 56.0, h - 168.0),
                54.0,
                &words,
            )
            .centred()
            .middle()
            .bold(true);
            s.text(
                s.span(M + 32.0, h - 144.0, w - M - 32.0, h - 64.0),
                26.0,
                &name,
            )
            .centred()
            .middle()
            .bold(true);
        }
        "big-number" => {
            let berry = s.panel(S::Accent2);
            let honey = s.slot(S::Accent3);
            let tangerine = s.slot(S::Accent);
            let (x, y, d, left, top) = if tall {
                let d = (w * 0.78).min(h * 0.44);
                (w * 0.11, 48.0, d, M, d + 96.0)
            } else {
                let d = (h * 0.84).min(w * 0.46);
                (48.0, (h - d) * 0.5, d, d + 112.0, M)
            };
            s.disc(&berry.fill, x, y, d);
            s.disc(&tangerine, x + d * 0.84, y, d * 0.16);
            s.disc(&honey, x, y + d * 0.84, d * 0.12);
            let line = top + (h - M - top) * 0.6;
            pill(s, S::Accent, left, line, 88.0);
            let inset = d * 0.16;
            s.text(
                s.span(x + inset, y + inset, x + d - inset, y + d - inset),
                d * 0.3,
                &berry.text,
            )
            .centred()
            .middle();
            s.text(s.span(left, top, w - M, line - 20.0), 52.0, &i.text)
                .bottom();
            s.text(s.span(left, line + 36.0, w - M, h - 40.0), 25.0, &i.soft);
        }
        "steps-three" | "steps-four" => {
            let n: u8 = if s.key == "steps-four" { 4 } else { 3 };
            head(s);
            let tangerine = s.panel(S::Accent);
            let words = s.ink_on(S::Text, &i.quiet);
            let cells = s.cells(n, (40.0, BODY, w - 40.0, h - 32.0), 16.0);
            let parts: Vec<_> = cells
                .iter()
                .map(|&(x0, y0, x1, y1)| {
                    if tall {
                        let split = x0 + (x1 - x0) * 0.38;
                        (
                            (x0 + 14.0, y0 + 14.0, split, y1 - 14.0),
                            (split + 16.0, y0 + 12.0, x1 - 20.0, y1 - 12.0),
                        )
                    } else {
                        (
                            (x0 + 14.0, y0 + 14.0, x1 - 14.0, y0 + 110.0),
                            (x0 + 24.0, y0 + 134.0, x1 - 24.0, y1 - 20.0),
                        )
                    }
                })
                .collect();
            for (&(x0, y0, x1, y1), &(top, _)) in cells.iter().zip(&parts) {
                s.round(&i.quiet, s.span(x0, y0, x1, y1), 36.0);
                s.round(&tangerine.fill, s.span(top.0, top.1, top.2, top.3), 26.0);
            }
            page_title(s, &i.text);
            for (top, body) in parts {
                s.text(
                    s.span(top.0 + 12.0, top.1 + 8.0, top.2 - 12.0, top.3 - 8.0),
                    30.0,
                    &tangerine.text,
                )
                .centred()
                .middle();
                let put = s.text(s.span(body.0, body.1, body.2, body.3), 23.0, &words);
                // Never centred: the words under a step are often a list.
                if tall {
                    put.middle();
                }
                put.spaced(1.2);
            }
        }
        "closing" => {
            let tangerine = s.panel(S::Accent);
            let words = s.ink_on(S::Text, &i.quiet);
            let honey = s.slot(S::Accent3);
            let (title, card, foot) = if tall {
                let split = (h * 0.34).round();
                let foot = (h * 0.78).round();
                s.quarter(&honey, s.c.rect(w - 150.0, 0.0, 150.0, 150.0), (1.0, 0.0));
                (
                    s.span(M, 168.0, w - M, split - 32.0),
                    s.span(28.0, split, w - 28.0, foot),
                    s.span(28.0, foot + 20.0, w - 28.0, h - 28.0),
                )
            } else {
                let split = (w * 0.44).round();
                let foot = (h * 0.7).round();
                s.quarter(&honey, s.c.rect(0.0, h - 190.0, 190.0, 190.0), (0.0, 1.0));
                (
                    s.span(M, 96.0, split - 32.0, h - 232.0),
                    s.span(split, 28.0, w - 28.0, foot),
                    s.span(split, foot + 20.0, w - 28.0, h - 28.0),
                )
            };
            pill(s, S::Accent2, M, title.y + title.h + 14.0, 88.0);
            s.round(&i.quiet, card, R);
            s.round(&tangerine.fill, foot, R);
            s.text(title, 70.0, &i.text).bottom();
            s.text(
                s.span(
                    card.x + 44.0,
                    card.y + 36.0,
                    card.x + card.w - 36.0,
                    card.y + card.h - 24.0,
                ),
                28.0,
                &words,
            )
            .spaced(1.3);
            s.text(
                s.span(
                    foot.x + 44.0,
                    foot.y + 24.0,
                    foot.x + foot.w - 36.0,
                    foot.y + foot.h - 24.0,
                ),
                27.0,
                &tangerine.text,
            )
            .middle()
            .bold(true);
        }
        _ => {}
    }
}
