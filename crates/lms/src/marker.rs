//! Reading the package marker that names a course's reporting standard.
//!
//! A missing `coursecraft-package.json` means SCORM 1.2. Anything that cannot
//! be understood also falls back to SCORM 1.2, with one warning for the host to
//! log. The marker never contains learner data, so warnings may quote the id.

use coursecraft_scorm::Standard;
use coursecraft_xapi::Flavor;

/// The reporting standard a package declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportingStandard {
    /// SCORM 1.2 or SCORM 2004.
    Scorm(Standard),
    /// cmi5 or plain xAPI.
    Xapi(Flavor),
    /// LTI 1.3 through the CourseCraft LTI server.
    Lti,
    /// Standalone web hosting with no LMS reporting.
    Web,
}

pub use coursecraft_xapi::STANDARD_META_NAME;

/// The reporting standard named by a standard id (`scorm12`, `scorm2004`, `cmi5`,
/// `xapi`, `lti`, `web`, `review`), or `None` for an unknown id. `review`
/// reports nothing, like `web`: a review copy is played from a local file
/// with no LMS behind it (the reviewer UI keys off the data embedded in
/// the review page, not off this id).
#[must_use]
pub fn reporting_from_id(id: &str) -> Option<ReportingStandard> {
    if let Some(standard) = Standard::from_id(id) {
        return Some(ReportingStandard::Scorm(standard));
    }
    if let Some(flavor) = Flavor::from_id(id) {
        return Some(ReportingStandard::Xapi(flavor));
    }
    match id {
        "lti" => Some(ReportingStandard::Lti),
        "web" | "review" => Some(ReportingStandard::Web),
        _ => None,
    }
}

/// The standard the launch page's `<meta>` states, if it is a known id.
#[must_use]
pub fn reporting_from_meta(content: Option<&str>) -> Option<ReportingStandard> {
    reporting_from_id(content?.trim())
}

/// Resolve the standard from the launch page's meta tag first, then from the
/// fetched marker text. A usable meta wins and the marker is not consulted.
#[must_use]
pub fn resolve_reporting(
    meta: Option<&str>,
    marker: Option<&str>,
) -> (ReportingStandard, Option<String>) {
    match reporting_from_meta(meta) {
        Some(standard) => (standard, None),
        None => reporting_from_marker(marker),
    }
}

/// Read the reporting standard from `coursecraft-package.json`.
///
/// A missing file means SCORM 1.2 without a warning. Bad JSON, a missing
/// string `standard` field or an unknown id means SCORM 1.2 with a warning
/// describing what was wrong.
#[must_use]
pub fn reporting_from_marker(text: Option<&str>) -> (ReportingStandard, Option<String>) {
    let Some(text) = text else {
        return (ReportingStandard::Scorm(Standard::Scorm12), None);
    };
    let parsed = match serde_json::from_str::<serde_json::Value>(text) {
        Ok(value) => value,
        Err(err) => {
            return (
                ReportingStandard::Scorm(Standard::Scorm12),
                Some(format!("coursecraft-package.json is not valid JSON: {err}")),
            );
        }
    };
    let Some(id) = parsed.get("standard").and_then(serde_json::Value::as_str) else {
        return (
            ReportingStandard::Scorm(Standard::Scorm12),
            Some("coursecraft-package.json has no string standard; assuming scorm12".into()),
        );
    };
    if let Some(standard) = reporting_from_id(id) {
        return (standard, None);
    }
    (
        ReportingStandard::Scorm(Standard::Scorm12),
        Some(format!(
            "unknown coursecraft-package.json standard {id:?}; assuming scorm12"
        )),
    )
}
