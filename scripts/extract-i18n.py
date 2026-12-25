#!/usr/bin/env python3
"""Extract all editor interface source texts from Rust code to a TSV file.

Usage:
    python3 scripts/extract-i18n.py
    python3 scripts/extract-i18n.py -o target/m111/source-texts.tsv

Columns:
    kind     plain | context | id | plural | template
    context  disambiguation context, command id, or empty
    source   English source text (for plural: `one|other`)
    location first file:line where it is used (relative to repo root)
"""

import argparse
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SCAN_DIRS = ["crates/ui-egui/src", "apps/coursecraft/src"]


def is_test_file(path: str) -> bool:
    base = os.path.basename(path)
    return (
        base.endswith("_tests.rs")
        or base == "tests.rs"
        or base == "test_harness.rs"
        or base.startswith("bughunt_")
        or base == "uiux_allowlist.rs"
    )


def strip_cfg_test(code: str) -> str:
    """Replace any #[cfg(test)] mod ... { ... } block with newlines to keep line numbers."""
    out = list(code)
    for m in re.finditer(
        r"(?m)^[ \t]*#\[cfg\(test\)\]\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{", code
    ):
        start = m.start()
        brace = code.find("{", m.end() - 1)
        depth = 0
        i = brace
        n = len(code)
        while i < n:
            c = code[i]
            if c == '"':
                i += 1
                while i < n:
                    if code[i] == "\\" and i + 1 < n:
                        i += 2
                        continue
                    if code[i] == '"':
                        i += 1
                        break
                    i += 1
                continue
            if c == "/" and i + 1 < n and code[i + 1] == "/":
                while i < n and code[i] != "\n":
                    i += 1
                continue
            if c == "{":
                depth += 1
            elif c == "}":
                depth -= 1
                if depth == 0:
                    for k in range(start, i + 1):
                        if out[k] != "\n":
                            out[k] = " "
                    break
            i += 1
    return "".join(out)


def strip_comments(code: str) -> str:
    out = []
    i = 0
    n = len(code)
    while i < n:
        c = code[i]
        if c == '"':
            out.append(c)
            i += 1
            while i < n:
                ch = code[i]
                out.append(ch)
                if ch == "\\" and i + 1 < n:
                    out.append(code[i + 1])
                    i += 2
                    continue
                if ch == '"':
                    i += 1
                    break
                i += 1
        elif c == "r" and i + 1 < n and code[i + 1] in ("#", '"'):
            j = i + 1
            hashes = 0
            while j < n and code[j] == "#":
                hashes += 1
                j += 1
            if j < n and code[j] == '"':
                out.append(code[i : j + 1])
                i = j + 1
                end = '"' + "#" * hashes
                k = code.find(end, i)
                if k == -1:
                    out.append(code[i:])
                    break
                out.append(code[i : k + len(end)])
                i = k + len(end)
            else:
                out.append(c)
                i += 1
        elif c == "'" and i + 1 < n:
            m = re.match(r"'(?:\\.|[^'\\])'", code[i : i + 6])
            if m:
                out.append(m.group(0))
                i += len(m.group(0))
            else:
                out.append(c)
                i += 1
        elif c == "/" and i + 1 < n and code[i + 1] == "/":
            while i < n and code[i] != "\n":
                out.append(" ")
                i += 1
        elif c == "/" and i + 1 < n and code[i + 1] == "*":
            depth = 1
            i += 2
            out.append("  ")
            while i < n and depth > 0:
                if code[i] == "/" and i + 1 < n and code[i + 1] == "*":
                    depth += 1
                    out.append("  ")
                    i += 2
                elif code[i] == "*" and i + 1 < n and code[i + 1] == "/":
                    depth -= 1
                    out.append("  ")
                    i += 2
                else:
                    out.append("\n" if code[i] == "\n" else " ")
                    i += 1
        else:
            out.append(c)
            i += 1
    return "".join(out)


def unescape_rust_str(raw: str) -> str:
    # Handle backslash line continuations and basic escapes
    raw = re.sub(r"\\\n[ \t]*", "", raw)
    out = []
    i = 0
    while i < len(raw):
        if raw[i] == "\\" and i + 1 < len(raw):
            nxt = raw[i + 1]
            if nxt == "n":
                out.append("\\n")
            elif nxt == "t":
                out.append("\\t")
            elif nxt == "r":
                out.append("\\r")
            elif nxt == '"':
                out.append('"')
            elif nxt == "\\":
                out.append("\\")
            elif nxt == "u" and raw[i + 2 : i + 3] == "{":
                end = raw.find("}", i + 3)
                if end != -1:
                    try:
                        out.append(chr(int(raw[i + 3 : end], 16)))
                        i = end + 1
                        continue
                    except ValueError:
                        pass
                out.append(raw[i : i + 2])
            else:
                out.append(nxt)
            i += 2
        else:
            out.append(raw[i])
            i += 1
    return "".join(out).replace("\t", "\\t").replace("\n", "\\n").replace("\r", "")


STR_LIT = r'"((?:[^"\\]|\\.)*)"'

RE_TL = re.compile(r"\btl!\s*\(\s*" + STR_LIT + r"\s*\)")
RE_TC = re.compile(r"\btc!\s*\(\s*" + STR_LIT + r"\s*,\s*" + STR_LIT + r"\s*,?\s*\)")
RE_TRANSLATE_WITH = re.compile(r"\btranslate_with\s*\(\s*" + STR_LIT)
RE_TRN_COUNT = re.compile(
    r"\btrn_count\s*\([^,]+,\s*" + STR_LIT + r"\s*,\s*" + STR_LIT + r"\s*,?\s*\)"
)
RE_TRN_DECIMAL = re.compile(
    r"\btrn_decimal\s*\([^,]+,[^,]+,\s*"
    + STR_LIT
    + r"\s*,\s*"
    + STR_LIT
    + r"\s*,?\s*\)"
)
RE_I18N_TRN = re.compile(
    r"\bI18N\.trn\s*\([^,]+,[^,]+,\s*" + STR_LIT + r"\s*,\s*" + STR_LIT + r"\s*,?\s*\)"
)
RE_I18N_TC = re.compile(
    r"\bI18N\.tc\s*\([^,]+,\s*" + STR_LIT + r"\s*,\s*" + STR_LIT + r"\s*,?\s*\)"
)
RE_CMD_REG = re.compile(r'\bid:\s*"([a-z0-9_.]+)"[^}]*?\blabel:\s*"((?:[^"\\]|\\.)*)"', re.S)


def record(entries: dict, kind: str, context: str, source: str, location: str) -> None:
    if not source:
        return
    key = (kind, context, source)
    if key not in entries:
        entries[key] = location


def scan_file(rel: str, code: str, entries: dict) -> None:
    for m in RE_TC.finditer(code):
        ln = code[: m.start()].count("\n") + 1
        record(
            entries,
            "context",
            unescape_rust_str(m.group(1)),
            unescape_rust_str(m.group(2)),
            f"{rel}:{ln}",
        )
    for m in RE_I18N_TC.finditer(code):
        ln = code[: m.start()].count("\n") + 1
        record(
            entries,
            "context",
            unescape_rust_str(m.group(1)),
            unescape_rust_str(m.group(2)),
            f"{rel}:{ln}",
        )
    for m in RE_TL.finditer(code):
        ln = code[: m.start()].count("\n") + 1
        s = unescape_rust_str(m.group(1))
        kind = "template" if re.search(r"\{[a-zA-Z_][a-zA-Z0-9_]*\}", s) else "plain"
        record(entries, kind, "", s, f"{rel}:{ln}")
    for m in RE_TRANSLATE_WITH.finditer(code):
        ln = code[: m.start()].count("\n") + 1
        record(entries, "template", "", unescape_rust_str(m.group(1)), f"{rel}:{ln}")
    for rx in (RE_TRN_COUNT, RE_TRN_DECIMAL, RE_I18N_TRN):
        for m in rx.finditer(code):
            ln = code[: m.start()].count("\n") + 1
            one = unescape_rust_str(m.group(1))
            other = unescape_rust_str(m.group(2))
            record(entries, "plural", "@plural", f"{one}|{other}", f"{rel}:{ln}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "-o",
        "--output",
        default=os.path.join(ROOT, "target", "m111", "source-texts.tsv"),
        help="Output TSV path",
    )
    args = parser.parse_args()

    entries: dict[tuple[str, str, str], str] = {}
    for base in SCAN_DIRS:
        abs_base = os.path.join(ROOT, base)
        for root, _, fnames in os.walk(abs_base):
            for fn in sorted(fnames):
                if not fn.endswith(".rs"):
                    continue
                p = os.path.join(root, fn)
                if is_test_file(p):
                    continue
                rel = os.path.relpath(p, ROOT)
                with open(p, encoding="utf-8") as fh:
                    code = strip_comments(strip_cfg_test(fh.read()))
                scan_file(rel, code, entries)

    # Engine command labels used via tid(cmd.id, cmd.label)
    reg_dir = os.path.join(ROOT, "crates", "engine", "src")
    if os.path.isdir(reg_dir):
        for root, _, fnames in os.walk(reg_dir):
            for fn in sorted(fnames):
                if not fn.endswith(".rs") or fn.endswith("_tests.rs"):
                    continue
                p = os.path.join(root, fn)
                rel = os.path.relpath(p, ROOT)
                with open(p, encoding="utf-8") as fh:
                    code = strip_comments(strip_cfg_test(fh.read()))
                for m in RE_CMD_REG.finditer(code):
                    ln = code[: m.start()].count("\n") + 1
                    record(
                        entries,
                        "id",
                        m.group(1),
                        unescape_rust_str(m.group(2)),
                        f"{rel}:{ln}",
                    )

    os.makedirs(os.path.dirname(os.path.abspath(args.output)), exist_ok=True)
    with open(args.output, "w", encoding="utf-8", newline="\n") as out:
        out.write("kind\tcontext\tsource\tlocation\n")
        for (kind, context, source), location in sorted(entries.items()):
            out.write(f"{kind}\t{context}\t{source}\t{location}\n")

    print(f"Wrote {len(entries)} source texts to {args.output}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
