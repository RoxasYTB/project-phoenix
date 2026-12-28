use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use parking_lot::RwLock;

use phoenix_backend::backend::Backend as _;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls;

use crate::host::SettingsHost;
use crate::nested::NestedHost;
pub use phoenix_backend::types::connections::{LinkedAccount, parse};
pub use crate::platforms::{authorize_path, own_flow, platform_kind};

static LIST: RwLock<Option<Vec<LinkedAccount>>> = RwLock::new(None);

pub fn get() -> Option<Vec<LinkedAccount>> {
    LIST.read().clone()
}

pub fn set(v: Vec<LinkedAccount>) {
    phoenix_backend::types::account::set_connections(v.len());
    *LIST.write() = Some(v);
}

pub fn fetch<H: SettingsHost>(app: &H, cx: &mut Context<H>) {
    if LIST.read().is_some() {
        return;
    }
    let fut = app.backend().user_connections();
    phoenix_host::for_account(app, fut, cx, |_, res, cx| {
        if let Ok(Some(v)) = res {
            set(v);
            cx.notify();
        }
    });
}

pub(crate) fn drop_account_data() {
    *LIST.write() = None;
}

pub fn connect<H: NestedHost>(app: &mut H, kind: &str, cx: &mut Context<H>) {
    let Some(path) = authorize_path(kind) else {
        app.nested_toast(phoenix_i18n::t!("sp.cn.own_flow"), cx);
        return;
    };
    let fut = app.backend().connection_authorize(path);
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |a, cx| match res {
            Ok(Some(url)) => cx.open_url(&url),
            _ => a.nested_toast(phoenix_i18n::t!("sp.cn.connect_error"), cx),
        });
    })
    .detach();
}

pub use crate::platforms::{has_metadata, platform_label, shows_activity, syncs_friends};

fn option_row(id: (&'static str, usize), label: SharedString, on: bool, dim: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(z(12.))
        .cursor(gpui::CursorStyle::OperationNotAllowed)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(label),
        )
        .child(controls::switch((id.0, id.1 + 1000), on))
        .when(dim, |d| d.opacity(0.5))
}

fn card(acc: &LinkedAccount, ix: usize) -> gpui::Stateful<gpui::Div> {
    let label = platform_label(&acc.kind);
    let icon: AnyElement = match crate::art::connection_icon(&acc.kind) {
        Some((url, app_icon)) => gpui::img(SharedString::from(url))
            .flex_none()
            .size(z(32.))
            .when(app_icon, |i| i.rounded(z(32.)))
            .object_fit(gpui::ObjectFit::Contain)
            .into_any_element(),
        None => gpui::svg().path(phoenix_theme::icons::path("chat/link")).flex_none().size(z(32.)).text_color(c(tok(idx::ICON_DEFAULT))).into_any_element(),
    };
    let header = div()
        .flex()
        .items_center()
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .ml(z(16.))
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(tok(idx::TEXT_STRONG)))
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(acc.name.clone()),
                )
                .child(div().ml(z(16.)).text_size(z(12.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(label)),
        )
        .child(
            div()
                .mx(z(8.))
                .flex_none()
                .cursor(gpui::CursorStyle::OperationNotAllowed)
                .child(gpui::svg().path(phoenix_theme::icons::path("close-small")).size(z(16.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))),
        );
    let visible = acc.visibility == 1;
    let mut options = div().flex().flex_col().gap(z(20.)).child(option_row(("conn-vis", ix * 4), phoenix_i18n::t!("sp.cn.show_profile"), visible, false));
    if has_metadata(&acc.kind) {
        options = options.child(option_row(("conn-meta", ix * 4), phoenix_i18n::t!("sp.cn.show_details"), acc.metadata_visibility == 1, !visible));
    }
    if shows_activity(&acc.kind) {
        options = options.child(option_row(("conn-act", ix * 4), phoenix_i18n::t!("sp.cn.show_status", platform = label), acc.show_activity, false));
    }
    if syncs_friends(&acc.kind) {
        options = options.child(option_row(("conn-sync", ix * 4), phoenix_i18n::t!("sp.cn.friend_sync"), acc.friend_sync, false));
    }
    div()
        .id(("conn-card", ix))
        .w_full()
        .p(z(16.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
        .flex()
        .flex_col()
        .gap(z(20.))
        .child(header)
        .child(options)
}

pub fn render<H: SettingsHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let list = linked_list(app, cx);
    let has_xbox = get().unwrap_or_default().iter().any(|a| a.kind == "xbox");
    match crate::rewards::render(has_xbox, cx) {
        Some(card) => div().flex().flex_col().child(card).child(list).into_any_element(),
        None => list,
    }
}

fn linked_list<H: SettingsHost>(_: &H, _: &mut Context<H>) -> AnyElement {
    let list = get().unwrap_or_default();
    if list.is_empty() && phoenix_backend::types::account::connections().unwrap_or(0) > 0 {
        return div().into_any_element();
    }
    if !list.is_empty() {
        let key = if list.len() == 1 { "sp.cn.count_one" } else { "sp.cn.count_other" };
        return div()
            .flex()
            .flex_col()
            .gap(z(24.))
            .child(
                div()
                    .text_size(z(16.))
                    .line_height(z(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(tok(idx::TEXT_STRONG)))
                    .child(phoenix_i18n::t!(key, count = list.len())),
            )
            .children(list.iter().enumerate().map(|(ix, acc)| card(acc, ix)))
            .into_any_element();
    }
    div()
        .min_h(z(200.))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(z(440.))
                .flex()
                .flex_col()
                .gap(z(8.))
                .text_center()
                .text_color(c(tok(idx::TEXT_MUTED)))
                .child(div().text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::SEMIBOLD).child(phoenix_i18n::t!("sp.cn.empty")))
                .child(div().text_size(z(16.)).line_height(z(20.)).child(phoenix_i18n::t!("sp.cn.empty_d"))),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;

    #[test]
    fn parses_linked_accounts() {
        let v = json!([
            {
                "id": "12345",
                "type": "github",
                "name": "octocat",
                "verified": true,
                "visibility": 1,
                "show_activity": true,
                "friend_sync": false,
                "metadata_visibility": 1
            },
            {
                "id": "67890",
                "type": "spotify",
                "name": "dj",
                "verified": false,
                "visibility": 0,
                "show_activity": false,
                "friend_sync": true,
                "metadata_visibility": 0
            }
        ]);
        let list = parse(&v);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].kind, "github");
        assert_eq!(list[0].name, "octocat");
        assert!(list[0].verified);
        assert_eq!(list[0].visibility, 1);
        assert!(list[0].show_activity);
        assert!(!list[0].friend_sync);
        assert_eq!(list[1].kind, "spotify");
        assert!(!list[1].verified);
        assert!(list[1].friend_sync);
        assert_eq!(platform_label(&list[0].kind), "GitHub");
        assert_eq!(platform_label(&list[1].kind), "Spotify");
        assert!(shows_activity("spotify") && !shows_activity("github"));
        assert!(syncs_friends("facebook") && !syncs_friends("spotify"));
        assert!(has_metadata("steam") && !has_metadata("spotify"));
    }
}
