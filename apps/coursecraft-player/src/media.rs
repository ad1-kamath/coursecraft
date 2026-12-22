//! Media sources for desktop and web player.

#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;
#[cfg(any(target_arch = "wasm32", test))]
use std::collections::HashSet;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Mutex;

use coursecraft_render::{MediaFetch, MediaSource};

/// Maximum raw bytes kept in the desktop media cache before evicting LRU entries (64 MiB).
#[cfg(not(target_arch = "wasm32"))]
pub const MAX_DESKTOP_CACHE_BYTES: usize = 64 * 1024 * 1024;

/// Maximum size of a single file cached in RAM by [`DesktopMediaSource`] (16 MiB).
#[cfg(not(target_arch = "wasm32"))]
pub const MAX_DESKTOP_ENTRY_BYTES: usize = 16 * 1024 * 1024;

#[cfg(not(target_arch = "wasm32"))]
struct DesktopCacheEntry {
    data: Option<Arc<[u8]>>,
    last_used: u64,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct DesktopCacheState {
    entries: HashMap<String, DesktopCacheEntry>,
    total_bytes: usize,
    tick: u64,
}

/// Desktop media source that loads files from `<course dir>/media/<src>` lazily on request.
#[cfg(not(target_arch = "wasm32"))]
pub struct DesktopMediaSource {
    media_dir: PathBuf,
    max_cache_bytes: usize,
    max_entry_bytes: usize,
    cache: Mutex<DesktopCacheState>,
}

#[cfg(not(target_arch = "wasm32"))]
impl DesktopMediaSource {
    /// Create a new desktop media source rooted at the parent directory of `course_path`.
    pub fn new(course_path: &Path) -> Self {
        Self::with_limits(
            course_path,
            MAX_DESKTOP_CACHE_BYTES,
            MAX_DESKTOP_ENTRY_BYTES,
        )
    }

    /// Create a desktop media source with explicit cache byte limits (primarily for testing).
    pub fn with_limits(course_path: &Path, max_cache_bytes: usize, max_entry_bytes: usize) -> Self {
        let parent = course_path.parent().unwrap_or_else(|| Path::new("."));
        let media_dir = parent.join("media");
        Self {
            media_dir,
            max_cache_bytes,
            max_entry_bytes,
            cache: Mutex::new(DesktopCacheState::default()),
        }
    }

    #[cfg(test)]
    fn cached_bytes(&self) -> usize {
        let lock = match self.cache.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        lock.total_bytes
    }

    #[cfg(test)]
    fn cached_len(&self) -> usize {
        let lock = match self.cache.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        lock.entries.len()
    }

    #[cfg(test)]
    fn is_cached(&self, src: &str) -> bool {
        let lock = match self.cache.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        lock.entries.get(src).is_some_and(|e| e.data.is_some())
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl MediaSource for DesktopMediaSource {
    fn get(&self, src: &str) -> MediaFetch {
        if !coursecraft_course::is_safe_media_path(src) {
            return MediaFetch::Missing;
        }

        let mut lock = match self.cache.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };

        if lock.entries.contains_key(src) {
            lock.tick = lock.tick.saturating_add(1);
            let tick = lock.tick;
            if let Some(entry) = lock.entries.get_mut(src) {
                entry.last_used = tick;
                return match &entry.data {
                    Some(bytes) => MediaFetch::Ready(Arc::clone(bytes)),
                    None => MediaFetch::Missing,
                };
            }
        }

        let full_path = self.media_dir.join(src);
        let Ok(canonical_media_dir) = std::fs::canonicalize(&self.media_dir) else {
            lock.tick = lock.tick.saturating_add(1);
            let tick = lock.tick;
            lock.entries.insert(
                src.to_string(),
                DesktopCacheEntry {
                    data: None,
                    last_used: tick,
                },
            );
            return MediaFetch::Missing;
        };
        let Ok(canonical_file) = std::fs::canonicalize(&full_path) else {
            lock.tick = lock.tick.saturating_add(1);
            let tick = lock.tick;
            lock.entries.insert(
                src.to_string(),
                DesktopCacheEntry {
                    data: None,
                    last_used: tick,
                },
            );
            return MediaFetch::Missing;
        };
        if !canonical_file.starts_with(&canonical_media_dir) {
            lock.tick = lock.tick.saturating_add(1);
            let tick = lock.tick;
            lock.entries.insert(
                src.to_string(),
                DesktopCacheEntry {
                    data: None,
                    last_used: tick,
                },
            );
            return MediaFetch::Missing;
        }

        let is_oversized = std::fs::metadata(&canonical_file)
            .ok()
            .is_some_and(|meta| meta.len() > self.max_entry_bytes as u64);

        match std::fs::read(&canonical_file) {
            Ok(bytes) => {
                let arc: Arc<[u8]> = bytes.into();
                if !is_oversized
                    && arc.len() <= self.max_entry_bytes
                    && arc.len() <= self.max_cache_bytes
                {
                    lock.tick = lock.tick.saturating_add(1);
                    let tick = lock.tick;
                    lock.total_bytes = lock.total_bytes.saturating_add(arc.len());
                    lock.entries.insert(
                        src.to_string(),
                        DesktopCacheEntry {
                            data: Some(Arc::clone(&arc)),
                            last_used: tick,
                        },
                    );
                    while lock.total_bytes > self.max_cache_bytes {
                        let lru_key = lock
                            .entries
                            .iter()
                            .filter(|(_, entry)| entry.data.is_some())
                            .min_by_key(|(_, entry)| entry.last_used)
                            .map(|(k, _)| k.clone());
                        let Some(evict_key) = lru_key else {
                            break;
                        };
                        if let Some(removed) = lock.entries.remove(&evict_key)
                            && let Some(removed_bytes) = removed.data
                        {
                            lock.total_bytes = lock.total_bytes.saturating_sub(removed_bytes.len());
                        }
                    }
                }
                MediaFetch::Ready(arc)
            }
            Err(_) => {
                lock.tick = lock.tick.saturating_add(1);
                let tick = lock.tick;
                lock.entries.insert(
                    src.to_string(),
                    DesktopCacheEntry {
                        data: None,
                        last_used: tick,
                    },
                );
                MediaFetch::Missing
            }
        }
    }
}

/// Collect image `src` paths referenced by `slide` (including its layers and
/// master slide, if any). Excludes video and audio.
#[cfg(any(target_arch = "wasm32", test))]
#[must_use]
pub fn slide_image_srcs(
    course: &coursecraft_course::Course,
    slide: &coursecraft_course::Slide,
) -> Vec<String> {
    collect_slide_media_srcs(
        course,
        slide,
        coursecraft_course::MediaRole::is_player_image,
    )
}

/// Collect all web-fetched media `src` paths referenced by `slide` (images,
/// lottie, captions, and master slide media) so they are protected from LRU
/// eviction while the slide is active.
#[cfg(any(target_arch = "wasm32", test))]
#[must_use]
pub fn slide_media_srcs(
    course: &coursecraft_course::Course,
    slide: &coursecraft_course::Slide,
) -> Vec<String> {
    collect_slide_media_srcs(
        course,
        slide,
        coursecraft_course::MediaRole::is_player_fetched,
    )
}

#[cfg(any(target_arch = "wasm32", test))]
fn collect_slide_media_srcs(
    course: &coursecraft_course::Course,
    slide: &coursecraft_course::Slide,
    include_role: fn(coursecraft_course::MediaRole) -> bool,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut collect = |r: coursecraft_course::MediaRef<'_>| {
        if !r.src.is_empty() && include_role(r.role) {
            out.push(r.src.to_owned());
        }
    };
    coursecraft_course::visit_slide_media(slide, &mut collect);
    // Visible masters (parent then layout) keep their media; a hidden chain adds nothing.
    for master in course.slide_masters(slide) {
        coursecraft_course::visit_slide_media(master, &mut collect);
    }
    // The picture background that actually draws (slide, layout or parent), even when
    // master graphics are hidden.
    if include_role(coursecraft_course::MediaRole::PictureFill)
        && let Some(src) = course
            .slide_background_fill(slide)
            .and_then(coursecraft_course::FillStyle::picture_src)
        && !src.is_empty()
        && !out.iter().any(|o| o == src)
    {
        out.push(src.to_owned());
    }
    out
}

/// Web media source that fetches `media/<src>` relative to the page with at most 6 in-flight requests.
#[cfg(target_arch = "wasm32")]
pub struct WebMediaSource {
    state: Arc<std::sync::Mutex<WebMediaState>>,
    ctx: egui::Context,
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) struct WebMediaState {
    entries: std::collections::HashMap<String, WebEntryStatus>,
    #[cfg(target_arch = "wasm32")]
    in_flight: usize,
    queue: std::collections::VecDeque<String>,
    protected: HashSet<String>,
    total_bytes: usize,
    max_bytes: usize,
    tick: u64,
    /// Failed fetch attempts per source, cleared on success or when given up.
    attempts: std::collections::HashMap<String, u32>,
}

/// How many times a media file is fetched before it is given up as missing.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) const MAX_FETCH_TRIES: u32 = 3;

/// Whether a failed fetch may succeed if tried again: a network error, a timeout, a
/// rate limit or a server error. `404`, `403` and the like are final.
#[cfg(any(target_arch = "wasm32", test))]
#[must_use]
pub(crate) fn fetch_failure_is_transient(status: Option<u16>) -> bool {
    match status {
        None => true,
        Some(code) => matches!(code, 408 | 425 | 429) || code >= 500,
    }
}

/// Wait before the next try after `failed_attempts` failures: 0.5 s, then 1.5 s.
#[cfg(any(target_arch = "wasm32", test))]
#[must_use]
pub(crate) fn fetch_retry_delay_ms(failed_attempts: u32) -> u32 {
    500u32.saturating_mul(3u32.saturating_pow(failed_attempts.saturating_sub(1)))
}

#[cfg(any(target_arch = "wasm32", test))]
enum WebEntryStatus {
    Ready { bytes: Arc<[u8]>, last_used: u64 },
    Pending,
    Missing,
}

#[cfg(any(target_arch = "wasm32", test))]
impl WebMediaState {
    pub(crate) fn with_max_bytes(max_bytes: usize) -> Self {
        Self {
            entries: std::collections::HashMap::new(),
            #[cfg(target_arch = "wasm32")]
            in_flight: 0,
            queue: std::collections::VecDeque::new(),
            protected: HashSet::new(),
            total_bytes: 0,
            max_bytes,
            tick: 0,
            attempts: std::collections::HashMap::new(),
        }
    }

    /// Record a failed fetch of `src` (`status` is `None` for a network error).
    ///
    /// Returns the delay in milliseconds before the next try, with the entry kept
    /// pending; after [`MAX_FETCH_TRIES`] tries, or for a final status, the entry
    /// becomes missing and this returns `None`.
    pub(crate) fn record_failure(&mut self, src: String, status: Option<u16>) -> Option<u32> {
        let failed = self
            .attempts
            .get(&src)
            .copied()
            .unwrap_or(0)
            .saturating_add(1);
        if fetch_failure_is_transient(status) && failed < MAX_FETCH_TRIES {
            self.attempts.insert(src, failed);
            return Some(fetch_retry_delay_ms(failed));
        }
        self.attempts.remove(&src);
        self.insert_missing(src);
        None
    }

    /// Queue `src` for another try after its backoff, if it is still pending.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn requeue(&mut self, src: &str) {
        if matches!(self.entries.get(src), Some(WebEntryStatus::Pending)) {
            self.queue.push_back(src.to_owned());
        }
    }

    /// Forget that `src` was given up on, so the next `get_or_queue` fetches it
    /// again from scratch (the learner pressed Retry). True when it was missing.
    pub(crate) fn reset_for_retry(&mut self, src: &str) -> bool {
        self.attempts.remove(src);
        if matches!(self.entries.get(src), Some(WebEntryStatus::Missing)) {
            self.entries.remove(src);
            return true;
        }
        false
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn is_idle(&self) -> bool {
        self.in_flight == 0 && self.queue.is_empty()
    }

    pub(crate) fn set_protected(&mut self, srcs: &[String]) {
        self.protected = srcs.iter().cloned().collect();
        self.evict_over_cap();
    }

    pub(crate) fn queue_prefetch(&mut self, srcs: &[String]) -> bool {
        let mut queued = false;
        for src in srcs {
            if !coursecraft_course::is_safe_media_path(src) || self.entries.contains_key(src) {
                continue;
            }
            self.entries.insert(src.clone(), WebEntryStatus::Pending);
            self.queue.push_back(src.clone());
            queued = true;
        }
        queued
    }

    pub(crate) fn get_or_queue(&mut self, src: &str) -> (MediaFetch, bool) {
        if !coursecraft_course::is_safe_media_path(src) {
            return (MediaFetch::Missing, false);
        }

        if let Some(status) = self.entries.get_mut(src) {
            return match status {
                WebEntryStatus::Ready { bytes, last_used } => {
                    self.tick = self.tick.saturating_add(1);
                    *last_used = self.tick;
                    (MediaFetch::Ready(Arc::clone(bytes)), false)
                }
                WebEntryStatus::Pending => (MediaFetch::Pending, false),
                WebEntryStatus::Missing => (MediaFetch::Missing, false),
            };
        }

        self.entries
            .insert(src.to_string(), WebEntryStatus::Pending);
        self.queue.push_back(src.to_string());
        (MediaFetch::Pending, true)
    }

    pub(crate) fn insert_ready(&mut self, src: String, bytes: Arc<[u8]>) {
        self.attempts.remove(&src);
        self.tick = self.tick.saturating_add(1);
        let new_len = bytes.len();
        if let Some(WebEntryStatus::Ready { bytes: old, .. }) = self.entries.insert(
            src,
            WebEntryStatus::Ready {
                bytes,
                last_used: self.tick,
            },
        ) {
            self.total_bytes = self.total_bytes.saturating_sub(old.len());
        }
        self.total_bytes = self.total_bytes.saturating_add(new_len);
        self.evict_over_cap();
    }

    pub(crate) fn insert_missing(&mut self, src: String) {
        if let Some(WebEntryStatus::Ready { bytes: old, .. }) =
            self.entries.insert(src, WebEntryStatus::Missing)
        {
            self.total_bytes = self.total_bytes.saturating_sub(old.len());
        }
    }

    #[cfg(test)]
    pub(crate) fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    #[cfg(test)]
    pub(crate) fn contains(&self, src: &str) -> bool {
        self.entries.contains_key(src)
    }

    fn evict_over_cap(&mut self) {
        while self.total_bytes > self.max_bytes {
            let victim = self
                .entries
                .iter()
                .filter_map(|(key, status)| match status {
                    WebEntryStatus::Ready { last_used, .. } if !self.protected.contains(key) => {
                        Some((*last_used, key.clone()))
                    }
                    _ => None,
                })
                .min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
                .map(|(_, key)| key);

            let Some(key) = victim else {
                break;
            };
            if let Some(WebEntryStatus::Ready { bytes, .. }) = self.entries.remove(&key) {
                self.total_bytes = self.total_bytes.saturating_sub(bytes.len());
            }
        }
    }
}

/// Hand `src` to a timer through `schedule` (which returns whether the timer was
/// set), or give the entry up as missing so the player offers Retry instead of
/// leaving it pending for good. Returns `true` when the entry was given up.
///
/// The state lock is never held while `schedule` runs, so `schedule` may lock it
/// (a `std` mutex is not re-entrant).
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn schedule_retry_or_give_up(
    state: &std::sync::Mutex<WebMediaState>,
    src: String,
    schedule: impl FnOnce(String) -> bool,
) -> bool {
    if schedule(src.clone()) {
        return false;
    }
    let mut s = match state.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    s.insert_missing(src);
    true
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn web_media_url(src: &str) -> String {
    coursecraft_course::media_url(src)
}

/// The URL a streamed element may use for review media: a picked folder
/// blob, or the inline copy resolved to a blob URL. A raw inline `data:`
/// URL is never handed over: browsers cap or refuse long data URLs on media
/// elements (and Safari cannot seek them), while the short blob URL works
/// for the whole inline size range.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn review_stream_url(
    folder_blob: Option<String>,
    resolved_blob: Option<String>,
) -> Option<String> {
    folder_blob.or(resolved_blob)
}

/// The path `review.resolve` is asked for a streamed `src`: the same
/// percent-encoded `media/…` URL a web or LMS package is played from.
/// `resolve` decodes that path before looking the media up by its raw
/// name, so a raw source name carrying a literal percent sequence (for
/// example `a%20b.wav`) must be encoded first, or the lookup would ask
/// for `a b.wav` and miss. That keeps review copies consistent with the
/// web and LMS copies, which already carry the encoded form.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn review_stream_path(src: &str) -> String {
    web_media_url(src)
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn web_stream_url(src: &str) -> Option<String> {
    // A review page (Publish › For review) embeds its media as data URLs
    // under `window.__coursecraftReview.media[src]`, and media it left in
    // its `media/` folder becomes available only after a pick. Resolve
    // either to a (cached) blob URL for the streamed element, as PDFs and
    // open-URL actions already do, instead of handing over the data URL.
    #[cfg(target_arch = "wasm32")]
    {
        let folder_blob = review_media_url(src, "folderMedia");
        let resolved_blob = crate::review::local_url(&review_stream_path(src));
        if let Some(url) = review_stream_url(folder_blob, resolved_blob) {
            return Some(url);
        }
        if crate::review::has_embedded_review() {
            return None;
        }
    }
    coursecraft_course::is_safe_media_path(src).then(|| web_media_url(src))
}

/// The URL a review page holds for `src` in one of its maps: a `data:` URL
/// for media carried inline (`media`), or a blob object URL for media the
/// reviewer picked from the course folder (`folderMedia`).
#[cfg(target_arch = "wasm32")]
fn review_media_url(src: &str, map: &str) -> Option<String> {
    let window = web_sys::window()?;
    let review = js_sys::Reflect::get(
        window.as_ref(),
        &eframe::wasm_bindgen::JsValue::from_str("__coursecraftReview"),
    )
    .ok()?;
    if review.is_null() || review.is_undefined() {
        return None;
    }
    let media =
        js_sys::Reflect::get(&review, &eframe::wasm_bindgen::JsValue::from_str(map)).ok()?;
    if media.is_null() || media.is_undefined() {
        return None;
    }
    let url = js_sys::Reflect::get(&media, &eframe::wasm_bindgen::JsValue::from_str(src)).ok()?;
    let text = url.as_string()?;
    (!text.is_empty()).then_some(text)
}

#[cfg(target_arch = "wasm32")]
impl WebMediaSource {
    /// Maximum concurrent in-flight HTTP requests for media assets.
    pub const MAX_IN_FLIGHT: usize = 6;

    /// Create a new web media source with a custom raw-byte cache ceiling.
    pub fn with_max_bytes(ctx: egui::Context, max_bytes: usize) -> Self {
        Self {
            state: Arc::new(std::sync::Mutex::new(WebMediaState::with_max_bytes(
                max_bytes,
            ))),
            ctx,
        }
    }

    /// Return `true` when no media fetches are in flight or queued.
    pub fn is_idle(&self) -> bool {
        let s = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        s.is_idle()
    }

    /// Mark `srcs` as belonging to the current slide so they are never evicted
    /// by the cache cap.
    pub fn set_current_slide_media(&self, srcs: &[String]) {
        let mut s = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        s.set_protected(srcs);
    }

    /// Queue `srcs` for background fetching if not already cached or pending.
    pub fn prefetch(&self, srcs: &[String]) {
        // Review bytes are already local. A speculative fetch could race
        // the folder picker and buffer a newly supplied stream.
        if crate::review::has_embedded_review() {
            return;
        }
        let queued = {
            let mut s = match self.state.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            s.queue_prefetch(srcs)
        };
        if queued {
            Self::maybe_start_next(&self.state, &self.ctx);
        }
    }

    /// Put `src` back in the fetch queue after `delay_ms`. The state lock must not be
    /// held by the caller. If no timer can be set the entry becomes missing.
    fn retry_later(
        state: &Arc<std::sync::Mutex<WebMediaState>>,
        ctx: &egui::Context,
        src: String,
        delay_ms: u32,
    ) {
        use eframe::wasm_bindgen::JsCast as _;

        let timer_state = Arc::clone(state);
        let timer_ctx = ctx.clone();
        let gave_up = schedule_retry_or_give_up(state, src, move |src| {
            let Some(window) = web_sys::window() else {
                return false;
            };
            let callback = eframe::wasm_bindgen::closure::Closure::once_into_js({
                let state = Arc::clone(&timer_state);
                let ctx = timer_ctx.clone();
                move || {
                    {
                        let mut s = match state.lock() {
                            Ok(guard) => guard,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                        s.requeue(&src);
                    }
                    Self::maybe_start_next(&state, &ctx);
                    ctx.request_repaint();
                }
            });
            let delay = i32::try_from(delay_ms).unwrap_or(i32::MAX);
            window
                .set_timeout_with_callback_and_timeout_and_arguments_0(
                    callback.unchecked_ref(),
                    delay,
                )
                .is_ok()
        });
        if gave_up {
            ctx.request_repaint();
        }
    }

    fn maybe_start_next(state: &Arc<std::sync::Mutex<WebMediaState>>, ctx: &egui::Context) {
        loop {
            let next_src = {
                let mut s = match state.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                if s.in_flight >= Self::MAX_IN_FLIGHT {
                    return;
                }
                let Some(src) = s.queue.pop_front() else {
                    return;
                };
                s.in_flight += 1;
                src
            };

            let state_cb = Arc::clone(state);
            let ctx_cb = ctx.clone();
            let src_cb = next_src.clone();
            let url = web_media_url(&next_src);

            #[allow(unused_mut)]
            let mut request = ehttp::Request::get(url);
            #[cfg(target_arch = "wasm32")]
            {
                request.credentials = ehttp::Credentials::SameOrigin;
            }
            ehttp::fetch(request, move |response| {
                let retry = {
                    let mut s = match state_cb.lock() {
                        Ok(guard) => guard,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    s.in_flight = s.in_flight.saturating_sub(1);
                    match response {
                        Ok(resp) if resp.status == 200 => {
                            s.insert_ready(src_cb, resp.bytes.into());
                            None
                        }
                        other => {
                            let status = other.ok().map(|resp| resp.status);
                            s.record_failure(src_cb.clone(), status)
                                .map(|delay| (src_cb, delay))
                        }
                    }
                };
                // The lock is released: scheduling the retry may lock the state again.
                if let Some((src, delay)) = retry {
                    Self::retry_later(&state_cb, &ctx_cb, src, delay);
                }
                ctx_cb.request_repaint();
                Self::maybe_start_next(&state_cb, &ctx_cb);
            });
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl WebMediaSource {
    /// Forget failures without buffering streams. Consumers retry on demand.
    pub fn retry_srcs(&self, srcs: &[String]) {
        for src in srcs {
            <Self as MediaSource>::retry(self, src);
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl MediaSource for WebMediaSource {
    fn retry(&self, src: &str) {
        let mut s = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        s.reset_for_retry(src);
    }

    fn stream_url(&self, src: &str) -> Option<String> {
        web_stream_url(src)
    }

    fn get(&self, src: &str) -> MediaFetch {
        if crate::review::missing_media(src) {
            return MediaFetch::Missing;
        }
        let mut s = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let (fetch, should_start) = s.get_or_queue(src);
        drop(s);
        if should_start {
            Self::maybe_start_next(&self.state, &self.ctx);
        }
        fetch
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    struct TempDirGuard(PathBuf);

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn web_state() -> std::sync::Mutex<WebMediaState> {
        std::sync::Mutex::new(WebMediaState::with_max_bytes(1024))
    }

    #[test]
    fn m89_fix_retry_scheduler_runs_without_the_state_lock_and_a_failed_timer_gives_up() {
        let state = web_state();
        // The scheduler runs with the lock free (it may lock the state itself)...
        let mut lock_was_free = false;
        let gave_up = schedule_retry_or_give_up(&state, "a.mp3".to_owned(), |_| {
            lock_was_free = state.try_lock().is_ok();
            true
        });
        assert!(lock_was_free);
        assert!(!gave_up);
        assert!(!matches!(
            state.lock().expect("lock").entries.get("a.mp3"),
            Some(&WebEntryStatus::Missing)
        ));
        // ...and a timer that cannot be set turns the entry into Missing (Retry prompt).
        let gave_up = schedule_retry_or_give_up(&state, "a.mp3".to_owned(), |_| false);
        assert!(gave_up);
        assert!(matches!(
            state.lock().expect("lock").entries.get("a.mp3"),
            Some(&WebEntryStatus::Missing)
        ));
    }

    #[test]
    fn m54_i18_desktop_media_source_evicts_lru_skips_oversized_and_blocks_symlink_escape() {
        let base = std::env::temp_dir().join(format!("coursecraft_m54_i18_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let media_dir = base.join("media");
        std::fs::create_dir_all(&media_dir).expect("create media dir");
        let _guard = TempDirGuard(base.clone());

        let course_path = base.join("course.json");
        std::fs::write(media_dir.join("a.bin"), vec![1u8; 45]).expect("write a");
        std::fs::write(media_dir.join("b.bin"), vec![2u8; 45]).expect("write b");
        std::fs::write(media_dir.join("c.bin"), vec![3u8; 45]).expect("write c");
        std::fs::write(media_dir.join("big.bin"), vec![4u8; 80]).expect("write big");

        let source = DesktopMediaSource::with_limits(&course_path, 100, 60);

        // 1. Read three 45-byte files with a 100-byte cache limit; re-reading a.bin
        // refreshes its recency so b.bin is the LRU entry evicted when c.bin arrives.
        assert!(matches!(source.get("a.bin"), MediaFetch::Ready(_)));
        assert!(matches!(source.get("b.bin"), MediaFetch::Ready(_)));
        assert!(matches!(source.get("a.bin"), MediaFetch::Ready(_)));
        assert_eq!(source.cached_bytes(), 90);

        assert!(matches!(source.get("c.bin"), MediaFetch::Ready(_)));
        assert!(source.cached_bytes() <= 100);
        assert_eq!(source.cached_bytes(), 90);
        assert_eq!(source.cached_len(), 2);
        assert!(source.is_cached("a.bin"));
        assert!(!source.is_cached("b.bin"));
        assert!(source.is_cached("c.bin"));

        // 2. Read an 80-byte file (> max_entry_bytes = 60); returns Ready without caching.
        match source.get("big.bin") {
            MediaFetch::Ready(bytes) => assert_eq!(bytes.len(), 80),
            other => panic!("expected Ready for oversized file, got {other:?}"),
        }
        assert!(source.cached_bytes() <= 100);
        assert_eq!(source.cached_bytes(), 90);
        assert!(!source.is_cached("big.bin"));

        // 3. Symlink inside media/ pointing outside media/ must be blocked.
        #[cfg(unix)]
        {
            let secret = base.join("secret.txt");
            std::fs::write(&secret, b"outside-media").expect("write secret");
            let link = media_dir.join("escape.txt");
            std::os::unix::fs::symlink(&secret, &link).expect("create symlink");
            assert!(matches!(source.get("escape.txt"), MediaFetch::Missing));
        }
    }

    #[test]
    fn m55c_p1_desktop_media_source_loads_unencoded_special_char_filename() {
        let base = std::env::temp_dir().join(format!("coursecraft_m55c_p1_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let media_dir = base.join("media");
        std::fs::create_dir_all(&media_dir).expect("create media dir");
        let _guard = TempDirGuard(base.clone());

        let course_path = base.join("course.json");
        let filename = "my clip #2 100% café.bin";
        let payload = b"raw-unencoded-desktop-bytes".to_vec();
        std::fs::write(media_dir.join(filename), &payload).expect("write special file");

        let source = DesktopMediaSource::new(&course_path);
        match source.get(filename) {
            MediaFetch::Ready(bytes) => assert_eq!(bytes.as_ref(), payload.as_slice()),
            other => panic!("expected Ready for special-char desktop file, got {other:?}"),
        }
    }
}
