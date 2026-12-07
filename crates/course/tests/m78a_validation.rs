//! M78 step 1: validation gaps found by the Savant audit.

use coursecraft_course::{Course, Severity};

fn choice_course(ids: [&str; 2]) -> Course {
    Course::from_json(&format!(
        r#"{{"schema_version":1,"id":"c","title":"T","scenes":[{{"id":"sc","title":"S","slides":[
        {{"id":"s","title":"S","question":{{"kind":"multiple_choice","prompt":"P","points":10,"attempts":1,
        "choices":[{{"id":"{}","text":"A","correct":true}},{{"id":"{}","text":"B"}}]}}}}]}}]}}"#,
        ids[0], ids[1]
    ))
    .expect("json")
}

fn error_count(c: &Course) -> usize {
    c.validate()
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .count()
}

#[test]
fn an_empty_choice_id_is_rejected() {
    assert_eq!(error_count(&choice_course(["a", "b"])), 0);
    assert!(error_count(&choice_course(["", "b"])) > 0);
    assert!(error_count(&choice_course(["a b", "b"])) > 0);
}
