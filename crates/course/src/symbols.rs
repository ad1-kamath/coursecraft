//! Symbol fonts as Unicode: the code tables behind the bullet Symbol window and the
//! PowerPoint importer.
//!
//! A bullet is always stored as a Unicode character and drawn with the bundled Unicode
//! symbol font, so it looks the same in the editor, the desktop player and the web player.
//! The tables come from Unicode's published data (see `symbol_table.rs`); a code with no
//! mapping, or whose character the bundled font cannot draw, is simply not offered.

use crate::symbol_table::{SYMBOL, WEBDINGS, WINGDINGS, WINGDINGS_2, WINGDINGS_3};

/// A legacy symbol font whose codes map to Unicode characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SymbolFont {
    Wingdings,
    Wingdings2,
    Wingdings3,
    Webdings,
    Symbol,
}

impl SymbolFont {
    /// Every font, in the order the Symbol window lists them.
    pub const ALL: [SymbolFont; 5] = [
        SymbolFont::Wingdings,
        SymbolFont::Wingdings2,
        SymbolFont::Wingdings3,
        SymbolFont::Webdings,
        SymbolFont::Symbol,
    ];

    /// The font's family name as a document names it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Wingdings => "Wingdings",
            Self::Wingdings2 => "Wingdings 2",
            Self::Wingdings3 => "Wingdings 3",
            Self::Webdings => "Webdings",
            Self::Symbol => "Symbol",
        }
    }

    /// The font a family name refers to (case and spaces ignored), if it is one of the five.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        let key: String = name
            .chars()
            .filter(|c| !c.is_whitespace())
            .flat_map(char::to_lowercase)
            .collect();
        match key.as_str() {
            "wingdings" => Some(Self::Wingdings),
            "wingdings2" => Some(Self::Wingdings2),
            "wingdings3" => Some(Self::Wingdings3),
            "webdings" => Some(Self::Webdings),
            "symbol" => Some(Self::Symbol),
            _ => None,
        }
    }

    fn table(self) -> &'static [(u8, char)] {
        match self {
            Self::Wingdings => WINGDINGS,
            Self::Wingdings2 => WINGDINGS_2,
            Self::Wingdings3 => WINGDINGS_3,
            Self::Webdings => WEBDINGS,
            Self::Symbol => SYMBOL,
        }
    }

    /// Every mapped `(code, character)` pair, in code order.
    #[must_use]
    pub fn entries(self) -> &'static [(u8, char)] {
        self.table()
    }
}

/// The Unicode character for `code` in `font`, or `None` when it has no mapping the bundled
/// symbol font can draw.
#[must_use]
pub fn symbol_font_to_unicode(font: SymbolFont, code: u8) -> Option<char> {
    let table = font.table();
    table
        .binary_search_by_key(&code, |(c, _)| *c)
        .ok()
        .and_then(|i| table.get(i))
        .map(|(_, ch)| *ch)
}

/// The Unicode character for a bullet character a document wrote in a symbol font.
///
/// `ch` is either the code itself (`'§'` is code `0xA7`) or the same code in the private-use
/// area (`U+F0A7`), the two forms PowerPoint files use.
#[must_use]
pub fn symbol_char_to_unicode(font: SymbolFont, ch: char) -> Option<char> {
    let value = u32::from(ch);
    let code = match value {
        0x21..=0xFF => value,
        0xF021..=0xF0FF => value - 0xF000,
        _ => return None,
    };
    symbol_font_to_unicode(font, u8::try_from(code).ok()?)
}

/// Every character any symbol table maps, once, in Unicode order: the "Unicode symbols" set
/// the bundled font draws.
#[must_use]
pub fn unicode_symbol_chars() -> Vec<char> {
    let mut all: Vec<char> = SymbolFont::ALL
        .iter()
        .flat_map(|f| f.table().iter().map(|(_, c)| *c))
        .collect();
    all.sort_unstable();
    all.dedup();
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_powerpoint_bullets_map_to_their_unicode_characters() {
        assert_eq!(
            symbol_font_to_unicode(SymbolFont::Symbol, 0xB7),
            Some('\u{2022}')
        );
        assert_eq!(
            symbol_font_to_unicode(SymbolFont::Wingdings, 0xA7),
            Some('\u{25AA}')
        );
        assert_eq!(
            symbol_font_to_unicode(SymbolFont::Wingdings, 0xFC),
            Some('\u{2713}')
        );
        assert_eq!(
            symbol_font_to_unicode(SymbolFont::Wingdings, 0x76),
            Some('\u{2756}')
        );
        assert_eq!(
            symbol_font_to_unicode(SymbolFont::Wingdings, 0x71),
            Some('\u{2751}')
        );
        assert_eq!(
            symbol_font_to_unicode(SymbolFont::Wingdings, 0x6E),
            Some('\u{25FC}')
        );
        assert_eq!(
            symbol_font_to_unicode(SymbolFont::Wingdings, 0xD8),
            Some('\u{2B9A}')
        );
    }

    #[test]
    fn tables_are_sorted_and_unique_by_code() {
        for font in SymbolFont::ALL {
            let codes: Vec<u8> = font.entries().iter().map(|(c, _)| *c).collect();
            assert!(codes.windows(2).all(|w| w[0] < w[1]), "{}", font.name());
            assert!(!codes.is_empty());
        }
    }

    #[test]
    fn a_character_may_be_a_raw_code_or_in_the_private_use_area() {
        assert_eq!(
            symbol_char_to_unicode(SymbolFont::Wingdings, '§'),
            Some('\u{25AA}')
        );
        assert_eq!(
            symbol_char_to_unicode(SymbolFont::Wingdings, '\u{F0A7}'),
            Some('\u{25AA}')
        );
        assert_eq!(
            symbol_char_to_unicode(SymbolFont::Wingdings, '\u{2022}'),
            None
        );
        assert_eq!(symbol_char_to_unicode(SymbolFont::Wingdings, ' '), None);
    }

    #[test]
    fn font_names_are_found_loosely() {
        assert_eq!(
            SymbolFont::from_name(" wingdings 2"),
            Some(SymbolFont::Wingdings2)
        );
        assert_eq!(SymbolFont::from_name("Arial"), None);
    }

    #[test]
    fn the_unicode_set_has_no_duplicates() {
        let all = unicode_symbol_chars();
        assert!(all.len() > 500);
        assert!(all.windows(2).all(|w| w[0] < w[1]));
    }
}
