//! Apply new theme values to a whole course: every use of the old theme's
//! colours and fonts moves to the new ones.
//!
//! All colours are mapped at once, from the old theme to the new one. Which slot
//! a colour stands for when two slots share it depends on what it colours (see
//! [`slot_order`]). Colours and fonts that equal nothing in the old theme are the
//! author's own and stay. Pictures, palette entries and the player bar are not
//! touched.
//!
//! Every [`Color`] field is covered without naming it: the course is read back
//! with each colour marked (see `recolor::with_marked_colors`), and the marked
//! strings are then mapped in the JSON form, where the path says what each one
//! colours.

mod contrast;

pub use contrast::{DesignContrastSnapshot, design_contrast_snapshot, fix_design_contrast};

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::recolor::{RecolorError, normalize_hex, with_marked_colors};
use crate::{ALL_THEME_COLOR_SLOTS, Color, Course, Slide, Theme, ThemeColorSlot};

/// What [`apply_theme`] changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ThemeReport {
    /// Colours moved to the new theme.
    pub changed: usize,
    /// Font families and weights moved to the new theme.
    pub fonts: usize,
    /// Text colours then switched to keep the text readable.
    pub contrast_fixes: usize,
}

impl ThemeReport {
    /// Every place that changed.
    #[must_use]
    pub fn total(&self) -> usize {
        self.changed
            .saturating_add(self.fonts)
            .saturating_add(self.contrast_fixes)
    }
}

/// The order theme slots are tried for a colour. Text (anything drawn as
/// glyphs) tries the text colours, then the link colours, the accents and last
/// the backgrounds. Everything else tries the accents, the backgrounds and last
/// the text and link colours.
fn slot_order(is_text: bool) -> [ThemeColorSlot; 12] {
    use ThemeColorSlot as S;
    if is_text {
        [
            S::Text,
            S::Text2,
            S::Link,
            S::VisitedLink,
            S::Accent,
            S::Accent2,
            S::Accent3,
            S::Accent4,
            S::Accent5,
            S::Accent6,
            S::Background,
            S::Background2,
        ]
    } else {
        [
            S::Accent,
            S::Accent2,
            S::Accent3,
            S::Accent4,
            S::Accent5,
            S::Accent6,
            S::Background,
            S::Background2,
            S::Text,
            S::Text2,
            S::Link,
            S::VisitedLink,
        ]
    }
}

/// `text` moved from the old theme to the new one, or `None` when it is not one
/// of the old theme's colours or stays the same. Slots the old theme sets are
/// tried before slots it only derives, so a derived value never wins over a
/// stored one. The alpha digits are kept.
fn map_to_new(old: &Theme, new: &Theme, text: &str, is_text: bool) -> Option<String> {
    let normal = normalize_hex(text)?;
    let rgb = normal.get(1..7)?;
    let order = slot_order(is_text);
    let matches = |slot: &ThemeColorSlot| old.effective_slot(*slot).0.get(1..7) == Some(rgb);
    let slot = order
        .iter()
        .filter(|s| old.slot(**s).is_some())
        .chain(order.iter().filter(|s| old.slot(**s).is_none()))
        .find(|s| matches(s))?;
    let target = new.effective_slot(*slot);
    let target_rgb = target.0.get(1..7)?;
    if target_rgb == rgb {
        return None;
    }
    Some(format!("#{target_rgb}{}", normal.get(7..).unwrap_or("")))
}

fn same_family(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// Whether a named text style is for headings.
pub(crate) fn is_heading_style(id: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    matches!(id, "h1" | "h2" | "h3" | "h4") || name.contains("heading") || name.contains("title")
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Body,
    Heading,
}

struct Walk<'a> {
    /// Stands in front of every colour field's text.
    mark: String,
    old: &'a Theme,
    new: &'a Theme,
    colors: bool,
    /// `(slide id, object id)` of every object that fills a title placeholder.
    titles: HashSet<(String, String)>,
    heading_styles: HashSet<String>,
    report: ThemeReport,
}

/// Where the walk is.
#[derive(Clone, Default)]
struct Place {
    key: String,
    parent_key: String,
    in_text_style: bool,
    in_recolor: bool,
    slide: String,
    title: bool,
    /// The family the sibling text style names, for runs without their own.
    family: Option<String>,
}

impl Walk<'_> {
    fn role(&self, family: &str, title: bool) -> Option<Role> {
        let body = same_family(family, &self.old.font);
        let heading = same_family(family, self.old.heading_font_or_body());
        match (body, heading) {
            (true, true) if title => Some(Role::Heading),
            (true, _) => Some(Role::Body),
            (false, true) => Some(Role::Heading),
            (false, false) => None,
        }
    }

    /// Move the `font` and `weight` of a text style or run.
    fn fonts(
        &mut self,
        map: &mut Map<String, Value>,
        inherited: Option<&str>,
        title: bool,
        in_text_style: bool,
    ) {
        let own = map.get("font").and_then(Value::as_str).map(str::to_owned);
        let Some(family) = own.clone().or_else(|| inherited.map(str::to_owned)) else {
            return;
        };
        let Some(role) = self.role(&family, title) else {
            return;
        };
        let (new_family, old_weight, new_weight) = match role {
            Role::Body => (&self.new.font, self.old.font_weight, self.new.font_weight),
            Role::Heading => (
                &self.new.heading_font_or_body().to_owned(),
                self.old.heading_font_weight,
                self.new.heading_font_weight,
            ),
        };
        if own.is_some() && !same_family(&family, new_family) {
            map.insert("font".to_owned(), Value::String(new_family.clone()));
            self.report.fonts = self.report.fonts.saturating_add(1);
        }
        let weight = map.get("weight").and_then(Value::as_u64);
        let bold = map.get("bold").and_then(Value::as_bool).unwrap_or(false);
        if let Some(old_weight) = old_weight
            && weight == Some(u64::from(old_weight))
            && new_weight != Some(old_weight)
        {
            match new_weight {
                Some(w) => map.insert("weight".to_owned(), Value::from(w)),
                None => map.remove("weight"),
            };
            self.report.fonts = self.report.fonts.saturating_add(1);
        } else if role == Role::Heading
            && old_weight.is_none()
            && let Some(w) = new_weight
            && in_text_style
            && bold
            && (weight.is_none() || weight == Some(700))
            && weight != Some(u64::from(w))
        {
            map.insert("weight".to_owned(), Value::from(w));
            self.report.fonts = self.report.fonts.saturating_add(1);
        }
    }

    fn color(&mut self, text: &mut String, place: &Place) {
        let Some(original) = text.strip_prefix(self.mark.as_str()) else {
            return;
        };
        let is_text = matches!(place.key.as_str(), "underline_color" | "bullet_color")
            || (place.key == "color"
                && (place.in_text_style || matches!(place.parent_key.as_str(), "runs" | "icon")));
        let mapped = if self.colors && !place.in_recolor {
            map_to_new(self.old, self.new, original, is_text)
        } else {
            None
        };
        if mapped.is_some() {
            self.report.changed = self.report.changed.saturating_add(1);
        }
        *text = mapped.unwrap_or_else(|| original.to_owned());
    }

    fn value(&mut self, value: &mut Value, place: &Place) {
        match value {
            Value::String(text) => self.color(text, place),
            Value::Array(items) => {
                for item in items {
                    self.value(item, place);
                }
            }
            Value::Object(map) => self.object(map, place),
            _ => {}
        }
    }

    fn object(&mut self, map: &mut Map<String, Value>, place: &Place) {
        let mut here = place.clone();
        let id = map.get("id").and_then(Value::as_str).map(str::to_owned);
        if let Some(id) = &id {
            if map.contains_key("title") && map.contains_key("objects") {
                here.slide.clone_from(id);
            }
            if map.contains_key("frame") && map.contains_key("kind") {
                let placeholder = map.get("placeholder").and_then(Value::as_str) == Some("title");
                let linked = map
                    .get("kind")
                    .and_then(|k| k.get("text_style"))
                    .and_then(Value::as_str)
                    .is_some_and(|s| self.heading_styles.contains(s));
                here.title = placeholder
                    || linked
                    || self.titles.contains(&(here.slide.clone(), id.clone()));
            } else if let Some(name) = map.get("name").and_then(Value::as_str)
                && map.contains_key("style")
            {
                // A named text style of the course.
                here.title = is_heading_style(id, name);
            }
        }
        let text_style = map.contains_key("font") && map.contains_key("size");
        here.in_text_style = text_style;
        if text_style || place.key == "runs" || place.key == "caption_style" {
            self.fonts(map, place.family.as_deref(), here.title, text_style);
        }
        let own_family = map
            .get("style")
            .or_else(|| map.get("text_style"))
            .and_then(|s| s.get("font"))
            .and_then(Value::as_str)
            .or_else(|| {
                map.get("kind").and_then(|k| {
                    k.get("style")
                        .or_else(|| k.get("text").and_then(|t| t.get("style")))
                        .and_then(|s| s.get("font"))
                        .and_then(Value::as_str)
                })
            })
            .map(str::to_owned);
        if own_family.is_some() {
            here.family = own_family;
        }
        // Runs sit beside their style, so the family is read before it moves.
        // Visit them first.
        let mut keys: Vec<String> = map.keys().cloned().collect();
        keys.sort_by_key(|k| k != "runs");
        for key in keys {
            let Some(child) = map.get_mut(&key) else {
                continue;
            };
            let mut next = here.clone();
            next.parent_key.clone_from(&place.key);
            next.in_recolor |= key == "recolor";
            if key == "prompt_style" {
                next.title = true;
            } else if key == "answer_style" {
                next.title = false;
            }
            next.key = key;
            self.value(child, &next);
        }
    }
}

/// Every slide, master, template and the feedback layouts.
fn all_slides(course: &Course) -> impl Iterator<Item = &Slide> {
    course
        .scenes
        .iter()
        .flat_map(|s| &s.slides)
        .chain(course.banks.iter().flat_map(|b| &b.slides))
        .chain(&course.masters)
        .chain(&course.templates)
        .chain(course.feedback_layouts.as_ref())
}

/// A copy of `course` with `theme` in place of its own, and every use of the old
/// theme's colours, fonts and weights moved to `theme`'s. Text that a changed
/// colour would leave under 4.5:1 against a solid backdrop takes the new text or
/// background colour. The palette and the player bar come from `theme` as they
/// are.
///
/// # Errors
/// [`RecolorError::Round`] when the course cannot be written out and read back.
pub fn apply_theme(course: &Course, theme: &Theme) -> Result<(Course, ThemeReport), RecolorError> {
    apply_theme_with(course, theme, |_, _| {})
}

/// [`apply_theme`], with `redraw` called on the old course and the recoloured one before text
/// that became hard to read is fixed.
///
/// # Errors
/// As [`apply_theme`].
pub fn apply_theme_with(
    course: &Course,
    theme: &Theme,
    redraw: impl FnOnce(&Course, &mut Course),
) -> Result<(Course, ThemeReport), RecolorError> {
    let old = &course.theme;
    let mut out = course.clone();
    out.theme = theme.clone();
    let colors = ALL_THEME_COLOR_SLOTS
        .into_iter()
        .any(|s| old.effective_slot(s) != theme.effective_slot(s));
    let fonts = old.font != theme.font
        || old.heading_font != theme.heading_font
        || old.font_weight != theme.font_weight
        || old.heading_font_weight != theme.heading_font_weight;
    if !colors && !fonts {
        return Ok((out, ThemeReport::default()));
    }

    let round = |e: serde_json::Error| RecolorError::Round(e.to_string());
    let mut source = course.clone();
    source.theme = Theme::default();
    let value = serde_json::to_value(&source).map_err(round)?;
    // A mark no text in the course holds, whatever an author typed.
    let written = value.to_string();
    let mut mark = "\u{E000}color:".to_owned();
    while written.contains(&mark) {
        mark.push('\u{E000}');
    }
    let marked: Course =
        with_marked_colors(&mark, || serde_json::from_value(value)).map_err(round)?;
    let mut value = serde_json::to_value(&marked).map_err(round)?;

    let titles = all_slides(course)
        .filter_map(|s| {
            course
                .slide_title_object(s)
                .map(|o| (s.id.clone(), o.id.clone()))
        })
        .collect();
    let heading_styles = ["h1", "h2", "h3", "h4"]
        .into_iter()
        .map(str::to_owned)
        .chain(
            course
                .text_styles
                .iter()
                .filter(|s| is_heading_style(&s.id, &s.name))
                .map(|s| s.id.clone()),
        )
        .collect();
    let mut walk = Walk {
        mark,
        old,
        new: theme,
        colors,
        titles,
        heading_styles,
        report: ThemeReport::default(),
    };
    walk.value(&mut value, &Place::default());
    let mut report = walk.report;

    let mut mapped: Course = serde_json::from_value(value).map_err(round)?;
    mapped.theme = theme.clone();
    redraw(course, &mut mapped);
    if colors {
        report.changed = report
            .changed
            .saturating_add(contrast::button_states(course, &mut mapped));
        report.contrast_fixes = contrast::fix(course, &mut mapped);
    }
    Ok((mapped, report))
}

/// `color`'s RGB with the alpha digits of `like`.
fn with_alpha_of(color: &Color, like: &Color) -> Option<Color> {
    let rgb = normalize_hex(&color.0)?.get(1..7)?.to_owned();
    let alpha = normalize_hex(&like.0).and_then(|n| n.get(7..).map(str::to_owned));
    Some(Color(format!("#{rgb}{}", alpha.unwrap_or_default())))
}
