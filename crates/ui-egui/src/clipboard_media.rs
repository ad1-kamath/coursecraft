//! Media files carried by the editor clipboard.
//!
//! Copied objects and slides point at media by key (`src`). Pasting them into
//! another project, often running in another CourseCraft window, needs the
//! files too. The payload lists every file the copy uses with its length and a
//! content hash. The bytes travel one of two ways:
//!
//! - through a [`ClipboardMediaStash`] the host shell provides (the desktop
//!   app keeps them in a temporary folder), so the clipboard text stays small;
//! - inline as base64 when there is no stash, up to [`MAX_INLINE_MEDIA_BYTES`].
//!
//! On paste, a file the destination already has with the same bytes is reused.
//! A missing one is added; a name taken by other bytes gets a fresh name and
//! the pasted objects are pointed at it.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use base64::Engine as _;
use coursecraft_course::{MediaRole, Object, Slide};

use crate::Editor;

/// Where the host keeps clipboard media between copy and paste, across windows.
///
/// Keys come from [`stash_key`] and are checked with [`is_stash_key`] before
/// use; an implementation must still treat them as untrusted text.
pub trait ClipboardMediaStash: Send + Sync {
    /// Called once before a batch of [`Self::put`] calls for one copy.
    fn begin_batch(&self) {}
    /// Called once after a batch of [`Self::put`] calls for one copy.
    fn end_batch(&self) {}
    /// Keep `bytes` under `key`. `false` when they could not be kept.
    fn put(&self, key: &str, bytes: &[u8]) -> bool;
    /// The bytes kept under `key`, refusing anything longer than `max_len`.
    fn get(&self, key: &str, max_len: usize) -> Option<Vec<u8>>;
}

/// Most media bytes written inline into the clipboard text, in total.
pub const MAX_INLINE_MEDIA_BYTES: usize = 8 * 1024 * 1024;

/// Most media entries read from one payload.
pub const MAX_CLIP_MEDIA_ENTRIES: usize = 4096;

/// One media file used by a clipboard payload.
#[derive(Debug, Clone)]
pub struct ClipMedia {
    /// The media key the copied objects use.
    pub src: String,
    /// Length of the file in bytes.
    pub len: u64,
    /// [`content_hash`] of the file: SHA-256, lowercase hex.
    pub hash: String,
    /// The bytes, when this process has them (copied here, or read inline).
    pub bytes: Option<Arc<[u8]>>,
    /// Whether the bytes were put in the stash under [`stash_key`].
    pub stashed: bool,
}

/// SHA-256 of `bytes` as 64 lowercase hex digits.
#[must_use]
pub fn content_hash(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    use std::fmt::Write as _;
    let digest = sha2::Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Whether `hash` looks like a [`content_hash`].
fn is_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// The stash key for a file with this hash and length: `<64 hex>-<decimal>`.
#[must_use]
pub fn stash_key(hash: &str, len: u64) -> String {
    format!("{hash}-{len}")
}

/// Whether `key` has the exact shape [`stash_key`] writes, so it can name a
/// file without reaching outside the stash.
#[must_use]
pub fn is_stash_key(key: &str) -> bool {
    let Some((hash, len)) = key.split_once('-') else {
        return false;
    };
    is_hash(hash) && !len.is_empty() && len.len() <= 20 && len.bytes().all(|b| b.is_ascii_digit())
}

impl ClipMedia {
    fn from_bytes(src: &str, bytes: &Arc<[u8]>) -> Self {
        Self {
            src: src.to_owned(),
            len: bytes.len() as u64,
            hash: content_hash(bytes),
            bytes: Some(Arc::clone(bytes)),
            stashed: false,
        }
    }

    fn key(&self) -> String {
        stash_key(&self.hash, self.len)
    }

    /// Whether `bytes` are this file.
    fn matches(&self, bytes: &[u8]) -> bool {
        bytes.len() as u64 == self.len && content_hash(bytes) == self.hash
    }
}

/// Media keys and `web/<dir>/` prefixes referenced by `visit`.
fn collect_refs(
    visit: impl FnOnce(&mut dyn FnMut(coursecraft_course::MediaRef<'_>)),
) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
    let mut keys = BTreeSet::new();
    let mut folders = BTreeSet::new();
    let mut recordings = BTreeSet::new();
    visit(&mut |r| {
        if r.role == MediaRole::WebFolder {
            let trimmed = r.src.trim_end_matches('/');
            if coursecraft_course::is_valid_web_folder_path(trimmed) {
                folders.insert(format!("{trimmed}/"));
            }
        } else if !r.src.is_empty() {
            keys.insert(r.src.to_owned());
            if matches!(r.role, MediaRole::Audio | MediaRole::Video)
                && coursecraft_course::transcript_sidecar_src(r.src).is_some()
            {
                recordings.insert(r.src.to_owned());
            }
        }
    });
    (keys, folders, recordings)
}

/// Media keys used by `visit`, with every file under a used web folder.
fn collect(
    editor: &Editor,
    visit: impl FnOnce(&mut dyn FnMut(coursecraft_course::MediaRef<'_>)),
) -> Vec<ClipMedia> {
    let (mut keys, folders, recordings) = collect_refs(visit);
    keys.extend(
        recordings
            .iter()
            .filter_map(|src| coursecraft_course::transcript_sidecar_src(src)),
    );
    editor
        .media
        .iter()
        .filter(|(src, _)| keys.contains(src) || folders.iter().any(|p| src.starts_with(p)))
        .map(|(src, bytes)| ClipMedia::from_bytes(src, bytes))
        .collect()
}

/// The media files `objects` use, with their bytes.
#[must_use]
pub fn for_objects(editor: &Editor, objects: &[Object]) -> Vec<ClipMedia> {
    collect(editor, |visit| {
        for object in objects {
            coursecraft_course::visit_object_media(object, visit);
        }
    })
}

/// The media files `slides` use, with their bytes.
#[must_use]
pub fn for_slides(editor: &Editor, slides: &[Slide]) -> Vec<ClipMedia> {
    collect(editor, |visit| {
        for slide in slides {
            coursecraft_course::visit_slide_media(slide, visit);
        }
    })
}

/// Put every file that has its bytes in `stash`, marking the ones kept.
pub fn stash_all(media: &mut [ClipMedia], stash: &dyn ClipboardMediaStash) {
    struct BatchGuard<'a>(&'a dyn ClipboardMediaStash);
    impl Drop for BatchGuard<'_> {
        fn drop(&mut self) {
            self.0.end_batch();
        }
    }
    stash.begin_batch();
    let _guard = BatchGuard(stash);
    for item in media {
        if let Some(bytes) = item.bytes.as_ref() {
            item.stashed = stash.put(&item.key(), bytes);
        }
    }
}

/// The JSON list written under `"media"` in the clipboard text.
#[must_use]
pub fn to_json(media: &[ClipMedia]) -> serde_json::Value {
    let mut inline_left = MAX_INLINE_MEDIA_BYTES;
    let items: Vec<serde_json::Value> = media
        .iter()
        .map(|item| {
            let mut entry = serde_json::json!({
                "src": item.src,
                "len": item.len,
                "hash": item.hash,
            });
            if item.stashed {
                entry["stash"] = serde_json::json!(item.key());
            } else if let Some(bytes) = item.bytes.as_ref()
                && bytes.len() <= inline_left
            {
                inline_left -= bytes.len();
                entry["data"] =
                    serde_json::json!(base64::engine::general_purpose::STANDARD.encode(bytes));
            }
            entry
        })
        .collect();
    serde_json::Value::Array(items)
}

/// Read the `"media"` list of a payload. Bad entries are dropped; inline bytes
/// that do not match their length and hash, or exceed [`MAX_INLINE_MEDIA_BYTES`],
/// are dropped too.
#[must_use]
pub fn from_json(value: Option<&serde_json::Value>) -> Vec<ClipMedia> {
    let Some(items) = value.and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    let mut inline_left = MAX_INLINE_MEDIA_BYTES;
    items
        .iter()
        .take(MAX_CLIP_MEDIA_ENTRIES)
        .filter_map(|entry| {
            let src = entry.get("src")?.as_str()?;
            if !coursecraft_course::is_safe_media_path(src) {
                return None;
            }
            let len = entry.get("len")?.as_u64()?;
            let hash = entry.get("hash")?.as_str()?;
            if !is_hash(hash) {
                return None;
            }
            let hash = hash.to_owned();
            let stashed = entry
                .get("stash")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|key| key == stash_key(&hash, len));
            let mut item = ClipMedia {
                src: src.to_owned(),
                len,
                hash,
                bytes: None,
                stashed,
            };
            if let Some(data) = entry.get("data").and_then(serde_json::Value::as_str)
                && let Ok(declared_len) = usize::try_from(len)
                && declared_len <= inline_left
                && data.len() <= declared_len.div_ceil(3).saturating_mul(4)
                && let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data)
                && item.matches(&bytes)
            {
                inline_left = inline_left.saturating_sub(bytes.len());
                item.bytes = Some(bytes.into());
            }
            Some(item)
        })
        .collect()
}

/// What [`bring_in_for_objects`] or [`bring_in_for_slides`] did.
#[derive(Debug, Default)]
pub struct Imported {
    /// Pasted keys that now go by another name in this project.
    pub renames: HashMap<String, String>,
    /// Files that were neither here nor readable from the payload.
    pub missing: usize,
    /// The media store length before, to undo the additions if the paste fails.
    pub media_len_before: usize,
    /// Whether any file was added.
    pub added: bool,
}

fn is_safe_portable_segment(seg: &str) -> bool {
    !seg.is_empty()
        && seg != "."
        && seg != ".."
        && !seg.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
}

fn is_safe_portable_path(path: &str) -> bool {
    !path.is_empty() && path.split('/').all(is_safe_portable_segment)
}

fn is_clean_single_segment(src: &str) -> bool {
    !src.is_empty()
        && src != "."
        && src != ".."
        && !src.starts_with('.')
        && !src.ends_with('.')
        && src
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn starts_with_ignore_ascii_case(haystack: &str, prefix: &str) -> bool {
    haystack
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

fn paths_collide_ci(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
        || (!b.is_empty()
            && starts_with_ignore_ascii_case(a, b)
            && a.as_bytes().get(b.len()) == Some(&b'/'))
        || (!a.is_empty()
            && starts_with_ignore_ascii_case(b, a)
            && b.as_bytes().get(a.len()) == Some(&b'/'))
}

fn has_case_or_prefix_collision(candidate: &str, existing: &[(String, Arc<[u8]>)]) -> bool {
    existing
        .iter()
        .any(|(name, _)| paths_collide_ci(candidate, name))
}

fn unique_sanitized_src(raw: &str, existing: &[(String, Arc<[u8]>)]) -> String {
    let candidate = crate::sanitize_media_src(raw, existing);
    if !has_case_or_prefix_collision(&candidate, existing) {
        return candidate;
    }
    let (stem, ext) = candidate.rsplit_once('.').unwrap_or((&candidate, "png"));
    let mut counter = 2usize;
    loop {
        let next = format!("{stem}-{counter}.{ext}");
        if !has_case_or_prefix_collision(&next, existing) {
            return next;
        }
        counter = counter.saturating_add(1);
    }
}

fn top_level_web_prefix(path: &str) -> Option<String> {
    if !starts_with_ignore_ascii_case(path, "web/") {
        return None;
    }
    let rest = path.get(4..)?;
    let first = rest.split('/').next()?;
    (!first.is_empty()).then(|| format!("web/{first}"))
}

fn web_folder_collides(
    candidate: &str,
    existing_media: &[(String, Arc<[u8]>)],
    course_folders: &[String],
) -> bool {
    has_case_or_prefix_collision(candidate, existing_media)
        || course_folders
            .iter()
            .any(|p| paths_collide_ci(candidate, p.trim_end_matches('/')))
        || existing_media
            .iter()
            .filter_map(|(name, _)| top_level_web_prefix(name))
            .any(|top| paths_collide_ci(candidate, &top))
}

fn unique_web_folder(
    base_folder: &str,
    existing_media: &[(String, Arc<[u8]>)],
    course_folders: &[String],
) -> String {
    let top_base = top_level_web_prefix(base_folder).unwrap_or_else(|| base_folder.to_owned());
    let mut counter = 2usize;
    loop {
        let candidate = format!("{top_base}-{counter}");
        if !web_folder_collides(&candidate, existing_media, course_folders) {
            return candidate;
        }
        counter = counter.saturating_add(1);
    }
}

fn resolve_item_bytes(
    item: &ClipMedia,
    stash: Option<&Arc<dyn ClipboardMediaStash>>,
    max_len: usize,
) -> Option<Arc<[u8]>> {
    item.bytes.clone().or_else(|| {
        if !item.stashed || usize::try_from(item.len).map_or(true, |len| len > max_len) {
            return None;
        }
        let stash = stash?;
        let bytes = stash.get(&item.key(), max_len)?;
        item.matches(&bytes).then(|| Arc::from(bytes))
    })
}

/// Add the media files referenced by `objects` that this project lacks.
pub fn bring_in_for_objects(
    editor: &mut Editor,
    media: &[ClipMedia],
    objects: &[Object],
) -> Imported {
    let (used_keys, used_folders, recordings) = collect_refs(|visit| {
        for object in objects {
            coursecraft_course::visit_object_media(object, visit);
        }
    });
    bring_in_used(editor, media, &used_keys, &used_folders, &recordings)
}

/// Add the media files referenced by `slides` that this project lacks.
pub fn bring_in_for_slides(editor: &mut Editor, media: &[ClipMedia], slides: &[Slide]) -> Imported {
    let (used_keys, used_folders, recordings) = collect_refs(|visit| {
        for slide in slides {
            coursecraft_course::visit_slide_media(slide, visit);
        }
    });
    bring_in_used(editor, media, &used_keys, &used_folders, &recordings)
}

/// Add a recording and its optional transcript as a pair. Only append media:
/// callers can roll back both files by truncating the store on command failure.
pub(crate) fn import_recording(
    editor: &mut Editor,
    src: &str,
    bytes: Arc<[u8]>,
    transcript: Option<Arc<[u8]>>,
) -> String {
    let compatible = |name: &str| {
        let Some(key) = coursecraft_course::transcript_sidecar_src(name) else {
            return false;
        };
        match &transcript {
            None => true,
            Some(incoming) => editor.media.get(&key).map_or_else(
                || !has_case_or_prefix_collision(&key, &editor.media),
                |old| old == incoming,
            ),
        }
    };
    let existing = editor
        .media
        .iter()
        .find(|(name, old)| name.eq_ignore_ascii_case(src) && old == &bytes && compatible(name))
        .or_else(|| {
            editor
                .media
                .iter()
                .find(|(name, old)| !name.starts_with("web/") && old == &bytes && compatible(name))
        })
        .map(|(name, _)| name.clone());
    let dest = if let Some(name) = existing {
        name
    } else {
        let free = |name: &str| {
            !has_case_or_prefix_collision(name, &editor.media)
                && coursecraft_course::transcript_sidecar_src(name)
                    .is_some_and(|key| !has_case_or_prefix_collision(&key, &editor.media))
        };
        let name = if is_safe_portable_path(src) && free(src) {
            src.to_owned()
        } else {
            let base = unique_sanitized_src(src, &editor.media);
            let (stem, ext) = base.rsplit_once('.').unwrap_or((&base, "wav"));
            let mut name = base.clone();
            let mut counter = 2usize;
            while !free(&name) {
                name = format!("{stem}-{counter}.{ext}");
                counter = counter.saturating_add(1);
            }
            name
        };
        editor.media.push(name.clone(), bytes);
        name
    };
    if let Some(transcript) = transcript
        && let Some(key) = coursecraft_course::transcript_sidecar_src(&dest)
        && !editor.media.contains(&key)
    {
        editor.media.push(key, transcript);
        editor.invalidate_transcript_cache(&dest);
    }
    dest
}

fn bring_in_used(
    editor: &mut Editor,
    media: &[ClipMedia],
    used_keys: &BTreeSet<String>,
    used_folders: &BTreeSet<String>,
    recordings: &BTreeSet<String>,
) -> Imported {
    let mut out = Imported {
        media_len_before: editor.media.len(),
        ..Imported::default()
    };
    let stash = editor.clipboard_stash.clone();
    let max_len = Editor::MAX_MEDIA_IMPORT_BYTES;

    let course_folders = crate::web_folder_prefixes(&editor.session.course);

    // Bring in referenced `web/<dir>/` folders as atomic units so a colliding
    // or nested folder is remapped as a whole rather than mixed into an existing one.
    for folder_prefix in used_folders {
        let folder_path = folder_prefix.trim_end_matches('/');
        if !is_safe_portable_path(folder_path) {
            out.missing += 1;
            continue;
        }
        let mut seen_in_folder = BTreeSet::new();
        let folder_items: Vec<&ClipMedia> = media
            .iter()
            .filter(|item| {
                item.src.starts_with(folder_prefix) && seen_in_folder.insert(item.src.as_str())
            })
            .collect();
        if folder_items.is_empty() {
            continue;
        }
        let is_nested = folder_path
            .strip_prefix("web/")
            .is_some_and(|rest| rest.contains('/'));
        let collides = web_folder_collides(folder_path, &editor.media, &course_folders);
        if collides
            && folder_items.iter().all(|item| {
                editor
                    .media
                    .get(&item.src)
                    .is_some_and(|existing| item.matches(existing))
            })
        {
            continue;
        }
        let target_prefix = if collides || is_nested {
            let dest_folder = unique_web_folder(folder_path, &editor.media, &course_folders);
            out.renames
                .insert(folder_path.to_owned(), dest_folder.clone());
            format!("{dest_folder}/")
        } else {
            folder_prefix.clone()
        };
        for item in folder_items {
            if !is_safe_portable_path(&item.src) {
                out.missing += 1;
                continue;
            }
            let Some(rel) = item.src.strip_prefix(folder_prefix) else {
                continue;
            };
            let dest = format!("{target_prefix}{rel}");
            if has_case_or_prefix_collision(&dest, &editor.media) {
                out.missing += 1;
                continue;
            }
            let Some(bytes) = resolve_item_bytes(item, stash.as_ref(), max_len) else {
                out.missing += 1;
                continue;
            };
            editor.media.push(dest, bytes);
            out.added = true;
        }
    }

    let mut seen_non_web = BTreeSet::new();
    for item in media {
        if used_folders.iter().any(|p| item.src.starts_with(p)) {
            continue;
        }
        if !used_keys.contains(&item.src) || !seen_non_web.insert(item.src.clone()) {
            continue;
        }
        if recordings.contains(&item.src) {
            let bytes = editor
                .media
                .iter()
                .find(|(_, bytes)| item.matches(bytes))
                .map(|(_, bytes)| bytes.clone())
                .or_else(|| resolve_item_bytes(item, stash.as_ref(), max_len));
            let Some(bytes) = bytes else {
                out.missing += 1;
                continue;
            };
            let sidecar = coursecraft_course::transcript_sidecar_src(&item.src)
                .and_then(|key| media.iter().find(|entry| entry.src == key))
                .and_then(|entry| {
                    resolve_item_bytes(
                        entry,
                        stash.as_ref(),
                        coursecraft_course::MAX_TRANSCRIPT_BYTES,
                    )
                });
            let before = editor.media.len();
            let dest = import_recording(editor, &item.src, bytes, sidecar);
            out.added |= editor.media.len() != before;
            if dest != item.src {
                out.renames.insert(item.src.clone(), dest);
            }
            continue;
        }
        if let Some(existing) = editor.media.get(&item.src)
            && item.matches(existing)
        {
            continue;
        }
        // The same bytes under another non-web name already here: point at those.
        if !item.src.starts_with("web/")
            && let Some(name) = editor
                .media
                .iter()
                .find(|(name, bytes)| !name.starts_with("web/") && item.matches(bytes))
                .map(|(name, _)| name.clone())
        {
            out.renames.insert(item.src.clone(), name);
            continue;
        }
        let Some(bytes) = resolve_item_bytes(item, stash.as_ref(), max_len) else {
            out.missing += 1;
            continue;
        };
        let dest_src = if is_clean_single_segment(&item.src)
            && !has_case_or_prefix_collision(&item.src, &editor.media)
        {
            item.src.clone()
        } else {
            let fresh = unique_sanitized_src(&item.src, &editor.media);
            out.renames.insert(item.src.clone(), fresh.clone());
            fresh
        };
        editor.media.push(dest_src, bytes);
        out.added = true;
    }
    out
}

/// Point `objects` at the renamed media keys.
pub fn rename_in_objects(objects: &mut [Object], renames: &HashMap<String, String>) {
    if renames.is_empty() {
        return;
    }
    for object in objects {
        crate::rewrite_object_media_srcs(object, renames);
    }
}

/// Point every object of `slides` at the renamed media keys.
pub fn rename_in_slides(slides: &mut [Slide], renames: &HashMap<String, String>) {
    if renames.is_empty() {
        return;
    }
    for slide in slides {
        crate::rewrite_slide_media_srcs(slide, renames);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stash_keys_round_trip_and_refuse_paths() {
        let hash = content_hash(b"abc");
        assert_eq!(
            hash,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let key = stash_key(&hash, 42);
        assert!(is_stash_key(&key));
        let upper = format!("{}-1", hash.to_ascii_uppercase());
        let slash = format!("{key}/x");
        let empty_len = format!("{hash}-");
        for bad in [
            "../etc/passwd",
            empty_len.as_str(),
            upper.as_str(),
            slash.as_str(),
            "deadbeef-1",
            "",
        ] {
            assert!(!is_stash_key(bad), "{bad}");
        }
    }

    #[test]
    fn inline_bytes_round_trip_and_bad_bytes_are_dropped() {
        let bytes: Arc<[u8]> = Arc::from(&b"picture"[..]);
        let media = vec![ClipMedia::from_bytes("a.png", &bytes)];
        let json = to_json(&media);
        let back = from_json(Some(&json));
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].bytes.as_deref(), Some(&b"picture"[..]));

        let mut tampered = json.clone();
        tampered[0]["data"] =
            serde_json::json!(base64::engine::general_purpose::STANDARD.encode(b"other!!"));
        let back = from_json(Some(&tampered));
        assert!(back[0].bytes.is_none());

        let mut unsafe_src = json;
        unsafe_src[0]["src"] = serde_json::json!("../a.png");
        assert!(from_json(Some(&unsafe_src)).is_empty());
    }

    #[test]
    fn from_json_rejects_oversized_base64_for_small_declared_len() {
        let big_payload = base64::engine::general_purpose::STANDARD.encode(b"123456789012");
        let json = serde_json::json!([{
            "src": "a.png",
            "len": 1,
            "hash": content_hash(b"1"),
            "data": big_payload,
        }]);
        let back = from_json(Some(&json));
        assert_eq!(back.len(), 1);
        assert!(back[0].bytes.is_none());
    }

    #[test]
    fn from_json_enforces_total_inline_budget() {
        let half_plus = vec![9u8; MAX_INLINE_MEDIA_BYTES / 2 + 1];
        let encoded = base64::engine::general_purpose::STANDARD.encode(&half_plus);
        let hash = content_hash(&half_plus);
        let json = serde_json::json!([
            { "src": "a.png", "len": half_plus.len(), "hash": hash, "data": encoded },
            { "src": "b.png", "len": half_plus.len(), "hash": hash, "data": encoded },
        ]);
        let back = from_json(Some(&json));
        assert_eq!(back.len(), 2);
        assert!(back[0].bytes.is_some());
        assert!(back[1].bytes.is_none());
    }

    #[test]
    fn inline_bytes_stop_at_the_cap() {
        let big: Arc<[u8]> = Arc::from(vec![7u8; MAX_INLINE_MEDIA_BYTES].into_boxed_slice());
        let small: Arc<[u8]> = Arc::from(&b"x"[..]);
        let media = vec![
            ClipMedia::from_bytes("big.png", &big),
            ClipMedia::from_bytes("small.png", &small),
        ];
        let json = to_json(&media);
        assert!(json[0].get("data").is_some());
        assert!(json[1].get("data").is_none());
    }
}

#[cfg(test)]
#[test]
fn m101_final_recording_dedup_respects_sidecar_identity() {
    let mut editor = Editor::new(coursecraft_engine::Session::blank("Test").course);
    let audio: Arc<[u8]> = Arc::from([1u8, 2, 3]);
    let timing_a: Arc<[u8]> = Arc::from(&b"first"[..]);
    let timing_b: Arc<[u8]> = Arc::from(&b"second"[..]);
    let first = import_recording(&mut editor, "n.wav", audio.clone(), None);
    assert_eq!(first, "n.wav");
    let reused = import_recording(&mut editor, "n.wav", audio.clone(), Some(timing_a.clone()));
    assert_eq!(reused, first);
    assert_eq!(editor.media.len(), 2);
    let reused = import_recording(&mut editor, "n.wav", audio.clone(), Some(timing_a.clone()));
    assert_eq!(reused, first);
    assert_eq!(editor.media.len(), 2);
    let renamed = import_recording(&mut editor, "n.wav", audio, Some(timing_b.clone()));
    assert_ne!(renamed, first);
    assert_eq!(editor.media.get("n.wav.transcript.json"), Some(&timing_a));
    assert_eq!(
        editor.media.get(&format!("{renamed}.transcript.json")),
        Some(&timing_b)
    );
}
