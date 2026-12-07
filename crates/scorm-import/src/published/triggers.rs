//! Triggers of a published slide (M78 Task 6: events, action groups, conditions). Until that
//! task lands, slides and layers come back with no triggers.

use serde_json::Value;

use super::course::Build;

/// The base-layer triggers made from the slide's own `events[]` (slide-level events live on
/// the slide file, not on the base layer) and its `actionGroups`. `scene` is the scene record,
/// for `_parent.<slide>` targets. Called after every layer's objects are built, so `b.at.ids`
/// maps every published object, group and layer id of the slide; `b.slide_ids` maps slides.
pub(crate) fn slide_triggers(_b: &mut Build<'_, '_>, _scene: &Value, _file: &Value) -> Vec<Value> {
    Vec::new()
}

/// The triggers made from one layer's events and its objects' events. Called for the base
/// layer (its triggers join the slide's) and then for each other layer.
pub(crate) fn layer_triggers(_b: &mut Build<'_, '_>, _layer: &Value) -> Vec<Value> {
    Vec::new()
}
