use crate::{Course, ExternalLrsSettings, LmsStatus, PublishSettings};

fn hello_json() -> &'static str {
    include_str!("../../../examples/hello-course/course.json")
}

#[test]
fn publish_settings_defaults_lms_status_to_auto_and_omits_from_json() {
    let settings: PublishSettings =
        serde_json::from_str(r#"{"standard":"scorm12"}"#).expect("deserialize");
    assert_eq!(settings.lms_status, LmsStatus::Auto);

    let json = serde_json::to_string(&settings).expect("serialize");
    assert!(
        !json.contains("lms_status"),
        "default Auto must be omitted from JSON: {json}"
    );
}

#[test]
fn publish_settings_round_trips_every_lms_status_variant() {
    let cases = [
        (LmsStatus::Auto, "auto"),
        (LmsStatus::AutoKeepCompleted, "auto_keep_completed"),
        (LmsStatus::PassedIncomplete, "passed_incomplete"),
        (LmsStatus::PassedFailed, "passed_failed"),
        (LmsStatus::CompletedIncomplete, "completed_incomplete"),
        (LmsStatus::CompletedFailed, "completed_failed"),
    ];

    for (variant, expected_name) in cases {
        let settings = PublishSettings {
            standard: "scorm12".to_string(),
            lms_status: variant,
            image_quality: None,
            output: None,
            external_lrs: None,
        };
        let json = serde_json::to_string(&settings).expect("serialize");
        if variant == LmsStatus::Auto {
            assert!(!json.contains("lms_status"));
        } else {
            assert!(
                json.contains(&format!(r#""lms_status":"{expected_name}""#)),
                "expected {expected_name} in {json}"
            );
        }
        let decoded: PublishSettings = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(decoded, settings);
    }
}

#[test]
fn old_course_json_without_lms_status_round_trips_unchanged() {
    let original = hello_json();
    let course = Course::from_json(original).expect("parse hello course");
    let reserialized = course.to_json().expect("serialize hello course");
    let reparsed = Course::from_json(&reserialized).expect("reparse hello course");
    assert_eq!(course, reparsed);
    assert!(
        !reserialized.contains("lms_status"),
        "hello-course without lms_status must not gain lms_status: {reserialized}"
    );
}

#[test]
fn old_image_quality_loads_as_custom_jpeg() {
    use coursecraft_codecs::{MaxSide, OutputQuality, PictureCodec, Preset};
    let settings: PublishSettings =
        serde_json::from_str(r#"{"standard":"scorm12","image_quality":60}"#).expect("load");
    assert_eq!(settings.output, None);
    let q = settings.effective_output();
    assert_eq!(q.preset, Preset::Custom);
    assert_eq!(q.pictures.codec, PictureCodec::Jpeg);
    assert_eq!(q.pictures.quality, 60);
    assert_eq!(q.pictures.max_side, MaxSide::Original);
    assert_eq!(q.video, OutputQuality::default().video);
    assert_eq!(q.audio, OutputQuality::default().audio);
}

#[test]
fn missing_output_is_original() {
    use coursecraft_codecs::{OutputQuality, Preset};
    let settings: PublishSettings =
        serde_json::from_str(r#"{"standard":"scorm12"}"#).expect("load");
    assert_eq!(settings.effective_output(), OutputQuality::default());
    assert_eq!(settings.effective_output().preset, Preset::Original);
    // A course saved with no publish settings at all stays Original too.
    let course = Course::from_json(hello_json()).expect("hello");
    assert!(course.editor.last_publish.is_none());
    assert_eq!(
        PublishSettings::default().effective_output(),
        OutputQuality::default()
    );
}

#[test]
fn output_omitted_when_none() {
    let settings = PublishSettings {
        standard: "web".to_string(),
        ..PublishSettings::default()
    };
    let json = serde_json::to_string(&settings).expect("serialize");
    assert!(!json.contains("output"), "{json}");
    assert!(!json.contains("image_quality"), "{json}");
}

#[test]
fn output_round_trips_and_wins_over_legacy_quality() {
    use coursecraft_codecs::{OutputQuality, Preset};
    let mut settings = PublishSettings {
        image_quality: Some(40),
        ..PublishSettings::new_course()
    };
    assert_eq!(
        settings.effective_output(),
        OutputQuality::preset(Preset::High),
        "output wins over the legacy quality"
    );
    settings.set_output(Some(OutputQuality::preset(Preset::Light)));
    assert_eq!(
        settings.image_quality, None,
        "setting output drops the legacy field"
    );
    let json = serde_json::to_string(&settings).expect("serialize");
    assert!(json.contains(r#""preset":"light""#), "{json}");
    assert!(!json.contains("image_quality"), "{json}");
    let back: PublishSettings = serde_json::from_str(&json).expect("reload");
    assert_eq!(back, settings);
    assert!(
        serde_json::from_str::<PublishSettings>(
            r#"{"standard":"web","output":{"preset":"high","pictures":{"codec":"jpeg","quality":90,"max_side":"original","typo":1},"video":{"codec":"original","quality":"high","max_height":null},"audio":{"codec":"original","bitrate_kbps":160,"channels":"keep","sample_rate":null}}}"#
        )
        .is_err(),
        "unknown fields inside output are refused"
    );
}

#[test]
fn m43_s4_validate_warns_on_invalid_external_lrs_url_or_empty_key() {
    let mut course = Course::from_json(hello_json()).expect("parse hello");
    let baseline_warnings = course
        .validate()
        .iter()
        .filter(|i| i.path == "/editor/last_publish/external_lrs")
        .count();
    assert_eq!(baseline_warnings, 0);

    // Invalid URL warns.
    course.editor.last_publish = Some(PublishSettings {
        standard: "scorm12".to_string(),
        external_lrs: Some(ExternalLrsSettings {
            enabled: true,
            endpoint: "ftp://bad.example.com/xapi".to_string(),
            key: "my-key".to_string(),
            secret: "my-secret".to_string(),
            activity_id_base: String::new(),
        }),
        ..PublishSettings::default()
    });
    let issues = course.validate();
    assert!(
        issues
            .iter()
            .any(|i| i.path == "/editor/last_publish/external_lrs"
                && i.severity == crate::validate::Severity::Warning),
        "expected external_lrs warning for invalid URL: {issues:#?}"
    );

    // Empty key warns.
    course.editor.last_publish = Some(PublishSettings {
        standard: "scorm12".to_string(),
        external_lrs: Some(ExternalLrsSettings {
            enabled: true,
            endpoint: "https://lrs.example.com/xapi/".to_string(),
            key: "   ".to_string(),
            secret: String::new(),
            activity_id_base: String::new(),
        }),
        ..PublishSettings::default()
    });
    let issues = course.validate();
    assert!(
        issues
            .iter()
            .any(|i| i.path == "/editor/last_publish/external_lrs"
                && i.severity == crate::validate::Severity::Warning),
        "expected external_lrs warning for empty key: {issues:#?}"
    );

    // Valid enabled config produces no warning.
    course.editor.last_publish = Some(PublishSettings {
        standard: "scorm12".to_string(),
        external_lrs: Some(ExternalLrsSettings {
            enabled: true,
            endpoint: "https://lrs.example.com/xapi/".to_string(),
            key: "write-only-key".to_string(),
            secret: "secret".to_string(),
            activity_id_base: "https://example.org/courses/1".to_string(),
        }),
        ..PublishSettings::default()
    });
    let issues = course.validate();
    assert!(
        !issues
            .iter()
            .any(|i| i.path == "/editor/last_publish/external_lrs"),
        "unexpected warning for valid external_lrs: {issues:#?}"
    );

    // Disabled with empty fields produces no warning.
    course.editor.last_publish = Some(PublishSettings {
        standard: "scorm12".to_string(),
        external_lrs: Some(ExternalLrsSettings::default()),
        ..PublishSettings::default()
    });
    let issues = course.validate();
    assert!(
        !issues
            .iter()
            .any(|i| i.path == "/editor/last_publish/external_lrs"),
        "unexpected warning for disabled external_lrs: {issues:#?}"
    );
}

#[test]
fn m43_s4_external_lrs_validation_rejects_control_chars_bad_brackets_and_empty_host_after_userinfo()
{
    for bad_endpoint in [
        "https://lrs.example.com/xapi/\r\n",
        "https://[unclosed",
        "https://[]/",
        "https://[::1]extra/xapi/",
        "https://user:pass@/",
        "https://@/",
    ] {
        let lrs = ExternalLrsSettings {
            enabled: true,
            endpoint: bad_endpoint.to_string(),
            key: "write-key".to_string(),
            secret: String::new(),
            activity_id_base: String::new(),
        };
        assert!(
            lrs.validation_problem().is_some(),
            "expected validation_problem for {bad_endpoint:?}"
        );
    }

    let valid_ipv6 = ExternalLrsSettings {
        enabled: true,
        endpoint: "https://[::1]:8080/xapi/".to_string(),
        key: "write-key".to_string(),
        secret: String::new(),
        activity_id_base: String::new(),
    };
    assert_eq!(valid_ipv6.validation_problem(), None);
}
