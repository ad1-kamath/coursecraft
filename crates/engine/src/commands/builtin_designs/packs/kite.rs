//! Kite: a playful geometric look. Triangles and slanted fields cut from the edges of a
//! white page in three bright accents.

use coursecraft_course::{Color, ThemeColorSlot as S};

use super::{Colors, MASTER, Pack, Sheet};

pub(super) static PACK: Pack = Pack {
    key: "kite",
    name: "Kite",
    about: "A playful look: triangles and slanted fields in three bright colours on white.",
    heading: "Poppins",
    body: "Inter",
    colors: Colors {
        background: "#FFFFFF",
        text: "#1D1B38",
        background_2: "#F0F2FF",
        text_2: "#4B4A68",
        accent: "#2F4FE0",
        accent_2: "#FF6F61",
        accent_3: "#FFC43D",
        accent_4: "#17A589",
        accent_5: "#9B59D0",
        accent_6: "#E5488F",
        link: "#2340B8",
        visited_link: "#6B2FA0",
    },
    variants: [
        (
            "Lagoon",
            Colors {
                background: "#FFFFFF",
                text: "#10282C",
                background_2: "#ECF7F6",
                text_2: "#3F5C60",
                accent: "#08737A",
                accent_2: "#FF7FAE",
                accent_3: "#C6E549",
                accent_4: "#3D6FD6",
                accent_5: "#F59B23",
                accent_6: "#7A56C2",
                link: "#075E72",
                visited_link: "#62348C",
            },
        ),
        (
            "Berry",
            Colors {
                background: "#FFFDFB",
                text: "#2A1433",
                background_2: "#F7EEFB",
                text_2: "#564061",
                accent: "#8026B8",
                accent_2: "#FF8B3D",
                accent_3: "#4FD6C8",
                accent_4: "#D63384",
                accent_5: "#3A62D8",
                accent_6: "#F2B705",
                link: "#6D1FA3",
                visited_link: "#8A1F58",
            },
        ),
        (
            "Midnight",
            Colors {
                background: "#15142A",
                text: "#F5F4FF",
                background_2: "#242245",
                text_2: "#C9C7E4",
                accent: "#9AAAFF",
                accent_2: "#FF8478",
                accent_3: "#FFCB52",
                accent_4: "#53D3B5",
                accent_5: "#C9A0F0",
                accent_6: "#FF8BBB",
                link: "#B5C4FF",
                visited_link: "#DDB8FF",
            },
        ),
    ],
    draw,
};

/// Side margin.
const M: f32 = 72.0;
/// Where the text under a page title may start.
const BODY: f32 = 192.0;

/// Right-angled triangles, by the corner of their right angle.
const TOP_LEFT: [(f32, f32); 3] = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)];
const TOP_RIGHT: [(f32, f32); 3] = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)];
const BOTTOM_LEFT: [(f32, f32); 3] = [(0.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
const BOTTOM_RIGHT: [(f32, f32); 3] = [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];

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

fn tri(s: &mut Sheet<'_>, slot: S, x: f32, y: f32, w: f32, h: f32, shape: &[(f32, f32); 3]) {
    let color = s.slot(slot);
    s.poly(&color, s.c.rect(x, y, w, h), shape);
}

/// The kite's tail in the top far corner of a page.
fn corner(s: &mut Sheet<'_>) {
    let w = s.w;
    tri(s, S::Accent, w - 132.0, 0.0, 132.0, 132.0, &TOP_RIGHT);
    tri(s, S::Accent2, w - 204.0, 0.0, 72.0, 72.0, &TOP_RIGHT);
    tri(s, S::Accent3, w - 56.0, 132.0, 56.0, 56.0, &TOP_RIGHT);
}

fn page_title(s: &mut Sheet<'_>, color: &Color) {
    let right = if s.tall { s.w - 160.0 } else { s.w - 224.0 };
    let frame = s.span(M, 48.0, right, 152.0);
    s.text(frame, 42.0, color).bottom();
}

fn draw(s: &mut Sheet<'_>) {
    openers(s);
    pages(s);
    features(s);
    endings(s);
}

/// The master, the covers and the section breaks.
fn openers(s: &mut Sheet<'_>) {
    let i = ink(s);
    let (w, h, tall) = (s.w, s.h, s.tall);
    match s.key {
        MASTER => {
            corner(s);
            tri(s, S::Accent3, 0.0, h - 40.0, 40.0, 40.0, &BOTTOM_LEFT);
            page_title(s, &i.text);
            s.text(s.span(M, BODY + 8.0, w - M, h - 48.0), 26.0, &i.text)
                .spaced(1.2);
        }
        "cover-block" => {
            let p = s.panel(S::Accent);
            let coral = s.slot(S::Accent2);
            let (picture, title, subtitle) = if tall {
                let split = (h * 0.45).round();
                let frame = s.span(0.0, split, w, h);
                s.poly(
                    &p.fill,
                    frame,
                    &[(0.0, 0.12), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
                );
                tri(
                    s,
                    S::Accent2,
                    0.0,
                    split,
                    w * 0.5,
                    frame.h * 0.06,
                    &TOP_LEFT,
                );
                (
                    s.span(0.0, 0.0, w, split),
                    s.span(M, split + 120.0, w - M, h - 232.0),
                    s.span(M, h - 200.0, w - M, h - M),
                )
            } else {
                let split = (w * 0.56).round();
                let frame = s.span(0.0, 0.0, split, h);
                s.poly(
                    &p.fill,
                    frame,
                    &[(0.0, 0.0), (1.0, 0.0), (0.82, 1.0), (0.0, 1.0)],
                );
                let wedge = s.span(split * 0.82, h * 0.6, split, h);
                s.poly(&coral, wedge, &BOTTOM_RIGHT);
                (
                    s.span(split, 0.0, w, h),
                    s.span(M, 96.0, split * 0.79, h - 208.0),
                    s.span(M, h - 168.0, split * 0.76, h - 40.0),
                )
            };
            tri(s, S::Accent3, M, title.y - 56.0, 40.0, 40.0, &BOTTOM_LEFT);
            s.text(title, 58.0, &p.text).bottom();
            s.text(subtitle, 23.0, &p.text);
            s.picture(picture);
        }
        "cover-band" => {
            let split = (h * if tall { 0.54 } else { 0.6 }).round();
            let picture = s.span(0.0, 0.0, w, split);
            s.block(&i.quiet, picture);
            let sun = s.slot(S::Accent3);
            s.rule(&sun, 0.0, split, w, split + 14.0);
            tri(
                s,
                S::Accent,
                w - 176.0,
                h - 176.0,
                176.0,
                176.0,
                &BOTTOM_RIGHT,
            );
            tri(
                s,
                S::Accent2,
                w - 232.0,
                h - 56.0,
                56.0,
                56.0,
                &BOTTOM_RIGHT,
            );
            if tall {
                let line = h * 0.78;
                s.text(s.span(M, split + 56.0, w - M, line), 46.0, &i.text)
                    .bottom();
                s.text(
                    s.span(M, line + 24.0, w - M - 176.0, h - 32.0),
                    23.0,
                    &i.soft,
                );
            } else {
                s.text(s.span(M, split + 36.0, w - 256.0, h - 104.0), 46.0, &i.text)
                    .bottom();
                s.text(s.span(M, h - 84.0, w - 256.0, h - 20.0), 22.0, &i.soft);
            }
            s.picture(picture);
        }
        "cover-type" => {
            let p = s.panel(S::Accent);
            let (title, subtitle) = if tall {
                let frame = s.span(0.0, h * 0.68, w, h);
                s.poly(
                    &p.fill,
                    frame,
                    &[(0.0, 0.45), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
                );
                tri(
                    s,
                    S::Accent2,
                    0.0,
                    h * 0.68,
                    w * 0.4,
                    frame.h * 0.45,
                    &BOTTOM_LEFT,
                );
                tri(s, S::Accent3, w - 140.0, 0.0, 140.0, 140.0, &TOP_RIGHT);
                (
                    s.span(M, 160.0, w - M, h * 0.52),
                    s.span(M, h * 0.52 + 40.0, w - M, h * 0.68 - 16.0),
                )
            } else {
                let frame = s.span(w * 0.6, 0.0, w, h);
                s.poly(
                    &p.fill,
                    frame,
                    &[(0.5, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
                );
                tri(
                    s,
                    S::Accent2,
                    w * 0.6,
                    h * 0.5,
                    frame.w * 0.25,
                    h * 0.5,
                    &BOTTOM_RIGHT,
                );
                tri(
                    s,
                    S::Accent3,
                    w * 0.8 - 128.0,
                    0.0,
                    128.0,
                    128.0,
                    &TOP_RIGHT,
                );
                (
                    s.span(M, 112.0, w * 0.6 - 32.0, h * 0.66),
                    s.span(M, h * 0.66 + 40.0, w * 0.55, h - 56.0),
                )
            };
            let accent = s.slot(S::Accent);
            s.rule(&accent, M, subtitle.y - 22.0, M + 72.0, subtitle.y - 12.0);
            s.text(title, 68.0, &i.text).bottom();
            s.text(subtitle, 25.0, &i.soft);
        }
        "section-fill" => {
            let p = s.panel(S::Accent);
            s.block(&p.fill, s.page());
            let d = if tall {
                (w * 0.66).min(h * 0.36)
            } else {
                h * 0.7
            };
            tri(s, S::Accent2, w - d, h - d, d, d, &BOTTOM_RIGHT);
            tri(
                s,
                S::Accent3,
                w - d * 0.6,
                0.0,
                d * 0.6,
                d * 0.6,
                &TOP_RIGHT,
            );
            let (right, bottom) = if tall {
                (w - M, h - d - 24.0)
            } else {
                (w - d - 8.0, h - 168.0)
            };
            let top = if tall { d * 0.6 + 40.0 } else { 120.0 };
            s.text(s.span(M, top, right, bottom - 112.0), 66.0, &p.text)
                .bottom();
            s.text(
                s.span(M, bottom - 80.0, right, bottom + 40.0),
                25.0,
                &p.text,
            );
        }
        "section-number" => {
            let p = s.panel(S::Accent2);
            let (number, left, top) = if tall {
                let split = (h * 0.46).round();
                s.poly(
                    &p.fill,
                    s.span(0.0, 0.0, w, split),
                    &[(0.0, 0.0), (1.0, 0.0), (1.0, 0.84), (0.0, 1.0)],
                );
                (s.span(M, 64.0, w - M, split * 0.78), M, split + 40.0)
            } else {
                let split = (w * 0.46).round();
                s.poly(
                    &p.fill,
                    s.span(0.0, 0.0, split, h),
                    &[(0.0, 0.0), (1.0, 0.0), (0.8, 1.0), (0.0, 1.0)],
                );
                (s.span(48.0, M, split * 0.76, h - M), split + 48.0, M)
            };
            tri(s, S::Accent3, 0.0, 0.0, 112.0, 112.0, &TOP_LEFT);
            tri(
                s,
                S::Accent,
                w - 120.0,
                h - 120.0,
                120.0,
                120.0,
                &BOTTOM_RIGHT,
            );
            let line = top + (h - M - top) * 0.55;
            s.text(number, 230.0, &p.text).centred().middle();
            let accent = s.slot(S::Accent);
            s.rule(&accent, left, line, left + 72.0, line + 10.0);
            s.text(s.span(left, top, w - M, line - 24.0), 50.0, &i.text)
                .bottom();
            s.text(
                s.span(left, line + 34.0, w - 140.0, h - 48.0),
                24.0,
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
            let p = s.panel(S::Accent);
            let (title, body) = if tall {
                let split = (h * 0.32).round();
                s.poly(
                    &p.fill,
                    s.span(0.0, 0.0, w, split),
                    &[(0.0, 0.0), (1.0, 0.0), (1.0, 0.82), (0.0, 1.0)],
                );
                tri(
                    s,
                    S::Accent2,
                    w - 120.0,
                    split * 0.82,
                    120.0,
                    64.0,
                    &TOP_RIGHT,
                );
                (
                    s.span(M, M, w - M, split * 0.76),
                    s.span(M, split + 72.0, w - M, h - M),
                )
            } else {
                let split = (w * 0.4).round();
                s.poly(
                    &p.fill,
                    s.span(0.0, 0.0, split, h),
                    &[(0.0, 0.0), (1.0, 0.0), (0.84, 1.0), (0.0, 1.0)],
                );
                let sun = s.span(split * 0.84, h - 160.0, split * 0.84 + 112.0, h);
                let color = s.slot(S::Accent3);
                s.poly(&color, sun, &BOTTOM_LEFT);
                (
                    s.span(56.0, 112.0, split * 0.8, h - M),
                    s.span(split + 56.0, 80.0, w - M, h - 56.0),
                )
            };
            tri(
                s,
                S::Accent3,
                title.x,
                title.y - 56.0,
                40.0,
                40.0,
                &BOTTOM_LEFT,
            );
            let put = s.text(title, 44.0, &p.text);
            if tall {
                put.bottom();
            }
            s.text(body, 26.0, &i.text).spaced(1.3);
        }
        "text-panel" => {
            corner(s);
            let words = s.ink_on(S::Text, &i.quiet);
            let panel = s.span(48.0, BODY, w - 48.0, h - 32.0);
            let cut = 88.0;
            s.poly(
                &i.quiet,
                panel,
                &[
                    (0.0, 0.0),
                    (1.0 - cut / panel.w, 0.0),
                    (1.0, cut / panel.h),
                    (1.0, 1.0),
                    (0.0, 1.0),
                ],
            );
            tri(
                s,
                S::Accent2,
                panel.x,
                panel.y + panel.h - 56.0,
                56.0,
                56.0,
                &BOTTOM_LEFT,
            );
            page_title(s, &i.text);
            s.text(
                s.span(M + 32.0, BODY + 36.0, w - 144.0, h - 80.0),
                27.0,
                &words,
            )
            .spaced(1.3);
        }
        "two-cards" | "three-cards" => {
            let n: u8 = if s.key == "three-cards" { 3 } else { 2 };
            corner(s);
            let words = s.ink_on(S::Text, &i.quiet);
            let cells = s.cells(n, (48.0, BODY, w - 48.0, h - 32.0), 24.0);
            for (&(x0, y0, x1, y1), slot) in cells.iter().zip([S::Accent, S::Accent2, S::Accent3]) {
                let card = s.span(x0, y0, x1, y1);
                s.poly(
                    &i.quiet,
                    card,
                    &[
                        (0.0, 0.0),
                        (1.0 - 56.0 / card.w, 0.0),
                        (1.0, 56.0 / card.h),
                        (1.0, 1.0),
                        (0.0, 1.0),
                    ],
                );
                tri(s, slot, x1 - 56.0, y0, 56.0, 56.0, &BOTTOM_LEFT);
                let color = s.slot(slot);
                s.rule(&color, x0 + 32.0, y0 + 30.0, x0 + 80.0, y0 + 40.0);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.text(
                    s.span(x0 + 32.0, y0 + 62.0, x1 - 32.0, y1 - 20.0),
                    24.0,
                    &words,
                )
                .spaced(1.2);
            }
        }
        "two-columns" => {
            corner(s);
            let cells = s.cells(2, (M, BODY + 16.0, w - M, h - 48.0), 112.0);
            let coral = s.slot(S::Accent2);
            // One leaning stroke between the columns.
            if tall {
                let y = cells.first().map_or(0.0, |c| c.3) + 40.0;
                let slash = [(0.0, 1.0), (0.04, 0.0), (1.0, 0.0), (0.96, 1.0)];
                s.poly(&coral, s.span(M, y + 16.0, w - M, y + 28.0), &slash);
            } else {
                let x = w * 0.5;
                let slash = [(0.82, 0.0), (1.0, 0.0), (0.18, 1.0), (0.0, 1.0)];
                s.poly(
                    &coral,
                    s.span(x - 30.0, BODY + 16.0, x + 20.0, h - 48.0),
                    &slash,
                );
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.text(s.span(x0, y0, x1, y1), 26.0, &i.text).spaced(1.25);
            }
        }
        "compare" => {
            corner(s);
            let words = s.ink_on(S::Text, &i.quiet);
            let p = s.panel(S::Accent);
            let cells = s.cells(2, (40.0, BODY, w - 40.0, h - 32.0), 16.0);
            if let [a, b] = cells[..] {
                let (first, second) = (s.span(a.0, a.1, a.2, a.3), s.span(b.0, b.1, b.2, b.3));
                if tall {
                    s.block(&i.quiet, first);
                    s.block(&p.fill, second);
                } else {
                    let lean = 40.0 / first.w;
                    s.poly(
                        &i.quiet,
                        first,
                        &[(0.0, 0.0), (1.0, 0.0), (1.0 - lean, 1.0), (0.0, 1.0)],
                    );
                    let second = s.span(b.0 - 40.0, b.1, b.2, b.3);
                    let lean = 40.0 / second.w;
                    s.poly(
                        &p.fill,
                        second,
                        &[(lean, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
                    );
                }
            }
            page_title(s, &i.text);
            for (n, (x0, y0, x1, y1)) in cells.into_iter().enumerate() {
                let words = if n == 0 { &words } else { &p.text };
                let (left, right) = match (tall, n) {
                    (false, 0) => (x0 + 32.0, x1 - 56.0),
                    (false, _) => (x0 + 24.0, x1 - 32.0),
                    (true, _) => (x0 + 32.0, x1 - 32.0),
                };
                s.text(s.span(left, y0 + 24.0, right, y0 + 76.0), 32.0, words)
                    .middle();
                s.text(s.span(left, y0 + 96.0, right, y1 - 20.0), 24.0, words)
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
            let sun = s.slot(S::Accent3);
            let (picture, left, top) = if tall {
                let split = (h * 0.46).round();
                s.rule(&sun, 0.0, split, w, split + 14.0);
                (s.span(0.0, 0.0, w, split), M, split + 14.0)
            } else {
                let split = (w * 0.5).round();
                s.poly(
                    &sun,
                    s.span(split - 72.0, 0.0, split, h),
                    &[(0.75, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
                );
                (s.span(split, 0.0, w, h), M, 0.0)
            };
            let right = if tall { w - M } else { w * 0.5 - 88.0 };
            tri(s, S::Accent, 0.0, h - 72.0, 72.0, 72.0, &BOTTOM_LEFT);
            tri(s, S::Accent2, 0.0, top, 64.0, 64.0, &TOP_LEFT);
            let line = top + (h - top) * 0.42;
            let accent = s.slot(S::Accent);
            s.rule(&accent, left, line, left + 72.0, line + 10.0);
            s.text(s.span(left, top + 72.0, right, line - 24.0), 44.0, &i.text)
                .bottom();
            s.text(s.span(left, line + 36.0, right, h - 88.0), 25.0, &i.soft)
                .spaced(1.25);
            s.picture(picture);
        }
        "picture-top" => {
            let split = (h * if tall { 0.5 } else { 0.56 }).round();
            let picture = s.span(0.0, 0.0, w, split);
            s.block(&i.quiet, picture);
            tri(
                s,
                S::Accent2,
                w - 120.0,
                h - 120.0,
                120.0,
                120.0,
                &BOTTOM_RIGHT,
            );
            tri(s, S::Accent3, 0.0, split, 56.0, 56.0, &TOP_LEFT);
            let accent = s.slot(S::Accent);
            s.rule(&accent, 0.0, split, w * 0.4, split + 12.0);
            if tall {
                let line = split + (h - split) * 0.42;
                s.text(s.span(M, split + 56.0, w - M, line), 40.0, &i.text);
                s.text(s.span(M, line + 20.0, w - 136.0, h - 40.0), 23.0, &i.soft);
            } else {
                let edge = w * 0.42;
                s.text(
                    s.span(M, split + 48.0, edge - 24.0, h - 28.0),
                    36.0,
                    &i.text,
                );
                s.text(
                    s.span(edge + 24.0, split + 44.0, w - 136.0, h - 28.0),
                    23.0,
                    &i.soft,
                )
                .spaced(1.2);
            }
            s.picture(picture);
        }
        "picture-full" => {
            let p = s.panel(S::Accent);
            let paper = s.c.background.clone();
            let right = if tall { w } else { w * 0.58 };
            let top = (h * if tall { 0.54 } else { 0.44 }).round();
            let line = (h * if tall { 0.76 } else { 0.73 }).round();
            s.block(&i.quiet, s.page());
            s.picture(s.page());
            s.text(s.span(0.0, top, right, line), 44.0, &p.text)
                .bottom()
                .filled(&p.fill, (M, 28.0, 40.0, 22.0));
            s.text(s.span(0.0, line, right, h), 23.0, &i.text)
                .filled(&paper, (M, 24.0, 40.0, 32.0));
        }
        "picture-pair" => {
            corner(s);
            let cells = s.cells(2, (48.0, BODY, w - 48.0, h - 24.0), 24.0);
            for (&(x0, y0, x1, y1), slot) in cells.iter().zip([S::Accent, S::Accent2]) {
                s.block(&i.quiet, s.span(x0, y0, x1, y1 - 80.0));
                tri(s, slot, x0, y1 - 68.0, 44.0, 44.0, &TOP_LEFT);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.picture(s.span(x0, y0, x1, y1 - 80.0));
                s.text(s.span(x0 + 56.0, y1 - 66.0, x1, y1), 21.0, &i.soft);
            }
        }
        "quote" => {
            let d = if tall { (w * 0.4).min(h * 0.24) } else { 232.0 };
            tri(s, S::Accent2, 0.0, 0.0, d, d, &TOP_LEFT);
            tri(s, S::Accent, w - d, h - d, d, d, &BOTTOM_RIGHT);
            tri(
                s,
                S::Accent3,
                w - 72.0,
                h - d - 72.0,
                72.0,
                72.0,
                &BOTTOM_RIGHT,
            );
            let sun = s.slot(S::Accent3);
            let drop = super::super::layouts::quote_mark();
            let top = if tall { d + 32.0 } else { 80.0 };
            for x in [w * 0.5 - 52.0, w * 0.5 + 8.0] {
                s.poly(&sun, s.c.rect(x, top, 44.0, 72.0), &drop);
            }
            let line = h - if tall { d + 88.0 } else { 148.0 };
            let side = if tall { M } else { 184.0 };
            s.text(
                s.span(side, top + 100.0, w - side, line - 24.0),
                46.0,
                &i.text,
            )
            .centred()
            .middle()
            .bold(true);
            let accent = s.slot(S::Accent);
            s.rule(&accent, w * 0.5 - 36.0, line, w * 0.5 + 36.0, line + 8.0);
            // Above the corner on a tall slide.
            let foot = if tall { line + 84.0 } else { h - 32.0 };
            s.text(
                s.span(side + 56.0, line + 28.0, w - side - 56.0, foot),
                23.0,
                &i.soft,
            )
            .centred();
        }
        "big-number" => {
            let p = s.panel(S::Accent);
            let (number, left, top) = if tall {
                let split = (h * 0.48).round();
                s.poly(
                    &p.fill,
                    s.span(0.0, 0.0, w, split),
                    &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 0.84)],
                );
                (s.span(M, 72.0, w - M, split * 0.76), M, split + 40.0)
            } else {
                let split = (w * 0.54).round();
                s.poly(
                    &p.fill,
                    s.span(0.0, 0.0, split, h),
                    &[(0.0, 0.0), (0.8, 0.0), (1.0, 1.0), (0.0, 1.0)],
                );
                (s.span(48.0, M, split * 0.76, h - M), split + 40.0, M)
            };
            tri(s, S::Accent3, 0.0, 0.0, 112.0, 112.0, &TOP_LEFT);
            tri(s, S::Accent2, w - 112.0, 0.0, 112.0, 112.0, &TOP_RIGHT);
            let line = top + (h - M - top) * 0.6;
            s.text(number, 210.0, &p.text).centred().middle();
            let coral = s.slot(S::Accent2);
            s.rule(&coral, left, line, left + 72.0, line + 10.0);
            let under = if tall { top } else { 128.0 };
            s.text(s.span(left, under, w - M, line - 24.0), 44.0, &i.text)
                .bottom();
            s.text(s.span(left, line + 34.0, w - 48.0, h - 40.0), 23.0, &i.soft);
        }
        _ => {}
    }
}

/// Steps and the closing slide.
fn endings(s: &mut Sheet<'_>) {
    let i = ink(s);
    let (w, h, tall) = (s.w, s.h, s.tall);
    match s.key {
        "steps-three" | "steps-four" => {
            let n: u8 = if s.key == "steps-four" { 4 } else { 3 };
            corner(s);
            let words = s.ink_on(S::Text, &i.quiet);
            let cells = s.cells(n, (48.0, BODY, w - 48.0, h - 32.0), 24.0);
            let slots = [S::Accent, S::Accent2, S::Accent3, S::Accent];
            let parts: Vec<_> = cells
                .iter()
                .map(|&(x0, y0, x1, y1)| {
                    if tall {
                        let split = x0 + (x1 - x0) * 0.4;
                        ((x0, y0, split, y1), (split + 8.0, y0, x1, y1))
                    } else {
                        ((x0, y0, x1, y0 + 100.0), (x0, y0 + 112.0, x1, y1))
                    }
                })
                .collect();
            let mut texts = Vec::new();
            for (&(top, body), slot) in parts.iter().zip(slots) {
                let p = s.panel(slot);
                let frame = s.span(top.0, top.1, top.2 + if tall { 0.0 } else { 16.0 }, top.3);
                // An arrow head, pointing on to the next step.
                let point = 1.0 - 28.0 / frame.w;
                s.poly(
                    &p.fill,
                    frame,
                    &[
                        (0.0, 0.0),
                        (point, 0.0),
                        (1.0, 0.5),
                        (point, 1.0),
                        (0.0, 1.0),
                    ],
                );
                s.block(&i.quiet, s.span(body.0, body.1, body.2, body.3));
                texts.push(p.text);
            }
            page_title(s, &i.text);
            let pad = if n > 3 { 18.0 } else { 24.0 };
            for ((top, body), color) in parts.into_iter().zip(texts) {
                s.text(
                    s.span(top.0 + pad, top.1 + 12.0, top.2 - 30.0, top.3 - 12.0),
                    27.0,
                    &color,
                )
                .middle();
                let put = s.text(
                    s.span(body.0 + pad, body.1 + 24.0, body.2 - pad, body.3 - 16.0),
                    22.0,
                    &words,
                );
                if tall {
                    put.middle();
                }
                put.spaced(1.2);
            }
        }
        "closing" => {
            let p = s.panel(S::Accent);
            let sun = s.panel(S::Accent3);
            let (title, takeaways, foot) = if tall {
                let split = (h * 0.36).round();
                let foot = (h * 0.8).round();
                s.poly(
                    &p.fill,
                    s.span(0.0, 0.0, w, split),
                    &[(0.0, 0.0), (1.0, 0.0), (1.0, 0.85), (0.0, 1.0)],
                );
                (
                    s.span(M, M, w - M, split * 0.8),
                    s.span(M, split + 40.0, w - M, foot - 32.0),
                    s.span(0.0, foot, w, h),
                )
            } else {
                let split = (w * 0.45).round();
                let foot = (h * 0.74).round();
                s.poly(
                    &p.fill,
                    s.span(0.0, 0.0, split, h),
                    &[(0.0, 0.0), (1.0, 0.0), (0.84, 1.0), (0.0, 1.0)],
                );
                (
                    s.span(56.0, 112.0, split * 0.79, h - 96.0),
                    s.span(split + 40.0, 88.0, w - M, foot - 32.0),
                    s.span(split, foot, w, h),
                )
            };
            tri(s, S::Accent2, 0.0, 0.0, 88.0, 88.0, &TOP_LEFT);
            let slant = 40.0 / foot.w;
            s.poly(
                &sun.fill,
                foot,
                &[(slant, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
            );
            s.text(title, 58.0, &p.text).bottom();
            s.text(takeaways, 26.0, &i.text).spaced(1.3);
            s.text(
                s.span(foot.x + 64.0, foot.y + 24.0, w - 48.0, h - 24.0),
                25.0,
                &sun.text,
            )
            .middle()
            .bold(true);
        }
        _ => {}
    }
}
