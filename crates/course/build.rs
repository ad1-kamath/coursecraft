//! Names the course format this source reads and writes, so publishing can tell a web player
//! built from other sources. The name changes with the code of the model, not with its
//! comments, blank lines or tests.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo
)]

use std::path::Path;

fn main() {
    println!("cargo::rerun-if-changed=src/model");
    let mut sources: Vec<(String, String)> = Vec::new();
    match std::fs::read_dir(Path::new("src/model")) {
        Ok(entries) => {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.ends_with(".rs") || name.ends_with("_tests.rs") {
                    continue;
                }
                match std::fs::read_to_string(entry.path()) {
                    Ok(text) => sources.push((name, text)),
                    Err(err) => println!("cargo::warning=course format: {name}: {err}"),
                }
            }
        }
        Err(err) => println!("cargo::warning=course format: src/model: {err}"),
    }
    sources.sort();
    // FNV-1a, the same on every machine and for both kinds of line ending.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for (_, text) in &sources {
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            for byte in line.bytes().chain(*b"\n") {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    println!("cargo::rustc-env=COURSECRAFT_FORMAT={hash:016x}");
}
