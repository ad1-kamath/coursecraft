//! The built-in theme packs: six looks, each a theme with colour variants, a font pair, a
//! slide master and the built-in designs drawn again in its own style.
//!
//! A pack's drawing module places decoration and text on a [`Sheet`]. The ids, names, kinds
//! and reading order of the places come from [`slots`], so every look has the same places
//! and a slide can move between any of them. A built-in pack is made in memory and handed
//! to `theme.apply_pack` like a pack read from a file.

use coursecraft_course::{
    Color, Course, Object, PackColors, PackDescription, PackVariant, PlaceholderKind,
    PlayerSettings, Rect, SCHEMA_VERSION, ShapeKind, Slide, Theme, ThemeColorSlot,
};
use coursecraft_format::ThemePack;

use super::canvas::{Canvas, Panel};
use super::{DESIGNS, build_layout, build_master, design_of};
use crate::commands::slide::blank_master;

mod atlas;
mod harbour;
mod kite;
mod ledger;
mod orchard;
mod signal;

/// The `key` the slide master is drawn under; every other key is a built-in design's.
pub(super) const MASTER: &str = "master";

/// What marks a built-in pack's id, in `theme.json` and in the masters it brought.
const ID_PREFIX: &str = "builtin-";

/// The prefix of the key that names a built-in pack in the editor. A colon cannot be
/// part of a file name everywhere, so no installed pack has such a key.
const KEY_PREFIX: &str = "builtin:";

/// The twelve theme colours, as `#RRGGBB`.
pub(super) struct Colors {
    pub(super) background: &'static str,
    pub(super) text: &'static str,
    pub(super) background_2: &'static str,
    pub(super) text_2: &'static str,
    pub(super) accent: &'static str,
    pub(super) accent_2: &'static str,
    pub(super) accent_3: &'static str,
    pub(super) accent_4: &'static str,
    pub(super) accent_5: &'static str,
    pub(super) accent_6: &'static str,
    pub(super) link: &'static str,
    pub(super) visited_link: &'static str,
}

impl Colors {
    fn pack_colors(&self) -> PackColors {
        let color = |hex: &str| Color(hex.to_owned());
        PackColors {
            accent: color(self.accent),
            background: color(self.background),
            text: color(self.text),
            text_2: Some(color(self.text_2)),
            background_2: Some(color(self.background_2)),
            accent_2: Some(color(self.accent_2)),
            accent_3: Some(color(self.accent_3)),
            accent_4: Some(color(self.accent_4)),
            accent_5: Some(color(self.accent_5)),
            accent_6: Some(color(self.accent_6)),
            link: Some(color(self.link)),
            visited_link: Some(color(self.visited_link)),
        }
    }

    fn theme(&self, heading: &str, body: &str) -> Theme {
        let mut theme = Theme::default();
        let colors = self.pack_colors();
        theme.accent = colors.accent;
        theme.background = colors.background;
        theme.text = colors.text;
        for (slot, color) in [
            (ThemeColorSlot::Text2, colors.text_2),
            (ThemeColorSlot::Background2, colors.background_2),
            (ThemeColorSlot::Accent2, colors.accent_2),
            (ThemeColorSlot::Accent3, colors.accent_3),
            (ThemeColorSlot::Accent4, colors.accent_4),
            (ThemeColorSlot::Accent5, colors.accent_5),
            (ThemeColorSlot::Accent6, colors.accent_6),
            (ThemeColorSlot::Link, colors.link),
            (ThemeColorSlot::VisitedLink, colors.visited_link),
        ] {
            theme.set_slot(slot, color);
        }
        theme.font = body.to_owned();
        theme.heading_font = (heading != body).then(|| heading.to_owned());
        theme
    }
}

/// One built-in theme pack.
pub(super) struct Pack {
    /// Stable: part of the pack's id in courses it was applied to.
    key: &'static str,
    /// English; the editor passes these through `tl!`.
    name: &'static str,
    about: &'static str,
    heading: &'static str,
    body: &'static str,
    colors: Colors,
    variants: [(&'static str, Colors); 3],
    /// Decoration and places of the design `sheet.key`, or of the slide master.
    draw: fn(&mut Sheet<'_>),
}

static PACKS: [&Pack; 6] = [
    &atlas::PACK,
    &signal::PACK,
    &orchard::PACK,
    &harbour::PACK,
    &kite::PACK,
    &ledger::PACK,
];

/// How a design is drawn.
#[derive(Clone, Copy)]
pub(super) enum Style {
    Standard,
    Pack(&'static Pack),
}

/// The built-in pack that brought the master stamped `stamp`.
fn pack_stamped(stamp: &str) -> Option<&'static Pack> {
    let key = stamp.split('|').next()?.strip_prefix(ID_PREFIX)?;
    PACKS.iter().find(|p| p.key == key).copied()
}

/// The first style and direction whose drawing of `slide`, a design or a slide master,
/// satisfies `matches`: the style its pack stamp names first.
pub(super) fn identify(
    course: &Course,
    slide: &Slide,
    matches: impl Fn(&Slide) -> bool,
) -> Option<(Style, bool)> {
    let parent = slide.master.as_deref();
    let design = match parent {
        Some(_) => Some(design_of(&slide.id)?),
        None => None,
    };
    let hint = pack_stamped(&slide.pack).or_else(|| {
        parent
            .and_then(|id| course.master(id))
            .and_then(|m| pack_stamped(&m.pack))
    });
    let styles = hint
        .map(Style::Pack)
        .into_iter()
        .chain(design.map(|_| Style::Standard))
        .chain(PACKS.iter().copied().map(Style::Pack));
    for style in styles {
        for mirrored in [false, true] {
            let drawn = match (parent, style) {
                (Some(parent), _) => design.map(|design| {
                    build_layout(
                        course,
                        design,
                        slide.id.clone(),
                        parent.to_owned(),
                        mirrored,
                        style,
                    )
                }),
                (None, Style::Pack(pack)) => Some(build_master(course, slide, mirrored, pack)),
                (None, Style::Standard) => None,
            };
            if drawn.as_ref().is_some_and(&matches) {
                return Some((style, mirrored));
            }
        }
    }
    None
}

/// The style of designs under the slide master `parent`: that of the built-in pack that
/// brought it or drew it, else the standard one.
pub(super) fn style_under(course: &Course, parent: &str) -> Style {
    let Some(master) = course.master(parent) else {
        return Style::Standard;
    };
    if let Some(pack) = pack_stamped(&master.pack) {
        return Style::Pack(pack);
    }
    if master.master.is_some() || master.objects.is_empty() {
        return Style::Standard;
    }
    identify(course, master, |drawn| drawn.objects == master.objects)
        .map_or(Style::Standard, |(style, _)| style)
}

// ---------------------------------------------------------------- places

const TITLE: PlaceholderKind = PlaceholderKind::Title;
const TEXT: PlaceholderKind = PlaceholderKind::Text;
const CONTENT: PlaceholderKind = PlaceholderKind::Content;
const PICTURE: PlaceholderKind = PlaceholderKind::Picture;

type Slot = (&'static str, &'static str, PlaceholderKind);

const HEADED: [Slot; 9] = [
    ("title", "Title", TITLE),
    ("heading", "First heading", TEXT),
    ("content", "First step", TEXT),
    ("heading2", "Second heading", TEXT),
    ("content2", "Second step", TEXT),
    ("heading3", "Third heading", TEXT),
    ("content3", "Third step", TEXT),
    ("heading4", "Fourth heading", TEXT),
    ("content4", "Fourth step", TEXT),
];

/// The places of the design `key`, in reading order, as the built-in design has them.
pub(super) fn slots(key: &str) -> &'static [Slot] {
    match key {
        "cover-block" | "cover-band" => &[
            ("title", "Title", TITLE),
            ("subtitle", "Subtitle", TEXT),
            ("picture", "Picture", PICTURE),
        ],
        "cover-type" => &[("title", "Title", TITLE), ("subtitle", "Subtitle", TEXT)],
        "section-fill" => &[("title", "Title", TITLE), ("content", "Text", TEXT)],
        "section-number" => &[
            ("number", "Number", TEXT),
            ("title", "Title", TITLE),
            ("content", "Text", TEXT),
        ],
        "margin-title" | "text-panel" | MASTER => {
            &[("title", "Title", TITLE), ("content", "Content", CONTENT)]
        }
        "two-cards" | "two-columns" => &[
            ("title", "Title", TITLE),
            ("content", "First content", CONTENT),
            ("content2", "Second content", CONTENT),
        ],
        "three-cards" => &[
            ("title", "Title", TITLE),
            ("content", "First content", CONTENT),
            ("content2", "Second content", CONTENT),
            ("content3", "Third content", CONTENT),
        ],
        "compare" => &[
            ("title", "Title", TITLE),
            ("heading", "First heading", TEXT),
            ("content", "First content", CONTENT),
            ("heading2", "Second heading", TEXT),
            ("content2", "Second content", CONTENT),
        ],
        "picture-edge" | "picture-top" => &[
            ("title", "Title", TITLE),
            ("content", "Text", TEXT),
            ("picture", "Picture", PICTURE),
        ],
        // The picture lies underneath, so it is read first.
        "picture-full" => &[
            ("picture", "Picture", PICTURE),
            ("title", "Title", TITLE),
            ("content", "Text", TEXT),
        ],
        "picture-pair" => &[
            ("title", "Title", TITLE),
            ("picture", "First picture", PICTURE),
            ("caption", "First caption", TEXT),
            ("picture2", "Second picture", PICTURE),
            ("caption2", "Second caption", TEXT),
        ],
        "quote" => &[("quote", "Quote", TEXT), ("name", "Name", TEXT)],
        "big-number" => &[
            ("number", "Number", TEXT),
            ("title", "Title", TITLE),
            ("content", "Text", TEXT),
        ],
        "steps-three" => HEADED.split_at(7).0,
        "steps-four" => &HEADED,
        "closing" => &[
            ("title", "Title", TITLE),
            ("content", "Takeaways", CONTENT),
            ("next", "Next step", TEXT),
        ],
        _ => &[],
    }
}

/// How one place is drawn. A picture uses only the frame.
pub(super) struct Put {
    frame: Rect,
    size: f32,
    color: Option<Color>,
    bottom: bool,
    middle: bool,
    centred: bool,
    bold: Option<bool>,
    fill: Option<(Color, (f32, f32, f32, f32))>,
    spacing: f32,
}

impl Put {
    pub(super) fn bottom(&mut self) -> &mut Self {
        self.bottom = true;
        self
    }
    pub(super) fn middle(&mut self) -> &mut Self {
        self.middle = true;
        self
    }
    pub(super) fn centred(&mut self) -> &mut Self {
        self.centred = true;
        self
    }
    pub(super) fn bold(&mut self, bold: bool) -> &mut Self {
        self.bold = Some(bold);
        self
    }
    pub(super) fn filled(&mut self, fill: &Color, pad: (f32, f32, f32, f32)) -> &mut Self {
        self.fill = Some((fill.clone(), pad));
        self
    }
    pub(super) fn spaced(&mut self, spacing: f32) -> &mut Self {
        self.spacing = spacing;
        self
    }
}

/// What a pack's module draws one design on: decoration first, then the places in the
/// order [`slots`] lists them.
pub(super) struct Sheet<'a> {
    pub(super) c: &'a Canvas<'a>,
    pub(super) key: &'a str,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) tall: bool,
    deco: Vec<Object>,
    puts: Vec<Put>,
}

impl Sheet<'_> {
    pub(super) fn slot(&self, slot: ThemeColorSlot) -> Color {
        self.c.slot(slot)
    }

    /// The colour of `slot` for words on `fill`, or the theme's text or background where
    /// that would be hard to read.
    pub(super) fn ink_on(&self, slot: ThemeColorSlot, fill: &Color) -> Color {
        let color = self.c.slot(slot);
        if self.c.ratio(&color, fill) >= 4.5 {
            color
        } else {
            self.c.text_on(fill)
        }
    }

    /// [`Sheet::ink_on`] the slide background.
    pub(super) fn ink(&self, slot: ThemeColorSlot) -> Color {
        self.ink_on(slot, &self.c.background)
    }

    /// A field in the colour of `slot` and the text that goes on it; the theme's
    /// strongest field where no text would be easy to read on that colour.
    pub(super) fn panel(&self, slot: ThemeColorSlot) -> Panel {
        let fill = self.c.slot(slot);
        let text = self.c.text_on(&fill);
        if self.c.ratio(&text, &fill) >= 4.5 {
            Panel { fill, text }
        } else {
            self.c.strong()
        }
    }

    pub(super) fn span(&self, left: f32, top: f32, right: f32, bottom: f32) -> Rect {
        self.c.span(left, top, right, bottom)
    }

    /// `n` equal fields `(left, top, right, bottom)` side by side, or stacked when the
    /// slide is tall.
    pub(super) fn cells(
        &self,
        n: u8,
        area: (f32, f32, f32, f32),
        gap: f32,
    ) -> Vec<(f32, f32, f32, f32)> {
        let (left, top, right, bottom) = area;
        let count = f32::from(n.max(1));
        (0..n)
            .map(|i| {
                let i = f32::from(i);
                if self.tall {
                    let h = (bottom - top - gap * (count - 1.0)) / count;
                    let y = top + (h + gap) * i;
                    (left, y, right, y + h)
                } else {
                    let w = (right - left - gap * (count - 1.0)) / count;
                    let x = left + (w + gap) * i;
                    (x, top, x + w, bottom)
                }
            })
            .collect()
    }

    pub(super) fn page(&self) -> Rect {
        self.c.rect(0.0, 0.0, self.w, self.h)
    }

    /// The id of the next decoration.
    fn next_id(&self) -> String {
        // The master's own, so that no design repeats an id of its parent.
        let prefix = if self.key == MASTER { "base" } else { "deco" };
        format!("{prefix}-{}", self.deco.len() + 1)
    }

    pub(super) fn block(&mut self, fill: &Color, frame: Rect) {
        let id = self.next_id();
        self.deco.push(self.c.block(&id, "Block", fill, frame));
    }

    /// A rule or bar with these edges.
    pub(super) fn rule(&mut self, fill: &Color, left: f32, top: f32, right: f32, bottom: f32) {
        let id = self.next_id();
        let frame = self.span(left, top, right, bottom);
        self.deco.push(self.c.block(&id, "Rule", fill, frame));
    }

    /// A rectangle with corners of `radius`.
    pub(super) fn round(&mut self, fill: &Color, frame: Rect, radius: f32) {
        let id = self.next_id();
        let adjust = vec![(radius / frame.w.min(frame.h).max(1.0)).clamp(0.0, 0.5)];
        self.deco.push(self.c.shape(
            &id,
            "Rounded block",
            ShapeKind::RoundedRectangle,
            adjust,
            fill,
            frame,
        ));
    }

    pub(super) fn disc(&mut self, fill: &Color, left: f32, top: f32, side: f32) {
        let id = self.next_id();
        let frame = self.c.rect(left, top, side, side);
        self.deco.push(
            self.c
                .shape(&id, "Disc", ShapeKind::Ellipse, Vec::new(), fill, frame),
        );
    }

    /// A filled outline through `points`, fractions of `frame`.
    pub(super) fn poly(&mut self, fill: &Color, frame: Rect, points: &[(f32, f32)]) {
        let id = self.next_id();
        let object = self.c.path(&id, "Shape", fill, frame, points);
        self.deco.extend(object);
    }

    /// A quarter disc filling `frame` with its square corner at `corner`.
    pub(super) fn quarter(&mut self, fill: &Color, frame: Rect, corner: (f32, f32)) {
        let id = self.next_id();
        let object = self.c.quarter(&id, "Quarter disc", fill, frame, corner);
        self.deco.extend(object);
    }

    /// The next place, a text one.
    pub(super) fn text(&mut self, frame: Rect, size: f32, color: &Color) -> &mut Put {
        self.puts.push(Put {
            frame,
            size,
            color: Some(color.clone()),
            bottom: false,
            middle: false,
            centred: false,
            bold: None,
            fill: None,
            spacing: 1.0,
        });
        let last = self.puts.len() - 1;
        &mut self.puts[last]
    }

    /// The next place, a picture one.
    pub(super) fn picture(&mut self, frame: Rect) {
        let color = self.c.text.clone();
        self.text(frame, 1.0, &color);
    }
}

impl Pack {
    /// The objects of the design `key`, or of the slide master, in reference units.
    pub(super) fn draw(&self, canvas: &Canvas<'_>, key: &str) -> Vec<Object> {
        let mut sheet = Sheet {
            c: canvas,
            key,
            w: canvas.w,
            h: canvas.h,
            tall: canvas.tall,
            deco: Vec::new(),
            puts: Vec::new(),
        };
        (self.draw)(&mut sheet);
        let Sheet { mut deco, puts, .. } = sheet;
        for (put, &(id, name, kind)) in puts.into_iter().zip(slots(key)) {
            if kind == PICTURE {
                deco.push(canvas.picture(id, name, put.frame));
                continue;
            }
            let color = put.color.unwrap_or_else(|| canvas.text.clone());
            // A large figure stays on one line, up to about five characters of it.
            let size = if id == "number" {
                put.size.min(put.frame.w / 3.1)
            } else {
                put.size
            };
            let mut words = canvas.words(id, name, kind, put.frame, size, &color);
            if put.bottom {
                words = words.bottom();
            }
            if put.middle {
                words = words.middle();
            }
            if put.centred {
                words = words.centred();
            }
            // Headings, quotations and large numbers take the heading font.
            if id.starts_with("heading") || id == "number" || id == "quote" {
                words = words.heading();
            }
            // Everything in the heading font is bold. The renderer leaves body text blank
            // when a regular heading and regular body text in two different fonts both need
            // a fallback face, as they do for scripts the pack's fonts lack.
            if id == "title" || id.starts_with("heading") || id == "number" || id == "quote" {
                words = words.bold(true);
            } else if let Some(bold) = put.bold {
                words = words.bold(bold);
            }
            if let Some((fill, pad)) = &put.fill {
                words = words.filled(fill, *pad);
            }
            deco.push(canvas.text_place(words.spaced(put.spacing)));
        }
        deco
    }

    fn id(&self) -> String {
        format!("{ID_PREFIX}{}", self.key)
    }

    /// The pack's course: its theme, slide master and designs, 1280 by 720.
    fn course(&'static self) -> Course {
        let mut course = Course {
            schema_version: SCHEMA_VERSION,
            build_id: None,
            id: self.id(),
            title: self.name.to_owned(),
            slide_size: Default::default(),
            theme: self.colors.theme(self.heading, self.body),
            variables: Vec::new(),
            scenes: Vec::new(),
            masters: Vec::new(),
            templates: Vec::new(),
            feedback_layouts: None,
            components: Vec::new(),
            banks: Vec::new(),
            start_slide: None,
            quiz: None,
            tracking: Default::default(),
            player: PlayerSettings::default(),
            language: None,
            strings: Default::default(),
            fonts: Vec::new(),
            background_audio: None,
            glossary: Vec::new(),
            quizzes: Vec::new(),
            question_defaults: coursecraft_course::QuestionDefaults::default(),
            editor: Default::default(),
            resources: Vec::new(),
            text_styles: Vec::new(),
            comments: Vec::new(),
            menu: None,
            languages: Vec::new(),
            shown: None,
            accepted_checks: Vec::new(),
        };
        let shell = blank_master(MASTER.to_owned(), self.name.to_owned(), None);
        let master = build_master(&course, &shell, false, self);
        course.masters.push(master);
        for design in &DESIGNS {
            let layout = build_layout(
                &course,
                design,
                format!("design-{}", design.key),
                MASTER.to_owned(),
                false,
                Style::Pack(self),
            );
            course.masters.push(layout);
        }
        course
    }

    fn description(&self) -> PackDescription {
        PackDescription {
            format_version: coursecraft_course::PACK_FORMAT_VERSION,
            id: self.id(),
            name: self.name.to_owned(),
            author: "CourseCraft".to_owned(),
            description: self.about.to_owned(),
            licence: "Fonts: SIL Open Font License 1.1".to_owned(),
            credits: Vec::new(),
            variants: self
                .variants
                .iter()
                .map(|(name, colors)| PackVariant {
                    name: (*name).to_owned(),
                    colors: colors.pack_colors(),
                })
                .collect(),
            made_with: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }
}

/// A built-in theme pack as a chooser shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinPackInfo {
    /// Stable: [`builtin_theme_pack`] takes it.
    pub key: &'static str,
    /// English; the editor passes it through `tl!`.
    pub name: &'static str,
}

/// Every built-in theme pack, in the order choosers list them.
#[must_use]
pub fn builtin_theme_pack_list() -> [BuiltinPackInfo; 6] {
    const KEYS: [BuiltinPackInfo; 6] = [
        BuiltinPackInfo {
            key: "builtin:atlas",
            name: "Atlas",
        },
        BuiltinPackInfo {
            key: "builtin:signal",
            name: "Signal",
        },
        BuiltinPackInfo {
            key: "builtin:orchard",
            name: "Orchard",
        },
        BuiltinPackInfo {
            key: "builtin:harbour",
            name: "Harbour",
        },
        BuiltinPackInfo {
            key: "builtin:kite",
            name: "Kite",
        },
        BuiltinPackInfo {
            key: "builtin:ledger",
            name: "Ledger",
        },
    ];
    KEYS
}

/// The built-in theme pack `key` names, made in memory as the reader gives a pack. It
/// carries its fonts when the app embeds the open font files (the desktop app and the
/// command line do; the browser build does not).
#[must_use]
pub fn builtin_theme_pack(key: &str) -> Option<ThemePack> {
    let key = key.strip_prefix(KEY_PREFIX)?;
    let pack: &'static Pack = PACKS.iter().find(|p| p.key == key)?;
    let mut course = pack.course();
    let mut media = Vec::new();
    // Always from the app's own files, so that the pack is the same on every computer.
    coursecraft_open_fonts::attach(&mut course, &mut media, &|_| false);
    let version = coursecraft_course::required_pack_format_version(&course);
    course.schema_version = version;
    let mut description = pack.description();
    description.format_version = version;
    Some(ThemePack {
        description,
        course,
        media,
    })
}
