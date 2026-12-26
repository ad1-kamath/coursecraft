//! Extract all CourseCraft editor interface source texts to a 3-column TSV:
//!
//! ```text
//! context<TAB>source<TAB>location
//! ```
//!
//! Context is:
//! - empty (`""`) for plain/template strings and table labels
//! - a disambiguating word for `tc!("context", "source")`
//! - `@plural` for `one|other` plural templates
//! - `@id` for engine command ids (paired with an empty-context row for the English label)
//!
//! Usage:
//! - `cargo xtask i18n-texts` (writes `target/m111/source-texts.tsv`)
//! - `cargo xtask i18n-texts -o <path>`
//! - `cargo xtask i18n-texts --check-recorded <recorded.tsv>`

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// `(context, source) -> first file:line`.
pub type SourceMap = BTreeMap<(String, String), String>;

#[derive(Clone, Debug)]
struct Token {
    kind: TokKind,
    text: String,
    line: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokKind {
    Ident,
    Str,
    Punct(char),
}

fn is_test_file(path: &Path) -> bool {
    let base = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    base.ends_with("_tests.rs")
        || base == "tests.rs"
        || base == "test_harness.rs"
        || base.starts_with("bughunt_")
        || base == "uiux_allowlist.rs"
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") && !is_test_file(&path) {
            out.push(path);
        }
    }
}

/// Blank out `#[cfg(test)] mod ... { ... }` blocks while preserving line numbers.
fn strip_cfg_test_mods(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = bytes.to_vec();
    let marker = b"#[cfg(test)]";
    let mut from = 0usize;
    while let Some(rel) = bytes
        .get(from..)
        .and_then(|s| s.windows(marker.len()).position(|w| w == marker))
    {
        let start = from + rel;
        let line_start = bytes
            .get(..start)
            .and_then(|s| s.iter().rposition(|&b| b == b'\n'))
            .map_or(0, |p| p + 1);
        let prefix = bytes.get(line_start..start).unwrap_or(&[]);
        if !prefix.iter().all(u8::is_ascii_whitespace) {
            from = start + marker.len();
            continue;
        }
        let after = bytes.get(start + marker.len()..).unwrap_or(&[]);
        let after_str = std::str::from_utf8(after).unwrap_or("");
        let trimmed = after_str.trim_start();
        let ws_len = after_str.len().saturating_sub(trimmed.len());
        // Also handle attributes between `#[cfg(test)]` and `mod`/`fn`.
        if trimmed.starts_with("#[") {
            let Some(rel_end) = after_str.get(ws_len..).and_then(|s| s.find(']')) else {
                from = start + marker.len();
                continue;
            };
            let next_start = start + marker.len() + ws_len + rel_end + 1;
            let rest = bytes.get(next_start..).unwrap_or(&[]);
            let rest_str = std::str::from_utf8(rest).unwrap_or("");
            let next_trimmed = rest_str.trim_start();
            let extra_ws = rest_str.len().saturating_sub(next_trimmed.len());
            if next_trimmed.starts_with("mod ")
                || next_trimmed.starts_with("pub mod ")
                || next_trimmed.starts_with("pub(crate) mod ")
                || next_trimmed.starts_with("fn ")
                || next_trimmed.starts_with("pub fn ")
                || next_trimmed.starts_with("pub(crate) fn ")
                || next_trimmed.starts_with("async fn ")
            {
                let scan_start = next_start + extra_ws;
                let mut brace_pos = None;
                let mut j = scan_start;
                while j < bytes.len() {
                    let b = *bytes.get(j).unwrap_or(&0);
                    if b == b';' {
                        break;
                    }
                    if b == b'{' {
                        brace_pos = Some(j);
                        break;
                    }
                    j += 1;
                }
                if let Some(open) = brace_pos
                    && let Some(close) = find_matching_brace(bytes, open)
                {
                    for slot in out.iter_mut().take(close + 1).skip(start) {
                        if *slot != b'\n' {
                            *slot = b' ';
                        }
                    }
                    from = close + 1;
                } else {
                    from = scan_start + 1;
                }
            } else {
                from = next_start;
            }
            continue;
        }
        let is_mod = trimmed.starts_with("mod ")
            || trimmed.starts_with("pub mod ")
            || trimmed.starts_with("pub(crate) mod ");
        if !is_mod {
            // Also skip single `#[cfg(test)] fn ... { ... }` items.
            let is_fn = trimmed.starts_with("fn ")
                || trimmed.starts_with("pub fn ")
                || trimmed.starts_with("pub(crate) fn ")
                || trimmed.starts_with("async fn ");
            if !is_fn {
                from = start + marker.len();
                continue;
            }
        }
        let scan_start = start + marker.len() + ws_len;
        // Stop at `;` before `{` (e.g. `#[cfg(test)] mod foo;`).
        let mut brace_pos = None;
        let mut i = scan_start;
        while i < bytes.len() {
            let b = *bytes.get(i).unwrap_or(&0);
            if b == b';' {
                break;
            }
            if b == b'{' {
                brace_pos = Some(i);
                break;
            }
            i += 1;
        }
        let Some(open) = brace_pos else {
            from = scan_start + 1;
            continue;
        };
        let Some(close) = find_matching_brace(bytes, open) else {
            break;
        };
        for slot in out.iter_mut().take(close + 1).skip(start) {
            if *slot != b'\n' {
                *slot = b' ';
            }
        }
        from = close + 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Skip a raw string literal `r#"..."#` starting at `i`, returning the next index.
fn skip_raw_string(bytes: &[u8], i: usize) -> Option<usize> {
    let b = bytes.get(i).copied()?;
    let next = bytes.get(i + 1).copied().unwrap_or(0);
    if b != b'r' || !matches!(next, b'"' | b'#') {
        return None;
    }
    let mut hashes = 0usize;
    let mut j = i + 1;
    while bytes.get(j).copied() == Some(b'#') {
        hashes += 1;
        j += 1;
    }
    if bytes.get(j).copied() != Some(b'"') {
        return None;
    }
    j += 1;
    while j < bytes.len() {
        if bytes.get(j).copied() == Some(b'"') {
            let mut matched = 0usize;
            while matched < hashes && bytes.get(j + 1 + matched).copied() == Some(b'#') {
                matched += 1;
            }
            if matched == hashes {
                return Some(j + 1 + hashes);
            }
        }
        j += 1;
    }
    Some(j)
}

/// Skip a Rust string or char literal starting at `i`, returning the next index.
fn skip_quoted_literal(bytes: &[u8], i: usize) -> Option<usize> {
    let b = bytes.get(i).copied()?;
    let next = bytes.get(i + 1).copied().unwrap_or(0);
    if b == b'\'' {
        if next == b'\\' && i + 3 < bytes.len() && bytes.get(i + 3).copied() == Some(b'\'') {
            return Some(i + 4);
        }
        if i + 2 < bytes.len() && bytes.get(i + 2).copied() == Some(b'\'') {
            return Some(i + 3);
        }
        return None;
    }
    if b != b'"' {
        return None;
    }
    let mut j = i + 1;
    while j < bytes.len() {
        let c = *bytes.get(j).unwrap_or(&0);
        if c == b'\\' {
            j += 2;
            continue;
        }
        j += 1;
        if c == b'"' {
            break;
        }
    }
    Some(j)
}

fn find_matching_brace(bytes: &[u8], open: usize) -> Option<usize> {
    let mut i = open;
    let mut depth = 0usize;
    while i < bytes.len() {
        let b = *bytes.get(i).unwrap_or(&0);
        let next = bytes.get(i + 1).copied().unwrap_or(0);
        if b == b'/' && next == b'/' {
            while i < bytes.len() && bytes.get(i).copied() != Some(b'\n') {
                i += 1;
            }
            continue;
        }
        if b == b'/' && next == b'*' {
            i += 2;
            let mut cdepth = 1usize;
            while i + 1 < bytes.len() && cdepth > 0 {
                let c = *bytes.get(i).unwrap_or(&0);
                let n = *bytes.get(i + 1).unwrap_or(&0);
                if c == b'/' && n == b'*' {
                    cdepth += 1;
                    i += 2;
                } else if c == b'*' && n == b'/' {
                    cdepth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if let Some(after) = skip_raw_string(bytes, i).or_else(|| skip_quoted_literal(bytes, i)) {
            i = after;
            continue;
        }
        if b == b'{' {
            depth += 1;
        } else if b == b'}' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn unescape_rust_str(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars.get(i).copied().unwrap_or('\0');
        if c == '\\' && i + 1 < chars.len() {
            let nxt = chars.get(i + 1).copied().unwrap_or('\0');
            match nxt {
                '\n' => {
                    i += 2;
                    while i < chars.len()
                        && matches!(chars.get(i).copied(), Some(' ' | '\t' | '\r'))
                    {
                        i += 1;
                    }
                    continue;
                }
                '\r' => {
                    i += 2;
                    if chars.get(i).copied() == Some('\n') {
                        i += 1;
                    }
                    while i < chars.len()
                        && matches!(chars.get(i).copied(), Some(' ' | '\t' | '\r'))
                    {
                        i += 1;
                    }
                    continue;
                }
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => {}
                '"' => out.push('"'),
                '\'' => out.push('\''),
                '\\' => out.push('\\'),
                '0' => out.push('\0'),
                'u' if chars.get(i + 2).copied() == Some('{') => {
                    let mut j = i + 3;
                    let mut hex = String::new();
                    while j < chars.len() && chars.get(j).copied() != Some('}') {
                        hex.push(chars.get(j).copied().unwrap_or('\0'));
                        j += 1;
                    }
                    if let Ok(code) = u32::from_str_radix(&hex, 16)
                        && let Some(ch) = char::from_u32(code)
                    {
                        out.push(ch);
                        i = j + 1;
                        continue;
                    }
                    out.push(nxt);
                }
                _ => out.push(nxt),
            }
            i += 2;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

fn escape_tsv(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "")
}

fn skip_block_comment(chars: &[char], start: usize, line: &mut usize) -> usize {
    let mut i = start + 2;
    let mut depth = 1usize;
    while i < chars.len() && depth > 0 {
        let ch = chars.get(i).copied().unwrap_or('\0');
        let nx = chars.get(i + 1).copied().unwrap_or('\0');
        if ch == '\n' {
            *line += 1;
            i += 1;
        } else if ch == '/' && nx == '*' {
            depth += 1;
            i += 2;
        } else if ch == '*' && nx == '/' {
            depth -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    i
}

fn read_raw_string(chars: &[char], start: usize, line: &mut usize) -> Option<(Token, usize)> {
    let mut j = start + 1;
    let mut hashes = 0usize;
    while chars.get(j).copied() == Some('#') {
        hashes += 1;
        j += 1;
    }
    if chars.get(j).copied() != Some('"') {
        return None;
    }
    let start_line = *line;
    j += 1;
    let mut raw = String::new();
    while j < chars.len() {
        let ch = chars.get(j).copied().unwrap_or('\0');
        if ch == '"' && (0..hashes).all(|h| chars.get(j + 1 + h).copied() == Some('#')) {
            j += 1 + hashes;
            break;
        }
        if ch == '\n' {
            *line += 1;
        }
        raw.push(ch);
        j += 1;
    }
    Some((
        Token {
            kind: TokKind::Str,
            text: raw,
            line: start_line,
        },
        j,
    ))
}

fn read_normal_string(chars: &[char], start: usize, line: &mut usize) -> (Token, usize) {
    let start_line = *line;
    let mut i = start + 1;
    let mut raw = String::new();
    while i < chars.len() {
        let ch = chars.get(i).copied().unwrap_or('\0');
        if ch == '\\' && i + 1 < chars.len() {
            let nx = chars.get(i + 1).copied().unwrap_or('\0');
            raw.push(ch);
            raw.push(nx);
            if nx == '\n' {
                *line += 1;
            }
            i += 2;
            continue;
        }
        if ch == '\n' {
            *line += 1;
        }
        if ch == '"' {
            i += 1;
            break;
        }
        raw.push(ch);
        i += 1;
    }
    (
        Token {
            kind: TokKind::Str,
            text: unescape_rust_str(&raw),
            line: start_line,
        },
        i,
    )
}

fn tokenize(src: &str) -> Vec<Token> {
    let chars: Vec<char> = src.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;

    while i < chars.len() {
        let c = chars.get(i).copied().unwrap_or('\0');
        let next = chars.get(i + 1).copied().unwrap_or('\0');

        if c == '\n' {
            line += 1;
            i += 1;
        } else if c.is_whitespace() {
            i += 1;
        } else if c == '/' && next == '/' {
            while i < chars.len() && chars.get(i).copied() != Some('\n') {
                i += 1;
            }
        } else if c == '/' && next == '*' {
            i = skip_block_comment(&chars, i, &mut line);
        } else if c == 'r'
            && (next == '"' || next == '#')
            && let Some((tok, next_i)) = read_raw_string(&chars, i, &mut line)
        {
            tokens.push(tok);
            i = next_i;
        } else if c == '"' {
            let (tok, next_i) = read_normal_string(&chars, i, &mut line);
            tokens.push(tok);
            i = next_i;
        } else if c == '\'' {
            if chars.get(i + 1).copied() == Some('\\') {
                let mut j = i + 2;
                while j < chars.len() && chars.get(j).copied() != Some('\'') {
                    j += 1;
                }
                i = (j + 1).min(chars.len());
            } else if chars.get(i + 2).copied() == Some('\'') {
                i += 3;
            } else {
                tokens.push(Token {
                    kind: TokKind::Punct('\''),
                    text: "'".to_owned(),
                    line,
                });
                i += 1;
            }
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() {
                let ch = chars.get(i).copied().unwrap_or('\0');
                if ch.is_ascii_alphanumeric() || ch == '_' {
                    i += 1;
                } else {
                    break;
                }
            }
            let ident: String = chars.get(start..i).unwrap_or(&[]).iter().collect();
            tokens.push(Token {
                kind: TokKind::Ident,
                text: ident,
                line,
            });
        } else {
            tokens.push(Token {
                kind: TokKind::Punct(c),
                text: c.to_string(),
                line,
            });
            i += 1;
        }
    }
    tokens
}

fn record(map: &mut SourceMap, context: &str, source: &str, loc: &str) {
    if source.is_empty() {
        return;
    }
    map.entry((context.to_owned(), source.to_owned()))
        .or_insert_with(|| loc.to_owned());
}

fn is_punct(tokens: &[Token], idx: usize, ch: char) -> bool {
    tokens
        .get(idx)
        .is_some_and(|t| t.kind == TokKind::Punct(ch))
}

fn is_ident(tokens: &[Token], idx: usize, name: &str) -> bool {
    tokens
        .get(idx)
        .is_some_and(|t| t.kind == TokKind::Ident && t.text == name)
}

/// Split tokens starting just after `(` into top-level comma-separated argument slices.
fn call_args(tokens: &[Token], open_paren: usize) -> Vec<&[Token]> {
    let mut args = Vec::new();
    let mut depth = 0usize;
    let mut start = open_paren + 1;
    let mut i = start;
    while i < tokens.len() {
        if let Some(tok) = tokens.get(i) {
            match tok.kind {
                TokKind::Punct('(' | '[' | '{') => depth += 1,
                TokKind::Punct(')' | ']' | '}') => {
                    if depth == 0 {
                        if let Some(slice) = tokens.get(start..i)
                            && !slice.is_empty()
                        {
                            args.push(slice);
                        }
                        break;
                    }
                    depth -= 1;
                }
                TokKind::Punct(',') if depth == 0 => {
                    if let Some(slice) = tokens.get(start..i) {
                        args.push(slice);
                    }
                    start = i + 1;
                }
                _ => {}
            }
        }
        i += 1;
    }
    args
}

/// If an argument slice is a single string literal (optionally wrapped in parens), return it.
fn single_str(arg: &[Token]) -> Option<&Token> {
    let trimmed = strip_outer_parens(arg);
    if trimmed.len() == 1 && trimmed.first()?.kind == TokKind::Str {
        trimmed.first()
    } else {
        None
    }
}

fn strip_outer_parens(mut slice: &[Token]) -> &[Token] {
    while slice.len() >= 2
        && slice.first().is_some_and(|t| t.kind == TokKind::Punct('('))
        && slice.last().is_some_and(|t| t.kind == TokKind::Punct(')'))
    {
        let mut depth = 0usize;
        let mut matches_end = false;
        for (i, tok) in slice.iter().enumerate() {
            match tok.kind {
                TokKind::Punct('(') => depth += 1,
                TokKind::Punct(')') => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        matches_end = i + 1 == slice.len();
                        break;
                    }
                }
                _ => {}
            }
        }
        if matches_end {
            slice = slice.get(1..slice.len() - 1).unwrap_or(slice);
        } else {
            break;
        }
    }
    slice
}

fn scan_calls(rel: &str, tokens: &[Token], map: &mut SourceMap) {
    let mut i = 0usize;
    while i < tokens.len() {
        let Some(tok) = tokens.get(i) else {
            break;
        };
        if tok.kind != TokKind::Ident {
            i += 1;
            continue;
        }
        let loc = format!("{rel}:{}", tok.line);

        // `tl!("...")` / `tc!("ctx", "src")`
        if tok.text == "tl" && is_punct(tokens, i + 1, '!') && is_punct(tokens, i + 2, '(') {
            let args = call_args(tokens, i + 2);
            if let Some(a0) = args.first()
                && let Some(s) = single_str(a0)
            {
                record(map, "", &s.text, &loc);
            }
        } else if tok.text == "tc" && is_punct(tokens, i + 1, '!') && is_punct(tokens, i + 2, '(') {
            let args = call_args(tokens, i + 2);
            if let (Some(a0), Some(a1)) = (args.first(), args.get(1))
                && let Some(ctx) = single_str(a0)
                && let Some(src) = single_str(a1)
            {
                record(map, &ctx.text, &src.text, &loc);
            }
        } else if (tok.text == "translate_with"
            || tok.text == "fmt_rendered"
            || tok.text == "rendered_plain")
            && is_punct(tokens, i + 1, '(')
        {
            let args = call_args(tokens, i + 1);
            if let Some(a0) = args.first()
                && let Some(s) = single_str(a0)
            {
                record(map, "", &s.text, &loc);
            }
        } else if tok.text == "trn_count" && is_punct(tokens, i + 1, '(') {
            let args = call_args(tokens, i + 1);
            if let (Some(a1), Some(a2)) = (args.get(1), args.get(2))
                && let (Some(one), Some(other)) = (single_str(a1), single_str(a2))
            {
                record(
                    map,
                    "@plural",
                    &format!("{}|{}", one.text, other.text),
                    &loc,
                );
            }
        } else if (tok.text == "trn_decimal" || tok.text == "trn") && is_punct(tokens, i + 1, '(') {
            let args = call_args(tokens, i + 1);
            if let (Some(a2), Some(a3)) = (args.get(2), args.get(3))
                && let (Some(one), Some(other)) = (single_str(a2), single_str(a3))
            {
                record(
                    map,
                    "@plural",
                    &format!("{}|{}", one.text, other.text),
                    &loc,
                );
            }
        } else if tok.text == "tc" && is_punct(tokens, i + 1, '(') {
            let args = call_args(tokens, i + 1);
            let pair = if args.len() == 3 {
                (args.get(1), args.get(2))
            } else {
                (args.first(), args.get(1))
            };
            if let (Some(a_ctx), Some(a_src)) = pair
                && let (Some(ctx), Some(src)) = (single_str(a_ctx), single_str(a_src))
            {
                record(map, &ctx.text, &src.text, &loc);
            }
        } else if tok.text == "t"
            && is_punct(tokens, i + 1, '(')
            && i >= 2
            && is_punct(tokens, i - 1, '.')
            && is_ident(tokens, i - 2, "I18N")
        {
            let args = call_args(tokens, i + 1);
            if let Some(a1) = args.get(1)
                && let Some(s) = single_str(a1)
            {
                record(map, "", &s.text, &loc);
            }
        } else if tok.text == "tid" && is_punct(tokens, i + 1, '(') {
            let args = call_args(tokens, i + 1);
            if let (Some(a0), Some(a1)) = (args.first(), args.get(1))
                && let (Some(id), Some(label)) = (single_str(a0), single_str(a1))
            {
                record(map, "@id", &id.text, &loc);
                record(map, "", &label.text, &loc);
            }
        }
        i += 1;
    }
}

/// Struct field names that hold English UI text in tables.
const UI_TABLE_FIELDS: &[&str] = &[
    "label",
    "help",
    "reason",
    "title",
    "tooltip",
    "heading",
    "hint",
    "summary",
    "description",
    "caption",
    "disabled_reason",
    "empty",
    "placeholder",
];

/// Return true if token at `idx` sits inside a `#[serde(...)]` attribute.
fn in_serde_attr(tokens: &[Token], idx: usize) -> bool {
    let mut back = idx;
    let limit = idx.saturating_sub(24);
    while back > limit {
        back -= 1;
        if is_ident(tokens, back, "serde")
            && back >= 2
            && is_punct(tokens, back - 1, '[')
            && is_punct(tokens, back - 2, '#')
        {
            return true;
        }
        if is_punct(tokens, back, ';') || is_punct(tokens, back, '}') || is_punct(tokens, back, '{')
        {
            return false;
        }
    }
    false
}

/// Filter applied to non-explicit (table/label_fn) extractions so code strings never leak.
fn is_visible_ui_text(s: &str) -> bool {
    !looks_like_id_or_shortcut(s)
        && !s.contains("\\n--")
        && !s.starts_with("http://")
        && !s.starts_with("https://")
}

fn scan_tables(rel: &str, tokens: &[Token], map: &mut SourceMap, allow_name_field: bool) {
    let mut i = 0usize;
    while i + 2 < tokens.len() {
        let Some(name_tok) = tokens.get(i) else {
            break;
        };
        if name_tok.kind == TokKind::Ident
            && (UI_TABLE_FIELDS.contains(&name_tok.text.as_str())
                || (allow_name_field && name_tok.text == "name"))
            && is_punct(tokens, i + 1, ':')
            && let Some(val_tok) = tokens.get(i + 2)
            && val_tok.kind == TokKind::Str
            && is_visible_ui_text(&val_tok.text)
            && !in_serde_attr(tokens, i + 2)
        {
            let loc = format!("{rel}:{}", val_tok.line);
            record(map, "", &val_tok.text, &loc);
        }
        // `HELP_ENTRIES` tuples: `("control.id", "Help sentence.")`
        if rel.ends_with("ribbon/help.rs")
            && is_punct(tokens, i, '(')
            && let Some(id_tok) = tokens.get(i + 1)
            && id_tok.kind == TokKind::Str
            && is_punct(tokens, i + 2, ',')
            && let Some(help_tok) = tokens.get(i + 3)
            && help_tok.kind == TokKind::Str
            && help_tok.text.chars().any(char::is_alphabetic)
        {
            let loc = format!("{rel}:{}", help_tok.line);
            record(map, "", &help_tok.text, &loc);
        }
        i += 1;
    }
}

/// Scan `fn <label_fn>(...) -> &'static str { ... }` return string literals.
const LABEL_FN_NAMES: &[&str] = &[
    "label",
    "name",
    "title",
    "description",
    "help",
    "tooltip",
    "reason",
    "summary",
    "display_name",
    "kind_label",
    "status_label",
    "category_label",
    "section_label",
    "tab_label",
    "menu_label",
    "short_label",
    "long_label",
    "heading",
    "caption",
    "verb",
];

fn scan_label_fns(rel: &str, tokens: &[Token], map: &mut SourceMap) {
    let mut i = 0usize;
    while i + 2 < tokens.len() {
        if !is_ident(tokens, i, "fn") {
            i += 1;
            continue;
        }
        let Some(name_tok) = tokens.get(i + 1) else {
            break;
        };
        if name_tok.kind != TokKind::Ident || !LABEL_FN_NAMES.contains(&name_tok.text.as_str()) {
            i += 1;
            continue;
        }
        // Find opening `{` of the function body (check return type contains `str`).
        let mut j = i + 2;
        let mut saw_str = false;
        let mut body_open = None;
        while j < tokens.len() && j < i + 60 {
            if is_ident(tokens, j, "str") {
                saw_str = true;
            }
            if is_punct(tokens, j, '{') {
                body_open = Some(j);
                break;
            }
            if is_punct(tokens, j, ';') {
                break;
            }
            j += 1;
        }
        let Some(open) = body_open else {
            i += 1;
            continue;
        };
        if !saw_str {
            i = open + 1;
            continue;
        }
        // Walk body until matching `}`.
        let mut depth = 1usize;
        let mut k = open + 1;
        while k < tokens.len() && depth > 0 {
            if let Some(tok) = tokens.get(k) {
                match tok.kind {
                    TokKind::Punct('{') => depth += 1,
                    TokKind::Punct('}') => depth -= 1,
                    TokKind::Str => {
                        let prev = tokens.get(k.saturating_sub(1));
                        let is_context_arg = prev.is_some_and(|p| p.kind == TokKind::Punct('('))
                            && tokens
                                .get(k.saturating_sub(3))
                                .is_some_and(|p| p.text == "tc");
                        if !is_context_arg
                            && is_visible_ui_text(&tok.text)
                            && !in_serde_attr(tokens, k)
                        {
                            let loc = format!("{rel}:{}", tok.line);
                            record(map, "", &tok.text, &loc);
                        }
                    }
                    _ => {}
                }
            }
            k += 1;
        }
        i = k;
    }
}

/// Scan engine command registry definitions (`id: "a.b", ..., label: "A b"`).
fn scan_engine_commands(rel: &str, tokens: &[Token], map: &mut SourceMap) {
    let mut i = 0usize;
    while i + 2 < tokens.len() {
        if is_ident(tokens, i, "id")
            && is_punct(tokens, i + 1, ':')
            && let Some(id_tok) = tokens.get(i + 2)
            && id_tok.kind == TokKind::Str
            && id_tok.text.contains('.')
            && id_tok
                .text
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.')
        {
            let mut j = i + 3;
            while j + 2 < tokens.len() && j < i + 120 {
                if is_punct(tokens, j, '}') {
                    break;
                }
                if is_ident(tokens, j, "label")
                    && is_punct(tokens, j + 1, ':')
                    && let Some(label_tok) = tokens.get(j + 2)
                    && label_tok.kind == TokKind::Str
                {
                    let loc = format!("{rel}:{}", id_tok.line);
                    record(map, "@id", &id_tok.text, &loc);
                    record(map, "", &label_tok.text, &loc);
                }
                if is_ident(tokens, j, "menu")
                    && is_punct(tokens, j + 1, ':')
                    && let Some(menu_tok) = tokens.get(j + 2)
                    && menu_tok.kind == TokKind::Str
                    && let Some((_, leaf)) = menu_tok.text.rsplit_once('/')
                    && !leaf.is_empty()
                {
                    let loc = format!("{rel}:{}", menu_tok.line);
                    record(map, "", leaf, &loc);
                }
                j += 1;
            }
        }
        i += 1;
    }
}

fn looks_like_id_or_shortcut(s: &str) -> bool {
    if s.is_empty() || !s.chars().any(char::is_alphabetic) {
        return true;
    }
    let t = s.trim();
    if t.is_empty() {
        return true;
    }
    // Special tokens (`<|endoftext|>`, `<0xB8>`), HTML tags, URLs, hex colours.
    if (t.starts_with("<|") && t.ends_with("|>"))
        || (t.starts_with("<0x") && t.ends_with('>'))
        || t.starts_with("http://")
        || t.starts_with("https://")
        || t.starts_with("mailto:")
        || (t.starts_with('#')
            && matches!(t.len(), 4 | 5 | 7 | 9)
            && t.bytes().skip(1).all(|b| b.is_ascii_hexdigit()))
    {
        return true;
    }
    // Multipart headers, CLI flags, Rust paths (`Foo::bar`).
    if t.starts_with("--")
        || t.contains("Content-Disposition")
        || t.contains("CourseCraftBoundary")
        || t.contains("{boundary}")
        || (!t.contains(' ') && t.contains("::"))
    {
        return true;
    }
    // JSON objects/arrays or Rust format debug strings (`{foo:?}`, `{n:08x}`).
    if (t.starts_with('{') && t.ends_with('}') && (t.contains('"') || t.contains(':')))
        || (t.starts_with('[') && t.ends_with(']'))
        || t.contains("{:?}")
        || t.contains(":?}")
        || t.contains(":0")
        || t.contains(":.")
        || t.contains("{}")
    {
        return true;
    }
    // JSON pointers (`/scenes/{si}/slides/{li}`, `/object/definition/...`).
    if t.starts_with('/') && !t.contains(' ') {
        return true;
    }
    // SCREAMING_SNAKE_CASE constants and 4-byte magic tags (`CARGO_PKG_VERSION`, `OTTO`, `RIFF`).
    if !t.contains(' ')
        && t.contains('_')
        && t.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    {
        return true;
    }
    if matches!(t, "OTTO" | "RIFF") {
        return true;
    }
    // File names with code/asset extensions.
    if !t.contains(' ')
        && [
            ".json", ".png", ".jpg", ".jpeg", ".gif", ".svg", ".webp", ".wav", ".mp3", ".mp4",
            ".webm", ".vtt", ".srt", ".ttf", ".otf", ".woff2", ".html", ".htm", ".xml", ".txt",
            ".csv", ".tsv", ".pdf", ".pptx", ".docx", ".story", ".zip", ".rs", ".md", ".wasm",
            ".cctheme", ".xliff", ".cc", ".js", ".css",
        ]
        .iter()
        .any(|ext| t.to_ascii_lowercase().ends_with(ext))
    {
        return true;
    }
    // Snake/kebab/dot ids (`slide.add`, `group_font`, `text-box`, `deco-field-2`) with no spaces.
    if !s.contains(' ')
        && (s.contains('.') || s.contains('_') || s.contains('/') || s.contains('-'))
        && s.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-' | b'/')
        })
    {
        return true;
    }
    // camelCase ids (`itemOver`, `accentBorderCallout1`) with no spaces.
    if !s.contains(' ')
        && s.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && s.bytes().any(|b| b.is_ascii_uppercase())
        && s.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return true;
    }
    // Single lowercase word ids (`home`, `insert`, `slides`, `fade`).
    if !s.contains(' ')
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
        return true;
    }
    // Keyboard shortcuts (`Ctrl+Shift+S`, `F5`).
    if s.starts_with("Ctrl+")
        || s.starts_with("Alt+")
        || s.starts_with("Shift+")
        || s.starts_with("Cmd+")
    {
        return true;
    }
    false
}

/// Extract UI strings passed directly to helper functions that call `tl!` internally,
/// plus positional table literals in `ribbon/spec.rs`, `ribbon/contextual.rs`, `design_gallery.rs`,
/// `theme_packs.rs`, `shortcuts.rs`, and `insert_text.rs`.
fn scan_helpers_and_positional(rel: &str, tokens: &[Token], map: &mut SourceMap) {
    // 1. Helper calls whose argument is passed to `tl!` inside the helper.
    let helper_rules: &[(&str, &[usize])] = &[
        ("inspector_row", &[1]),
        ("inspector_row_state", &[1]),
        ("trigger_row", &[1]),
        ("row", &[1]),
        ("row_with_help", &[1, 2]),
        ("section_header", &[1]),
        ("tooltip_with_shortcut", &[1]),
        ("open_ai_settings_with_notice", &[1]),
        ("show_ai_not_ready", &[1]),
    ];
    let mut i = 0usize;
    while i < tokens.len() {
        let Some(tok) = tokens.get(i) else {
            break;
        };
        let loc = format!("{rel}:{}", tok.line);
        if tok.kind == TokKind::Ident
            && is_punct(tokens, i + 1, '(')
            && let Some((_, indices)) = helper_rules.iter().find(|(n, _)| *n == tok.text.as_str())
        {
            let args = call_args(tokens, i + 1);
            for &idx in *indices {
                if let Some(a) = args.get(idx)
                    && let Some(s) = single_str(a)
                    && !looks_like_id_or_shortcut(&s.text)
                {
                    record(map, "", &s.text, &loc);
                }
            }
        }
        // 2. Scan `ribbon/spec.rs` and `ribbon/contextual.rs` for string literals
        // that aren't ids, command keys, or shortcuts (catches positional `item(...)`,
        // `action_item(...)`, `menu_entry(...)`, etc.).
        if (rel.ends_with("ribbon/spec.rs")
            || rel.ends_with("ribbon/mod.rs")
            || rel.ends_with("ribbon/contextual.rs")
            || rel.ends_with("ribbon/gallery.rs")
            || rel.ends_with("ribbon/help.rs")
            || rel.ends_with("ribbon/path_options.rs")
            || rel.ends_with("ribbon/effect_art.rs")
            || rel.ends_with("theme_packs.rs")
            || rel.ends_with("theme_dialog.rs")
            || rel.ends_with("design_gallery.rs")
            || rel.ends_with("insert_text.rs")
            || rel.ends_with("question.rs")
            || rel.ends_with("question_form.rs")
            || rel.ends_with("shortcuts.rs")
            || rel.ends_with("dock.rs")
            || rel.ends_with("panels.rs")
            || rel.ends_with("properties/mod.rs")
            || rel.ends_with("properties/shape_text.rs")
            || rel.ends_with("properties/inputs.rs")
            || rel.ends_with("properties/course.rs")
            || rel.ends_with("properties/slide.rs")
            || rel.ends_with("properties/table_chart.rs")
            || rel.ends_with("properties/media.rs")
            || rel.ends_with("properties/size.rs")
            || rel.ends_with("picture_style.rs")
            || rel.ends_with("effect_3d_ui.rs")
            || rel.ends_with("anim_panel.rs")
            || rel.ends_with("shape_effects.rs")
            || rel.ends_with("file_page.rs")
            || rel.ends_with("course_settings.rs")
            || rel.ends_with("course_settings_output.rs")
            || rel.ends_with("slide_size_dialog.rs")
            || rel.ends_with("insert_slide_dialog.rs")
            || rel.ends_with("ai_settings.rs")
            || rel.ends_with("alt_text.rs")
            || rel.ends_with("transcription.rs")
            || rel.ends_with("export_dialog.rs")
            || rel.ends_with("preferences.rs")
            || rel.ends_with("menu.rs")
            || rel.ends_with("triggers.rs")
            || rel.ends_with("states.rs")
            || rel.ends_with("layers.rs")
            || rel.ends_with("timeline.rs")
            || rel.ends_with("timeline_menu.rs")
            || rel.ends_with("timeline_timing.rs")
            || rel.ends_with("bullets_dialog.rs")
            || rel.ends_with("focus_order.rs")
            || rel.ends_with("interaction_gallery.rs")
            || rel.ends_with("publish.rs")
            || rel.ends_with("status.rs")
            || rel.ends_with("text_styles_ui.rs")
            || rel.ends_with("media_library.rs")
            || rel.ends_with("comments_panel.rs")
            || rel.ends_with("cursor_dialog.rs")
            || rel.ends_with("audio_ai.rs")
            || rel.ends_with("ai_assess.rs")
            || rel.ends_with("ai_write.rs")
            || rel.ends_with("canvas/mod.rs")
            || rel.ends_with("variables.rs")
            || rel.ends_with("video_editor.rs")
            || rel.ends_with("icon_ui.rs")
            || rel.ends_with("outline.rs")
            || rel.ends_with("pretend_lms.rs")
            || rel.ends_with("crates/course/src/design.rs")
            || rel.ends_with("crates/course/src/effects.rs")
            || rel.ends_with("crates/course/src/table_style.rs")
            || rel.ends_with("crates/course/src/named_styles.rs")
            || rel.ends_with("crates/course/src/feedback_layouts.rs")
            || rel.ends_with("crates/engine/src/theme_packs.rs"))
            && tok.kind == TokKind::Str
            && !looks_like_id_or_shortcut(&tok.text)
            && !in_serde_attr(tokens, i)
        {
            record(map, "", &tok.text, &loc);
        }
        // Include exact percentage / aspect ratio labels used in ribbon pickers.
        if (rel.ends_with("ribbon/spec.rs") || rel.ends_with("ribbon/mod.rs"))
            && tok.kind == TokKind::Str
            && (tok.text.ends_with('%') || tok.text.contains(':'))
            && tok.text.len() <= 8
            && tok.text.bytes().any(|b| b.is_ascii_digit())
            && tok
                .text
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'%' | b':' | b'.'))
        {
            record(map, "", &tok.text, &loc);
        }
        // 3. Record `panel.<Variant>` @id entries used by command search.
        if rel.ends_with("dock.rs")
            && is_ident(tokens, i, "Panel")
            && is_punct(tokens, i + 1, ':')
            && is_punct(tokens, i + 2, ':')
            && let Some(variant) = tokens.get(i + 3)
            && variant.kind == TokKind::Ident
            && variant.text != "ALL"
            && variant.text.chars().next().is_some_and(char::is_uppercase)
        {
            record(map, "@id", &format!("panel.{}", variant.text), &loc);
        }
        // 4. Record `(key, "one", "other")` dynamic plural tuples in `theme_packs.rs` & `design_gallery.rs`.
        if is_punct(tokens, i, '(')
            && let Some(a) = tokens.get(i + 1)
            && a.kind == TokKind::Str
            && is_punct(tokens, i + 2, ',')
            && let Some(b) = tokens.get(i + 3)
            && b.kind == TokKind::Str
            && a.text.contains("{n}")
            && b.text.contains("{n}")
        {
            record(map, "@plural", &format!("{}|{}", a.text, b.text), &loc);
        }
        if is_punct(tokens, i, '(')
            && let Some(k) = tokens.get(i + 1)
            && k.kind == TokKind::Str
            && is_punct(tokens, i + 2, ',')
            && let Some(a) = tokens.get(i + 3)
            && a.kind == TokKind::Str
            && is_punct(tokens, i + 4, ',')
            && let Some(b) = tokens.get(i + 5)
            && b.kind == TokKind::Str
            && b.text.contains("{n}")
        {
            record(map, "@plural", &format!("{}|{}", a.text, b.text), &loc);
        }
        i += 1;
    }
}

/// Add runtime course-crate table labels directly from `coursecraft_course`.
fn add_course_tables(map: &mut SourceMap) {
    for def in coursecraft_course::EFFECTS {
        record(map, "", def.label(false), "crates/course/src/effects.rs");
        record(map, "", def.label(true), "crates/course/src/effects.rs");
        record(
            map,
            "",
            def.category.label(),
            "crates/course/src/effects.rs",
        );
        for opt in def.options {
            record(map, "", opt.label(), "crates/course/src/effects.rs");
        }
    }
    for def in coursecraft_course::SPOTLIGHT_EFFECTS {
        record(map, "", def.entrance_label, "crates/course/src/effects.rs");
        record(map, "", def.exit_label, "crates/course/src/effects.rs");
    }
    for def in coursecraft_course::EMPHASIS {
        record(map, "", def.label, "crates/course/src/effects.rs");
    }
    for def in coursecraft_course::TRANSITIONS {
        record(map, "", def.label, "crates/course/src/effects.rs");
    }
    for shape in coursecraft_course::SHAPE_CATALOG {
        record(map, "", shape.label, "crates/course/src/shapes.rs");
        record(
            map,
            "",
            shape.category.label(),
            "crates/course/src/shapes.rs",
        );
    }
    for state in coursecraft_course::BUILTIN_STATES {
        record(map, "", state, "crates/course/src/model/types.rs");
    }
    for b in coursecraft_course::BUILTINS {
        record(map, "", b.description(), "crates/course/src/builtins.rs");
    }
    for check in coursecraft_course::MANUAL_CHECKS {
        record(map, "", check, "crates/course/src/audit.rs");
    }
    // Built-in theme pack names (kept as proper names in translations).
    for (name, loc) in [
        (
            "Atlas",
            "crates/engine/src/commands/builtin_designs/packs/atlas.rs",
        ),
        (
            "Signal",
            "crates/engine/src/commands/builtin_designs/packs/signal.rs",
        ),
        (
            "Orchard",
            "crates/engine/src/commands/builtin_designs/packs/orchard.rs",
        ),
        (
            "Harbour",
            "crates/engine/src/commands/builtin_designs/packs/harbour.rs",
        ),
        (
            "Kite",
            "crates/engine/src/commands/builtin_designs/packs/kite.rs",
        ),
        (
            "Ledger",
            "crates/engine/src/commands/builtin_designs/packs/ledger.rs",
        ),
    ] {
        record(map, "", name, loc);
    }
}

/// Add dynamic `tc!` combinations where the source string comes from a helper function
/// or table rather than a literal at the `tc!` call site.
fn add_dynamic_contexts(map: &mut SourceMap) {
    for (ctx, src, loc) in [
        (
            "comment status",
            "Open",
            "crates/ui-egui/src/comments_panel.rs",
        ),
        (
            "comment status",
            "Fixed",
            "crates/ui-egui/src/comments_panel.rs",
        ),
        (
            "comment status",
            "Won't fix",
            "crates/ui-egui/src/comments_panel.rs",
        ),
        (
            "comment status",
            "Resolved",
            "crates/ui-egui/src/comments_panel.rs",
        ),
        (
            "comment status",
            "All",
            "crates/ui-egui/src/comments_panel.rs",
        ),
        ("colour", "Black", "crates/ui-egui/src/ribbon/spec.rs"),
        ("colour", "White", "crates/ui-egui/src/ribbon/spec.rs"),
        ("colour", "Red", "crates/ui-egui/src/ribbon/spec.rs"),
        ("colour", "Blue", "crates/ui-egui/src/ribbon/spec.rs"),
        ("colour", "Green", "crates/ui-egui/src/ribbon/spec.rs"),
        ("colour", "Orange", "crates/ui-egui/src/ribbon/spec.rs"),
        ("colour", "Grey", "crates/ui-egui/src/ribbon/spec.rs"),
        ("font weight", "Black", "crates/ui-egui/src/ribbon/mod.rs"),
        ("font weight", "Thin", "crates/ui-egui/src/ribbon/mod.rs"),
        (
            "font weight",
            "ExtraLight",
            "crates/ui-egui/src/ribbon/mod.rs",
        ),
        ("font weight", "Light", "crates/ui-egui/src/ribbon/mod.rs"),
        ("font weight", "Regular", "crates/ui-egui/src/ribbon/mod.rs"),
        ("font weight", "Medium", "crates/ui-egui/src/ribbon/mod.rs"),
        (
            "font weight",
            "Semibold",
            "crates/ui-egui/src/ribbon/mod.rs",
        ),
        (
            "font weight",
            "SemiBold",
            "crates/ui-egui/src/ribbon/mod.rs",
        ),
        ("font weight", "Bold", "crates/ui-egui/src/ribbon/mod.rs"),
        (
            "font weight",
            "Extra Bold",
            "crates/ui-egui/src/ribbon/mod.rs",
        ),
        (
            "font weight",
            "ExtraBold",
            "crates/ui-egui/src/ribbon/mod.rs",
        ),
        ("verb", "Open…", "crates/ui-egui/src/ribbon/spec.rs"),
        ("verb", "Format", "crates/ui-egui/src/ribbon/spec.rs"),
        ("noun", "Format", "crates/ui-egui/src/ribbon/spec.rs"),
        ("theme", "Light", "crates/ui-egui/src/preferences.rs"),
        (
            "compression",
            "Light",
            "crates/ui-egui/src/course_settings_output.rs",
        ),
        ("object state", "Normal", "crates/ui-egui/src/states.rs"),
        ("spacing", "Normal", "crates/ui-egui/src/ribbon/spec.rs"),
        ("question bank", "Draw", "crates/ui-egui/src/ribbon/spec.rs"),
        ("pen", "Draw", "crates/ui-egui/src/ribbon/spec.rs"),
        ("timeline", "Cue", "crates/ui-egui/src/timeline.rs"),
        ("people", "Characters", "crates/ui-egui/src/ribbon/spec.rs"),
        (
            "object position",
            "Position",
            "crates/ui-egui/src/properties/mod.rs",
        ),
        ("object state", "State", "crates/ui-egui/src/states.rs"),
        // Icon picker category names (derived from Material icon metadata).
        ("", "Alert", "crates/ui-egui/src/icon_ui.rs"),
        ("", "Communication", "crates/ui-egui/src/icon_ui.rs"),
        ("", "Device", "crates/ui-egui/src/icon_ui.rs"),
        ("", "Editor", "crates/ui-egui/src/icon_ui.rs"),
        ("", "Hardware", "crates/ui-egui/src/icon_ui.rs"),
        ("", "Maps", "crates/ui-egui/src/icon_ui.rs"),
        ("", "Navigation", "crates/ui-egui/src/icon_ui.rs"),
        ("", "Notification", "crates/ui-egui/src/icon_ui.rs"),
        ("", "Places", "crates/ui-egui/src/icon_ui.rs"),
        ("", "Social", "crates/ui-egui/src/icon_ui.rs"),
        // Strings passed via constants or library errors shown through `tl!`.
        (
            "",
            "Shared across all states — exit state editing to change",
            "crates/ui-egui/src/lib.rs",
        ),
        ("", "Choose a model.", "crates/ai/src/lib.rs"),
        ("", "Connected", "crates/ai/src/agents.rs"),
        (
            "",
            "Download cancelled.",
            "crates/transcribe/src/download.rs",
        ),
        (
            "",
            "Object has no text to check.",
            "crates/course/src/audit.rs",
        ),
        ("", "Enter the endpoint's base URL.", "crates/ai/src/lib.rs"),
        (
            "",
            "The AI returned no summary bullet points.",
            "crates/ui-egui/src/ai_write.rs",
        ),
        (
            "",
            "The outline has no scenes.",
            "crates/ui-egui/src/outline.rs",
        ),
        ("", "16:9", "crates/ui-egui/src/slide_size_dialog.rs"),
        ("", "4:3", "crates/ui-egui/src/slide_size_dialog.rs"),
        ("", "1:1", "crates/ui-egui/src/slide_size_dialog.rs"),
        ("", "25%", "crates/ui-egui/src/ribbon/mod.rs"),
        ("", "50%", "crates/ui-egui/src/ribbon/mod.rs"),
        ("", "75%", "crates/ui-egui/src/ribbon/mod.rs"),
    ] {
        record(map, ctx, src, loc);
    }
}

/// A file's path below the repository, with `/` on every system.
fn relative_name(repo_root: &Path, path: &Path) -> String {
    path.strip_prefix(repo_root)
        .unwrap_or(path)
        .display()
        .to_string()
        .replace('\\', "/")
}

/// Read a source file with plain line ends (a Windows checkout may have CRLF).
fn read_source(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map(|raw| raw.replace("\r\n", "\n"))
        .map_err(|e| format!("{}: {e}", path.display()))
}

pub fn extract(repo_root: &Path) -> Result<SourceMap, String> {
    let mut map: SourceMap = BTreeMap::new();

    for base in ["crates/ui-egui/src", "apps/coursecraft/src"] {
        let mut files = Vec::new();
        collect_rs_files(&repo_root.join(base), &mut files);
        for path in files {
            let rel = relative_name(repo_root, &path);
            let raw = read_source(&path)?;
            let stripped = strip_cfg_test_mods(&raw);
            let tokens = tokenize(&stripped);
            scan_calls(&rel, &tokens, &mut map);
            let allow_name = rel.ends_with("effects.rs")
                || rel.ends_with("insert_text.rs")
                || rel.ends_with("design_gallery.rs")
                || rel.ends_with("shape_gallery.rs")
                || rel.ends_with("interaction_gallery.rs");
            scan_tables(&rel, &tokens, &mut map, allow_name);
            scan_label_fns(&rel, &tokens, &mut map);
            scan_helpers_and_positional(&rel, &tokens, &mut map);
        }
    }

    // Specific course tables and transcription model metadata shown via `tl!`.
    // Built-in slide content, AI prompts/multipart headers, serde names, and
    // learner player labels are intentionally excluded.
    let mut course_files = Vec::new();
    collect_rs_files(&repo_root.join("crates/course/src"), &mut course_files);
    for path in course_files {
        let rel = relative_name(repo_root, &path);
        let wanted = rel.ends_with("effects.rs")
            || rel.ends_with("shapes.rs")
            || rel.ends_with("table_style.rs")
            || rel.ends_with("named_styles.rs")
            || rel.ends_with("design.rs")
            || rel.ends_with("feedback_layouts.rs")
            || rel.ends_with("builtins.rs")
            || rel.ends_with("model/objects.rs");
        if !wanted {
            continue;
        }
        let raw = read_source(&path)?;
        let stripped = strip_cfg_test_mods(&raw);
        let tokens = tokenize(&stripped);
        if rel.ends_with("model/objects.rs") {
            scan_label_fns(&rel, &tokens, &mut map);
            continue;
        }
        let allow_name = rel.ends_with("design.rs")
            || rel.ends_with("shapes.rs")
            || rel.ends_with("table_style.rs")
            || rel.ends_with("named_styles.rs");
        scan_tables(&rel, &tokens, &mut map, allow_name);
        scan_label_fns(&rel, &tokens, &mut map);
        scan_helpers_and_positional(&rel, &tokens, &mut map);
    }
    let reg_path = repo_root.join("crates/transcribe/src/registry.rs");
    if reg_path.is_file() {
        let rel = "crates/transcribe/src/registry.rs";
        let raw = read_source(&reg_path)?;
        let stripped = strip_cfg_test_mods(&raw);
        let tokens = tokenize(&stripped);
        scan_tables(rel, &tokens, &mut map, false);
        scan_label_fns(rel, &tokens, &mut map);
        let mut j = 0usize;
        while j + 2 < tokens.len() {
            if (is_ident(&tokens, j, "speed_note")
                || is_ident(&tokens, j, "accuracy_note")
                || is_ident(&tokens, j, "display_name"))
                && is_punct(&tokens, j + 1, ':')
                && let Some(val) = tokens.get(j + 2)
                && val.kind == TokKind::Str
                && is_visible_ui_text(&val.text)
            {
                record(&mut map, "", &val.text, &format!("{rel}:{}", val.line));
            }
            j += 1;
        }
    }

    let agents_path = repo_root.join("crates/ai/src/agents.rs");
    if agents_path.is_file() {
        let rel = "crates/ai/src/agents.rs";
        let raw = read_source(&agents_path)?;
        let stripped = strip_cfg_test_mods(&raw);
        let tokens = tokenize(&stripped);
        scan_label_fns(rel, &tokens, &mut map);
    }

    // Engine command registry (`@id` + English label), built-in design gallery
    // titles/descriptions, and built-in theme pack names/descriptions.
    // Built-in slide design layouts are slide content, not interface text.
    let mut engine_files = Vec::new();
    collect_rs_files(&repo_root.join("crates/engine/src"), &mut engine_files);
    for path in engine_files {
        let rel = relative_name(repo_root, &path);
        let raw = read_source(&path)?;
        let stripped = strip_cfg_test_mods(&raw);
        let tokens = tokenize(&stripped);
        scan_engine_commands(&rel, &tokens, &mut map);
        if rel.ends_with("pretend_lms.rs") || rel.ends_with("theme_packs.rs") {
            scan_tables(&rel, &tokens, &mut map, false);
            scan_helpers_and_positional(&rel, &tokens, &mut map);
        } else if rel.ends_with("builtin_designs.rs") {
            scan_tables(&rel, &tokens, &mut map, false);
            scan_label_fns(&rel, &tokens, &mut map);
        } else if rel.contains("builtin_designs/packs/") && !rel.ends_with("mod.rs") {
            // Only the pack's `about` description (and `name` added above).
            let mut j = 0usize;
            while j + 2 < tokens.len() {
                if (is_ident(&tokens, j, "about") || is_ident(&tokens, j, "tagline"))
                    && is_punct(&tokens, j + 1, ':')
                    && let Some(val) = tokens.get(j + 2)
                    && val.kind == TokKind::Str
                    && is_visible_ui_text(&val.text)
                {
                    record(&mut map, "", &val.text, &format!("{rel}:{}", val.line));
                }
                j += 1;
            }
        }
    }

    add_course_tables(&mut map);
    add_dynamic_contexts(&mut map);

    Ok(map)
}

fn write_tsv(map: &SourceMap, out_path: &Path) -> Result<(), String> {
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let mut buf = String::from("context\tsource\tlocation\n");
    for ((ctx, src), loc) in map {
        buf.push_str(&escape_tsv(ctx));
        buf.push('\t');
        buf.push_str(&escape_tsv(src));
        buf.push('\t');
        buf.push_str(loc);
        buf.push('\n');
    }
    std::fs::write(out_path, buf).map_err(|e| format!("{}: {e}", out_path.display()))
}

fn check_recorded(map: &SourceMap, recorded_path: &Path) -> Result<(), String> {
    let raw = std::fs::read_to_string(recorded_path)
        .map_err(|e| format!("{}: {e}", recorded_path.display()))?;
    let mut missing = Vec::new();
    let mut total = 0usize;
    for line in raw.lines() {
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, '\t');
        let ctx = parts.next().unwrap_or("");
        let src = parts.next().unwrap_or("");
        if src.is_empty() {
            continue;
        }
        total += 1;
        if ctx == "@id" {
            let mut id_parts = src.splitn(2, "\\t");
            let id = id_parts.next().unwrap_or("");
            let label = id_parts.next().unwrap_or("");
            if !map.contains_key(&("@id".to_owned(), id.to_owned())) {
                missing.push(format!("@id\t{id}"));
            }
            if !label.is_empty() && !map.contains_key(&(String::new(), label.to_owned())) {
                missing.push(format!("\t{label}"));
            }
        } else if !map.contains_key(&(ctx.to_owned(), src.to_owned())) {
            missing.push(format!("{ctx}\t{src}"));
        }
    }
    if missing.is_empty() {
        println!("i18n-texts: verified all {total} recorded lookups are present in source list.");
        Ok(())
    } else {
        missing.sort();
        missing.dedup();
        Err(format!(
            "i18n-texts: {} of {total} recorded lookup(s) missing from source list:\n{}",
            missing.len(),
            missing.join("\n")
        ))
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("xtask has no parent directory")?;
    let mut out_path = root.join("target/m111/source-texts.tsv");
    let mut recorded_path: Option<PathBuf> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args.get(i).map(String::as_str) {
            Some("-o" | "--output") => {
                if let Some(p) = args.get(i + 1) {
                    out_path = PathBuf::from(p);
                    i += 2;
                    continue;
                }
                return Err("missing value for -o / --output".to_owned());
            }
            Some("--check-recorded") => {
                if let Some(p) = args.get(i + 1) {
                    recorded_path = Some(PathBuf::from(p));
                    i += 2;
                    continue;
                }
                return Err("missing value for --check-recorded".to_owned());
            }
            Some(other) => {
                return Err(format!("unknown i18n-texts argument: {other}"));
            }
            None => break,
        }
    }

    let map = extract(root)?;
    write_tsv(&map, &out_path)?;
    println!("Wrote {} source texts to {}", map.len(), out_path.display());

    if let Some(rec) = recorded_path {
        check_recorded(&map, &rec)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every translated row must belong to a text the app still shows. The list is
    /// read from the sources here, so the check needs no generated file.
    #[test]
    fn catalog_rows_are_in_the_source_list() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root");
        let source = extract(root).expect("source texts");
        let keys: std::collections::BTreeSet<(String, String)> = source
            .keys()
            .map(|(ctx, src)| (escape_tsv(ctx), escape_tsv(src)))
            .collect();
        let mut catalogs = 0usize;
        let mut bad = Vec::new();
        for entry in std::fs::read_dir(root.join("locales")).expect("locales") {
            let path = entry.expect("locale entry").path().join("coursecraft.tsv");
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            catalogs += 1;
            for line in text.lines() {
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let mut cols = line.split('\t');
                let (Some(ctx), Some(src)) = (cols.next(), cols.next()) else {
                    continue;
                };
                if ctx == "@msg" || (ctx == "@id" && src == "language.name") {
                    continue;
                }
                if !keys.contains(&(ctx.to_owned(), src.to_owned())) {
                    bad.push(format!("{}: {ctx:?} {src:?}", path.display()));
                }
            }
        }
        assert_eq!(catalogs, 26, "one catalog per offered language");
        assert!(
            bad.is_empty(),
            "rows not in the source list:\n{}",
            bad.join("\n")
        );
    }
}
