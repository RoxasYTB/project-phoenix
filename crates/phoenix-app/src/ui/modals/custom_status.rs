use chrono::Local;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*};

pub use phoenix_modals_ui::custom_status::*;

use crate::{
    actions::{open_modal, with_modal},
    app::PhoenixApp,
    theme::{c, generated::idx, tok, z},
    ui::{
        modals::Modal,
        profile::{avatar_block, banner, info, name_block},
    },
};

pub fn pick_emoji(e: StatusEmoji) {
    set(|s| s.emoji = Some(e));
}

fn tk(i: usize) -> gpui::Hsla {
    c(tok(i))
}

fn set(f: impl FnOnce(&mut CustomStatus)) {
    with_modal(|m| {
        if let Some(Modal::CustomStatus(s)) = m {
            f(s);
        }
    });
}

impl CustomStatusHost for PhoenixApp {
    fn with_custom_status(&mut self, f: &mut dyn FnMut(&mut CustomStatus)) {
        set(f);
    }

    fn custom_status_preview(&self, text: &str, emoji: Option<&StatusEmoji>) -> AnyElement {
        preview(self, text, emoji)
    }

    fn open_status_emoji_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::ui::pickers::open_emoji_picker(self, crate::ui::pickers::EmojiTarget::Status, window, cx);
    }

    fn status_anchor_probe() -> AnyElement {
        crate::ui::pickers::status_anchor_probe().into_any_element()
    }

    fn save_custom_status(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::save_custom_status(self, cx);
    }
}

fn preview(app: &PhoenixApp, text: &str, emoji: Option<&StatusEmoji>) -> AnyElement {
    let i = info(app, app.me.id, None);
    let theme = i.prof.and_then(|p| p.theme);
    phoenix_theme::profile_theme::scoped(theme, || {
        let surface = tok(idx::BACKGROUND_SURFACE_HIGH);
        let ring = theme.map_or(surface, |(p, _)| {
            let ch = |sh: u32| (((p >> sh) & 0xFF) as f32 * 0.4).round() as u32;
            (ch(16) << 16) | (ch(8) << 8) | ch(0)
        });
        let content = match (emoji, text.is_empty()) {
            (None, true) => div().text_color(tk(idx::TEXT_MUTED)).child(phoenix_i18n::t!("cstatus.placeholder")).into_any_element(),
            (None, false) => phoenix_chat_ui::rich_text_view::status_wrapped(text.to_owned().into(), false),
            (Some(e), _) => phoenix_chat_ui::rich_text_view::status_wrapped(if text.is_empty() { e.token() } else { format!("{} {text}", e.token()) }.into(), false),
        };
        let bubble = div().absolute().left(z(105.)).top(z(98.)).child(phoenix_profile_ui::toolbar::preview_bubble(content, theme.is_some()));
        let inner = div()
            .relative()
            .flex()
            .flex_col()
            .gap(z(8.))
            .pb(z(4.))
            .rounded(z(if theme.is_some() { 6. } else { 8. }))
            .overflow_hidden()
            .when_some(theme, |d, t| d.bg(phoenix_theme::profile_theme::overlay(t)))
            .child(
                div()
                    .relative()
                    .h(z(151.))
                    .child(banner::<PhoenixApp>(&i, 105., 6.))
                    .child(div().absolute().left(z(16.)).top(z(61.)).child(avatar_block::<PhoenixApp>(&i, 80., 6., ring)))
                    .child(bubble),
            )
            .child(div().pt(z(8.)).px(z(16.)).pb(z(16.)).child(name_block::<PhoenixApp>(&i, false, None)));
        div()
            .relative()
            .w(z(300.))
            .rounded(z(8.))
            .overflow_hidden()
            .when(theme.is_none(), |d| d.bg(tk(idx::BACKGROUND_SURFACE_HIGH)).border_1().border_color(tk(idx::BORDER_SUBTLE)))
            .when_some(theme, |d, t| d.p(z(2.)).children(phoenix_profile_ui::parts::theme_backdrop(t, 0.)))
            .child(inner)
            .into_any_element()
    })
}


impl PhoenixApp {
    pub fn open_custom_status(&mut self, cx: &mut Context<Self>) {
        let initial = self.people.custom_status.as_ref().map(|s| s.to_string()).unwrap_or_default();
        let emoji = self
            .people
            .activities
            .get(&self.me.id)
            .and_then(|a| a.iter().find(|x| x.kind == crate::presence::ActivityKind::Custom))
            .and_then(|a| a.emoji.as_deref())
            .and_then(StatusEmoji::from_token);
        self.people.close_overlays();
        let clear_after = default_clear_after(self.prefs.synced.proto.get(EXPIRES_KEY).copied(), Local::now());
        open_modal(Modal::CustomStatus(CustomStatus { input: None, initial, clear_after, select_open: false, emoji }), None);
        cx.notify();
    }

    pub(crate) fn save_custom_status(&mut self, cx: &mut Context<Self>) {
        let mut out = None;
        set(|s| {
            let text = s.input.as_ref().map(|i| i.read(cx).value().to_string()).unwrap_or_default();
            out = Some(draft(&text, s.emoji.clone(), s.clear_after, chrono::Utc::now().timestamp_millis().max(0) as u64));
        });
        let Some(d) = out else { return };
        crate::actions::close_modal();
        self.people.custom_status = d.as_ref().map(|d| d.text.clone()).filter(|t| !t.is_empty()).map(Into::into);
        match &d {
            Some(d) => {
                self.prefs.synced.proto.insert(EXPIRES_KEY, d.expires_at_ms);
            }
            None => {
                self.prefs.synced.proto.remove(EXPIRES_KEY);
            }
        }
        cx.background_spawn(self.backend.save_custom_status(self.presence, d)).detach();
        cx.notify();
    }
}
