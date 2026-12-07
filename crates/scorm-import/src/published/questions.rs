//! Questions, question banks and random draws of a published package (M78 Task 7). Until that
//! task lands, no slide gets a question, bank slides stay out of the course, and each scene's
//! draws are counted in a note.

use serde_json::Value;

use super::course::Build;

/// The question of a slide, from the record's `interactions[]` and the slide file's objects.
/// Called last for the slide, once its objects and triggers are built. `b.quiz_slides` lists
/// the slides the quiz refers to.
pub(crate) fn slide_question(
    _b: &mut Build<'_, '_>,
    _record: &Value,
    _file: &Value,
) -> Option<Value> {
    None
}

/// The random-draw slides of a scene (`slidedraws[]`), added after its slides. Task 7 makes one
/// slide with `draw: {bank, count}` per draw; it may place them by `slideNumberInScene` instead.
pub(crate) fn scene_draws(b: &mut Build<'_, '_>, scene: &Value) -> Vec<Value> {
    let draws = scene
        .get("slidedraws")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    if draws > 0 {
        b.note(format!(
            "{draws} random draws from a question bank were not rebuilt yet."
        ));
    }
    Vec::new()
}

/// The course's question banks, from `data.js` `slideBank.slides[]` and their slide files.
/// Called once, after every scene is built.
pub(crate) fn banks(_b: &mut Build<'_, '_>) -> Vec<Value> {
    Vec::new()
}
