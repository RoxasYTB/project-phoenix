use gpui::{AnyElement, Div, Hsla, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use phoenix_model::{ImageRef, Presence, User};
use phoenix_theme::{DEFAULT_AVATAR, Palette, c};

use crate::tag::Tag as _;
use crate::{blob_mask, deco, status_svg};

pub fn avatar(user: Option<&User>, size: f32) -> AnyElement {
    avatar_ref(user.map(|u| u.avatar.clone()).unwrap_or(ImageRef::Default(0)), size)
}

pub fn avatar_cdn(user: Option<&User>, size: f32, cdn: u32) -> AnyElement {
    match user.map(|u| &u.avatar) {
        Some(ImageRef::Url(url)) => phoenix_media::avatar_image(phoenix_media::with_cdn_size(url, cdn), size),
        _ => avatar(user, size),
    }
}

pub fn avatar_hover(user: Option<&User>, size: f32, play: bool) -> AnyElement {
    match user.map(|u| &u.avatar) {
        Some(ImageRef::Url(url)) if play && phoenix_media::emoji::window_focused() && phoenix_media::is_animated(url) => {
            gpui::img(url.clone()).id(phoenix_media::anim_id(url)).size(px(size)).rounded_full().flex_none().into_any_element()
        }
        _ => avatar(user, size),
    }
}

pub fn avatar_ref(img_ref: ImageRef, size: f32) -> AnyElement {
    match img_ref {
        ImageRef::Url(url) => phoenix_media::avatar_image(url, size),
        ImageRef::Default(ix) => div()
            .size(px(size))
            .flex_none()
            .rounded_full()
            .bg(c(DEFAULT_AVATAR[ix as usize % DEFAULT_AVATAR.len()]))
            .child(phoenix_media::avatar_image(default_avatar_url(ix), size))
            .into_any_element(),
    }
}

const DEFAULT_AVATAR_URLS: [&str; 6] = [
    "https://cdn.discordapp.com/embed/avatars/0.png",
    "https://cdn.discordapp.com/embed/avatars/1.png",
    "https://cdn.discordapp.com/embed/avatars/2.png",
    "https://cdn.discordapp.com/embed/avatars/3.png",
    "https://cdn.discordapp.com/embed/avatars/4.png",
    "https://cdn.discordapp.com/embed/avatars/5.png",
];

fn default_avatar_url(ix: u8) -> SharedString {
    match DEFAULT_AVATAR_URLS.get(ix as usize) {
        Some(url) => SharedString::new_static(url),
        None => format!("https://cdn.discordapp.com/embed/avatars/{ix}.png").into(),
    }
}

pub fn avatar_with_status(user: Option<&User>, size: f32, p: Presence, ring: Hsla) -> Div {
    avatar_with_status_overlay(user, size, p, ring, |d| d)
}

pub fn avatar_with_status_overlay(user: Option<&User>, size: f32, p: Presence, ring: Hsla, overlay: impl FnOnce(Div) -> Div) -> Div {
    avatar_with_status_deco(user, size, p, ring, overlay, None)
}

pub fn avatar_with_status_deco(
    user: Option<&User>,
    size: f32,
    p: Presence,
    ring: Hsla,
    overlay: impl FnOnce(Div) -> Div,
    deco: Option<SharedString>,
) -> Div {
    avatar_with_status_deco_hover(user, size, p, ring, overlay, deco, false)
}

pub fn avatar_with_status_deco_hover(
    user: Option<&User>,
    size: f32,
    p: Presence,
    ring: Hsla,
    _overlay: impl FnOnce(Div) -> Div,
    deco: Option<SharedString>,
    play: bool,
) -> Div {
    avatar_with_status_speaking(user, size, p, ring, deco, play, None)
}

#[allow(clippy::too_many_arguments)]
pub fn avatar_with_status_speaking(
    user: Option<&User>,
    size: f32,
    p: Presence,
    ring: Hsla,
    deco: Option<SharedString>,
    play: bool,
    speaking: Option<AnyElement>,
) -> Div {
    avatar_with_status_tagged(user, size, p, ring, deco, play, speaking, None)
}

#[allow(clippy::too_many_arguments)]
pub fn avatar_with_status_tagged(
    user: Option<&User>,
    size: f32,
    p: Presence,
    ring: Hsla,
    deco: Option<SharedString>,
    play: bool,
    speaking: Option<AnyElement>,
    ids: Option<(String, String)>,
) -> Div {
    let (cx, _, s) = status_svg::geometry(size);
    let (nid, dot) = match ids {
        Some((a, d)) => (Some(a), Some(d)),
        None => {
            let nid = crate::tag::id_for(|| format!("avatar-{}", user.map_or(0, |u| u.id.0)));
            let dot = nid.as_ref().map(|n| format!("{n}-status"));
            (nid, dot)
        }
    };
    let deco_id = deco.as_ref().and(nid.as_ref()).map(|n| format!("deco-{n}"));
    if user.is_some_and(User::is_system) {
        return div()
            .relative()
            .flex_none()
            .size(px(size))
            .node_opt("avatar", nid)
            .child(avatar_hover(user, size, play))
            .children(speaking)
            .when_some(deco, |d, src| d.child(deco::layer(src, size)))
            .when_some(deco_id, |d, id| d.child(deco::marker(size, id)));
    }
    div()
        .relative()
        .flex_none()
        .size(px(size))
        .node_opt("avatar", nid)
        .child(blob_mask::cut(
            div()
                .relative()
                .size(px(size))
                .child(avatar_hover(user, size, play))
                .children(speaking)
                .when_some(deco, |d, src| d.child(deco::layer(src, size)))
                .when_some(deco_id, |d, id| d.child(deco::marker(size, id))),
            [blob_mask::status_hole(size)],
        ))
        .child(div().absolute().left(px(cx - s / 2.)).top(px(cx - s / 2.)).node_opt("badge", dot).child(status_dot(p, s, ring)))
}

pub struct TypingGeometry {
    pub hole: blob_mask::Hole,
    pub pill: (f32, f32, f32, f32),
    pub dots: (f32, f32, f32),
}

pub fn status_dot(p: Presence, size: f32, _ring: Hsla) -> gpui::Svg {
    gpui::svg().path(status_svg::path(p, false)).size(px(size)).flex_none().text_color(presence_color(p))
}

pub fn presence_color(p: Presence) -> Hsla {
    c(match p {
        Presence::Online => Palette::GREEN,
        Presence::Idle => Palette::YELLOW,
        Presence::Dnd => Palette::RED,
        Presence::Offline => Palette::GREY,
    })
}
