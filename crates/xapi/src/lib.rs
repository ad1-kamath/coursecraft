//! xAPI and cmi5 vocabulary for CourseCraft.
//!
//! Implemented from the public Experience API 1.0.3 specification and the
//! cmi5 profile. Standalone L0 crate: no workspace dependencies, so it builds
//! for wasm and can be reused by other tools.
//!
//! Scope: launch parameters, statement builders, and the cmi5 / Tin Can
//! package manifests. The bridge that sends these statements lives in
//! `coursecraft-lms`.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

mod flavor;
mod launch;
mod package;
mod statements;

#[cfg(test)]
mod tests;

pub use flavor::Flavor;
pub use launch::{LaunchError, LaunchParams};
pub use package::{MoveOn, PackageSpec, activity_id_for, cmi5_xml, tincan_xml};
pub use statements::{AnsweredInput, StatementContext};

/// Name of the `<meta>` tag in a package's launch page that states the package standard.
/// Publish writes it and the player reads it before fetching `coursecraft-package.json`.
pub const STANDARD_META_NAME: &str = "coursecraft-standard";

/// Maximum launch-query length accepted by [`LaunchParams::parse`].
pub const MAX_LAUNCH_QUERY: usize = 16 * 1024;

/// Percent-encode a string, leaving RFC 3986 unreserved bytes (`A-Z`, `a-z`,
/// `0-9`, `-`, `_`, `.`, `~`) as-is and encoding all other bytes as `%XX`.
#[must_use]
pub fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => {
                use std::fmt::Write as _;
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
}

/// Decode `%XX` hex escapes in `input` lossily via UTF-8 replacement.
///
/// When `plus_as_space` is `true`, `'+'` is decoded as `' '`. Malformed `%`
/// escapes are left literal.
#[must_use]
pub fn percent_decode_lossy(input: &str, plus_as_space: bool) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if plus_as_space && byte == b'+' {
            out.push(b' ');
            index += 1;
        } else if byte == b'%'
            && let (Some(&high), Some(&low)) = (bytes.get(index + 1), bytes.get(index + 2))
            && let (Some(h), Some(l)) = (hex_value(high), hex_value(low))
        {
            out.push((h << 4) | l);
            index += 3;
        } else {
            out.push(byte);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod m55a_tests {
    use super::{percent_decode_lossy, percent_encode};

    #[test]
    fn m55a_m03_xapi_percent_encode_decode_round_trip() {
        let samples = ["hello", "a-b_c.d~1", "café 日", "a+b%20c/d?e=f"];
        for sample in samples {
            let encoded = percent_encode(sample);
            assert_eq!(percent_decode_lossy(&encoded, false), sample);
            assert_eq!(percent_decode_lossy(&encoded, true), sample);
        }
        assert_eq!(percent_encode("é"), "%C3%A9");
        assert_eq!(percent_decode_lossy("%c3%a9", false), "é");
        assert_eq!(percent_decode_lossy("a+b", true), "a b");
        assert_eq!(percent_decode_lossy("a+b", false), "a+b");
        assert_eq!(percent_decode_lossy("bad%2", false), "bad%2");
        assert_eq!(percent_decode_lossy("bad%ZZ!", false), "bad%ZZ!");
    }
}
