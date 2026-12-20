//! Picture Tools › Format › Picture Styles ▾ (docs/ui/contextual-tabs.md).
//!
//! Two rows of tiles drawn by the shared renderer on a procedural sample picture, so a
//! tile shows what the pick does:
//!
//! - **Designer**: the 18 frames of `Image.frame` (instant print, gallery mat, browser
//!   window, phone, ...). A pick sets the frame and clears the picture's other style
//!   fields (shape, border, shadow, glow, reflection, soft edge); brightness, contrast and
//!   recolour stay.
//! - **Classic**: ready-made mixes of the plain style fields (border, shape, shadow, glow,
//!   reflection, soft edge), the same things a PowerPoint picture style saves. A pick sets
//!   all of them and removes the frame.
//!
//! Every pick is one `image.set_style`, so one undo step. The menu ends with the frame's
//! colour, accent colour and thickness, and Remove Style.

use coursecraft_course::{
    FrameKind, Glow, Outline, PictureFrame, Reflection, Shadow, ShapeKind, Size, Theme,
};
use coursecraft_render::compose::{
    AnimLook, DrawItem, Hit, ResolvedFrame, ResolvedGlow, ResolvedOutline, ResolvedShadow, Visual,
};
use coursecraft_render::paint::{Highlight, paint_items};
use coursecraft_render::sample_picture::{SAMPLE_PICTURE_KEY, SampleMedia};
use coursecraft_render::{SlideTransform, palette};
use egui::{CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use serde_json::{Value as Json, json};

use crate::Editor;
use crate::picture_style::{BORDER_COLORS, Target, color_swatch, set_style, target};

/// Tile size on screen, in points.
const TILE: egui::Vec2 = vec2(86.0, 64.0);
/// The slide the tile is drawn on: the sample picture sits in the middle, with room round it
/// for shadows and tape.
const TILE_SLIDE: Size = Size { w: 340, h: 255 };
const PICTURE: Rect = Rect::from_min_max(pos2(50.0, 45.0), pos2(290.0, 205.0));
const COLUMNS: usize = 6;

/// Thickness picks.
const THICKNESSES: [f32; 6] = [0.5, 0.75, 1.0, 1.5, 2.0, 3.0];

/// The patch that clears every style field a pick replaces.
fn cleared() -> Json {
    json!({
        "frame": null, "shape": null, "outline": null, "shadow": null,
        "glow": null, "reflection": null, "soft_edge": null
    })
}

/// One ready-made mix of plain style fields.
pub(crate) struct ClassicStyle {
    pub name: String,
    /// The `image.set_style` fields: all of shape, outline, shadow, glow, reflection and
    /// soft edge (`null` for unused ones) and `frame: null`.
    pub patch: Json,
}

fn classic(name: String, set: Json) -> ClassicStyle {
    let mut patch = cleared();
    if let (Some(map), Some(extra)) = (patch.as_object_mut(), set.as_object()) {
        for (k, v) in extra {
            map.insert(k.clone(), v.clone());
        }
    }
    ClassicStyle { name, patch }
}

/// The Classic row, built only from the plain style fields.
pub(crate) fn classic_styles(accent: &str) -> Vec<ClassicStyle> {
    vec![
        classic(
            tl!("White border").to_string(),
            json!({
                "outline": { "color": "#FFFFFF", "width": 10.0 },
                "shadow": { "color": "#00000059", "offset_x": 0.0, "offset_y": 3.0, "blur": 9.0 }
            }),
        ),
        classic(
            tl!("Thick dark mat").to_string(),
            json!({ "outline": { "color": "#1B1B1F", "width": 18.0 } }),
        ),
        classic(
            tl!("Soft-edge rectangle").to_string(),
            json!({ "soft_edge": 24.0 }),
        ),
        classic(
            tl!("Rounded with reflection").to_string(),
            json!({
                "shape": "rounded_rectangle",
                "reflection": { "size": 0.45, "opacity": 0.45, "gap": 4.0, "blur": 0.0 }
            }),
        ),
        classic(
            tl!("Oval with soft edge").to_string(),
            json!({ "shape": "ellipse", "soft_edge": 22.0 }),
        ),
        classic(
            tl!("Drop shadow").to_string(),
            json!({ "shadow": { "color": "#00000066", "offset_x": 6.0, "offset_y": 6.0, "blur": 10.0 } }),
        ),
        classic(
            tl!("Centre shadow").to_string(),
            json!({ "shadow": { "color": "#00000073", "offset_x": 0.0, "offset_y": 0.0, "blur": 24.0 } }),
        ),
        classic(
            tl!("Dashed border").to_string(),
            json!({ "outline": { "color": "#333333", "width": 6.0, "dash": "dash" } }),
        ),
        classic(
            tl!("Glow").to_string(),
            json!({ "glow": { "color": accent, "size": 16.0 } }),
        ),
        classic(
            tl!("Rounded border").to_string(),
            json!({
                "shape": "rounded_rectangle",
                "outline": { "color": accent, "width": 6.0 }
            }),
        ),
        classic(
            tl!("Oval border").to_string(),
            json!({
                "shape": "ellipse",
                "outline": { "color": "#FFFFFF", "width": 10.0 },
                "shadow": { "color": "#00000059", "offset_x": 0.0, "offset_y": 4.0, "blur": 12.0 }
            }),
        ),
        classic(
            tl!("Reflected").to_string(),
            json!({ "reflection": { "size": 0.5, "opacity": 0.5, "gap": 0.0, "blur": 0.0 } }),
        ),
    ]
}

/// What a tile draws: the style fields of a pick.
#[derive(Default)]
struct TileStyle {
    frame: Option<PictureFrame>,
    shape: Option<ShapeKind>,
    outline: Option<Outline>,
    shadow: Option<Shadow>,
    glow: Option<Glow>,
    reflection: Option<Reflection>,
    soft_edge: Option<f32>,
}

fn field<T: serde::de::DeserializeOwned>(patch: &Json, key: &str) -> Option<T> {
    patch
        .get(key)
        .filter(|v| !v.is_null())
        .and_then(|v| serde_json::from_value(v.clone()).ok())
}

impl TileStyle {
    fn from_patch(patch: &Json) -> Self {
        Self {
            frame: field::<PictureFrame>(patch, "frame").map(|f| f.sanitised()),
            shape: field(patch, "shape"),
            outline: field(patch, "outline"),
            shadow: field(patch, "shadow"),
            glow: field(patch, "glow"),
            reflection: field::<Reflection>(patch, "reflection").map(|r| r.sanitised()),
            soft_edge: field::<f32>(patch, "soft_edge").map(coursecraft_course::clamp_soft_edge),
        }
    }

    fn item(&self) -> DrawItem {
        let parse = |c: &coursecraft_course::Color| coursecraft_render::parse_color(c);
        DrawItem {
            hit: Hit::None,
            rect: PICTURE,
            visual: Visual::Image {
                src: SAMPLE_PICTURE_KEY.to_owned(),
                alt: String::new(),
                crop: None,
                outline: self.outline.as_ref().and_then(|o| {
                    Some(ResolvedOutline {
                        color: parse(&o.color)?,
                        width: o.width,
                        dash: o.dash,
                        dash_pattern: o.dash_pattern.clone(),
                        join: o.join,
                        miter_limit: o.miter_limit,
                    })
                }),
                shape: self.shape,
                adjust: None,
                reflection: self.reflection.clone(),
                soft_edge: self.soft_edge.filter(|w| *w > 0.0),
                effect_3d: None,
                frame: self.frame.as_ref().map(|f| ResolvedFrame {
                    kind: f.kind,
                    color: f.color.as_ref().and_then(parse),
                    accent: f.accent.as_ref().and_then(parse),
                    thickness: f.thickness,
                    seed: coursecraft_render::seed_for_id("tile"),
                }),
            },
            dimmed: false,
            opacity: 1.0,
            clip: None,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
            shadow: self.shadow.as_ref().and_then(|s| {
                Some(ResolvedShadow {
                    color: parse(&s.color)?,
                    offset_x: s.offset_x,
                    offset_y: s.offset_y,
                    blur: s.blur,
                })
            }),
            glow: self.glow.as_ref().and_then(|g| {
                Some(ResolvedGlow {
                    color: parse(&g.color)?,
                    size: g.size,
                })
            }),
            media_time_ms: None,
            links: Vec::new(),
            show_table_overflow: false,
            clip_rect: None,
            mark: None,
            is_state_extra: false,
            anim: AnimLook {
                scale: (1.0, 1.0),
                tint: None,
                mask: None,
                state_scale: 1.0,
            },
            group_anim: None,
            stretch: false,
        }
    }
}

/// Draw one tile with the shared renderer and return its response.
fn tile(
    editor: &mut Editor,
    ui: &mut Ui,
    style: &TileStyle,
    name: &str,
    selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(TILE, Sense::click());
    let p = palette(ui.ctx());
    let hovered = response.hovered() || response.has_focus();
    if hovered {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(5),
            crate::widgets::hover_fill(ui, &p),
        );
    }
    let theme: &Theme = &editor.session.course.theme;
    if ui.is_rect_visible(rect)
        && let Some(t) = SlideTransform::fit(rect.shrink(2.0), TILE_SLIDE)
    {
        paint_items(
            &ui.painter().with_clip_rect(rect),
            &t,
            &[style.item()],
            Highlight::default(),
            Some((&mut editor.media_cache, &SampleMedia)),
            Some(theme),
            None,
            (0.0, 0.0),
        );
    }
    if selected {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(5),
            Stroke::new(2.0, p.accent),
            StrokeKind::Inside,
        );
    }
    editor
        .ui
        .picture_gallery_rects
        .push((name.to_owned(), rect));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.to_owned()));
    crate::widgets::with_pointer(response, true).on_hover_text(name)
}

fn designer_name(kind: FrameKind) -> String {
    match kind {
        FrameKind::InstantPhoto => tl!("Instant print"),
        FrameKind::GalleryMat => tl!("Gallery mat"),
        FrameKind::TapeCorners => tl!("Taped corners"),
        FrameKind::PhotoStack => tl!("Photo stack"),
        FrameKind::OffsetBlock => tl!("Offset block"),
        FrameKind::GradientRing => tl!("Colour ring"),
        FrameKind::Sticker => tl!("Sticker"),
        FrameKind::BrowserWindow => tl!("Browser window"),
        FrameKind::Laptop => tl!("Laptop"),
        FrameKind::Phone => tl!("Phone"),
        FrameKind::FilmStrip => tl!("Film strip"),
        FrameKind::Stamp => tl!("Postage stamp"),
        FrameKind::CornerBrackets => tl!("Corner brackets"),
        FrameKind::Neon => tl!("Neon"),
        FrameKind::TornPaper => tl!("Torn paper"),
        FrameKind::Blob => tl!("Soft blob"),
        FrameKind::SoftCard => tl!("Soft card"),
        FrameKind::DoubleLine => tl!("Double line"),
    }
    .to_string()
}

/// Picture frame picker row for Properties › Object › Style › More….
pub(crate) fn frame_picker_row(
    ui: &mut Ui,
    slide_id: &str,
    obj_id: &str,
    frame: Option<&PictureFrame>,
    state_ctx_ref: Option<&crate::properties::StateEditCtx<'_>>,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let current = frame.map(|f| f.kind);
    let label = current.map_or_else(|| tl!("None").to_string(), designer_name);
    ui.add_enabled_ui(state_ctx_ref.is_none(), |ui| {
        crate::properties::inspector_row(ui, "Frame", |ui| {
            let rem_w = ui.available_width().max(30.0);
            crate::widgets::styled_combo(ui, "shape_style_picture_frame", rem_w)
                .selected_text(label)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(current.is_none(), tl!("None"))
                        .clicked()
                        && current.is_some()
                    {
                        actions_to_run.push((
                            "image.set_style",
                            json!({
                                "slide": slide_id,
                                "object": obj_id,
                                "frame": null,
                            }),
                        ));
                    }
                    for kind in FrameKind::ALL.iter().copied() {
                        let selected = current == Some(kind);
                        if ui.selectable_label(selected, designer_name(kind)).clicked() && !selected
                        {
                            let mut patch = cleared();
                            patch["slide"] = json!(slide_id);
                            patch["object"] = json!(obj_id);
                            patch["frame"] = json!({ "kind": kind });
                            actions_to_run.push(("image.set_style", patch));
                        }
                    }
                });
        });
    })
    .response
    .on_disabled_hover_text(crate::STATE_LOCK_TOOLTIP);
}

/// The frame as the patch's `frame` value, with one part changed.
fn frame_patch(t: &Target, change: impl FnOnce(&mut PictureFrame)) -> Option<Json> {
    let mut frame = t.frame.clone()?;
    change(&mut frame);
    Some(json!({ "frame": serde_json::to_value(frame.sanitised()).ok()? }))
}

fn colour_menu(editor: &mut Editor, ui: &mut Ui, t: &Target, accent: bool) {
    let current = t.frame.as_ref().and_then(|f| {
        if accent {
            f.accent.as_ref()
        } else {
            f.color.as_ref()
        }
        .map(|c| c.0.to_uppercase())
    });
    let course_accent = editor.session.course.theme.accent.0.clone();
    if ui
        .selectable_label(
            current.is_none(),
            if accent {
                tl!("Course accent")
            } else {
                tl!("Frame default")
            },
        )
        .clicked()
        && let Some(patch) = frame_patch(t, |f| {
            if accent {
                f.accent = None;
            } else {
                f.color = None;
            }
        })
    {
        set_style(editor, t, patch);
        ui.close();
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        ui.set_max_width(7.0 * 24.0 + 24.0);
        let mut colours: Vec<(String, String)> =
            vec![(tl!("Course accent").to_string(), course_accent)];
        colours.extend(
            BORDER_COLORS
                .iter()
                .map(|(name, hex)| (tl!(*name).to_string(), (*hex).to_owned())),
        );
        colours.extend([
            (tl!("Warm paper").to_string(), "#F6F3EE".to_owned()),
            (tl!("Midnight").to_string(), "#0E1021".to_owned()),
        ]);
        for (name, hex) in colours {
            let selected = current.as_deref() == Some(hex.to_uppercase().as_str());
            if color_swatch(ui, &hex, &name, selected).clicked()
                && let Some(patch) = frame_patch(t, |f| {
                    let value = Some(coursecraft_course::Color(hex.clone()));
                    if accent {
                        f.accent = value;
                    } else {
                        f.color = value;
                    }
                })
            {
                set_style(editor, t, patch);
                ui.close();
            }
        }
    });
}

/// Picture Styles ▾.
pub(crate) fn styles_menu(editor: &mut Editor, ui: &mut Ui) {
    editor.ui.picture_gallery_rects.clear();
    let Some(t) = target(editor) else {
        return;
    };
    let accent = editor.session.course.theme.accent.0.clone();
    ui.label(egui::RichText::new(tl!("Designer")).weak().small());
    let mut picked: Option<Json> = None;
    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
    egui::Grid::new("picture_styles_designer")
        .spacing(vec2(4.0, 4.0))
        .show(ui, |ui| {
            for (i, kind) in FrameKind::ALL.iter().copied().enumerate() {
                let mut patch = cleared();
                patch["frame"] = json!({ "kind": kind });
                let style = TileStyle::from_patch(&patch);
                let on = t.frame.as_ref().is_some_and(|f| f.kind == kind);
                if tile(editor, ui, &style, &designer_name(kind), on).clicked() {
                    picked = Some(patch);
                }
                if (i + 1) % COLUMNS == 0 {
                    ui.end_row();
                }
            }
        });
    ui.add_space(4.0);
    ui.label(egui::RichText::new(tl!("Classic")).weak().small());
    egui::Grid::new("picture_styles_classic")
        .spacing(vec2(4.0, 4.0))
        .show(ui, |ui| {
            for (i, entry) in classic_styles(&accent).into_iter().enumerate() {
                let style = TileStyle::from_patch(&entry.patch);
                if tile(editor, ui, &style, &entry.name, false).clicked() {
                    picked = Some(entry.patch);
                }
                if (i + 1) % COLUMNS == 0 {
                    ui.end_row();
                }
            }
        });
    if let Some(patch) = picked {
        set_style(editor, &t, patch);
        ui.close();
        return;
    }
    ui.separator();
    let framed = t.frame.is_some();
    let why = tl!("Pick a designer style first");
    ui.add_enabled_ui(framed, |ui| {
        ui.menu_button(tl!("Frame colour"), |ui| colour_menu(editor, ui, &t, false))
            .response
            .on_disabled_hover_text(why);
        ui.menu_button(tl!("Accent colour"), |ui| colour_menu(editor, ui, &t, true))
            .response
            .on_disabled_hover_text(why);
        ui.menu_button(tl!("Thickness"), |ui| {
            let now = t.frame.as_ref().map(|f| f.thickness);
            for value in THICKNESSES {
                let on = now.is_some_and(|n| (n - value).abs() < 0.01);
                if ui
                    .radio(on, format!("{} %", (value * 100.0).round()))
                    .clicked()
                    && let Some(patch) = frame_patch(&t, |f| f.thickness = value)
                {
                    set_style(editor, &t, patch);
                    ui.close();
                }
            }
        })
        .response
        .on_disabled_hover_text(why);
    });
    let styled = framed
        || t.shape.is_some()
        || t.outline.is_some()
        || t.shadow.is_some()
        || t.glow.is_some()
        || t.reflection.is_some()
        || t.soft_edge.is_some();
    if ui
        .add_enabled(styled, egui::Button::new(tl!("Remove style")))
        .on_disabled_hover_text(tl!("The picture has no style"))
        .clicked()
    {
        set_style(editor, &t, cleared());
        ui.close();
    }
}
