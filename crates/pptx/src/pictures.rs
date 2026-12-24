//! Picture, blip, crop, and media element import for PPTX.

use std::sync::Arc;

use coursecraft_course::{
    Object, ObjectKind, PictureAdjust, PictureFillMode, Recolor, Reflection, ShapeKind, Timing,
    clamp_soft_edge,
};

use crate::archive::sanitize_media_name;
use crate::master_layout::{GroupTransform, SlideLayout, clamp_object_frame};
use crate::shapes::{
    extract_effects, extract_outline, normalized_pptx_rotation, xfrm_flips, xfrm_rotation,
};
use crate::theme::{ThemePalette, resolve_first_color_child};
use crate::xml_tree::{XmlNode, attr_f64, parse_emu, parse_emu_offset};
use crate::{SkipKind, SlideContext, SlideTracker};

/// `a:blipFill` on a shape into a picture source and fit.
pub(crate) fn extract_picture_fill(
    blip_fill: &XmlNode,
    cx: &mut SlideContext<'_, '_>,
) -> Option<(String, PictureFillMode, [f32; 2])> {
    let blip = blip_fill.child("blip")?;
    let safe_src = import_blip_picture(blip, cx)?;
    let (mode, tile_scale) = if let Some(tile) = blip_fill.child("tile") {
        let sx = attr_f64(tile, "sx")
            .map(|v| (v / 100_000.0).clamp(0.01, 100.0) as f32)
            .unwrap_or(1.0);
        let sy = attr_f64(tile, "sy")
            .map(|v| (v / 100_000.0).clamp(0.01, 100.0) as f32)
            .unwrap_or(1.0);
        (PictureFillMode::Tile, [sx, sy])
    } else {
        (PictureFillMode::Stretch, [1.0, 1.0])
    };
    Some((safe_src, mode, tile_scale))
}

/// Map a picture's `a:srcRect` onto the crop rect CourseCraft stores.
///
/// PowerPoint gives the fraction cropped off each side in thousandths of a
/// percent. The result is the kept window of the source; anything that does not
/// leave a positive, finite window inside the picture is ignored (no crop).
fn src_rect_crop(blip_fill: &XmlNode) -> Option<coursecraft_course::CropRect> {
    let src_rect = blip_fill.child("srcRect")?;
    // A side that is missing or unreadable counts as nothing cropped there.
    let side = |name: &str| -> Option<f32> {
        match src_rect.attr(name) {
            None => Some(0.0),
            Some(v) => v
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .filter(|v| (0.0..=100_000.0).contains(v))
                .map(|v| (v / 100_000.0) as f32),
        }
    };
    let left = side("l")?;
    let top = side("t")?;
    let right = side("r")?;
    let bottom = side("b")?;
    // Values are applied in the order PowerPoint does, each clamped so the crop
    // never leaves the picture. Only what changes the window is kept.
    let x = left.min(1.0);
    let y = top.min(1.0);
    let w = 1.0 - x - right.min(1.0 - x);
    let h = 1.0 - y - bottom.min(1.0 - y);
    let crop = coursecraft_course::CropRect { x, y, w, h };
    // A crop that keeps the whole picture is the same as no crop.
    if !crop.is_valid() || crop.is_full() {
        return None;
    }
    Some(crop)
}

/// Resolve a picture relationship to its archive path and bytes.
fn relationship_picture(embed_id: &str, cx: &SlideContext<'_, '_>) -> Option<(String, Arc<[u8]>)> {
    let rel = cx.slide_rels.get(embed_id)?;
    if rel.is_external {
        return None;
    }
    let target = rel.target.as_deref()?;
    let bytes = cx.entries.get(target)?;
    Some((target.to_owned(), bytes))
}

fn is_svg_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".svg") || lower.ends_with(".svgz")
}

fn picture_bytes_are_valid(path: &str, bytes: &[u8]) -> bool {
    if is_svg_path(path) {
        coursecraft_media::decode_svg(bytes, (32, 32), &coursecraft_media::Limits::default())
            .is_ok()
    } else {
        coursecraft_media::decode_image(bytes, &coursecraft_media::Limits::default()).is_ok()
    }
}

/// A picture part ready to store: EMF and WMF clip art becomes SVG (vectors
/// kept, renamed `.svg`); other formats are kept as they are when they decode.
fn usable_picture(
    path: String,
    bytes: &[u8],
    tracker: &mut SlideTracker,
) -> Option<(String, Vec<u8>)> {
    let metafile = coursecraft_media::is_metafile_name(&path)
        || (!is_svg_path(&path) && coursecraft_media::is_metafile(bytes));
    if !metafile {
        return picture_bytes_are_valid(&path, bytes).then(|| (path, bytes.to_vec()));
    }
    let converted =
        coursecraft_media::metafile_to_svg(bytes, &coursecraft_media::BundledFonts).ok()?;
    if !picture_bytes_are_valid("picture.svg", &converted.svg) {
        return None;
    }
    let name = std::path::Path::new(&path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("picture.emf");
    let mut lost = Vec::new();
    if converted.skipped_records > 0 {
        lost.push(format!("{} unread records", converted.skipped_records));
    }
    if converted.missing_glyphs > 0 {
        lost.push(format!(
            "{} characters no font draws",
            converted.missing_glyphs
        ));
    }
    if !lost.is_empty() {
        tracker.report_skip(
            SkipKind::MetafilePart,
            format!("{name} imported as SVG without {}", lost.join(" and ")),
        );
    }
    let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
    let svg_name = coursecraft_media::metafile_svg_name(name);
    let svg_path = if folder.is_empty() {
        svg_name
    } else {
        format!("{folder}/{svg_name}")
    };
    Some((svg_path, converted.svg))
}

/// Store an imported media blob once and record its archive path in the dedup cache.
fn store_archive_media(
    archive_path: String,
    file_name_path: &str,
    bytes: Vec<u8>,
    cx: &mut SlideContext<'_, '_>,
) -> String {
    let file_name = std::path::Path::new(file_name_path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("media.bin");
    let safe_src = sanitize_media_name(file_name, cx.existing_media_names);
    cx.existing_media_names.insert(safe_src.clone());
    cx.imported_media.push((safe_src.clone(), bytes));
    cx.media_by_archive_path
        .insert(archive_path, safe_src.clone());
    safe_src
}

/// Pick and deduplicate the picture part for a `a:blip`: an `asvg:svgBlip` vector
/// part wins over the PNG fallback that older PowerPoint versions need.
fn import_blip_picture(blip: &XmlNode, cx: &mut SlideContext<'_, '_>) -> Option<String> {
    if let Some(svg) = blip.find_descendant("svgBlip")
        && let Some(embed_id) = svg.attr("r:embed").or_else(|| svg.attr("embed"))
        && let Some((path, bytes)) = relationship_picture(embed_id, cx)
        && is_svg_path(&path)
    {
        if let Some(cached) = cx.media_by_archive_path.get(&path) {
            return Some(cached.clone());
        }
        if picture_bytes_are_valid(&path, &bytes) {
            return Some(store_archive_media(path.clone(), &path, bytes.to_vec(), cx));
        }
    }

    let embed_id = blip.attr("r:embed").or_else(|| blip.attr("embed"))?;
    let (path, bytes) = relationship_picture(embed_id, cx)?;
    if let Some(cached) = cx.media_by_archive_path.get(&path) {
        return Some(cached.clone());
    }
    let (converted_path, pic_bytes) = usable_picture(path.clone(), &bytes, cx.tracker)?;
    Some(store_archive_media(path, &converted_path, pic_bytes, cx))
}

/// Extract brightness, contrast and recolour from `a:blip`, returning `None`
/// when every adjustment is neutral.
fn extract_picture_adjust(blip: &XmlNode, theme: &ThemePalette) -> Option<PictureAdjust> {
    let (brightness, contrast) = blip.child("lum").map_or((0.0, 0.0), |lum| {
        let b = attr_f64(lum, "bright")
            .map(|v| (v / 100_000.0).clamp(-1.0, 1.0) as f32)
            .unwrap_or(0.0);
        let c = attr_f64(lum, "contrast")
            .map(|v| (v / 100_000.0).clamp(-1.0, 1.0) as f32)
            .unwrap_or(0.0);
        (b, c)
    });

    let recolor = if let Some(duotone) = blip.child("duotone")
        && let Some(color) = resolve_first_color_child(duotone, theme)
    {
        Recolor::Duotone { color }
    } else if blip.child("grayscl").is_some() {
        Recolor::Greyscale
    } else {
        Recolor::None
    };

    let adj = PictureAdjust {
        brightness,
        contrast,
        recolor,
    }
    .sanitised();
    if adj.is_identity() { None } else { Some(adj) }
}

/// Extract soft-edge width and reflection from `p:spPr/a:effectLst` (pictures and shapes).
pub(crate) fn extract_picture_effects(
    sp_pr: &XmlNode,
    layout: SlideLayout,
) -> (Option<f32>, Option<Reflection>) {
    let Some(effects) = sp_pr.child("effectLst") else {
        return (None, None);
    };

    let soft_edge = effects
        .child("softEdge")
        .and_then(|node| attr_f64(node, "rad"))
        .map(|rad| rad * layout.scale)
        .filter(|px| px.is_finite() && *px > 0.0)
        // Clamp in f64: a huge width must hit the cap, not overflow `f32` to infinity.
        .map(|px| clamp_soft_edge(px.min(f64::from(coursecraft_course::MAX_SOFT_EDGE)) as f32))
        .filter(|&px| px > 0.0);

    let reflection = effects.child("reflection").map(|node| {
        let finite_f32 = |v: f64, default: f32| {
            if v.is_finite() { v as f32 } else { default }
        };
        let size = finite_f32(
            attr_f64(node, "endPos").unwrap_or(100_000.0) / 100_000.0,
            0.5,
        );
        let opacity = finite_f32(attr_f64(node, "stA").unwrap_or(100_000.0) / 100_000.0, 0.5);
        let gap = finite_f32(attr_f64(node, "dist").unwrap_or(0.0) * layout.scale, 0.0);
        let blur = finite_f32(attr_f64(node, "blurRad").unwrap_or(0.0) * layout.scale, 0.0);
        Reflection {
            size,
            opacity,
            gap,
            blur,
        }
        .sanitised()
    });

    (soft_edge, reflection)
}

/// Best-effort `a:scene3d` (camera rotation) and `a:sp3d` (extrusion, bevel) of a picture or
/// shape. Lighting, materials and the bevel's bottom face are not mapped. `None` when nothing
/// usable is there.
pub(crate) fn extract_effect_3d(
    sp_pr: &XmlNode,
    layout: SlideLayout,
    theme: &ThemePalette,
) -> Option<coursecraft_course::Effect3d> {
    use coursecraft_course::{Bevel, BevelProfile, Effect3d};
    let mut effect = Effect3d::default();
    let finite = |v: f64| if v.is_finite() { v } else { 0.0 };
    if let Some(camera) = sp_pr.child("scene3d").and_then(|s| s.child("camera")) {
        // Angles are in 60000ths of a degree; fold into -180..180 first.
        let degrees = |node: &XmlNode, name: &str| {
            let raw = finite(attr_f64(node, name).unwrap_or(0.0)) / 60_000.0;
            let folded = (raw + 180.0).rem_euclid(360.0) - 180.0;
            folded as f32
        };
        if let Some(rot) = camera.child("rot") {
            effect.rot_x = degrees(rot, "lat");
            effect.rot_y = degrees(rot, "lon");
        }
        let preset = camera.attr("prst").unwrap_or("");
        let flat_camera = ["orthographic", "isometric", "oblique", "legacyOblique"]
            .iter()
            .any(|p| preset.starts_with(p));
        effect.perspective = if flat_camera { 0.0 } else { 35.0 };
    }
    if let Some(sp3d) = sp_pr.child("sp3d") {
        // Scale and cap in f64 before narrowing, so an overflowing number lands on the cap.
        let px = |v: f64, cap: f32| (finite(v) * layout.scale).clamp(0.0, f64::from(cap)) as f32;
        effect.depth = px(
            attr_f64(sp3d, "extrusionH").unwrap_or(0.0),
            coursecraft_course::MAX_3D_DEPTH,
        );
        effect.depth_color = sp3d
            .child("extrusionClr")
            .and_then(|c| resolve_first_color_child(c, theme));
        if let Some(bevel) = sp3d.child("bevelT") {
            let profile = match bevel.attr("prst").unwrap_or("circle") {
                "angle" | "slope" | "coolSlant" => BevelProfile::Chamfer,
                "hardEdge" | "divot" | "riblet" | "cross" | "artDeco" => BevelProfile::Step,
                _ => BevelProfile::Round,
            };
            effect.bevel = Some(Bevel {
                profile,
                width: px(
                    attr_f64(bevel, "w").unwrap_or(76_200.0),
                    coursecraft_course::MAX_BEVEL_SIZE,
                ),
                height: px(
                    attr_f64(bevel, "h").unwrap_or(76_200.0),
                    coursecraft_course::MAX_BEVEL_SIZE,
                ),
            });
        }
    }
    let effect = effect.sanitised();
    (!effect.is_inert()).then_some(effect)
}

/// Process a `<p:pic>` picture element (or video/audio media picture).
pub(crate) fn process_picture(
    pic: &XmlNode,
    transform: GroupTransform,
    cx: &mut SlideContext<'_, '_>,
) {
    let has_audio = pic.find_descendant("audioFile").is_some();
    let has_video =
        pic.find_descendant("videoFile").is_some() || pic.find_descendant("media").is_some();
    if has_audio && !has_video {
        cx.tracker
            .report_skip(SkipKind::Media, "Audio picture skipped");
        return;
    }

    let c_nv = pic.child("nvPicPr").and_then(|nv| nv.child("cNvPr"));
    let name = c_nv.and_then(|c| c.attr("name")).unwrap_or("").to_string();
    let descr = c_nv.and_then(|c| c.attr("descr")).unwrap_or("").to_string();
    let alt = if !descr.trim().is_empty() {
        descr
    } else {
        name.clone()
    };

    // Frame
    let Some(sp_pr) = pic.child("spPr") else {
        return;
    };
    let Some(xfrm) = sp_pr.child("xfrm") else {
        return;
    };

    let (own_flip_h, own_flip_v) = xfrm_flips(Some(xfrm));
    let own_rotation = xfrm_rotation(Some(xfrm));
    let (rotation, flip_h, flip_v) =
        transform.resolve_rotation_and_flips(own_rotation, own_flip_h, own_flip_v);

    let (Some(off_node), Some(ext_node)) = (xfrm.child("off"), xfrm.child("ext")) else {
        cx.tracker
            .report_skip(SkipKind::InvalidGeometry, "Picture missing geometry");
        return;
    };

    let (Some(emu_x), Some(emu_y), Some(emu_w), Some(emu_h)) = (
        off_node.attr("x").and_then(parse_emu_offset),
        off_node.attr("y").and_then(parse_emu_offset),
        ext_node.attr("cx").and_then(parse_emu),
        ext_node.attr("cy").and_then(parse_emu),
    ) else {
        cx.tracker.report_skip(
            SkipKind::InvalidGeometry,
            "Picture geometry invalid or huge",
        );
        return;
    };

    let (root_x, root_y, root_w, root_h) = transform.apply(emu_x, emu_y, emu_w, emu_h);
    let frame = cx.layout.to_slide_px(root_x, root_y, root_w, root_h);

    let mut poster_src: Option<String> = None;
    let mut crop: Option<coursecraft_course::CropRect> = None;
    let mut adjust: Option<PictureAdjust> = None;
    if let Some(blip_fill) = pic.child("blipFill")
        && let Some(blip) = blip_fill.child("blip")
        && let Some(embed_id) = blip.attr("r:embed").or_else(|| blip.attr("embed"))
    {
        if !cx.slide_rels.contains_key(embed_id)
            || cx
                .slide_rels
                .get(embed_id)
                .is_some_and(|rel| rel.is_external)
        {
            if !has_video {
                cx.tracker.report_skip(
                    SkipKind::ExternalTarget,
                    "Missing or external picture target",
                );
                return;
            }
        } else if let Some(safe_src) = import_blip_picture(blip, cx) {
            poster_src = Some(safe_src);
            crop = src_rect_crop(blip_fill);
            adjust = extract_picture_adjust(blip, cx.theme);
        } else if !has_video {
            cx.tracker.report_skip(
                SkipKind::UndecodablePicture,
                "Picture file not found or undecodable",
            );
            return;
        }
    } else if !has_video {
        return;
    }

    let outline = extract_outline(sp_pr, *cx.layout, cx.theme);
    let shape = sp_pr
        .child("prstGeom")
        .and_then(|prst| prst.attr("prst"))
        .and_then(coursecraft_course::shape_kind_for_ooxml)
        .filter(|sk| *sk != ShapeKind::Rectangle);
    let frame = clamp_object_frame(frame, cx.tracker);

    if has_video {
        let vid_rid = pic
            .find_descendant("media")
            .and_then(|m| m.attr("r:embed").or_else(|| m.attr("embed")))
            .or_else(|| {
                pic.find_descendant("videoFile").and_then(|v| {
                    v.attr("r:link")
                        .or_else(|| v.attr("link"))
                        .or_else(|| v.attr("r:embed"))
                        .or_else(|| v.attr("embed"))
                })
            });
        let video_target = vid_rid
            .and_then(|rid| cx.slide_rels.get(rid))
            .filter(|rel| !rel.is_external)
            .and_then(|rel| rel.target.as_deref())
            .map(str::to_owned);
        if let Some(vid_path) = video_target
            && let Some(safe_vid) = cx
                .media_by_archive_path
                .get(&vid_path)
                .cloned()
                .or_else(|| {
                    cx.entries.get(&vid_path).map(|bytes| {
                        store_archive_media(vid_path.clone(), &vid_path, bytes.to_vec(), cx)
                    })
                })
        {
            cx.tracker.image_count = cx.tracker.image_count.saturating_add(1);
            let obj_id = format!("video{}", cx.tracker.image_count);
            let obj_name = if name.is_empty() {
                format!("Video {}", cx.tracker.image_count)
            } else {
                name
            };
            cx.objects.push(Object {
                former_group: None,
                place: None,
                button_set: None,
                id: obj_id,
                name: obj_name,
                kind: ObjectKind::Video {
                    src: safe_vid,
                    autoplay: false,
                    captions: None,
                    volume: 1.0,
                    trim: None,
                    cuts: Vec::new(),
                    splits: Vec::new(),
                    cues: Vec::new(),
                    poster: poster_src,
                    compression: None,
                    new_window: false,
                    fade_in_ms: 0,
                    fade_out_ms: 0,
                    controls: coursecraft_course::VideoControls::None,
                },
                frame,
                timing: Timing::default(),
                states: Vec::new(),
                initial_state: "normal".to_string(),
                state_transition_ms: 0,
                entrance: None,
                exit: None,
                motion_paths: Vec::new(),
                emphasis: Vec::new(),
                focus_order: None,
                decorative: false,
                description: None,
                group: None,
                panel: None,
                rotation: normalized_pptx_rotation(rotation),
                flip_h,
                flip_v,
                opacity: 1.0,
                shadow: None,
                glow: None,
                drag: None,
                locked: false,
                editor_hidden: false,
                placeholder: None,
                stretch: true,
            });
            return;
        }
        cx.tracker.report_skip(
            SkipKind::Media,
            "Video media part missing; kept poster picture",
        );
    }

    let Some(safe_src) = poster_src else {
        return;
    };

    let effect_3d = extract_effect_3d(sp_pr, *cx.layout, cx.theme);
    if effect_3d.is_none() && (sp_pr.child("scene3d").is_some() || sp_pr.child("sp3d").is_some()) {
        cx.tracker
            .report_skip(SkipKind::Picture3dEffect, "3D picture effect left out");
    }

    let (shadow, glow) = extract_effects(sp_pr, *cx.layout, cx.theme);
    let (soft_edge, reflection) = extract_picture_effects(sp_pr, *cx.layout);

    cx.tracker.image_count = cx.tracker.image_count.saturating_add(1);
    let obj_id = format!("image{}", cx.tracker.image_count);
    let obj_name = if name.is_empty() {
        format!("Picture {}", cx.tracker.image_count)
    } else {
        name
    };

    cx.objects.push(Object {
        former_group: None,
        place: None,
        button_set: None,
        id: obj_id,
        name: obj_name,
        kind: ObjectKind::Image {
            zoomable: false,
            adjust,
            reflection,
            soft_edge,
            effect_3d,
            frame: None,
            src: safe_src,
            alt,
            crop,
            outline,
            shape,
            compression: None,
        },
        frame,
        timing: Timing::default(),
        states: Vec::new(),
        initial_state: "normal".to_string(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: normalized_pptx_rotation(rotation),
        flip_h,
        flip_v,
        opacity: 1.0,
        shadow,
        glow,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: true,
    });
}
