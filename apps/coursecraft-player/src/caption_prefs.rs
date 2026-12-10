//! The learner's own caption size and background choice, kept in the browser
//! (`localStorage`, one entry per course id). It never goes to an LMS and never
//! enters the course. The desktop player keeps them in one small JSON file in
//! the user's config folder, a map from course id to choice.

use coursecraft_course::CaptionPrefs;

/// Storage key for one course's caption choice in the browser.
#[cfg(any(target_arch = "wasm32", test))]
#[must_use]
pub fn storage_key(course_id: &str) -> String {
    format!("coursecraft:captions:{course_id}")
}

/// Read the saved choice for `course_id`; anything missing or unreadable is the
/// default choice.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn load(course_id: &str) -> CaptionPrefs {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(&storage_key(course_id)).ok().flatten())
        .map(|text| CaptionPrefs::from_storage(&text))
        .unwrap_or_default()
}

/// Save the choice, or forget it when it is the default.
#[cfg(target_arch = "wasm32")]
pub fn save(course_id: &str, prefs: CaptionPrefs) {
    let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
        return;
    };
    let key = storage_key(course_id);
    match prefs.to_storage() {
        Some(text) => {
            let _ = storage.set_item(&key, &text);
        }
        None => {
            let _ = storage.remove_item(&key);
        }
    }
}

/// The largest prefs file read, in bytes. A bigger file is ignored.
#[cfg(not(target_arch = "wasm32"))]
const MAX_FILE_BYTES: u64 = 64 * 1024;

/// The most courses remembered; a new course is not saved once the file is full.
#[cfg(not(target_arch = "wasm32"))]
const MAX_COURSES: usize = 200;

/// The prefs file of the desktop player. `None` when no config folder is known
/// (and always in tests, which must not touch the user's folder).
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
#[must_use]
pub fn prefs_path() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let dir = if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support/CourseCraft"))
    } else if cfg!(target_os = "windows") {
        env("APPDATA").map(|a| a.join("CourseCraft"))
    } else {
        env("XDG_CONFIG_HOME")
            .map(|x| x.join("coursecraft"))
            .or_else(|| env("HOME").map(|h| h.join(".config/coursecraft")))
    }?;
    Some(dir.join("player-caption-prefs.json"))
}

/// See the non-test variant.
#[cfg(all(not(target_arch = "wasm32"), test))]
#[must_use]
pub fn prefs_path() -> Option<std::path::PathBuf> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
type PrefsMap = std::collections::BTreeMap<String, CaptionPrefs>;

/// The whole file; missing, oversized or unreadable is empty.
#[cfg(not(target_arch = "wasm32"))]
fn read_map(path: &std::path::Path) -> PrefsMap {
    let Ok(meta) = std::fs::metadata(path) else {
        return PrefsMap::new();
    };
    if meta.len() > MAX_FILE_BYTES {
        return PrefsMap::new();
    }
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Read the saved choice for `course_id` from `path`; anything missing or
/// unreadable is the default choice.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn load_from(path: &std::path::Path, course_id: &str) -> CaptionPrefs {
    read_map(path).get(course_id).copied().unwrap_or_default()
}

/// Save the choice for `course_id` into `path`, or forget it when it is the
/// default. Write errors are ignored: the choice then lasts the session only.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_to(path: &std::path::Path, course_id: &str, prefs: CaptionPrefs) {
    let mut map = read_map(path);
    if prefs == CaptionPrefs::default() {
        if map.remove(course_id).is_none() {
            return;
        }
    } else if map.contains_key(course_id) || map.len() < MAX_COURSES {
        map.insert(course_id.to_owned(), prefs);
    } else {
        return;
    }
    let Ok(text) = serde_json::to_string(&map) else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, text);
}

/// Read the saved choice for `course_id` from the user's config folder.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn load(course_id: &str) -> CaptionPrefs {
    prefs_path().map_or_else(CaptionPrefs::default, |p| load_from(&p, course_id))
}

/// Save the choice into the user's config folder.
#[cfg(not(target_arch = "wasm32"))]
pub fn save(course_id: &str, prefs: CaptionPrefs) {
    if let Some(path) = prefs_path() {
        save_to(&path, course_id, prefs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use coursecraft_course::{CaptionBackground, CaptionPrefs, CaptionSize};

    #[test]
    fn the_desktop_file_keeps_a_choice_per_course_and_forgets_the_default() {
        let dir = std::env::temp_dir().join(format!("cc-captions-{}", std::process::id()));
        let path = dir.join("nested").join("prefs.json");
        let big = CaptionPrefs {
            size: CaptionSize::ExtraLarge,
            background: CaptionBackground::Solid,
        };
        let other = CaptionPrefs {
            size: CaptionSize::Small,
            background: CaptionBackground::None,
        };
        assert_eq!(load_from(&path, "a"), CaptionPrefs::default());
        save_to(&path, "a", big);
        save_to(&path, "b", other);
        assert_eq!(load_from(&path, "a"), big);
        assert_eq!(load_from(&path, "b"), other);
        save_to(&path, "a", CaptionPrefs::default());
        assert_eq!(load_from(&path, "a"), CaptionPrefs::default());
        assert_eq!(load_from(&path, "b"), other, "the other course is kept");
        // A bad or oversized file reads as the default and never panics.
        std::fs::write(&path, "not json").expect("write");
        assert_eq!(load_from(&path, "b"), CaptionPrefs::default());
        std::fs::write(&path, vec![b' '; (MAX_FILE_BYTES + 1) as usize]).expect("write");
        assert_eq!(load_from(&path, "b"), CaptionPrefs::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keys_are_per_course_and_never_share_the_resume_key() {
        assert_eq!(storage_key("abc"), "coursecraft:captions:abc");
        assert_ne!(storage_key("a"), storage_key("b"));
        assert!(!storage_key("abc").starts_with("coursecraft:resume:"));
    }

    #[test]
    fn a_saved_choice_reads_back_and_the_default_stores_nothing() {
        let prefs = CaptionPrefs {
            size: CaptionSize::ExtraLarge,
            background: CaptionBackground::Solid,
        };
        let text = prefs.to_storage().unwrap_or_default();
        assert_eq!(CaptionPrefs::from_storage(&text), prefs);
        assert_eq!(CaptionPrefs::default().to_storage(), None);
    }
}
