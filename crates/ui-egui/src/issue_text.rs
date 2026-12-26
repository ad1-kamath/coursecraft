//! What the problem lists of the editor say. Checks name objects by id, which is what the CLI,
//! MCP and the course report want; here the same objects go by the names the rest of the editor
//! uses ([`crate::object_names`]).

use coursecraft_course::issue_path::format_issue_path_with;
use coursecraft_course::{Course, Slide};

/// Where the problem at `path` is, for people.
#[must_use]
pub fn format_issue_path(course: &Course, path: &str) -> String {
    format_issue_path_with(course, path, &|slide, object| {
        crate::triggers::object_name(slide, &object.id)
    })
}

/// Words before a quoted name that is not an object: a state or a cue may be called like one.
const OTHER_THINGS: [&str; 6] = ["state", "variable", "choice", "cue", "path", "scene"];

/// `message` with the quoted ids of `slide` and of its objects and layers replaced by what the
/// editor calls them. Anything else in quotes stays as it is.
#[must_use]
pub fn message_for_people(slide: Option<&Slide>, message: &str) -> String {
    let Some(slide) = slide else {
        return message.to_owned();
    };
    let mut out = String::with_capacity(message.len());
    // Odd parts are inside quotes, when the last quote is closed.
    let mut parts = message.split('"').peekable();
    let mut quoted = false;
    while let Some(part) = parts.next() {
        let closed = parts.peek().is_some();
        if quoted && closed {
            out.push_str(&quoted_name(slide, &out, part).unwrap_or_else(|| part.to_owned()));
        } else {
            out.push_str(part);
        }
        if closed {
            out.push('"');
        }
        quoted = !quoted;
    }
    out
}

fn quoted_name(slide: &Slide, before: &str, id: &str) -> Option<String> {
    let word = before
        .trim_end_matches('"')
        .split_whitespace()
        .next_back()
        .unwrap_or_default()
        .to_lowercase();
    if OTHER_THINGS.contains(&word.as_str()) {
        return None;
    }
    if word == "slide" {
        return (slide.id == id && !slide.title.trim().is_empty())
            .then(|| slide.title.trim().to_owned());
    }
    if word == "layer" {
        return slide
            .layer(id)
            .map(|layer| layer.name.trim().to_owned())
            .filter(|name| !name.is_empty());
    }
    crate::object_names::display_name(slide, id)
        .or_else(|| crate::object_names::group_display_name(slide, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn course() -> Course {
        Course::from_json(
            &serde_json::json!({
                "schema_version": 1,
                "id": "names",
                "title": "Names",
                "slide_size": { "w": 1280, "h": 720 },
                "scenes": [{ "id": "scene1", "title": "Scene", "slides": [{
                    "id": "s1",
                    "title": "First",
                    "duration_ms": 5000,
                    "objects": [
                        { "id": "obj1", "kind": { "type": "button", "label": "Send" },
                          "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 } },
                        { "id": "obj2", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                          "frame": { "x": 0.0, "y": 50.0, "w": 100.0, "h": 40.0 } }
                    ]
                }] }]
            })
            .to_string(),
        )
        .expect("course")
    }

    #[test]
    fn places_and_messages_use_the_names_of_the_editor() {
        let course = course();
        assert_eq!(
            format_issue_path(&course, "/scenes/0/slides/0/objects/0"),
            "Slide 1 (First) › Send"
        );
        assert_eq!(
            format_issue_path(&course, "/scenes/0/slides/0/objects/1"),
            "Slide 1 (First) › Shape 1"
        );
        // The CLI, MCP and the course report keep the id.
        assert_eq!(
            coursecraft_course::issue_path::format_issue_path(
                &course,
                "/scenes/0/slides/0/objects/1"
            ),
            "Slide 1 (First) › obj2"
        );
        let slide = course.slide("s1");
        assert_eq!(
            message_for_people(slide, "drag target \"obj2\" is not on slide \"s1\""),
            "drag target \"Shape 1\" is not on slide \"First\""
        );
    }

    #[test]
    fn other_quoted_text_stays_as_it_is() {
        let course = course();
        let slide = course.slide("s1");
        for message in [
            "state \"obj1\" is not defined",
            "object \"gone\" does not exist",
            "an unclosed \"obj1",
            "no quotes at all",
        ] {
            assert_eq!(message_for_people(slide, message), message);
        }
    }
}
