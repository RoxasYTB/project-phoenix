#!/usr/bin/env python3
import argparse
import json
import math
import re
import sys
from html import escape
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROGRESS = ROOT / "docs" / "PROGRESS.md"
PARITY = ROOT / "docs" / "parity"
OUT = ROOT / "docs" / "progress"

ZONES = [
    ("Chat", ["chat", "message-content", "composer", "typing", "mentions-voice-row", "emoji", "pickers",
              "links", "voice-messages", "forum", "search", "spellcheck", "text"]),
    ("Navigation and home", ["navigation", "home", "window-chrome", "responsive", "scrollbars", "loading",
                             "states", "login", "connection", "network"]),
    ("Menus and popouts", ["context-menus", "popouts", "hover-animations", "interactions", "shortcuts", "report"]),
    ("Settings", ["settings", "settings-wiring", "channel-settings", "themes", "notifications", "sounds", "a11y"]),
    ("Voice and video", ["call-view", "activities"]),
    ("Icons and fonts", ["icons", "fonts"]),
    ("Visual reproduction", ["real-compare", "real-glitches"]),
    ("Inventory and sweeps", ["inventory", "MCP_SWEEP", "REMAINING", "ACTIONS"]),
]

FEATURE_STATE = {
    "verified for real": "verified",
    "verified": "verified",
    "done by owner decision": "verified",
    "present, not verified": "coded",
    "known broken": "broken",
    "missing": "missing",
}
WEIGHT = {"critical": 5, "important": 2, "detail": 1}
ORDER = ["verified", "coded", "partial", "broken", "missing"]
LABELS = {
    "verified": "done",
    "coded": "present, not exercised yet",
    "partial": "partial",
    "broken": "broken",
    "missing": "missing / not applicable",
}
THEMES = {
    "dark": {"bg": "#0d1117", "fg": "#e6edf3", "muted": "#9198a1", "line": "#30363d", "tile_bg": "#161b22", "head_bg": "#21262d", "head_fg": "#e6edf3", "edge": "#8b949e",
             "verified": "#2ea043", "coded": "#7ee2a0", "partial": "#d29922", "broken": "#da3633",
             "missing": "#484f58", "badge_l": "#30363d", "badge_r": "#2ea043", "badge_fg": "#ffffff"},
    "light": {"bg": "#ffffff", "fg": "#1f2328", "muted": "#59636e", "line": "#d1d9e0", "tile_bg": "#f6f8fa", "head_bg": "#e7ecf0", "head_fg": "#1f2328", "edge": "#6e7781",
              "verified": "#1a7f37", "coded": "#8fd8a5", "partial": "#bf8700", "broken": "#cf222e",
              "missing": "#c8d1da", "badge_l": "#59636e", "badge_r": "#1a7f37", "badge_fg": "#ffffff"},
}

W = 900
PAD = 12
CELL = 7
GUTTER = 4
INSET = 2
HEAD = 14
FONT = "-apple-system,BlinkMacSystemFont,'Segoe UI',Helvetica,Arial,sans-serif"


def read_meta():
    m = re.search(r"<!-- real-progress (\{.*?\}) -->", PROGRESS.read_text(encoding="utf-8"))
    return json.loads(m.group(1)) if m else {}


def read_features():
    groups, cur = [], None
    for line in PROGRESS.read_text(encoding="utf-8").splitlines():
        if line.startswith("### "):
            cur = None
            title = line[4:].strip()
        elif re.match(r"^\| \d+ \|", line):
            cells = [c.strip() for c in line.strip().strip("|").split("|")]
            state = FEATURE_STATE.get(cells[3])
            if state is None:
                continue
            if cur is None:
                cur = {"name": title, "items": []}
                groups.append(cur)
            cur["items"] += [state] * WEIGHT.get(cells[2], 1)
            cur.setdefault("features", []).append(state)
    return groups


STATE = {"✅": "verified", "⚠": "partial", "❌": "broken", "➖": "missing"}


def read_parity_page(path):
    items = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.startswith("|"):
            continue
        for cell in reversed([c.strip() for c in line.strip().strip("|").split("|")]):
            mark = cell[:1]
            if mark and mark in "✅⚠❌➖":
                items.append(STATE[mark])
                break
    return items


def read_parity():
    pages = {p.stem: read_parity_page(p) for p in sorted(PARITY.glob("*.md"))}
    zones, seen = [], set()
    for name, stems in ZONES:
        rects = [{"name": s, "items": pages[s]} for s in stems if s in pages and pages[s]]
        seen.update(stems)
        if rects:
            zones.append({"name": name, "rects": rects})
    rest = [{"name": s, "items": v} for s, v in pages.items() if s not in seen and v]
    if rest:
        zones.append({"name": "Other", "rects": rest})
    return zones


def sort_items(items):
    return sorted(items, key=ORDER.index)


def pct(done, total):
    return 0.0 if total == 0 else 100.0 * done / total


def fmt(p):
    return f"{p:.1f}".rstrip("0").rstrip(".") + "%"


class Svg:
    def __init__(self, theme):
        self.t = THEMES[theme]
        self.parts = []
        self.clip = 0

    def add(self, s):
        self.parts.append(s)

    def text(self, x, y, s, size=12, color=None, weight="normal"):
        self.add(f'<text x="{x:.1f}" y="{y:.1f}" font-size="{size}" font-weight="{weight}" '
                 f'fill="{color or self.t["fg"]}">{escape(s)}</text>')

    def badge(self, x, y, left, right):
        lw = 7 * len(left) + 12
        rw = 7 * len(right) + 12
        self.add(f'<rect x="{x}" y="{y}" width="{lw}" height="20" rx="3" fill="{self.t["badge_l"]}"/>')
        self.add(f'<rect x="{x + lw}" y="{y}" width="{rw}" height="20" rx="3" fill="{self.t["badge_r"]}"/>')
        self.add(f'<rect x="{x + lw}" y="{y}" width="4" height="20" fill="{self.t["badge_r"]}"/>')
        self.text(x + 6, y + 14, left, 12, self.t["badge_fg"])
        self.text(x + lw + 6, y + 14, right, 12, self.t["badge_fg"], "bold")
        return lw + rw

    def tile(self, x, y, w, h, cols, rows, name, counts):
        t = self.t
        gx = (w - 2 * INSET) / cols
        gy = (h - HEAD - INSET) / rows
        self.add(f'<rect x="{x:.2f}" y="{y:.2f}" width="{w:.2f}" height="{h:.2f}" rx="3" fill="{t["tile_bg"]}"/>')
        self.add(f'<rect x="{x:.2f}" y="{y:.2f}" width="{w:.2f}" height="{HEAD + 1:.2f}" rx="3" fill="{t["head_bg"]}"/>')
        k = 0
        for state in ORDER:
            for _ in range(counts.get(state, 0)):
                cx = x + INSET + (k % cols) * gx
                cy = y + HEAD + (k // cols) * gy
                self.add(f'<rect x="{cx + 0.5:.2f}" y="{cy + 0.5:.2f}" width="{gx - 1:.2f}" '
                         f'height="{gy - 1:.2f}" fill="{t[state]}"/>')
                k += 1
        self.add(f'<rect x="{x + 0.5:.2f}" y="{y + 0.5:.2f}" width="{w - 1:.2f}" height="{h - 1:.2f}" rx="3" '
                 f'fill="none" stroke="{t["edge"]}" stroke-width="1"/>')
        if w > 20:
            self.clip += 1
            cid = f"c{self.clip}"
            self.add(f'<clipPath id="{cid}"><rect x="{x:.2f}" y="{y:.2f}" width="{w - 3:.2f}" height="{HEAD:.2f}"/></clipPath>')
            self.add(f'<g clip-path="url(#{cid})">')
            self.text(x + 4, y + HEAD - 3.5, name, 10, t["head_fg"], "600")
            self.add("</g>")

    def render(self, height):
        head = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{height}" '
                f'viewBox="0 0 {W} {height}" font-family="{FONT}">'
                f'<rect width="{W}" height="{height}" rx="6" fill="{self.t["bg"]}"/>')
        return head + "".join(self.parts) + "</svg>\n"


MIN_ROWS = 4


def split(total, parts, weights, floors=None):
    raw = [total * w / sum(weights) for w in weights]
    if floors and sum(floors) < total:
        for _ in range(3):
            raw = [max(r, min(f, 2.5 * total * w / sum(weights))) for r, f, w in zip(raw, floors, weights)]
            grow = sum(raw) - total
            free = [r for r, f in zip(raw, floors) if r > f]
            k = grow / max(sum(free), 1e-9)
            raw = [r - r * k if r > f else r for r, f in zip(raw, floors)]
    out = [max(1, int(r)) for r in raw]
    order = sorted(range(parts), key=lambda i: out[i] - raw[i])
    i = 0
    while sum(out) < total:
        out[order[i % parts]] += 1
        i += 1
    order = sorted(range(parts), key=lambda i: raw[i] - out[i])
    i = 0
    while sum(out) > total:
        j = order[i % parts]
        if out[j] > 1:
            out[j] -= 1
        i += 1
    return out


def shelf_cost(sizes, names, cols, size_px):
    n = sum(sizes)
    rows = max(MIN_ROWS, round(n / cols))
    cost = 0.0
    for size, name in zip(sizes, names):
        c = size / rows
        cost += math.log(max(c, 0.5) / rows) ** 2
        missing = 6.2 * len(name) + 14 - c * size_px
        if missing > 0:
            cost += 0.003 * missing ** 2
    need = sum(math.ceil((6.2 * len(name) + 14) / size_px) for name in names)
    cost += 0.5 * max(0, need - cols)
    return cost + 6 * abs(rows * cols - n) / max(n, 1), rows


def shelves(sizes, names, cols, size_px):
    n = len(sizes)
    best = [(0.0, [])] + [(float("inf"), [])] * n
    for j in range(1, n + 1):
        for i in range(j):
            cost, rows = shelf_cost(sizes[i:j], names[i:j], cols, size_px)
            if best[i][0] + cost + 0.5 < best[j][0]:
                best[j] = (best[i][0] + cost + 0.5, best[i][1] + [(i, j, rows)])
    return best[n][1]


def scaled_counts(items, squares):
    states = [s for s in ORDER if items.count(s)]
    if not states:
        return {}
    return dict(zip(states, split(squares, len(states), [items.count(s) for s in states])))


def section(svg, y, title, rects, cell=CELL):
    total_cols = round((W - 2 * PAD) / cell)
    size = (W - 2 * PAD) / total_cols
    done = sum(1 for r in rects for s in r["items"] if s == "verified")
    coded = sum(1 for r in rects for s in r["items"] if s == "coded")
    total = sum(len(r["items"]) for r in rects)
    svg.text(PAD, y + 14, f"{title}: {fmt(pct(done + coded, total))} ({done + coded}/{total})", 14, weight="bold")
    if done and coded:
        svg.add(f'<text x="{W - PAD}" y="{y + 14}" font-size="12" text-anchor="end" fill="{svg.t["muted"]}">'
                f'{done} done, {coded} not exercised yet</text>')
    y += 22
    rects = sorted(rects, key=lambda r: -len(r["items"]))
    sizes = [len(r["items"]) for r in rects]
    for i, j, rows in shelves(sizes, [r["name"] for r in rects], total_cols, size):
        floors = [math.ceil((6.2 * len(r["name"]) + 14) / size) for r in rects[i:j]]
        cols = split(total_cols, j - i, sizes[i:j], floors)
        x = PAD
        h = HEAD + INSET + rows * size
        for r, c in zip(rects[i:j], cols):
            left = 0 if x <= PAD else GUTTER / 2
            right = 0 if x + c * size >= W - PAD - 0.01 else GUTTER / 2
            svg.tile(x + left, y, c * size - left - right, h, c, rows, r["name"],
                     scaled_counts(r["items"], c * rows))
            x += c * size
        y += h + GUTTER
    return y + 14


def build(theme):
    meta = read_meta()
    features = read_features()
    zones = read_parity()
    svg = Svg(theme)
    flist = [s for g in features for s in g["features"]]
    present = sum(1 for s in flist if s != "missing")
    verified = sum(1 for s in flist if s == "verified")
    rows = [s for z in zones for r in z["rects"] for s in r["items"]]
    applicable = [s for s in rows if s != "missing"]
    ok_rows = sum(1 for s in applicable if s in ("verified", "coded"))
    x = PAD
    y = PAD
    badges = []
    if "score" in meta:
        badges.append(("weighted score", fmt(meta["score"])))
    badges += [
        ("features", f"{fmt(pct(present, len(flist)))} ({present}/{len(flist)})"),
        ("features done", f"{fmt(pct(verified, len(flist)))} ({verified}/{len(flist)})"),
        ("parity rows done", f"{fmt(pct(ok_rows, len(applicable)))} ({ok_rows}/{len(applicable)})"),
    ]
    for left, right in badges:
        bw = 7 * (len(left) + len(right)) + 24
        if x + bw > W - PAD:
            x = PAD
            y += 26
        x += svg.badge(x, y, left, right) + 8
    y += 30
    lx = PAD
    for state in ORDER:
        svg.add(f'<rect x="{lx}" y="{y}" width="11" height="11" fill="{svg.t[state]}"/>')
        svg.text(lx + 15, y + 10, LABELS[state], 11.5, svg.t["muted"])
        lx += 15 + 6.4 * len(LABELS[state]) + 18
    y += 20
    svg.text(PAD, y + 10, "Each box is a full grid: square counts are scaled to fit, percentages use exact counts.",
             11.5, svg.t["muted"])
    y += 22
    svg.add(f'<line x1="{PAD}" x2="{W - PAD}" y1="{y}" y2="{y}" stroke="{svg.t["line"]}"/>')
    y += 10
    y = section(svg, y, "Features, weighted (critical 5, important 2, detail 1)",
                [{"name": g["name"], "items": g["items"]} for g in features], 12)
    svg.add(f'<line x1="{PAD}" x2="{W - PAD}" y1="{y - 4}" y2="{y - 4}" stroke="{svg.t["line"]}"/>')
    y += 6
    for z in zones:
        y = section(svg, y, z["name"], z["rects"])
    return svg.render(int(y + PAD - 8))


def main():
    ap = argparse.ArgumentParser(description="Render docs/progress/treemap*.svg from docs/PROGRESS.md and docs/parity.")
    ap.add_argument("--check", action="store_true", help="fail if the committed SVGs are out of date")
    args = ap.parse_args()
    stale = []
    for theme, name in (("dark", "treemap.svg"), ("light", "treemap-light.svg")):
        path = OUT / name
        data = build(theme)
        if args.check:
            if not path.exists() or path.read_text(encoding="utf-8") != data:
                stale.append(str(path.relative_to(ROOT)))
        else:
            OUT.mkdir(parents=True, exist_ok=True)
            path.write_text(data, encoding="utf-8")
            print(path.relative_to(ROOT))
    if stale:
        print("out of date: " + ", ".join(stale) + "\nrun: python3 scripts/progress/treemap.py", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
