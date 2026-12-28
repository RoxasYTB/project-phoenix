use gpui::{App, ClipboardItem, Context, Entity, SharedString, Window};
use phoenix_host::AppHost;
use phoenix_theme::icons;
use phoenix_ui_kit::context_menu::MenuItem;

use crate::links::{contact_of, link_keys};

pub fn act<H: AppHost>(
    e: &Entity<H>,
    label: SharedString,
    f: impl Fn(&mut H, &mut Window, &mut Context<H>) + 'static,
) -> MenuItem {
    let e = e.clone();
    MenuItem::action(label, None, move |_, w, cx: &mut App| {
        e.update(cx, |a, cx| f(a, w, cx))
    })
}

pub fn copy(label: SharedString, text: String) -> MenuItem {
    MenuItem::action(label, None, move |_, _, cx: &mut App| {
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
    })
}

pub fn copy_toast<H: AppHost>(
    e: &Entity<H>,
    label: SharedString,
    icon: Option<SharedString>,
    text: String,
) -> MenuItem {
    let e = e.clone();
    MenuItem::action(label, icon, move |_, _, cx: &mut App| {
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        e.update(cx, |a, cx| {
            a.toast(phoenix_i18n::t!("viewer.link_copied"), cx)
        });
    })
}

pub fn open_url(label: SharedString, icon: Option<SharedString>, url: String) -> MenuItem {
    MenuItem::action(label, icon, move |_, _, cx: &mut App| cx.open_url(&url))
}

pub fn native_link_items<H: AppHost>(e: &Entity<H>, url: SharedString) -> Vec<MenuItem> {
    let (copy_key, open_key) = link_keys(&url);
    let mut items = vec![copy_toast(
        e,
        phoenix_i18n::t!(copy_key),
        Some(icons::path("chat/link")),
        url.to_string(),
    )];
    if let Some((scheme, addr)) = contact_of(&url) {
        let key = if scheme == "mailto" {
            "msg.copy_email"
        } else {
            "msg.copy_phone"
        };
        items.push(copy_toast(e, phoenix_i18n::t!(key), None, addr.to_owned()));
        if scheme == "tel" {
            items.push(open_url(
                phoenix_i18n::t!("msg.send_sms"),
                None,
                format!("sms:{}", &url[4..]),
            ));
        }
    }
    items.push(
        open_url(phoenix_i18n::t!(open_key), Some(icons::path("menu/browser")), url.to_string())
            .with_trailing("menu/open-link"),
    );
    items
}

pub fn grouped(groups: Vec<Vec<MenuItem>>) -> Vec<MenuItem> {
    let mut items = Vec::new();
    for g in groups.into_iter().filter(|g| !g.is_empty()) {
        if !items.is_empty() {
            items.push(MenuItem::Separator);
        }
        items.extend(g);
    }
    items
}
