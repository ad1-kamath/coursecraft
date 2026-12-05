//! Test-only input hook for the LMS conformance runs (`cargo xtask lms-conformance`).
//!
//! Built only with the `conformance-hook` feature, which no shipped player
//! turns on. It adds `window.__coursecraftDrive` so a WebDriver session can
//! replay an `inputs.json` file (the same inputs `coursecraft-cli simulate`
//! takes) through the real player, its LMS bridge and the LMS under test:
//!
//! - `push(json)` queues one input and returns `true` when it parsed;
//! - `state()` returns `{"queued", "done", "slide", "awaiting_start"}` as JSON.
//!
//! Inputs run at the start of the next frame, through the same
//! `Playing::handle_input` path as the learner's own clicks.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use coursecraft_logic::Input;
use eframe::wasm_bindgen::{JsCast as _, JsValue, closure::Closure};

/// Longest input queue a page may build up before `push` refuses more.
const MAX_QUEUED: usize = 4_096;
/// Longest input text `push` accepts.
const MAX_INPUT_BYTES: usize = 64 * 1024;

thread_local! {
    static QUEUE: RefCell<VecDeque<Input>> = const { RefCell::new(VecDeque::new()) };
    static DONE: Cell<u64> = const { Cell::new(0) };
    static QUEUED: Cell<u64> = const { Cell::new(0) };
    static SLIDE: RefCell<String> = const { RefCell::new(String::new()) };
    static AWAITING_START: Cell<bool> = const { Cell::new(true) };
    static INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// Add `window.__coursecraftDrive` once per page.
pub(crate) fn install(ctx: &egui::Context) {
    if INSTALLED.with(Cell::get) {
        return;
    }
    let Some(window) = web_sys::window() else {
        return;
    };
    let drive = js_sys::Object::new();
    let push_ctx = ctx.clone();
    let push = Closure::<dyn FnMut(JsValue) -> bool>::new(move |value: JsValue| {
        let Some(text) = value.as_string() else {
            return false;
        };
        if text.len() > MAX_INPUT_BYTES {
            return false;
        }
        let Ok(input) = serde_json::from_str::<Input>(&text) else {
            return false;
        };
        let pushed = QUEUE.with(|queue| {
            let Ok(mut queue) = queue.try_borrow_mut() else {
                return false;
            };
            if queue.len() >= MAX_QUEUED {
                return false;
            }
            queue.push_back(input);
            true
        });
        if pushed {
            QUEUED.with(|queued| queued.set(queued.get().saturating_add(1)));
            push_ctx.request_repaint();
        }
        pushed
    });
    let state = Closure::<dyn FnMut() -> String>::new(move || {
        let slide = SLIDE.with(|slide| slide.try_borrow().map(|s| s.clone()).unwrap_or_default());
        serde_json::json!({
            "queued": QUEUED.with(Cell::get),
            "done": DONE.with(Cell::get),
            "slide": slide,
            "awaiting_start": AWAITING_START.with(Cell::get),
        })
        .to_string()
    });
    let set =
        |name: &str, f: &JsValue| js_sys::Reflect::set(&drive, &JsValue::from_str(name), f).is_ok();
    let ok = set("push", push.as_ref().unchecked_ref())
        && set("state", state.as_ref().unchecked_ref())
        && js_sys::Reflect::set(
            window.as_ref(),
            &JsValue::from_str("__coursecraftDrive"),
            &drive,
        )
        .is_ok();
    if ok {
        // The page owns these for its whole life.
        push.forget();
        state.forget();
        INSTALLED.with(|installed| installed.set(true));
    }
}

/// Take the queued inputs for this frame.
pub(crate) fn take() -> Vec<Input> {
    QUEUE.with(|queue| {
        queue
            .try_borrow_mut()
            .map(|mut queue| queue.drain(..).collect())
            .unwrap_or_default()
    })
}

/// Record that one queued input has run.
pub(crate) fn done() {
    DONE.with(|done| done.set(done.get().saturating_add(1)));
}

/// Publish the current slide and start-gate state for `state()`.
pub(crate) fn observe(slide: Option<&str>, awaiting_start: bool) {
    SLIDE.with(|cell| {
        if let Ok(mut cell) = cell.try_borrow_mut()
            && cell.as_str() != slide.unwrap_or_default()
        {
            slide.unwrap_or_default().clone_into(&mut cell);
        }
    });
    AWAITING_START.with(|cell| cell.set(awaiting_start));
}
