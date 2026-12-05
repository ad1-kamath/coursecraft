//! A small W3C WebDriver client over `ureq`, enough to drive the Chromium
//! container of the LMS conformance runs.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// Longest WebDriver reply read into memory.
const MAX_REPLY: u64 = 64 * 1024 * 1024;

/// One browser session.
pub struct Session {
    agent: ureq::Agent,
    base: String,
    id: String,
}

fn agent() -> ureq::Agent {
    let config = ureq::config::Config::builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(120)))
        .build();
    ureq::Agent::new_with_config(config)
}

fn reply(response: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Value, String> {
    let mut response = response.map_err(|e| format!("webdriver: {e}"))?;
    let status = response.status();
    let text = response
        .body_mut()
        .with_config()
        .limit(MAX_REPLY)
        .read_to_string()
        .map_err(|e| format!("webdriver reply: {e}"))?;
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let value = body.get("value").cloned().unwrap_or(Value::Null);
    if status.is_success() {
        Ok(value)
    } else {
        let error = value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("error");
        let message = value.get("message").and_then(Value::as_str).unwrap_or("");
        let first = message.lines().next().unwrap_or_default();
        Err(format!("webdriver {status}: {error}: {first}"))
    }
}

/// Wait until the WebDriver endpoint reports ready.
pub fn wait_ready(base: &str, timeout: Duration) -> Result<(), String> {
    let agent = agent();
    let started = Instant::now();
    loop {
        if let Ok(value) = reply(agent.get(format!("{base}/status")).call())
            && value.get("ready").and_then(Value::as_bool) == Some(true)
        {
            return Ok(());
        }
        if started.elapsed() > timeout {
            return Err(format!("WebDriver at {base} not ready after {timeout:?}"));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

impl Session {
    /// Start a Chromium session.
    pub fn start(base: &str) -> Result<Self, String> {
        let agent = agent();
        let caps = json!({
            "capabilities": {"alwaysMatch": {
                "browserName": "chrome",
                "goog:loggingPrefs": {"browser": "ALL"},
                "goog:chromeOptions": {
                    // chromedriver turns the popup blocker off by default; keep it
                    // on so `open_url` and `print_slide` do not steal the tab.
                    "excludeSwitches": ["disable-popup-blocking"],
                    "args": [
                    "--window-size=1280,900",
                    "--autoplay-policy=no-user-gesture-required",
                    "--mute-audio",
                    // No GPU in the container: WebGL through SwiftShader.
                    "--enable-unsafe-swiftshader",
                    "--use-angle=swiftshader",
                    "--ignore-gpu-blocklist",
                ]},
            }}
        });
        let value = reply(
            agent
                .post(format!("{base}/session"))
                .content_type("application/json")
                .send(caps.to_string()),
        )?;
        let id = value
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or("webdriver: no sessionId")?
            .to_owned();
        Ok(Self {
            agent,
            base: base.to_owned(),
            id,
        })
    }

    fn post(&self, path: &str, body: &Value) -> Result<Value, String> {
        reply(
            self.agent
                .post(format!("{}/session/{}/{path}", self.base, self.id))
                .content_type("application/json")
                .send(body.to_string()),
        )
    }

    /// Load a page and wait for it.
    pub fn navigate(&self, url: &str) -> Result<(), String> {
        self.post("url", &json!({ "url": url })).map(|_| ())
    }

    /// Run one of the runner's own fixed scripts in the current frame (WebDriver
    /// "Execute Script") and return its value. Data goes in `args`, never into
    /// the script text.
    pub fn run_script(&self, script: &str, args: &[Value]) -> Result<Value, String> {
        self.post("execute/sync", &json!({ "script": script, "args": args }))
    }

    /// Switch to the top-level page.
    pub fn top_frame(&self) -> Result<(), String> {
        self.post("frame", &json!({ "id": null })).map(|_| ())
    }

    /// Switch into the iframe an element reference names.
    pub fn enter_frame(&self, element: &Value) -> Result<(), String> {
        self.post("frame", &json!({ "id": element })).map(|_| ())
    }

    /// Poll `script` until it returns a truthy value.
    pub fn wait_for(&self, script: &str, timeout: Duration, what: &str) -> Result<Value, String> {
        let started = Instant::now();
        loop {
            match self.run_script(script, &[]) {
                Ok(value) if truthy(&value) => return Ok(value),
                _ if started.elapsed() > timeout => {
                    return Err(format!("timed out after {timeout:?} waiting for {what}"));
                }
                _ => std::thread::sleep(Duration::from_millis(150)),
            }
        }
    }

    /// The browser console so far (Selenium's log endpoint), one line per entry.
    pub fn console(&self) -> Vec<String> {
        self.post("se/log", &json!({ "type": "browser" }))
            .ok()
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|entry| {
                let level = entry.get("level").and_then(Value::as_str)?;
                let message = entry.get("message").and_then(Value::as_str)?;
                Some(format!("{level}: {message}"))
            })
            .collect()
    }

    /// Save a PNG screenshot of the current page.
    pub fn screenshot(&self, path: &std::path::Path) -> Result<(), String> {
        let value = reply(
            self.agent
                .get(format!("{}/session/{}/screenshot", self.base, self.id))
                .call(),
        )?;
        let data = value.as_str().ok_or("screenshot: no data")?;
        let bytes = base64_decode(data).ok_or("screenshot: bad base64")?;
        std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self
            .agent
            .delete(format!("{}/session/{}", self.base, self.id))
            .call();
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    fn digit(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some(u32::from(c - b'A')),
            b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(c - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut acc = 0u32;
    let mut bits = 0u32;
    for &c in text.as_bytes() {
        if c == b'=' || c.is_ascii_whitespace() {
            continue;
        }
        acc = ((acc << 6) | digit(c)?) & 0x00ff_ffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}
