//! Conditions of published triggers (M84 Task 6): the `condition.statement` of an `if_action`
//! read as a CourseCraft condition (`docs/spec/triggers.md` › Conditions).
//!
//! - `compare` on an author variable (`_player.#Name`) becomes `compare`; against a literal the
//!   value takes the variable's type, against another variable it becomes `{variable}`.
//! - Object flags become `object_state`: `<id>.#_checked` is `selected`, `#_visited` is
//!   `visited`, `#_disabled` is `disabled`, `#_state` is the named state, and `<id>.$OnStage` is
//!   the `hidden` state turned round. A state the object does not have is never true, so the
//!   test folds to a constant.
//! - `$DropTargetId` folds to true or false for the drop target a `dropped_on` trigger is made
//!   for.
//! - `and`, `or` and `varexists` (of an author variable) map directly. Anything else (player and
//!   quiz properties, hover and review flags, object variables) is `None`: the branch under it is
//!   left out by the caller.

use serde_json::{Value, json};

use coursecraft_course::ValueKind;

use super::course::{as_bool, as_number, as_text};
use super::states::{StateName, state_name};
use super::timeline::list;
use super::triggers::{Ex, Scope};

/// Deepest statement nesting read (the course allows conditions 32 levels deep).
const MAX_DEPTH: usize = 30;
/// Most parts read from one `and` or `or`.
const MAX_PARTS: usize = 256;
/// Deepest condition the course accepts.
pub(crate) const MAX_CONDITION_DEPTH: usize = 32;

/// A condition being built: known to hold, known not to, or a course condition.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Cond {
    True,
    False,
    Expr(Value),
}

impl Cond {
    fn constant(b: bool) -> Cond {
        if b { Cond::True } else { Cond::False }
    }

    /// Both hold.
    pub(crate) fn and(self, other: Cond) -> Cond {
        match (self, other) {
            (Cond::False, _) | (_, Cond::False) => Cond::False,
            (Cond::True, x) | (x, Cond::True) => x,
            (Cond::Expr(a), Cond::Expr(b)) => Cond::Expr(join("all", a, b)),
        }
    }

    /// Either holds.
    pub(crate) fn or(self, other: Cond) -> Cond {
        match (self, other) {
            (Cond::True, _) | (_, Cond::True) => Cond::True,
            (Cond::False, x) | (x, Cond::False) => x,
            (Cond::Expr(a), Cond::Expr(b)) => Cond::Expr(join("any", a, b)),
        }
    }

    /// The opposite.
    pub(crate) fn not(self) -> Cond {
        match self {
            Cond::True => Cond::False,
            Cond::False => Cond::True,
            Cond::Expr(v) => Cond::Expr(negate(v)),
        }
    }
}

/// `{key: [a…, b…]}`, flattening operands that are already `key` lists.
fn join(key: &str, a: Value, b: Value) -> Value {
    let mut parts = Vec::new();
    for v in [a, b] {
        match v {
            Value::Object(mut m) if m.len() == 1 && m.get(key).is_some_and(Value::is_array) => {
                if let Some(Value::Array(inner)) = m.remove(key) {
                    parts.extend(inner);
                }
            }
            other => parts.push(other),
        }
    }
    json!({ key: parts })
}

/// The opposite of a course condition: an object test or a comparison turned round, else
/// `not`.
fn negate(v: Value) -> Value {
    if let Some(os) = v.get("object_state").filter(|o| o.is_object()) {
        let mut os = os.clone();
        let is = os.get("is").and_then(Value::as_bool).unwrap_or(true);
        os["is"] = json!(!is);
        return json!({ "object_state": os });
    }
    if let Some(c) = v.get("compare").filter(|c| c.is_object()) {
        let flipped = match c.get("op").and_then(Value::as_str) {
            Some("eq") => Some("ne"),
            Some("ne") => Some("eq"),
            Some("lt") => Some("ge"),
            Some("ge") => Some("lt"),
            Some("le") => Some("gt"),
            Some("gt") => Some("le"),
            _ => None,
        };
        if let Some(op) = flipped {
            let mut c = c.clone();
            c["op"] = json!(op);
            return json!({ "compare": c });
        }
    }
    if let Some(inner) = v.get("not")
        && v.as_object().is_some_and(|m| m.len() == 1)
    {
        return inner.clone();
    }
    json!({ "not": v })
}

/// How many nodes a course condition holds (a leaf is 1), counting no further than `cap`.
pub(crate) fn size(v: &Value, cap: usize) -> usize {
    fn walk(v: &Value, n: &mut usize, cap: usize) {
        *n += 1;
        if *n >= cap {
            return;
        }
        if let Some(parts) = v
            .get("all")
            .or_else(|| v.get("any"))
            .and_then(Value::as_array)
        {
            for p in parts {
                walk(p, n, cap);
                if *n >= cap {
                    return;
                }
            }
        } else if let Some(inner) = v.get("not") {
            walk(inner, n, cap);
        }
    }
    let mut n = 0;
    walk(v, &mut n, cap);
    n.min(cap)
}

/// How deep a course condition nests (a leaf is 1).
pub(crate) fn depth(v: &Value) -> usize {
    if let Some(parts) = v
        .get("all")
        .or_else(|| v.get("any"))
        .and_then(Value::as_array)
    {
        return 1 + parts.iter().map(depth).max().unwrap_or(0);
    }
    if let Some(inner) = v.get("not") {
        return 1 + depth(inner);
    }
    1
}

/// The condition of `statement` (an `if_action`'s `condition.statement`), or `None` when our
/// condition language cannot say it.
pub(crate) fn read(ex: &mut Ex<'_, '_, '_, '_>, statement: &Value, scope: &Scope) -> Option<Cond> {
    statement_at(ex, statement, scope, 0)
}

fn statement_at(
    ex: &mut Ex<'_, '_, '_, '_>,
    st: &Value,
    scope: &Scope,
    depth: usize,
) -> Option<Cond> {
    if depth > MAX_DEPTH || !ex.charge_nodes(1) {
        return None;
    }
    match st.get("kind").and_then(Value::as_str)? {
        "and" => {
            let parts = list(st.get("statements"));
            if parts.len() > MAX_PARTS {
                return None;
            }
            let mut c = Cond::True;
            for s in parts {
                c = c.and(statement_at(ex, s, scope, depth + 1)?);
            }
            Some(c)
        }
        "or" => {
            let parts = list(st.get("statements"));
            if parts.len() > MAX_PARTS {
                return None;
            }
            let mut c = Cond::False;
            for s in parts {
                c = c.or(statement_at(ex, s, scope, depth + 1)?);
            }
            Some(c)
        }
        "compare" => compare(ex, st, scope),
        "varexists" => {
            let name = st.get("value").and_then(Value::as_str)?;
            match variable(name) {
                VarRef::Author(n) if ex.b.vars.contains_key(n) => Some(Cond::True),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A variable reference in a condition or an action.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum VarRef<'s> {
    /// A course-level variable: `_player.#Name`, `_player.Name`, `#Name` or `Name`.
    Author(&'s str),
    /// A private variable of an object: `#_checked` (the trigger's own object), or
    /// `<object ref>.#_checked`. The first part is the object reference (`_this` for the own
    /// object), the second the variable name with its `_`.
    Object(&'s str, &'s str),
    /// A player variable with a CourseCraft built-in (`_playerVars.#sceneSlideNumber` is
    /// `Scene.SlideNumber`), or Storyline's review mode (`Quiz.Reviewing`).
    Builtin(&'static str),
    /// Other player variables and anything else.
    Other,
}

/// The built-in variable for a Storyline player variable, by name.
fn player_builtin(name: &str) -> Option<&'static str> {
    Some(match name {
        "projectSlideNumber" => "Course.SlideNumber",
        "projectTotalSlides" => "Course.TotalSlides",
        "projectSlidesViewed" => "Course.SlidesViewed",
        "projectProgress" => "Course.Progress",
        "projectTotalScenes" => "Course.TotalScenes",
        "projectScenesViewed" => "Course.ScenesViewed",
        "projectSceneNumber" => "Scene.Number",
        "projectSlideTitle" => "Slide.Title",
        "projectSlideReference" => "Slide.Reference",
        "sceneSlideNumber" => "Scene.SlideNumber",
        "sceneTotalSlides" => "Scene.TotalSlides",
        "sceneSlidesViewed" => "Scene.SlidesViewed",
        "sceneProgress" => "Scene.Progress",
        "menuSlideNumber" => "Menu.SlideNumber",
        "menuTotalSlides" => "Menu.TotalSlides",
        "menuSlidesViewed" => "Menu.SlidesViewed",
        "menuProgress" => "Menu.Progress",
        "slideElapsedTime" => "Slide.ElapsedMs",
        "questionCorrect" => "Question.Correct",
        _ => return None,
    })
}

/// Read a variable reference.
pub(crate) fn variable(s: &str) -> VarRef<'_> {
    let s = s.trim();
    if let Some(p) = s.strip_prefix("_playerVars.") {
        let name = p.strip_prefix('#').unwrap_or(p);
        return player_builtin(name).map_or(VarRef::Other, VarRef::Builtin);
    }
    if s.is_empty() {
        return VarRef::Other;
    }
    let s = s.strip_prefix("_player.").unwrap_or(s);
    let (prefix, last) = match s.rsplit_once('.') {
        Some((p, l)) => (Some(p), l),
        None => (None, s),
    };
    let name = last.strip_prefix('#').unwrap_or(last);
    if name.is_empty() {
        return VarRef::Other;
    }
    if prefix.is_none()
        && name
            .strip_prefix("ReviewMode_")
            .is_some_and(|id| id.len() == 11 && id.chars().all(|c| c.is_ascii_alphanumeric()))
    {
        return VarRef::Builtin("Quiz.Reviewing");
    }
    match (prefix, name.starts_with('_')) {
        (None, false) => VarRef::Author(name),
        (None, true) => VarRef::Object("_this", name),
        (Some(p), true) if !p.is_empty() => VarRef::Object(p, name),
        _ => VarRef::Other,
    }
}

/// Our comparison operator for a published one.
fn operator(op: &str) -> Option<&'static str> {
    Some(match op {
        "eq" => "eq",
        "noteq" | "ne" | "neq" => "ne",
        "lt" => "lt",
        "lte" | "le" => "le",
        "gt" => "gt",
        "gte" | "ge" => "ge",
        _ => return None,
    })
}

/// The operator with its operands swapped.
fn mirror(op: &'static str) -> &'static str {
    match op {
        "lt" => "gt",
        "gt" => "lt",
        "le" => "ge",
        "ge" => "le",
        other => other,
    }
}

fn compare(ex: &mut Ex<'_, '_, '_, '_>, st: &Value, scope: &Scope) -> Option<Cond> {
    let mut ta = st.get("typea").and_then(Value::as_str).unwrap_or("");
    let mut tb = st.get("typeb").and_then(Value::as_str).unwrap_or("");
    let mut va = st.get("valuea").unwrap_or(&Value::Null);
    let mut vb = st.get("valueb").unwrap_or(&Value::Null);
    let mut op = operator(st.get("operator").and_then(Value::as_str)?)?;
    let reference = |t: &str| matches!(t, "var" | "property");
    if !reference(ta) && reference(tb) {
        std::mem::swap(&mut ta, &mut tb);
        std::mem::swap(&mut va, &mut vb);
        op = mirror(op);
    }
    match ta {
        "var" => var_compare(ex, va.as_str()?, tb, vb, op, scope),
        "property" => property_compare(ex, va.as_str()?, tb, vb, op, scope),
        _ => None,
    }
}

fn var_compare(
    ex: &mut Ex<'_, '_, '_, '_>,
    a: &str,
    tb: &str,
    vb: &Value,
    op: &'static str,
    scope: &Scope,
) -> Option<Cond> {
    match variable(a) {
        r @ (VarRef::Author(_) | VarRef::Builtin(_)) => {
            let (name, kind) = course_var(ex, &r)?;
            let value = match tb {
                "var" => {
                    // Variables of different kinds never compare equal at run time
                    // (`triggers.md` › Conditions): not expressible.
                    let (other, other_kind) = course_var(ex, &variable(vb.as_str()?))?;
                    if other_kind != kind {
                        return None;
                    }
                    json!({ "variable": other })
                }
                "boolean" | "string" | "number" => literal(kind, vb),
                _ => return None,
            };
            if matches!(op, "lt" | "le" | "gt" | "ge") && kind != ValueKind::Number {
                return None;
            }
            Some(Cond::Expr(
                json!({ "compare": { "variable": name, "op": op, "value": value } }),
            ))
        }
        VarRef::Object(object, flag) => {
            let (state, is) = match flag {
                "_state" | "_stateName" => {
                    let s = match state_name(vb.as_str()?) {
                        StateName::Normal => "normal".to_owned(),
                        StateName::Named(n) => n,
                        StateName::Skip => return None,
                    };
                    (s, equality(op)?)
                }
                "_checked" | "_selected" => ("selected".to_owned(), flag_value(tb, vb, op)?),
                "_visited" => ("visited".to_owned(), flag_value(tb, vb, op)?),
                "_disabled" => ("disabled".to_owned(), flag_value(tb, vb, op)?),
                // The state names Task 5 gives these flags (`states::tested_state`).
                "_review" => ("Review".to_owned(), flag_value(tb, vb, op)?),
                "_dropcorrect" => ("Drop Correct".to_owned(), flag_value(tb, vb, op)?),
                "_dropincorrect" => ("Drop Incorrect".to_owned(), flag_value(tb, vb, op)?),
                _ => return None,
            };
            ex.object_state(object, &state, is, scope)
        }
        VarRef::Other => None,
    }
}

/// The course name and type of an author or built-in variable reference.
pub(crate) fn course_var(ex: &Ex<'_, '_, '_, '_>, r: &VarRef<'_>) -> Option<(String, ValueKind)> {
    match r {
        VarRef::Author(n) => ex.b.vars.get(*n).map(|v| (v.name.clone(), v.kind)),
        VarRef::Builtin(n) => {
            coursecraft_course::builtin_variable_kind(n).map(|k| ((*n).to_owned(), k))
        }
        _ => None,
    }
}

/// `true` for `eq`, `false` for `ne`; other operators do not test equality.
fn equality(op: &str) -> Option<bool> {
    match op {
        "eq" => Some(true),
        "ne" => Some(false),
        _ => None,
    }
}

/// Whether a flag test `flag op vb` asks for the flag to be on.
fn flag_value(tb: &str, vb: &Value, op: &str) -> Option<bool> {
    if tb != "boolean" {
        return None;
    }
    Some(as_bool(vb) == equality(op)?)
}

fn property_compare(
    ex: &mut Ex<'_, '_, '_, '_>,
    a: &str,
    tb: &str,
    vb: &Value,
    op: &'static str,
    scope: &Scope,
) -> Option<Cond> {
    // Quiz results: `_player.<quiz>.$Passed`, and `$Score` against `$PassScore`.
    let quiz = |p: &str| {
        a.strip_prefix("_player.")
            .and_then(|r| r.strip_suffix(p))
            .is_some_and(|q| !q.is_empty() && !q.contains('.'))
    };
    if quiz(".$Passed") {
        let passed = flag_value(tb, vb, op)?;
        return Some(passed_is(passed));
    }
    if quiz(".$Score")
        && tb == "property"
        && vb.as_str().is_some_and(|b| b.ends_with(".$PassScore"))
    {
        return match op {
            "ge" => Some(passed_is(true)),
            "lt" => Some(passed_is(false)),
            _ => None,
        };
    }
    let eq = equality(op)?;
    if a == "$DropTargetId" {
        let wanted = scope.drop_target.as_deref()?;
        let named = ex.target_id(vb.as_str()?, scope)?;
        return Some(Cond::constant((named == wanted) == eq));
    }
    let object = a.strip_suffix(".$OnStage")?;
    let on_stage = flag_value(tb, vb, op)?;
    ex.object_state(object, "hidden", !on_stage, scope)
}

/// `Quiz.Passed` is `passed`.
fn passed_is(passed: bool) -> Cond {
    Cond::Expr(json!({ "compare": { "variable": "Quiz.Passed", "op": "eq", "value": passed } }))
}

/// A literal compared with a variable of type `kind`, in that type.
fn literal(kind: ValueKind, v: &Value) -> Value {
    match kind {
        ValueKind::Bool => json!(as_bool(v)),
        ValueKind::Number => json!(as_number(v)),
        ValueKind::Text => json!(as_text(v)),
    }
}

/// [`literal`] for an action value.
pub(crate) fn value_of(kind: ValueKind, v: &Value) -> Value {
    literal(kind, v)
}

/// A condition that holds when the object test `is` is true for a state the object never has.
pub(crate) fn never(is: bool) -> Cond {
    Cond::constant(!is)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn variable_references_are_sorted_by_owner() {
        assert_eq!(variable("_player.#Score"), VarRef::Author("Score"));
        assert_eq!(variable("_player.Score"), VarRef::Author("Score"));
        assert_eq!(variable("Score"), VarRef::Author("Score"));
        assert_eq!(variable("#_hover"), VarRef::Object("_this", "_hover"));
        assert_eq!(
            variable("_parent.a1.#_checked"),
            VarRef::Object("_parent.a1", "_checked")
        );
        assert_eq!(variable("a1._hover"), VarRef::Object("a1", "_hover"));
        assert_eq!(variable("_playerVars.#hasPrevHistory"), VarRef::Other);
        assert_eq!(
            variable("_playerVars.#sceneSlideNumber"),
            VarRef::Builtin("Scene.SlideNumber")
        );
        assert_eq!(
            variable("_player.#ReviewMode_6aHN6TNTDhg"),
            VarRef::Builtin("Quiz.Reviewing")
        );
        assert_eq!(variable("a1.ItemWasDragged"), VarRef::Other);
    }

    #[test]
    fn negation_turns_tests_round() {
        let c = Cond::Expr(json!({ "compare": { "variable": "x", "op": "lt", "value": 3 } }));
        assert_eq!(
            c.not(),
            Cond::Expr(json!({ "compare": { "variable": "x", "op": "ge", "value": 3 } }))
        );
        let o =
            Cond::Expr(json!({ "object_state": { "object": "a", "state": "hidden", "is": true } }));
        assert_eq!(
            o.not(),
            Cond::Expr(
                json!({ "object_state": { "object": "a", "state": "hidden", "is": false } })
            )
        );
        let both = Cond::Expr(json!({ "all": [1, 2] }));
        assert_eq!(
            both.clone().not(),
            Cond::Expr(json!({ "not": { "all": [1, 2] } }))
        );
        assert_eq!(Cond::Expr(json!({ "not": 5 })).not(), Cond::Expr(json!(5)));
    }

    #[test]
    fn constants_fold_and_lists_flatten() {
        let x = Cond::Expr(json!("x"));
        assert_eq!(Cond::True.and(x.clone()), x);
        assert_eq!(Cond::False.and(x.clone()), Cond::False);
        assert_eq!(Cond::True.or(x.clone()), Cond::True);
        assert_eq!(Cond::False.or(x.clone()), x);
        let abc = x
            .clone()
            .and(Cond::Expr(json!("y")))
            .and(Cond::Expr(json!("z")));
        assert_eq!(abc, Cond::Expr(json!({ "all": ["x", "y", "z"] })));
        assert_eq!(depth(&json!({ "all": [{ "not": "x" }, "y"] })), 3);
    }
}
