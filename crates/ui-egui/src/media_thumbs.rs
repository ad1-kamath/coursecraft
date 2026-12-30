//! Small pictures for the Media Library.
//!
//! A photo is decoded away from the interface thread by at most two workers, the ones on
//! screen first. What scrolled away before its turn is dropped. Only the small picture is
//! kept, in a bounded cache; the full-size one never becomes a texture. The web editor has no
//! threads: there one picture is decoded per frame, with a pause after a large one.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use coursecraft_media::Limits;
use egui::{ColorImage, Context, TextureHandle, TextureId, TextureOptions};

/// Longest side of a small picture, in pixels.
pub(crate) const THUMB_PX: u32 = 256;
/// Longest side of the picture in the details, in pixels.
pub(crate) const PREVIEW_PX: u32 = 640;
/// Pictures decoded at the same time.
const MAX_WORKERS: usize = 2;
/// Small pictures kept. Those on screen are always kept.
const MAX_KEPT: usize = 240;
/// Pause after a decode on the interface thread, for each megapixel of the picture.
const PAUSE_SECONDS_PER_MEGAPIXEL: f64 = 0.03;

/// What there is to draw for a picture now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Thumb {
    /// The texture, and the size of the picture in the file.
    Ready(TextureId, [u32; 2]),
    /// On its way.
    Waiting,
    /// The file cannot be drawn.
    Broken,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    src: String,
    max_px: u32,
}

struct Job {
    key: Key,
    bytes: Arc<[u8]>,
}

impl Job {
    fn same(&self, key: &Key, bytes: &Arc<[u8]>) -> bool {
        self.key == *key && Arc::ptr_eq(&self.bytes, bytes)
    }
}

struct Decoded {
    image: ColorImage,
    natural: [u32; 2],
}

#[derive(Default)]
struct Shared {
    queue: VecDeque<Job>,
    in_flight: Vec<(Key, Arc<[u8]>)>,
    done: Vec<(Job, Option<Decoded>)>,
    workers: usize,
}

struct Entry {
    /// The file this was made from: another file under the same name is decoded again.
    bytes: Weak<[u8]>,
    picture: Option<(TextureHandle, [u32; 2])>,
    last_used: u64,
}

/// The small pictures ready to draw, and the ones on their way.
pub(crate) struct MediaThumbs {
    entries: HashMap<Key, Entry>,
    shared: Arc<Mutex<Shared>>,
    wanted: Vec<Job>,
    frame: u64,
    /// Decode on the calling thread, all at once: still pictures of the editor, and tests.
    blocking: bool,
    /// When the interface thread may decode again (web editor).
    not_before: f64,
}

impl Default for MediaThumbs {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            shared: Arc::default(),
            wanted: Vec::new(),
            frame: 0,
            blocking: cfg!(test),
            not_before: 0.0,
        }
    }
}

impl Drop for MediaThumbs {
    fn drop(&mut self) {
        lock(&self.shared).queue.clear();
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl MediaThumbs {
    /// Decode on the calling thread, so that a still picture of the window is complete.
    pub(crate) fn set_blocking(&mut self, blocking: bool) {
        self.blocking = blocking;
    }

    /// Whether pictures are decoded on the calling thread, all at once.
    pub(crate) fn is_blocking(&self) -> bool {
        self.blocking
    }

    /// Small pictures kept now.
    #[cfg(test)]
    pub(crate) fn kept(&self) -> usize {
        self.entries.len()
    }

    /// Wait for the workers. Tests only.
    #[cfg(test)]
    pub(crate) fn wait(&self) {
        while lock(&self.shared).workers > 0 {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// Start a frame: take what the workers finished.
    pub(crate) fn begin(&mut self, ctx: &Context) {
        self.frame = self.frame.wrapping_add(1);
        self.wanted.clear();
        let done = std::mem::take(&mut lock(&self.shared).done);
        for (job, decoded) in done {
            self.keep(ctx, &job, decoded);
        }
    }

    /// The picture of `src`, at most `max_px` on its longest side. When it is not there yet
    /// it is asked for: earlier requests of a frame are served first.
    pub(crate) fn get(&mut self, src: &str, bytes: &Arc<[u8]>, max_px: u32) -> Thumb {
        let key = Key {
            src: src.to_owned(),
            max_px,
        };
        if let Some(entry) = self.entries.get_mut(&key)
            && entry
                .bytes
                .upgrade()
                .is_some_and(|held| Arc::ptr_eq(&held, bytes))
        {
            entry.last_used = self.frame;
            return entry
                .picture
                .as_ref()
                .map_or(Thumb::Broken, |(texture, natural)| {
                    Thumb::Ready(texture.id(), *natural)
                });
        }
        if !self.wanted.iter().any(|job| job.same(&key, bytes)) {
            self.wanted.push(Job {
                key,
                bytes: Arc::clone(bytes),
            });
        }
        Thumb::Waiting
    }

    /// End a frame: hand the workers what was asked for, in place of older requests.
    pub(crate) fn finish(&mut self, ctx: &Context) {
        self.evict();
        let wanted = std::mem::take(&mut self.wanted);
        if self.blocking {
            if wanted.is_empty() {
                return;
            }
            for job in wanted {
                let decoded = decode(&job);
                self.keep(ctx, &job, decoded);
            }
            ctx.request_repaint();
        } else if cfg!(target_arch = "wasm32") {
            self.decode_one(ctx, wanted);
        } else {
            self.hand_over(ctx, wanted);
        }
    }

    /// Forget the requests not started yet, because the window closed.
    pub(crate) fn stop(&mut self) {
        self.wanted.clear();
        lock(&self.shared).queue.clear();
    }

    fn decode_one(&mut self, ctx: &Context, wanted: Vec<Job>) {
        let now = ctx.input(|i| i.time);
        let more = wanted.len() > 1;
        let Some(job) = wanted.into_iter().next() else {
            return;
        };
        if now >= self.not_before {
            let decoded = decode(&job);
            let pixels = decoded.as_ref().map_or(0.0, |d| {
                f64::from(d.natural[0]) * f64::from(d.natural[1]) / 1_000_000.0
            });
            self.not_before = now + (pixels * PAUSE_SECONDS_PER_MEGAPIXEL).min(1.0);
            self.keep(ctx, &job, decoded);
            ctx.request_repaint();
            if !more {
                return;
            }
        }
        let wait = (self.not_before - now).clamp(0.0, 1.0);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
    }

    fn hand_over(&self, ctx: &Context, wanted: Vec<Job>) {
        let mut spawn = 0;
        {
            let mut shared = lock(&self.shared);
            let queue: VecDeque<Job> = wanted
                .into_iter()
                .filter(|job| {
                    !shared
                        .in_flight
                        .iter()
                        .any(|(key, bytes)| job.same(key, bytes))
                        && !shared.done.iter().any(|(d, _)| job.same(&d.key, &d.bytes))
                })
                .collect();
            shared.queue = queue;
            while shared.workers < MAX_WORKERS && spawn < shared.queue.len() {
                shared.workers += 1;
                spawn += 1;
            }
        }
        for _ in 0..spawn {
            let shared = Arc::clone(&self.shared);
            let ctx = ctx.clone();
            let started = std::thread::Builder::new()
                .name("media-thumbnails".to_owned())
                .spawn(move || work(&shared, &ctx));
            if started.is_err() {
                let mut shared = lock(&self.shared);
                shared.workers = shared.workers.saturating_sub(1);
            }
        }
    }

    fn keep(&mut self, ctx: &Context, job: &Job, decoded: Option<Decoded>) {
        let picture = decoded.map(|decoded| {
            let name = format!("media-thumb:{}:{}", job.key.max_px, job.key.src);
            (
                ctx.load_texture(name, decoded.image, TextureOptions::LINEAR),
                decoded.natural,
            )
        });
        self.entries.insert(
            job.key.clone(),
            Entry {
                bytes: Arc::downgrade(&job.bytes),
                picture,
                last_used: self.frame,
            },
        );
    }

    /// Drop the pictures of files that are gone, then the least recently drawn ones.
    fn evict(&mut self) {
        let frame = self.frame;
        self.entries.retain(|key, entry| {
            entry.bytes.strong_count() > 0
                // Only the preview on screen is worth its size.
                && (key.max_px <= THUMB_PX || entry.last_used == frame)
        });
        if self.entries.len() <= MAX_KEPT {
            return;
        }
        let mut old: Vec<(u64, Key)> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.last_used != frame)
            .map(|(key, entry)| (entry.last_used, key.clone()))
            .collect();
        old.sort_by_key(|(used, _)| *used);
        let extra = self.entries.len() - MAX_KEPT;
        for (_, key) in old.into_iter().take(extra) {
            self.entries.remove(&key);
        }
    }
}

/// A worker: decode until nothing is asked for, then end.
fn work(shared: &Mutex<Shared>, ctx: &Context) {
    loop {
        let job = {
            let mut shared = lock(shared);
            let Some(job) = shared.queue.pop_front() else {
                shared.workers = shared.workers.saturating_sub(1);
                return;
            };
            shared
                .in_flight
                .push((job.key.clone(), Arc::clone(&job.bytes)));
            job
        };
        // A decoder that panics on a damaged file must not take the worker with it.
        let decoded =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| decode(&job))).unwrap_or(None);
        {
            let mut shared = lock(shared);
            shared
                .in_flight
                .retain(|(key, bytes)| !job.same(key, bytes));
            shared.done.push((job, decoded));
        }
        ctx.request_repaint();
    }
}

fn decode(job: &Job) -> Option<Decoded> {
    let limits = Limits::default();
    let max = job.key.max_px;
    let (image, natural) = if is_svg(&job.key.src) {
        let (width, height) = coursecraft_media::svg_natural_size(&job.bytes)?;
        if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
            return None;
        }
        let scale = max as f32 / width.max(height);
        let target = (
            ((width * scale).round() as u32).clamp(1, max),
            ((height * scale).round() as u32).clamp(1, max),
        );
        let image = coursecraft_media::decode_svg(&job.bytes, target, &limits).ok()?;
        let natural = [
            (width.round() as u32).max(1),
            (height.round() as u32).max(1),
        ];
        (image, natural)
    } else {
        coursecraft_media::decode_image_fitted(&job.bytes, Some((max, max)), &limits).ok()?
    };
    let size = [image.width as usize, image.height as usize];
    if image.pixels.len() != size[0].saturating_mul(size[1]).saturating_mul(4) {
        return None;
    }
    Some(Decoded {
        image: ColorImage::from_rgba_unmultiplied(size, &image.pixels),
        natural,
    })
}

/// Whether `src` is a vector picture, which stays sharp at any size.
pub(crate) fn is_svg(src: &str) -> bool {
    let lower = src.to_ascii_lowercase();
    lower.ends_with(".svg") || lower.ends_with(".svgz")
}
