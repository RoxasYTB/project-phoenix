use gpui::{AnyElement, App, Div, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div};
use phoenix_theme::{Palette, c, z};
use phoenix_ui_kit::modal::{self, Action};

pub struct MessageCardProps {
    pub avatar: AnyElement,
    pub name: AnyElement,
    pub time: SharedString,
    pub body: AnyElement,
}

#[derive(IntoElement)]
pub struct MessageCard {
    props: MessageCardProps,
}

impl MessageCard {
    pub fn new(props: MessageCardProps) -> Self {
        Self { props }
    }
}

impl RenderOnce for MessageCard {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        card(self.props)
    }
}

pub fn card(p: MessageCardProps) -> Div {
    div().p(z(12.)).rounded(z(4.)).bg(c(Palette::BG_SECONDARY)).flex().gap(z(12.)).child(p.avatar).child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(z(8.))
                    .child(p.name)
                    .child(div().text_size(z(12.)).text_color(c(Palette::TEXT_MUTED)).child(p.time)),
            )
            .child(div().text_size(z(16.)).line_height(z(22.)).text_color(c(Palette::TEXT_NORMAL)).child(p.body)),
    )
}

pub fn delete_message(card: Option<AnyElement>, on_confirm: Action, on_cancel: Action) -> AnyElement {
    let mut body: Vec<AnyElement> = vec![div().text_size(z(16.)).child(phoenix_i18n::t!("msg.delete_confirm")).into_any_element()];
    body.extend(card);
    modal::confirm(modal::Confirm {
        title: phoenix_i18n::t!("msg.delete"),
        body,
        confirm_label: phoenix_i18n::t!("common.delete"),
        danger: true,
        on_confirm,
        on_cancel,
    })
}

pub fn suppress_embeds(on_confirm: Action, on_cancel: Action) -> AnyElement {
    modal::confirm(modal::Confirm {
        title: phoenix_i18n::t!("msg.suppress_title"),
        body: vec![
            div().text_size(z(16.)).child(phoenix_i18n::t!("msg.suppress_body")).into_any_element(),
            div().text_size(z(16.)).text_color(c(Palette::TEXT_MUTED)).child(phoenix_i18n::t!("msg.suppress_hint")).into_any_element(),
        ],
        confirm_label: phoenix_i18n::t!("msg.suppress_confirm"),
        danger: true,
        on_confirm,
        on_cancel,
    })
}

pub fn pin_message(unpin: bool, guild_channel: Option<SharedString>, card: AnyElement, on_confirm: Action, on_cancel: Action) -> AnyElement {
    let subtitle = if unpin {
        phoenix_i18n::t!("msg.unpin_confirm")
    } else if let Some(channel) = guild_channel {
        phoenix_i18n::t!("msg.pin_confirm_channel", channel = channel)
    } else {
        phoenix_i18n::t!("msg.pin_confirm")
    };
    let mut body: Vec<AnyElement> = vec![div().text_size(z(16.)).child(subtitle).into_any_element(), card];
    if unpin {
        body.push(
            div()
                .text_size(z(14.))
                .child(phoenix_i18n::t!("msg.unpin_hint_lead"))
                .child(div().font_weight(FontWeight::BOLD).child(phoenix_i18n::t!("msg.unpin_hint_action")))
                .child(phoenix_i18n::t!("msg.unpin_hint_tail"))
                .flex()
                .flex_wrap()
                .into_any_element(),
        );
    }
    modal::confirm(modal::Confirm {
        title: if unpin { phoenix_i18n::t!("msg.unpin") } else { phoenix_i18n::t!("msg.pin_title") },
        body,
        confirm_label: if unpin { phoenix_i18n::t!("msg.unpin_confirm_button") } else { phoenix_i18n::t!("msg.pin_confirm_button") },
        danger: unpin,
        on_confirm,
        on_cancel,
    })
}
