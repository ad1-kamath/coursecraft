//! The Bullets and Numbering window and the Bullets gallery (M83 step B).
//!
//! The window edits a draft of the first selected paragraph's list fields and applies it as one
//! `text.set_paragraphs` through [`crate::text_format::Change::Bullets`]. Tiles and the preview
//! are drawn by the shared text renderer, so they match the slide exactly.

use coursecraft_course::{
    Align, Autofit, BulletIcon, IconStyle, ListKind, NumberScheme, Paragraph, VAlign,
};
use coursecraft_render::compose::ResolvedTextRun;
use egui::{Id, Rect, RichText, Sense, Ui, Vec2};
use serde_json::{Value as Json, json};

use crate::dialog::Dialog;

/// The ready bullet styles of the Bullets gallery. Every one is drawn by the bundled fonts or
/// as a vector shape; a test checks it.
pub const READY_BULLETS: [&str; 12] = [
    "\u{2022}", "\u{25CB}", "\u{25AA}", "\u{25A1}", "\u{25C6}", "\u{2756}", "\u{2713}", "\u{2605}",
    "\u{2B9A}", "\u{2013}", "\u{2751}", "\u{2B9E}",
];

/// How many recently used bullets the gallery remembers.
const RECENT_MAX: usize = 8;

/// A bullet picked from the gallery, the Symbol window or the icon picker.
#[derive(Debug, Clone, PartialEq)]
pub enum BulletChoice {
    Glyph(String),
    Icon(BulletIcon),
}

/// The two tabs of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Bulleted,
    Numbered,
}

/// What the window is editing: the fields it writes, in the editor's text unit where shown.
#[derive(Debug, Clone, PartialEq)]
struct Draft {
    tab: Tab,
    bullet: Option<BulletChoice>,
    scheme: NumberScheme,
    start_at: u32,
    /// Marker size relative to the text, in percent.
    size_pct: f32,
    /// `#RRGGBB`, or empty for the text colour.
    color: String,
    /// Slide px; `None` keeps the automatic indent.
    margin_left: Option<f32>,
    indent: Option<f32>,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            tab: Tab::Bulleted,
            bullet: None,
            scheme: NumberScheme::ArabicPeriod,
            start_at: 1,
            size_pct: 100.0,
            color: String::new(),
            margin_left: None,
            indent: None,
        }
    }
}

impl Draft {
    fn from_paragraph(p: &Paragraph) -> Self {
        let bullet = match (&p.bullet_icon, &p.bullet) {
            (Some(icon), _) => Some(BulletChoice::Icon(icon.clone())),
            (None, Some(glyph)) => Some(BulletChoice::Glyph(glyph.clone())),
            (None, None) => None,
        };
        Self {
            tab: if p.list == ListKind::Number {
                Tab::Numbered
            } else {
                Tab::Bulleted
            },
            bullet,
            scheme: p.number_scheme.unwrap_or(NumberScheme::ArabicPeriod),
            start_at: p.start_at.unwrap_or(1),
            size_pct: p.bullet_scale.map_or(100.0, |s| (s * 100.0).round()),
            color: p
                .bullet_color
                .as_ref()
                .map(|c| c.0.clone())
                .unwrap_or_default(),
            margin_left: p.margin_left,
            indent: p.indent,
        }
    }

    /// The paragraph this draft describes, for the preview.
    fn paragraph(&self) -> Paragraph {
        let mut p = Paragraph::default();
        match self.tab {
            Tab::Bulleted => {
                p.list = ListKind::Bullet;
                match &self.bullet {
                    Some(BulletChoice::Glyph(g)) => p.bullet = Some(g.clone()),
                    Some(BulletChoice::Icon(i)) => p.bullet_icon = Some(i.clone()),
                    None => {}
                }
            }
            Tab::Numbered => {
                p.list = ListKind::Number;
                p.number_scheme = Some(self.scheme);
                p.start_at = Some(self.start_at);
            }
        }
        p.bullet_scale = self.scale();
        p.bullet_color = self.color_value().map(coursecraft_course::Color);
        p.margin_left = self.margin_left;
        p.indent = self.indent;
        p
    }

    fn scale(&self) -> Option<f32> {
        ((self.size_pct - 100.0).abs() > 0.5).then(|| {
            (self.size_pct / 100.0).clamp(
                coursecraft_course::BULLET_SCALE_MIN,
                coursecraft_course::BULLET_SCALE_MAX,
            )
        })
    }

    /// The colour when it is a valid `#RRGGBB`.
    fn color_value(&self) -> Option<String> {
        let c = self.color.trim();
        let ok =
            c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit());
        ok.then(|| c.to_owned())
    }

    /// The `text.set_paragraphs` fields; `null` clears what the draft leaves automatic.
    fn fields(&self) -> Json {
        let mut f = json!({
            "bullet_scale": self.scale(),
            "margin_left": self.margin_left,
            "indent": self.indent,
        });
        // Half-typed text in the Colour field leaves the colour alone.
        if self.color.trim().is_empty() {
            f["bullet_color"] = Json::Null;
        } else if let Some(color) = self.color_value() {
            f["bullet_color"] = json!(color);
        }
        match self.tab {
            Tab::Bulleted => {
                f["list"] = json!("bullet");
                f["bullet"] = match &self.bullet {
                    Some(BulletChoice::Glyph(g)) => json!(g),
                    _ => Json::Null,
                };
                f["bullet_icon"] = match &self.bullet {
                    Some(BulletChoice::Icon(i)) => serde_json::to_value(i).unwrap_or(Json::Null),
                    _ => Json::Null,
                };
            }
            Tab::Numbered => {
                f["list"] = json!("number");
                f["number_scheme"] = serde_json::to_value(self.scheme).unwrap_or(Json::Null);
                f["start_at"] = json!(self.start_at);
            }
        }
        f
    }
}

/// The state of the Bullets and Numbering window.
#[derive(Debug, Default)]
pub struct BulletsState {
    pub open: bool,
    draft: Draft,
    /// Bullets used this session, newest first.
    pub recent: Vec<BulletChoice>,
    pub(crate) rect: Option<Rect>,
}

impl BulletsState {
    /// Remember a bullet in Recently used.
    pub fn note_recent(&mut self, choice: BulletChoice) {
        self.recent.retain(|c| *c != choice);
        self.recent.insert(0, choice);
        self.recent.truncate(RECENT_MAX);
    }

    /// Whether `pos` is over the window.
    #[must_use]
    pub fn contains(&self, pos: egui::Pos2) -> bool {
        self.open && self.rect.is_some_and(|r| r.contains(pos))
    }

    /// The bullet the draft holds.
    #[must_use]
    pub fn draft_bullet(&self) -> Option<&BulletChoice> {
        self.draft.bullet.as_ref()
    }

    /// Put a numbered draft in the window, for tests.
    #[cfg(test)]
    pub fn set_draft_for_test(
        &mut self,
        scheme: NumberScheme,
        start_at: u32,
        size_pct: f32,
        margin_left: Option<f32>,
        indent: Option<f32>,
    ) {
        self.draft.tab = Tab::Numbered;
        self.draft.scheme = scheme;
        self.draft.start_at = start_at;
        self.draft.size_pct = size_pct;
        self.draft.margin_left = margin_left;
        self.draft.indent = indent;
    }

    /// Take a bullet picked in the Symbol window or the icon picker into the draft.
    pub fn use_bullet(&mut self, choice: BulletChoice) {
        self.draft.tab = Tab::Bulleted;
        self.draft.bullet = Some(choice);
    }
}

/// Open the window on the selected paragraphs.
pub fn open(editor: &mut crate::Editor) {
    let Some(first) = crate::text_format::state(editor).and_then(|s| s.first_paragraph) else {
        editor.set_status(tl!("Select text or a text object first"));
        return;
    };
    let state = &mut editor.ui.insert_text.bullets;
    state.draft = Draft::from_paragraph(&first);
    state.open = true;
}

/// A bullet picked from the gallery: its fields as one change.
#[must_use]
pub fn choice_fields(choice: &BulletChoice) -> Json {
    match choice {
        BulletChoice::Glyph(g) => json!({ "list": "bullet", "bullet": g, "bullet_icon": null }),
        BulletChoice::Icon(i) => json!({
            "list": "bullet",
            "bullet": null,
            "bullet_icon": serde_json::to_value(i).unwrap_or(Json::Null),
        }),
    }
}

/// The icon `name` in `style` as a bullet, or `None` when the library has no such glyph.
#[must_use]
pub fn icon_choice(name: &str, style: IconStyle) -> Option<BulletChoice> {
    let icon = coursecraft_icons::get(name)?;
    let (used, glyph) = icon.glyph_or_fallback(crate::icon_ui::library_style(style))?;
    let style = match used {
        coursecraft_icons::Style::Filled => IconStyle::Filled,
        coursecraft_icons::Style::Outlined => IconStyle::Outlined,
        coursecraft_icons::Style::Round => IconStyle::Round,
        coursecraft_icons::Style::Sharp => IconStyle::Sharp,
    };
    Some(BulletChoice::Icon(BulletIcon {
        name: name.to_owned(),
        style,
        path: glyph.path.to_owned(),
        even_odd: glyph.even_odd,
    }))
}

fn sample_run(text: &str, size: f32, color: egui::Color32) -> ResolvedTextRun {
    ResolvedTextRun {
        text: text.to_owned(),
        size,
        color,
        bold: false,
        weight: None,
        italic: false,
        underline: false,
        strikethrough: false,
        baseline: coursecraft_course::Baseline::Normal,
        letter_spacing: 0.0,
        font: None,
        link: None,
        highlight: None,
        shadow: false,
        caps: coursecraft_course::TextCaps::None,
        underline_style: None,
        underline_color: None,
    }
}

/// Draw `lines` as paragraphs styled by `style` inside `rect`, with the shared text renderer.
fn paint_sample(ui: &Ui, rect: Rect, style: &Paragraph, lines: &[&str], size: f32) {
    let color = ui.visuals().text_color();
    let text = lines.join("\n");
    let runs = [sample_run(&text, size, color)];
    let paragraphs = vec![style.clone(); lines.len()];
    let laid = coursecraft_render::layout_text(
        ui.ctx(),
        rect,
        1.0,
        &runs,
        &paragraphs,
        Align::Left,
        VAlign::Middle,
        Autofit::None,
    );
    let painter = ui.painter().with_clip_rect(rect);
    for paragraph in &laid.paragraphs {
        painter.galley(paragraph.pos, paragraph.galley.clone(), color);
        if let Some(marker) = &paragraph.marker {
            coursecraft_render::paint_marker(&painter, marker, color);
        }
    }
}

/// A clickable tile showing a bullet choice or a numbering scheme.
fn tile(ui: &mut Ui, style: &Paragraph, selected: bool, hover: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(78.0, 52.0), Sense::click());
    let visuals = ui.style().interact_selectable(&response, selected);
    ui.painter().rect(
        rect,
        coursecraft_render::RADIUS_SM,
        if selected {
            visuals.bg_fill
        } else {
            ui.visuals().extreme_bg_color
        },
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink2(Vec2::new(8.0, 4.0));
    let item = tl!("Item");
    paint_sample(ui, inner, style, &[item, item, item], 11.0);
    crate::widgets::with_pointer(response, true).on_hover_text(hover)
}

fn bullet_style(choice: &BulletChoice) -> Paragraph {
    let mut p = Paragraph {
        list: ListKind::Bullet,
        ..Paragraph::default()
    };
    match choice {
        BulletChoice::Glyph(g) => p.bullet = Some(g.clone()),
        BulletChoice::Icon(i) => p.bullet_icon = Some(i.clone()),
    }
    p
}

fn scheme_style(scheme: NumberScheme) -> Paragraph {
    Paragraph {
        list: ListKind::Number,
        number_scheme: Some(scheme),
        ..Paragraph::default()
    }
}

/// The ready bullets as a wrapped row of tiles. Returns the one clicked.
pub fn bullet_gallery(
    ui: &mut Ui,
    current: Option<&BulletChoice>,
    choices: &[BulletChoice],
) -> Option<BulletChoice> {
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
        for choice in choices {
            let hover = match choice {
                BulletChoice::Glyph(g) => g
                    .chars()
                    .next()
                    .map_or_else(String::new, |c| format!("U+{:04X}", u32::from(c))),
                BulletChoice::Icon(i) => i.name.replace('_', " "),
            };
            if tile(ui, &bullet_style(choice), current == Some(choice), &hover).clicked() {
                picked = Some(choice.clone());
            }
        }
    });
    picked
}

/// The ready bullets as choices.
#[must_use]
pub fn ready_choices() -> Vec<BulletChoice> {
    READY_BULLETS
        .iter()
        .map(|g| BulletChoice::Glyph((*g).to_owned()))
        .collect()
}

fn unit_field(
    ui: &mut Ui,
    value: &mut Option<f32>,
    unit: crate::text_units::TextUnit,
    allow_negative: bool,
) {
    let mut shown = unit.to_display(value.unwrap_or(0.0));
    let lowest = if allow_negative {
        -coursecraft_course::PARAGRAPH_MARGIN_MAX
    } else {
        0.0
    };
    let range = unit.to_display(lowest)..=unit.to_display(coursecraft_course::PARAGRAPH_MARGIN_MAX);
    let response = ui.add(
        egui::DragValue::new(&mut shown)
            .range(range)
            .speed(0.5)
            .suffix(unit.suffix()),
    );
    if response.changed() {
        *value = Some(unit.from_display(shown));
    }
    if ui
        .add_enabled(value.is_some(), egui::Button::new(tl!("Automatic")))
        .on_disabled_hover_text(tl!("Already automatic"))
        .clicked()
    {
        *value = None;
    }
}

/// Draw the Bullets and Numbering window.
pub fn show(editor: &mut crate::Editor, ctx: &egui::Context) {
    if !editor.ui.insert_text.bullets.open {
        editor.ui.insert_text.bullets.rect = None;
        return;
    }
    let unit = editor.ui.prefs.text_unit;
    let mut open = true;
    let mut apply = false;
    let mut cancel = false;
    let mut want_symbol = false;
    let mut want_icon = false;
    let ready = ready_choices();
    let response = Dialog::new(tl!("Bullets and Numbering"))
        .id(Id::unique("bullets_numbering_window"))
        .open(&mut open)
        .width(460.0)
        .show_with_footer(ctx, |dialog| {
            let recent = editor.ui.insert_text.bullets.recent.clone();
            let draft = &mut editor.ui.insert_text.bullets.draft;
            dialog.body(|ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut draft.tab, Tab::Bulleted, tl!("Bulleted"));
                    ui.selectable_value(&mut draft.tab, Tab::Numbered, tl!("Numbered"));
                });
                ui.separator();
                match draft.tab {
                    Tab::Bulleted => {
                        if let Some(c) = bullet_gallery(ui, draft.bullet.as_ref(), &ready) {
                            draft.bullet = Some(c);
                        }
                        if !recent.is_empty() {
                            ui.add_space(coursecraft_render::SPACE_SM);
                            ui.label(RichText::new(tl!("Recently used")).small().weak());
                            if let Some(c) = bullet_gallery(ui, draft.bullet.as_ref(), &recent) {
                                draft.bullet = Some(c);
                            }
                        }
                        ui.add_space(coursecraft_render::SPACE_SM);
                        ui.horizontal(|ui| {
                            want_symbol = ui.button(tl!("Symbol…")).clicked();
                            want_icon = ui.button(tl!("Icon…")).clicked();
                        });
                    }
                    Tab::Numbered => {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                            for scheme in NumberScheme::ALL {
                                let sample = crate::ribbon::scheme_sample(scheme);
                                if tile(ui, &scheme_style(scheme), draft.scheme == scheme, &sample)
                                    .clicked()
                                {
                                    draft.scheme = scheme;
                                }
                            }
                        });
                        ui.add_space(coursecraft_render::SPACE_SM);
                        ui.horizontal(|ui| {
                            ui.label(tl!("Start at"));
                            ui.add(
                                egui::DragValue::new(&mut draft.start_at)
                                    .range(1..=99_999)
                                    .speed(0.2),
                            );
                        });
                    }
                }
                ui.add_space(coursecraft_render::SPACE_SM);
                egui::Grid::new("bullets_numbering_fields")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label(tl!("Size"));
                        ui.add(
                            egui::DragValue::new(&mut draft.size_pct)
                                .range(25.0..=400.0)
                                .speed(1.0)
                                .suffix(" %"),
                        );
                        ui.end_row();
                        ui.label(tl!("Colour"));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut draft.color)
                                    .hint_text(tl!("Same as text"))
                                    .desired_width(110.0),
                            );
                            if draft.color_value().is_none() && !draft.color.trim().is_empty() {
                                ui.label(RichText::new(tl!("Use #RRGGBB")).small().weak());
                            }
                        });
                        ui.end_row();
                        ui.label(tl!("Text starts at"));
                        ui.horizontal(|ui| unit_field(ui, &mut draft.margin_left, unit, false));
                        ui.end_row();
                        ui.label(tl!("Marker position"));
                        ui.horizontal(|ui| unit_field(ui, &mut draft.indent, unit, true));
                        ui.end_row();
                    });
                ui.add_space(coursecraft_render::SPACE_SM);
                ui.label(RichText::new(tl!("Preview")).small().weak());
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 84.0), Sense::hover());
                ui.painter().rect_filled(
                    rect,
                    coursecraft_render::RADIUS_SM,
                    ui.visuals().extreme_bg_color,
                );
                let sample = [tl!("First item"), tl!("Second item"), tl!("Third item")];
                let lines: Vec<&str> = sample.to_vec();
                paint_sample(ui, rect.shrink(6.0), &draft.paragraph(), &lines, 16.0);
            });
            dialog.footer(|ui| {
                ui.horizontal(|ui| {
                    apply = crate::primary_button_enabled(ui, tl!("OK"), true, "").clicked();
                    cancel = ui.button(tl!("Cancel")).clicked();
                });
            });
        });
    editor.ui.insert_text.bullets.rect = response.map(|r| r.response.rect);
    if want_symbol {
        crate::insert_text::open_symbol_for_bullet(editor);
    }
    if want_icon {
        crate::icon_ui::open_bullet_picker(editor);
    }
    let mut applied = false;
    if apply {
        let draft = editor.ui.insert_text.bullets.draft.clone();
        let change = crate::text_format::Change::Bullets(draft.fields());
        applied = crate::text_format::apply(editor, &change);
        if applied
            && draft.tab == Tab::Bulleted
            && let Some(choice) = draft.bullet
        {
            editor.ui.insert_text.bullets.note_recent(choice);
        } else if !applied {
            // Keep the window open so the author's choices are not lost.
            editor.set_status(tl!("Could not apply the bullets. Check the values."));
        }
    }
    if applied || cancel || !open {
        close(editor);
    }
}

/// Close the window and the Symbol and icon pickers that were opened from it.
fn close(editor: &mut crate::Editor) {
    editor.ui.insert_text.bullets.open = false;
    editor.ui.insert_text.bullets.rect = None;
    crate::insert_text::close_bullet_pickers(editor);
}
