//! Page lifecycle for the LMS bridges (SCORM, xAPI, cmi5, external LRS).
//!
//! A page can leave without being closed: a hidden tab, a mobile browser that
//! suspends it, or the back/forward cache. So the session is only ended by a
//! `pagehide` that is not persisted. Everything earlier only saves.
//!
//! | event | action |
//! |---|---|
//! | `beforeunload` | commit |
//! | `visibilitychange` to hidden | commit |
//! | `pagehide`, persisted (entering the back/forward cache) | commit |
//! | `pagehide`, not persisted | terminate (the only place the session ends) |
//! | `pageshow`, persisted, after a terminate | ask the learner to reload |
//!
//! SCORM and cmi5 cannot start a session again after it is terminated, so a page
//! restored after a terminate cannot record anything and the learner is told.

#[cfg(target_arch = "wasm32")]
use std::cell::Cell;
#[cfg(target_arch = "wasm32")]
use std::rc::Rc;

/// A browser page event the bridges care about.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageEvent {
    /// `beforeunload`.
    BeforeUnload,
    /// `visibilitychange` with the document now hidden.
    Hidden,
    /// `visibilitychange` with the document now visible.
    Visible,
    /// `pagehide`; `persisted` is true when the page goes into the back/forward cache.
    PageHide { persisted: bool },
    /// `pageshow`; `persisted` is true when the page came back from the cache.
    PageShow { persisted: bool },
}

/// What the bridge should do about a [`PageEvent`].
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageAction {
    /// Nothing to do.
    Nothing,
    /// Save progress and session time; keep the session open.
    Commit,
    /// End the session (`Terminate`, `terminated`).
    Terminate,
    /// The session has ended and cannot be restarted: show the reload notice.
    AskReload,
}

/// The action for `event`, given whether this page already terminated its session.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
#[must_use]
pub(crate) fn page_event_action(event: PageEvent, terminated: bool) -> PageAction {
    match event {
        PageEvent::BeforeUnload | PageEvent::Hidden | PageEvent::PageHide { persisted: true } => {
            if terminated {
                PageAction::Nothing
            } else {
                PageAction::Commit
            }
        }
        PageEvent::Visible => PageAction::Nothing,
        PageEvent::PageHide { persisted: false } => {
            if terminated {
                PageAction::Nothing
            } else {
                PageAction::Terminate
            }
        }
        PageEvent::PageShow { persisted: true } if terminated => PageAction::AskReload,
        PageEvent::PageShow { .. } => PageAction::Nothing,
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static RELOAD_NEEDED: Cell<bool> = const { Cell::new(false) };
    /// The egui context to wake when the reload notice is raised: an idle slide
    /// draws nothing until something asks, so the notice would stay unseen.
    static REPAINT: std::cell::RefCell<Option<egui::Context>> =
        const { std::cell::RefCell::new(None) };
}

/// Remember the context to repaint when a restored page needs a reload.
#[cfg(target_arch = "wasm32")]
pub(crate) fn set_repaint_context(ctx: &egui::Context) {
    REPAINT.with(|slot| *slot.borrow_mut() = Some(ctx.clone()));
}

/// Raise the reload notice and wake the UI so it is drawn without any input.
#[cfg(any(target_arch = "wasm32", test))]
fn raise_reload_needed(flag: &std::cell::Cell<bool>, wake: impl FnOnce()) {
    flag.set(true);
    wake();
}

/// Whether a restored page asked for a reload since the last call. Reading clears it.
#[cfg(target_arch = "wasm32")]
pub(crate) fn take_reload_needed() -> bool {
    RELOAD_NEEDED.with(Cell::take)
}

#[cfg(target_arch = "wasm32")]
fn persisted(event: &eframe::wasm_bindgen::JsValue) -> bool {
    js_sys::Reflect::get(event, &eframe::wasm_bindgen::JsValue::from_str("persisted"))
        .ok()
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

/// Register the lifecycle listeners once for one bridge. `commit` saves without
/// ending the session; `terminate` ends it and is called at most once.
#[cfg(target_arch = "wasm32")]
pub(crate) fn register(commit: impl Fn() + 'static, terminate: impl Fn() + 'static) {
    use eframe::wasm_bindgen::{JsCast as _, JsValue, closure::Closure};

    let Some(window) = web_sys::window() else {
        return;
    };
    let commit: Rc<dyn Fn()> = Rc::new(commit);
    let terminate: Rc<dyn Fn()> = Rc::new(terminate);
    let terminated = Rc::new(Cell::new(false));

    let dispatch = {
        let terminated = Rc::clone(&terminated);
        Rc::new(
            move |event: PageEvent| match page_event_action(event, terminated.get()) {
                PageAction::Nothing => {}
                PageAction::Commit => commit(),
                PageAction::Terminate => {
                    terminated.set(true);
                    terminate();
                }
                PageAction::AskReload => RELOAD_NEEDED.with(|flag| {
                    raise_reload_needed(flag, || {
                        REPAINT.with(|slot| {
                            if let Some(ctx) = slot.borrow().as_ref() {
                                ctx.request_repaint();
                            }
                        });
                    });
                }),
            },
        )
    };

    type EventMapper = Box<dyn Fn(&JsValue) -> Option<PageEvent>>;
    let add = |name: &str, make: EventMapper| {
        let dispatch = Rc::clone(&dispatch);
        let closure = Closure::<dyn FnMut(JsValue)>::wrap(Box::new(move |event: JsValue| {
            if let Some(event) = make(&event) {
                dispatch(event);
            }
        }));
        let js_fn: &js_sys::Function = closure.as_ref().unchecked_ref();
        let _ = window.add_event_listener_with_callback(name, js_fn);
        // The listeners must live for the rest of the page; the browser tears
        // them down on navigation or close anyway.
        closure.forget();
    };
    add("beforeunload", Box::new(|_| Some(PageEvent::BeforeUnload)));
    add(
        "pagehide",
        Box::new(|event| {
            Some(PageEvent::PageHide {
                persisted: persisted(event),
            })
        }),
    );
    add(
        "pageshow",
        Box::new(|event| {
            Some(PageEvent::PageShow {
                persisted: persisted(event),
            })
        }),
    );

    let Some(document) = window.document() else {
        return;
    };
    let dispatch_visibility = Rc::clone(&dispatch);
    let doc = document.clone();
    let visibility = Closure::<dyn FnMut(JsValue)>::wrap(Box::new(move |_event: JsValue| {
        let event = if doc.hidden() {
            PageEvent::Hidden
        } else {
            PageEvent::Visible
        };
        dispatch_visibility(event);
    }));
    let js_fn: &js_sys::Function = visibility.as_ref().unchecked_ref();
    let _ = document.add_event_listener_with_callback("visibilitychange", js_fn);
    visibility.forget();
}

#[cfg(test)]
mod tests {
    use super::{PageAction, PageEvent, page_event_action as act, raise_reload_needed};

    #[test]
    fn m89_fix_a_reload_notice_wakes_the_idle_ui() {
        let flag = std::cell::Cell::new(false);
        let mut woke = false;
        raise_reload_needed(&flag, || woke = true);
        assert!(flag.get());
        assert!(woke, "an idle slide must be asked to repaint");
    }

    #[test]
    fn m89_only_a_non_persisted_pagehide_ends_the_session() {
        assert_eq!(act(PageEvent::BeforeUnload, false), PageAction::Commit);
        assert_eq!(act(PageEvent::Hidden, false), PageAction::Commit);
        assert_eq!(act(PageEvent::Visible, false), PageAction::Nothing);
        assert_eq!(
            act(PageEvent::PageHide { persisted: true }, false),
            PageAction::Commit
        );
        assert_eq!(
            act(PageEvent::PageHide { persisted: false }, false),
            PageAction::Terminate
        );
    }

    #[test]
    fn m89_nothing_runs_after_the_session_ended_but_a_restored_page_asks_for_a_reload() {
        for event in [
            PageEvent::BeforeUnload,
            PageEvent::Hidden,
            PageEvent::PageHide { persisted: true },
            PageEvent::PageHide { persisted: false },
        ] {
            assert_eq!(act(event, true), PageAction::Nothing, "{event:?}");
        }
        assert_eq!(
            act(PageEvent::PageShow { persisted: true }, true),
            PageAction::AskReload
        );
        // A restored page whose session is still open needs nothing.
        assert_eq!(
            act(PageEvent::PageShow { persisted: true }, false),
            PageAction::Nothing
        );
        assert_eq!(
            act(PageEvent::PageShow { persisted: false }, true),
            PageAction::Nothing
        );
    }
}
