//! The unit font sizes are shown in: points (the default, as Storyline and
//! PowerPoint do) or slide pixels.
//!
//! The course model always stores a size in slide px (CSS px, 96 dpi), and the
//! importers convert points at 4/3 px per point. The unit only changes what the
//! editor shows and what a typed number means.

use serde::{Deserialize, Serialize};

use crate::text_format::SIZES;

/// Slide px per point (96 dpi).
const PX_PER_POINT: f32 = 4.0 / 3.0;

/// How font sizes are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextUnit {
    /// Points, as Storyline and PowerPoint show them.
    #[default]
    Points,
    /// Slide pixels, the unit the course stores.
    Pixels,
}

impl TextUnit {
    /// The model value `px` (slide px) in this unit, rounded to 0.1 in both
    /// units, the same as the field shows it. Without the rounding in pixels, a
    /// field that shows `26.7 px` for 26.6667 px would parse its text back on
    /// blur and write 26.7 (an edit and an undo step the author never made).
    #[must_use]
    pub fn to_display(self, px: f32) -> f32 {
        let v = match self {
            Self::Points => px / PX_PER_POINT,
            Self::Pixels => px,
        };
        (v * 10.0).round() / 10.0
    }

    /// The model value (slide px) of `v` shown in this unit.
    #[must_use]
    pub fn from_display(self, v: f32) -> f32 {
        match self {
            Self::Points => v * PX_PER_POINT,
            Self::Pixels => v,
        }
    }

    /// Slide px per one unit.
    fn px_per_unit(self) -> f32 {
        match self {
            Self::Points => PX_PER_POINT,
            Self::Pixels => 1.0,
        }
    }

    /// The suffix after a size, such as `" pt"`.
    #[must_use]
    pub fn suffix(self) -> String {
        match self {
            Self::Points => tl!(" pt").to_owned(),
            Self::Pixels => tl!(" px").to_owned(),
        }
    }

    /// `px` as shown: the number without a trailing `.0`.
    #[must_use]
    pub fn format(self, px: f32) -> String {
        Self::format_display(self.to_display(px))
    }

    /// A value already in this unit: the number without a trailing `.0`.
    #[must_use]
    pub fn format_display(v: f32) -> String {
        if (v - v.round()).abs() < 0.05 {
            format!("{}", v.round() as i32)
        } else {
            format!("{v:.1}")
        }
    }

    /// The sizes offered (8 to 96 in this unit), as slide px.
    #[must_use]
    pub fn presets(self) -> Vec<f32> {
        SIZES.iter().map(|v| self.from_display(*v)).collect()
    }

    /// Whether `a` and `b` show the same in this unit. A field left unchanged
    /// parses its rounded text back, which would drift the stored px (17 px
    /// shows 12.8 pt and parses to 17.0667 px); equal displays are no edit.
    #[must_use]
    pub fn same(self, a: f32, b: f32) -> bool {
        (a - b).abs() < 0.001 || self.to_display(a) == self.to_display(b)
    }

    /// A typed size (suffix allowed) as slide px.
    #[must_use]
    pub fn parse(self, text: &str) -> Option<f64> {
        self.parse_display(text)
            .map(|v| f64::from(self.from_display(v as f32)))
    }

    /// A typed size (suffix allowed) as a number in this unit.
    #[must_use]
    pub fn parse_display(self, text: &str) -> Option<f64> {
        let t = text
            .trim()
            .trim_end_matches(self.suffix().trim())
            .trim()
            .replace(',', ".");
        let v: f32 = t.parse().ok()?;
        v.is_finite().then(|| f64::from(v))
    }

    /// A size field over a value in slide px, dragged and typed in this unit.
    ///
    /// The drag runs in display units (`speed` of them per dragged screen px), so a
    /// drag in points lands on whole points. The px value is only written when the
    /// shown number changed, so focusing and leaving a field never drifts it.
    /// `range` is in slide px; `mixed` shows "Mixed" in place of the number.
    pub fn drag_px(
        self,
        ui: &mut egui::Ui,
        value_px: &mut f32,
        speed: f64,
        range: std::ops::RangeInclusive<f32>,
        mixed: bool,
    ) -> egui::Response {
        let shown = self.to_display(*value_px);
        // A mixed field stands on a value nobody set: typing that very number is an edit too, so
        // the field starts a hair off it.
        let mut display = f64::from(shown) + if mixed { 0.001 } else { 0.0 };
        let per = self.px_per_unit();
        let (lo, hi) = (
            f64::from(*range.start() / per),
            f64::from(*range.end() / per),
        );
        let this = self;
        let r = ui.add(
            egui::DragValue::new(&mut display)
                .speed(speed)
                .range(lo..=hi)
                .custom_formatter(move |v, _| {
                    if mixed {
                        tl!("Mixed").to_owned()
                    } else {
                        format!("{}{}", Self::format_display(v as f32), this.suffix())
                    }
                })
                .custom_parser(move |s| this.parse_display(s)),
        );
        let new = display as f32;
        if r.changed() && new.is_finite() && new != shown {
            *value_px = self.from_display(new).clamp(*range.start(), *range.end());
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_round_trip() {
        assert_eq!(TextUnit::Points.to_display(16.0), 12.0);
        assert_eq!(TextUnit::Points.from_display(12.0), 16.0);
        assert_eq!(TextUnit::Points.to_display(26.6667), 20.0);
        assert_eq!(TextUnit::Points.to_display(17.0), 12.8);
        assert_eq!(TextUnit::Pixels.to_display(17.3), 17.3);
        assert_eq!(TextUnit::Pixels.from_display(17.3), 17.3);
    }

    #[test]
    fn points_presets_are_point_values() {
        let p = TextUnit::Points.presets();
        assert_eq!(p[0], 8.0 * 4.0 / 3.0);
        assert_eq!(TextUnit::Points.to_display(p[p.len() - 1]), 96.0);
        assert_eq!(TextUnit::Pixels.presets()[0], 8.0);
    }

    #[test]
    fn typed_sizes_parse_back_to_px() {
        assert_eq!(TextUnit::Points.parse("24"), Some(32.0));
        assert_eq!(TextUnit::Points.parse("24 pt"), Some(32.0));
        assert_eq!(TextUnit::Pixels.parse("18 px"), Some(18.0));
        assert_eq!(TextUnit::Points.parse("abc"), None);
        assert_eq!(TextUnit::Points.format(26.6667), "20");
        assert_eq!(TextUnit::Points.format(17.0), "12.8");
    }

    fn harness(unit: TextUnit) -> crate::test_harness::TestHarness {
        harness_with(unit, 26.6667)
    }

    fn harness_with(unit: TextUnit, size: f32) -> crate::test_harness::TestHarness {
        use coursecraft_course::{Course, ObjectKind, TextStyle};
        let json = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/hello-course/course.json"
        ))
        .expect("hello course");
        let mut course = Course::from_json(&json).expect("valid course");
        let mut text = course.scenes[0].slides[0].objects[0].clone();
        text.id = "tu".into();
        text.states.clear();
        text.kind = ObjectKind::Text {
            fill: None,
            text: "Hello".into(),
            style: TextStyle {
                size,
                ..Default::default()
            },
            runs: Vec::new(),
            paragraphs: Vec::new(),
            autofit: Default::default(),
            text_style: None,
            outline: None,
            point_text: false,
        };
        course.scenes[0].slides[0].objects.push(text);
        let mut h = crate::test_harness::TestHarness::new_with_size(course, (1280.0, 1200.0));
        h.editor.set_text_unit(unit);
        h.editor.selection.slide = "s-intro".into();
        h.editor.selection.object = Some("tu".into());
        h.editor.ui.properties_tab = crate::properties::PropertiesTab::Object;
        h.idle_frame();
        h.idle_frame();
        h
    }

    fn size_of(h: &crate::test_harness::TestHarness) -> f32 {
        let (obj, _) = h
            .editor
            .session
            .course
            .slide("s-intro")
            .and_then(|s| s.object("tu"))
            .expect("tu");
        match &obj.kind {
            coursecraft_course::ObjectKind::Text { style, runs, .. } => {
                runs.first().and_then(|r| r.size).unwrap_or(style.size)
            }
            other => panic!("expected Text, got {other:?}"),
        }
    }

    #[test]
    fn font_size_field_shows_points() {
        let mut h = harness(TextUnit::Points);
        let panel = h.right_panel_rect();
        assert!(
            h.find_text_in("20 pt", panel).is_some(),
            "26.6667 px shows as 20 pt"
        );
        let label = h.find_text_in("Font size", panel).expect("Font size label");
        h.set_field(egui::pos2(panel.min.x + 150.0, label.y), "24");
        assert!((size_of(&h) - 32.0).abs() < 0.01, "24 pt is 32 px");
    }

    #[test]
    fn font_size_field_shows_pixels_when_chosen() {
        let mut h = harness(TextUnit::Pixels);
        let panel = h.right_panel_rect();
        assert!(h.find_text_in("26.7 px", panel).is_some());
        let label = h.find_text_in("Font size", panel).expect("Font size label");
        h.set_field(egui::pos2(panel.min.x + 150.0, label.y), "24");
        assert!((size_of(&h) - 24.0).abs() < 0.01);
    }

    #[test]
    fn grow_font_steps_over_point_sizes() {
        use crate::text_format::step_size;
        // 20 pt grows to 24 pt; 12 pt shrinks to 11 pt.
        let up = step_size(26.6667, true, TextUnit::Points);
        assert_eq!(TextUnit::Points.to_display(up), 24.0);
        let down = step_size(16.0, false, TextUnit::Points);
        assert_eq!(TextUnit::Points.to_display(down), 11.0);
        // Pixels keep the list as px.
        assert_eq!(step_size(16.0, true, TextUnit::Pixels), 18.0);
    }

    fn blur(h: &mut crate::test_harness::TestHarness, field: egui::Pos2) {
        h.click_at(field);
        h.idle_frame();
        let panel = h.right_panel_rect();
        h.click_at(egui::pos2(panel.min.x + 10.0, panel.min.y + 10.0));
        h.idle_frame();
    }

    #[test]
    fn focus_and_blur_does_not_drift_font_size_in_points() {
        for px in [17.0, 15.0] {
            let mut h = harness_with(TextUnit::Points, px);
            let panel = h.right_panel_rect();
            let label = h.find_text_in("Font size", panel).expect("label");
            let field = egui::pos2(panel.min.x + 150.0, label.y);
            let rev = h.editor.session.revision;
            blur(&mut h, field);
            assert_eq!(size_of(&h), px, "size drifted");
            assert_eq!(h.editor.session.revision, rev, "spurious undo step");
        }
    }

    #[test]
    fn focus_and_blur_does_not_drift_font_size_in_pixels() {
        // 26.6667 px (an imported 20 pt) shows as 26.7 px; leaving the field
        // must not write 26.7.
        assert_eq!(TextUnit::Pixels.to_display(26.6667), 26.7);
        assert!(TextUnit::Pixels.same(26.6667, 26.7));
        let mut h = harness_with(TextUnit::Pixels, 26.6667);
        let panel = h.right_panel_rect();
        let label = h.find_text_in("Font size", panel).expect("label");
        let field = egui::pos2(panel.min.x + 150.0, label.y);
        let rev = h.editor.session.revision;
        blur(&mut h, field);
        assert_eq!(size_of(&h), 26.6667, "size drifted");
        assert_eq!(h.editor.session.revision, rev, "spurious undo step");
    }

    #[test]
    fn dragging_a_size_in_points_lands_on_whole_points() {
        for dx in [7.0_f32, 13.0, -9.0] {
            let mut h = harness_with(TextUnit::Points, 26.6667);
            let panel = h.right_panel_rect();
            let label = h.find_text_in("Font size", panel).expect("label");
            let field = egui::pos2(panel.min.x + 150.0, label.y);
            h.drag_value_by(field, dx, 6);
            let pt = size_of(&h) * 3.0 / 4.0;
            assert!(
                (pt - pt.round()).abs() < 0.01,
                "drag by {dx} gave {pt} pt ({} px)",
                size_of(&h)
            );
            assert!((pt - 20.0).abs() > 0.5, "the drag moved the size: {pt}");
        }
    }

    #[test]
    fn typing_a_new_point_size_still_commits() {
        let mut h = harness_with(TextUnit::Points, 17.0);
        let panel = h.right_panel_rect();
        let label = h.find_text_in("Font size", panel).expect("label");
        h.set_field(egui::pos2(panel.min.x + 150.0, label.y), "14");
        assert!((size_of(&h) - 18.6667).abs() < 0.001, "{}", size_of(&h));
    }

    #[test]
    fn focus_and_blur_does_not_drift_timer_size_in_points() {
        use coursecraft_course::{ObjectKind, TextStyle, TimerFormat};
        let h = harness(TextUnit::Points);
        let slide = h.editor.session.course.scenes[0].slides[0].clone();
        let mut timer = slide.objects[0].clone();
        timer.id = "tm".into();
        timer.states.clear();
        timer.kind = ObjectKind::Timer {
            duration_ms: 30_000,
            format: TimerFormat::MmSs,
            autostart: true,
            style: TextStyle {
                size: 17.0,
                ..Default::default()
            },
        };
        let mut course = h.editor.session.course.clone();
        course.scenes[0].slides[0].objects.push(timer);
        let mut h = crate::test_harness::TestHarness::new_with_size(course, (1280.0, 1200.0));
        h.editor.set_text_unit(TextUnit::Points);
        h.editor.selection.slide = "s-intro".into();
        h.editor.selection.object = Some("tm".into());
        h.editor.ui.properties_tab = crate::properties::PropertiesTab::Object;
        h.idle_frame();
        h.idle_frame();
        let field = h
            .scroll_right_panel_to("12.8 pt")
            .expect("timer size field");
        let rev = h.editor.session.revision;
        blur(&mut h, field);
        let (obj, _) = h
            .editor
            .session
            .course
            .slide("s-intro")
            .and_then(|s| s.object("tm"))
            .expect("tm");
        match &obj.kind {
            ObjectKind::Timer { style, .. } => assert_eq!(style.size, 17.0),
            other => panic!("{other:?}"),
        }
        assert_eq!(h.editor.session.revision, rev);
    }
}
