use gpui::{AnyElement, App, Entity, ParentElement, Styled, div};

use crate::app::PhoenixApp;
use crate::model::{Embed, Message};

pub fn system(app: &PhoenixApp, entity: &Entity<PhoenixApp>, m: &Message) -> Option<AnyElement> {
    if !super::system::is_system(m.kind) {
        return None;
    }
    let mut r = app.render_msg(m, None);
    r.day_divider = None;
    r.group_start = false;
    super::system::render(app, entity, m, &r)
}

pub fn shows_embed(app: &PhoenixApp, e: &Embed) -> bool {
    let sy = &app.prefs.synced;
    embed_visible(sy.flag("embeds"), sy.flag("media-links"), e)
}

fn embed_visible(embeds: bool, media_links: bool, e: &Embed) -> bool {
    embeds && (!matches!(e.kind.as_deref(), Some("image" | "gifv" | "video")) || media_links)
}

pub fn hides_text(app: &PhoenixApp, m: &Message) -> bool {
    m.content.is_empty() || (m.embeds.iter().all(|e| shows_embed(app, e)) && crate::model::hides_simple_embed_content(&m.content, &m.embeds))
}

pub fn media(app: &PhoenixApp, entity: &Entity<PhoenixApp>, m: &Message, cx: &App) -> Vec<AnyElement> {
    m.attachments
        .iter()
        .map(|a| super::attachment(a, cx))
        .chain(m.embeds.iter().filter(|e| shows_embed(app, e)).map(|e| super::embed(app, entity, e, cx)))
        .chain(super::invite_embed::render(app, entity, m.author, &m.content, cx))
        .collect()
}

pub fn body(app: &PhoenixApp, entity: &Entity<PhoenixApp>, m: &Message, text: Option<AnyElement>, cx: &App) -> Vec<AnyElement> {
    let media = media(app, entity, m, cx);
    let first = media.is_empty() && m.forward.is_none();
    let inner: Vec<AnyElement> = text.into_iter().chain(media).collect();
    let head: Vec<AnyElement> = match &m.forward {
        Some(f) => vec![super::forward::wrap(app, f, div().flex().flex_col().min_w_0().children(inner))],
        None => inner,
    };
    head.into_iter()
        .chain(crate::ui::components::render_static(app, entity, m, first, cx))
        .chain(crate::ui::components::render_poll(app, entity, m))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MessageKind;

    #[test]
    fn special_messages_take_the_chat_renderer() {
        for kind in [MessageKind::OtherSystem, MessageKind::Pin, MessageKind::Join, MessageKind::Boost(1), MessageKind::ThreadCreated, MessageKind::Call] {
            assert!(super::super::system::is_system(kind), "{kind:?}");
        }
        assert!(!super::super::system::is_system(MessageKind::Default));
        assert!(!super::super::system::is_system(MessageKind::Reply));
    }

    #[test]
    fn media_embeds_follow_link_preview_settings() {
        let gif = Embed { kind: Some("gifv".into()), ..Default::default() };
        let rich = Embed { kind: Some("rich".into()), ..Default::default() };
        assert!(embed_visible(true, true, &gif));
        assert!(!embed_visible(true, false, &gif));
        assert!(embed_visible(true, false, &rich));
        assert!(!embed_visible(false, true, &rich));
    }
}
