//! Library icons: insert, restyle and search (course-model.md › Icons).

use coursecraft_course::{
    ButtonIcon, ButtonIconPosition, Color, IconBackground, IconStyle, ObjectKind, Outline,
};
use serde_json::{Value as Json, json};

use super::object::{object_add, object_or_objects_param};
use super::{bad, find_object_mut, keep_valid, opt, req, slide_mut};
use crate::{Result, Session};

/// Default side of a new icon, in slide pixels.
const DEFAULT_SIZE: f32 = 96.0;
/// Most results `icon.search` returns.
const MAX_SEARCH: usize = 500;

fn library_style(style: IconStyle) -> coursecraft_icons::Style {
    match style {
        IconStyle::Filled => coursecraft_icons::Style::Filled,
        IconStyle::Outlined => coursecraft_icons::Style::Outlined,
        IconStyle::Round => coursecraft_icons::Style::Round,
        IconStyle::Sharp => coursecraft_icons::Style::Sharp,
    }
}

fn course_style(style: coursecraft_icons::Style) -> IconStyle {
    match style {
        coursecraft_icons::Style::Filled => IconStyle::Filled,
        coursecraft_icons::Style::Outlined => IconStyle::Outlined,
        coursecraft_icons::Style::Round => IconStyle::Round,
        coursecraft_icons::Style::Sharp => IconStyle::Sharp,
    }
}

fn lookup(cmd: &str, name: &str) -> Result<&'static coursecraft_icons::Icon> {
    coursecraft_icons::get(name)
        .ok_or_else(|| bad(cmd, format!("{name:?} is not in the icon library")))
}

pub(super) fn icon_insert(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "icon.insert";
    let sid: String = req(C, p, "slide")?;
    let name: String = req(C, p, "name")?;
    let style: IconStyle = opt(C, p, "style")?.unwrap_or_default();
    let fill: Color = opt(C, p, "fill")?.unwrap_or_else(coursecraft_course::icon_fill);
    let icon = lookup(C, &name)?;
    let Some((used, glyph)) = icon.glyph_or_fallback(library_style(style)) else {
        return Err(bad(C, format!("{name:?} has no drawable style")));
    };
    let frame = match p.get("frame") {
        Some(frame) if !frame.is_null() => frame.clone(),
        _ => {
            let size = s.course.slide_size;
            json!({
                "x": ((size.w as f32 - DEFAULT_SIZE) * 0.5).round().max(0.0),
                "y": ((size.h as f32 - DEFAULT_SIZE) * 0.5).round().max(0.0),
                "w": DEFAULT_SIZE,
                "h": DEFAULT_SIZE,
            })
        }
    };
    let mut params = json!({
        "slide": sid,
        "name": icon.label(),
        "kind": {
            "type": "icon",
            "name": icon.name,
            "style": course_style(used),
            "path": glyph.path,
            "even_odd": glyph.even_odd,
            "fill": fill,
        },
        "frame": frame,
    });
    for key in ["layer", "id"] {
        if let Some(value) = p.get(key).filter(|v| !v.is_null()) {
            params[key] = value.clone();
        }
    }
    let mut result = object_add(s, &params)?;
    if let Some(map) = result.as_object_mut() {
        map.insert("style".into(), json!(course_style(used)));
    }
    Ok(result)
}

/// `Some(None)` for an explicit `null`, `Some(Some(v))` for a value, `None` when absent.
fn nullable<T: serde::de::DeserializeOwned>(
    cmd: &str,
    p: &Json,
    key: &str,
) -> Result<Option<Option<T>>> {
    match p.get(key) {
        None => Ok(None),
        Some(Json::Null) => Ok(Some(None)),
        Some(_) => Ok(Some(opt(cmd, p, key)?)),
    }
}

pub(super) fn icon_set(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "icon.set";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let single = p.get("objects").is_none();
    let new_name: Option<String> = opt(C, p, "name")?;
    let new_style: Option<IconStyle> = opt(C, p, "style")?;
    let new_fill: Option<Color> = opt(C, p, "fill")?;
    let new_outline: Option<Option<Outline>> = nullable(C, p, "outline")?;
    let new_background: Option<Option<IconBackground>> = nullable(C, p, "background")?;
    if let Some(name) = &new_name {
        lookup(C, name)?;
    }
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            let ObjectKind::Icon {
                name,
                style,
                path,
                even_odd,
                fill,
                outline,
                background,
            } = &mut object.kind
            else {
                if single {
                    return Err(bad(C, format!("object {id:?} is not an icon")));
                }
                continue;
            };
            let mut object_changed = false;
            if new_name.is_some() || new_style.is_some() {
                let target_name = new_name.as_deref().unwrap_or(name.as_str()).to_owned();
                let target_style = new_style.unwrap_or(*style);
                let icon = lookup(C, &target_name)?;
                let glyph = match (icon.glyph(library_style(target_style)), new_style) {
                    (Some(glyph), _) => Some((target_style, glyph)),
                    // Asked for this style: the icon must have it.
                    (None, Some(_)) => {
                        return Err(bad(
                            C,
                            format!("{target_name:?} has no {} style", target_style.as_str()),
                        ));
                    }
                    // Kept the style while swapping the glyph: fall back.
                    (None, None) => icon
                        .glyph_or_fallback(library_style(target_style))
                        .map(|(st, g)| (course_style(st), g)),
                };
                let Some((used, glyph)) = glyph else {
                    return Err(bad(C, format!("{target_name:?} has no drawable style")));
                };
                if *name != target_name
                    || *style != used
                    || path != glyph.path
                    || *even_odd != glyph.even_odd
                {
                    *name = target_name;
                    *style = used;
                    *path = glyph.path.to_owned();
                    *even_odd = glyph.even_odd;
                    object_changed = true;
                }
            }
            if let Some(value) = &new_fill
                && fill != value
            {
                *fill = value.clone();
                object_changed = true;
            }
            if let Some(value) = &new_outline
                && outline != value
            {
                outline.clone_from(value);
                object_changed = true;
            }
            if let Some(value) = &new_background
                && background != value
            {
                background.clone_from(value);
                object_changed = true;
            }
            if object_changed {
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}

pub(super) fn icon_search(_s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "icon.search";
    let query: String = opt(C, p, "query")?.unwrap_or_default();
    let category: Option<String> = opt(C, p, "category")?;
    let limit: usize = opt::<usize>(C, p, "limit")?
        .unwrap_or(100)
        .clamp(1, MAX_SEARCH);
    if let Some(category) = &category
        && !coursecraft_icons::categories().contains(&category.as_str())
    {
        return Err(bad(C, format!("{category:?} is not an icon category")));
    }
    let hits = coursecraft_icons::search(&query, category.as_deref());
    let total = hits.len();
    let icons: Vec<Json> = hits
        .into_iter()
        .take(limit)
        .map(|icon| {
            json!({
                "name": icon.name,
                "categories": icon.categories().collect::<Vec<_>>(),
                "styles": icon.styles().map(course_style).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(json!({
        "total": total,
        "icons": icons,
        "categories": coursecraft_icons::categories(),
        "attribution": coursecraft_icons::ATTRIBUTION,
    }))
}

/// `button.set_icon`: put a library icon in a button, restyle it, or remove it.
/// `icon: null` removes it. A name is required when the button has no icon yet.
pub(super) fn button_set_icon(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "button.set_icon";
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let ids = object_or_objects_param(C, p)?;
    let single = p.get("objects").is_none();
    let remove = matches!(p.get("icon"), Some(Json::Null));
    let new_name: Option<String> = opt(C, p, "name")?;
    let new_style: Option<IconStyle> = opt(C, p, "style")?;
    let new_position: Option<ButtonIconPosition> = opt(C, p, "position")?;
    let new_color: Option<Option<Color>> = nullable(C, p, "color")?;
    if let Some(name) = &new_name {
        lookup(C, name)?;
    }
    if let Some(Some(color)) = &new_color
        && !color.is_valid()
    {
        return Err(bad(
            C,
            format!("color {:?} is not #RRGGBB or #RRGGBBAA", color.0),
        ));
    }
    let mut changed = 0;
    {
        let slide = slide_mut(s, &sid)?;
        for id in &ids {
            let object = find_object_mut(slide, id)?;
            let ObjectKind::Button { icon, .. } = &mut object.kind else {
                if single {
                    return Err(bad(C, format!("object {id:?} is not a button")));
                }
                continue;
            };
            if remove {
                if icon.take().is_some() {
                    changed += 1;
                }
                continue;
            }
            let mut object_changed = false;
            if icon.is_none() {
                let Some(name) = new_name.as_deref() else {
                    if single {
                        return Err(bad(C, "`name` is required to add an icon to a button"));
                    }
                    continue;
                };
                let style = new_style.unwrap_or_default();
                let Some((used, glyph)) = lookup(C, name)?.glyph_or_fallback(library_style(style))
                else {
                    return Err(bad(C, format!("{name:?} has no drawable style")));
                };
                *icon = Some(ButtonIcon {
                    name: name.to_owned(),
                    style: course_style(used),
                    path: glyph.path.to_owned(),
                    even_odd: glyph.even_odd,
                    position: ButtonIconPosition::default(),
                    color: None,
                });
                object_changed = true;
            }
            if let Some(current) = icon.as_mut() {
                if new_name.is_some() || new_style.is_some() {
                    let target_name = new_name.as_deref().unwrap_or(current.name.as_str());
                    let target_style = new_style.unwrap_or(current.style);
                    let found = lookup(C, target_name)?;
                    let glyph = match (found.glyph(library_style(target_style)), new_style) {
                        (Some(glyph), _) => Some((target_style, glyph)),
                        (None, Some(_)) => {
                            return Err(bad(
                                C,
                                format!("{target_name:?} has no {} style", target_style.as_str()),
                            ));
                        }
                        (None, None) => found
                            .glyph_or_fallback(library_style(target_style))
                            .map(|(st, g)| (course_style(st), g)),
                    };
                    let Some((used, glyph)) = glyph else {
                        return Err(bad(C, format!("{target_name:?} has no drawable style")));
                    };
                    if current.name != target_name
                        || current.style != used
                        || current.path != glyph.path
                        || current.even_odd != glyph.even_odd
                    {
                        current.name = target_name.to_owned();
                        current.style = used;
                        current.path = glyph.path.to_owned();
                        current.even_odd = glyph.even_odd;
                        object_changed = true;
                    }
                }
                if let Some(position) = new_position
                    && current.position != position
                {
                    current.position = position;
                    object_changed = true;
                }
                if let Some(color) = &new_color
                    && current.color != *color
                {
                    current.color.clone_from(color);
                    object_changed = true;
                }
            }
            if object_changed {
                changed += 1;
            }
        }
    }
    if changed == 0 {
        s.skip_undo = true;
    }
    keep_valid(s, was_valid)?;
    Ok(json!({ "changed": changed }))
}
