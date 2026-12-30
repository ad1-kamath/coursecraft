//! The ribbon's galleries (docs/ui/ribbon.md › Design, Transitions, Animations):
//! a row of tiles in the tab, all of them under ▾, and the options beside them
//! (effect direction, duration, Apply To All). A pick is one command.

use coursecraft_course::{
    AnimEffect, Animation, Direction, EFFECTS, Easing, Object, Slide, Transition, TransitionEffect,
};
use coursecraft_render::Icon;
use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Rect, Response, Sense, Stroke, Ui};
use serde_json::json;

use super::spec::{EffectOp, Gallery, Item, Motion};
use crate::Editor;

/// One tile of a gallery.
pub struct Tile {
    pub label: &'static str,
    pub icon: Icon,
    /// A theme's background, accent and text colours, drawn instead of the icon.
    pub swatch: Option<[Color32; 3]>,
    /// An entrance/exit effect, drawn by its own sample function instead of the icon
    /// (`effect_art`); `true` for an exit.
    pub effect: Option<(AnimEffect, bool)>,
    /// An emphasis effect, drawn by its own sample function (amber).
    pub emphasis: Option<coursecraft_course::EmphasisEffect>,
    /// A slide transition, drawn by its own sample (old slide grey, new slide accent).
    pub transition: Option<TransitionEffect>,
    /// A table style, drawn as a small styled grid.
    pub table: Option<coursecraft_course::TableStyle>,
    /// A spotlight effect id, drawn by `sample_spotlight_effect`; `true` for an exit.
    pub spotlight: Option<(&'static str, bool)>,
    pub selected: bool,
    /// Why this tile cannot be picked for the current selection (drawn disabled, the reason
    /// on hover); `None` when it can. A gallery lists every effect and says here which ones
    /// the selection allows.
    pub disabled: Option<&'static str>,
}

/// A built-in theme: its name and the colours `course.set_theme` sets.
struct ThemePreset {
    name: &'static str,
    accent: &'static str,
    background: &'static str,
    text: &'static str,
    text_2: &'static str,
    background_2: &'static str,
    accent_2: &'static str,
    accent_3: &'static str,
    accent_4: &'static str,
    accent_5: &'static str,
    accent_6: &'static str,
    link: &'static str,
    visited_link: &'static str,
}

/// CourseCraft's own theme presets (colours chosen for contrast, not copied).
const THEMES: &[ThemePreset] = &[
    ThemePreset {
        name: "CourseCraft",
        accent: "#2F6FEB",
        background: "#FFFFFF",
        text: "#1F1F1F",
        text_2: "#20304A",
        background_2: "#E9F0FC",
        accent_2: "#167C80",
        accent_3: "#8B52A3",
        accent_4: "#BF6545",
        accent_5: "#587E38",
        accent_6: "#AE4872",
        link: "#174CA8",
        visited_link: "#713883",
    },
    ThemePreset {
        name: "Lagoon",
        accent: "#0C8080",
        background: "#F4FBFB",
        text: "#123536",
        text_2: "#18494A",
        background_2: "#E0F3F1",
        accent_2: "#337AB0",
        accent_3: "#6369A6",
        accent_4: "#AB6840",
        accent_5: "#52844C",
        accent_6: "#B04E7C",
        link: "#075D65",
        visited_link: "#674080",
    },
    ThemePreset {
        name: "Meadow",
        accent: "#37823A",
        background: "#F7FAF2",
        text: "#1E2D1A",
        text_2: "#30452A",
        background_2: "#EAF1DD",
        accent_2: "#708A31",
        accent_3: "#26837B",
        accent_4: "#5B79A1",
        accent_5: "#A95C4A",
        accent_6: "#856495",
        link: "#2D642D",
        visited_link: "#67467C",
    },
    ThemePreset {
        name: "Ember",
        accent: "#C84B25",
        background: "#FFF8F3",
        text: "#33201A",
        text_2: "#543027",
        background_2: "#F9E9DF",
        accent_2: "#B77925",
        accent_3: "#AA526A",
        accent_4: "#79649B",
        accent_5: "#427F88",
        accent_6: "#6C843C",
        link: "#963619",
        visited_link: "#743C74",
    },
    ThemePreset {
        name: "Plum",
        accent: "#7A3E9D",
        background: "#FBF7FD",
        text: "#2A1A33",
        text_2: "#473053",
        background_2: "#F1E7F6",
        accent_2: "#AA527E",
        accent_3: "#5D64AD",
        accent_4: "#267E89",
        accent_5: "#AD6844",
        accent_6: "#637F43",
        link: "#623185",
        visited_link: "#8A365E",
    },
    ThemePreset {
        name: "Slate",
        accent: "#4C6A88",
        background: "#F3F5F7",
        text: "#1C2630",
        text_2: "#31465B",
        background_2: "#E1E8EF",
        accent_2: "#367F83",
        accent_3: "#6569A0",
        accent_4: "#9A623D",
        accent_5: "#5D7C4F",
        accent_6: "#A35572",
        link: "#365474",
        visited_link: "#654780",
    },
    ThemePreset {
        name: "Night",
        accent: "#F2B13A",
        background: "#1B1F27",
        text: "#F1F3F6",
        text_2: "#D9E5F4",
        background_2: "#293344",
        accent_2: "#64B5C5",
        accent_3: "#AB9DE8",
        accent_4: "#F38477",
        accent_5: "#8BCB8E",
        accent_6: "#ED90B0",
        link: "#8AC6FF",
        visited_link: "#D7AFFF",
    },
    ThemePreset {
        name: "Ink",
        accent: "#E55A76",
        background: "#101820",
        text: "#EDEFF2",
        text_2: "#D9E8ED",
        background_2: "#22313E",
        accent_2: "#70B9AC",
        accent_3: "#97A7E9",
        accent_4: "#F1AB72",
        accent_5: "#BBCD7A",
        accent_6: "#CD96D6",
        link: "#72D2D7",
        visited_link: "#E6A8E1",
    },
];

impl ThemePreset {
    fn colors(&self) -> [(coursecraft_course::ThemeColorSlot, &'static str); 12] {
        use coursecraft_course::ThemeColorSlot as Slot;
        [
            (Slot::Text, self.text),
            (Slot::Background, self.background),
            (Slot::Text2, self.text_2),
            (Slot::Background2, self.background_2),
            (Slot::Accent, self.accent),
            (Slot::Accent2, self.accent_2),
            (Slot::Accent3, self.accent_3),
            (Slot::Accent4, self.accent_4),
            (Slot::Accent5, self.accent_5),
            (Slot::Accent6, self.accent_6),
            (Slot::Link, self.link),
            (Slot::VisitedLink, self.visited_link),
        ]
    }

    fn matches(&self, theme: &coursecraft_course::Theme) -> bool {
        let legacy = coursecraft_course::OPTIONAL_THEME_COLOR_SLOTS
            .into_iter()
            .all(|slot| theme.slot(slot).is_none());
        self.colors().into_iter().all(|(slot, hex)| {
            theme
                .slot(slot)
                .map_or(legacy && !slot.is_required(), |color| {
                    same_color(&color.0, hex)
                })
        })
    }
}

#[cfg(test)]
#[test]
fn m100_52_builtin_theme_presets_fill_all_slots_and_pass_contrast() {
    use coursecraft_course::{ALL_THEME_COLOR_SLOTS, Course, ThemeColorSlot as Slot};

    assert_eq!(THEMES.len(), 8);
    for (index, preset) in THEMES.iter().enumerate() {
        let course = Course::from_json(include_str!(
            "../../../../examples/hello-course/course.json"
        ))
        .expect("example course");
        let mut editor = Editor::new(course);
        apply(&mut editor, Gallery::Themes, index);
        assert_eq!(editor.session.undo_names().len(), 1);
        let course = &editor.session.course;
        let read = |slot: Slot| {
            let color = course
                .theme
                .slot(slot)
                .unwrap_or_else(|| panic!("{} lacks {}", preset.name, slot.key()));
            assert_eq!(color.0.len(), 7);
            coursecraft_course::parse_color(color).expect("valid hex")
        };
        for slot in ALL_THEME_COLOR_SLOTS {
            read(slot);
        }
        let accent = read(Slot::Accent);
        let label = coursecraft_course::button_label_color(accent, None);
        let ratio = coursecraft_course::contrast_ratio(label, accent);
        assert!(ratio >= 4.5, "{} button label: {ratio}", preset.name);
        for (fg, bg) in [
            (Slot::Text, Slot::Background),
            (Slot::Text2, Slot::Background2),
            (Slot::Link, Slot::Background),
            (Slot::VisitedLink, Slot::Background),
        ] {
            let ratio = coursecraft_course::contrast_ratio(read(fg), read(bg));
            assert!(
                ratio >= 4.5,
                "{} {} contrast: {ratio}",
                preset.name,
                fg.key()
            );
        }
        assert!(
            !course.audit().findings.iter().any(|finding| {
                finding.check == "contrast" && finding.slide.is_none() && finding.object.is_none()
            }),
            "{} has a theme contrast finding",
            preset.name
        );
    }
}

fn hex(color: &str) -> Color32 {
    coursecraft_render::parse_color(&coursecraft_course::Color(color.to_owned()))
        .unwrap_or(Color32::GRAY)
}

fn same_color(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// Return the matching built-in theme name for `theme`, or `"Custom"`.
pub(crate) fn active_theme_name(theme: &coursecraft_course::Theme) -> &'static str {
    THEMES
        .iter()
        .find(|t| t.matches(theme))
        .map_or("Custom", |t| t.name)
}

fn slide(editor: &Editor) -> Option<&Slide> {
    editor.session.course.slide(&editor.selection.slide)
}

/// The selected objects of the current slide.
fn objects(editor: &Editor) -> Vec<&Object> {
    let Some(slide) = slide(editor) else {
        return Vec::new();
    };
    editor
        .selection
        .ids()
        .iter()
        .filter_map(|id| slide.object(id).map(|(o, _)| o))
        .collect()
}

fn animation(object: &Object, motion: Motion) -> Option<&Animation> {
    match motion {
        Motion::Entrance => object.entrance.as_ref(),
        Motion::Exit => object.exit.as_ref(),
        Motion::Transition => None,
    }
}

fn group_animation(group: &coursecraft_course::Group, motion: Motion) -> Option<&Animation> {
    match motion {
        Motion::Entrance => group.entrance.as_ref(),
        Motion::Exit => group.exit.as_ref(),
        Motion::Transition => None,
    }
}

fn selected_animation(editor: &Editor, motion: Motion) -> Option<Animation> {
    if let Some(gid) = editor.selected_group_for_animation() {
        return slide(editor)
            .and_then(|s| s.group(&gid))
            .and_then(|(g, _)| group_animation(g, motion))
            .cloned();
    }
    objects(editor)
        .first()
        .and_then(|o| animation(o, motion))
        .cloned()
}

fn transition_index(t: Option<&Transition>) -> usize {
    t.and_then(|t| {
        coursecraft_course::TRANSITIONS
            .iter()
            .position(|d| d.id == t.effect.id())
    })
    .map_or(0, |i| i + 1)
}

/// Transition `def` keeping the options of `old` that it also takes.
fn transition_like(
    def: &coursecraft_course::TransitionDef,
    old: Option<&TransitionEffect>,
) -> Option<TransitionEffect> {
    let fx = def.options_like.map(|like| {
        old.and_then(TransitionEffect::as_effect)
            .map_or_else(|| AnimEffect::new(like), |f| f.switched_to(like))
    });
    TransitionEffect::from_parts(def.id, fx.as_ref())
}

/// Tile index of an animation: 0 is None, then the registry in order. An unknown effect
/// selects no tile.
fn effect_index(a: Option<&Animation>) -> Option<usize> {
    match a {
        None => Some(0),
        Some(a) => EFFECTS
            .iter()
            .position(|d| d.id == a.effect.id)
            .map(|i| i + 1),
    }
}

/// The tiles of `gallery`, with the current one selected.
#[must_use]
pub fn tiles(editor: &Editor, gallery: Gallery) -> Vec<Tile> {
    match gallery {
        Gallery::Themes => {
            let theme = &editor.session.course.theme;
            THEMES
                .iter()
                .map(|t| Tile {
                    label: t.name,
                    icon: Icon::Palette,
                    swatch: Some([hex(t.background), hex(t.accent), hex(t.text)]),
                    effect: None,
                    emphasis: None,
                    transition: None,
                    table: None,
                    spotlight: None,
                    disabled: None,
                    selected: t.matches(theme),
                })
                .collect()
        }
        Gallery::Transitions => {
            let current = slide(editor).map(|s| transition_index(s.transition.as_ref()));
            let old = slide(editor)
                .and_then(|s| s.transition.as_ref())
                .map(|t| t.effect.clone());
            let none = Tile {
                label: "None",
                icon: Icon::XCircle,
                swatch: None,
                effect: None,
                emphasis: None,
                transition: None,
                table: None,
                spotlight: None,
                disabled: None,
                selected: current == Some(0),
            };
            std::iter::once(none)
                .chain(
                    coursecraft_course::TRANSITIONS
                        .iter()
                        .enumerate()
                        .map(|(i, d)| Tile {
                            label: d.label,
                            icon: Icon::FilmStrip,
                            swatch: None,
                            effect: None,
                            emphasis: None,
                            transition: transition_like(d, old.as_ref()),
                            table: None,
                            spotlight: None,
                            disabled: None,
                            selected: current == Some(i + 1),
                        }),
                )
                .collect()
        }
        Gallery::Entrance | Gallery::Exit if spotlight_selection(editor).is_some() => {
            spotlight_effect_tiles(editor, gallery)
        }
        Gallery::Entrance | Gallery::Exit => {
            let motion = motion_of(gallery);
            let first = selected_animation(editor, motion);
            let current = effect_index(first.as_ref());
            let exit = motion == Motion::Exit;
            let none = Tile {
                label: "None",
                icon: Icon::XCircle,
                swatch: None,
                effect: None,
                emphasis: None,
                transition: None,
                table: None,
                spotlight: None,
                disabled: None,
                selected: current == Some(0),
            };
            std::iter::once(none)
                .chain(EFFECTS.iter().enumerate().map(|(i, d)| {
                    // The current effect's tile shows its chosen options.
                    let effect = match &first {
                        Some(a) if a.effect.id == d.id => a.effect.clone(),
                        _ => AnimEffect::new(d.id),
                    };
                    Tile {
                        label: d.label(exit),
                        icon: Icon::Sparkle,
                        swatch: None,
                        effect: Some((effect, exit)),
                        emphasis: None,
                        transition: None,
                        table: None,
                        spotlight: None,
                        disabled: None,
                        selected: current == Some(i + 1),
                    }
                }))
                .collect()
        }
        Gallery::TableStyles => table_tiles(editor),
        Gallery::SpotlightReveal | Gallery::SpotlightHide => {
            let current = super::contextual::spotlight_animation(editor, motion_of(gallery));
            std::iter::once(none_tile(current.is_none()))
                .chain(spotlight_tiles(gallery, current.as_ref(), None))
                .collect()
        }
        Gallery::Emphasis => coursecraft_course::EMPHASIS
            .iter()
            .map(|d| Tile {
                label: d.label,
                icon: Icon::Sparkle,
                swatch: None,
                effect: None,
                emphasis: Some(coursecraft_course::EmphasisEffect::new(d.id)),
                transition: None,
                table: None,
                spotlight: None,
                disabled: None,
                selected: false,
            })
            .collect(),
    }
}

/// Why an entrance or exit cannot be one of the general effects: a spotlight plays only
/// its own (`SPOTLIGHT_EFFECTS`).
pub(crate) const SPOTLIGHT_ONLY: &str = "A spotlight plays only Appear, Fade, Grow and Shrink";
/// Why a spotlight effect cannot be picked: the selection mixes a spotlight with other
/// objects (or holds several spotlights).
const SPOTLIGHT_ALONE: &str = "Select one spotlight on its own to give it this effect";
/// Why Emphasis cannot be used: a spotlight has no emphasis.
const SPOTLIGHT_NO_EMPHASIS: &str = "A spotlight has no emphasis effects";

/// Whether the selection holds a spotlight: `Some(true)` for one spotlight on its own,
/// `Some(false)` when it is mixed with other objects or there are several, `None` without one.
fn spotlight_selection(editor: &Editor) -> Option<bool> {
    let selected = objects(editor);
    let spots = selected
        .iter()
        .filter(|o| matches!(o.kind, coursecraft_course::ObjectKind::Spotlight { .. }))
        .count();
    (spots > 0).then_some(spots == 1 && selected.len() == 1)
}

/// The tile that removes a spotlight's entrance or exit.
fn none_tile(selected: bool) -> Tile {
    Tile {
        label: "None",
        icon: Icon::XCircle,
        swatch: None,
        effect: None,
        emphasis: None,
        transition: None,
        table: None,
        spotlight: None,
        disabled: None,
        selected,
    }
}

/// The spotlight registry's tiles for `gallery` (an entrance or exit gallery), with
/// `current` selected and each one `disabled` for that reason.
fn spotlight_tiles(
    gallery: Gallery,
    current: Option<&Animation>,
    disabled: Option<&'static str>,
) -> Vec<Tile> {
    let exit = motion_of(gallery) == Motion::Exit;
    coursecraft_course::SPOTLIGHT_EFFECTS
        .iter()
        .map(|d| Tile {
            label: if exit { d.exit_label } else { d.entrance_label },
            icon: Icon::Sparkle,
            swatch: None,
            effect: None,
            emphasis: None,
            transition: None,
            table: None,
            spotlight: Some((d.id, exit)),
            selected: current.is_some_and(|a| a.effect.id == d.id),
            disabled,
        })
        .collect()
}

/// Animations › Entrance or Exit with a spotlight selected: None, the spotlight's own
/// effects, then every other effect drawn disabled (a spotlight cannot play them).
fn spotlight_effect_tiles(editor: &Editor, gallery: Gallery) -> Vec<Tile> {
    let motion = motion_of(gallery);
    let exit = motion == Motion::Exit;
    let current = selected_animation(editor, motion);
    let alone = spotlight_selection(editor) == Some(true);
    let none = none_tile(current.is_none());
    let own = spotlight_tiles(
        gallery,
        current.as_ref(),
        (!alone).then_some(SPOTLIGHT_ALONE),
    );
    let others = EFFECTS
        .iter()
        .filter(|d| coursecraft_course::spotlight_effect_def(d.id).is_none())
        .map(|d| Tile {
            label: d.label(exit),
            icon: Icon::Sparkle,
            swatch: None,
            effect: Some((AnimEffect::new(d.id), exit)),
            emphasis: None,
            transition: None,
            table: None,
            spotlight: None,
            selected: false,
            disabled: Some(SPOTLIGHT_ONLY),
        });
    std::iter::once(none).chain(own).chain(others).collect()
}

fn motion_of(gallery: Gallery) -> Motion {
    match gallery {
        Gallery::Emphasis => Motion::Entrance,
        Gallery::Exit | Gallery::SpotlightHide => Motion::Exit,
        Gallery::Entrance | Gallery::SpotlightReveal => Motion::Entrance,
        Gallery::Themes | Gallery::Transitions | Gallery::TableStyles => Motion::Transition,
    }
}

/// Whether `gallery` can be used now, with the reason when it cannot.
pub fn available(editor: &Editor, gallery: Gallery) -> Result<(), &'static str> {
    match gallery {
        Gallery::Themes => Ok(()),
        Gallery::TableStyles => super::contextual::table_available(editor),
        Gallery::SpotlightReveal | Gallery::SpotlightHide => {
            super::contextual::spotlight_available(editor)
        }
        Gallery::Transitions => transition_available(editor),
        Gallery::Emphasis if spotlight_selection(editor).is_some() => Err(SPOTLIGHT_NO_EMPHASIS),
        Gallery::Entrance | Gallery::Exit | Gallery::Emphasis => animation_available(editor),
    }
}

fn transition_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.ui.master_view {
        Err(super::MASTER)
    } else if slide(editor).is_none() {
        Err("Select a slide first")
    } else {
        Ok(())
    }
}

fn animation_available(editor: &Editor) -> Result<(), &'static str> {
    if editor.is_editing_custom_state() {
        Err(super::STATE)
    } else if objects(editor).is_empty() {
        Err("Select an object first")
    } else {
        Ok(())
    }
}

/// Pick tile `index` of `gallery`.
pub fn apply(editor: &mut Editor, gallery: Gallery, index: usize) {
    if available(editor, gallery).is_err() {
        return;
    }
    match gallery {
        Gallery::Emphasis => add_emphasis(editor, index),
        Gallery::SpotlightReveal | Gallery::SpotlightHide => {
            let motion = motion_of(gallery);
            if index == 0 {
                super::contextual::remove_spotlight_effect(editor, motion);
            } else if let Some(def) = coursecraft_course::SPOTLIGHT_EFFECTS.get(index - 1) {
                super::contextual::set_spotlight_effect(editor, motion, def);
                preview_current(editor, motion);
            }
        }
        Gallery::TableStyles => {
            let style = table_styles(editor).get(index).cloned().flatten();
            super::contextual::set_table_style(editor, style);
        }
        Gallery::Themes => {
            if let Some(t) = THEMES.get(index) {
                let params = t
                    .colors()
                    .into_iter()
                    .map(|(slot, hex)| (slot.key().to_owned(), json!(hex)))
                    .collect();
                editor.apply_theme(serde_json::Value::Object(params));
            }
        }
        Gallery::Transitions => {
            let Some(s) = slide(editor) else {
                return;
            };
            let old = s.transition.as_ref();
            let duration_ms = old.map_or(500, |t| t.duration_ms);
            let effect = index
                .checked_sub(1)
                .and_then(|i| coursecraft_course::TRANSITIONS.get(i))
                .and_then(|d| transition_like(d, old.map(|t| &t.effect)));
            let transition = effect.map(|effect| Transition {
                effect,
                duration_ms,
            });
            let id = s.id.clone();
            set_transition(editor, &id, transition.as_ref());
        }
        Gallery::Entrance | Gallery::Exit if index > 0 && spotlight_selection(editor).is_some() => {
            // Only the spotlight's own tiles can be picked; None takes the general path.
            let tiles = spotlight_effect_tiles(editor, gallery);
            let def = tiles
                .get(index)
                .filter(|t| t.disabled.is_none())
                .and_then(|t| t.spotlight)
                .and_then(|(id, _)| coursecraft_course::spotlight_effect_def(id));
            if let Some(def) = def {
                super::contextual::set_spotlight_effect(editor, motion_of(gallery), def);
                preview_current(editor, motion_of(gallery));
            }
        }
        Gallery::Entrance | Gallery::Exit => {
            let motion = motion_of(gallery);
            let def = index.checked_sub(1).and_then(|i| EFFECTS.get(i));
            let build_animation = |old: Option<&Animation>| -> Option<Animation> {
                let effect = def.map(|d| {
                    old.map_or_else(|| AnimEffect::new(d.id), |a| a.effect.switched_to(d.id))
                });
                effect.map(|effect| Animation {
                    effect,
                    // Appear has a default of 0: the engine needs 1 ms at least.
                    duration_ms: old
                        .map_or(def.map_or(500, |d| d.default_duration_ms), |a| {
                            a.duration_ms
                        })
                        .clamp(1, 60_000),
                    easing: old.map_or(Easing::EaseOut, |a| a.easing),
                    // The text sequence belongs to the object, not to the effect.
                    sequence: old.map_or_else(Default::default, |a| a.sequence),
                    paragraph_starts_ms: old.and_then(|a| a.paragraph_starts_ms.clone()),
                })
            };
            let changes: Vec<(String, String, Option<Animation>)> = {
                let Some(s) = slide(editor) else {
                    return;
                };
                if let Some(gid) = editor.selected_group_for_animation() {
                    let old = s.group(&gid).and_then(|(g, _)| group_animation(g, motion));
                    vec![(s.id.clone(), gid, build_animation(old))]
                } else {
                    objects(editor)
                        .iter()
                        .map(|o| {
                            (
                                s.id.clone(),
                                o.id.clone(),
                                build_animation(animation(o, motion)),
                            )
                        })
                        .collect()
                }
            };
            // One pick is one undo step, however many objects are selected.
            let steps = changes
                .iter()
                .map(|(slide, object, animation)| {
                    set_animation_step(slide, object, motion, animation.as_ref())
                })
                .collect();
            run_as_one_step(editor, steps);
            if let Some(d) = def {
                editor.ui.anim_preview.picked(d.id);
            }
            preview_current(editor, motion);
        }
    }
}

/// Add emphasis `index` of the registry to every selected object (or the selected group), at
/// the timeline's playhead when it is inside the time on screen, else at its start. Plays once.
fn add_emphasis(editor: &mut Editor, index: usize) {
    let Some(def) = coursecraft_course::EMPHASIS.get(index) else {
        return;
    };
    let playhead = editor.ui.timeline.playhead_ms;
    let group_id = editor.selected_group_for_animation();
    let adds: Vec<(String, String, u32)> = {
        let Some(s) = slide(editor) else {
            return;
        };
        if let Some(ref gid) = group_id {
            let owner = s
                .group(gid)
                .map_or(editor.selection.layer.as_deref(), |(_, o)| o);
            let start = s.group_timing(gid, owner).map_or(playhead, |t| {
                let inside = playhead >= t.start_ms && t.end_ms.is_none_or(|end| playhead < end);
                if inside { playhead } else { t.start_ms }
            });
            vec![(s.id.clone(), gid.clone(), start)]
        } else {
            objects(editor)
                .iter()
                .map(|o| {
                    let inside = playhead >= o.timing.start_ms
                        && o.timing.end_ms.is_none_or(|end| playhead < end);
                    let start = if inside { playhead } else { o.timing.start_ms };
                    (s.id.clone(), o.id.clone(), start)
                })
                .collect()
        }
    };
    let steps = adds
        .iter()
        .map(|(slide, object, start)| {
            (
                "object.add_emphasis".to_owned(),
                json!({ "slide": slide, "object": object, "effect": def.id, "start_ms": start }),
            )
        })
        .collect();
    run_as_one_step(editor, steps);
    if editor.ui.anim_preview.auto && !adds.is_empty() {
        let slide = editor.selection.slide.clone();
        let ids = editor.selection.ids();
        let e = coursecraft_course::Emphasis::new(def.id, 0);
        if let Some(gid) = group_id {
            editor
                .ui
                .anim_preview
                .play_group_emphasis(&slide, ids, gid, e);
        } else {
            editor.ui.anim_preview.play_emphasis(&slide, ids, e);
        }
    }
}

fn slot_of(motion: Motion) -> crate::anim_preview::Slot {
    crate::anim_preview::Slot::of_exit(motion == Motion::Exit)
}

/// Play the first selected object's (or selected group's) `motion` animation once on the canvas,
/// when Auto-preview is on.
pub fn preview_current(editor: &mut Editor, motion: Motion) {
    if !editor.ui.anim_preview.auto || motion == Motion::Transition {
        return;
    }
    let Some(a) = selected_animation(editor, motion) else {
        return;
    };
    let slide = editor.selection.slide.clone();
    let ids = editor.selection.ids();
    if let Some(gid) = editor.selected_group_for_animation() {
        editor
            .ui
            .anim_preview
            .play_group(&slide, ids, gid, slot_of(motion), a);
    } else {
        editor.ui.anim_preview.play(&slide, ids, slot_of(motion), a);
    }
}

/// Loop `effect` on the selected objects (or group) while its tile is hovered (keeps their
/// duration and easing, or the effect's defaults).
pub fn preview_hover(
    editor: &mut Editor,
    ctx: &egui::Context,
    motion: Motion,
    effect: &AnimEffect,
) {
    if !editor.ui.prefs.preview_choices_on_hover {
        return;
    }
    let old = selected_animation(editor, motion);
    let spotlight = spotlight_selection(editor).is_some();
    let duration = old.as_ref().map_or_else(
        || {
            if spotlight {
                coursecraft_course::spotlight_effect_def(&effect.id)
                    .map_or(500, |d| d.default_duration_ms)
            } else {
                effect.def().map_or(500, |d| d.default_duration_ms)
            }
        },
        |a| a.duration_ms,
    );
    let easing = old.as_ref().map_or(Easing::EaseOut, |a| a.easing);
    // A hovered tile shows its own effect, with the options the object has where they apply.
    let effect = match old {
        Some(a) if !spotlight && a.effect.id != effect.id => a.effect.switched_to(&effect.id),
        _ => effect.clone(),
    };
    let slide = editor.selection.slide.clone();
    let ids = editor.selection.ids();
    if let Some(gid) = editor.selected_group_for_animation() {
        editor.ui.anim_preview.hover_group(
            &slide,
            ids,
            gid,
            slot_of(motion),
            effect,
            duration,
            easing,
            ctx.cumulative_pass_nr(),
        );
    } else {
        editor.ui.anim_preview.hover(
            &slide,
            ids,
            slot_of(motion),
            effect,
            duration,
            easing,
            ctx.cumulative_pass_nr(),
        );
    }
}

fn set_transition(editor: &mut Editor, slide: &str, transition: Option<&Transition>) {
    editor.run(
        "slide.set_transition",
        json!({ "slide": slide, "transition": transition }),
    );
}

/// The `object.set_animation` step for one object's entrance or exit.
fn set_animation_step(
    slide: &str,
    object: &str,
    motion: Motion,
    animation: Option<&Animation>,
) -> (String, serde_json::Value) {
    let which = if motion == Motion::Exit {
        "exit"
    } else {
        "entrance"
    };
    (
        "object.set_animation".to_owned(),
        json!({ "slide": slide, "object": object, "which": which, "animation": animation }),
    )
}

/// Run `steps` as one undo step: a ribbon pick on several selected objects is one action.
fn run_as_one_step(editor: &mut Editor, mut steps: Vec<(String, serde_json::Value)>) {
    match steps.len() {
        0 => {}
        1 => {
            let (id, params) = steps.remove(0);
            editor.run(&id, params);
        }
        _ => {
            editor.run_batch(&steps);
        }
    }
}

fn transition_from(effect: &TransitionEffect) -> Option<Direction> {
    effect.as_effect().and_then(|fx| fx.from)
}

fn effect_from(effect: &AnimEffect) -> Option<Direction> {
    effect.direction()
}

/// The current direction of `motion`'s effect, when it has one.
fn current_from(editor: &Editor, motion: Motion) -> Option<Direction> {
    match motion {
        Motion::Transition => slide(editor)
            .and_then(|s| s.transition.as_ref())
            .and_then(|t| transition_from(&t.effect)),
        Motion::Entrance | Motion::Exit => {
            selected_animation(editor, motion).and_then(|a| effect_from(&a.effect))
        }
    }
}

/// The first selected object's (or group's) effect of `motion` (entrance or exit).
fn current_effect(editor: &Editor, motion: Motion) -> Option<AnimEffect> {
    selected_animation(editor, motion).map(|a| a.effect)
}

/// Whether `motion`'s current effect can come from `dir` (transitions take every side).
fn allows_from(editor: &Editor, motion: Motion, dir: Direction) -> bool {
    match motion {
        Motion::Transition => true,
        Motion::Entrance | Motion::Exit => selected_animation(editor, motion)
            .and_then(|a| a.effect.def())
            .and_then(coursecraft_course::EffectDef::direction)
            .is_some_and(|(_, allowed)| allowed.contains(&dir)),
    }
}

/// The current duration of `motion`'s effect, in ms.
fn current_duration(editor: &Editor, motion: Motion) -> Option<u32> {
    match motion {
        Motion::Transition => slide(editor)
            .and_then(|s| s.transition.as_ref())
            .map(|t| t.duration_ms),
        Motion::Entrance | Motion::Exit => {
            selected_animation(editor, motion).map(|a| a.duration_ms)
        }
    }
}

/// Why Appear and Disappear have no duration.
pub(crate) const AT_ONCE: &str = "This effect happens at once, so it has no duration";

/// Whether an entrance or exit takes no time: Appear and Disappear show or hide the whole
/// object at once. By paragraph or by letter, the duration still spreads the parts.
#[must_use]
pub(crate) fn plays_at_once(effect: &str, sequence: coursecraft_course::Sequence) -> bool {
    effect == "appear" && sequence.is_as_one()
}

/// Whether an effect option can be used now.
pub fn effect_available(editor: &Editor, op: EffectOp) -> Result<(), &'static str> {
    let base = |motion: Motion| match motion {
        Motion::Transition => transition_available(editor),
        Motion::Entrance | Motion::Exit => animation_available(editor),
    };
    match op {
        EffectOp::Options(Motion::Transition) => {
            base(Motion::Transition)?;
            if current_transition_options(editor).is_some() {
                Ok(())
            } else {
                Err("Pick a transition that has options first")
            }
        }
        EffectOp::Options(motion) => {
            base(motion)?;
            let effect = current_effect(editor, motion);
            let has_options = effect
                .as_ref()
                .is_some_and(|e| e.def().is_some_and(|d| !d.options.is_empty()));
            if has_options || (effect.is_some() && first_has_text(editor)) {
                Ok(())
            } else {
                Err("Pick an effect that has options first")
            }
        }
        EffectOp::From(motion, dir) => {
            base(motion)?;
            if current_from(editor, motion).is_none() {
                return Err("Pick an effect that comes from a side first");
            }
            if allows_from(editor, motion, dir) {
                Ok(())
            } else {
                Err("This effect can't come from this side")
            }
        }
        EffectOp::Duration(motion) => {
            base(motion)?;
            if current_duration(editor, motion).is_none() {
                Err("Pick an effect first")
            } else if selected_animation(editor, motion)
                .is_some_and(|a| plays_at_once(&a.effect.id, a.sequence))
            {
                Err(AT_ONCE)
            } else {
                Ok(())
            }
        }
        EffectOp::TransitionToAll => transition_available(editor),
        EffectOp::PathOptions => super::path_options::available(editor),
    }
}

/// Whether an effect option shows as on.
#[must_use]
pub fn effect_selected(editor: &Editor, op: EffectOp) -> bool {
    match op {
        EffectOp::From(motion, dir) => current_from(editor, motion) == Some(dir),
        _ => false,
    }
}

/// Run an effect option (the duration field commits its own value).
pub fn run_effect(editor: &mut Editor, op: EffectOp) {
    if effect_available(editor, op).is_err() {
        return;
    }
    match op {
        EffectOp::From(motion, dir) => set_from(editor, motion, dir),
        EffectOp::TransitionToAll => {
            let transition = slide(editor).and_then(|s| s.transition.clone());
            editor.run(
                "slide.set_transition_all",
                json!({ "transition": transition }),
            );
        }
        EffectOp::Options(_) | EffectOp::Duration(_) | EffectOp::PathOptions => {}
    }
}

fn set_from(editor: &mut Editor, motion: Motion, dir: Direction) {
    let with_from = |effect: &AnimEffect| match effect.def().and_then(|d| d.direction()) {
        Some((_, allowed)) if allowed.contains(&dir) => AnimEffect::with_from(&effect.id, dir),
        _ => effect.clone(),
    };
    update(
        editor,
        motion,
        |t| {
            if let Some(mut fx) = t.effect.as_effect()
                && fx.from.is_some()
            {
                fx.from = Some(dir);
                if let Some(e) = TransitionEffect::from_parts(t.effect.id(), Some(&fx)) {
                    t.effect = e;
                }
            }
        },
        |a| a.effect = with_from(&a.effect),
    );
}

fn set_duration(editor: &mut Editor, motion: Motion, ms: u32) {
    update(
        editor,
        motion,
        |t| t.duration_ms = ms,
        |a| a.duration_ms = ms,
    );
}

/// Change the current slide's transition, or every selected object's
/// animation of `motion`, where it has one.
fn update(
    editor: &mut Editor,
    motion: Motion,
    transition: impl Fn(&mut Transition),
    anim: impl Fn(&mut Animation),
) {
    let Some(s) = slide(editor) else {
        return;
    };
    let id = s.id.clone();
    match motion {
        Motion::Transition => {
            if let Some(mut t) = s.transition.clone() {
                transition(&mut t);
                set_transition(editor, &id, Some(&t));
            }
        }
        Motion::Entrance | Motion::Exit => {
            let changes: Vec<(String, Animation)> =
                if let Some(gid) = editor.selected_group_for_animation() {
                    s.group(&gid)
                        .and_then(|(g, _)| group_animation(g, motion))
                        .cloned()
                        .map(|mut a| {
                            anim(&mut a);
                            (gid, a)
                        })
                        .into_iter()
                        .collect()
                } else {
                    objects(editor)
                        .iter()
                        .filter_map(|o| {
                            let mut a = animation(o, motion)?.clone();
                            anim(&mut a);
                            Some((o.id.clone(), a))
                        })
                        .collect()
                };
            let steps = changes
                .iter()
                .map(|(object, a)| set_animation_step(&id, object, motion, Some(a)))
                .collect();
            run_as_one_step(editor, steps);
        }
    }
}

/// The Duration field of `motion`, in seconds; a committed edit is one command.
pub fn duration_field(
    editor: &mut Editor,
    ui: &mut Ui,
    item: &'static Item,
    motion: Motion,
    width: f32,
    enabled: bool,
) -> Response {
    super::widgets::field_spacing(ui);
    if !enabled {
        return no_duration(ui, tl!(item.label), width);
    }
    let current = current_duration(editor, motion).unwrap_or(500);
    let inner = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let p = coursecraft_render::palette(ui.ctx());
        let color = if enabled { p.text } else { p.text_disabled };
        ui.label(egui::RichText::new(tl!(item.label)).size(11.0).color(color));
        ui.add_enabled_ui(enabled, |ui| {
            ui.set_width(width);
            crate::grid_panel::committed_drag(
                ui,
                egui::Id::unique(("ribbon_duration", item.id)),
                f64::from(current) / 1000.0,
                |d| crate::properties::configure_duration_drag(d, &(100..=60_000), 0.05),
            )
            .1
        })
        .inner
    });
    if let Some(seconds) = inner.inner {
        let ms = crate::properties::secs_to_clamped_ms(seconds, 100..=60_000);
        if ms != current {
            set_duration(editor, motion, ms);
        }
    }
    inner.response
}

/// The Duration field while there is no duration to show: a dash instead of a number.
fn no_duration(ui: &mut Ui, label: &str, width: f32) -> Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let color = coursecraft_render::palette(ui.ctx()).text_disabled;
        ui.label(egui::RichText::new(label).size(11.0).color(color));
        ui.add_enabled_ui(false, |ui| {
            ui.set_width(width);
            ui.add(egui::Button::new("—").min_size(egui::vec2(width.min(44.0), 0.0)));
        });
    })
    .response
}

/// Size of one tile: wide enough for a label of two lines with room beside it.
const TILE: egui::Vec2 = egui::vec2(74.0, 62.0);

/// The width of a menu with `columns` tiles beside each other.
#[must_use]
pub(crate) fn tiles_width(columns: u8) -> f32 {
    f32::from(columns) * (TILE.x + 2.0) + 12.0
}

/// The size of a tile's label: a little smaller when its longest word would otherwise break.
pub(crate) fn tile_label_size(ui: &Ui, label: &str, wrap_w: f32) -> f32 {
    const SIZE: f32 = 10.5;
    const SMALLEST: f32 = 8.5;
    let widest = label
        .split_whitespace()
        .map(|word| {
            ui.painter()
                .layout_no_wrap(
                    word.to_owned(),
                    FontId::proportional(SIZE),
                    egui::Color32::WHITE,
                )
                .size()
                .x
        })
        .fold(0.0_f32, f32::max);
    if widest <= wrap_w {
        return SIZE;
    }
    // A word that stays too long at the smallest size keeps the usual one.
    let fitted = ((SIZE * wrap_w / widest - 0.05) * 10.0).floor() / 10.0;
    if fitted >= SMALLEST { fitted } else { SIZE }
}

/// A tile's label: centred, at most two lines, shortened with "…" (the tooltip has it whole).
fn tile_label(ui: &Ui, label: &str, color: egui::Color32) -> std::sync::Arc<egui::Galley> {
    let wrap_w = TILE.x - 6.0;
    let font_id = FontId::proportional(tile_label_size(ui, label, wrap_w));
    let mut job = egui::text::LayoutJob::simple(label.to_owned(), font_id.clone(), color, wrap_w);
    job.halign = egui::Align::Center;
    job.wrap.max_rows = 2;
    let galley = ui.painter().layout_job(job);
    // Keep tall-script rows (Kannada, Arabic, etc.) from touching by checking real glyph bounds.
    if let (Some(r0), Some(r1)) = (galley.rows.first(), galley.rows.get(1)) {
        let row0 = r0.rect();
        let row1 = r1.rect();
        let line0_text = r0.text();
        let line1_text = r1.text();
        let (mb0, mb1) = ui.ctx().fonts_mut(|f| {
            let g0 = f.layout_no_wrap(line0_text.to_owned(), font_id.clone(), color);
            let g1 = f.layout_no_wrap(line1_text.to_owned(), font_id.clone(), color);
            (g0.mesh_bounds, g1.mesh_bounds)
        });
        let base_step = (row1.min.y - row0.min.y).max(1.0);
        let top_max = if mb0.is_positive() && mb0.is_finite() {
            mb0.max.y
        } else {
            row0.max.y - row0.min.y
        };
        let bot_min = if mb1.is_positive() && mb1.is_finite() {
            mb1.min.y
        } else {
            0.0
        };
        let min_step = top_max - bot_min + 2.0;
        if min_step > base_step && min_step.is_finite() {
            let mut spaced = egui::text::LayoutJob::single_section(
                label.to_owned(),
                egui::TextFormat {
                    font_id,
                    color,
                    line_height: Some(min_step.ceil()),
                    ..Default::default()
                },
            );
            spaced.wrap.max_width = wrap_w;
            spaced.wrap.max_rows = 2;
            spaced.halign = egui::Align::Center;
            return ui.painter().layout_job(spaced);
        }
    }
    galley
}

fn tile_tooltip(
    label: &str,
    gallery_enabled: bool,
    tile_disabled: Option<&'static str>,
    extra_tip: Option<&str>,
) -> String {
    match (gallery_enabled, tile_disabled, extra_tip) {
        (false, _, Some(extra)) if !extra.is_empty() => format!("{label}\n{extra}"),
        (_, Some(reason), _) => format!("{label}\n{}", tl!(reason)),
        (_, None, Some(extra)) if !extra.is_empty() => format!("{label}\n{extra}"),
        _ => label.to_owned(),
    }
}

/// Draw a tile; returns its response.
fn tile(ui: &mut Ui, t: &Tile, enabled: bool, extra_tip: Option<&str>) -> Response {
    let gallery_enabled = enabled;
    let enabled = enabled && t.disabled.is_none();
    let p = coursecraft_render::palette(ui.ctx());
    let label = tl!(t.label);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(TILE, sense);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, t.selected, label));
    let radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
    if t.selected {
        let fill = if enabled && resp.hovered() {
            crate::widgets::selected_hover_fill(&p)
        } else {
            p.accent_subtle
        };
        ui.painter().rect_filled(rect, radius, fill);
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, p.accent),
            egui::StrokeKind::Inside,
        );
    } else if enabled && resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, radius, p.pressed);
    } else if enabled && resp.hovered() {
        ui.painter()
            .rect_filled(rect, radius, crate::widgets::hover_fill(ui, &p));
    }
    crate::widgets::paint_focus_ring(ui, rect, radius, &resp);
    let ink = if enabled { p.text } else { p.text_disabled };
    let art = Rect::from_center_size(
        egui::pos2(rect.center().x, rect.min.y + 19.0),
        egui::vec2(40.0, 30.0),
    );
    match t.swatch {
        Some([background, accent, text]) => {
            ui.painter()
                .rect_filled(art, CornerRadius::same(3), background);
            ui.painter().rect_stroke(
                art,
                CornerRadius::same(3),
                Stroke::new(1.0, p.border),
                egui::StrokeKind::Inside,
            );
            ui.painter().rect_filled(
                Rect::from_min_size(art.min, egui::vec2(art.width(), 6.0)),
                CornerRadius::same(2),
                accent,
            );
            ui.painter().text(
                art.center() + egui::vec2(0.0, 3.0),
                Align2::CENTER_CENTER,
                "Aa",
                FontId::proportional(12.0),
                text,
            );
        }
        None if t.table.is_some() => {
            if let Some(style) = &t.table {
                paint_table_style(ui.painter(), art, style, enabled);
            }
        }
        None if t.transition.is_some() => {
            if let Some(effect) = &t.transition {
                let at = (enabled && resp.hovered()).then(|| {
                    ui.ctx().request_repaint();
                    super::effect_art::hover_shown(ui.input(|i| i.time))
                });
                let (old, new) = if enabled {
                    (p.border_strong, p.accent)
                } else {
                    (p.border, p.text_disabled)
                };
                super::effect_art::paint_transition(ui.painter(), art, effect, old, new, at);
            }
        }
        None if t.spotlight.is_some() => {
            if let Some((id, exit)) = t.spotlight {
                let at = (enabled && resp.hovered()).then(|| {
                    ui.ctx().request_repaint();
                    super::effect_art::hover_shown(ui.input(|i| i.time))
                });
                let veil = if enabled { p.text } else { p.text_disabled };
                let hole = if !enabled {
                    p.text_disabled
                } else if exit {
                    p.danger
                } else {
                    p.success
                };
                super::effect_art::paint_spotlight(ui.painter(), art, id, exit, veil, hole, at);
            }
        }
        None if t.emphasis.is_some() => {
            if let Some(effect) = &t.emphasis {
                let at = (enabled && resp.hovered()).then(|| {
                    ui.ctx().request_repaint();
                    super::effect_art::hover_shown(ui.input(|i| i.time))
                });
                let ink = if enabled { p.warning } else { p.text_disabled };
                super::effect_art::paint_emphasis(
                    ui.painter(),
                    art,
                    effect,
                    ink,
                    p.border_strong,
                    at,
                );
            }
        }
        None => match &t.effect {
            Some((effect, exit)) => {
                let kind = if !enabled {
                    p.text_disabled
                } else if *exit {
                    p.danger
                } else {
                    p.success
                };
                // On hover the icon plays its effect in a loop.
                let at = (enabled && resp.hovered()).then(|| {
                    ui.ctx().request_repaint();
                    super::effect_art::hover_shown(ui.input(|i| i.time))
                });
                super::effect_art::paint_effect(
                    ui.painter(),
                    art,
                    effect,
                    *exit,
                    kind,
                    p.border_strong,
                    at,
                );
            }
            None => {
                ui.painter().text(
                    art.center(),
                    Align2::CENTER_CENTER,
                    t.icon.codepoint(),
                    FontId::new(22.0, FontFamily::Name("phosphor".into())),
                    ink,
                );
            }
        },
    }
    let galley = tile_label(ui, label, ink);
    let label_at = egui::pos2(rect.center().x, rect.max.y - 13.0 - galley.size().y * 0.5);
    ui.painter().galley(label_at, galley, ink);
    let resp = crate::widgets::with_pointer(resp, enabled);
    resp.on_hover_text(tile_tooltip(label, gallery_enabled, t.disabled, extra_tip))
}

/// One effect tile (the Animate panel's effect gallery uses the ribbon's tiles): `effect`
/// drawn by its own sample function, or the None tile.
/// `disabled` draws it disabled, with that reason on hover.
pub fn effect_tile(
    ui: &mut Ui,
    label: &'static str,
    effect: Option<AnimEffect>,
    exit: bool,
    selected: bool,
    disabled: Option<&'static str>,
) -> Response {
    let t = Tile {
        label,
        icon: Icon::XCircle,
        swatch: None,
        effect: effect.map(|e| (e, exit)),
        emphasis: None,
        transition: None,
        table: None,
        spotlight: None,
        disabled,
        selected,
    };
    tile(ui, &t, true, None)
}

/// One spotlight effect tile (the Animate panel's gallery for a spotlight), drawn by
/// `sample_spotlight_effect`.
pub fn spotlight_effect_tile(
    ui: &mut Ui,
    def: &'static coursecraft_course::SpotlightEffectDef,
    exit: bool,
    selected: bool,
) -> Response {
    let t = Tile {
        label: if exit {
            def.exit_label
        } else {
            def.entrance_label
        },
        icon: Icon::Sparkle,
        swatch: None,
        effect: None,
        emphasis: None,
        transition: None,
        table: None,
        spotlight: Some((def.id, exit)),
        disabled: None,
        selected,
    };
    tile(ui, &t, true, None)
}

/// One emphasis tile (the Animate panel's emphasis picker).
pub fn emphasis_tile(
    ui: &mut Ui,
    label: &'static str,
    effect: coursecraft_course::EmphasisEffect,
) -> Response {
    let t = Tile {
        label,
        icon: Icon::Sparkle,
        swatch: None,
        effect: None,
        emphasis: Some(effect),
        transition: None,
        table: None,
        spotlight: None,
        disabled: None,
        selected: false,
    };
    tile(ui, &t, true, None)
}

/// Where the selected objects are on the screen, for a gallery that previews an animation on them.
fn animated_rect(editor: &Editor, gallery: Gallery) -> Option<egui::Rect> {
    if !matches!(
        gallery,
        Gallery::Entrance
            | Gallery::Exit
            | Gallery::Emphasis
            | Gallery::SpotlightReveal
            | Gallery::SpotlightHide
    ) {
        return None;
    }
    let slide = editor.ui.last_slide_rect?;
    let size = editor.session.course.slide_size;
    let scale = slide.width() / (size.w as f32).max(1.0);
    let rect = objects(editor)
        .iter()
        .map(|object| {
            let f = object.frame;
            egui::Rect::from_min_size(
                slide.min + egui::vec2(f.x, f.y) * scale,
                egui::vec2(f.w, f.h) * scale,
            )
        })
        .reduce(egui::Rect::union)?
        .intersect(slide);
    (rect.is_finite() && rect.is_positive()).then_some(rect)
}

/// Move an open gallery at `place` off `object`: beside it when the screen has room, else
/// shorter, so it ends above it. Returns its left edge and the height its tiles may take
/// (infinite when nothing limits them).
pub(crate) fn beside_object(
    place: egui::Rect,
    object: egui::Rect,
    screen: egui::Rect,
) -> (f32, f32) {
    const GAP: f32 = 12.0;
    let keep = object.expand(GAP);
    if !place.intersects(keep) {
        return (place.left(), f32::INFINITY);
    }
    let right = keep.right();
    let left = keep.left() - place.width();
    let fits_right = right + place.width() <= screen.right();
    let fits_left = left >= screen.left();
    // The nearer side, when both have room.
    let nearer_right = (right - place.left()).abs() <= (left - place.left()).abs();
    if fits_right && (nearer_right || !fits_left) {
        return (right, f32::INFINITY);
    }
    if fits_left {
        return (left, f32::INFINITY);
    }
    // At least two rows of tiles, even when they reach over the object.
    let room = keep.top() - place.top() - GAP;
    (place.left(), room.max(2.0 * (TILE.y + 2.0)))
}

/// Draw `gallery` in the ribbon: its first `shown` tiles and a ▾ for all.
pub fn show(
    editor: &mut Editor,
    ui: &mut Ui,
    item: &'static Item,
    gallery: Gallery,
    shown: u8,
    state: &Result<(), String>,
) -> Response {
    let enabled = state.is_ok();
    let help = super::help::effective_help(item);
    let tile_extra: Option<&str> = match state {
        Err(reason) => Some(reason.as_str()),
        Ok(()) if !help.is_empty() => Some(tl!(help)),
        Ok(()) => None,
    };
    let tiles = tiles(editor, gallery);
    let mut picked = None;
    let mut hovered = None;
    let inner = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        // Keep the selected tile in view.
        let shown = usize::from(shown.max(1)).min(tiles.len());
        let start = tiles
            .iter()
            .position(|t| t.selected)
            .map_or(0, |i| i.saturating_sub(shown.saturating_sub(1)));
        for (i, t) in tiles.iter().enumerate().skip(start).take(shown) {
            let r = tile(ui, t, enabled, tile_extra);
            if r.clicked() {
                picked = Some(i);
            }
            if r.hovered() {
                hovered = Some(i);
            }
        }
        let (more_rect, more) = ui.allocate_exact_size(
            egui::vec2(16.0, TILE.y),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let p = coursecraft_render::palette(ui.ctx());
        if enabled && more.hovered() {
            ui.painter()
                .rect_filled(more_rect, 3.0, crate::widgets::hover_fill(ui, &p));
        }
        crate::widgets::paint_focus_ring(ui, more_rect, 3, &more);
        let more = crate::widgets::with_pointer(more, enabled);
        super::widgets::chevron(
            ui.painter(),
            more_rect.center(),
            4.0,
            if enabled { p.text } else { p.text_disabled },
        );
        let name = craft_i18n::fmt(tl!("All {gallery}"), &[("gallery", tl!(item.label))]);
        let more_tip = match state {
            Err(reason) => format!("{name}\n{reason}"),
            Ok(()) if help.is_empty() => name.clone(),
            Ok(()) => format!("{name}\n{}", tl!(help)),
        };
        let more = more.on_hover_text(&more_tip);
        more.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &name));
        if gallery == Gallery::Themes && std::mem::take(&mut editor.ui.theme_packs.open_list) {
            egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&more));
        }
        let mut popup = egui::Popup::menu(&more);
        let mut max_height = f32::INFINITY;
        if let Some(object) = animated_rect(editor, gallery) {
            let width = tiles_width(5) + 16.0;
            #[allow(clippy::cast_precision_loss)]
            let height = tiles.len().div_ceil(5) as f32 * (TILE.y + 2.0) + 16.0;
            let left = if crate::i18n::is_rtl() {
                more_rect.right() - width
            } else {
                more_rect.left()
            };
            let place = egui::Rect::from_min_size(
                egui::pos2(left, more_rect.bottom()),
                egui::vec2(width, height),
            );
            let (left, room) = beside_object(place, object, ui.ctx().content_rect());
            popup = popup.anchor(egui::Rect::from_x_y_ranges(
                left..=left + width,
                more_rect.y_range(),
            ));
            max_height = room;
        }
        popup.show(|ui| {
            let columns = if gallery == Gallery::TableStyles {
                table_colors(editor).len().max(1)
            } else {
                5
            };
            #[allow(clippy::cast_precision_loss)]
            ui.set_max_width(TILE.x * columns as f32 + 2.0 * columns as f32 + 12.0);
            if gallery == Gallery::Themes {
                ui.set_min_width(TILE.x * 4.0 + 6.0);
                ui.set_max_width(TILE.x * 4.0 + 6.0);
                let p = coursecraft_render::palette(ui.ctx());
                ui.label(
                    egui::RichText::new(tl!("Themes"))
                        .small()
                        .strong()
                        .color(p.text_secondary),
                );
            }
            let mut all = |ui: &mut Ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                    for (i, t) in tiles.iter().enumerate() {
                        let r = tile(ui, t, enabled, tile_extra);
                        if r.clicked() {
                            picked = Some(i);
                            ui.close();
                        }
                        if r.hovered() {
                            hovered = Some(i);
                        }
                    }
                });
            };
            if max_height.is_finite() {
                egui::ScrollArea::vertical()
                    .id_salt("ribbon_gallery_all")
                    .max_height(max_height)
                    .show(ui, all);
            } else {
                all(ui);
            }
            if gallery == Gallery::Themes {
                crate::theme_packs::list_section(editor, ui);
            }
        });
    });
    let hovered_index = hovered;
    // A disabled tile previews nothing.
    let hovered = hovered
        .and_then(|i| tiles.get(i))
        .filter(|t| t.disabled.is_none());
    if let Some(index) = picked {
        editor.ui.hover_preview.clear();
        apply(editor, gallery, index);
    } else if enabled
        && gallery == Gallery::Themes
        && let Some(idx) = hovered_index
        && let Some(preset) = THEMES.get(idx)
    {
        let mut preview_theme = editor.session.course.theme.clone();
        for (slot, hex) in preset.colors() {
            preview_theme.set_slot(slot, Some(coursecraft_course::Color(hex.to_owned())));
        }
        let rev = editor.session.revision;
        let slide_id = editor.selection.slide.clone();
        editor.ui.hover_preview.hover(
            ui.ctx(),
            crate::hover_preview::HoverTarget::Theme {
                index: idx,
                theme: Box::new(preview_theme),
            },
            rev,
            &slide_id,
        );
    } else if enabled
        && gallery == Gallery::Transitions
        && let Some(tile) = hovered
    {
        let rev = editor.session.revision;
        let slide_id = editor.selection.slide.clone();
        editor.ui.hover_preview.hover(
            ui.ctx(),
            crate::hover_preview::HoverTarget::Transition(tile.transition.clone()),
            rev,
            &slide_id,
        );
    } else if enabled && let Some((effect, _)) = hovered.and_then(|t| t.effect.as_ref()) {
        preview_hover(editor, ui.ctx(), motion_of(gallery), effect);
    } else if enabled && let Some((id, _)) = hovered.and_then(|t| t.spotlight) {
        // The veil and holes loop on the canvas, as the general effects do.
        preview_hover(editor, ui.ctx(), motion_of(gallery), &AnimEffect::new(id));
    } else if enabled
        && editor.ui.prefs.preview_choices_on_hover
        && let Some(effect) = hovered.and_then(|t| t.emphasis.as_ref())
    {
        let slide = editor.selection.slide.clone();
        let ids = editor.selection.ids();
        if let Some(gid) = editor.selected_group_for_animation() {
            editor.ui.anim_preview.hover_group_emphasis(
                &slide,
                ids,
                gid,
                effect,
                ui.ctx().cumulative_pass_nr(),
            );
        } else {
            editor.ui.anim_preview.hover_emphasis(
                &slide,
                ids,
                effect,
                ui.ctx().cumulative_pass_nr(),
            );
        }
    }
    inner.response
}

/// Effect Options ▾ of the Entrance or Exit gallery: one section per option of the current
/// effect, from the registry. Direction is a compass; the rest are rows. A pick sets that
/// option on every selected object whose effect takes it.
pub fn effect_options_menu(editor: &mut Editor, ui: &mut Ui, motion: Motion) {
    use super::effect_art::{OptionValue, paint_glyph};
    let current = if motion == Motion::Transition {
        current_transition_options(editor)
    } else {
        current_effect(editor, motion)
    };
    let Some(effect) = current else {
        return;
    };
    let Some(def) = effect.def() else {
        return;
    };
    let exit = motion == Motion::Exit;
    let p = coursecraft_render::palette(ui.ctx());
    let mut picked = None;
    ui.set_min_width(150.0);
    for (n, option) in def.options.iter().enumerate() {
        if n > 0 {
            ui.separator();
        }
        ui.label(
            egui::RichText::new(tl!(option.label()))
                .size(11.0)
                .color(p.text_secondary),
        );
        let values = OptionValue::all(option);
        let label = |v: OptionValue| match v {
            OptionValue::Spokes(n) if n != 1 => {
                craft_i18n::fmt(tl!(v.label()), &[("n", n.to_string().as_str())])
            }
            OptionValue::Distance(n) | OptionValue::Turn(n) => {
                craft_i18n::fmt(tl!(v.label()), &[("n", n.to_string().as_str())])
            }
            _ => tl!(v.label()).to_owned(),
        };
        let mut button = |ui: &mut Ui, v: OptionValue, size: egui::Vec2, text: bool| {
            let on = v.is_set(&effect);
            let name = label(v);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &name));
            let radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
            if on {
                let fill = if resp.hovered() {
                    crate::widgets::selected_hover_fill(&p)
                } else {
                    p.accent_subtle
                };
                ui.painter().rect_filled(rect, radius, fill);
            } else if resp.hovered() {
                ui.painter()
                    .rect_filled(rect, radius, crate::widgets::hover_fill(ui, &p));
            }
            crate::widgets::paint_focus_ring(ui, rect, radius, &resp);
            let resp = crate::widgets::with_pointer(resp, true);
            let ink = if on { p.accent_text } else { p.text };
            let glyph_at = if text {
                egui::pos2(rect.min.x + 13.0, rect.center().y)
            } else {
                rect.center()
            };
            paint_glyph(ui.painter(), glyph_at, 16.0, ink, v.glyph(exit));
            if text {
                ui.painter().text(
                    egui::pos2(rect.min.x + 28.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    &name,
                    FontId::proportional(12.0),
                    ink,
                );
            }
            let resp = if text {
                resp
            } else {
                resp.on_hover_text(&name)
            };
            if resp.clicked() {
                picked = Some(v);
            }
        };
        if let coursecraft_course::EffectOptionDef::Direction { .. } = option {
            // A 3×3 compass: each cell is the side or corner the object comes from.
            const GRID: [[Option<Direction>; 3]; 3] = [
                [
                    Some(Direction::TopLeft),
                    Some(Direction::Top),
                    Some(Direction::TopRight),
                ],
                [Some(Direction::Left), None, Some(Direction::Right)],
                [
                    Some(Direction::BottomLeft),
                    Some(Direction::Bottom),
                    Some(Direction::BottomRight),
                ],
            ];
            egui::Grid::new(("effect_compass", exit))
                .spacing(egui::vec2(2.0, 2.0))
                .show(ui, |ui| {
                    for row in GRID {
                        for cell in row {
                            match cell.map(OptionValue::From).filter(|v| values.contains(v)) {
                                Some(v) => button(ui, v, egui::vec2(26.0, 26.0), false),
                                None => {
                                    ui.allocate_exact_size(egui::vec2(26.0, 26.0), Sense::hover());
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
        } else {
            for v in values {
                button(
                    ui,
                    v,
                    egui::vec2(ui.available_width().max(140.0), 24.0),
                    true,
                );
            }
        }
    }
    if let Some(v) = picked {
        if motion == Motion::Transition {
            set_transition_option(editor, v);
        } else {
            set_option(editor, motion, v);
        }
        ui.close();
    }
    if motion != Motion::Transition && first_has_text(editor) {
        if !def.options.is_empty() {
            ui.separator();
        }
        sequence_section(editor, ui, motion);
    }
}

/// The current slide's transition options, in their entrance-effect form.
fn current_transition_options(editor: &Editor) -> Option<AnimEffect> {
    slide(editor)
        .and_then(|s| s.transition.as_ref())
        .and_then(|t| t.effect.as_effect())
}

/// Set option `value` on the current slide's transition.
pub fn set_transition_option(editor: &mut Editor, value: super::effect_art::OptionValue) {
    update(
        editor,
        Motion::Transition,
        |t| {
            if let Some(mut fx) = t.effect.as_effect() {
                value.set(&mut fx);
                if let Some(e) = TransitionEffect::from_parts(t.effect.id(), Some(&fx)) {
                    t.effect = e;
                }
            }
        },
        |_| {},
    );
}

/// Whether the first selected object has text to play in parts.
fn first_has_text(editor: &Editor) -> bool {
    if editor.selected_group_for_animation().is_some() {
        return false;
    }
    objects(editor).first().is_some_and(|o| match &o.kind {
        coursecraft_course::ObjectKind::Text { .. } => true,
        coursecraft_course::ObjectKind::Shape { text, .. } => text.is_some(),
        _ => false,
    })
}

/// The Sequence section of Effect Options: as one object, by paragraph, by letter.
fn sequence_section(editor: &mut Editor, ui: &mut Ui, motion: Motion) {
    use coursecraft_course::Sequence;
    let p = coursecraft_render::palette(ui.ctx());
    let current = objects(editor)
        .first()
        .and_then(|o| animation(o, motion))
        .map(|a| a.sequence);
    ui.label(
        egui::RichText::new(tl!("Sequence"))
            .size(11.0)
            .color(p.text_secondary),
    );
    let mut picked = None;
    for v in Sequence::ALL {
        let icon = match v {
            Sequence::AsOne => Icon::Square,
            Sequence::ByParagraph => Icon::ListBullets,
            Sequence::ByLetter => Icon::TextAa,
        };
        let on = current == Some(v);
        let name = tl!(v.label());
        let size = egui::vec2(ui.available_width().max(140.0), 24.0);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
        let radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
        if on {
            let fill = if resp.hovered() {
                crate::widgets::selected_hover_fill(&p)
            } else {
                p.accent_subtle
            };
            ui.painter().rect_filled(rect, radius, fill);
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(rect, radius, crate::widgets::hover_fill(ui, &p));
        }
        crate::widgets::paint_focus_ring(ui, rect, radius, &resp);
        let resp = crate::widgets::with_pointer(resp, true);
        let ink = if on { p.accent_text } else { p.text };
        super::effect_art::paint_glyph(
            ui.painter(),
            egui::pos2(rect.min.x + 13.0, rect.center().y),
            16.0,
            ink,
            super::effect_art::Glyph::Icon(icon),
        );
        ui.painter().text(
            egui::pos2(rect.min.x + 28.0, rect.center().y),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(12.0),
            ink,
        );
        if resp.clicked() && !on {
            picked = Some(v);
        }
    }
    if let Some(v) = picked {
        set_sequence(editor, motion, v);
        ui.close();
    }
}

/// Set the text sequence of every selected object's `motion` animation.
pub fn set_sequence(editor: &mut Editor, motion: Motion, sequence: coursecraft_course::Sequence) {
    update(
        editor,
        motion,
        |_| {},
        |a| {
            a.sequence = sequence;
            if sequence != coursecraft_course::Sequence::ByParagraph {
                a.paragraph_starts_ms = None;
            }
        },
    );
    preview_current(editor, motion);
}

/// Set option `value` on every selected object's effect of `motion` that takes it.
pub fn set_option(editor: &mut Editor, motion: Motion, value: super::effect_art::OptionValue) {
    update(
        editor,
        motion,
        |_| {},
        |a| {
            let mut fx = a.effect.clone();
            value.set(&mut fx);
            if fx.def().is_some_and(|d| d.option_problems(&fx).is_empty()) {
                a.effect = fx;
            }
        },
    );
    preview_current(editor, motion);
}

/// The colours the table style gallery offers: the theme text and accent,
/// then the palette, without repeats; at most eight.
fn table_colors(editor: &Editor) -> Vec<coursecraft_course::Color> {
    let theme = &editor.session.course.theme;
    let mut out: Vec<coursecraft_course::Color> = Vec::new();
    let candidates = [theme.text.clone(), theme.accent.clone()]
        .into_iter()
        .chain(theme.palette.iter().map(|c| c.color.clone()));
    for color in candidates {
        if color.is_valid() && !out.iter().any(|c| same_color(&c.0, &color.0)) {
            out.push(color);
        }
        if out.len() == 8 {
            break;
        }
    }
    out
}

/// The style of each table gallery tile: "No Style" first, then each preset
/// in every offered colour, preset by preset.
fn table_styles(editor: &Editor) -> Vec<Option<coursecraft_course::TableStyle>> {
    let colors = table_colors(editor);
    std::iter::once(None)
        .chain(coursecraft_course::TABLE_PRESETS.iter().flat_map(|preset| {
            colors.iter().map(|color| {
                Some(coursecraft_course::TableStyle {
                    preset: *preset,
                    color: color.clone(),
                })
            })
        }))
        .collect()
}

fn table_tiles(editor: &Editor) -> Vec<Tile> {
    let current = super::contextual::current_table_style(editor);
    table_styles(editor)
        .into_iter()
        .map(|style| Tile {
            label: style.as_ref().map_or("No Style", |s| s.preset.label()),
            icon: Icon::XCircle,
            swatch: None,
            effect: None,
            emphasis: None,
            transition: None,
            spotlight: None,
            disabled: None,
            selected: current.as_ref().is_some_and(|c| {
                style
                    .as_ref()
                    .is_some_and(|s| s.preset == c.preset && same_color(&s.color.0, &c.color.0))
            }),
            table: style,
        })
        .collect()
}

/// A four-row, three-column sample of `style`: header, then banded body rows.
fn paint_table_style(
    painter: &egui::Painter,
    art: Rect,
    style: &coursecraft_course::TableStyle,
    enabled: bool,
) {
    use coursecraft_course::{CellPlace, Color, cell_look};
    let text = Color("#1F1F1F".into());
    let parse = |c: &Color| coursecraft_render::parse_color(c);
    // A disabled tile is dimmed with opacity, so it sinks into the panel in
    // both themes instead of getting a white wash.
    let mut painter = painter.clone();
    if !enabled {
        painter.multiply_opacity(0.4);
    }
    let painter = &painter;
    painter.rect_filled(art, CornerRadius::ZERO, Color32::WHITE);
    let rows = 4_u8;
    let columns = 3_u8;
    let cell_w = art.width() / f32::from(columns);
    let cell_h = art.height() / f32::from(rows);
    for row in 0..rows {
        let look = cell_look(style, CellPlace::of(usize::from(row), true, true), &text);
        for column in 0..columns {
            let cell = Rect::from_min_size(
                art.min + egui::vec2(f32::from(column) * cell_w, f32::from(row) * cell_h),
                egui::vec2(cell_w, cell_h),
            );
            if let Some(fill) = look.fill.as_ref().and_then(parse) {
                painter.rect_filled(cell, CornerRadius::ZERO, fill);
            }
            let ink = look
                .text
                .as_ref()
                .and_then(parse)
                .unwrap_or(Color32::from_gray(90));
            painter.line_segment(
                [
                    cell.left_center() + egui::vec2(3.0, 0.0),
                    cell.left_center() + egui::vec2(cell_w * 0.6, 0.0),
                ],
                Stroke::new(if look.bold { 1.6 } else { 1.0 }, ink),
            );
            let corners = [
                (cell.left_top(), cell.right_top()),
                (cell.right_top(), cell.right_bottom()),
                (cell.right_bottom(), cell.left_bottom()),
                (cell.left_bottom(), cell.left_top()),
            ];
            for ((a, b), edge) in corners.into_iter().zip(look.edges.iter()) {
                if let Some(color) = edge.as_ref().and_then(|e| parse(&e.color)) {
                    painter.line_segment([a, b], Stroke::new(1.0, color));
                }
            }
        }
    }
}
