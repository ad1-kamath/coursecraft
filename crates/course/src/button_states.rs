//! Theme-derived default states for buttons and button-set members.

use crate::{
    Color, DashStyle, LineJoin, ObjectKind, Outline, Rgba, StateDef, Theme, parse_color,
    relative_luminance,
};

const WHITE: (u8, u8, u8) = (255, 255, 255);
const BLACK: (u8, u8, u8) = (0, 0, 0);
const FALLBACK_ACCENT: (u8, u8, u8) = (37, 99, 235); // #2563EB
const FALLBACK_VISITED_INK: (u8, u8, u8) = (51, 65, 85); // #334155

fn rgb(color: &Color) -> Option<(u8, u8, u8)> {
    parse_color(color).map(|c| (c.r, c.g, c.b))
}

fn hex((r, g, b): (u8, u8, u8)) -> Color {
    Color(format!("#{r:02X}{g:02X}{b:02X}"))
}

fn luminance((r, g, b): (u8, u8, u8)) -> f64 {
    relative_luminance(Rgba { r, g, b, a: 255 })
}

/// Move `a` toward `b` by `t` (`0.0` keeps `a`, `1.0` gives `b`).
fn mix(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    let channel = |x: u8, y: u8| {
        let v = f32::from(x) + (f32::from(y) - f32::from(x)) * t;
        // Clamped to 0..=255 above, so the cast preserves the value.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let v = v.round().clamp(0.0, 255.0) as u8;
        v
    };
    (channel(a.0, b.0), channel(a.1, b.1), channel(a.2, b.2))
}

fn valid_accent(theme: &Theme) -> (u8, u8, u8) {
    rgb(&theme.accent).unwrap_or(FALLBACK_ACCENT)
}

fn resolve_base(theme: &Theme, base_fill: &Color) -> (u8, u8, u8) {
    rgb(base_fill).unwrap_or_else(|| valid_accent(theme))
}

/// Derive the four standard interactive states (`hover`, `down`, `visited`,
/// `disabled`) for a new button from `theme` and its base `fill` colour.
#[must_use]
pub fn default_button_states(theme: &Theme, base_fill: &Color) -> Vec<StateDef> {
    let base = resolve_base(theme, base_fill);
    let lum = luminance(base);

    let hover_rgb = if lum > 0.85 {
        mix(base, BLACK, 0.12)
    } else {
        mix(base, WHITE, 0.16)
    };

    let down_rgb = if lum < 0.08 {
        mix(base, WHITE, 0.18)
    } else {
        mix(base, BLACK, 0.18)
    };

    let visited_target = rgb(&theme.text)
        .filter(|&c| luminance(c) <= 0.85)
        .unwrap_or(FALLBACK_VISITED_INK);
    let visited_rgb = mix(base, visited_target, 0.10);

    let bg_rgb = rgb(&theme.background).unwrap_or(WHITE);
    let disabled_rgb = mix(base, bg_rgb, 0.55);

    vec![
        StateDef {
            name: "hover".to_owned(),
            fill: Some(hex(hover_rgb)),
            ..StateDef::default()
        },
        StateDef {
            name: "down".to_owned(),
            fill: Some(hex(down_rgb)),
            ..StateDef::default()
        },
        StateDef {
            name: "visited".to_owned(),
            fill: Some(hex(visited_rgb)),
            ..StateDef::default()
        },
        StateDef {
            name: "disabled".to_owned(),
            fill: Some(hex(disabled_rgb)),
            opacity: Some(0.55),
            ..StateDef::default()
        },
    ]
}

fn solid_fill(obj_kind: &ObjectKind) -> Option<&Color> {
    match obj_kind {
        ObjectKind::Button { fill, .. } | ObjectKind::Shape { fill, .. } => Some(fill),
        ObjectKind::Path { path } if path.closed => path.fill.as_ref(),
        _ => None,
    }
}

/// Derive a `"selected"` state for an object joining a button set.
#[must_use]
pub fn default_selected_state(theme: &Theme, obj_kind: &ObjectKind) -> StateDef {
    let accent = valid_accent(theme);
    if let Some(fill_color) = solid_fill(obj_kind) {
        let base = resolve_base(theme, fill_color);
        let selected_fill = if luminance(base) < 0.08 {
            mix(base, WHITE, 0.24)
        } else {
            mix(base, BLACK, 0.24)
        };
        let outline_rgb = if base == accent {
            if luminance(accent) < 0.08 {
                mix(accent, WHITE, 0.35)
            } else {
                mix(accent, BLACK, 0.35)
            }
        } else {
            accent
        };
        StateDef {
            name: "selected".to_owned(),
            fill: Some(hex(selected_fill)),
            outline: Some(Outline {
                color: hex(outline_rgb),
                width: 2.5,
                dash: DashStyle::Solid,
                dash_pattern: None,
                join: LineJoin::Round,
                miter_limit: None,
            }),
            ..StateDef::default()
        }
    } else {
        StateDef {
            name: "selected".to_owned(),
            outline: Some(Outline {
                color: hex(accent),
                width: 3.0,
                dash: DashStyle::Solid,
                dash_pattern: None,
                join: LineJoin::Round,
                miter_limit: None,
            }),
            ..StateDef::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Path, PathPoint, PathStyle, ShapeKind};

    #[test]
    fn m96_t2_default_button_states_derive_from_theme() {
        let theme = Theme::default();
        let states = default_button_states(&theme, &theme.accent);
        let names: Vec<&str> = states.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["hover", "down", "visited", "disabled"]);

        let base_lum = luminance(rgb(&theme.accent).expect("valid default accent"));
        let hover_fill = states[0].fill.as_ref().expect("hover fill");
        let down_fill = states[1].fill.as_ref().expect("down fill");
        let visited_fill = states[2].fill.as_ref().expect("visited fill");
        let disabled_fill = states[3].fill.as_ref().expect("disabled fill");

        assert!(hover_fill.is_valid());
        assert!(down_fill.is_valid());
        assert!(visited_fill.is_valid());
        assert!(disabled_fill.is_valid());

        assert!(luminance(rgb(hover_fill).expect("valid")) > base_lum);
        assert!(luminance(rgb(down_fill).expect("valid")) < base_lum);
        assert_ne!(hover_fill, down_fill);
        assert_ne!(visited_fill, hover_fill);
        assert_ne!(visited_fill, down_fill);
        assert_eq!(states[3].opacity, Some(0.55));

        // Changing theme.accent changes the derived colours.
        let alt_theme = Theme {
            accent: Color("#16A34A".to_owned()),
            ..Theme::default()
        };
        let alt_states = default_button_states(&alt_theme, &alt_theme.accent);
        assert_ne!(alt_states[0].fill, states[0].fill);
        assert_ne!(alt_states[1].fill, states[1].fill);

        // Very light base fill darkens on hover so it remains visible.
        let light = Color("#F8FAFC".to_owned());
        let light_states = default_button_states(&theme, &light);
        let light_lum = luminance(rgb(&light).expect("valid"));
        let light_hover_lum =
            luminance(rgb(light_states[0].fill.as_ref().expect("hover")).expect("valid"));
        assert!(light_hover_lum < light_lum);

        // Very dark base fill lightens on down so it remains visible.
        let dark = Color("#050505".to_owned());
        let dark_states = default_button_states(&theme, &dark);
        let dark_lum = luminance(rgb(&dark).expect("valid"));
        let dark_down_lum =
            luminance(rgb(dark_states[1].fill.as_ref().expect("down")).expect("valid"));
        assert!(dark_down_lum > dark_lum);

        // Invalid hex falls back safely without panicking.
        let bad = Color("not-a-color".to_owned());
        let bad_states = default_button_states(&theme, &bad);
        assert_eq!(bad_states.len(), 4);
        assert!(bad_states[0].fill.as_ref().expect("fill").is_valid());
    }

    #[test]
    fn m96_t3_default_selected_state_solid_and_non_solid() {
        let theme = Theme::default();
        let btn = ObjectKind::Button {
            label: "Go".to_owned(),
            fill: theme.accent.clone(),
            fill_style: None,
            style: None,
            icon: None,
            outline: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
        };
        let sel_btn = default_selected_state(&theme, &btn);
        assert_eq!(sel_btn.name, "selected");
        assert!(sel_btn.fill.as_ref().is_some_and(Color::is_valid));
        let outline = sel_btn.outline.as_ref().expect("outline");
        assert_eq!(outline.width, 2.5);
        assert_ne!(outline.color, theme.accent);

        let shape = ObjectKind::Shape {
            shape: ShapeKind::Rectangle,
            fill: Color("#D0D7DE".to_owned()),
            fill_style: None,
            outline: None,
            text: None,
            adjust: Vec::new(),
            reflection: None,
            soft_edge: None,
            effect_3d: None,
        };
        let sel_shape = default_selected_state(&theme, &shape);
        assert_eq!(
            sel_shape.outline.as_ref().expect("outline").color,
            theme.accent
        );

        let img = ObjectKind::Image {
            src: "pic.png".to_owned(),
            alt: String::new(),
            crop: None,
            outline: None,
            shape: None,
            adjust: None,
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            zoomable: false,
            frame: None,
            compression: None,
        };
        let sel_img = default_selected_state(&theme, &img);
        assert!(sel_img.fill.is_none());
        assert_eq!(sel_img.outline.as_ref().expect("outline").width, 3.0);

        let closed_path = ObjectKind::Path {
            path: Path {
                points: vec![
                    PathPoint { x: 0.0, y: 0.0 },
                    PathPoint { x: 10.0, y: 0.0 },
                    PathPoint { x: 10.0, y: 10.0 },
                ],
                style: PathStyle::Straight,
                closed: true,
                subpaths: Vec::new(),
                fill: Some(Color("#10B981".to_owned())),
                fill_style: None,
                outline: Outline {
                    color: Color("#000000".to_owned()),
                    width: 1.0,
                    dash: DashStyle::Solid,
                    dash_pattern: None,
                    join: LineJoin::Miter,
                    miter_limit: None,
                },
                start_end: crate::LineEnd::None,
                end_end: crate::LineEnd::None,
                connector: None,
                start_glue: None,
                end_glue: None,
                text: None,
            },
        };
        let sel_path = default_selected_state(&theme, &closed_path);
        assert!(sel_path.fill.is_some());
    }
}
