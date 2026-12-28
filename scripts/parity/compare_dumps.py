#!/usr/bin/env python3
import argparse
import datetime
import fnmatch
import json
import math
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DUMPS = Path("/mnt/windata/project-phoenix/dumps")
OUT = Path("/mnt/windata/project-phoenix/compare")
MAP = Path(__file__).with_name("dump_map.json")
ROWS = Path(__file__).with_name("row_map.json")
PARITY_MOCK = Path(os.environ.get("PHX_MOCK_PARITY", OUT / "parity-mock.json"))
BIN = Path(os.environ.get("PHX_BIN", Path.home() / "discord-phoenix/int-bin")) / "automation_host"
TOL = 1.0
DPRS = (1, 1.25, 1.5, 1.75, 2, 2.5, 3)
SNAPPED = ("border-top", "border-bottom", "border-left", "border-right", "outline")
INTERACTIVE = {"link", "button", "tab", "menuitem", "menuitemradio", "menuitemcheckbox", "switch", "checkbox", "radio", "option", "treeitem", "listitem", "dialog", "textbox", "combobox", "searchbox", "slider"}


class Instance:
    def __init__(self, w, h, name, widths=None):
        self.name = name
        widths = widths or {}
        base = Path(os.environ["XDG_RUNTIME_DIR"]) / "discord-phoenix-automation"
        self.run = base / "private" / name
        self.sock = base / f"{name}.sock"
        if self.run.exists():
            shutil.rmtree(self.run)
        (self.run / "config").mkdir(parents=True, mode=0o700)
        ui = {}
        if "theme" in widths:
            ui.update({"theme-local": widths["theme"], "theme-devices": 0})
        if "hwaccel" in widths:
            ui["hwaccel"] = widths["hwaccel"]
        if ui:
            (self.run / "config" / "settings.json").write_text(json.dumps({"ui": ui}))
        dpr = widths.get("dpr", 1)
        if widths.get("thread"):
            (self.run / "config" / "thread_sidebar_width").write_text(f"{widths['thread']:g}\n")
        d = 300 + os.getpid() % 500
        while Path(f"/tmp/.X{d}-lock").exists():
            d += 1
        self.display = f":{d}"
        screen = f"{max(1920, math.ceil(w * dpr) + 8)}x{max(1200, math.ceil(h * dpr) + 8)}x24"
        self.xvfb = subprocess.Popen(["Xvfb", self.display, "-screen", "0", screen, "-nolisten", "tcp"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        while subprocess.run(["xdpyinfo", "-display", self.display], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode != 0:
            if self.xvfb.poll() is not None:
                raise RuntimeError(f"Xvfb {self.display} did not start")
            time.sleep(0.2)
        env = {k: v for k, v in os.environ.items() if k not in ("WAYLAND_DISPLAY", "DISPLAY", "PHX_QA_REAL")}
        env.update(DISPLAY=self.display, PHOENIX_MOCK="1", PHOENIX_MULTI_INSTANCE="1", PHX_AGENT="1", PHX_AUTOMATION="1", PHX_DEV="1", PHX_CSD="1",
                   PHOENIX_CONFIG_DIR=str(self.run / "config"), PHX_AUTOMATION_NAME=name, PHX_W=str(w), PHX_H=str(h),
                   PHOENIX_LOCALE=os.environ.get("PHOENIX_LOCALE", "fr"))
        if PARITY_MOCK.exists():
            env["PHX_MOCK_PARITY"] = str(PARITY_MOCK)
        if widths.get("billing"):
            env["PHX_MOCK_BILLING"] = str(widths["billing"])
        if dpr != 1:
            env["PHX_SCALE"] = f"{dpr:g}"
        if widths.get("sidebar"):
            env["PHX_SIDEBAR_W"] = f"{widths['sidebar']:g}"
        if widths.get("density"):
            env["PHX_MOCK_DENSITY"] = widths["density"]
        if "mana" in widths:
            env["PHX_MOCK_PARITY_MANA"] = str(widths["mana"])
        if widths.get("notice") == 0:
            env["PHX_MOCK_NOTICE_CLOSED"] = "1"
        env.update(widths.get("env", {}))
        self.log = open(self.run / "host.log", "w")
        self.host = subprocess.Popen(["phoenix-nice", str(BIN)], env=env, stdout=self.log, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, start_new_session=True)
        deadline = time.time() + 300
        while not (self.sock.exists() and self.sock.with_suffix(".token").exists()):
            if time.time() > deadline or self.host.poll() is not None:
                keep = OUT / f"host-fail-{name}.log"
                shutil.copy(self.run / "host.log", keep)
                self.stop()
                raise RuntimeError(f"automation host did not start, see {keep}")
            time.sleep(0.2)
        self.token = self.sock.with_suffix(".token").read_text().strip()
        self.conn = socket.socket(socket.AF_UNIX)
        self.conn.connect(str(self.sock))
        self.io = self.conn.makefile("rw")
        self.seq = 0
        time.sleep(2)

    def call(self, tool, **args):
        self.seq += 1
        self.io.write(json.dumps({"id": self.seq, "token": self.token, "tool": tool, "session": f"parity-{self.name}", "args": args}) + "\n")
        self.io.flush()
        r = json.loads(self.io.readline())
        if not r.get("ok"):
            raise RuntimeError(f"{tool} {args}: {r.get('error')}")
        return r["result"]

    def stop(self):
        for p in (getattr(self, "host", None), self.xvfb):
            if p and p.poll() is None:
                try:
                    os.killpg(p.pid, signal.SIGTERM) if p is getattr(self, "host", None) else p.terminate()
                except ProcessLookupError:
                    pass
        shutil.rmtree(self.run, ignore_errors=True)
        for f in (self.sock, self.sock.with_suffix(".token")):
            f.unlink(missing_ok=True)


def slug(s):
    out = ""
    for ch in (s or "").lower():
        if ch.isalnum():
            out += ch
        elif out and not out.endswith("-"):
            out += "-"
    return out.rstrip("-")


def has(n, key, want):
    if want is None:
        return True
    wants = want if isinstance(want, list) else [want]
    if key == "cls":
        return any(c.startswith(w) for w in wants for c in n["cls"].split())
    return n.get(key) in wants


def norm(s):
    return re.sub(r"\s+", " ", (s or "").replace(" ", " ")).strip().lower()


def infer_dpr(nodes):
    widths = set()
    for n in nodes:
        s = n.get("style") or {}
        for k in SNAPPED:
            m = re.match(r"([\d.]+)px", s.get(k) or "")
            if m and float(m.group(1)) % 1:
                widths.add(float(m.group(1)))
    if not widths:
        return 1
    return next((d for d in DPRS if all(abs(v * d - round(v * d)) < 0.02 for v in widths)), 1)


class Dump:
    def __init__(self, path, dpr=None):
        d = json.loads(path.read_text())
        self.path = path
        self.viewport = tuple(d["viewport"])
        self.nodes = d["nodes"]
        self.dpr = dpr or d.get("dpr") or infer_dpr(self.nodes)
        self.widths = {k: w for k, w in (("sidebar", self.sidebar_width()), ("thread", self.width("threadSidebar"))) if w}
        if self.dpr != 1:
            self.widths["dpr"] = self.dpr
        cls = d.get("htmlClass", "").split()
        theme = next((i for c, i in (("theme-midnight", 3), ("theme-darker", 2), ("theme-light", 0), ("theme-dark", 1)) if c in cls), None)
        if theme is not None:
            self.widths["theme"] = theme
        density = next((c[len("density-"):] for c in cls if c in ("density-compact", "density-default")), None)
        if density:
            self.widths["density"] = density
        if self.width("warning_vb4RFD"):
            self.widths["hwaccel"] = 0
        if not self.width("bar_8PBDGr"):
            self.widths["notice"] = 0
        margins = {(n.get("style") or {}).get("margin") for n in self.nodes if "separator_M3qk4j" in n["cls"].split()}
        if margins in ({"8px 0px"}, {"8px"}):
            self.widths["mana"] = 1 if margins == {"8px 0px"} else 0
        sources = sum(1 for n in self.nodes if "paymentSourceRow_" in n["cls"] and n["box"][3] == 42)
        if sources:
            self.widths["billing"] = sources

    def sidebar_width(self):
        n = next((n for n in self.nodes if n["box"][2] > 0 and any(c.startswith("sidebarList_") for c in n["cls"].split())), None)
        if n is None:
            return None
        css = px((n.get("style") or {}).get("width"))
        return round(css + 1, 3) if css else n["box"][2]

    def width(self, cls):
        return next((n["box"][2] for n in self.nodes if n["box"][2] > 0 and any(c.startswith(cls) for c in n["cls"].split())), None)

    def unscroll(self, u):
        if not u:
            return
        c, k = self.find({"cls": u["container"]}), self.find({"cls": u["content"]})
        if not c or not k:
            return
        shift = c[0]["box"][1] + u.get("offset", 0) - k[0]["box"][1]
        if not shift:
            return
        root = c[0]
        for n in self.nodes:
            if n is not root and any(a is root for a in self.ancestors(n)):
                n["box"] = [n["box"][0], n["box"][1] + shift, *n["box"][2:]]

    def ancestors(self, n):
        while n is not None:
            yield n
            n = self.nodes[n["p"]] if n["p"] >= 0 else None

    def find(self, sel):
        out = []
        for n in self.nodes:
            if n["box"][2] <= 0 or n["box"][3] <= 0:
                continue
            if "text" in sel and norm(n["text"]) != norm(sel["text"]):
                continue
            if "aria" in sel and norm(n.get("aria")) != norm(sel["aria"]):
                continue
            if "cls" in sel and not any(c.startswith(sel["cls"]) for c in n["cls"].split()):
                continue
            if "tag" in sel and n["tag"] != sel["tag"]:
                continue
            if "role" in sel and n["role"] != sel["role"]:
                continue
            if "within" in sel and not (sel["within"][0] <= n["box"][1] < sel["within"][1]):
                continue
            if "x_within" in sel and not (sel["x_within"][0] <= n["box"][0] < sel["x_within"][1]):
                continue
            climbs = sel["climb"] if isinstance(sel.get("climb"), list) else [sel.get("climb")]
            for climb in climbs:
                hit = n if climb is None else next((a for a in self.ancestors(n) if a["role"] == climb or any(c.startswith(climb) for c in a["cls"].split())), None)
                if hit is not None and sel.get("foreign"):
                    hit = foreign(hit)
                if hit is not None and hit not in out:
                    out.append(hit)
        return out


def foreign(n):
    m = re.search(r'<foreignObject x="([\d.]+)" y="([\d.]+)" width="([\d.]+)" height="([\d.]+)"', n.get("svg") or "")
    if not m:
        return n
    x, y, w, h = map(float, m.groups())
    return {**n, "box": [n["box"][0] + x, n["box"][1] + y, w, h]}


def climb_to(dump, n, climb, outer=False, prefer=False):
    if not climb:
        return n
    wants = climb if prefer and isinstance(climb, list) else [climb]
    hit = next((a for w in wants for a in dump.ancestors(n) if has(a, "role", w) or has(a, "cls", w)), None)
    while outer and hit is not None and hit["p"] >= 0 and has(dump.nodes[hit["p"]], "cls", climb):
        hit = dump.nodes[hit["p"]]
    return n if hit is None and outer else hit


def inside(box, area):
    cx, cy = box[0] + box[2] / 2, box[1] + box[3] / 2
    return area[0] <= cx <= area[0] + area[2] and area[1] <= cy <= area[1] + area[3]


def detail_pairs(rules, dump, tree, seen):
    pairs = []
    view = [0, 0, *dump.viewport]
    for rule in rules:
        sc = rule.get("scope")
        pscope = phoenix_find(tree, sc["phoenix"]) if sc else None
        dscope = dump.find(sc["dump"]) if sc else None
        if sc and (pscope is None or not dscope):
            continue
        parea = pscope["bounds"] if pscope else view
        darea = dscope[0]["box"] if dscope else view
        sel = rule["dump"]
        cands = []
        for n in dump.nodes:
            b = n["box"]
            if b[2] <= 0 or b[3] <= 0 or not has(n, "role", sel.get("role")) or not has(n, "tag", sel.get("tag")):
                continue
            if "cls" in sel and not has(n, "cls", sel["cls"]):
                continue
            if rule["by"] != "order" and not (n.get("text") or "").strip():
                continue
            hit = climb_to(dump, n, sel.get("climb"), sel.get("outer", False), sel.get("prefer", False))
            if hit is not None and sel.get("foreign"):
                hit = foreign(hit)
            if hit is None or not inside(hit["box"], darea) or not inside(hit["box"], view):
                continue
            if all(h["i"] != hit["i"] for h, _ in cands):
                cands.append((hit, n))
        mine = [e for e in tree if fnmatch.fnmatchcase(e["id"], rule["glob"]) and e["id"] not in seen
                and (not rule.get("role") or e["role"] in rule["role"]) and inside(e["bounds"], parea) and inside(e["bounds"], view)]
        mine = list({e["id"]: e for e in mine}.values())
        found = []
        if rule["by"] == "order":
            mine.sort(key=lambda e: (round(e["bounds"][1]), e["bounds"][0]))
            cands.sort(key=lambda hn: (hn[0]["box"][1], hn[0]["box"][0]))
            if mine and len(mine) == len(cands):
                found = list(zip(mine, cands))
        else:
            for e in mine:
                suffix = e["id"][len(rule["glob"].rstrip("*")):]
                key = slug(e.get("text")) if rule["by"] == "text" and e.get("text") else suffix
                key = key.removesuffix(rule.get("strip", "")) if rule.get("strip") else key
                hits = [hn for hn in cands if slug(hn[1]["text"]) == key]
                if len(hits) == 1:
                    found.append((e, hits[0]))
        for e, (hit, leaf) in found:
            seen.add(e["id"])
            pairs.append({"phoenix": e["id"], "node": hit, "leaf": leaf if rule["by"] != "order" else None, "auto": f"detail:{rule['by']}",
                          "anchor": (parea, darea) if sc and rule.get("relative") else (None, None), "ignore": rule.get("ignore", [])})
    return pairs


def phoenix_find(tree, sel):
    if isinstance(sel, str):
        sel = {"id": sel}
    for e in tree:
        if "id" in sel and e["id"] != sel["id"]:
            continue
        if "glob" in sel and not fnmatch.fnmatchcase(e["id"], sel["glob"]):
            continue
        if "text" in sel and norm(e.get("text")) != norm(sel["text"]):
            continue
        return e
    return None


def rel(box, anchor):
    return [box[0] - anchor[0], box[1] - anchor[1], box[2], box[3]]


def style_of(n):
    s = n.get("style", {})
    return {"background": s.get("background-color"), "color": s.get("color"), "font_size": s.get("font-size"),
            "font_weight": s.get("font-weight"), "font_family": s.get("font-family"), "radius": s.get("border-radius"), "opacity": s.get("opacity")}


def bezier_points(d, steps=64):
    head = re.match(r"M[^A-Za-z]*(?:C[^A-Za-z]*)+", d)
    nums = [float(v) for v in re.findall(r"-?[\d.]+", head.group())] if head else []
    if len(nums) < 8:
        return []
    cur, k, pts = (nums[0], nums[1]), 2, []
    while k + 6 <= len(nums):
        c = nums[k:k + 6]
        ctrl = [cur, (c[0], c[1]), (c[2], c[3]), (c[4], c[5])]
        for i in range(steps + 1):
            t = i / steps
            w = [(1 - t) ** 3, 3 * (1 - t) ** 2 * t, 3 * (1 - t) * t * t, t ** 3]
            pts.append(tuple(sum(b * q[j] for b, q in zip(w, ctrl)) for j in (0, 1)))
        cur, k = ctrl[3], k + 6
    return pts


def corner_fit(pts, size):
    corner = [(x, y) for x, y in pts if x <= size / 2 and y <= size / 2]
    if not corner:
        return None

    def dev(r):
        out = 0.0
        for x, y in corner:
            if x < r and y < r:
                out = max(out, abs(math.hypot(x - r, y - r) - r))
            else:
                out = max(out, min(x, y))
        return out

    best = min((r / 20 for r in range(0, int(size * 10) + 1)), key=dev)
    return best, dev(best)


def mask_style(dump, node):
    box = node["box"]
    for n in [node, *(m for m in dump.nodes if m["p"] == node["i"]), *(m for c in dump.nodes if c["p"] == node["i"] for m in dump.nodes if m["p"] == c["i"])]:
        svg = n.get("svg") or ""
        for use in re.finditer(r'<mask id="[^"]+"[^>]*>(?:(?!</mask>).)*?<use href="#([^"]+-blob_mask)" fill="white"', svg):
            path = re.search(r'<path d="([^"]+)" id="' + re.escape(use.group(1)) + '"', svg)
            obj = re.search(r'<foreignObject mask="url\(#' + re.escape(use.group(1)[:-len("-blob_mask")]) + r'\)"[^>]*width="([\d.]+)"', svg)
            if not path or not obj:
                continue
            size = float(obj.group(1))
            fit = corner_fit(bezier_points(path.group(1)), size)
            if fit is None:
                continue
            scale = min(box[2], box[3]) / size if min(box[2], box[3]) > 0 else 1
            return {"radius": f"{fit[0] * scale:g}px", "masked": f"blob mask {size:g}px, best rounded rect r {fit[0] * scale:g} (max {fit[1] * scale:.2f} px off)"}
    return None


def srgb(x):
    x = max(0.0, min(1.0, x))
    return 12.92 * x if x <= 0.0031308 else 1.055 * x ** (1 / 2.4) - 0.055


def rgba(v):
    if not v or v in ("transparent", "none"):
        return None
    nums = [float(t.rstrip("%")) / (100 if t.endswith("%") else 1) for t in re.findall(r"-?[\d.]+%?", v.split("/")[0] if v.startswith("oklab") else v)]
    alpha = 1.0
    if v.startswith("oklab"):
        if "/" in v:
            alpha = float(re.findall(r"[\d.]+", v.split("/")[1])[0])
        L, a, b = nums[:3]
        l_, m_, s_ = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3, (L - 0.1055613458 * a - 0.0638541728 * b) ** 3, (L - 0.0894841775 * a - 1.2914855480 * b) ** 3
        r, g, bl = (4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_, -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
                    -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_)
        return [round(srgb(c) * 255) for c in (r, g, bl)] + [alpha]
    if len(nums) < 3:
        return None
    return [round(c) for c in nums[:3]] + [nums[3] if len(nums) > 3 else 1.0]


def px(v):
    m = re.match(r"-?[\d.]+", str(v or ""))
    return float(m.group()) if m else None


def radius_px(v, box):
    if v is None or px(v) is None:
        return None
    first = str(v).split()[0]
    half = min(box[2], box[3]) / 2 if box and len(box) >= 4 and min(box[2], box[3]) > 0 else None
    if first.endswith("%"):
        if half is None:
            return None
        if abs(box[2] - box[3]) > 1:
            return max(box[2], box[3]) * px(first) / 100
        return min(half * 2 * px(first) / 100, half)
    return min(px(first), half) if half is not None else px(first)


def style_gaps(dump_node, pe, leaf=None, dump=None):
    ps = pe.get("style") or {}
    ds = style_of(dump_node)
    masked = mask_style(dump, dump_node) if dump is not None else None
    if masked:
        ds = {**ds, **masked}
    gaps = []
    text_node = leaf if leaf is not None else dump_node
    if text_node.get("text") and pe.get("text"):
        ds = {**ds, **{k: v for k, v in style_of(text_node).items() if k in ("color", "font_size", "font_weight", "font_family")}}
        dc, pc = rgba(ds["color"]), rgba(ps.get("color"))
        if dc and pc and (max(abs(a - b) for a, b in zip(dc[:3], pc[:3])) > 2 or abs(dc[3] - pc[3]) > 0.02):
            gaps.append(f"color {ps.get('color')} vs {ds['color']}")
        if px(ds["font_size"]) and px(ps.get("font_size")) and abs(px(ds["font_size"]) - px(ps.get("font_size"))) > 0.1:
            gaps.append(f"font-size {ps.get('font_size')} vs {ds['font_size']}")
        if ds["font_weight"] and ps.get("font_weight") and int(float(ds["font_weight"])) != int(ps["font_weight"]):
            gaps.append(f"font-weight {ps['font_weight']} vs {ds['font_weight']}")
        if ds["font_family"] and ps.get("font_family") and norm(ps["font_family"]) not in norm(ds["font_family"]).split(",")[0].strip('" '):
            gaps.append(f"font-family {ps['font_family']} vs {ds['font_family'].split(',')[0]}")
    if ps.get("background") and not ds.get("masked"):
        db, pb = rgba(ds["background"]), rgba(ps["background"])
        if pb and pb[3] > 0 and (db is None or max(abs(a - b) for a, b in zip(db[:3], pb[:3])) > 2 or abs(db[3] - pb[3]) > 0.02):
            gaps.append(f"background {ps['background']} vs {ds['background']}")
    pr, dr = radius_px(ps.get("radius"), pe.get("bounds")), radius_px(ds["radius"], dump_node.get("box"))
    if pr is not None and dr is not None and abs(pr - dr) > 0.5:
        gaps.append(f"radius {ps['radius']} vs {ds['radius']}")
    if ps.get("opacity") is not None and ds["opacity"] and abs(float(ps["opacity"]) - float(ds["opacity"])) > 0.02:
        gaps.append(f"opacity {ps['opacity']} vs {ds['opacity']}")
    return gaps


def unscroll(dump, u):
    if not u:
        return 0
    c, k = dump.find({"cls": u["container"]}), dump.find({"cls": u["content"]})
    return (c[0]["box"][1] + u.get("offset", 0)) - k[0]["box"][1] if c and k else 0


ROW_CLIMB = {"channel": ["containerDefault_", "link_"], "voice_user": ["voiceUser_"]}


def compare(spec, dump, tree, labels):
    dump.unscroll(spec.get("unscroll"))
    pa = phoenix_find(tree, spec.get("anchor", {}).get("phoenix", "window"))
    da_sel = spec.get("anchor", {}).get("dump")
    da = dump.find(da_sel)[0]["box"] if da_sel else [0, 0, *dump.viewport]
    panchor = pa["bounds"] if pa else [0, 0, 0, 0]
    pairs = list(spec.get("pairs", []))
    seen = {p["phoenix"] if isinstance(p["phoenix"], str) else json.dumps(p["phoenix"]) for p in pairs}
    pairs += detail_pairs(spec.get("detail", []), dump, tree, seen)
    for e in tree:
        key = e["id"]
        if key in seen:
            continue
        for prefix, rule in labels.items():
            if key.startswith(prefix) and key[len(prefix):] in rule["names"]:
                pairs.append({"phoenix": key, "dump": {**rule.get("dump", {}), "text": rule["names"][key[len(prefix):]]}, "auto": "label"})
                break
        else:
            if e.get("text") and e["role"] not in ("message", "list", "window"):
                climb = "menuitem" if key.startswith("menu-item-") else ROW_CLIMB.get(e["role"])
                sel = {"text": e["text"], "climb": climb} if climb else {"text": e["text"]}
                pairs.append({"phoenix": key, "dump": sel, "auto": "text"})
    rows = []
    for p in pairs:
        pe = phoenix_find(tree, p["phoenix"])
        name = p.get("name") or (p["phoenix"] if isinstance(p["phoenix"], str) else json.dumps(p["phoenix"]))
        if pe is None:
            rows.append({"element": name, "status": "missing in Phoenix"})
            continue
        if "node" in p:
            pa_, da_ = p["anchor"]
            pb = rel(pe["bounds"], pa_ or panchor)
            best, db = p["node"], rel(p["node"]["box"], da_ or da)
        else:
            cands = dump.find(p["dump"])
            if not cands:
                if not p.get("auto"):
                    rows.append({"element": name, "status": "missing in dump"})
                continue
            pb = rel(pe["bounds"], panchor)
            shift = unscroll(dump, p["dump"].get("unscroll"))
            boxes = [(n, rel([n["box"][0], n["box"][1] + shift, *n["box"][2:]], da)) for n in cands]
            best, db = min(boxes, key=lambda nb: sum(abs(a - b) for a, b in zip(nb[1], pb)))
        delta = [round(a - b, 1) for a, b in zip(pb, db)]
        skip = {"x": 0, "y": 1, "w": 2, "h": 3}
        worst = max((abs(v) for k, v in enumerate(delta) if k not in {skip[a] for a in p.get("ignore", [])}), default=0)
        title = phoenix_find(tree, f"{pe['id']}-title") if pe["id"].startswith("setting-row-") else None
        tpe = {**pe, "style": {**(pe.get("style") or {}), **{k: v for k, v in (title.get("style") or {}).items() if k in ("color", "font_size", "font_weight", "font_family")}}} if title else pe
        sg = style_gaps(best, tpe, p.get("leaf"), dump)
        masked = mask_style(dump, best)
        rows.append({
            "element": name, "match": p.get("auto", "map"), "dump_node": best["i"], "dump_cls": best["cls"][:60],
            "phoenix": [round(v, 1) for v in pb], "dump": db, "delta": delta, "worst": worst,
            "status": "OK" if worst <= TOL and not sg else "⚠", "geometry_ok": worst <= TOL, "style_gaps": sg,
            "dump_style": {**style_of(best), **(masked or {})}, "phoenix_style": pe.get("style"), "dump_text": (p.get("leaf") or best).get("text", "")[:80],
            **({"ignored": p["ignore"]} if p.get("ignore") else {}),
        })
    return rows


def resolve(cfg, name):
    spec = dict(cfg["dumps"][name])
    scene = cfg.get("scenes", {}).get(spec.get("scene"), {})
    spec["steps"] = list(scene.get("steps", [])) + list(spec.get("steps", []))
    spec["pairs"] = [p for p in scene.get("pairs", []) if p["phoenix"] not in spec.get("drop", [])] + list(spec.get("pairs", []))
    spec.setdefault("view", scene.get("view", ""))
    spec.setdefault("unscroll", scene.get("unscroll"))
    spec["detail"] = list(spec.get("detail", [])) + list(scene.get("detail", [])) + list(cfg.get("detail", []))
    return spec


def run_steps(inst, steps):
    for s in steps:
        s = dict(s)
        tool = s.pop("tool")
        wait = s.pop("wait", 0.35)
        reveal = s.pop("reveal", None)
        if "glob" in s:
            pat, label = s.pop("glob"), s.pop("text", None)
            end = time.time() + 20
            while not (hits := sorted((e for e in inst.call("ui_tree")["elements"] if fnmatch.fnmatchcase(e["id"], pat) and e.get("bounds") and (label is None or norm(e.get("text")) == norm(label))), key=lambda e: e["bounds"][1])):
                if time.time() > end:
                    raise RuntimeError(f"{pat} never showed up")
                time.sleep(0.4)
            s["id"] = hits[-1]["id"]
        if "id" in s:
            wait_for(inst, s["id"], reveal=reveal)
        if tool != "sleep":
            inst.call(tool, **s)
        time.sleep(wait)


def wait_for(inst, eid, timeout=20, reveal=None):
    end, k = time.time() + timeout, 0
    while time.time() < end:
        tree = {e["id"]: e["bounds"] for e in inst.call("ui_tree")["elements"]}
        box, inside = tree.get(eid), tree.get((reveal or {}).get("inside"))
        if box and (not inside or (box[1] >= inside[1] and box[1] + box[3] <= inside[1] + inside[3])):
            return
        if reveal:
            r = {k: v for k, v in reveal.items() if k != "inside"}
            r["delta_y"] = 250 if (k // 6) % 2 else -250
            inst.call("scroll", **r)
            k += 1
        time.sleep(0.4)
    raise RuntimeError(f"{eid} never showed up")


def reset(inst):
    for _ in range(3):
        try:
            inst.call("key", keys=["escape"])
        except RuntimeError:
            pass
        time.sleep(0.15)
    inst.call("navigate", route="home")
    time.sleep(0.3)
    ids = {e["id"]: e for e in inst.call("ui_tree")["elements"]}
    friends = ids.get("dm-nav-friends")
    if friends and "selected" not in str(friends.get("role", "")):
        inst.call("click", id="dm-nav-friends")
        time.sleep(0.3)


def report_md(name, spec, rows, when):
    ok = sum(r["status"] == "OK" for r in rows)
    lines = [f"# {name}", "", f"Measured {when} against reference dump `{name}` ({spec.get('view', '')}).", "",
             *([f"Note: {spec['note']}", ""] if spec.get("note") else []),
             f"{ok}/{len(rows)} elements within {TOL:g} px with the same colour and font (colour and font compared on text nodes, background, radius and opacity where Phoenix reports them).", "",
             "| element | match | Phoenix x y w h | dump x y w h | delta | verdict | style gaps (Phoenix vs dump) |", "|---|---|---|---|---|---|---|"]
    for r in rows:
        if "delta" not in r:
            lines.append(f"| `{r['element']}` | | | | | {r['status']} | |")
            continue
        lines.append(f"| `{r['element']}` | {r['match']} | {' '.join(map(str, r['phoenix']))} | {' '.join(map(str, r['dump']))} | {' '.join(map(str, r['delta']))} | {r['status']} | {'; '.join(r['style_gaps'])} |")
    return "\n".join(lines) + "\n"


def apply_rows(spec, name, rows, when):
    by = {r["element"]: r for r in rows}
    changed = []
    for row in spec.get("rows", []):
        res = [by.get(e) for e in row["elements"]]
        if not res or any(r is None or r.get("status") != "OK" for r in res):
            continue
        doc = ROOT / row["doc"]
        text = doc.read_text().split("\n")
        for i, line in enumerate(text):
            if row["contains"] not in line or "✅ measured" in line:
                continue
            cells = line.split("|")
            last = max(k for k, c in enumerate(cells) if c.strip())
            cell = cells[last].strip()
            if not cell.startswith("✅"):
                continue
            proof = f"✅ measured {when}: measured against reference dump {name} ({len(res)} elements within {TOL:g} px)"
            rest = cell[1:].strip(" ,;")
            cells[last] = f" {proof}{'; ' + rest if rest else ''} "
            text[i] = "|".join(cells)
            changed.append(f"{row['doc']}:{i + 1}")
            doc.write_text("\n".join(text))
            break
    return changed


def gap_text(r):
    parts = []
    if not r.get("geometry_ok", True):
        parts.append(f"{r['element']} off by {' '.join(f'{v:g}' for v in r['delta'])} px (x y w h)")
    parts += [f"{r['element']} {g}" for g in r.get("style_gaps", [])]
    return "; ".join(parts)


def set_cell(doc, contains, make):
    path = ROOT / doc
    text = path.read_text().split("\n")
    for i, line in enumerate(text):
        if contains not in line or not line.startswith("|"):
            continue
        cells = line.split("|")
        last = max(k for k, c in enumerate(cells) if c.strip())
        new = make(cells[last].strip())
        if new is None:
            return None
        cells[last] = f" {new} "
        text[i] = "|".join(cells)
        path.write_text("\n".join(text))
        return f"{doc}:{i + 1}"
    return None


def apply_row_map(results, when):
    if not ROWS.exists():
        return []
    changed = []
    for row in json.loads(ROWS.read_text())["rows"]:
        hits = []
        for name, rows in results.items():
            if not any(fnmatch.fnmatch(name, g) for g in row["dumps"]):
                continue
            by = {r["element"]: r for r in rows}
            res = []
            for e in row["elements"]:
                if "*" in e:
                    res += [r for k, r in by.items() if fnmatch.fnmatchcase(k, e) and "delta" in r and str(r.get("match", "")).startswith(tuple(row.get("match", [""])))] or [None]
                else:
                    res.append(by.get(e))
            if all(r is not None and "delta" in r for r in res):
                hits.append((name, res))
        if not hits:
            continue
        check = row.get("check")
        if check:
            axes = {"x": 0, "y": 1, "w": 2, "h": 3}
            hits = [(n, [{**r, "delta": [v if k in [axes[c] for c in check if c in axes] else 0 for k, v in enumerate(r["delta"])],
                          "style_gaps": r["style_gaps"] if "style" in check else []} for r in res]) for n, res in hits]
            for _, res in hits:
                for r in res:
                    r["geometry_ok"] = max(abs(v) for v in r["delta"]) <= TOL
                    r["status"] = "OK" if r["geometry_ok"] and not r["style_gaps"] else "⚠"
        bad = [(n, r) for n, res in hits for r in res if r["status"] != "OK"]
        if not bad:
            name = hits[0][0]
            what = f"{', '.join(check)} of {sum(len(r) for _, r in hits)} elements" if check else f"{len(row['elements'])} elements within {TOL:g} px, same colour and font"
            proof = f"✅ measured {when}: measured against reference dump {name} ({what}, {len(hits)} dumps)"
            make = lambda c: (f"{proof}; was {c}" if c.startswith("⚠ measured") or (row.get("from_warning") and c.startswith("⚠")) else
                              None if not c.startswith("✅") or "✅ measured" in c else f"{proof}{'; ' + c[1:].strip(' ,;') if c[1:].strip(' ,;') else ''}")
        else:
            name, r = bad[0]
            warn = f"⚠ measured {when} against reference dump {name}: {gap_text(r)}"
            gap = gap_text(r)
            make = lambda c: (f"{warn}; was {c}" if c.startswith("✅") and not c.startswith("✅ measured") else
                              f"{c}; {when} {name}: {gap}" if c.startswith("⚠ measured") and gap not in c else None)
        ref = set_cell(row["doc"], row["contains"], make)
        if ref:
            changed.append(ref)
    return changed


def main():
    ap = argparse.ArgumentParser(description="Compare Phoenix demo renders with the reference DOM dumps")
    ap.add_argument("dumps", nargs="*", help="dump names or globs (default: every mapped dump)")
    ap.add_argument("--apply", action="store_true", help="mark mapped docs/parity rows whose elements are all within tolerance")
    ap.add_argument("--out", type=Path, default=None)
    ap.add_argument("--recompare", type=Path, default=None, help="pair and compare again the Phoenix trees saved by an earlier run (no new measurement)")
    ap.add_argument("--reuse", type=Path, default=None, help="apply the row table to the reports of an earlier run instead of measuring")
    ap.add_argument("--dpr", type=float, default=None, help="render Phoenix at this scale instead of the dump's own (default: the dump's dpr field, else inferred from its device-pixel-snapped borders)")
    a = ap.parse_args()
    cfg = json.loads(MAP.read_text())
    if a.reuse:
        results = {json.loads(f.read_text())["dump"]: json.loads(f.read_text())["elements"] for f in sorted(a.reuse.glob("*.json")) if f.name != "summary.json"}
        changed = apply_row_map(results, json.loads((a.reuse / "summary.json").read_text())["measured"]) if a.apply else []
        print("updated rows:", *changed, sep="\n  ")
        return
    if a.recompare:
        out = a.out or a.recompare
        out.mkdir(parents=True, exist_ok=True)
        results, when = {}, None
        for f in sorted(a.recompare.glob("*.json")):
            if f.name == "summary.json":
                continue
            saved = json.loads(f.read_text())
            n = saved["dump"]
            if n not in cfg["dumps"] or (a.dumps and not any(fnmatch.fnmatch(n, g) or fnmatch.fnmatch(n, g + ".json") for g in a.dumps)):
                continue
            spec, when = resolve(cfg, n), saved["measured"]
            rows = compare(spec, Dump(DUMPS / n), saved["phoenix_tree"], cfg.get("labels", {}))
            (out / f.name).write_text(json.dumps({**saved, "elements": rows}, indent=1, ensure_ascii=False))
            (out / f"{f.stem}.md").write_text(report_md(n, spec, rows, when))
            results[n] = rows
            print(f"{n}: {sum(r['status'] == 'OK' for r in rows)}/{len(rows)} OK, {sum(str(r.get('match', '')).startswith('detail') for r in rows)} detail pairs")
        if out != a.recompare and (a.recompare / "summary.json").exists():
            shutil.copy(a.recompare / "summary.json", out / "summary.json")
        if a.apply and when:
            print("updated rows:", *apply_row_map(results, when), sep="\n  ")
        return
    names = [n for n in cfg["dumps"] if not a.dumps or any(fnmatch.fnmatch(n, g) or fnmatch.fnmatch(n, g + ".json") for g in a.dumps)]
    when = datetime.date.today().isoformat()
    out = a.out or OUT / f"parity-{datetime.datetime.now():%Y%m%d-%H%M%S}"
    out.mkdir(parents=True, exist_ok=True)
    groups = {}
    for n in names:
        p = DUMPS / n
        if not p.exists():
            print(f"skip {n}: no such dump", file=sys.stderr)
            continue
        d = Dump(p, a.dpr)
        if cfg["dumps"][n].get("env"):
            d.widths["env"] = cfg["dumps"][n]["env"]
        groups.setdefault((*d.viewport, json.dumps(d.widths, sort_keys=True), n if cfg["dumps"][n].get("isolate") else ""), []).append((n, d))
    summary, changed, t0, results = [], [], time.time(), {}
    for (w, h, wk, solo), items in sorted(groups.items(), key=lambda g: (g[0][3], g[0][2])):
        inst = None
        for attempt in range(2):
            try:
                inst = Instance(w, h, f"parity-{os.getpid()}-{w}x{h}-{len(summary)}", json.loads(wk))
                break
            except RuntimeError as e:
                err = str(e)
                time.sleep(5)
        if inst is None:
            summary += [{"dump": n, "error": err} for n, _ in items]
            print(f"{w}x{h}: {err}", file=sys.stderr)
            continue
        try:
            for n, d in items:
                spec = resolve(cfg, n)
                try:
                    if not spec.get("env", {}).get("PHX_LOGGED_OUT"):
                        reset(inst)
                    run_steps(inst, spec["steps"])
                    time.sleep(spec.get("settle", 0.8))
                    tree = inst.call("ui_tree")["elements"]
                    rows = compare(spec, d, tree, cfg.get("labels", {}))
                except RuntimeError as e:
                    summary.append({"dump": n, "error": str(e)})
                    print(f"{n}: {e}", file=sys.stderr)
                    continue
                stem = n.removesuffix(".json")
                (out / f"{stem}.json").write_text(json.dumps({"dump": n, "viewport": [w, h], "dpr": d.dpr, "measured": when, "elements": rows, "phoenix_tree": tree}, indent=1, ensure_ascii=False))
                (out / f"{stem}.md").write_text(report_md(n, spec, rows, when))
                ok = sum(r["status"] == "OK" for r in rows)
                summary.append({"dump": n, "dpr": d.dpr, "view": spec.get("view", ""), "note": spec.get("note", ""), "matched": sum("delta" in r for r in rows), "ok": ok, "total": len(rows)})
                print(f"{n}: {ok}/{len(rows)} OK", flush=True)
                results[n] = rows
                if a.apply:
                    changed += apply_rows(spec, n, rows, when)
        finally:
            inst.stop()
    if a.apply:
        changed += apply_row_map(results, when)
    secs = time.time() - t0
    done = sum("error" not in s for s in summary)
    (out / "summary.json").write_text(json.dumps({"measured": when, "seconds": round(secs, 1), "dumps_per_minute": round(done / secs * 60, 1) if secs else 0, "dumps": summary, "applied": changed}, indent=1, ensure_ascii=False))
    print(f"{done} dumps in {secs:.0f} s ({done / secs * 60:.1f}/min), reports in {out}")
    if changed:
        print("updated rows:", *changed, sep="\n  ")


if __name__ == "__main__":
    main()
