//! The wrappers around published data: `window.globalProvideData('<kind>', '<json>')` and
//! friends. The second argument is a JavaScript string literal; the decoder unescapes it by
//! hand (no script is run) and hands the text to `serde_json`.

use serde_json::Value;

/// `window.globalProvideData('<kind>', '<json>')`: the kind and the parsed JSON.
pub(crate) fn provide_data(text: &str) -> Option<(String, Value)> {
    let (kind, body) = call(text, "globalProvideData")?;
    let json = body.literal()?;
    Some((kind, serde_json::from_str(&json).ok()?))
}

/// `window.globalProvideSvgData('<id>', "<svg…>")`: the id and the SVG text.
#[allow(dead_code)] // Used by the rebuild (later M78 tasks).
pub(crate) fn provide_svg(text: &str) -> Option<(String, String)> {
    let (id, body) = call(text, "globalProvideSvgData")?;
    Some((id, body.literal()?))
}

/// `window.globalLoadJsAsset('<path>', {…})`: the path and the JSON object.
pub(crate) fn provide_captions(text: &str) -> Option<(String, Value)> {
    let (path, body) = call(text, "globalLoadJsAsset")?;
    let rest = body.0.trim_start();
    if !rest.starts_with('{') {
        return None;
    }
    let value: Value = serde_json::from_str(rest).ok()?;
    value.is_object().then_some((path, value))
}

/// What follows the first argument of a call, up to the closing `)` and the optional `;`.
struct Body<'a>(&'a str);

impl Body<'_> {
    /// The argument as one string literal.
    fn literal(&self) -> Option<String> {
        let (text, rest) = string_literal(self.0.trim_start())?;
        rest.trim().is_empty().then_some(text)
    }
}

/// Split `[window.]<name>(<string>, <rest>)[;]` into the first argument and the rest of the
/// arguments (without the closing parenthesis). Leading BOM and surrounding whitespace are
/// accepted.
fn call<'a>(text: &'a str, name: &str) -> Option<(String, Body<'a>)> {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text).trim();
    let t = t.strip_prefix("window.").unwrap_or(t);
    let t = t.strip_prefix(name)?.trim_start().strip_prefix('(')?;
    let t = t.strip_suffix(';').map_or(t, str::trim_end);
    let t = t.strip_suffix(')')?;
    let (first, rest) = string_literal(t.trim_start())?;
    let rest = rest.trim_start().strip_prefix(',')?;
    Some((first, Body(rest)))
}

/// A single- or double-quoted JavaScript string literal at the start of `s`: its unescaped
/// text and what follows the closing quote. `None` when it does not close or holds a
/// malformed `\u` or `\x` escape.
fn string_literal(s: &str) -> Option<(String, &str)> {
    let quote = s.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    let body = s.get(1..)?;
    let bytes = body.as_bytes();
    let mut out = String::with_capacity(body.len().min(1 << 20));
    let mut i = 0;
    loop {
        // Copy the run up to the next quote or backslash (both ASCII).
        let run = bytes
            .get(i..)?
            .iter()
            .position(|b| *b == quote as u8 || *b == b'\\')?;
        out.push_str(body.get(i..i + run)?);
        i += run;
        if bytes.get(i) == Some(&(quote as u8)) {
            return Some((out, body.get(i + 1..)?));
        }
        // A backslash.
        i += 1;
        let esc = body.get(i..)?.chars().next()?;
        i += esc.len_utf8();
        match esc {
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            'b' => out.push('\u{8}'),
            'f' => out.push('\u{c}'),
            'x' => {
                let n = hex(body.get(i..i + 2)?)?;
                out.push(char::from_u32(n)?);
                i += 2;
            }
            'u' => {
                let high = hex(body.get(i..i + 4)?)?;
                i += 4;
                if (0xD800..0xDC00).contains(&high)
                    && body.get(i..i + 2) == Some("\\u")
                    && let Some(low) = body.get(i + 2..i + 6).and_then(hex)
                    && (0xDC00..0xE000).contains(&low)
                {
                    i += 6;
                    out.push(
                        char::from_u32(0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00))
                            .unwrap_or('\u{fffd}'),
                    );
                } else {
                    // A lone surrogate has no scalar value.
                    out.push(char::from_u32(high).unwrap_or('\u{fffd}'));
                }
            }
            // `\'`, `\"`, `\\`, `\/` and a backslash before any other character.
            other => out.push(other),
        }
    }
}

/// Exactly the hex digits of `s` as a number.
fn hex(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(s, 16).ok()
}
