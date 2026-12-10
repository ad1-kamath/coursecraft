//! Slide layout scaling, group transforms, placeholder resolution, and slide background extraction.

use std::collections::{HashMap, HashSet};

use coursecraft_course::{Color, FillStyle, MAX_OBJECT_FRAME_SIZE, Rect};

use crate::archive::{Entries, Relationship, parse_relationships};
use crate::pictures::{extract_picture_fill, process_picture};
use crate::shapes::{
    extract_gradient_fill, process_connector, process_shape, xfrm_flips, xfrm_rotation,
};
use crate::tables_charts::{TableStyleSet, process_table};
use crate::text::TextInheritance;
use crate::theme::{ThemePalette, resolve_first_color_child, resolve_solid_fill};
use crate::xml_tree::{XmlNode, parse_emu, parse_emu_offset, parse_xml_tree};
use crate::{Limits, PptxError, SkipKind, SlideContext, SlideTracker};

/// A placeholder frame in EMU: `(x, y, w, h)`.
pub(crate) type EmuFrame = (f64, f64, f64, f64);

/// Safe relative scale transform.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SlideLayout {
    pub(crate) slide_size: coursecraft_course::Size,
    pub(crate) scale: f64,
}

impl SlideLayout {
    pub(crate) fn from_emu(cx: f64, cy: f64) -> Self {
        let valid_cx = if cx > 0.0 && cx.is_finite() {
            cx
        } else {
            9_144_000.0
        };
        let valid_cy = if cy > 0.0 && cy.is_finite() {
            cy
        } else {
            5_143_500.0
        };

        let (w, h) = if valid_cx >= valid_cy {
            let w = 1280_u32;
            let h = ((1280.0 * valid_cy / valid_cx).round() as u32).clamp(1, 8192);
            (w, h)
        } else {
            let h = 1280_u32;
            let w = ((1280.0 * valid_cx / valid_cy).round() as u32).clamp(1, 8192);
            (w, h)
        };
        let scale = f64::from(w) / valid_cx;

        Self {
            slide_size: coursecraft_course::Size { w, h },
            scale,
        }
    }

    /// Multiplier from CSS px at 96 dpi to slide px (EMU scale is px per EMU).
    pub(crate) fn font_scale(self) -> f64 {
        self.scale * 914_400.0 / 96.0
    }

    pub(crate) fn to_slide_px(self, x: f64, y: f64, w: f64, h: f64) -> Rect {
        let px_x = (x * self.scale) as f32;
        let px_y = (y * self.scale) as f32;
        let px_w = (w * self.scale) as f32;
        let px_h = (h * self.scale) as f32;
        Rect {
            x: px_x,
            y: px_y,
            w: px_w.max(0.0),
            h: px_h.max(0.0),
        }
    }
}

pub(crate) fn slide_layout_from_presentation(pres_tree: &XmlNode) -> SlideLayout {
    let (mut emu_cx, mut emu_cy) = (9_144_000.0, 5_143_500.0);
    if let Some(sld_sz) = pres_tree.find_descendant("sldSz") {
        if let Some(cx_str) = sld_sz.attr("cx")
            && let Some(val) = parse_emu(cx_str)
        {
            emu_cx = val;
        }
        if let Some(cy_str) = sld_sz.attr("cy")
            && let Some(val) = parse_emu(cy_str)
        {
            emu_cy = val;
        }
    }
    SlideLayout::from_emu(emu_cx, emu_cy)
}

/// Bounding dimensions of an OpenXML group shape.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct GroupBounds {
    pub(crate) off: (f64, f64),
    pub(crate) ext: (f64, f64),
    pub(crate) ch_off: (f64, f64),
    pub(crate) ch_ext: (f64, f64),
}

/// Nested group coordinate transform: an affine map plus the rotation and flips
/// inherited by the objects inside it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GroupTransform {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    trans_x: f64,
    trans_y: f64,
    pub(crate) rotation: f64,
    pub(crate) flip_h: bool,
    pub(crate) flip_v: bool,
}

impl Default for GroupTransform {
    fn default() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            trans_x: 0.0,
            trans_y: 0.0,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
        }
    }
}

impl GroupTransform {
    pub(crate) fn compose(
        &self,
        bounds: GroupBounds,
        rotation: f64,
        flip_h: bool,
        flip_v: bool,
    ) -> Self {
        let sx = if bounds.ch_ext.0 != 0.0 {
            bounds.ext.0 / bounds.ch_ext.0
        } else {
            1.0
        };
        let sy = if bounds.ch_ext.1 != 0.0 {
            bounds.ext.1 / bounds.ch_ext.1
        } else {
            1.0
        };
        let radians = rotation.to_radians();
        let (sin, cos) = radians.sin_cos();
        let flip_x = if flip_h { -1.0 } else { 1.0 };
        let flip_y = if flip_v { -1.0 } else { 1.0 };

        // Local map: scale the child, then flip and rotate about the group's
        // parent-space centre.
        let centre_x = bounds.off.0 + bounds.ext.0 * 0.5;
        let centre_y = bounds.off.1 + bounds.ext.1 * 0.5;
        let t0_x = bounds.off.0 - bounds.ch_off.0 * sx;
        let t0_y = bounds.off.1 - bounds.ch_off.1 * sy;
        let rf_tx = cos * flip_x * t0_x - sin * flip_y * t0_y;
        let rf_ty = sin * flip_x * t0_x + cos * flip_y * t0_y;
        let rf_cx = cos * flip_x * centre_x - sin * flip_y * centre_y;
        let rf_cy = sin * flip_x * centre_x + cos * flip_y * centre_y;
        let local_tx = rf_tx + centre_x - rf_cx;
        let local_ty = rf_ty + centre_y - rf_cy;

        let m00 = cos * flip_x * sx;
        let m01 = -sin * flip_y * sy;
        let m10 = sin * flip_x * sx;
        let m11 = cos * flip_y * sy;

        Self {
            a: self.a * m00 + self.c * m10,
            b: self.b * m00 + self.d * m10,
            c: self.a * m01 + self.c * m11,
            d: self.b * m01 + self.d * m11,
            trans_x: self.a * local_tx + self.c * local_ty + self.trans_x,
            trans_y: self.b * local_tx + self.d * local_ty + self.trans_y,
            rotation: self.rotation + rotation,
            flip_h: self.flip_h ^ flip_h,
            flip_v: self.flip_v ^ flip_v,
        }
    }

    pub(crate) fn apply(&self, x: f64, y: f64, w: f64, h: f64) -> (f64, f64, f64, f64) {
        let centre_x = x + w * 0.5;
        let centre_y = y + h * 0.5;
        let tx = self.a * centre_x + self.c * centre_y + self.trans_x;
        let ty = self.b * centre_x + self.d * centre_y + self.trans_y;
        let scale_x = (self.a * self.a + self.b * self.b).sqrt();
        let scale_y = (self.c * self.c + self.d * self.d).sqrt();
        (
            tx - w * scale_x * 0.5,
            ty - h * scale_y * 0.5,
            w * scale_x,
            h * scale_y,
        )
    }

    /// Resolve the child's `(rotation_for_paint, flip_h, flip_v)` in slide space,
    /// accounting for parent group reflection + rotation and converting OOXML's
    /// `R(theta) * F` order to `paint.rs`'s `F * R(alpha)` order.
    pub(crate) fn resolve_rotation_and_flips(
        &self,
        own_rotation: f64,
        own_flip_h: bool,
        own_flip_v: bool,
    ) -> (f64, bool, bool) {
        let radians = own_rotation.to_radians();
        let (sin, cos) = radians.sin_cos();
        let fx = if own_flip_h { -1.0 } else { 1.0 };
        let fy = if own_flip_v { -1.0 } else { 1.0 };
        let m00 = cos * fx;
        let m01 = -sin * fy;
        let m10 = sin * fx;
        let m11 = cos * fy;
        let a = self.a * m00 + self.c * m10;
        let b = self.b * m00 + self.d * m10;
        let c = self.a * m01 + self.c * m11;
        let d = self.b * m01 + self.d * m11;
        let det = a * d - b * c;
        if det >= 0.0 {
            let flip_h = self.flip_h ^ own_flip_h;
            let flip_v = self.flip_v ^ own_flip_v;
            let theta = b.atan2(a).to_degrees();
            if flip_h && flip_v {
                // Both flipped is a 180-degree rotation; keep both flags off and use theta.
                (theta, false, false)
            } else {
                (theta, false, false)
            }
        } else {
            let prefer_v = (self.flip_v ^ own_flip_v) && !(self.flip_h ^ own_flip_h);
            if prefer_v {
                let theta = b.atan2(a).to_degrees();
                (-theta, false, true)
            } else {
                let theta = (-b).atan2(-a).to_degrees();
                (-theta, true, false)
            }
        }
    }
}

/// Resolves placeholder geometry from slide layouts and masters.
///
/// Each part is parsed at most once per import (cached by path). Only
/// `slide -> slideLayouts/* -> slideMasters/*` links are followed, so the
/// walk is bounded and cannot loop.
pub(crate) struct PlaceholderResolver {
    max_depth: usize,
    trees: HashMap<String, Option<XmlNode>>,
    masters: HashMap<String, Option<String>>,
    themes: HashMap<String, Option<String>>,
}

impl PlaceholderResolver {
    pub(crate) fn new(max_depth: usize) -> Self {
        Self {
            max_depth,
            trees: HashMap::new(),
            masters: HashMap::new(),
            themes: HashMap::new(),
        }
    }

    /// Parse (once) the part at `path`; `None` if missing or malformed.
    pub(crate) fn tree(&mut self, entries: &Entries<'_>, path: &str) -> Option<&XmlNode> {
        if !self.trees.contains_key(path) {
            let parsed = entries
                .get(path)
                .and_then(|b| std::str::from_utf8(&b).ok().map(str::to_owned))
                .and_then(|s| parse_xml_tree(&s, path, self.max_depth).ok());
            self.trees.insert(path.to_string(), parsed);
        }
        self.trees.get(path).and_then(Option::as_ref)
    }

    /// Parse relationships for `owner_path` if present.
    pub(crate) fn rels_of(
        &self,
        entries: &Entries<'_>,
        owner_path: &str,
    ) -> HashMap<String, Relationship> {
        let Some((folder, file)) = owner_path.rsplit_once('/') else {
            return HashMap::new();
        };
        let rels_path = format!("{folder}/_rels/{file}.rels");
        let Some(bytes) = entries.get(&rels_path) else {
            return HashMap::new();
        };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            return HashMap::new();
        };
        parse_relationships(text, &rels_path, folder, self.max_depth).unwrap_or_default()
    }

    /// The first part under `prefix` that `owner_path` relates to.
    fn related_part(
        &self,
        entries: &Entries<'_>,
        owner_path: &str,
        prefix: &str,
    ) -> Option<String> {
        let rels = self.rels_of(entries, owner_path);
        rels.values()
            .filter_map(|r| r.target.as_deref())
            .filter(|t| t.starts_with(prefix) && entries.contains_key(t))
            .min()
            .map(str::to_string)
    }

    pub(crate) fn master_of(&mut self, entries: &Entries<'_>, layout_path: &str) -> Option<String> {
        if let Some(cached) = self.masters.get(layout_path) {
            return cached.clone();
        }
        let found = self.related_part(entries, layout_path, "ppt/slideMasters/");
        self.masters.insert(layout_path.to_string(), found.clone());
        found
    }

    fn theme_of(&mut self, entries: &Entries<'_>, master_path: &str) -> Option<String> {
        if let Some(cached) = self.themes.get(master_path) {
            return cached.clone();
        }
        let found = self
            .related_part(entries, master_path, "ppt/theme/")
            .or_else(|| {
                entries
                    .contains_key("ppt/theme/theme1.xml")
                    .then(|| "ppt/theme/theme1.xml".to_string())
            });
        self.themes.insert(master_path.to_string(), found.clone());
        found
    }

    /// Resolve the theme colour palette for a slide via its layout -> master -> theme.
    pub(crate) fn resolve_palette(
        &mut self,
        entries: &Entries<'_>,
        layout_path: Option<&str>,
        slide_tree: &XmlNode,
    ) -> ThemePalette {
        let master_path = layout_path
            .and_then(|lp| self.master_of(entries, lp))
            .or_else(|| {
                entries
                    .contains_key("ppt/slideMasters/slideMaster1.xml")
                    .then(|| "ppt/slideMasters/slideMaster1.xml".to_string())
            });
        self.palette_of(entries, master_path.as_deref(), layout_path, slide_tree)
    }

    /// The colours of slide master `master_path` alone: its theme and its own colour map,
    /// never a layout's override (the master is shared by every layout and slide under it).
    pub(crate) fn resolve_master_palette(
        &mut self,
        entries: &Entries<'_>,
        master_path: &str,
    ) -> ThemePalette {
        let none = XmlNode {
            name: String::new(),
            attributes: Vec::new(),
            text: String::new(),
            children: Vec::new(),
        };
        self.palette_of(entries, Some(master_path), None, &none)
    }

    fn palette_of(
        &mut self,
        entries: &Entries<'_>,
        master_path: Option<&str>,
        layout_path: Option<&str>,
        slide_tree: &XmlNode,
    ) -> ThemePalette {
        let theme_path = master_path
            .and_then(|mp| self.theme_of(entries, mp))
            .or_else(|| {
                entries
                    .contains_key("ppt/theme/theme1.xml")
                    .then(|| "ppt/theme/theme1.xml".to_string())
            });

        let mut palette = theme_path
            .as_deref()
            .and_then(|tp| self.tree(entries, tp))
            .map(ThemePalette::from_theme_tree)
            .unwrap_or_default();

        if let Some(mp) = master_path
            && let Some(master_tree) = self.tree(entries, mp)
        {
            palette.apply_clr_map(master_tree);
        }
        if let Some(lp) = layout_path
            && let Some(layout_tree) = self.tree(entries, lp)
        {
            palette.apply_clr_map(layout_tree);
        }
        palette.apply_clr_map(slide_tree);
        palette
    }

    /// Resolve the frame for a placeholder (`type`, `idx`) via layout then master.
    pub(crate) fn resolve(
        &mut self,
        entries: &Entries<'_>,
        layout_path: Option<&str>,
        ph_type: Option<&str>,
        ph_idx: Option<&str>,
    ) -> Option<EmuFrame> {
        let layout_path = layout_path?;
        if let Some(tree) = self.tree(entries, layout_path)
            && let Some(frame) = find_placeholder_frame(tree, ph_type, ph_idx, true)
        {
            return Some(frame);
        }
        let master_path = self.master_of(entries, layout_path)?;
        let tree = self.tree(entries, &master_path)?;
        find_placeholder_frame(tree, ph_type, ph_idx, false)
    }

    /// Collect inherited `bodyPr` and `lstStyle` / `txStyles` nodes for a shape.
    pub(crate) fn resolve_text_inheritance(
        &mut self,
        entries: &Entries<'_>,
        layout_path: Option<&str>,
        ph_type: Option<&str>,
        ph_idx: Option<&str>,
        is_placeholder: bool,
    ) -> TextInheritance {
        let mut body_pr = Vec::new();
        let mut lst_styles = Vec::new();

        let Some(lp) = layout_path else {
            return TextInheritance {
                body_pr,
                lst_styles,
            };
        };

        if is_placeholder
            && let Some(layout_tree) = self.tree(entries, lp)
            && let Some(sp) = find_placeholder_sp(layout_tree, ph_type, ph_idx, true)
            && let Some(tx_body) = sp.child("txBody")
        {
            if let Some(bp) = tx_body.child("bodyPr") {
                body_pr.push(bp.clone());
            }
            if let Some(ls) = tx_body.child("lstStyle") {
                lst_styles.push(ls.clone());
            }
        }

        let Some(mp) = self.master_of(entries, lp) else {
            return TextInheritance {
                body_pr,
                lst_styles,
            };
        };
        let Some(master_tree) = self.tree(entries, &mp) else {
            return TextInheritance {
                body_pr,
                lst_styles,
            };
        };

        if is_placeholder
            && let Some(sp) = find_placeholder_sp(master_tree, ph_type, ph_idx, false)
            && let Some(tx_body) = sp.child("txBody")
        {
            if let Some(bp) = tx_body.child("bodyPr") {
                body_pr.push(bp.clone());
            }
            if let Some(ls) = tx_body.child("lstStyle") {
                lst_styles.push(ls.clone());
            }
        }

        if let Some(tx_styles) = master_tree.find_descendant("txStyles") {
            let style_name = if !is_placeholder {
                "otherStyle"
            } else {
                match normalize_ph_type(ph_type, true) {
                    "title" => "titleStyle",
                    "body" => "bodyStyle",
                    _ => "otherStyle",
                }
            };
            if let Some(style_node) = tx_styles.child(style_name) {
                lst_styles.push(style_node.clone());
            }
        }

        TextInheritance {
            body_pr,
            lst_styles,
        }
    }

    /// Find the effective `p:bg` node and the relationships of the part that owns it.
    fn resolve_background(
        &mut self,
        entries: &Entries<'_>,
        slide_tree: &XmlNode,
        slide_rels: &HashMap<String, Relationship>,
        layout_path: Option<&str>,
    ) -> Option<(XmlNode, HashMap<String, Relationship>)> {
        if let Some(bg) = slide_tree.child("cSld").and_then(|c| c.child("bg")) {
            return Some((bg.clone(), slide_rels.clone()));
        }
        let lp = layout_path?;
        if let Some(layout_tree) = self.tree(entries, lp)
            && let Some(bg) = layout_tree.child("cSld").and_then(|c| c.child("bg"))
        {
            return Some((bg.clone(), self.rels_of(entries, lp)));
        }
        let mp = self.master_of(entries, lp)?;
        let master_tree = self.tree(entries, &mp)?;
        let bg = master_tree.child("cSld").and_then(|c| c.child("bg"))?;
        Some((bg.clone(), self.rels_of(entries, &mp)))
    }
}

/// Normalise a placeholder type for matching (`ctrTitle` is a `title`, none is `body`).
pub(crate) fn normalize_ph_type(t: Option<&str>, lenient: bool) -> &str {
    match t {
        Some("ctrTitle") => "title",
        Some("subTitle" | "obj") if lenient => "body",
        Some(other) => other,
        None => "body",
    }
}

/// Find the matching placeholder `<p:sp>` in a layout/master tree.
fn find_placeholder_sp<'a>(
    tree: &'a XmlNode,
    ph_type: Option<&str>,
    ph_idx: Option<&str>,
    use_idx: bool,
) -> Option<&'a XmlNode> {
    let sp_tree = tree.find_descendant("spTree")?;
    let want_type = normalize_ph_type(ph_type, !use_idx);
    let find_matching = |by_idx: bool| {
        sp_tree.children_named("sp").find(move |sp| {
            let Some(ph) = sp
                .child("nvSpPr")
                .and_then(|nv| nv.child("nvPr"))
                .and_then(|np| np.child("ph"))
            else {
                return false;
            };
            if by_idx {
                ph_idx.is_some() && ph.attr("idx") == ph_idx
            } else {
                normalize_ph_type(ph.attr("type"), !use_idx) == want_type
            }
        })
    };
    if use_idx && let Some(sp) = find_matching(true) {
        return Some(sp);
    }
    find_matching(false)
}

/// Find the `a:xfrm` frame of the matching placeholder shape in a layout/master tree.
fn find_placeholder_frame(
    tree: &XmlNode,
    ph_type: Option<&str>,
    ph_idx: Option<&str>,
    use_idx: bool,
) -> Option<EmuFrame> {
    let sp_tree = tree.find_descendant("spTree")?;
    let want_type = normalize_ph_type(ph_type, !use_idx);
    let candidates = |by_idx: bool| {
        sp_tree.children_named("sp").filter_map(move |sp| {
            let ph = sp.child("nvSpPr")?.child("nvPr")?.child("ph")?;
            let matches = if by_idx {
                ph_idx.is_some() && ph.attr("idx") == ph_idx
            } else {
                normalize_ph_type(ph.attr("type"), !use_idx) == want_type
            };
            if !matches {
                return None;
            }
            sp_frame(sp)
        })
    };
    if use_idx && let Some(frame) = candidates(true).next() {
        return Some(frame);
    }
    candidates(false).next()
}

/// Read `spPr/xfrm` (`off` + `ext`) of a shape in EMU.
pub(crate) fn sp_frame(sp: &XmlNode) -> Option<EmuFrame> {
    let xfrm = sp.child("spPr")?.child("xfrm")?;
    let off = xfrm.child("off")?;
    let ext = xfrm.child("ext")?;
    Some((
        parse_emu_offset(off.attr("x")?)?,
        parse_emu_offset(off.attr("y")?)?,
        parse_emu(ext.attr("cx")?)?,
        parse_emu(ext.attr("cy")?)?,
    ))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn extract_slide_background(
    resolver: &mut PlaceholderResolver,
    entries: &Entries<'_>,
    slide_tree: &XmlNode,
    slide_rels: &HashMap<String, Relationship>,
    layout_path: Option<&str>,
    layout: &SlideLayout,
    theme_palette: &ThemePalette,
    imported_media: &mut Vec<(String, Vec<u8>)>,
    existing_media_names: &mut HashSet<String>,
    media_by_archive_path: &mut HashMap<String, String>,
    tracker: &mut SlideTracker,
    limits: &Limits,
    slide_parts: &HashMap<String, String>,
) -> (Option<Color>, Option<FillStyle>) {
    let Some((bg_node, bg_rels)) =
        resolver.resolve_background(entries, slide_tree, slide_rels, layout_path)
    else {
        return (None, None);
    };
    if let Some(bg_pr) = bg_node.child("bgPr") {
        if bg_pr.child("noFill").is_some() {
            return (None, None);
        }
        if let Some(color) = resolve_solid_fill(bg_pr, theme_palette) {
            return (Some(color), None);
        }
        if let Some(grad) = bg_pr.child("gradFill")
            && let Some(fill_style) = extract_gradient_fill(grad, theme_palette)
        {
            // The first stop is the solid colour under the gradient.
            let fallback = match &fill_style {
                FillStyle::Linear { stops, .. } | FillStyle::Radial { stops, .. } => {
                    stops.first().map(|s| s.color.clone())
                }
                FillStyle::Picture { .. } | FillStyle::Pattern { .. } => None,
            };
            return (fallback, Some(fill_style));
        }
        if let Some(blip_fill) = bg_pr.child("blipFill") {
            let mut dummy_title = None;
            let mut dummy_objects = Vec::new();
            let mut bg_cx = SlideContext {
                layout,
                slide_rels: &bg_rels,
                entries,
                objects: &mut dummy_objects,
                slide_title: &mut dummy_title,
                imported_media,
                existing_media_names,
                media_by_archive_path,
                tracker,
                limits,
                resolver,
                layout_path: layout_path.map(str::to_string),
                slide_parts,
                theme: theme_palette,
                table_styles: &TableStyleSet::default(),
            };
            if let Some((src, mode, tile_scale)) = extract_picture_fill(blip_fill, &mut bg_cx) {
                return (
                    None,
                    Some(FillStyle::Picture {
                        src,
                        mode,
                        tile_scale,
                    }),
                );
            }
        }
    } else if let Some(bg_ref) = bg_node.child("bgRef")
        && let Some(color) = resolve_first_color_child(bg_ref, theme_palette)
    {
        return (Some(color), None);
    }
    (None, None)
}

pub(crate) fn clamp_object_frame(frame: Rect, tracker: &mut SlideTracker) -> Rect {
    let max_dim = MAX_OBJECT_FRAME_SIZE;
    let x = if frame.x.is_finite() {
        frame.x.clamp(-max_dim, max_dim)
    } else {
        0.0
    };
    let y = if frame.y.is_finite() {
        frame.y.clamp(-max_dim, max_dim)
    } else {
        0.0
    };
    let mut w = if frame.w.is_finite() && frame.w > 0.0 {
        frame.w
    } else {
        1.0
    };
    let mut h = if frame.h.is_finite() && frame.h > 0.0 {
        frame.h
    } else {
        1.0
    };
    let clamped_pos = x != frame.x || y != frame.y;
    let oversized = w > max_dim || h > max_dim;
    if oversized {
        let scale = (max_dim / w.max(h)).min(1.0);
        w = (w * scale).clamp(1.0, max_dim);
        h = (h * scale).clamp(1.0, max_dim);
    }
    if clamped_pos || oversized {
        tracker.report_skip(
            SkipKind::InvalidGeometry,
            "Shape frame exceeded 100,000 px limit and was clamped",
        );
    }
    Rect { x, y, w, h }
}

fn drawing_id(node: &XmlNode) -> Option<&str> {
    node.child("nvSpPr")
        .and_then(|nv| nv.child("cNvPr"))
        .or_else(|| node.child("nvPicPr").and_then(|nv| nv.child("cNvPr")))
        .or_else(|| node.child("nvCxnSpPr").and_then(|nv| nv.child("cNvPr")))
        .or_else(|| node.child("nvGrpSpPr").and_then(|nv| nv.child("cNvPr")))
        .or_else(|| {
            node.child("nvGraphicFramePr")
                .and_then(|nv| nv.child("cNvPr"))
        })
        .and_then(|c| c.attr("id"))
}

fn record_pptx_id(node: &XmlNode, before: usize, cx: &mut SlideContext<'_, '_>) {
    let Some(drawing_id) = drawing_id(node) else {
        return;
    };
    let ids: Vec<String> = cx
        .objects
        .iter()
        .skip(before)
        .map(|object| object.id.clone())
        .collect();
    if !ids.is_empty() {
        cx.tracker
            .pptx_ids
            .entry(drawing_id.to_owned())
            .or_default()
            .extend(ids);
    }
}

/// Recursively process children of a group or shape tree up to depth 8.
fn is_placeholder_node(node: &XmlNode) -> bool {
    [
        "nvSpPr",
        "nvPicPr",
        "nvGrpSpPr",
        "nvCxnSpPr",
        "nvGraphicFramePr",
    ]
    .iter()
    .any(|nv| {
        node.child(nv)
            .and_then(|n| n.child("nvPr"))
            .and_then(|p| p.child("ph"))
            .is_some()
    })
}

pub(crate) fn process_non_placeholder_children(
    parent: &XmlNode,
    transform: GroupTransform,
    depth: usize,
    cx: &mut SlideContext<'_, '_>,
) -> Result<(), PptxError> {
    let filtered = XmlNode {
        name: parent.name.clone(),
        attributes: parent.attributes.clone(),
        text: parent.text.clone(),
        children: parent
            .children
            .iter()
            .filter(|c| !is_placeholder_node(c))
            .cloned()
            .collect(),
    };
    process_group_children(&filtered, transform, depth, cx)
}

pub(crate) fn process_group_children(
    parent: &XmlNode,
    transform: GroupTransform,
    depth: usize,
    cx: &mut SlideContext<'_, '_>,
) -> Result<(), PptxError> {
    for child in &parent.children {
        if cx.objects.len() >= cx.limits.max_shapes_per_slide {
            return Err(PptxError::TooManyShapes);
        }

        match child.name.as_str() {
            "sp" => {
                let before = cx.objects.len();
                process_shape(child, transform, cx);
                record_pptx_id(child, before, cx);
            }
            "pic" => {
                let before = cx.objects.len();
                process_picture(child, transform, cx);
                record_pptx_id(child, before, cx);
            }
            "grpSp" => {
                if depth >= 8 {
                    cx.tracker.report_skip(
                        SkipKind::RotationOrFlip,
                        "Nested group beyond depth limit 8 skipped",
                    );
                    continue;
                }

                let mut grp_off = (0.0, 0.0);
                let mut grp_ext = (0.0, 0.0);
                let mut grp_ch_off = (0.0, 0.0);
                let mut grp_ch_ext = (0.0, 0.0);
                let mut grp_rotation = 0.0;
                let mut grp_flip_h = false;
                let mut grp_flip_v = false;

                if let Some(grp_pr) = child.child("grpSpPr")
                    && let Some(xfrm) = grp_pr.child("xfrm")
                {
                    grp_rotation = xfrm_rotation(Some(xfrm));
                    (grp_flip_h, grp_flip_v) = xfrm_flips(Some(xfrm));

                    if let Some(off) = xfrm.child("off")
                        && let (Some(x), Some(y)) = (
                            off.attr("x").and_then(parse_emu_offset),
                            off.attr("y").and_then(parse_emu_offset),
                        )
                    {
                        grp_off = (x, y);
                    }
                    if let Some(ext) = xfrm.child("ext")
                        && let (Some(cx_val), Some(cy_val)) = (
                            ext.attr("cx").and_then(parse_emu),
                            ext.attr("cy").and_then(parse_emu),
                        )
                    {
                        grp_ext = (cx_val, cy_val);
                    }
                    if let Some(ch_off) = xfrm.child("chOff")
                        && let (Some(x), Some(y)) = (
                            ch_off.attr("x").and_then(parse_emu_offset),
                            ch_off.attr("y").and_then(parse_emu_offset),
                        )
                    {
                        grp_ch_off = (x, y);
                    }
                    if let Some(ch_ext) = xfrm.child("chExt")
                        && let (Some(cx_val), Some(cy_val)) = (
                            ch_ext.attr("cx").and_then(parse_emu),
                            ch_ext.attr("cy").and_then(parse_emu),
                        )
                    {
                        grp_ch_ext = (cx_val, cy_val);
                    }
                }

                let new_transform = transform.compose(
                    GroupBounds {
                        off: grp_off,
                        ext: grp_ext,
                        ch_off: grp_ch_off,
                        ch_ext: grp_ch_ext,
                    },
                    grp_rotation,
                    grp_flip_h,
                    grp_flip_v,
                );

                let before = cx.objects.len();
                process_group_children(child, new_transform, depth.saturating_add(1), cx)?;
                if depth == 0 && cx.objects.len().saturating_sub(before) >= 2 {
                    let spid = drawing_id(child);
                    let clean_spid: String = spid
                        .unwrap_or("")
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                        .take(90)
                        .collect();
                    let base = if clean_spid.is_empty() {
                        "pptx_grp".to_owned()
                    } else {
                        format!("pptx_grp_{clean_spid}")
                    };
                    let mut gid = base.clone();
                    let mut suffix = 2usize;
                    while cx
                        .objects
                        .iter()
                        .any(|o| o.group.as_deref() == Some(gid.as_str()) || o.id == gid)
                    {
                        gid = format!("{base}_{suffix}");
                        suffix = suffix.saturating_add(1);
                    }
                    for obj in &mut cx.objects[before..] {
                        obj.group = Some(gid.clone());
                    }
                    if let Some(spid) = spid {
                        cx.tracker.pptx_group_ids.insert(spid.to_owned(), gid);
                    }
                }
                record_pptx_id(child, before, cx);
            }
            "cxnSp" => {
                let before = cx.objects.len();
                process_connector(child, transform, cx);
                record_pptx_id(child, before, cx);
            }
            "graphicFrame" => {
                if child.find_descendant("tbl").is_some() {
                    let before = cx.objects.len();
                    process_table(child, transform, cx);
                    if cx.objects.len() == before {
                        cx.tracker.report_skip(SkipKind::Table, "Table skipped");
                    } else {
                        record_pptx_id(child, before, cx);
                    }
                } else if child.find_descendant("chart").is_some() {
                    cx.tracker.report_skip(SkipKind::Chart, "Chart skipped");
                } else if child.find_descendant("dgm").is_some()
                    || child.find_descendant("diagram").is_some()
                    || child
                        .find_descendant("graphicData")
                        .and_then(|g| g.attr("uri"))
                        .is_some_and(|u| u.contains("diagram") || u.contains("dgm"))
                {
                    cx.tracker
                        .report_skip(SkipKind::SmartArt, "SmartArt skipped");
                } else if child.find_descendant("oleObj").is_some() {
                    cx.tracker
                        .report_skip(SkipKind::OleObject, "OLE object skipped");
                } else {
                    cx.tracker
                        .report_skip(SkipKind::Chart, "Graphic frame (chart or diagram) skipped");
                }
            }
            _ => {}
        }
    }
    Ok(())
}
