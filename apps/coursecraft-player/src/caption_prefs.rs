//! The learner's own caption size and background choice, kept in the browser
//! (`localStorage`, one entry per course id). It never goes to an LMS and never
//! enters the course. The desktop player keeps the choice for the session only.

#[cfg(target_arch = "wasm32")]
use coursecraft_course::CaptionPrefs;

/// Storage key for one course's caption choice.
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

#[cfg(test)]
mod tests {
    use super::*;
    use coursecraft_course::{CaptionBackground, CaptionPrefs, CaptionSize};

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
