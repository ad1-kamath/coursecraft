//! M115: a translation file leaves out what the player already says.

#![allow(clippy::unwrap_used)]

use coursecraft_course::{Course, CourseLanguage};

use crate::xliff::translation_units;

#[test]
fn a_translation_file_holds_only_the_player_labels_to_translate() {
    let mut course =
        Course::from_json(include_str!("../../../examples/hello-course/course.json")).unwrap();
    course.strings.insert("submit".into(), "Send".into());
    for tag in ["es", "fi"] {
        course.languages.push(CourseLanguage::new(tag));
    }
    let labels = |tag: &str| {
        translation_units(&course, tag)
            .into_iter()
            .filter(|unit| unit.id.starts_with("chrome/"))
            .map(|unit| unit.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(labels("es"), ["chrome/submit"]);
    // No built-in labels in this language: the translator gets them all.
    assert!(labels("fi").len() > 100);
}
