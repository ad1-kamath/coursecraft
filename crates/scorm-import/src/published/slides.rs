//! Slides and layers of a published package: the title, size check, transition, background and
//! layers of one slide. Objects, triggers and the question come from the hooks of
//! [`super::objects`], [`super::triggers`] and [`super::questions`].

use coursecraft_course::MAX_GRADIENT_STOPS;
use serde_json::{Map, Value, json};

use super::course::{Build, plain_title, size_of};
use super::limits::MAX_LAYERS_PER_SLIDE;
use super::{objects, questions, timeline, triggers};

/// Longest timeline kept, in milliseconds (the course limit).
const MAX_DURATION_MS: f64 = coursecraft_course::MAX_TIMELINE_DURATION_MS as f64;
/// A slide or layer timeline with no usable length.
const DEFAULT_DURATION_MS: u32 = 5_000;
/// A transition with no usable length.
const DEFAULT_TRANSITION_MS: u32 = 500;
/// Most distinct unknown transition names named in the report.
const MAX_UNKNOWN_TRANSITIONS: usize = 10;
/// Longest unknown transition name quoted in the report, in characters.
const MAX_NAME_CHARS: usize = 40;

impl<'a> Build<'a, '_> {
    /// The course slide for the slide record `record` of `scene`. `None` when the record was
    /// not planned (no id, a repeated id, or past the slide limit).
    pub(crate) fn slide(&mut self, scene: &Value, record: &Value) -> Option<Value> {
        let id = record.get("id")?.as_str()?;
        let course_id = self.slide_ids.get(id)?.clone();
        self.built += 1;
        self.begin_slide(self.built);
        let file = self.slide_file(record);
        let title = [Some(record), file]
            .into_iter()
            .flatten()
            .filter_map(|v| v.get("title").and_then(Value::as_str))
            .map(plain_title)
            .find(|t| !t.is_empty())
            .unwrap_or_else(|| format!("Slide {}", self.built));
        let mut slide = Map::new();
        slide.insert("id".into(), json!(course_id));
        slide.insert("title".into(), json!(title));
        if let Some(size) = size_of(record).or_else(|| file.and_then(size_of))
            && size != self.size
        {
            self.size_mismatches += 1;
        }
        if let Some(t) = self.transition(record) {
            slide.insert("transition".into(), t);
        }
        match file {
            Some(file) => self.fill(&mut slide, scene, record, file),
            None => self.slide_note(
                "The slide file was missing or could not be read, so the slide is empty."
                    .to_owned(),
            ),
        }
        self.end_slide();
        Some(Value::Object(slide))
    }

    /// The decoded slide file of `record`: by its id, else by the file name in `html5url`.
    fn slide_file(&self, record: &Value) -> Option<&'a Value> {
        let slides = &self.published.slides;
        let by_id = record
            .get("id")
            .and_then(Value::as_str)
            .and_then(|id| slides.get(id));
        by_id.or_else(|| {
            let url = record.get("html5url")?.as_str()?;
            let stem = url.rsplit('/').next()?.strip_suffix(".js")?;
            slides.get(stem)
        })
    }

    /// Layers, objects, triggers, background and question of a slide from its file.
    fn fill(
        &mut self,
        slide: &mut Map<String, Value>,
        _scene: &Value,
        record: &Value,
        file: &Value,
    ) {
        let all = file
            .get("slideLayers")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let layers: Vec<&Value> = all.iter().filter(|l| l.is_object()).collect();
        self.at
            .left_out("layers that could not be read", all.len() - layers.len());
        let base_at = layers
            .iter()
            .position(|l| l.get("isBaseLayer").and_then(Value::as_bool) == Some(true))
            .unwrap_or(0);
        let base = layers.get(base_at).copied();
        // Layer ids first, so objects and triggers can refer to any layer.
        let mut others: Vec<(&Value, String, usize)> = Vec::new();
        for (i, layer) in layers.iter().enumerate() {
            if i == base_at {
                continue;
            }
            if others.len() >= MAX_LAYERS_PER_SLIDE {
                self.at.left_out(
                    "layers past the limit of 500 per slide",
                    layers.len() - 1 - others.len(),
                );
                break;
            }
            let n = others.len() + 1;
            let id = self.at.claim(
                layer.get("id").and_then(Value::as_str),
                &format!("layer-{n}"),
            );
            others.push((layer, id, n));
        }
        slide.insert("duration_ms".into(), json!(duration(base)));
        self.at.trigger_shown = timeline::trigger_shown(file);
        let mut objects = base.map_or_else(Vec::new, |l| objects::layer_objects(self, l));
        let base_groups = std::mem::take(&mut self.at.group_records);
        let mut built: Vec<(Map<String, Value>, Vec<Value>)> = Vec::new();
        let mut layer_groups: Vec<Vec<Value>> = Vec::new();
        for (layer, id, n) in &others {
            let objects = objects::layer_objects(self, layer);
            built.push((layer_json(layer, id, *n), objects));
            layer_groups.push(std::mem::take(&mut self.at.group_records));
        }
        // Triggers, once every object, group and layer of the slide is known.
        let mut outs = vec![triggers::LayerOut {
            id: None,
            objects: &objects,
            groups: &base_groups,
        }];
        for (((_, objs), (_, id, _)), groups) in built.iter().zip(&others).zip(&layer_groups) {
            outs.push(triggers::LayerOut {
                id: Some(id),
                objects: objs,
                groups,
            });
        }
        triggers::prepare(&mut self.at, &outs);
        let sources: Vec<(&Value, String)> =
            others.iter().map(|(l, id, _)| (*l, id.clone())).collect();
        let (base_triggers, layer_triggers) = triggers::build(self, file, base, &sources);
        triggers::finish(self, &mut objects, &mut built);
        let mut out_layers = Vec::new();
        for (((mut layer, objects), triggers), groups) in
            built.into_iter().zip(layer_triggers).zip(layer_groups)
        {
            put_list(&mut layer, "objects", objects);
            put_list(&mut layer, "groups", groups);
            put_list(&mut layer, "triggers", triggers);
            out_layers.push(Value::Object(layer));
        }
        put_list(slide, "objects", objects);
        put_list(slide, "groups", base_groups);
        put_list(slide, "layers", out_layers);
        put_list(slide, "triggers", base_triggers);
        self.background(slide, file.get("background"));
        if let Some(q) = questions::slide_question(self, record, file) {
            slide.insert("question".into(), q);
        }
    }

    /// `transition` and `transDuration` of a slide record. Names CourseCraft has no effect for
    /// are counted for one course note.
    fn transition(&mut self, record: &Value) -> Option<Value> {
        let name = record.get("transition")?.as_str()?.trim();
        let key: String = name
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .take(64)
            .collect();
        let effect = match key.as_str() {
            "" | "appear" | "none" => return None,
            "fade" => "fade",
            "fadethroughblack" | "fadeblack" => "fade_black",
            "push" => "push",
            "cover" => "cover",
            "uncover" => "uncover",
            "reveal" => "reveal",
            "wipe" => "wipe",
            "split" => "split",
            "zoom" | "zoomin" => "zoom",
            "dissolve" => "dissolve",
            "clock" => "clock",
            "randombars" => "random_bars",
            "blinds" => "blinds",
            "checkerboard" | "checker" => "checker",
            "circle" | "shape" => "shape",
            _ => {
                self.unknown_transition_slides += 1;
                let shown: String = name.chars().take(MAX_NAME_CHARS).collect();
                let known = self.unknown_transitions.contains_key(&shown);
                if known || self.unknown_transitions.len() < MAX_UNKNOWN_TRANSITIONS {
                    *self.unknown_transitions.entry(shown).or_default() += 1;
                }
                return None;
            }
        };
        let ms = record
            .get("transDuration")
            .and_then(Value::as_f64)
            .filter(|d| d.is_finite() && *d >= 1.0)
            .map_or(DEFAULT_TRANSITION_MS, |d| d.round().min(60_000.0) as u32);
        Some(json!({ "type": effect, "duration_ms": ms }))
    }

    /// The slide's `background`: a picture, one colour, or a gradient over its first colour.
    fn background(&mut self, slide: &mut Map<String, Value>, background: Option<&Value>) {
        let Some(bg) = background.filter(|b| b.is_object()) else {
            return;
        };
        let picture = bg.get("imagedata").filter(|i| i.is_object());
        if bg.get("type").and_then(Value::as_str) == Some("swf") || picture.is_some() {
            let src = picture
                .and_then(|i| i.get("assetId"))
                .and_then(|id| self.keep_asset(id));
            match src {
                Some(src) => {
                    slide.insert(
                        "background_fill".into(),
                        json!({ "type": "picture", "src": src }),
                    );
                }
                None => self.slide_note(
                    "The background picture was not found in the package, so it was left out."
                        .to_owned(),
                ),
            }
            return;
        }
        let Some(fill) = bg.get("fill") else { return };
        let stops: Vec<(String, f64)> = fill
            .get("colors")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(MAX_GRADIENT_STOPS)
            .filter_map(color_stop)
            .collect();
        let Some((first, _)) = stops.first() else {
            self.at
                .left_out("background colours that could not be read", 1);
            return;
        };
        slide.insert("background".into(), json!(first));
        if stops.len() < 2 || stops.iter().all(|(c, _)| c == first) {
            return;
        }
        let top = stops.iter().map(|(_, p)| *p).fold(0.0_f64, f64::max);
        let scale = if top <= 1.0 {
            1.0
        } else if top <= 100.0 {
            100.0
        } else {
            255.0
        };
        let stops: Vec<Value> = stops
            .iter()
            .map(|(c, p)| json!({ "color": c, "position": (p / scale).clamp(0.0, 1.0) }))
            .collect();
        let gradient = if fill.get("type").and_then(Value::as_str) == Some("radial") {
            json!({ "type": "radial", "center": [0.5, 0.5], "stops": stops })
        } else {
            let angle = fill
                .get("rotation")
                .and_then(Value::as_f64)
                .filter(|a| a.is_finite())
                .map_or(0.0, |a| a.rem_euclid(360.0));
            json!({ "type": "linear", "angle": angle, "stops": stops })
        };
        slide.insert("background_fill".into(), gradient);
    }
}

/// A non-base layer's props: "Layer n", its timeline length, modal, pause and revisit.
fn layer_json(layer: &Value, id: &str, n: usize) -> Map<String, Value> {
    let flag = |k: &str| layer.get(k).and_then(Value::as_bool);
    let mut m = Map::new();
    m.insert("id".into(), json!(id));
    m.insert("name".into(), json!(format!("Layer {n}")));
    m.insert("duration_ms".into(), json!(duration(Some(layer))));
    m.insert(
        "pause_base_timeline".into(),
        json!(flag("pauseParent").unwrap_or(false)),
    );
    m.insert(
        "prevent_base_clicks".into(),
        json!(flag("modal").unwrap_or(false)),
    );
    match flag("resume") {
        Some(true) => {
            m.insert("revisit".into(), json!("resume"));
        }
        Some(false) => {
            m.insert("revisit".into(), json!("reset"));
        }
        None => {}
    }
    m
}

/// `timeline.duration` of a layer, within the course limit.
fn duration(layer: Option<&Value>) -> u32 {
    layer
        .and_then(|l| l.get("timeline"))
        .and_then(|t| t.get("duration"))
        .and_then(Value::as_f64)
        .filter(|d| d.is_finite() && *d >= 1.0)
        .map_or(DEFAULT_DURATION_MS, |d| {
            d.round().min(MAX_DURATION_MS) as u32
        })
}

/// A colour stop `{rgb: "0xRRGGBB", alpha: percent, stop}` as `(#RRGGBB[AA], stop)`.
fn color_stop(v: &Value) -> Option<(String, f64)> {
    let rgb = v.get("rgb")?.as_str()?.trim();
    let hex = rgb
        .strip_prefix("0x")
        .or_else(|| rgb.strip_prefix("0X"))
        .or_else(|| rgb.strip_prefix('#'))
        .unwrap_or(rgb);
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let mut color = format!("#{}", hex.to_ascii_uppercase());
    let alpha = v
        .get("alpha")
        .and_then(Value::as_f64)
        .filter(|a| a.is_finite())
        .map_or(100.0, |a| a.clamp(0.0, 100.0));
    if alpha < 100.0 {
        color.push_str(&format!("{:02X}", (alpha / 100.0 * 255.0).round() as u8));
    }
    let stop = v
        .get("stop")
        .and_then(Value::as_f64)
        .filter(|s| s.is_finite())
        .map_or(0.0, |s| s.max(0.0));
    Some((color, stop))
}

/// Put `list` under `key` when it is not empty.
fn put_list(m: &mut Map<String, Value>, key: &str, list: Vec<Value>) {
    if !list.is_empty() {
        m.insert(key.into(), Value::Array(list));
    }
}
