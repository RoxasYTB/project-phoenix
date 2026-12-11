#!/usr/bin/env python3
import argparse
import json
import re
from pathlib import Path

DUMPS = Path("/mnt/windata/project-phoenix/dumps")
OUT = Path("/mnt/windata/project-phoenix/compare/parity-mock.json")
ADMINISTRATOR = 8


def nodes(name):
    p = DUMPS / name
    return json.loads(p.read_text())["nodes"] if p.exists() else []


def texts(ns, pred):
    return [n["text"].strip() for n in ns if n.get("text") and n["box"][2] > 2 and pred(n)]


def unique(xs):
    seen, out = set(), []
    for x in xs:
        if x and x not in seen:
            seen.add(x)
            out.append(x)
    return out


def under(ns, cls):
    by = {n["i"]: n for n in ns}
    root = next((n for n in ns if cls in (n.get("cls") or "")), None)

    def inside(n):
        while n:
            if n is root:
                return True
            n = by.get(n["p"])
        return False

    return texts(ns, inside) if root else []


def member_groups(ns):
    by = {n["i"]: n for n in ns}
    root = next((n for n in ns if "members_86es0b" in (n.get("cls") or "")), None)
    if not root:
        return []
    rows = [n for n in ns if n["p"] == root["i"] or (by.get(n["p"]) or {}).get("p") == root["i"]]
    kids = {}
    for n in ns:
        kids.setdefault(n["p"], []).append(n)

    def first(n, cls):
        stack = [n]
        while stack:
            m = stack.pop(0)
            if cls in (m.get("cls") or "") and (m.get("text") or "").strip():
                return m["text"].strip()
            stack.extend(kids.get(m["i"], []))
        return None

    groups = []
    for n in sorted(rows, key=lambda n: n["box"][1]):
        c = n.get("cls") or ""
        if "membersGroup" in c and "membersGroupHeader" not in c and "membersGroupName" not in c:
            name = first(n, "membersGroupName_")
            if name:
                groups.append({"role": name, "members": []})
        elif "member_Iy0c7A" in c and groups:
            name = first(n, "name_Wo4EpK")
            if name and name not in groups[-1]["members"]:
                groups[-1]["members"].append(name)
    return [g for g in groups if g["members"]]


def main():
    ap = argparse.ArgumentParser(description="Build the PHX_MOCK_PARITY file (visible names of the reference dumps) outside git")
    ap.add_argument("--out", type=Path, default=OUT)
    a = ap.parse_args()
    roles_dump = nodes("vanilla-menu-member-roles.json")
    roles = unique(t for t in under(roles_dump, "submenu_M3qk4j") if t != "*")
    peer = None
    for t in texts(nodes("vanilla-menu-dm.json"), lambda n: True):
        m = re.match(r"^@(.+)$", t)
        if m:
            peer = m.group(1)
            break
    members = unique(texts(roles_dump, lambda n: "name_Wo4EpK" in (n.get("cls") or "")))
    users = ([peer] if peer else []) + [m for m in members if m != peer]
    channel = None
    for f in sorted(DUMPS.glob("vanilla-*.json")):
        for t in texts(nodes(f.name), lambda n: "placeholder_" in (n.get("cls") or "")):
            m = re.match(r"^Envoyer un message dans #(.+)$", t)
            if m and "honeypot" not in m.group(1):
                channel = m.group(1)
                break
        if channel:
            break
    guild = next(iter(texts(nodes("vanilla-menu-guild.json"), lambda n: n.get("tag") == "h2" or "name_f37cb1" in (n.get("cls") or ""))), None)
    data = {
        "guilds": [guild] if guild else [],
        "channels": {"general": channel} if channel else {},
        "users": [{"display": u} for u in users],
        "roles": roles,
        "member_groups": member_groups(nodes("vanilla-guild-chat-busy.json")),
        "permissions": ADMINISTRATOR,
        "developer_mode": True,
        "unread": [1006],
    }
    if a.out.exists():
        kept = json.loads(a.out.read_text())
        data = {**{k: v for k, v in kept.items() if k not in data}, **data}
    a.out.parent.mkdir(parents=True, exist_ok=True)
    a.out.write_text(json.dumps(data, ensure_ascii=False, indent=1))
    print(f"{a.out}: {len(users)} users, {len(roles)} roles, {len(data['member_groups'])} member groups, guild {guild!r}, channel {channel!r}")


if __name__ == "__main__":
    main()
