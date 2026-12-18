//! Target-independent `CourseCraft` JavaScript bridge state and contract.
//!
//! Shared by both the published web player (`web_object.rs`) and the native
//! desktop player (`js_native.rs`) so `getVar`, `setVar`, `jump`, type checks,
//! non-finite rejection, the 1,024-call cap, and warning messages behave
//! identically on every host.

use std::collections::HashMap;

use coursecraft_course::{Course, ObjectKind, Value, ValueKind};
use coursecraft_logic::{Input, Player};

/// Maximum `setVar` / `jump` calls accepted from one `run_javascript` execution.
pub const MAX_JS_INPUTS: usize = 1024;

/// Pure Rust host state backing `CourseCraft.getVar`, `CourseCraft.setVar`, and
/// `CourseCraft.jump` for a single script execution.
#[derive(Debug, Clone)]
pub struct JsHostState {
    kinds: HashMap<String, ValueKind>,
    values: HashMap<String, Value>,
    inputs: Vec<Input>,
    warnings: Vec<String>,
    warned_cap: bool,
}

impl JsHostState {
    /// Snapshot user variables, built-in variables, and current-slide timer
    /// variables from `player`.
    #[must_use]
    pub fn from_player(player: &Player<'_>) -> Self {
        let course: &Course = player.course();
        let kinds: HashMap<String, ValueKind> = course
            .variables
            .iter()
            .map(|variable| (variable.name.clone(), variable.value.kind()))
            .collect();

        // `getVar` reads this snapshot: the user variables, the built-in ones
        // (`Course.Progress`, `Learner.Name`, ...) and the current slide's timers.
        let mut values: HashMap<String, Value> = HashMap::new();
        let mut names: Vec<String> = course.variables.iter().map(|v| v.name.clone()).collect();
        names.extend(
            coursecraft_course::BUILTINS
                .iter()
                .map(|b| b.name().to_owned()),
        );
        if let Some(slide) = player.current_slide() {
            for object in slide
                .objects
                .iter()
                .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
            {
                if matches!(object.kind, ObjectKind::Timer { .. }) {
                    names.push(coursecraft_course::timer_remaining_variable(&object.id));
                }
            }
        }
        for name in names {
            if let Some(value) = player.value(&name) {
                values.insert(name, value);
            }
        }

        Self::from_snapshot(kinds, values)
    }

    /// Build a bridge state from a pre-captured variable kind/value snapshot.
    #[must_use]
    pub fn from_snapshot(
        kinds: HashMap<String, ValueKind>,
        values: HashMap<String, Value>,
    ) -> Self {
        Self {
            kinds,
            values,
            inputs: Vec::new(),
            warnings: Vec::new(),
            warned_cap: false,
        }
    }

    /// Borrow the user-variable kind map and current value snapshot (for IPC).
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn snapshot(&self) -> (&HashMap<String, ValueKind>, &HashMap<String, Value>) {
        (&self.kinds, &self.values)
    }

    /// Look up a variable's current value in the snapshot (`CourseCraft.getVar`).
    #[must_use]
    pub fn get_var(&self, name: &str) -> Option<&Value> {
        self.values.get(name)
    }

    /// Look up a writable user variable's declared kind.
    #[must_use]
    pub fn var_kind(&self, name: &str) -> Option<ValueKind> {
        self.kinds.get(name).copied()
    }

    /// Validate and record a `CourseCraft.setVar(name, value)` call.
    pub fn set_var(&mut self, name: &str, value: Value) {
        let Some(&expected_kind) = self.kinds.get(name) else {
            self.warnings
                .push(format!("CourseCraft.setVar: no variable named '{name}'"));
            return;
        };
        let valid_value = match (&value, expected_kind) {
            (Value::Bool(_), ValueKind::Bool) | (Value::Text(_), ValueKind::Text) => true,
            (Value::Number(n), ValueKind::Number) => n.is_finite(),
            _ => false,
        };
        if !valid_value {
            self.set_var_invalid_value(name);
            return;
        }
        if self.push_capped_input(Input::SetVariable {
            variable: name.to_owned(),
            value: value.clone(),
        }) {
            self.values.insert(name.to_owned(), value);
        }
    }

    /// Record a warning for an unknown `CourseCraft.setVar` variable name.
    pub fn set_var_unknown(&mut self, name: &str) {
        self.warnings
            .push(format!("CourseCraft.setVar: no variable named '{name}'"));
    }

    /// Record a warning for a non-string `CourseCraft.setVar` variable name.
    pub fn set_var_invalid_name(&mut self) {
        self.warnings
            .push("CourseCraft.setVar: the variable name must be a string".to_owned());
    }

    /// Record a warning for a mismatched or non-finite `CourseCraft.setVar` value.
    pub fn set_var_invalid_value(&mut self, name: &str) {
        self.warnings.push(format!(
            "CourseCraft.setVar: '{name}' does not accept that value type"
        ));
    }

    /// Record a `CourseCraft.jump(slideId)` call.
    pub fn jump(&mut self, slide: String) {
        let _ = self.push_capped_input(Input::Jump { slide });
    }

    /// Record a warning for a non-string `CourseCraft.jump` slide id.
    pub fn jump_invalid_slide(&mut self) {
        self.warnings
            .push("CourseCraft.jump: the slide id must be a string".to_owned());
    }

    /// Append a host warning (syntax error, runtime exception, limit, etc.).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn push_warning(&mut self, message: impl Into<String>) {
        self.warnings.push(message.into());
    }

    /// Consume the state and return all accepted inputs and recorded warnings.
    #[must_use]
    pub fn into_results(self) -> (Vec<Input>, Vec<String>) {
        (self.inputs, self.warnings)
    }

    fn push_capped_input(&mut self, input: Input) -> bool {
        if self.inputs.len() < MAX_JS_INPUTS {
            self.inputs.push(input);
            true
        } else {
            if !std::mem::replace(&mut self.warned_cap, true) {
                self.warnings.push(format!(
                    "CourseCraft: script exceeded {MAX_JS_INPUTS} follow-up calls; extra calls were ignored"
                ));
            }
            false
        }
    }
}
