use gpui::{App, Entity, Window};

pub use phoenix_chat_ui::mention::*;

use crate::{app::PhoenixApp, markdown::Mention, model::Id};

pub fn link_tip(entity: &Entity<PhoenixApp>, label: &str, url: &str, cx: &App) -> gpui::SharedString {
    link_title(label, url, crate::ui::modals::leave_link::dm_with_stranger(entity.read(cx)))
}

pub fn click(entity: &Entity<PhoenixApp>, m: &Mention, window: &mut Window, cx: &mut App) {
    match *m {
        Mention::User(u) => {
            let at = window.mouse_position();
            entity.update(cx, |a, cx| {
                let g = a.sel.guild;
                a.open_profile(Id(u), g, at, window, cx);
            });
        }
        Mention::Channel(ch) => entity.update(cx, |a, cx| {
            if a.channels.contains_key(&Id(ch)) {
                a.open_channel_chat(Id(ch), cx);
            }
        }),
        Mention::Link(ref l) => {
            let (guild, channel, message) = (l.guild.map(Id), Id(l.channel), l.message.map(Id));
            entity.update(cx, |a, cx| crate::deeplink::open_channel_link(a, guild, channel, message, cx));
            window.refresh();
        }
        Mention::Role(_) | Mention::Everyone | Mention::Here | Mention::Game(_) | Mention::Command(_) => {}
    }
}
