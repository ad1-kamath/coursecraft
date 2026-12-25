#!/usr/bin/env python3
"""Generate the tiny Google Sans subset containing only the native language names.

Reads `@id\tlanguage.name\t...` from every `locales/*/coursecraft.tsv` and writes
`crates/render/fonts/GoogleSans-LanguageNames.ttf` (static wght=400 instance,
OpenType layout features preserved) so Indic conjuncts and Arabic joining shape
correctly on frame 0 in the web editor before the full `GoogleSans.ttf` finishes
downloading.

Usage:
    python3 scripts/gen-language-names-font.py
"""

from __future__ import annotations

import gzip
import pathlib
import subprocess
import sys
import tempfile

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC_FONT = REPO_ROOT / "crates/render/fonts/GoogleSans.ttf"
OUT_FONT = REPO_ROOT / "crates/render/fonts/GoogleSans-LanguageNames.ttf"
LOCALES_DIR = REPO_ROOT / "locales"


def collect_language_name_chars() -> str:
    chars: set[str] = set("English ()Automatic (system)")
    found = 0
    for catalog in sorted(LOCALES_DIR.glob("*/coursecraft.tsv")):
        for line in catalog.read_text(encoding="utf-8").splitlines():
            if line.startswith("@id\tlanguage.name\t"):
                name = line.split("\t", 2)[2]
                chars.update(name)
                found += 1
                break
    if found == 0:
        raise RuntimeError(f"no @id language.name entries found under {LOCALES_DIR}")
    print(f"Collected {len(chars)} unique characters from {found} locale names.")
    return "".join(sorted(chars))


def main() -> int:
    if not SRC_FONT.is_file():
        print(f"missing source font: {SRC_FONT}", file=sys.stderr)
        return 1
    text = collect_language_name_chars()
    with tempfile.TemporaryDirectory() as tmp:
        subset_var = pathlib.Path(tmp) / "subset-var.ttf"
        subprocess.run(
            [
                "pyftsubset",
                str(SRC_FONT),
                f"--text={text}",
                "--layout-features=*",
                "--no-hinting",
                "--desubroutinize",
                "--drop-tables+=DSIG",
                f"--output-file={subset_var}",
            ],
            check=True,
        )
        subprocess.run(
            [
                sys.executable,
                "-m",
                "fontTools.varLib.instancer",
                str(subset_var),
                "wght=400",
                "-o",
                str(OUT_FONT),
            ],
            check=True,
        )
    raw = OUT_FONT.read_bytes()
    print(
        f"Wrote {OUT_FONT.relative_to(REPO_ROOT)} "
        f"({len(raw) / 1024.0:.1f} KiB raw, {len(gzip.compress(raw)) / 1024.0:.1f} KiB gzip)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
