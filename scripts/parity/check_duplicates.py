#!/usr/bin/env python3
import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROPERTY_MAX = 30


def cells(line):
    return [c.strip() for c in re.split(r"(?<!\\)\|", line.strip().strip("|"))]


def is_rule(line):
    body = line.replace("|", "").strip()
    return bool(body) and set(body) <= set("-: ")


def same_row(a, b):
    if len(a) < 3 or len(b) < 3 or not a[0] or a[:2] != b[:2]:
        return False
    return a[2] == b[2] or min(len(a[2]), len(b[2])) > PROPERTY_MAX


def duplicates(text):
    found, block = [], []
    for n, line in enumerate(text.split("\n") + [""], 1):
        if line.startswith("|"):
            if not is_rule(line):
                block.append((n, cells(line)))
            continue
        for i, (n1, a) in enumerate(block):
            found += [(n1, n2, a[0]) for n2, b in block[i + 1 :] if same_row(a, b)]
        block = []
    return found


def main():
    ap = argparse.ArgumentParser(description="List parity table rows kept twice, for example by a union merge: same first two cells and the same third cell, or two long third cells.")
    ap.add_argument("files", nargs="*", type=Path)
    files = ap.parse_args().files or sorted((ROOT / "docs" / "parity").glob("*.md"))
    bad = 0
    for f in files:
        for n1, n2, key in duplicates(f.read_text(encoding="utf-8")):
            print(f"{f.relative_to(ROOT) if f.is_absolute() else f}:{n2}: duplicates line {n1} ({key})")
            bad += 1
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
