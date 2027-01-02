use std::collections::{HashMap, HashSet};

use gpui::{AnyElement, App, Bounds, Pixels, SharedString, Styled, img, prelude::*, px};
use phoenix_model::{Id, SoundboardSound};

use crate::state::{Kind, Pickers, Row, Section, SoundboardState};

pub const W: f32 = 531.;

pub const H: f32 = 520.;

pub const RAIL_W: f32 = 48.;

pub const HEADER_H: f32 = 64.;

pub const BUTTON_W: f32 = 148.;

pub const BUTTON_H: f32 = 40.;

pub const PER_ROW: usize = 3;

pub const GAP_ABOVE_BUTTON: f32 = 16.;

pub fn is_new_sound(s: &SoundboardSound, seen: u64, me: Id) -> bool {
    s.available && s.user != Some(me) && s.id.0 > seen
}

pub fn is_open(cx: &App) -> bool {
    cx.try_global::<Pickers>().is_some_and(|p| p.soundboard.open)
}

pub fn close(cx: &mut App) {
    let st = &mut cx.global_mut::<Pickers>().soundboard;
    st.open = false;
    st.input = None;
    st.sub = None;
}

pub fn upsert_sound(list: &mut Vec<SoundboardSound>, sound: SoundboardSound) {
    match list.iter_mut().find(|s| s.id == sound.id) {
        Some(s) => *s = sound,
        None => list.push(sound),
    }
}

pub struct Inputs<'a> {
    pub guild_sounds: &'a HashMap<Id, Vec<SoundboardSound>>,
    pub defaults: &'a [SoundboardSound],
    pub top: &'a [Id],
    pub favorites: &'a [u64],
    pub played: &'a [u64],
    pub query: &'a str,
}

pub fn build_rows(sections: &[Section], collapsed: &HashSet<String>) -> Vec<Row> {
    let mut rows = Vec::new();
    for (i, s) in sections.iter().enumerate() {
        if !matches!(s.kind, Kind::Search) {
            rows.push(Row::Header(i));
        }
        if collapsed.contains(&s.key) {
            continue;
        }
        let mut start = 0;
        while start < s.sounds.len() {
            rows.push(Row::Sounds { section: i, start });
            start += PER_ROW;
        }
    }
    rows
}

pub fn active_section(st: &SoundboardState) -> usize {
    let top = st.list.logical_scroll_top().item_ix;
    match st.rows.get(top) {
        Some(Row::Header(s)) | Some(Row::Sounds { section: s, .. }) => *s,
        None => 0,
    }
}

pub fn named(name: &str, size: f32, color: gpui::Hsla) -> AnyElement {
    gpui::svg().path(phoenix_theme::icons::path(name)).size(px(size)).flex_none().text_color(color).into_any_element()
}

pub fn emoji_of(s: &SoundboardSound) -> Option<AnyElement> {
    if let Some(id) = s.emoji_id {
        return Some(img(SharedString::from(format!("https://cdn.discordapp.com/emojis/{}.webp?size=40", id.0))).size(px(20.)).flex_none().into_any_element());
    }
    s.emoji_name.as_ref().filter(|n| !n.is_empty()).map(|n| phoenix_media::emoji::emoji_element(n, 20.))
}

pub fn geometry(vw: f32, vh: f32, anchor: Option<Bounds<Pixels>>) -> (f32, f32, f32) {
    match anchor {
        Some(b) => {
            let cx = f32::from(b.origin.x) + f32::from(b.size.width) / 2.;
            let bottom = f32::from(b.origin.y) - GAP_ABOVE_BUTTON;
            let h = H.min(bottom - 8.).max(200.);
            let left = (cx - W / 2.).clamp(8., (vw - W - 8.).max(8.));
            (left, bottom - h, h)
        }
        None => {
            let h = H.min(vh - 84.).max(200.);
            (80., (vh - 68. - h).max(8.), h)
        }
    }
}
