use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;

use gpui::{
    App, Bounds, DispatchPhase, HighlightStyle, Hsla, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, SharedString,
    Styled, TextLayout, TextRun, Window, canvas,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub msg: u64,
    pub block: usize,
    pub ix: usize,
}

#[derive(Clone, Copy, Debug, Default)]
struct Sel {
    anchor: Option<Pos>,
    focus: Option<Pos>,
    drag: bool,
    channel: Option<u64>,
}

#[derive(Clone)]
struct Cell {
    msg: u64,
    block: usize,
    start: usize,
    len: usize,
    bounds: Bounds<Pixels>,
    layout: TextLayout,
    view: gpui::EntityId,
}

#[derive(Clone, Default)]
struct Block {
    text: SharedString,
    swaps: Vec<(Range<usize>, SharedString)>,
    inline: bool,
    glue_next: bool,
}

thread_local! {
    static SEL: RefCell<Sel> = RefCell::new(Sel::default());
    static CELLS: RefCell<Vec<Cell>> = const { RefCell::new(Vec::new()) };
    static TEXTS: RefCell<BTreeMap<(u64, usize), Block>> = const { RefCell::new(BTreeMap::new()) };
    static AREA: RefCell<Option<Bounds<Pixels>>> = const { RefCell::new(None) };
    static POINTER: RefCell<Option<Point<Pixels>>> = const { RefCell::new(None) };
}

pub fn autoscroll_step(area: Bounds<Pixels>, p: Point<Pixels>) -> Option<Pixels> {
    let over = if p.y < area.top() {
        p.y - area.top()
    } else if p.y > area.bottom() {
        p.y - area.bottom()
    } else {
        return None;
    };
    let max = gpui::px(40.);
    Some((over / 2.).clamp(-max, max))
}

fn set_focus(p: Pos) -> bool {
    SEL.with(|s| {
        let mut s = s.borrow_mut();
        let moved = s.focus != Some(p);
        s.focus = Some(p);
        moved
    })
}

pub fn selection_bg() -> Hsla {
    gpui::Hsla::from(gpui::rgba(SELECTION_RGBA))
}

pub fn overlay() -> gpui::Div {
    gpui::div().absolute().inset_0().bg(selection_bg())
}

pub const SELECTION_RGBA: u32 = 0x0041c6cc;
pub const REPLY_BLOCK: usize = 0;
pub const COMPACT_TIME_BLOCK: usize = 1;
pub const AUTHOR_BLOCK: usize = 2;
pub const TAG_BLOCK: usize = 3;
pub const TIME_BLOCK: usize = 4;
pub const COLON_BLOCK: usize = 5;
pub const BODY_BASE: usize = 6;
pub const ATTACH_BASE: usize = 5_000;
pub const TIME_PREFIX: usize = " — ".len();
pub const EMBED_BASE: usize = 10_000;
pub const EMBED_STRIDE: usize = 1_000;
pub const EMBED_PROVIDER: usize = 1;
pub const EMBED_AUTHOR: usize = 2;
pub const EMBED_TITLE: usize = 3;
pub const EMBED_DESCRIPTION: usize = 10;
pub const EMBED_FIELDS: usize = 200;
pub const EMBED_FOOTER: usize = 900;

pub fn begin_view(view: gpui::EntityId) {
    CELLS.with(|c| c.borrow_mut().retain(|c| c.view != view));
}

pub fn begin_frame(channel: Option<u64>, kept: impl Fn(gpui::EntityId) -> bool) {
    CELLS.with(|c| c.borrow_mut().retain(|c| kept(c.view)));
    let changed = SEL.with(|s| {
        let mut s = s.borrow_mut();
        if s.channel != channel {
            *s = Sel { channel, ..Sel::default() };
            true
        } else {
            false
        }
    });
    if changed {
        TEXTS.with(|t| t.borrow_mut().clear());
    }
}

pub fn note(msg: u64, block: usize, text: SharedString, emoji: &[(Range<usize>, SharedString)]) {
    let swaps = emoji
        .iter()
        .map(|(r, token)| {
            let shown = phoenix_media::emoji::parse_custom(token).map_or_else(|| token.clone(), |e| SharedString::from(format!(":{}:", e.name)));
            (r.clone(), shown)
        })
        .collect();
    TEXTS.with(|t| t.borrow_mut().insert((msg, block), Block { text, swaps, inline: false, glue_next: false }));
}

fn put(t: &mut BTreeMap<(u64, usize), Block>, msg: u64, block: usize, text: Option<SharedString>, inline: bool, glue_next: bool) {
    match text {
        Some(text) => t.insert((msg, block), Block { text, swaps: Vec::new(), inline, glue_next }),
        None => t.remove(&(msg, block)),
    };
}

fn put_framed(t: &mut BTreeMap<(u64, usize), Block>, msg: u64, block: usize, framed: Option<(&str, &str, &str)>, inline: bool, glue_next: bool) {
    let Some((pre, mid, post)) = framed else {
        t.remove(&(msg, block));
        return;
    };
    let same = t.get(&(msg, block)).is_some_and(|b| {
        b.inline == inline
            && b.glue_next == glue_next
            && b.swaps.is_empty()
            && b.text.strip_prefix(pre).and_then(|r| r.strip_suffix(post)).is_some_and(|m| m == mid)
    });
    if !same {
        put(t, msg, block, Some(format!("{pre}{mid}{post}").into()), inline, glue_next);
    }
}

pub fn note_header(msg: u64, tag: Option<&str>, time: &SharedString, compact: bool) {
    let time: &str = time;
    TEXTS.with(|t| {
        let t = &mut *t.borrow_mut();
        put_framed(t, msg, TAG_BLOCK, tag.map(|tag| (" [", tag, "], ")), true, false);
        if compact {
            put_framed(t, msg, COMPACT_TIME_BLOCK, Some(("[", time, "] ")), false, true);
            put(t, msg, TIME_BLOCK, None, true, false);
            put(t, msg, COLON_BLOCK, Some(": ".into()), true, true);
        } else {
            put(t, msg, COMPACT_TIME_BLOCK, None, false, false);
            put_framed(t, msg, TIME_BLOCK, Some((" — ", time, "")), true, false);
            put(t, msg, COLON_BLOCK, None, true, false);
        }
    });
}

pub fn note_reply(msg: u64, tag: Option<&str>) {
    TEXTS.with(|t| put_framed(&mut t.borrow_mut(), msg, REPLY_BLOCK, tag.map(|tag| (" [", tag, "], ")), false, false));
}

pub fn note_inline(msg: u64, block: usize, text: SharedString) {
    TEXTS.with(|t| put(&mut t.borrow_mut(), msg, block, Some(text), true, false));
}

pub fn note_image(msg: u64, index: usize, alt: SharedString) {
    TEXTS.with(|t| put(&mut t.borrow_mut(), msg, ATTACH_BASE + index, Some(alt), false, false));
}

pub fn selectable(msg: u64, block: usize, start: usize, text: SharedString, font: gpui::Font, color: Hsla) -> gpui::AnyElement {
    let len = text.len();
    let st = selectable_text(msg, block, start, text, font, color);
    let probe = probe(st.layout().clone(), msg, block, start, len);
    gpui::div().relative().child(st).child(probe).into_any_element()
}

pub fn selectable_parts(msg: u64, block: usize, start: usize, text: SharedString, font: gpui::Font, color: Hsla) -> [gpui::AnyElement; 2] {
    let len = text.len();
    let st = selectable_text(msg, block, start, text, font, color);
    let probe = probe(st.layout().clone(), msg, block, start, len);
    [st.into_any_element(), probe.into_any_element()]
}

pub fn inherited(msg: u64, block: usize, start: usize, text: SharedString) -> gpui::AnyElement {
    let len = text.len();
    let st = inherited_text(msg, block, start, text);
    let probe = probe(st.layout().clone(), msg, block, start, len);
    gpui::div().relative().child(st).child(probe).into_any_element()
}

pub fn inherited_text(msg: u64, block: usize, start: usize, text: SharedString) -> gpui::StyledText {
    let len = text.len();
    let bg = HighlightStyle { background_color: Some(selection_bg()), ..Default::default() };
    gpui::StyledText::new(text).with_highlights(range_in(msg, block, start, len).map(|r| (r, bg)))
}

pub fn selectable_text(msg: u64, block: usize, start: usize, text: SharedString, font: gpui::Font, color: Hsla) -> gpui::StyledText {
    let len = text.len();
    let run = TextRun { len, font, color, background_color: None, underline: None, strikethrough: None };
    gpui::StyledText::new(text).with_runs(highlight(msg, block, start, len, vec![run]))
}

pub fn probe_with(layout: TextLayout, msg: u64, block: usize, start: usize, len: usize, also: impl Fn(Bounds<Pixels>) + 'static) -> impl IntoElement {
    canvas(
        move |b, window, _| {
            also(b);
            let bounds = layout.bounds();
            let view = window.current_view();
            CELLS.with(|c| c.borrow_mut().push(Cell { msg, block, start, len, bounds, layout: layout.clone(), view }));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

pub fn ghost(msg: u64, block: usize, text: SharedString) -> gpui::AnyElement {
    let len = text.len();
    let bg = HighlightStyle { background_color: Some(selection_bg()), ..Default::default() };
    let st = gpui::StyledText::new(text).with_highlights(range_in(msg, block, 0, len).map(|r| (r, bg)));
    let probe = probe(st.layout().clone(), msg, block, 0, len);
    gpui::div().absolute().top_0().left_0().text_color(gpui::transparent_black()).child(st).child(probe).into_any_element()
}

pub fn spanned(msg: u64, block: usize) -> bool {
    let len = TEXTS.with(|t| t.borrow().get(&(msg, block)).map(|b| b.text.len()));
    len.is_some_and(|len| range_in(msg, block, 0, len).is_some())
}

pub fn html_for(text: &str) -> String {
    let mut out = String::from("<meta charset='utf-8'>");
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push_str("<br>");
        }
        for c in line.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                c => out.push(c),
            }
        }
    }
    out
}

fn ordered() -> Option<(Pos, Pos)> {
    SEL.with(|s| {
        let s = s.borrow();
        let (a, f) = (s.anchor?, s.focus?);
        (a != f).then(|| if a <= f { (a, f) } else { (f, a) })
    })
}

pub fn has_selection() -> bool {
    ordered().is_some()
}

pub fn clear() -> bool {
    SEL.with(|s| {
        let mut s = s.borrow_mut();
        let had = s.anchor.is_some();
        s.anchor = None;
        s.focus = None;
        s.drag = false;
        had
    })
}

pub fn range_in(msg: u64, block: usize, start: usize, len: usize) -> Option<Range<usize>> {
    let (a, b) = ordered()?;
    let key = (msg, block);
    if key < (a.msg, a.block) || key > (b.msg, b.block) {
        return None;
    }
    let from = if key == (a.msg, a.block) { a.ix } else { 0 };
    let to = if key == (b.msg, b.block) { b.ix } else { usize::MAX };
    let lo = from.max(start);
    let hi = to.min(start + len);
    (lo < hi).then(|| lo - start..hi - start)
}

pub fn covers(msg: u64, block: usize, r: &Range<usize>) -> bool {
    range_in(msg, block, r.start, r.len()).is_some_and(|s| s.start == 0 && s.end == r.len())
}

pub fn paint_runs(runs: &[TextRun], range: Range<usize>, bg: Hsla) -> Vec<TextRun> {
    let mut out = Vec::with_capacity(runs.len() + 2);
    let mut at = 0;
    for run in runs {
        let end = at + run.len;
        let cuts = [at, range.start.clamp(at, end), range.end.clamp(at, end), end];
        for w in cuts.windows(2) {
            if w[1] > w[0] {
                let mut piece = run.clone();
                piece.len = w[1] - w[0];
                if w[0] >= range.start && w[1] <= range.end {
                    piece.background_color = Some(bg);
                }
                out.push(piece);
            }
        }
        at = end;
    }
    out
}

pub fn highlight(msg: u64, block: usize, start: usize, len: usize, runs: Vec<TextRun>) -> Vec<TextRun> {
    match range_in(msg, block, start, len) {
        Some(r) => paint_runs(&runs, r, selection_bg()),
        None => runs,
    }
}

pub fn probe(layout: TextLayout, msg: u64, block: usize, start: usize, len: usize) -> impl IntoElement {
    canvas(
        move |_, window, _| {
            let bounds = layout.bounds();
            let view = window.current_view();
            CELLS.with(|c| c.borrow_mut().push(Cell { msg, block, start, len, bounds, layout: layout.clone(), view }));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_0()
}

pub fn probe_all(msg: u64, block: usize, parts: Vec<(TextLayout, usize, usize)>) -> impl IntoElement {
    canvas(
        move |_, window, _| {
            let view = window.current_view();
            CELLS.with(|c| {
                let mut c = c.borrow_mut();
                for (layout, start, len) in &parts {
                    c.push(Cell { msg, block, start: *start, len: *len, bounds: layout.bounds(), layout: layout.clone(), view });
                }
            });
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_0()
}

fn cell_pos(c: &Cell, p: Point<Pixels>) -> Pos {
    let ix = match c.layout.index_for_position(p) {
        Ok(i) | Err(i) => i,
    };
    Pos { msg: c.msg, block: c.block, ix: c.start + ix.min(c.len) }
}

fn exact(p: Point<Pixels>) -> Option<(Cell, Pos)> {
    CELLS.with(|c| c.borrow().iter().find(|c| c.bounds.contains(&p)).map(|c| (c.clone(), cell_pos(c, p))))
}

pub fn nearest_in(cells: &[(Pos, Bounds<Pixels>, Pos)], p: Point<Pixels>) -> Option<Pos> {
    let mut best: Option<Pos> = None;
    let mut first: Option<Pos> = None;
    for (start, b, end) in cells {
        if first.is_none_or(|f| *start < f) {
            first = Some(*start);
        }
        let before = b.bottom() <= p.y || (b.top() <= p.y && b.left() <= p.x);
        if before && best.is_none_or(|x| *end > x) {
            best = Some(*end);
        }
    }
    best.or(first)
}

fn nearest(p: Point<Pixels>) -> Option<Pos> {
    if let Some((_, pos)) = exact(p) {
        return Some(pos);
    }
    let cells: Vec<(Pos, Bounds<Pixels>, Pos)> = CELLS.with(|c| {
        c.borrow()
            .iter()
            .map(|c| (Pos { msg: c.msg, block: c.block, ix: c.start }, c.bounds, Pos { msg: c.msg, block: c.block, ix: c.start + c.len }))
            .collect()
    });
    nearest_in(&cells, p)
}

pub fn word_at(text: &str, ix: usize) -> Range<usize> {
    let ix = ix.min(text.len());
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let start = text[..ix].char_indices().rev().take_while(|(_, c)| is_word(*c)).last().map_or(ix, |(i, _)| i);
    let end = text[ix..].char_indices().find(|(_, c)| !is_word(*c)).map_or(text.len(), |(i, _)| ix + i);
    if start == end {
        let next = text[ix..].chars().next().map_or(0, char::len_utf8);
        return ix..ix + next;
    }
    start..end
}

pub fn line_at(text: &str, ix: usize) -> Range<usize> {
    let ix = ix.min(text.len());
    let start = text[..ix].rfind('\n').map_or(0, |i| i + 1);
    let end = text[ix..].find('\n').map_or(text.len(), |i| ix + i);
    start..end
}

fn block_text(msg: u64, block: usize) -> Option<SharedString> {
    TEXTS.with(|t| t.borrow().get(&(msg, block)).map(|b| b.text.clone()))
}

pub fn on_down(ev: &MouseDownEvent, w: &mut Window, _: &mut App) {
    let hit = exact(ev.position);
    let Some((_, pos)) = hit else {
        if !ev.modifiers.shift && clear() {
            w.refresh();
        }
        return;
    };
    SEL.with(|s| {
        let mut s = s.borrow_mut();
        if ev.modifiers.shift && s.anchor.is_some() {
            s.focus = Some(pos);
            s.drag = true;
            return;
        }
        let span = match ev.click_count {
            2 => block_text(pos.msg, pos.block).map(|t| word_at(&t, pos.ix)),
            n if n >= 3 => block_text(pos.msg, pos.block).map(|t| line_at(&t, pos.ix)),
            _ => None,
        };
        match span {
            Some(r) => {
                s.anchor = Some(Pos { ix: r.start, ..pos });
                s.focus = Some(Pos { ix: r.end, ..pos });
                s.drag = false;
            }
            None => {
                s.anchor = Some(pos);
                s.focus = Some(pos);
                s.drag = true;
            }
        }
    });
    w.refresh();
}

pub fn listener(list: gpui::ListState) -> impl IntoElement {
    canvas(
        |bounds, _, _| {
            AREA.with(|a| *a.borrow_mut() = Some(bounds));
        },
        move |_, _, w, _| {
            let dragging = SEL.with(|s| s.borrow().drag);
            let pointer = POINTER.with(|p| *p.borrow());
            let area = AREA.with(|a| *a.borrow());
            if let (true, Some(p), Some(area)) = (dragging, pointer, area)
                && let Some(step) = autoscroll_step(area, p)
            {
                list.scroll_by(step);
                let inside = gpui::point(p.x, p.y.clamp(area.top() + gpui::px(1.), area.bottom() - gpui::px(1.)));
                if let Some(pos) = nearest(inside) {
                    set_focus(pos);
                }
                w.request_animation_frame();
            }
            w.on_mouse_event(|ev: &MouseMoveEvent, phase, w, _| {
                if phase != DispatchPhase::Bubble || ev.pressed_button != Some(MouseButton::Left) {
                    return;
                }
                if !SEL.with(|s| s.borrow().drag) {
                    return;
                }
                POINTER.with(|p| *p.borrow_mut() = Some(ev.position));
                let scrolling = AREA.with(|a| a.borrow().and_then(|b| autoscroll_step(b, ev.position)).is_some());
                if scrolling {
                    w.refresh();
                    return;
                }
                if let Some(p) = nearest(ev.position)
                    && set_focus(p)
                {
                    w.refresh();
                }
            });
            w.on_mouse_event(|ev: &MouseUpEvent, phase, _, _| {
                if phase == DispatchPhase::Bubble && ev.button == MouseButton::Left {
                    SEL.with(|s| s.borrow_mut().drag = false);
                    POINTER.with(|p| *p.borrow_mut() = None);
                }
            });
            w.on_mouse_event(|ev: &MouseDownEvent, phase, w, _| {
                if phase != DispatchPhase::Capture || ev.button != MouseButton::Left {
                    return;
                }
                let inside = AREA.with(|a| a.borrow().is_some_and(|b| b.contains(&ev.position)));
                if !inside && clear() {
                    w.refresh();
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn slice(b: &Block, from: usize, to: usize) -> String {
    let to = to.min(b.text.len());
    let from = from.min(to);
    let mut out = String::new();
    let mut at = from;
    for (r, shown) in b.swaps.iter().filter(|(r, _)| r.start >= from && r.end <= to) {
        if r.start < at {
            continue;
        }
        out.push_str(b.text.get(at..r.start).unwrap_or_default());
        out.push_str(shown);
        at = r.end;
    }
    out.push_str(b.text.get(at..to).unwrap_or_default());
    out
}

pub fn selected_text() -> Option<String> {
    let (a, b) = ordered()?;
    let parts: Vec<(bool, bool, String)> = TEXTS.with(|t| {
        t.borrow()
            .range((a.msg, a.block)..=(b.msg, b.block))
            .map(|(&(msg, block), blk)| {
                let from = if (msg, block) == (a.msg, a.block) { a.ix } else { 0 };
                let to = if (msg, block) == (b.msg, b.block) { b.ix } else { usize::MAX };
                (blk.inline, blk.glue_next, slice(blk, from, to))
            })
            .collect()
    });
    let mut out = String::new();
    let mut glued = false;
    for (i, (inline, glue_next, s)) in parts.iter().enumerate() {
        if i > 0 && !inline && !glued {
            out.push('\n');
        }
        glued = *glue_next;
        out.push_str(s);
    }
    (!out.is_empty()).then_some(out)
}

pub fn copy(cx: &mut App) -> bool {
    match selected_text() {
        Some(s) => {
            let html = html_for(&s);
            cx.write_to_clipboard(gpui::ClipboardItem::new_string_with_html(s, html));
            true
        }
        None => false,
    }
}

pub fn google_url(text: &str) -> String {
    let mut q = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => q.push(b as char),
            _ => q.push_str(&format!("%{b:02X}")),
        }
    }
    format!("https://www.google.com/search?q={q}")
}

#[cfg(test)]
pub fn set_for_test(channel: Option<u64>, anchor: Pos, focus: Pos) {
    SEL.with(|s| *s.borrow_mut() = Sel { anchor: Some(anchor), focus: Some(focus), drag: false, channel });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(msg: u64, block: usize, ix: usize) -> Pos {
        Pos { msg, block, ix }
    }

    #[test]
    fn copies_across_messages_in_order_and_names_custom_emoji() {
        begin_frame(Some(1), |_| false);
        note(10, 0, "hello world".into(), &[]);
        note(11, 0, "a <:wave:42> b".into(), &[(2..12, "<:wave:42>".into())]);
        note(12, 0, "last".into(), &[]);
        set_for_test(Some(1), p(12, 0, 2), p(10, 0, 6));
        assert_eq!(selected_text().as_deref(), Some("world\na :wave: b\nla"));
        assert_eq!(range_in(11, 0, 2, 10), Some(0..10));
        assert_eq!(range_in(10, 0, 0, 5), None);
        assert_eq!(range_in(10, 0, 6, 5), Some(0..5));
        begin_frame(Some(2), |_| false);
        assert!(!has_selection());
        assert!(selected_text().is_none());
    }

    #[test]
    fn autoscroll_only_past_the_list_edges_and_capped() {
        let area = Bounds { origin: gpui::point(gpui::px(0.), gpui::px(100.)), size: gpui::size(gpui::px(500.), gpui::px(400.)) };
        assert_eq!(autoscroll_step(area, gpui::point(gpui::px(10.), gpui::px(300.))), None);
        assert_eq!(autoscroll_step(area, gpui::point(gpui::px(10.), gpui::px(90.))), Some(gpui::px(-5.)));
        assert_eq!(autoscroll_step(area, gpui::point(gpui::px(10.), gpui::px(700.))), Some(gpui::px(40.)));
    }

    #[test]
    fn words_lines_and_google_query() {
        assert_eq!(word_at("salut les amis", 7), 6..9);
        assert_eq!(word_at("salut les amis", 5), 0..5);
        assert_eq!(line_at("un\ndeux trois\nquatre", 5), 3..13);
        assert_eq!(google_url("é a&b"), "https://www.google.com/search?q=%C3%A9%20a%26b");
    }

    #[test]
    fn highlight_splits_runs_at_the_selection_edges() {
        let run = |len: usize| TextRun { len, font: gpui::font("x"), color: gpui::black(), background_color: None, underline: None, strikethrough: None };
        let out = paint_runs(&[run(4), run(4)], 2..6, gpui::white());
        let lens: Vec<usize> = out.iter().map(|r| r.len).collect();
        assert_eq!(lens, vec![2, 2, 2, 2]);
        let painted: Vec<bool> = out.iter().map(|r| r.background_color.is_some()).collect();
        assert_eq!(painted, vec![false, true, true, false]);
    }

    #[test]
    fn dragging_past_the_text_lands_on_the_cell_before_the_pointer() {
        let b = |x: f32, y: f32| Bounds { origin: gpui::point(gpui::px(x), gpui::px(y)), size: gpui::size(gpui::px(40.), gpui::px(20.)) };
        let cells = vec![(p(1, 0, 0), b(0., 0.), p(1, 0, 5)), (p(1, 0, 6), b(50., 0.), p(1, 0, 11)), (p(2, 0, 0), b(0., 30.), p(2, 0, 4))];
        assert_eq!(nearest_in(&cells, gpui::point(gpui::px(200.), gpui::px(10.))), Some(p(1, 0, 11)));
        assert_eq!(nearest_in(&cells, gpui::point(gpui::px(200.), gpui::px(60.))), Some(p(2, 0, 4)));
        assert_eq!(nearest_in(&cells, gpui::point(gpui::px(-5.), gpui::px(-5.))), Some(p(1, 0, 0)));
    }

    #[test]
    fn copies_author_body_and_embed_in_visual_order() {
        begin_frame(Some(7), |_| false);
        note(100, AUTHOR_BLOCK, "Alice".into(), &[]);
        note(100, BODY_BASE, "hello".into(), &[]);
        note(100, EMBED_BASE + 1, "Embed Title".into(), &[]);
        note(100, EMBED_BASE + 10, "Embed Desc".into(), &[]);
        set_for_test(Some(7), p(100, AUTHOR_BLOCK, 0), p(100, EMBED_BASE + 10, 10));
        assert_eq!(selected_text().as_deref(), Some("Alice\nhello\nEmbed Title\nEmbed Desc"));
    }

    #[test]
    fn copies_every_embed_part_in_the_order_the_client_shows_them() {
        begin_frame(Some(11), |_| false);
        let e = EMBED_BASE;
        note(5, e + EMBED_FOOTER, "Footer".into(), &[]);
        note_inline(5, e + EMBED_FOOTER + 1, "\u{2022}".into());
        note_inline(5, e + EMBED_FOOTER + 2, "08/12/2026".into());
        note(5, e + EMBED_FIELDS + 1, "Value".into(), &[]);
        note(5, e + EMBED_FIELDS, "Name".into(), &[]);
        note(5, e + EMBED_DESCRIPTION, "Desc".into(), &[]);
        note(5, e + EMBED_TITLE, "Title".into(), &[]);
        note(5, e + EMBED_AUTHOR, "Author".into(), &[]);
        note(5, e + EMBED_PROVIDER, "Provider".into(), &[]);
        note(5, AUTHOR_BLOCK, "Bot".into(), &[]);
        set_for_test(Some(11), p(5, AUTHOR_BLOCK, 0), p(5, e + EMBED_FOOTER + 2, 10));
        assert_eq!(selected_text().as_deref(), Some("Bot\nProvider\nAuthor\nTitle\nDesc\nName\nValue\nFooter\u{2022}08/12/2026"));
        set_for_test(Some(11), p(5, e + EMBED_AUTHOR, 2), p(5, e + EMBED_TITLE, 3));
        assert_eq!(selected_text().as_deref(), Some("thor\nTit"));
        assert_eq!(range_in(5, e + EMBED_AUTHOR, 0, 6), Some(2..6));
    }

    #[test]
    fn copies_headers_like_the_client() {
        begin_frame(Some(8), |_| false);
        note(1, AUTHOR_BLOCK, "./3ds".into(), &[]);
        note_header(1, None, &"23:07".into(), false);
        note(1, BODY_BASE, "Broooooo it’s very goood".into(), &[]);
        note(2, BODY_BASE, "<:on_firee:9>".into(), &[(0..13, "<:on_firee:9>".into())]);
        note_reply(3, Some("GLAD"));
        note(3, AUTHOR_BLOCK, "Clem".into(), &[]);
        note_header(3, Some("ROOT"), &"23:11".into(), false);
        note(3, BODY_BASE, "1:1 Discord".into(), &[]);
        set_for_test(Some(8), p(1, AUTHOR_BLOCK, 0), p(3, BODY_BASE, 3));
        assert_eq!(selected_text().as_deref(), Some("./3ds — 23:07\nBroooooo it’s very goood\n:on_firee:\n [GLAD], \nClem [ROOT],  — 23:11\n1:1"));
        set_for_test(Some(8), p(1, BODY_BASE, 9), p(3, AUTHOR_BLOCK, 4));
        assert_eq!(selected_text().as_deref(), Some("it’s very goood\n:on_firee:\n [GLAD], \nClem"));
    }

    #[test]
    fn copies_compact_headers_inline_and_image_alts() {
        begin_frame(Some(9), |_| false);
        note(1, AUTHOR_BLOCK, "Clem".into(), &[]);
        note_header(1, Some("ROOT"), &"23:11".into(), true);
        note(1, BODY_BASE, "hi".into(), &[]);
        note_image(1, 0, "Image".into());
        note(2, AUTHOR_BLOCK, "Yohan".into(), &[]);
        note_header(2, None, &"23:12".into(), true);
        note(2, BODY_BASE, "ok".into(), &[]);
        set_for_test(Some(9), p(1, COMPACT_TIME_BLOCK, 0), p(2, BODY_BASE, 2));
        assert_eq!(selected_text().as_deref(), Some("[23:11] Clem [ROOT], : hi\nImage\n[23:12] Yohan: ok"));
        set_for_test(Some(9), p(1, TAG_BLOCK, 2), p(1, BODY_BASE, 2));
        assert_eq!(selected_text().as_deref(), Some("ROOT], : hi"));
        assert!(spanned(1, TAG_BLOCK));
        assert!(!spanned(2, TAG_BLOCK));
    }

    #[test]
    fn html_flavour_escapes_and_breaks_lines() {
        assert_eq!(html_for("a <b>\n& c"), "<meta charset='utf-8'>a &lt;b&gt;<br>&amp; c");
    }

    #[test]
    fn copies_full_embed_parts_with_unspaced_footer_separator() {
        begin_frame(Some(10), |_| false);
        note(50, AUTHOR_BLOCK, "Bob".into(), &[]);
        note(50, BODY_BASE, "check this".into(), &[]);
        note(50, EMBED_BASE + EMBED_PROVIDER, "GitHub".into(), &[]);
        note(50, EMBED_BASE + EMBED_AUTHOR, "🎉 Octocat".into(), &[]);
        note(50, EMBED_BASE + EMBED_TITLE, "Release".into(), &[]);
        note(50, EMBED_BASE + EMBED_DESCRIPTION, "Details".into(), &[]);
        note(50, EMBED_BASE + EMBED_FOOTER, "v1.0".into(), &[]);
        note_inline(50, EMBED_BASE + EMBED_FOOTER + 1, "\u{2022}".into());
        note_inline(50, EMBED_BASE + EMBED_FOOTER + 2, "Today at 14:00".into());
        set_for_test(Some(10), p(50, AUTHOR_BLOCK, 0), p(50, EMBED_BASE + EMBED_FOOTER + 2, "Today at 14:00".len()));
        assert_eq!(
            selected_text().as_deref(),
            Some("Bob\ncheck this\nGitHub\n🎉 Octocat\nRelease\nDetails\nv1.0\u{2022}Today at 14:00")
        );
    }
}
