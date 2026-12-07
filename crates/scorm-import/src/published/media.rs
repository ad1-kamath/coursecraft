//! Media of a published package: video and audio objects, their captions (kept as WebVTT) and
//! SVG pictures (`jssvg` assets and shapes written out as SVG).

use serde_json::{Map, Value, json};

use super::course::Build;

/// Longest captions document kept, in bytes.
const MAX_CAPTIONS_BYTES: usize = 4 * 1024 * 1024;

impl Build<'_, '_> {
    /// Keep `svg` as an `.svg` media file named after `name` (a package-like path ending in
    /// `.svg`) and give its `src`. The same name always gives the same file.
    pub(crate) fn keep_svg(&mut self, name: &str, svg: &str) -> Option<String> {
        self.cx.keep_owned("svg", name, svg.as_bytes().to_vec())
    }

    /// Charge `bytes` of SVG work (written or sanitized) against the import's budget
    /// ([`super::shapes::MAX_SVG_WORK`]). `false` once the budget is spent; the first refusal
    /// gives one course note.
    pub(crate) fn charge_svg(&mut self, bytes: usize) -> bool {
        if self.shape_cache.work >= super::shapes::MAX_SVG_WORK {
            if !self.shape_cache.over_noted {
                self.shape_cache.over_noted = true;
                self.note(
                    "The vector shapes and SVG pictures reached the import limit, so the rest were left out."
                        .to_owned(),
                );
            }
            return false;
        }
        self.shape_cache.work = self.shape_cache.work.saturating_add(bytes);
        true
    }

    /// The `src` of the SVG asset `asset_id` (`jsType: "jssvg"`): its decoded document, kept as
    /// `<file stem>.svg` next to the data file that held it.
    pub(crate) fn svg_asset(&mut self, asset_id: &Value) -> Option<String> {
        let url = self
            .asset(asset_id)
            .and_then(|a| a.get("url"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let key = format!("svg:{url}");
        if let Some(known) = self.shape_cache.assets.get(&key).cloned() {
            if known.is_none() {
                self.at
                    .left_out("vector pictures that could not be read", 1);
            }
            return known;
        }
        let src = self.new_svg_asset(url);
        self.shape_cache.assets.insert(key, src.clone());
        src
    }

    /// [`Build::svg_asset`] of the asset at `url`, read and sanitized (not cached).
    fn new_svg_asset(&mut self, url: &str) -> Option<String> {
        let svg = self.published.svg.iter().find_map(|(path, svg)| {
            (!url.is_empty()
                && (path.eq_ignore_ascii_case(url)
                    || path.eq_ignore_ascii_case(url.trim_start_matches("./"))))
            .then_some(svg.as_str())
        });
        let stem = url.strip_suffix(".js").unwrap_or(url);
        if !self.charge_svg(svg.map_or(0, str::len)) {
            return None;
        }
        // Package markup is rewritten through the allowlist, never kept as written.
        let Some(clean) = svg.and_then(super::shapes::sanitize_svg) else {
            self.at
                .left_out("vector pictures that could not be read", 1);
            return None;
        };
        self.keep_svg(&format!("{stem}.svg"), &clean)
    }

    /// The captions of the asset `asset_id` as a kept `.vtt` file. `None` when the asset has no
    /// captions; captions in a form other than the recorded one are counted as left out.
    pub(crate) fn captions(&mut self, asset_id: &Value) -> Option<String> {
        let path = self.asset(asset_id)?.get("captions")?.as_str()?.to_owned();
        if path.is_empty() {
            return None;
        }
        let found = self
            .published
            .captions
            .iter()
            .find(|(p, _)| p.eq_ignore_ascii_case(&path))
            .map(|(_, v)| v);
        let vtt = found.and_then(webvtt);
        let Some(vtt) = vtt else {
            self.at.left_out("caption files that could not be read", 1);
            return None;
        };
        let stem = path
            .strip_suffix(".js")
            .unwrap_or(&path)
            .trim_end_matches("_captions");
        self.cx
            .keep_owned("captions", &format!("{stem}.vtt"), vtt.into_bytes())
    }

    /// A `video` object's kind: its media, poster, autoplay and captions. `None` when the media
    /// file is missing.
    pub(crate) fn video_kind(&mut self, o: &Value) -> Option<Value> {
        let data = o.get("data")?.get("videodata")?;
        let asset = data.get("assetId")?;
        let src = self.keep_asset(asset)?;
        let mut m = Map::new();
        m.insert("type".into(), json!("video"));
        m.insert("src".into(), json!(src));
        m.insert(
            "autoplay".into(),
            json!(o.get("autoplay").and_then(Value::as_bool).unwrap_or(false)),
        );
        if let Some(c) = self.captions(asset) {
            m.insert("captions".into(), json!(c));
        }
        if let Some(poster) = data.get("posterAssetId").and_then(|p| self.keep_asset(p)) {
            m.insert("poster".into(), json!(poster));
        }
        Some(Value::Object(m))
    }

    /// The audio object of one `audiolib` entry of `layer`. It starts at the time of the first
    /// timeline tick whose `media_play` names it, and then plays by itself; with no such tick it
    /// waits for a trigger. `None` when the media file is missing (counted as left out).
    pub(crate) fn audio_object(&mut self, entry: &Value, layer: &Value) -> Option<Value> {
        let published_id = entry.get("id").and_then(Value::as_str);
        let Some(src) = entry.get("assetId").and_then(|a| self.keep_asset(a)) else {
            self.at.left_out("audio clips whose file is missing", 1);
            return None;
        };
        let start = published_id.and_then(|id| play_tick(layer, id));
        let id = self.at.claim(published_id, "audio");
        let mut kind = Map::new();
        kind.insert("type".into(), json!("audio"));
        kind.insert("src".into(), json!(src));
        kind.insert("autoplay".into(), json!(start.is_some()));
        if let Some(c) = entry.get("assetId").and_then(|a| self.captions(a)) {
            kind.insert("captions".into(), json!(c));
        }
        let mut obj = Map::new();
        obj.insert("id".into(), json!(id));
        obj.insert("kind".into(), Value::Object(kind));
        obj.insert("frame".into(), json!({ "x": 0, "y": 0, "w": 32, "h": 32 }));
        if let Some(ms) = start.filter(|ms| *ms > 0) {
            obj.insert("timing".into(), json!({ "start_ms": ms }));
        }
        Some(Value::Object(obj))
    }
}

/// The time (ms) of the first `ontimelinetick` of `layer` whose `media_play` names `id`.
pub(crate) fn play_tick(layer: &Value, id: &str) -> Option<u32> {
    layer
        .get("timeline")?
        .get("events")?
        .as_array()?
        .iter()
        .filter(|e| e.get("kind").and_then(Value::as_str) == Some("ontimelinetick"))
        .filter(|e| {
            e.get("actions")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .any(|a| {
                    a.get("kind").and_then(Value::as_str) == Some("media_play")
                        && a.get("objRef")
                            .and_then(|r| r.get("value"))
                            .and_then(Value::as_str)
                            == Some(id)
                })
        })
        .filter_map(|e| e.get("time").and_then(Value::as_f64))
        .filter(|t| t.is_finite() && *t >= 0.0)
        .map(|t| {
            t.round()
                .min(f64::from(coursecraft_course::MAX_TIMELINE_DURATION_MS)) as u32
        })
        .min()
}

/// The WebVTT text of a captions file (`{captions: [{langCode, data}]}`, `data` percent-encoded):
/// the first entry, decoded, with line ends made `\n`. `None` unless it starts with `WEBVTT`.
pub(crate) fn webvtt(file: &Value) -> Option<String> {
    let data = file
        .get("captions")?
        .as_array()?
        .iter()
        .find_map(|c| c.get("data")?.as_str())?;
    let text = percent_decode(data)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    if !text.starts_with("WEBVTT") || text.len() > MAX_CAPTIONS_BYTES {
        return None;
    }
    let mut out = text.replace("\r\n", "\n").replace('\r', "\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Some(out)
}

/// `%XX` escapes (and `+` kept as is) decoded as UTF-8. `None` on a bad escape or invalid UTF-8.
fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    if bytes.len() > MAX_CAPTIONS_BYTES * 3 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn captions_decode_to_webvtt() {
        let file = json!({ "captions": [{ "langCode": "en-US",
            "data": "WEBVTT%0D%0A%0D%0A00%3A00%3A00.000%20--%3E%2000%3A00%3A01.500%0D%0AHi%20%C3%A8%0D%0A" }] });
        assert_eq!(
            webvtt(&file).unwrap(),
            "WEBVTT\n\n00:00:00.000 --> 00:00:01.500\nHi \u{e8}\n"
        );
        assert!(webvtt(&json!({ "captions": [{ "data": "1%0A00:00" }] })).is_none());
        assert!(webvtt(&json!({ "captions": [{ "data": "WEBVTT%ZZ" }] })).is_none());
        assert!(webvtt(&json!({ "captions": "x" })).is_none());
    }

    #[test]
    fn audio_starts_at_the_tick_that_plays_it() {
        let layer = json!({ "timeline": { "events": [
            { "kind": "ontimelinetick", "time": 1500, "actions": [
                { "kind": "media_play", "objRef": { "type": "string", "value": "snd" } }] },
            { "kind": "ontimelinetick", "time": 200, "actions": [
                { "kind": "show", "objRef": { "type": "string", "value": "snd" } }] } ] } });
        assert_eq!(play_tick(&layer, "snd"), Some(1500));
        assert_eq!(play_tick(&layer, "other"), None);
    }
}
