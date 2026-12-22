//! Web object iframes and the `RunJavaScript` host bridge (web player only).
//!
//! The iframe sits above the canvas exactly like a web video element: the
//! compositor lays it out from the last painted frame, and it is hidden during
//! transitions or when its object is not on screen.

use std::collections::{HashMap, HashSet};

use coursecraft_course::{Course, ObjectKind, Value, ValueKind};
use coursecraft_logic::{Input, Player};
use coursecraft_playback::overlay_clip::{
    CachedClipAction, CachedOverlayClip, OverlayClip, apply_element_overlay_style,
    browser_supports_clip_path_evenodd,
};
use coursecraft_render::{Hit, OverlayGeometry, SlideView, Visual};
use eframe::wasm_bindgen::closure::Closure;
use eframe::wasm_bindgen::{JsCast as _, JsValue};

struct WebFrame {
    element: web_sys::HtmlElement,
    source: String,
    sandbox: Option<&'static str>,
    allow: Option<&'static str>,
    is_pdf: bool,
    card: Option<VideoCard>,
    pdf_link: Option<web_sys::HtmlElement>,
    frame_clip: CachedOverlayClip,
    pdf_clip: CachedOverlayClip,
}

/// What a video embed shows instead of the iframe when the course is opened
/// from disk (`file:`), where no referrer exists and the video host refuses it.
#[derive(Clone, PartialEq, Eq)]
struct VideoCard {
    watch_url: String,
    thumbnail: Option<String>,
    notice: String,
    label: String,
}

fn video_card(course: &Course, src: &str) -> Option<VideoCard> {
    let on_disk = web_sys::window()
        .and_then(|window| window.location().protocol().ok())
        .is_some_and(|protocol| protocol == "file:");
    if !on_disk {
        return None;
    }
    let host = coursecraft_course::video_host(src)?;
    let watch_url = coursecraft_course::video_watch_url(src)?;
    let (label_key, thumbnail) = match host {
        coursecraft_course::VideoHost::YouTube => (
            "watchOnYouTube",
            coursecraft_course::youtube_embed_id(src)
                .map(|id| format!("https://img.youtube.com/vi/{id}/hqdefault.jpg")),
        ),
        coursecraft_course::VideoHost::Vimeo => ("watchOnVimeo", None),
    };
    Some(VideoCard {
        watch_url,
        thumbnail,
        notice: course.chrome_string("videoFileNotice").to_owned(),
        label: course.chrome_string(label_key).to_owned(),
    })
}

struct WebFrameSpec {
    key: (String, String),
    src: String,
    title: String,
    sandbox: Option<&'static str>,
    allow: Option<&'static str>,
    is_pdf: bool,
    card: Option<VideoCard>,
    behind_dialog: bool,
}

/// One iframe per visible web object on the current slide, keyed by `(slide_id, object_id)`.
#[derive(Default)]
pub struct WebObjects {
    frames: HashMap<(String, String), WebFrame>,
    laid_out: HashSet<(String, String)>,
    scratch_cutouts: Vec<[f32; 4]>,
}

impl WebObjects {
    /// Create an empty frame set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Remove every iframe, for example when the player ends.
    pub fn clear(&mut self) {
        for (_, frame) in self.frames.drain() {
            remove(&frame.element);
            if let Some(link) = frame.pdf_link {
                remove(&link);
            }
        }
        self.laid_out.clear();
    }

    /// Position the current slide's web frames, creating or removing elements as
    /// objects appear, change source, or leave the slide. When `hide_overlays`
    /// is true, existing frames are hidden and no new iframes are created.
    pub fn layout(
        &mut self,
        player: &Player<'_>,
        view: &SlideView,
        hide_overlays: bool,
        chrome_cutouts: &[[f32; 4]],
        pointer_blocked: bool,
    ) {
        // The start gate, drawer, and ended card draw over the page,
        // so every iframe hides while any of them is active.
        if hide_overlays
            || player.zoomed_object().is_some()
            || player.video_window_object().is_some()
        {
            for frame in self.frames.values_mut() {
                hide_frame(frame);
            }
            self.laid_out.clear();
            return;
        }
        let review = crate::review::has_embedded_review();
        let mut current: Vec<WebFrameSpec> = Vec::new();
        let dialog_open = player.dialog_layer_open();
        if let Some(slide) = player.current_slide() {
            for object in slide
                .objects
                .iter()
                .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
            {
                if let ObjectKind::Web {
                    source,
                    trusted,
                    single_file,
                } = &object.kind
                {
                    let title = if object.name.trim().is_empty() {
                        "Web object".to_owned()
                    } else {
                        object.name.clone()
                    };
                    let (src, sandbox, allow, is_pdf, card) =
                        web_frame_parts(player.course(), source, *trusted, *single_file, review);
                    let occ = view.slide_overlay_occlusion(&object.id);
                    let behind_dialog = (dialog_open
                        && crate::a11y_dialog::object_outside_dialog(player, &object.id))
                        || occ.is_some_and(|o| o.covered_by_dialog);
                    current.push(WebFrameSpec {
                        key: crate::web_object_key(&slide.id, &object.id),
                        src,
                        title,
                        sandbox,
                        allow,
                        is_pdf,
                        card,
                        behind_dialog,
                    });
                }
            }
        }

        let current_ids: HashSet<(String, String)> =
            current.iter().map(|spec| spec.key.clone()).collect();
        let gone: Vec<(String, String)> = self
            .frames
            .keys()
            .filter(|key| !current_ids.contains(*key))
            .cloned()
            .collect();
        for key in gone {
            if let Some(frame) = self.frames.remove(&key) {
                remove(&frame.element);
                if let Some(link) = frame.pdf_link {
                    remove(&link);
                }
            }
        }
        for key in self
            .laid_out
            .difference(&current_ids)
            .cloned()
            .collect::<Vec<_>>()
        {
            self.laid_out.remove(&key);
        }

        let transform = if player.lightbox_open() {
            view.lightbox_transform()
        } else {
            view.last_transform()
        };
        let items = view.last_items();
        let transitioning = view.transition_active();
        for WebFrameSpec {
            key,
            src,
            title,
            sandbox,
            allow,
            is_pdf,
            card,
            behind_dialog,
        } in current
        {
            let needs_frame = self.frames.get(&key).is_none_or(|frame| {
                frame.source != src
                    || frame.sandbox != sandbox
                    || frame.allow != allow
                    || frame.is_pdf != is_pdf
                    || frame.card != card
            });
            if needs_frame {
                if let Some(old) = self.frames.remove(&key) {
                    remove(&old.element);
                    if let Some(link) = old.pdf_link {
                        remove(&link);
                    }
                }
                if behind_dialog {
                    continue;
                }
                if let Some(frame) = create_frame(
                    &src,
                    &title,
                    sandbox,
                    allow,
                    is_pdf,
                    card,
                    review.then(|| player.course().chrome_string("reviewOffline")),
                ) {
                    self.frames.insert(key.clone(), frame);
                } else {
                    continue;
                }
            } else if behind_dialog {
                if let Some(frame) = self.frames.get_mut(&key) {
                    hide_frame(frame);
                    set_inert_hidden(&frame.element, true);
                    if let Some(link) = frame.pdf_link.as_ref() {
                        set_inert_hidden(link, true);
                    }
                }
                continue;
            }
            let Some(frame) = self.frames.get_mut(&key) else {
                continue;
            };
            set_inert_hidden(&frame.element, false);
            if let Some(link) = frame.pdf_link.as_ref() {
                set_inert_hidden(link, false);
            }
            let (_, ref object_id) = key;
            let geom = transform.filter(|_| !transitioning).and_then(|t| {
                items.iter().find_map(|item| match &item.hit {
                    Hit::Object(object) if object == object_id => match item.visual {
                        Visual::Web { .. } => coursecraft_render::overlay_screen_geometry(&t, item),
                        _ => None,
                    },
                    _ => None,
                })
            });
            self.scratch_cutouts.clear();
            self.scratch_cutouts.extend_from_slice(chrome_cutouts);
            if let Some(occ) = view.slide_overlay_occlusion(object_id) {
                self.scratch_cutouts.extend(
                    occ.cutouts
                        .iter()
                        .filter(|r| r.is_finite() && r.is_positive())
                        .map(|r| [r.min.x, r.min.y, r.width(), r.height()]),
                );
            }
            layout_frame_clipped(frame, geom, &self.scratch_cutouts);
            set_frame_pointer_blocked(frame, pointer_blocked);
            self.laid_out.insert(key);
        }
    }
}

impl Drop for WebObjects {
    fn drop(&mut self) {
        self.clear();
    }
}

/// The frame parts for one web object: its URL, sandbox, allow and PDF
/// flags, plus the disk-mode video card (never in a review copy, where
/// the review frame parts replace the first four instead).
fn web_frame_parts(
    course: &Course,
    source: &coursecraft_course::WebSource,
    trusted: bool,
    single_file: bool,
    review: bool,
) -> (
    String,
    Option<&'static str>,
    Option<&'static str>,
    bool,
    Option<VideoCard>,
) {
    let src = crate::web_object_url(source);
    let sandbox = crate::web_object_sandbox(source, trusted, single_file);
    let allow = crate::web_object_allow(source);
    let is_pdf = crate::web_object_is_pdf(source);
    let card = if review {
        None
    } else {
        video_card(course, &src)
    };
    let (src, sandbox, allow, is_pdf) = if review {
        review_frame_parts(source, src, is_pdf, single_file)
    } else {
        (src, sandbox, allow, is_pdf)
    };
    (src, sandbox, allow, is_pdf, card)
}

/// A review copy's frame parts for one web object: remote URLs stay empty
/// (offline), a PDF resolves to its blob URL with no sandbox when it is the
/// folder's only file, and folder pages keep their mounted content apart
/// from the script-only sandbox.
fn review_frame_parts(
    source: &coursecraft_course::WebSource,
    src: String,
    is_pdf: bool,
    single_file: bool,
) -> (String, Option<&'static str>, Option<&'static str>, bool) {
    let src = match source {
        coursecraft_course::WebSource::Url { .. } => String::new(),
        _ if is_pdf => crate::review::local_url(&src).unwrap_or_default(),
        _ => src,
    };
    let pdf = is_pdf && src.starts_with("blob:");
    (
        src,
        crate::review_web_object_sandbox(source, single_file),
        None,
        pdf,
    )
}

/// While a review pin is being placed the frame stays painted but must let
/// the click through to the canvas.
fn set_frame_pointer_blocked(frame: &WebFrame, blocked: bool) {
    let style = frame.element.style();
    if blocked {
        let _ = style.set_property("pointer-events", "none");
    } else {
        let _ = style.remove_property("pointer-events");
    }
    if let Some(link) = frame.pdf_link.as_ref() {
        let link_style = link.style();
        if blocked {
            let _ = link_style.set_property("pointer-events", "none");
        } else {
            let _ = link_style.remove_property("pointer-events");
        }
    }
}

fn create_frame(
    src: &str,
    title: &str,
    sandbox: Option<&'static str>,
    allow: Option<&'static str>,
    is_pdf: bool,
    card: Option<VideoCard>,
    offline: Option<&str>,
) -> Option<WebFrame> {
    let document = web_sys::window()?.document()?;
    if let Some(video) = card {
        let element = create_video_card(&document, &video, src, title)?;
        return Some(WebFrame {
            element,
            source: src.to_owned(),
            sandbox,
            allow,
            is_pdf,
            card: Some(video),
            pdf_link: None,
            frame_clip: CachedOverlayClip::default(),
            pdf_clip: CachedOverlayClip::default(),
        });
    }
    let element = document
        .create_element("iframe")
        .ok()?
        .dyn_into::<web_sys::HtmlElement>()
        .ok()?;
    let style = element.style();
    let _ = style.set_property("position", "absolute");
    let _ = style.set_property("z-index", "10");
    let _ = style.set_property("display", "none");
    let _ = style.set_property("border", "0");
    let _ = style.set_property("background", "#FFFFFF");
    if let Some(label) = offline.filter(|_| !is_pdf) {
        crate::review::mount_frame(&element, src, label)?;
    } else {
        let _ = element.set_attribute("src", src);
    }
    if let Some(sandbox_value) = sandbox {
        let _ = element.set_attribute("sandbox", sandbox_value);
    }
    if let Some(allow_value) = allow {
        let _ = element.set_attribute("allow", allow_value);
        let _ = element.set_attribute("allowfullscreen", "");
    }
    let _ = element.set_attribute(
        "referrerpolicy",
        coursecraft_course::embed_referrer_policy(src),
    );
    let _ = element.set_attribute("loading", "lazy");
    let _ = element.set_attribute("title", title);
    document.body()?.append_child(&element).ok()?;
    let pdf_link = if is_pdf {
        create_pdf_link(&document, src)
    } else {
        None
    };
    Some(WebFrame {
        element,
        source: src.to_owned(),
        sandbox,
        allow,
        is_pdf,
        card: None,
        pdf_link,
        frame_clip: CachedOverlayClip::default(),
        pdf_clip: CachedOverlayClip::default(),
    })
}

/// The disk-mode stand-in for a video embed: thumbnail, a short line and a
/// link to the normal watch page.
fn create_video_card(
    document: &web_sys::Document,
    card: &VideoCard,
    src: &str,
    title: &str,
) -> Option<web_sys::HtmlElement> {
    let make = |tag: &str| {
        document
            .create_element(tag)
            .ok()
            .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    };
    let element = make("div")?;
    let style = element.style();
    let _ = style.set_property("position", "absolute");
    let _ = style.set_property("z-index", "10");
    let _ = style.set_property("display", "none");
    let _ = style.set_property("box-sizing", "border-box");
    let _ = style.set_property("overflow", "hidden");
    let _ = style.set_property("background", "#111111");
    if let Some(thumb) = &card.thumbnail {
        let _ = style.set_property("background-image", &format!("url('{thumb}')"));
        let _ = style.set_property("background-size", "cover");
        let _ = style.set_property("background-position", "center");
    }
    let _ = element.set_attribute("role", "group");
    let _ = element.set_attribute("aria-label", title);
    let _ = element.set_attribute("data-video-source", src);
    let overlay = make("div")?;
    let overlay_style = overlay.style();
    let _ = overlay_style.set_property("position", "absolute");
    let _ = overlay_style.set_property("inset", "0");
    let _ = overlay_style.set_property("display", "flex");
    let _ = overlay_style.set_property("flex-direction", "column");
    let _ = overlay_style.set_property("align-items", "center");
    let _ = overlay_style.set_property("justify-content", "center");
    let _ = overlay_style.set_property("gap", "12px");
    let _ = overlay_style.set_property("padding", "16px");
    let _ = overlay_style.set_property("text-align", "center");
    let _ = overlay_style.set_property("background", "rgba(0, 0, 0, 0.62)");
    let _ = overlay_style.set_property("color", "#FFFFFF");
    let _ = overlay_style.set_property("font", "14px/1.4 system-ui, sans-serif");
    let notice = make("div")?;
    notice.set_text_content(Some(&card.notice));
    let link = make("a")?;
    let _ = link.set_attribute("href", &card.watch_url);
    let _ = link.set_attribute("target", "_blank");
    let _ = link.set_attribute("rel", "noopener noreferrer");
    link.set_text_content(Some(&card.label));
    let link_style = link.style();
    let _ = link_style.set_property("padding", "8px 16px");
    let _ = link_style.set_property("border-radius", "6px");
    let _ = link_style.set_property("background", "#FFFFFF");
    let _ = link_style.set_property("color", "#1a56db");
    let _ = link_style.set_property("font-weight", "600");
    let _ = link_style.set_property("text-decoration", "none");
    overlay.append_child(&notice).ok()?;
    overlay.append_child(&link).ok()?;
    element.append_child(&overlay).ok()?;
    document.body()?.append_child(&element).ok()?;
    Some(element)
}

fn create_pdf_link(document: &web_sys::Document, src: &str) -> Option<web_sys::HtmlElement> {
    let link = document
        .create_element("a")
        .ok()?
        .dyn_into::<web_sys::HtmlElement>()
        .ok()?;
    let _ = link.set_attribute("href", src);
    let _ = link.set_attribute("target", "_blank");
    let _ = link.set_attribute("rel", "noopener noreferrer");
    link.set_text_content(Some("Open PDF"));
    let style = link.style();
    let _ = style.set_property("position", "absolute");
    let _ = style.set_property("z-index", "10");
    let _ = style.set_property("display", "none");
    let _ = style.set_property("font", "12px/1.4 system-ui, sans-serif");
    let _ = style.set_property("padding", "2px 8px");
    let _ = style.set_property("border-radius", "4px");
    let _ = style.set_property("background", "rgba(255, 255, 255, 0.92)");
    let _ = style.set_property("color", "#1a56db");
    let _ = style.set_property("text-decoration", "underline");
    document.body()?.append_child(&link).ok()?;
    Some(link)
}

fn hide_frame(frame: &mut WebFrame) {
    frame.frame_clip.reset();
    frame.pdf_clip.reset();
    let style = frame.element.style();
    let _ = style.set_property("display", "none");
    let _ = style.remove_property("clip-path");
    let _ = style.remove_property("-webkit-clip-path");
    let _ = style.remove_property("transform");
    let _ = style.remove_property("transform-origin");
    let _ = style.remove_property("opacity");
    if let Some(link) = &frame.pdf_link {
        let link_style = link.style();
        let _ = link_style.set_property("display", "none");
        let _ = link_style.remove_property("clip-path");
        let _ = link_style.remove_property("-webkit-clip-path");
    }
}

fn layout_frame_clipped(
    frame: &mut WebFrame,
    geom: Option<OverlayGeometry>,
    chrome_cutouts: &[[f32; 4]],
) {
    let Some(geom) = geom else {
        hide_frame(frame);
        return;
    };
    let visible_clip = Some(geom.visible_clip);
    let supports_clip = browser_supports_clip_path_evenodd();
    let style = frame.element.style();
    if let CachedClipAction::Apply(clip) = frame.frame_clip.evaluate_transformed(
        geom.rect,
        geom.transform,
        geom.local_clip,
        geom.opacity,
        visible_clip,
        chrome_cutouts,
        supports_clip,
    ) {
        apply_element_overlay_style(&style, geom.rect, geom.transform, geom.opacity, &clip);
    }
    let frame_hidden = frame.frame_clip.is_hidden();

    if let Some(link) = &frame.pdf_link {
        let link_style = link.style();
        if frame_hidden {
            frame.pdf_clip.reset();
            let _ = link_style.set_property("display", "none");
            let _ = link_style.remove_property("clip-path");
            let _ = link_style.remove_property("-webkit-clip-path");
            return;
        }
        #[allow(clippy::cast_possible_truncation)]
        let viewport_height = web_sys::window()
            .and_then(|window| window.inner_height().ok())
            .and_then(|height| height.as_f64())
            .map(|height| height as f32);
        let (left, top) = crate::web_object_pdf_link_pos(geom.screen_bounds(), viewport_height);
        let _ = link_style.set_property("left", &format!("{left}px"));
        let _ = link_style.set_property("top", &format!("{top}px"));
        if chrome_cutouts.is_empty() {
            let _ = link_style.set_property("display", "inline-block");
            if frame.pdf_clip.take_clip_path() {
                let _ = link_style.remove_property("clip-path");
                let _ = link_style.remove_property("-webkit-clip-path");
            }
        } else {
            let temporarily_shown = frame.pdf_clip.needs_show_to_measure();
            if temporarily_shown {
                let _ = link_style.set_property("display", "inline-block");
            }
            let dom_rect = link.get_bounding_client_rect();
            let link_rect = [
                dom_rect.left() as f32,
                dom_rect.top() as f32,
                dom_rect.width() as f32,
                dom_rect.height() as f32,
            ];
            match frame
                .pdf_clip
                .evaluate(link_rect, visible_clip, chrome_cutouts, supports_clip)
            {
                CachedClipAction::UnchangedVisible => {}
                CachedClipAction::UnchangedHidden => {
                    if temporarily_shown {
                        let _ = link_style.set_property("display", "none");
                    }
                }
                CachedClipAction::Apply(clip) => match clip {
                    OverlayClip::Hidden => {
                        let _ = link_style.set_property("display", "none");
                        let _ = link_style.remove_property("clip-path");
                        let _ = link_style.remove_property("-webkit-clip-path");
                    }
                    OverlayClip::Full => {
                        let _ = link_style.set_property("display", "inline-block");
                        let _ = link_style.remove_property("clip-path");
                        let _ = link_style.remove_property("-webkit-clip-path");
                    }
                    OverlayClip::Cutout(path) => {
                        let _ = link_style.set_property("display", "inline-block");
                        let _ = link_style.set_property("clip-path", &path);
                        let _ = link_style.set_property("-webkit-clip-path", &path);
                    }
                },
            }
        }
    }
}

fn remove(element: &web_sys::HtmlElement) {
    if let Some(parent) = element.parent_node() {
        let _ = parent.remove_child(element);
    }
}

fn set_inert_hidden(element: &web_sys::HtmlElement, hidden: bool) {
    if hidden {
        let _ = element.set_attribute("inert", "");
        let _ = element.set_attribute("aria-hidden", "true");
    } else {
        let _ = element.remove_attribute("inert");
        let _ = element.remove_attribute("aria-hidden");
    }
}

fn to_js(value: &Value) -> JsValue {
    match value {
        Value::Bool(value) => JsValue::from_bool(*value),
        Value::Number(value) => JsValue::from_f64(*value),
        Value::Text(value) => JsValue::from_str(value),
    }
}

fn set_helper(
    helper: &js_sys::Object,
    name: &str,
    function: &Closure<dyn FnMut(JsValue) -> JsValue>,
    revokers: &mut Vec<js_sys::Function>,
) {
    install_guarded(helper, name, function.as_ref(), revokers);
}

fn set_helper2(
    helper: &js_sys::Object,
    name: &str,
    function: &Closure<dyn FnMut(JsValue, JsValue) -> JsValue>,
    revokers: &mut Vec<js_sys::Function>,
) {
    install_guarded(helper, name, function.as_ref(), revokers);
}

/// Put `function` on `helper` behind a guard and keep the guard's switch-off.
fn install_guarded(
    helper: &js_sys::Object,
    name: &str,
    function: &JsValue,
    revokers: &mut Vec<js_sys::Function>,
) {
    let make = js_sys::Function::new_with_args(
        "f",
        "let live = f; return [function () { return live ? live.apply(null, arguments) : undefined; }, function () { live = null; }];",
    );
    let Ok(pair) = make.call1(&JsValue::NULL, function) else {
        let _ = js_sys::Reflect::set(helper, &JsValue::from_str(name), function);
        return;
    };
    let pair = js_sys::Array::from(&pair);
    let _ = js_sys::Reflect::set(helper, &JsValue::from_str(name), &pair.get(0));
    if let Ok(revoke) = pair.get(1).dyn_into::<js_sys::Function>() {
        revokers.push(revoke);
    }
}

/// Run author JavaScript with the `CourseCraft` helper and return the variable
/// writes and jumps it made.
///
/// Exceptions are logged and swallowed. Wrong-typed `setVar` calls are logged
/// and ignored. The caller feeds the returned inputs back into the player.
#[must_use]
pub fn run_javascript(player: &Player<'_>, code: &str) -> Vec<Input> {
    let state = std::rc::Rc::new(std::cell::RefCell::new(
        crate::js_bridge::JsHostState::from_player(player),
    ));
    let helper = js_sys::Object::new();
    // Each helper function is a guard around a Rust closure. When the code has
    // run, the guards are switched off, so a call made later (`setTimeout`, a
    // promise) does nothing instead of throwing a dropped-closure error.
    let mut revokers: Vec<js_sys::Function> = Vec::new();

    let state_get = std::rc::Rc::clone(&state);
    let get_var = Closure::<dyn FnMut(JsValue) -> JsValue>::new(move |name: JsValue| {
        let Some(name) = name.as_string() else {
            return JsValue::UNDEFINED;
        };
        state_get
            .borrow()
            .get_var(&name)
            .map_or(JsValue::UNDEFINED, to_js)
    });
    set_helper(&helper, "getVar", &get_var, &mut revokers);

    let state_set = std::rc::Rc::clone(&state);
    let set_var = Closure::<dyn FnMut(JsValue, JsValue) -> JsValue>::new(
        move |name: JsValue, value: JsValue| {
            let Ok(mut host) = state_set.try_borrow_mut() else {
                return JsValue::UNDEFINED;
            };
            let Some(name) = name.as_string() else {
                host.set_var_invalid_name();
                return JsValue::UNDEFINED;
            };
            let Some(kind) = host.var_kind(&name) else {
                host.set_var_unknown(&name);
                return JsValue::UNDEFINED;
            };
            let converted = match kind {
                ValueKind::Bool => value.as_bool().map(Value::Bool),
                ValueKind::Number => value
                    .as_f64()
                    .filter(|number| number.is_finite())
                    .map(Value::Number),
                ValueKind::Text => value.as_string().map(Value::Text),
            };
            if let Some(converted) = converted {
                host.set_var(&name, converted);
            } else {
                host.set_var_invalid_value(&name);
            }
            JsValue::UNDEFINED
        },
    );
    set_helper2(&helper, "setVar", &set_var, &mut revokers);

    let state_jump = std::rc::Rc::clone(&state);
    let jump = Closure::<dyn FnMut(JsValue) -> JsValue>::new(move |slide: JsValue| {
        if let Ok(mut host) = state_jump.try_borrow_mut() {
            if let Some(slide) = slide.as_string() {
                host.jump(slide);
            } else {
                host.jump_invalid_slide();
            }
        }
        JsValue::UNDEFINED
    });
    set_helper(&helper, "jump", &jump, &mut revokers);

    // Build the function through `Reflect::construct` so a syntax error comes
    // back as an `Err` instead of throwing through the player.
    match compile(code) {
        Ok(function) => {
            if let Err(error) = function.call1(&JsValue::NULL, &helper) {
                warn(&format!("JavaScript failed: {error:?}"));
            }
        }
        Err(error) => warn(&format!("JavaScript has an error: {error:?}")),
    }

    for revoke in &revokers {
        let _ = revoke.call0(&JsValue::NULL);
    }
    drop(get_var);
    drop(set_var);
    drop(jump);
    let (inputs, warnings) = match std::rc::Rc::try_unwrap(state) {
        Ok(cell) => cell.into_inner().into_results(),
        Err(shared) => shared.borrow().clone().into_results(),
    };
    for warning in warnings {
        warn(&warning);
    }
    inputs
}

fn compile(code: &str) -> Result<js_sys::Function, JsValue> {
    let constructor = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("Function"))?
        .dyn_into::<js_sys::Function>()?;
    let args = js_sys::Array::of2(&JsValue::from_str("CourseCraft"), &JsValue::from_str(code));
    js_sys::Reflect::construct(&constructor, &args)?.dyn_into::<js_sys::Function>()
}

fn warn(message: &str) {
    web_sys::console::warn_1(&JsValue::from_str(message));
}
