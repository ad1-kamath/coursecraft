//! Objects of one published layer (M78 Task 4: kinds, text, pictures, media; Task 5: timeline,
//! states and animations). Until those tasks land, layers come back empty.

use serde_json::Value;

use super::course::Build;

/// The course objects of one published layer (`slidelayer`), bottom to top.
///
/// Called once per layer, base layer first, after every layer id of the slide is claimed in
/// `b.at` (so a published layer id already maps to its course id). Objects claim their ids
/// with `b.at.claim`, keep media with `b.keep_asset`, count what they leave out with
/// `b.at.left_out`, and stop at `limits::MAX_OBJECTS_PER_SLIDE`.
pub(crate) fn layer_objects(_b: &mut Build<'_, '_>, _layer: &Value) -> Vec<Value> {
    Vec::new()
}
