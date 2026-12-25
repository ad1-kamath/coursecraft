//! Embed CourseCraft's interface catalogs from `locales/` at the repository root.
//!
//! - On desktop targets, `locales/<locale>/coursecraft.tsv` is always embedded
//!   with no environment variable required. Setting `CRAFT_I18N_DIR` overrides
//!   the source directory (either a repository/craft-i18n root containing
//!   `locales/`, or a folder of `<locale>/coursecraft.tsv` directories).
//! - On `wasm32`, because all 26 full catalogs exceed 1.5 MB compressed (~2.3 MB
//!   gzip), only each locale's `@id\tlanguage.name` row is embedded so the
//!   language picker always displays native language names immediately; full
//!   catalogs are fetched on demand at runtime.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo
)]

use std::env;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// This app's catalog name: `locales/<locale>/coursecraft.tsv`.
const APP: &str = "coursecraft";

fn main() {
    println!("cargo::rerun-if-env-changed=CRAFT_I18N_DIR");
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let is_wasm = target_arch == "wasm32";

    let default_root =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join("../..");

    let override_dir = env::var_os("CRAFT_I18N_DIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from);

    let entries = match override_dir {
        Some(dir) => match catalogs(&dir) {
            Ok(entries) => entries,
            Err(problem) => {
                println!("cargo::warning=craft-i18n: {problem}; falling back to repo locales/");
                catalogs(&default_root).unwrap_or_default()
            }
        },
        None => match catalogs(&default_root) {
            Ok(entries) => entries,
            Err(problem) => {
                println!("cargo::warning=craft-i18n: {problem}; the editor is English only");
                Vec::new()
            }
        },
    };

    write_source(&entries, is_wasm);
}

/// One locale's catalogs: (locale, shared catalog path, app catalog path).
type Entry = (String, Option<PathBuf>, PathBuf);

/// Find `<locale>/coursecraft.tsv` inside `dir/locales` (or directly in `dir`).
fn catalogs(dir: &Path) -> Result<Vec<Entry>, String> {
    if !dir.is_absolute() {
        return Err(format!(
            "CRAFT_I18N_DIR must be an absolute path, got {}",
            dir.display()
        ));
    }
    let nested = dir.join("locales");
    let locales = if nested.is_dir() {
        nested
    } else if dir.is_dir() {
        dir.to_path_buf()
    } else {
        return Err(format!("{} is not a locales directory", dir.display()));
    };
    let read = std::fs::read_dir(&locales)
        .map_err(|e| format!("cannot read {}: {e}", locales.display()))?;
    println!("cargo::rerun-if-changed={}", locales.display());
    let mut entries = Vec::new();
    for item in read.flatten() {
        let path = item.path();
        if !path.is_dir() {
            continue;
        }
        let app = path.join(format!("{APP}.tsv"));
        if !app.is_file() {
            continue;
        }
        let Some(code) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let shared = path.join("common.tsv");
        println!("cargo::rerun-if-changed={}", app.display());
        let shared = shared.is_file().then(|| {
            println!("cargo::rerun-if-changed={}", shared.display());
            shared
        });
        entries.push((code.to_owned(), shared, app));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(entries)
}

/// Extract only the `@id\tlanguage.name\t...` line for lightweight wasm embedding.
fn language_name_stub(app: &Path) -> String {
    let Ok(text) = std::fs::read_to_string(app) else {
        return String::new();
    };
    text.strip_prefix('\u{feff}')
        .unwrap_or(&text)
        .lines()
        .find(|line| line.starts_with("@id\tlanguage.name\t"))
        .map_or_else(String::new, |line| format!("{line}\n"))
}

/// Write `craft_i18n.rs` into `OUT_DIR`: always, so the crate needs no `cfg`.
fn write_source(entries: &[Entry], is_wasm: bool) {
    let mut src = String::from(
        "/// (locale, shared catalog, CourseCraft's catalog), one entry per locale; \"\" for a missing file.\n\
         pub static CRAFT_I18N: &craft_i18n::Embedded = &[\n",
    );
    for (code, shared, app) in entries {
        if is_wasm {
            let stub = language_name_stub(app);
            let _ = writeln!(src, "    ({code:?}, \"\", {stub:?}),");
        } else {
            // `{:?}` escapes Windows backslashes; the paths stay as given (no canonicalize).
            let shared = shared
                .as_ref()
                .map_or_else(|| "\"\"".to_owned(), |p| format!("include_str!({p:?})"));
            let _ = writeln!(src, "    ({code:?}, {shared}, include_str!({app:?})),");
        }
    }
    src.push_str("];\n");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap_or_default()).join("craft_i18n.rs");
    if let Err(err) = std::fs::write(&out, src) {
        println!("cargo::error=cannot write {}: {err}", out.display());
    }
}
