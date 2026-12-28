#!/usr/bin/env python3
import argparse
import json
import re
from datetime import datetime, timezone
from pathlib import Path

DUMPS = Path("/mnt/windata/project-phoenix/dumps")
OUT = Path("/mnt/windata/project-phoenix/compare/parity-mock.json")
SHOP_MOCK = Path("/mnt/windata/project-phoenix/compare/shop-mock")
ADMINISTRATOR = 8
MANA_MENU = "2025-11-mana-context-menu"
TWELVE_DAYS = "2026-10-shop-twelve-days-promo"
NOTIFY_STATUS = "2026-11-notify-friends-on-custom-status-update"
SINGLE_SKU_HEADER = "2026-10-slayer-storefront-single-sku-wide-header"
COLLECTIBLES_APP = "1096190356233670716"
DAY = 86400
EMOJI_DATA = Path(__file__).resolve().parents[2] / "crates/phoenix-text/src/emoji_data.rs"
ROOT = Path(__file__).resolve().parents[2]
CDN = "https://cdn.discordapp.com"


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


def within(ns, cls):
    root = next((n for n in ns if cls in (n.get("cls") or "")), None)
    return within_node(ns, root) if root else []


def under(ns, cls):
    return texts(within(ns, cls), lambda n: True)


def feed(ns, users):
    cards, by = [], {n["i"]: n for n in ns}
    for n in ns:
        if n.get("tag") != "h3" or "lineClamp1_" not in (n.get("cls") or ""):
            continue
        card = by.get(n["p"])
        while card and "Il y a" not in " ".join(t for t in texts(within_node(ns, card), lambda m: True)):
            card = by.get(card["p"])
        if not card:
            continue
        inner = within_node(ns, card)
        name = next(iter(texts(inner, lambda m: "name_Wo4EpK" in (m.get("cls") or ""))), None)
        days = next((int(m.group(1)) for t in texts(inner, lambda m: True) if (m := re.match(r"^Il y a (\d+)j$", t))), None)
        labels = texts(inner, lambda m: "badgeLabel_" in (m.get("cls") or ""))
        if name in users and days is not None:
            cards.append({"user": users.index(name) + 2, "game": n["text"].strip(), "days": days, "first_time": "Nouveau joueur" in labels, "resurrected": "Résurrection" in labels})
    return cards


def within_node(ns, root):
    by = {n["i"]: n for n in ns}

    def inside(n):
        while n:
            if n is root:
                return True
            n = by.get(n["p"])
        return False

    return [n for n in ns if inside(n)]


def cls_has(n, c):
    return c in (n.get("cls") or "")


def experiments():
    margins = set()
    for f in sorted(DUMPS.glob("vanilla-menu-*.json")):
        margins |= {n["style"].get("margin") for n in nodes(f.name) if cls_has(n, "separator_M3qk4j")}
    out = {}
    if margins == {"8px 0px"}:
        out[MANA_MENU] = 1
    elif margins == {"8px"}:
        out[MANA_MENU] = 0
    if any(cls_has(n, "sequencedOfferCarousel_XBXDcd") for n in nodes("vanilla-shop-promotion.json")):
        out[TWELVE_DAYS] = 1
    if any(cls_has(n, "label_VhFsFg") and (n.get("text") or "").startswith("Partager quand je mets mon statut personnalisé") for n in nodes("vanilla-settings-13-Confidentialit.json")):
        out[NOTIFY_STATUS] = 1
    if any(cls_has(n, "cardFullWidth_RGwqSL") or cls_has(n, "backgroundImageHero_TgTH47") for n in nodes("vanilla-game-shop.json")):
        out[SINGLE_SKU_HEADER] = 1
    return out


def unicode_shortcodes():
    names = set()
    for m in re.finditer(r'^\("[^"]*","([^"]*)","([^"]*)"', EMOJI_DATA.read_text(), re.M):
        names.add(m.group(1))
        names.update(a for a in m.group(2).split(" ") if a)
    return names


def reactions():
    names = [m.group(1) for t in under(nodes("vanilla-menu-message-addreaction.json"), "submenu_M3qk4j") if (m := re.match(r"^:(.+):$", t))]
    if not names:
        return []
    unicode = unicode_shortcodes()
    return [{"name": n} if n in unicode else {"name": n, "custom": True} for n in unique(names)]


def remaining_secs(text):
    units = {"jour": DAY, "heure": 3600, "minute": 60, "seconde": 1}
    return sum(int(v) * units[u] for v, u in re.findall(r"(\d+)\s(jour|heure|minute|seconde)", text.replace("\xa0", " ")))


def shop_promotion():
    ns = nodes("vanilla-shop-promotion.json")
    home_p, store_p = SHOP_MOCK / "home.json", SHOP_MOCK / "storefront.json"
    if not ns or not home_p.exists() or not store_p.exists():
        return
    by = {n["i"]: n for n in ns}
    items = [n for n in ns if cls_has(n, "sequencedOfferItem_XBXDcd")]
    if not items:
        return
    days, revealed, open_day = [], [], None
    for k, it in enumerate(items, start=1):
        inner = within_node(ns, it)
        tile = next((n for n in inner if cls_has(n, "tile_IxwVgM")), {})
        days.append({"position": k, "card_shape": "LARGE_SQUARE" if cls_has(tile, "largeSquareTile_") else "SMALL_SQUARE", "assets": {}})
        if cls_has(tile, "openableTile_"):
            open_day = k
        if cls_has(tile, "productTile_"):
            revealed.append(next(iter(texts(inner, lambda n: cls_has(n, "productName_UGbKo5"))), None))
    if open_day is None:
        return
    left = next((remaining_secs(n["text"]) for n in ns if cls_has(n, "hiddenVisually_") and "Temps restant" in (n.get("text") or "")), DAY)
    box = next((n for n in ns if cls_has(n, "container_arblTP")), {})
    style = next((s for c, s in (("transparent_arblTP", "TRANSPARENT"), ("light_arblTP", "LIGHT"), ("gradient", "GRADIENT_V1")) if cls_has(box, c)), "DARK")
    cta = any(n.get("tag") == "button" for n in within_node(ns, box)) if box else True
    home = json.loads(home_p.read_text())
    store = json.loads(store_p.read_text())
    hero = next((b for b in home.get("shop_blocks", []) if b.get("type") == 0), None)
    if not hero:
        return
    cat = hero["category_sku_id"]
    catalog = {p["name"]: p for c in store.get("categories", []) + home.get("categories", []) if c.get("sku_id") == cat for p in c.get("products", [])}
    entry = next((c for c in home.get("categories", []) if c.get("sku_id") == cat), None)
    if entry is None or not entry.get("products"):
        return
    base = entry["products"][0]
    products = []
    for k, name in enumerate(revealed, start=1):
        p = catalog.get(name)
        if p is None and name:
            p = json.loads(json.dumps(base))
            p["name"] = name
            p["sku_id"] = str(int(base["sku_id"]) + 1000 + k)
        if p is not None:
            products.append(p)
    entry["products"] = products
    taken = int((DUMPS / "vanilla-shop-promotion.json").stat().st_mtime)
    starts = taken + left - open_day * DAY
    offers = {"collection_id": cat, "starts_at": datetime.fromtimestamp(starts, timezone.utc).isoformat(), "ends_in_secs": left + (len(days) - open_day) * DAY, "promotions": days}
    if any(cls_has(n, "helpArticle_tQQC_c") for n in ns):
        offers["help_center_article_id"] = "0"
    meta = {"type": "COLLECTION_SEQUENCED_OFFER", "collection_id": cat, "position": open_day, "countdown_style": style, "show_countdown_cta": cta, "countdown_position": "LEFT" if cls_has(box, "alignStart_arblTP") else "RIGHT", "navigation": {"tab": {"title": hero.get("name", ""), "icon": "TAG"}}}
    promos = {"promotions": [{"id": "0", "application_id": COLLECTIBLES_APP, "starts_in_secs": left - DAY, "ends_in_secs": left, "tenant_metadata": {"collectibles": meta}}]}
    for name, v in (("home_promo", home), ("sequenced_offers", offers), ("promotions", promos)):
        (SHOP_MOCK / f"{name}.json").write_text(json.dumps(v, ensure_ascii=False))
    print(f"shop promotion: day {open_day} of {len(days)}, {len(products)} revealed products, {left}s left, {style}")


def palettes():
    table = (ROOT / "crates/phoenix-backend/src/rest/nameplate.rs").read_text()
    return {int(rgb, 16): name for name, rgb in re.findall(r'"(\w+)" => 0x([0-9A-Fa-f]{6})', table)}


def shop_nameplates():
    p = SHOP_MOCK / "storefront.json"
    if not p.exists():
        return {}
    out = {}
    for c in json.loads(p.read_text()).get("categories", []):
        for prod in c.get("products", []):
            for it in prod.get("items", []):
                asset, pal = it.get("asset") or "", it.get("palette")
                if asset.startswith("nameplates/") and pal and pal not in out:
                    out[pal] = f"{CDN}/assets/collectibles/{asset}{'' if asset.endswith('/') else '/'}static.png"
    return out


def deco_src(n):
    m = re.search(r'class="avatarDecoration_XpIUHy"[^>]*src="([^"]+)"', n.get("svg") or "")
    return m.group(1) if m else None


def collectibles():
    ns = nodes("vanilla-members-nameplate.json")
    by_rgb, plates = palettes(), shop_nameplates()
    rows = []
    for row in sorted((n for n in ns if cls_has(n, "nameplated_J1Adu_")), key=lambda n: n["box"][1]):
        inner = within_node(ns, row)
        deco = next((d for d in map(deco_src, (n for n in inner if cls_has(n, "avatarDecorationContainer_XpIUHy"))) if d), None)
        grad = next((n["style"].get("background-image", "") for n in inner if cls_has(n, "container_AFi54G")), "")
        rgb = next((int(r) << 16 | int(g) << 8 | int(b) for r, g, b, a in re.findall(r"rgba\((\d+), (\d+), (\d+), ([\d.]+)\)", grad) if float(a) > 0), None)
        entry = {"decoration": deco} if deco else {}
        if rgb is not None and by_rgb.get(rgb) in plates:
            entry.update(nameplate=plates[by_rgb[rgb]], palette=rgb)
        if entry:
            rows.append(entry)
    popout = nodes("vanilla-profile-popout-decoration.json")
    card = within(popout, "outer_P1YEjQ")
    opened = next((d for d in map(deco_src, (n for n in card if cls_has(n, "avatarDecorationContainer_XpIUHy"))) if d), None)
    rows.sort(key=lambda r: r.get("decoration") != opened)
    return rows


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
    guild = next(iter(texts(nodes("vanilla-guild-text.json"), lambda n: n.get("tag") == "h2" or "name_f37cb1" in (n.get("cls") or ""))), None)
    other_menu = under(nodes("vanilla-menu-guild-other.json"), "menu_M3qk4j")
    admin_guilds = [101] if "Paramètres du serveur" in other_menu else []
    not_owned_guilds = [101] if "Quitter le serveur" in other_menu else []
    bio = " ".join(under(nodes("vanilla-profile-popout.json"), "bioText_qjJ3Wv")) or None
    data = {
        "guilds": [guild] if guild else [],
        "channels": {"general": channel} if channel else {},
        "users": [{"display": u} for u in users],
        "roles": roles,
        "permissions": ADMINISTRATOR,
        "admin_guilds": admin_guilds,
        "not_owned_guilds": not_owned_guilds,
        "developer_mode": True,
        "unread": [1006],
    }
    profile = {"bio": bio} if bio else {}
    row = within(nodes("vanilla-profile-modal-tab1.json"), "usernameAndPronounsRow_C2XpHA")
    tag = next(iter(texts(row, lambda n: "tagText_" in (n.get("cls") or ""))), None)
    if row:
        profile["pronouns"] = " ".join(texts(row, lambda n: "pronouns_" in (n.get("cls") or "")))
    if tag:
        profile["tag"] = tag
    popout = nodes("vanilla-profile-popout.json")
    status = next(iter(texts(popout, lambda n: "statusText_" in (n.get("cls") or ""))), None)
    if status:
        profile["status"] = status
    username = next(iter(texts(popout, lambda n: "userTagUsername_" in (n.get("cls") or ""))), None)
    if username:
        profile["username"] = username
    profile["badges"] = sum("badge_IqWmhA" in (n.get("cls") or "") for n in popout)
    more = next((int(m.group(1)) for n in popout if (m := re.match(r"^Voir (\d+) de plus$", n.get("aria") or ""))), 0)
    profile["roles"] = sum("roleTag_" in (n.get("cls") or "") for n in popout) + more
    if profile:
        data["profile"] = profile
    cards = feed(nodes("vanilla-members.json"), users)
    if cards:
        data["feed"] = cards
    account = {}
    acct = nodes("vanilla-account-status-sub.json")
    acct_bio = " ".join(under(acct, "bioText_qjJ3Wv"))
    if acct_bio:
        account["bio"] = acct_bio
    card = within(acct, "card_M2WrKU")
    name = next(iter(texts(card, lambda n: "body-xs/medium_" in (n.get("cls") or ""))), None)
    title = next(iter(texts(card, lambda n: "heading-xs/semibold_" in (n.get("cls") or ""))), None)
    if name and title:
        account["widget"] = {"name": name, "title": title}
    if account:
        data["account"] = account
    call = next(iter(under(nodes("vanilla-quests-home.json"), "channel_9U6LUN")), None)
    if call:
        data["call"] = {"recipients": call.split(", ", 2)}
    reacts = reactions()
    if reacts:
        data["reactions"] = reacts
    items = collectibles()
    if items:
        data["collectibles"] = items
    exps = experiments()
    if exps:
        data["experiments"] = exps
    shop_promotion()
    shop = {p.stem: str(p) for p in sorted(SHOP_MOCK.glob("*.json"))}
    if shop:
        data["shop"] = shop
    a.out.parent.mkdir(parents=True, exist_ok=True)
    a.out.write_text(json.dumps(data, ensure_ascii=False, indent=1))
    print(f"{a.out}: {len(users)} users, {len(roles)} roles, guild {guild!r}, channel {channel!r}")


if __name__ == "__main__":
    main()
