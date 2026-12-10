//! Tests for reading `coursecraft-package.json`.

use coursecraft_scorm::Standard;
use coursecraft_xapi::Flavor;

use crate::marker::{ReportingStandard, reporting_from_marker};

#[test]
fn missing_marker_is_scorm12_without_warning() {
    let (standard, warning) = reporting_from_marker(None);
    assert_eq!(standard, ReportingStandard::Scorm(Standard::Scorm12));
    assert!(warning.is_none());
}

#[test]
fn scorm12_marker_is_read() {
    let (standard, warning) = reporting_from_marker(Some(r#"{"standard":"scorm12"}"#));
    assert_eq!(standard, ReportingStandard::Scorm(Standard::Scorm12));
    assert!(warning.is_none());
}

#[test]
fn scorm2004_marker_is_read() {
    let (standard, warning) = reporting_from_marker(Some(r#"{"standard":"scorm2004"}"#));
    assert_eq!(standard, ReportingStandard::Scorm(Standard::Scorm2004));
    assert!(warning.is_none());
}

#[test]
fn cmi5_marker_is_read() {
    let (standard, warning) = reporting_from_marker(Some(r#"{"standard":"cmi5"}"#));
    assert_eq!(standard, ReportingStandard::Xapi(Flavor::Cmi5));
    assert!(warning.is_none());
}

#[test]
fn xapi_marker_is_read() {
    let (standard, warning) = reporting_from_marker(Some(r#"{"standard":"xapi"}"#));
    assert_eq!(standard, ReportingStandard::Xapi(Flavor::Xapi));
    assert!(warning.is_none());
}

#[test]
fn lti_marker_is_read() {
    let (standard, warning) = reporting_from_marker(Some(r#"{"standard":"lti"}"#));
    assert_eq!(standard, ReportingStandard::Lti);
    assert!(warning.is_none());
}

#[test]
fn web_marker_is_read() {
    let (standard, warning) = reporting_from_marker(Some(r#"{"standard":"web"}"#));
    assert_eq!(standard, ReportingStandard::Web);
    assert!(warning.is_none());
}

#[test]
fn bad_json_falls_back_with_warning() {
    let (standard, warning) = reporting_from_marker(Some("{not json"));
    assert_eq!(standard, ReportingStandard::Scorm(Standard::Scorm12));
    assert!(
        warning
            .as_deref()
            .is_some_and(|text| text.contains("not valid JSON"))
    );
}

#[test]
fn missing_standard_falls_back_with_warning() {
    let (standard, warning) = reporting_from_marker(Some(r#"{"other":true}"#));
    assert_eq!(standard, ReportingStandard::Scorm(Standard::Scorm12));
    assert!(
        warning
            .as_deref()
            .is_some_and(|text| text.contains("no string standard"))
    );
}

#[test]
fn non_string_standard_falls_back_with_warning() {
    let (standard, warning) = reporting_from_marker(Some(r#"{"standard":2004}"#));
    assert_eq!(standard, ReportingStandard::Scorm(Standard::Scorm12));
    assert!(
        warning
            .as_deref()
            .is_some_and(|text| text.contains("no string standard"))
    );
}

#[test]
fn unknown_standard_falls_back_with_warning() {
    let (standard, warning) = reporting_from_marker(Some(r#"{"standard":"scorm1.2"}"#));
    assert_eq!(standard, ReportingStandard::Scorm(Standard::Scorm12));
    assert!(
        warning
            .as_deref()
            .is_some_and(|text| text.contains("unknown"))
    );
}

#[test]
fn m89_meta_names_the_standard_and_wins_over_the_marker() {
    use crate::marker::{reporting_from_id, resolve_reporting};

    assert_eq!(
        reporting_from_id("scorm2004"),
        Some(ReportingStandard::Scorm(Standard::Scorm2004))
    );
    assert_eq!(reporting_from_id("nope"), None);
    // A usable meta decides, with no warning, whatever the marker says.
    let (standard, warning) = resolve_reporting(Some("cmi5"), Some(r#"{"standard":"web"}"#));
    assert_eq!(standard, ReportingStandard::Xapi(Flavor::Cmi5));
    assert!(warning.is_none());
    // A failed marker fetch no longer means SCORM 1.2 when the meta is there.
    let (standard, warning) = resolve_reporting(Some(" scorm2004 "), None);
    assert_eq!(standard, ReportingStandard::Scorm(Standard::Scorm2004));
    assert!(warning.is_none());
    // No meta, or an unknown one: the marker decides, as before.
    let (standard, _) = resolve_reporting(None, Some(r#"{"standard":"lti"}"#));
    assert_eq!(standard, ReportingStandard::Lti);
    let (standard, _) = resolve_reporting(Some("mystery"), Some(r#"{"standard":"web"}"#));
    assert_eq!(standard, ReportingStandard::Web);
    let (standard, warning) = resolve_reporting(None, None);
    assert_eq!(standard, ReportingStandard::Scorm(Standard::Scorm12));
    assert!(warning.is_none());
}
