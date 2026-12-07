//! Bounded reading of a SCORM zip: every entry is inflated up front under the
//! limits, so the rest of the importer works on plain bytes.

use std::collections::HashMap;

use craft_zip::{Archive, Budget, Error as ZipError};

use crate::{Limits, ScormImportError};

/// The inflated entries of a package, by name.
pub(crate) struct Package {
    entries: Vec<(String, Option<Vec<u8>>)>,
    exact: HashMap<String, usize>,
    lower: HashMap<String, usize>,
}

/// Floor of the expansion cap, so a tiny package of small files is never refused.
const RATIO_FLOOR: u64 = 1024 * 1024;
/// Most times a package may grow when inflated.
const RATIO: u64 = 100;

impl Package {
    /// Index and inflate `bytes`, refusing anything over `limits` or the expansion ratio.
    pub(crate) fn open(bytes: &[u8], limits: &Limits) -> Result<Package, ScormImportError> {
        let ratio_cap = (bytes.len() as u64).saturating_mul(RATIO).max(RATIO_FLOOR);
        let (cap, what) = if ratio_cap <= limits.max_total_bytes {
            (ratio_cap, "expansion ratio")
        } else {
            (limits.max_total_bytes, "package size")
        };
        let zip_limits = craft_zip::Limits {
            max_entries: limits.max_entries as u64,
            max_total_bytes: cap,
        };
        let mut archive = Archive::open(bytes, zip_limits).map_err(|e| open_error(e, what))?;
        let names: Vec<String> = archive
            .names()
            .map(|n| n.into_owned())
            .filter(|n| !n.ends_with('/'))
            .collect();
        let mut budget = Budget::new(what, cap);
        let mut package = Package {
            entries: Vec::new(),
            exact: HashMap::new(),
            lower: HashMap::new(),
        };
        for name in names {
            // The budget mirrors the archive's own total so the breach reads in our terms.
            let data = match archive.read(&name, limits.max_part_bytes) {
                Ok(Some(d)) => d,
                Ok(None) => continue,
                Err(e) => return Err(open_error(e, what)),
            };
            budget
                .charge(data.len() as u64)
                .map_err(|e| ScormImportError::Limit(e.what))?;
            let index = package.entries.len();
            package.exact.entry(name.clone()).or_insert(index);
            package.lower.entry(name.to_lowercase()).or_insert(index);
            package.entries.push((name, Some(data)));
        }
        Ok(package)
    }

    /// The bytes of the entry named exactly `path`.
    pub(crate) fn get(&self, path: &str) -> Option<&[u8]> {
        let i = *self.exact.get(path)?;
        self.entries.get(i).and_then(|(_, d)| d.as_deref())
    }

    /// Move the bytes of the entry named exactly `path` out of the package.
    pub(crate) fn take(&mut self, path: &str) -> Option<Vec<u8>> {
        let i = *self.exact.get(path)?;
        self.entries.get_mut(i)?.1.take()
    }

    /// The stored name matching `path`: exact, else ignoring case. Query and fragment are dropped.
    pub(crate) fn find(&self, path: &str) -> Option<&str> {
        let clean = path.split(['?', '#']).next().unwrap_or("");
        let decoded = resolve("", clean)?;
        let i = self
            .exact
            .get(&decoded)
            .or_else(|| self.lower.get(&decoded.to_lowercase()))?;
        self.entries.get(*i).map(|(n, _)| n.as_str())
    }

    /// Every stored name, in archive order.
    pub(crate) fn paths(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(n, _)| n.as_str())
    }
}

fn open_error(e: ZipError, what: &'static str) -> ScormImportError {
    match e {
        ZipError::NotZip(_) => ScormImportError::NotAZip,
        ZipError::TooManyEntries { .. } | ZipError::TooManyEndRecords(_) => {
            ScormImportError::Limit("entry count")
        }
        ZipError::EntryTooLarge { .. } => ScormImportError::Limit("part size"),
        ZipError::BudgetSpent { .. } => ScormImportError::Limit(what),
        // A damaged or encrypted entry: the package cannot be trusted as a whole.
        ZipError::Entry { .. } | ZipError::Write(_) => ScormImportError::NotAZip,
    }
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Percent-decode one path segment, refusing encoded separators, null bytes, invalid UTF-8,
/// backslashes, colons, and control characters.
fn decode_segment(seg: &str) -> Option<String> {
    let bytes = seg.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%' {
            if let (Some(&hi), Some(&lo)) = (bytes.get(i + 1), bytes.get(i + 2))
                && let (Some(h), Some(l)) = (hex_nibble(hi), hex_nibble(lo))
            {
                let decoded = (h << 4) | l;
                if decoded == b'/' || decoded == b'\\' || decoded == 0 {
                    return None;
                }
                out.push(decoded);
                i += 3;
                continue;
            }
            out.push(b'%');
            i += 1;
        } else {
            out.push(b);
            i += 1;
        }
    }
    let decoded = String::from_utf8(out).ok()?;
    if decoded.contains(['/', '\\', ':']) || decoded.chars().any(char::is_control) {
        return None;
    }
    Some(decoded)
}

/// Resolve `reference` against the folder of `base_file`, staying inside the package.
///
/// `None` for an absolute path, a path climbing above the root, a backslash, a colon (a
/// scheme or drive), a control character, invalid UTF-8, encoded separators (`%2f`, `%5c`,
/// `%00`), or an empty result. Query and fragment are dropped.
pub(crate) fn resolve(base_file: &str, reference: &str) -> Option<String> {
    let reference = reference.split(['?', '#']).next().unwrap_or("");
    if reference.is_empty() || reference.starts_with('/') {
        return None;
    }
    let mut parts: Vec<String> = match base_file.rfind('/') {
        Some(i) => base_file
            .get(..i)?
            .split('/')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
        None => Vec::new(),
    };
    for raw_seg in reference.split('/') {
        let seg = decode_segment(raw_seg)?;
        match seg.as_str() {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(seg),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}
