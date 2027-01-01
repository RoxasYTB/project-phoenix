use std::cell::RefCell;

use gpui::{App, Context, Entity, SharedString};
use phoenix_backend::types::{
    actions::ActionRequest,
    pickers::{Frecency, GifItem},
};
use phoenix_i18n::t;
use phoenix_model::Id;
use phoenix_text::emoji_table as emoji;
use phoenix_ui_kit::context_menu::{EMOJI_ICON, MenuItem};

use crate::{message_menu::MenuHost, panels::MenuItemTarget};

pub trait FavoritesHost: Sized + 'static {
    fn favorites(cx: &App) -> Option<&Frecency>;
    fn favorites_mut(cx: &mut App) -> Option<&mut Frecency>;
    fn set_favorite_expression(&mut self, req: ActionRequest, cx: &mut Context<Self>);
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReactionChoice {
    pub token: SharedString,
    pub emoji_id: Option<Id>,
    pub name: SharedString,
}

pub trait ReactionPickerHost: MenuHost {
    fn reaction_choices(&self, cx: &mut Context<Self>) -> Vec<ReactionChoice>;
}

thread_local! {
    static REMOVED_GIF: RefCell<Option<GifItem>> = const { RefCell::new(None) };
}

pub fn unicode_fav_key(glyph: &str) -> Option<SharedString> {
    let base: String = glyph.chars().filter(|c| !('\u{1F3FB}'..='\u{1F3FF}').contains(c)).collect();
    let ix = emoji::index_of(&base).or_else(|| emoji::index_of(base.trim_end_matches('\u{FE0F}')))?;
    Some(emoji::shortcode(ix).into())
}

pub fn apply(f: &mut Frecency, req: &ActionRequest, undo: bool, removed: &mut Option<GifItem>) {
    match req {
        ActionRequest::FavoriteEmoji { key, on } => {
            let key: SharedString = key.clone().into();
            f.favorite_emojis.retain(|k| *k != key);
            if *on != undo {
                f.favorite_emojis.push(key);
            }
        }
        ActionRequest::FavoriteSticker { id, on } => {
            f.favorite_stickers.retain(|k| k != id);
            if *on != undo {
                f.favorite_stickers.push(*id);
            }
        }
        ActionRequest::FavoriteSound { id, on } => {
            f.favorite_sounds.retain(|k| k != id);
            if *on != undo {
                f.favorite_sounds.push(*id);
            }
        }
        ActionRequest::FavoriteGif { url, add } => {
            let key = phoenix_api::rest::frecency::favorite_gif_key(url);
            let gone: Vec<GifItem> = f.favorite_gifs.iter().filter(|g| &*g.url == url.as_str() || &*g.url == key.as_str()).cloned().collect();
            f.favorite_gifs.retain(|g| &*g.url != url.as_str() && &*g.url != key.as_str());
            match (add, undo) {
                (Some(g), false) => {
                    let entry = phoenix_api::rest::frecency::favorite_gif_entry(g, 0);
                    let preview = phoenix_api::rest::frecency::favorite_gif_preview(&entry.src);
                    f.favorite_gifs.insert(0, GifItem { url: key.into(), preview: preview.into(), media: entry.src.into(), width: g.width, height: g.height });
                }
                (None, true) => {
                    if let Some(prev) = removed.take() {
                        f.favorite_gifs.insert(0, prev);
                    }
                }
                (None, false) => *removed = gone.into_iter().next(),
                (Some(_), true) => {}
            }
        }
        _ => {}
    }
}

pub fn apply_favorite<H: FavoritesHost>(req: &ActionRequest, undo: bool, cx: &mut App) {
    let Some(f) = H::favorites_mut(cx) else { return };
    REMOVED_GIF.with(|r| apply(f, req, undo, &mut r.borrow_mut()));
}

pub fn favorite_item<H: FavoritesHost + MenuHost>(e: &Entity<H>, t: &MenuItemTarget, cx: &App) -> Option<MenuItem> {
    let f = H::favorites(cx)?;
    let (on, label_on, label_off, req) = if t.sticker {
        let on = f.favorite_stickers.contains(&t.id);
        (on, "msg.sticker_unfavorite", "msg.sticker_favorite", ActionRequest::FavoriteSticker { id: t.id, on: !on })
    } else {
        let key: SharedString = t.fav.clone().or_else(|| (t.id != 0).then(|| t.id.to_string().into()))?;
        let on = f.favorite_emojis.contains(&key);
        (on, "msg.emoji_unfavorite", "msg.emoji_favorite", ActionRequest::FavoriteEmoji { key: key.to_string(), on: !on })
    };
    let ee = e.clone();
    let label = if on { t!(label_on) } else { t!(label_off) };
    let icon = phoenix_theme::icons::path(if on { "star-outline" } else { "star" });
    Some(MenuItem::action(label, Some(icon), move |_, _, cx| {
        let req = req.clone();
        ee.update(cx, |a, cx| {
            a.menu_close();
            a.set_favorite_expression(req, cx)
        })
    }))
}

pub fn reaction_items<H: ReactionPickerHost>(app: &H, ch: Id, id: Id, cx: &mut Context<H>) -> Vec<MenuItem> {
    let e = cx.entity();
    app.reaction_choices(cx)
        .into_iter()
        .take(12)
        .map(|c| {
            let label: SharedString = format!(":{}:", c.name).into();
            let icon: SharedString = format!("{EMOJI_ICON}{}", c.token).into();
            let ee = e.clone();
            let (token, eid) = (c.token, c.emoji_id);
            MenuItem::action(label, Some(icon), move |_, _, cx| {
                let token = token.clone();
                ee.update(cx, |a, cx| {
                    a.menu_close();
                    a.menu_react(ch, id, token, eid, cx)
                })
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skin_tones_and_variation_selector_are_stripped() {
        let plain = unicode_fav_key("👍").unwrap();
        assert_eq!(unicode_fav_key("👍🏽").as_ref(), Some(&plain));
        assert!(unicode_fav_key("not an emoji").is_none());
    }

    #[test]
    fn toggling_and_undoing_a_sticker_favorite() {
        let mut f = Frecency::default();
        let mut gone = None;
        let req = ActionRequest::FavoriteSticker { id: 7, on: true };
        apply(&mut f, &req, false, &mut gone);
        assert_eq!(f.favorite_stickers, vec![7]);
        apply(&mut f, &req, true, &mut gone);
        assert!(f.favorite_stickers.is_empty());
    }

    #[test]
    fn removed_gif_comes_back_on_undo() {
        let gif = GifItem { url: "https://x/a.gif".into(), preview: "p".into(), media: "m".into(), width: 1, height: 1 };
        let mut f = Frecency { favorite_gifs: vec![gif.clone()], ..Default::default() };
        let mut gone = None;
        let req = ActionRequest::FavoriteGif { url: "https://x/a.gif".into(), add: None };
        apply(&mut f, &req, false, &mut gone);
        assert!(f.favorite_gifs.is_empty());
        apply(&mut f, &req, true, &mut gone);
        assert_eq!(f.favorite_gifs, vec![gif]);
    }

    #[test]
    fn added_tenor_gif_uses_a_renderable_preview_and_rolls_back_on_undo() {
        let mut f = Frecency::default();
        let mut gone = None;
        let req = ActionRequest::FavoriteGif {
            url: "https://tenor.com/view/cat-1".into(),
            add: Some(phoenix_api::rest::frecency::NewFavoriteGif {
                url: "https://tenor.com/view/cat-1".into(),
                src: "https://media.tenor.com/abcdefAAAPo/cat.mp4".into(),
                gif_src: None,
                width: 498,
                height: 280,
                format: phoenix_api::rest::frecency::GIF_FORMAT_VIDEO,
            }),
        };
        apply(&mut f, &req, false, &mut gone);
        assert_eq!(f.favorite_gifs.len(), 1);
        assert_eq!(f.favorite_gifs[0].preview.as_ref(), "https://media.tenor.com/abcdefAAAAM/cat.gif");
        apply(&mut f, &req, true, &mut gone);
        assert!(f.favorite_gifs.is_empty());
    }
}
