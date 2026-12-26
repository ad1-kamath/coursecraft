//! Small painted marks for symbols the bundled fonts have no character for.
//!
//! A character no bundled font covers draws as a filled box. The interface therefore only
//! uses characters the bundled fonts have, and paints the other marks.

use coursecraft_render::Icon;
use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Align2, Atom, Color32, FontFamily, FontId, Stroke, Vec2, pos2, vec2};

/// Width of the caret at the end of a menu button.
pub(crate) const CARET_WIDTH: f32 = 10.0;

/// The caret at the end of a button that opens a menu, in the button's text colour:
/// `ui.menu_button((label, caret()), …)`.
pub(crate) fn caret() -> Atom<'static> {
    Atom::paint(vec2(CARET_WIDTH, CARET_WIDTH), |ui, args| {
        ui.painter().text(
            args.rect.center(),
            Align2::CENTER_CENTER,
            Icon::CaretDown.codepoint(),
            FontId::new(CARET_WIDTH, FontFamily::Name("phosphor".into())),
            args.fallback_text_color,
        );
    })
}

/// An arrow pointing along `direction` (screen axes, y down), in the button's text colour.
pub(crate) fn arrow(direction: Vec2) -> Atom<'static> {
    Atom::paint(Vec2::splat(12.0), move |ui, args| {
        let dir = direction.normalized();
        if !dir.is_finite() || dir == Vec2::ZERO {
            return;
        }
        let stroke = Stroke::new(1.3, args.fallback_text_color);
        let center = args.rect.center();
        let (tail, tip) = (center - dir * 5.0, center + dir * 5.0);
        ui.painter().line_segment([tail, tip], stroke);
        for side in [dir.rot90(), -dir.rot90()] {
            let back = tip - dir * 3.5 + side * 3.5;
            ui.painter()
                .line_segment([tip, pos2(back.x, back.y)], stroke);
        }
    })
}

/// "x" with a small lowered 2: the mark of Subscript. Superscript has a character.
pub(crate) fn subscript_mark() -> LayoutJob {
    let format = |size: f32, valign: Align| TextFormat {
        font_id: FontId::new(size, FontFamily::Name("inter-medium".into())),
        color: Color32::PLACEHOLDER,
        valign,
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    job.append(
        "x",
        0.0,
        format(coursecraft_render::SIZE_BODY, Align::Center),
    );
    job.append("2", 0.0, format(8.5, Align::Max));
    job
}

#[cfg(test)]
mod tests {
    use coursecraft_media::text_metrics::bundled_fonts_can_draw;
    use std::path::{Path, PathBuf};

    /// Source files with interface text. Test modules hold other people's scripts and
    /// text that is never drawn.
    fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("source folder") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// Modules a parent declares under `#[cfg(test)]`.
    fn test_modules(files: &[(PathBuf, String)]) -> Vec<String> {
        let mut out = Vec::new();
        for (_, text) in files {
            let mut gated = false;
            for line in text.lines().map(str::trim) {
                if line.starts_with("#[") {
                    gated |= line == "#[cfg(test)]";
                    continue;
                }
                if gated
                    && let Some(name) = line
                        .rsplit_once("mod ")
                        .and_then(|(_, rest)| rest.strip_suffix(';'))
                {
                    out.push(name.to_owned());
                }
                gated = false;
            }
        }
        out
    }

    /// The string and character literals of `source`, unescaped, with their line numbers.
    /// Comments are skipped, and so is everything from an inline test module on.
    fn literals(source: &str) -> Vec<(usize, String)> {
        let source = source
            .find("#[cfg(test)]\nmod ")
            .filter(|at| {
                !source[*at..]
                    .lines()
                    .nth(1)
                    .is_some_and(|l| l.ends_with(';'))
            })
            .map_or(source, |at| &source[..at]);
        let chars: Vec<char> = source.chars().collect();
        let mut out = Vec::new();
        let (mut i, mut line) = (0, 1);
        let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
        while i < chars.len() {
            match at(i) {
                '\n' => line += 1,
                '/' if at(i + 1) == '/' => {
                    while i < chars.len() && at(i) != '\n' {
                        i += 1;
                    }
                    continue;
                }
                'r' if (at(i + 1) == '"' || at(i + 1) == '#')
                    && !at(i.wrapping_sub(1)).is_alphanumeric() =>
                {
                    let mut hashes = 0;
                    while at(i + 1 + hashes) == '#' {
                        hashes += 1;
                    }
                    if at(i + 1 + hashes) == '"' {
                        i += 2 + hashes;
                        let start = line;
                        let mut text = String::new();
                        while i < chars.len()
                            && !(at(i) == '"' && (1..=hashes).all(|n| at(i + n) == '#'))
                        {
                            line += usize::from(at(i) == '\n');
                            text.push(at(i));
                            i += 1;
                        }
                        i += hashes;
                        out.push((start, text));
                    }
                }
                '"' => {
                    let start = line;
                    let mut text = String::new();
                    i += 1;
                    while i < chars.len() && at(i) != '"' {
                        line += usize::from(at(i) == '\n');
                        if at(i) == '\\' {
                            i += 1;
                            if at(i) == 'u' {
                                let hex: String =
                                    chars[i + 2..].iter().take_while(|c| **c != '}').collect();
                                i += hex.len() + 2;
                                text.extend(
                                    u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32),
                                );
                            }
                        } else {
                            text.push(at(i));
                        }
                        i += 1;
                    }
                    out.push((start, text));
                }
                '\'' if at(i + 1) != '\\' && at(i + 2) == '\'' => {
                    out.push((line, at(i + 1).to_string()));
                    i += 2;
                }
                '\'' if at(i + 1) == '\\' => {
                    if at(i + 2) == 'u' {
                        let hex: String =
                            chars[i + 4..].iter().take_while(|c| **c != '}').collect();
                        out.extend(
                            u32::from_str_radix(&hex, 16)
                                .ok()
                                .and_then(char::from_u32)
                                .map(|c| (line, c.to_string())),
                        );
                        i += hex.len() + 5;
                    } else {
                        i += 3;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        out
    }

    /// Characters that are compared or searched for and never drawn, by file name.
    fn not_drawn(file: &str, ch: char) -> bool {
        // Icons are drawn from the bundled icon font, which its own tests check.
        ('\u{E000}'..='\u{F8FF}').contains(&ch)
            // The shortcut names ask the loaded fonts before they use a Mac key symbol.
            || (file == "menu.rs" && matches!(ch, '⌫' | '⌘' | '⇧' | '⌥'))
            // BOM strip prefix, RLM constant, and Devanagari danda delimiters, never drawn.
            || (file == "i18n.rs" && matches!(ch, '\u{FEFF}' | '\u{200F}' | '।' | '॥'))
    }

    /// True when `ch` belongs to a CJK script (system font required on desktop).
    fn is_cjk_char(ch: char) -> bool {
        matches!(
            ch as u32,
            0x3000..=0x303F // CJK symbols and punctuation
                | 0x3040..=0x30FF // Hiragana & Katakana
                | 0x3400..=0x4DBF // CJK Extension A
                | 0x4E00..=0x9FFF // CJK Unified Ideographs
                | 0xAC00..=0xD7AF // Hangul Syllables
                | 0xFF00..=0xFFEF // Fullwidth forms
        )
    }

    /// Line range (1-indexed, inclusive) of `fn missing_cjk_font_notice(` in `i18n.rs`.
    fn cjk_notice_lines(source: &str) -> Option<(usize, usize)> {
        let start_byte = source.find("pub fn missing_cjk_font_notice(")?;
        let start_line = source[..start_byte].bytes().filter(|&b| b == b'\n').count() + 1;
        let open_rel = source[start_byte..].find('{')?;
        let mut depth = 0usize;
        let mut end_byte = source.len();
        for (rel, ch) in source[start_byte + open_rel..].char_indices() {
            if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth -= 1;
                if depth == 0 {
                    end_byte = start_byte + open_rel + rel;
                    break;
                }
            }
        }
        let end_line = source[..end_byte].bytes().filter(|&b| b == b'\n').count() + 1;
        Some((start_line, end_line))
    }

    #[test]
    fn interface_text_only_uses_characters_the_bundled_fonts_have() {
        // `bundled_fonts_can_draw` reads the font files this app ships. The fallback faces
        // a workspace build may add to egui are absent from it on purpose: the released
        // editor does not have them.
        let mut paths = Vec::new();
        sources(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut paths,
        );
        // Labels of places in a course come from the course crate.
        for name in ["strings.rs", "lib.rs"] {
            paths.push(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../course/src")
                    .join(name),
            );
        }
        let files: Vec<(PathBuf, String)> = paths
            .into_iter()
            .map(|path| {
                // A Windows checkout ends lines with CRLF.
                let text = std::fs::read_to_string(&path)
                    .expect("source file")
                    .replace("\r\n", "\n");
                (path, text)
            })
            .collect();
        let test_modules = test_modules(&files);
        let mut missing = Vec::new();
        let mut seen = 0;
        for (path, text) in &files {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            if test_modules.iter().any(|m| *m == stem) {
                continue;
            }
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            let cjk_lines = (file == "i18n.rs")
                .then(|| cjk_notice_lines(text))
                .flatten();
            for (line, literal) in literals(text) {
                seen += 1;
                let in_cjk_notice =
                    cjk_lines.is_some_and(|(start, end)| (start..=end).contains(&line));
                for ch in literal.chars() {
                    // CJK fallback notices intentionally contain CJK characters for languages
                    // that use a system CJK font rather than a bundled font; their English
                    // halves and every other literal in `i18n.rs` are still checked below.
                    if in_cjk_notice && is_cjk_char(ch) {
                        continue;
                    }
                    if !bundled_fonts_can_draw(ch) && !not_drawn(&file, ch) {
                        missing.push(format!("{file}:{line} U+{:04X} in {literal:?}", ch as u32));
                    }
                }
            }
        }
        assert!(seen > 5000, "only {seen} literals were read");
        assert!(
            missing.is_empty(),
            "characters that draw as boxes:\n{}",
            missing.join("\n")
        );
    }

    #[test]
    fn the_literal_reader_sees_escapes_and_skips_comments() {
        let source = "// \"\u{25be}\"\nlet a = \"x\\u{2082}\\\"\"; let b = '\\u{25BE}'; let c = r#\"\u{2248}\"#;\n#[cfg(test)]\nmod tests { let d = \"no\"; }";
        let found: Vec<String> = literals(source).into_iter().map(|(_, s)| s).collect();
        assert_eq!(found, vec!["x\u{2082}", "\u{25be}", "\u{2248}"]);
    }
}
