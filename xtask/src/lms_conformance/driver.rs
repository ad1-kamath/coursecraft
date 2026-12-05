//! Replays an `inputs.json` launch through the real web player, using the
//! test-only `window.__coursecraftDrive` hook (`conformance-hook` feature).
//!
//! The WebDriver session must already be inside the player's frame.

use std::time::Duration;

use serde_json::Value;

use super::webdriver::Session;

/// Longest real wait a single `tick` input may ask for.
const MAX_TICK_MS: u64 = 30_000;
/// How long the wasm player may take to load.
const LOAD_TIMEOUT: Duration = Duration::from_secs(90);
/// How long one input may take to run.
const INPUT_TIMEOUT: Duration = Duration::from_secs(20);

const READY: &str = "return typeof window.__coursecraftDrive === 'object' \
    && JSON.parse(window.__coursecraftDrive.state());";
const PUSH: &str = "return window.__coursecraftDrive.push(arguments[0]);";
const STATE: &str = "return JSON.parse(window.__coursecraftDrive.state());";

/// Play one launch. Ticks become real waits, so the browser's own clock
/// moves the timeline; every other input goes through the hook in order.
pub fn play(session: &Session, inputs: &[Value]) -> Result<(), String> {
    session.wait_for(READY, LOAD_TIMEOUT, "the player to load")?;
    for (index, input) in inputs.iter().enumerate() {
        if input.get("input").and_then(Value::as_str) == Some("tick") {
            let ms = input
                .get("ms")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .min(MAX_TICK_MS);
            std::thread::sleep(Duration::from_millis(ms));
            continue;
        }
        let pushed = session.run_script(PUSH, &[Value::String(input.to_string())])?;
        if pushed != Value::Bool(true) {
            return Err(format!(
                "input {} was refused by the player: {input}",
                index + 1
            ));
        }
        wait_done(session, index, input)?;
    }
    Ok(())
}

fn wait_done(session: &Session, index: usize, input: &Value) -> Result<(), String> {
    let started = std::time::Instant::now();
    loop {
        let state = session.run_script(STATE, &[])?;
        let queued = state.get("queued").and_then(Value::as_u64).unwrap_or(0);
        let done = state.get("done").and_then(Value::as_u64).unwrap_or(0);
        if done >= queued {
            return Ok(());
        }
        if started.elapsed() > INPUT_TIMEOUT {
            return Err(format!(
                "input {} did not run within {INPUT_TIMEOUT:?}: {input}",
                index + 1
            ));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Finds the frame path (indexes into `window.frames`) to the window that
/// holds the player, at most four frames deep.
const FIND_PLAYER: &str = "function find(w, path, depth) { \
    try { if (w.__coursecraftDrive) return path; } catch (e) { return null; } \
    if (depth > 4) return null; \
    for (let i = 0; i < w.frames.length; i++) { \
        const found = find(w.frames[i], path.concat([i]), depth + 1); \
        if (found) return found; } \
    return null; } \
    return find(window, [], 0);";

/// Switch the session into the frame that holds the player, wherever the
/// host page put it (an iframe, a frameset, nested frames).
pub fn enter_player(session: &Session) -> Result<(), String> {
    session.top_frame()?;
    let path = session.wait_for(FIND_PLAYER, LOAD_TIMEOUT, "the player inside the LMS page")?;
    for index in path.as_array().into_iter().flatten() {
        session.enter_frame(index)?;
    }
    Ok(())
}

/// The slide the player shows now, for messages.
pub fn current_slide(session: &Session) -> String {
    session
        .run_script(STATE, &[])
        .ok()
        .and_then(|state| {
            state
                .get("slide")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_default()
}
