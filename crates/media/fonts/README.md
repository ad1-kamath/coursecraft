# Bundled fonts (media crate)

- `Inter-*.ttf`: Inter, SIL OFL 1.1 (`OFL.txt`). See `crates/render/fonts/README.md`.
- `SymbolsFallback.ttf`: a 39-glyph subset of DejaVu Sans (`LICENSE-DejaVu.txt`).
- `SymbolsUnicode.ttf`: the **Unicode symbol font**, a subset of Noto Sans Symbols 2 (SIL OFL 1.1,
  `OFL-NotoSansSymbols2.txt`, Copyright 2022 The Noto Project Authors,
  <https://github.com/notofonts/symbols>). It holds exactly the characters of the bullet symbol
  tables in `crates/course/src/symbol_table.rs` (815 characters) and is used to draw bullet
  symbols, so they look the same in the editor and in the desktop and web players. It is a
  general Unicode symbol font; it is not a copy of any other font.

## Source and checks of `SymbolsUnicode.ttf`

| | |
|---|---|
| Upstream file | `ofl/notosanssymbols2/NotoSansSymbols2-Regular.ttf` in `google/fonts` at commit `4662aa00aa3cbe69de11428b65ead922c2ab9683` |
| Upstream SHA-256 | `7d5fb73b7ca67a6798101741f5d280a3d016a56a197afcd4199dbb57b4b82a21` |
| Upstream licence file | same commit, `ofl/notosanssymbols2/OFL.txt`, SHA-256 `b118dd41337806a5d4797052c77caf3bd096aed783e5eb21b4d11154351e1ac0` (kept as `OFL-NotoSansSymbols2.txt`) |
| Subset SHA-256 | `9eccbd4552a430b4b6739e32fc252d30cf3b27b0e9c388f8030a8ed77a378aa6` |

The licence has no Reserved Font Name, so the subset keeps the family name.

Regenerate (the code list is every character in `symbol_table.rs`; `scripts/gen-symbol-table.py`
writes that file from the font's character map and Unicode's published mapping data):

```sh
pyftsubset NotoSansSymbols2-Regular.ttf --unicodes-file=codes.txt --no-hinting --layout-features='' \
  --name-IDs='0,1,2,3,4,5,6,13,14' --drop-tables+=DSIG,GSUB,GPOS,GDEF,vhea,vmtx,gasp \
  --output-file=SymbolsUnicode.ttf
```

The render crate's test `every_mapped_symbol_is_in_the_bundled_font` fails if a mapped
character is missing from this file.
