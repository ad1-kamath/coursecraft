//! Signal: a technical look. Near black with one vivid accent, thick bars, square corners,
//! heavy headings and very large numbers.

use coursecraft_course::{Color, ThemeColorSlot as S};

use super::{Colors, MASTER, Pack, Sheet};

pub(super) static PACK: Pack = Pack {
    key: "signal",
    name: "Signal",
    about: "A bold technical look: near black, one vivid accent, thick bars and square corners.",
    heading: "Montserrat",
    body: "Inter",
    colors: Colors {
        background: "#101216",
        text: "#F4F5F0",
        background_2: "#1E2128",
        text_2: "#C3C8D2",
        accent: "#C8F032",
        accent_2: "#9AA4B8",
        accent_3: "#E9EDF5",
        accent_4: "#7F8A9E",
        accent_5: "#A6C92A",
        accent_6: "#D5F76B",
        link: "#B4E3FF",
        visited_link: "#D9C8FF",
    },
    variants: [
        (
            "Daylight",
            Colors {
                background: "#FFFFFF",
                text: "#111318",
                background_2: "#EDEFF2",
                text_2: "#444B57",
                accent: "#C2360C",
                accent_2: "#3B4252",
                accent_3: "#5C6678",
                accent_4: "#1F2430",
                accent_5: "#9C2A07",
                accent_6: "#B8430F",
                link: "#0B57B0",
                visited_link: "#663399",
            },
        ),
        (
            "Amber",
            Colors {
                background: "#15120D",
                text: "#FBF5EA",
                background_2: "#262117",
                text_2: "#D6CCBA",
                accent: "#FFB21F",
                accent_2: "#B3A790",
                accent_3: "#F1E8D8",
                accent_4: "#948A76",
                accent_5: "#DB9612",
                accent_6: "#FFCB66",
                link: "#AFDCFF",
                visited_link: "#DCC6FF",
            },
        ),
        (
            "Cobalt",
            Colors {
                background: "#0A1330",
                text: "#F1F4FF",
                background_2: "#16224A",
                text_2: "#C4CDEC",
                accent: "#4FE0FF",
                accent_2: "#93A0CC",
                accent_3: "#E2E8FF",
                accent_4: "#7481AE",
                accent_5: "#38BEDC",
                accent_6: "#9BEDFF",
                link: "#A9C8FF",
                visited_link: "#D5BFFF",
            },
        ),
    ],
    draw,
};

/// Side margin.
const M: f32 = 64.0;
/// Where the text under a page title may start.
const BODY: f32 = 200.0;
/// The weight of a heavy bar.
const BAR: f32 = 18.0;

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

fn bar(s: &mut Sheet<'_>, left: f32, top: f32, right: f32, bottom: f32) {
    let accent = s.slot(S::Accent);
    s.rule(&accent, left, top, right, bottom);
}

fn head(s: &mut Sheet<'_>) {
    bar(s, M, 40.0, M + 112.0, 40.0 + BAR);
}

fn page_title(s: &mut Sheet<'_>, color: &Color) {
    let frame = s.span(M, 76.0, s.w - M, 168.0);
    s.text(frame, 46.0, color).bottom();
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
            bar(s, w - 96.0, h - 24.0, w, h);
            page_title(s, &i.text);
            s.text(s.span(M, BODY, w - M, h - 56.0), 27.0, &i.text)
                .spaced(1.2);
        }
        "cover-block" => {
            let (picture, top, right) = if tall {
                let split = (h * 0.46).round();
                bar(s, 0.0, split, w, split + BAR);
                (s.span(0.0, 0.0, w, split), split + BAR, w - M)
            } else {
                let split = (w * 0.56).round();
                bar(s, split - BAR, 0.0, split, h);
                (s.span(split, 0.0, w, h), 0.0, split - 64.0)
            };
            let line = if tall { h * 0.82 } else { h * 0.72 };
            bar(s, M, line, M + 176.0, line + BAR);
            s.text(s.span(M, top + 56.0, right, line - 36.0), 72.0, &i.text)
                .bottom();
            s.text(s.span(M, line + 48.0, right, h - 40.0), 24.0, &i.soft);
            s.picture(picture);
        }
        "cover-band" => {
            let split = (h * if tall { 0.52 } else { 0.58 }).round();
            let picture = s.span(0.0, 0.0, w, split);
            s.block(&i.quiet, picture);
            bar(s, 0.0, split, w, split + BAR);
            if tall {
                let line = h * 0.82;
                s.text(s.span(M, split + 64.0, w - M, line - 16.0), 60.0, &i.text)
                    .bottom();
                s.text(s.span(M, line + 16.0, w - M, h - 40.0), 24.0, &i.soft);
            } else {
                let edge = w * 0.66;
                bar(s, edge, split + 72.0, edge + 8.0, h - 56.0);
                s.text(
                    s.span(M, split + 42.0, edge - 32.0, h - 32.0),
                    54.0,
                    &i.text,
                )
                .middle();
                s.text(
                    s.span(edge + 40.0, split + 56.0, w - M, h - 40.0),
                    23.0,
                    &i.soft,
                )
                .middle();
            }
            s.picture(picture);
        }
        "cover-type" => {
            let p = s.panel(S::Accent);
            let (field, title, subtitle) = if tall {
                let split = (h * 0.66).round();
                (
                    s.span(0.0, 0.0, w, split),
                    s.span(M, M, w - M, split - M),
                    s.span(M, split + 112.0, w - M, h - M),
                )
            } else {
                let split = (w * 0.7).round();
                (
                    s.span(0.0, 0.0, split, h),
                    s.span(M, M, split - 48.0, h - M),
                    s.span(split + 40.0, h * 0.62, w - 32.0, h - M),
                )
            };
            s.block(&p.fill, field);
            let (x, y) = if tall {
                (M, field.h + 40.0)
            } else {
                (subtitle.x, M)
            };
            for (n, length) in [200.0, 140.0, 80.0].into_iter().enumerate() {
                let top = y + 34.0 * n as f32 * if tall { 0.6 } else { 1.0 };
                bar(s, x, top, x + length, top + 14.0);
            }
            s.text(title, 100.0, &p.text).bottom();
            s.text(subtitle, 24.0, &i.text).bottom();
        }
        "section-fill" => {
            let p = s.panel(S::Accent);
            s.block(&p.fill, s.page());
            s.rule(&p.text, M, M, M + 200.0, M + 28.0);
            let line = h - 232.0;
            s.rule(&p.text, M, line, w - M, line + 6.0);
            s.text(s.span(M, h * 0.24, w - M, line - 28.0), 92.0, &p.text)
                .bottom();
            s.text(s.span(M, line + 32.0, w - M, h - 40.0), 26.0, &p.text);
        }
        "section-number" => {
            let (number, left, top) = if tall {
                let split = (h * 0.46).round();
                bar(s, M, split, w - M, split + BAR);
                (s.span(M, 48.0, w - M, split - 24.0), M, split + 56.0)
            } else {
                let split = (w * 0.48).round();
                bar(s, split, M, split + BAR, h - M);
                (s.span(M, M, split - 40.0, h - M), split + 80.0, M)
            };
            let line = top + (h - M - top) * 0.55;
            s.text(number, 340.0, &i.accent).centred().middle();
            s.text(s.span(left, top, w - M, line - 12.0), 58.0, &i.text)
                .bottom();
            s.text(s.span(left, line + 20.0, w - M, h - M), 25.0, &i.soft);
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
            let (field, title, body) = if tall {
                let split = (h * 0.3).round();
                (
                    s.span(0.0, 0.0, w, split),
                    s.span(M, 80.0, w - M, split - 40.0),
                    s.span(M, split + 48.0, w - M, h - M),
                )
            } else {
                let split = (w * 0.36).round();
                (
                    s.span(0.0, 0.0, split, h),
                    s.span(M, 112.0, split - 32.0, h - M),
                    s.span(split + 56.0, M, w - M, h - 48.0),
                )
            };
            s.block(&i.quiet, field);
            bar(s, 0.0, 0.0, field.w, BAR);
            let put = s.text(title, 46.0, &words);
            if tall {
                put.bottom();
            }
            s.text(body, 27.0, &i.text).spaced(1.3);
        }
        "text-panel" => {
            head(s);
            let words = s.ink_on(S::Text, &i.quiet);
            s.block(&i.quiet, s.span(M, BODY, w - M, h - 40.0));
            bar(s, M, BODY, M + BAR, h - 40.0);
            page_title(s, &i.text);
            s.text(
                s.span(M + 64.0, BODY + 40.0, w - M - 48.0, h - 72.0),
                28.0,
                &words,
            )
            .spaced(1.3);
        }
        "two-cards" | "three-cards" => {
            let n: u8 = if s.key == "three-cards" { 3 } else { 2 };
            head(s);
            let words = s.ink_on(S::Text, &i.quiet);
            let cells = s.cells(n, (M, BODY, w - M, h - 40.0), 20.0);
            for &(x0, y0, x1, y1) in &cells {
                s.block(&i.quiet, s.span(x0, y0, x1, y1));
                bar(s, x0, y0, x1, y0 + BAR);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                let pad = if n == 3 { 28.0 } else { 36.0 };
                s.text(
                    s.span(x0 + pad, y0 + 50.0, x1 - pad, y1 - 20.0),
                    25.0,
                    &words,
                )
                .spaced(1.2);
            }
        }
        "two-columns" => {
            head(s);
            let cells = s.cells(2, (M, BODY + 8.0, w - M, h - 48.0), 96.0);
            if tall {
                if let Some(&(_, _, _, y1)) = cells.first() {
                    bar(s, M, y1 + 42.0, w - M, y1 + 54.0);
                }
            } else {
                bar(s, w * 0.5 - 6.0, BODY + 8.0, w * 0.5 + 6.0, h - 48.0);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.text(s.span(x0, y0, x1, y1), 27.0, &i.text).spaced(1.25);
            }
        }
        "compare" => {
            head(s);
            let strong = s.panel(S::Accent);
            let quiet_words = s.ink_on(S::Text, &i.quiet);
            let cells = s.cells(2, (M, BODY, w - M, h - 40.0), 16.0);
            for (n, &(x0, y0, x1, y1)) in cells.iter().enumerate() {
                let fill = if n == 0 { &i.quiet } else { &strong.fill };
                s.block(fill, s.span(x0, y0, x1, y1));
                let rule = if n == 0 { &quiet_words } else { &strong.text };
                s.rule(rule, x0 + 32.0, y0 + 82.0, x0 + 112.0, y0 + 90.0);
            }
            page_title(s, &i.text);
            for (n, (x0, y0, x1, y1)) in cells.into_iter().enumerate() {
                let words = if n == 0 { &quiet_words } else { &strong.text };
                s.text(
                    s.span(x0 + 32.0, y0 + 20.0, x1 - 32.0, y0 + 70.0),
                    34.0,
                    words,
                )
                .middle();
                s.text(
                    s.span(x0 + 32.0, y0 + 110.0, x1 - 32.0, y1 - 16.0),
                    25.0,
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
            let (picture, right, top) = if tall {
                let split = (h * 0.46).round();
                bar(s, 0.0, split, w, split + BAR);
                (s.span(0.0, 0.0, w, split), w - M, split + BAR)
            } else {
                let split = (w * 0.52).round();
                bar(s, split - BAR, 0.0, split, h);
                (s.span(split, 0.0, w, h), split - 64.0, 0.0)
            };
            let line = top + (h - top) * 0.42;
            bar(s, M, line, M + 112.0, line + BAR);
            s.text(s.span(M, top + 40.0, right, line - 28.0), 50.0, &i.text)
                .bottom();
            s.text(s.span(M, line + 52.0, right, h - 40.0), 26.0, &i.soft)
                .spaced(1.25);
            s.picture(picture);
        }
        "picture-top" => {
            let split = (h * if tall { 0.5 } else { 0.56 }).round();
            let picture = s.span(0.0, 0.0, w, split);
            s.block(&i.quiet, picture);
            if tall {
                let line = split + (h - split) * 0.4;
                bar(s, 0.0, split, w * 0.5, split + BAR);
                s.text(s.span(M, split + 48.0, w - M, line), 44.0, &i.text);
                s.text(s.span(M, line + 24.0, w - M, h - 40.0), 24.0, &i.soft);
            } else {
                let edge = w * 0.42;
                bar(s, 0.0, split, edge - 24.0, split + BAR);
                s.text(
                    s.span(M, split + 48.0, edge - 24.0, h - 28.0),
                    40.0,
                    &i.text,
                );
                s.text(
                    s.span(edge + 40.0, split + 44.0, w - M, h - 28.0),
                    24.0,
                    &i.soft,
                )
                .spaced(1.2);
            }
            s.picture(picture);
        }
        "picture-full" => {
            let p = s.panel(S::Accent);
            let paper = s.c.background.clone();
            let right = if tall { w } else { w * 0.6 };
            let top = (h * if tall { 0.54 } else { 0.46 }).round();
            let line = (h * if tall { 0.76 } else { 0.73 }).round();
            s.block(&i.quiet, s.page());
            s.picture(s.page());
            s.text(s.span(0.0, top, right, line), 50.0, &p.text)
                .bottom()
                .filled(&p.fill, (M, 28.0, 40.0, 24.0));
            s.text(s.span(0.0, line, right, h), 24.0, &i.text)
                .filled(&paper, (M, 24.0, 40.0, 32.0));
        }
        "picture-pair" => {
            head(s);
            let cells = s.cells(2, (M, BODY, w - M, h - 28.0), 24.0);
            let caption = 88.0;
            for &(x0, y0, x1, y1) in &cells {
                s.block(&i.quiet, s.span(x0, y0, x1, y1 - caption));
                bar(s, x0, y1 - caption, x1, y1 - caption + 12.0);
            }
            page_title(s, &i.text);
            for (x0, y0, x1, y1) in cells {
                s.picture(s.span(x0, y0, x1, y1 - caption));
                s.text(s.span(x0, y1 - caption + 28.0, x1, y1), 22.0, &i.soft);
            }
        }
        "quote" => {
            let accent = s.slot(S::Accent);
            // Two slanted strokes for the quotation mark.
            for x in [M, M + 58.0] {
                let slant = [(0.4, 0.0), (1.0, 0.0), (0.6, 1.0), (0.0, 1.0)];
                s.poly(&accent, s.c.rect(x, 56.0, 70.0, 100.0), &slant);
            }
            let line = (h * 0.78).round();
            bar(s, M, line, w - M, line + 8.0);
            s.text(s.span(M, 180.0, w - M * 2.0, line - 32.0), 58.0, &i.text)
                .middle()
                .bold(true);
            s.text(s.span(M, line + 30.0, w - M, h - 32.0), 25.0, &i.accent)
                .bold(true);
        }
        "big-number" => {
            let p = s.panel(S::Accent);
            let (field, left, top) = if tall {
                let split = (h * 0.46).round();
                (s.span(0.0, 0.0, w, split), M, split + 40.0)
            } else {
                let split = (w * 0.52).round();
                (s.span(0.0, 0.0, split, h), split + 56.0, M)
            };
            s.block(&p.fill, field);
            s.rule(&p.text, M, field.h - M - 16.0, M + 112.0, field.h - M);
            let line = top + (h - M - top) * 0.6;
            bar(s, left, line, left + 112.0, line + BAR);
            s.text(
                s.span(40.0, 40.0, field.w - 40.0, field.h - 100.0),
                260.0,
                &p.text,
            )
            .centred()
            .middle();
            s.text(s.span(left, top, w - M, line - 24.0), 52.0, &i.text)
                .bottom();
            s.text(s.span(left, line + 44.0, w - M, h - 40.0), 24.0, &i.soft);
        }
        "steps-three" | "steps-four" => {
            let n: u8 = if s.key == "steps-four" { 4 } else { 3 };
            head(s);
            let p = s.panel(S::Accent);
            let words = s.ink_on(S::Text, &i.quiet);
            let cells = s.cells(n, (M, BODY, w - M, h - 40.0), 16.0);
            let parts: Vec<_> = cells
                .iter()
                .map(|&(x0, y0, x1, y1)| {
                    if tall {
                        let split = x0 + (x1 - x0) * 0.36;
                        ((x0, y0, split, y1), (split, y0, x1, y1))
                    } else {
                        ((x0, y0, x1, y0 + 100.0), (x0, y0 + 100.0, x1, y1))
                    }
                })
                .collect();
            for &(top, body) in &parts {
                s.block(&p.fill, s.span(top.0, top.1, top.2, top.3));
                s.block(&i.quiet, s.span(body.0, body.1, body.2, body.3));
                // The notch points from the heading to its step.
                let notch = [(0.0, 0.0), (1.0, 0.0), (0.5, 1.0)];
                if !tall {
                    let frame = s.span(body.0 + 24.0, body.1, body.0 + 64.0, body.1 + 20.0);
                    s.poly(&p.fill, frame, &notch);
                }
            }
            page_title(s, &i.text);
            let pad = if n > 3 { 20.0 } else { 24.0 };
            for (top, body) in parts {
                s.text(
                    s.span(top.0 + pad, top.1 + 14.0, top.2 - pad, top.3 - 14.0),
                    30.0,
                    &p.text,
                )
                .middle();
                let put = s.text(
                    s.span(body.0 + pad, body.1 + 36.0, body.2 - pad, body.3 - 16.0),
                    23.0,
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
            let (band, title, takeaways) = if tall {
                let split = (h * 0.36).round();
                let band = (h * 0.8).round();
                bar(s, M, split, w - M, split + BAR);
                (
                    band,
                    s.span(M, M, w - M, split - 36.0),
                    s.span(M, split + 56.0, w - M, band - 32.0),
                )
            } else {
                let band = (h * 0.76).round();
                let split = (w * 0.46).round();
                bar(s, M, M, M + 112.0, M + BAR);
                (
                    band,
                    s.span(M, M + 56.0, split - 32.0, band - 40.0),
                    s.span(split + 32.0, M, w - M, band - 32.0),
                )
            };
            s.block(&p.fill, s.span(0.0, band, w, h));
            s.text(title, 72.0, &i.text);
            s.text(takeaways, 27.0, &i.text).spaced(1.3);
            s.text(s.span(M, band + 24.0, w - M, h - 24.0), 28.0, &p.text)
                .middle()
                .bold(true);
        }
        _ => {}
    }
}
