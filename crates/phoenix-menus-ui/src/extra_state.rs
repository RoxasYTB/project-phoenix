use std::{cell::RefCell, rc::Rc};

use gpui::{AnyElement, App, ClipboardEntry, ClipboardItem, Context, Image, Pixels, Point, SharedString, Window};
use phoenix_backend::{guard::GuardedWrite, types::home::RelAction};
use phoenix_i18n::t;
use phoenix_modals_ui::{
    form::{Field, Form, FormHost},
    host::ModalsHost,
};
use phoenix_model::Id;
use phoenix_shop_ui::quests::Quest;
use phoenix_ui_kit::context_menu::{self, MenuItem};

use crate::extra_view::Area;

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Textarea,
    FriendRow(Id),
    ProfileOverflow { user: Id, guild: Option<Id> },
    ShopLook(Id),
    FriendActions(Id),
    EditProfile(Id),
    AvatarEdit,
    BannerEdit,
    Viewer,
    SettingsMore,
    DmMore,
    Image(SharedString),
    WishlistAdd,
    WishlistMore(Option<String>),
    AnnouncementSend { channel: Id, can_thread: bool },
    ModViewRoles { user: Id, guild: Id },
    QuestMore(Box<Quest>),
    QuestBarMore(Box<Quest>),
    SecurityKey { id: String, name: SharedString, last: bool },
    BoostBar(Id),
    Role { guild: Id, role: u64 },
    ChannelMention(Id),
    AttachmentLink { url: SharedString, name: SharedString },
    PipSwitch { channel: Id, shown: Id },
    Sound { id: Id, guild: Option<Id> },
    SoundboardVolume(Option<Id>),
    RoleMention { guild: Id, role: u64 },
    ProfileRole(Id),
    SearchResult { channel: Id, msg: Id, author: Id, pinned: bool, kind: u8, link: Option<SharedString> },
    MemberActivity,
    FeedCard { user: Id, app: Option<Id> },
}

thread_local! {
    static OPEN: RefCell<Option<(Target, Point<Pixels>)>> = const { RefCell::new(None) };
}

pub fn open(target: Target, pos: Point<Pixels>, window: &mut Window) {
    crate::extra_view::set_textarea(None);
    OPEN.with(|o| *o.borrow_mut() = Some((target, pos)));
    window.refresh();
}

pub fn open_textarea(area: &Area, window: &mut Window) {
    open(Target::Textarea, window.mouse_position(), window);
    crate::extra_view::set_textarea(Some(area));
}

pub fn opened() -> Option<Target> {
    OPEN.with(|o| o.borrow().as_ref().map(|(t, _)| t.clone()))
}

pub fn current() -> Option<(Target, Point<Pixels>)> {
    OPEN.with(|o| o.borrow().clone())
}

pub fn close() {
    OPEN.with(|o| *o.borrow_mut() = None);
}

pub fn place(target: &Target, pos: Point<Pixels>, items: Vec<MenuItem>) -> Option<AnyElement> {
    if items.is_empty() {
        return None;
    }
    let dismiss: context_menu::Dismiss = Rc::new(|w, _| {
        close();
        w.refresh();
    });
    let corner = match target {
        Target::DmMore | Target::Role { .. } => gpui::Anchor::TopLeft,
        Target::WishlistAdd | Target::WishlistMore(_) | Target::SecurityKey { .. } | Target::MemberActivity => gpui::Anchor::TopRight,
        Target::AnnouncementSend { .. } => gpui::Anchor::BottomRight,
        Target::SettingsMore => gpui::Anchor::BottomCenter,
        _ => return Some(context_menu::render(pos, items, dismiss)),
    };
    Some(match target {
        Target::Role { .. } => context_menu::render_anchored_at(pos, corner, items, dismiss, 24),
        _ => context_menu::render_anchored(pos, corner, items, dismiss),
    })
}

pub fn confirm_relationship<H: FormHost + phoenix_host::SharedHost>(app: &H, user: Id, block: bool, cx: &mut Context<H>) {
    let name = app.cached_user(user).map(|u| u.display_name.to_string()).unwrap_or_default();
    let (title, body, submit, action) = if block {
        (t!("block.title", name = name.clone()), t!("block.body", name = name), t!("menu.block"), RelAction::Block)
    } else {
        (t!("friends.remove_title", name = name.clone()), t!("friends.remove_body", name = name), t!("menu.remove_friend"), RelAction::Remove)
    };
    let mut form = Form::<H>::confirm(title, body, submit, true, Rc::new(move |a: &mut H, _, _, cx| a.relationship_action(user, action.clone(), cx)));
    form.width = 400.;
    H::open_form(form, None);
    cx.notify();
}

pub fn rename_security_key<H: FormHost + ModalsHost>(id: String, name: SharedString, w: &mut Window, cx: &mut Context<H>) {
    let form = Form::<H> {
        title: t!("settings.mfa.key_rename_title"),
        subtitle: None,
        fields: vec![Field::new(t!("settings.mfa.key_rename_label"), name, "").max_len(32)],
        choices: Vec::new(),
        choice: None,
        check: None,
        submit: t!("settings.mfa.key_rename_done"),
        danger: false,
        on_submit: Rc::new(move |a: &mut H, v, _, cx| {
            let n = v.first().map(|s| s.trim().to_owned()).unwrap_or_default();
            if (1..=32).contains(&n.chars().count()) {
                a.blocked_write(GuardedWrite::rename_webauthn(&id, &n), cx);
            }
        }),
        preview: None,
        width: 440.,
    };
    H::open_form(form, Some(w));
    cx.notify();
}

pub fn delete_security_key<H: FormHost + ModalsHost>(app: &mut H, id: String, last: bool, w: &mut Window, cx: &mut Context<H>) {
    if !last {
        app.blocked_write(GuardedWrite::delete_webauthn(&id), cx);
        return;
    }
    let form = Form::<H>::confirm(
        t!("settings.mfa.key_last_title"),
        t!("settings.mfa.key_last_body"),
        t!("common.delete"),
        true,
        Rc::new(move |a: &mut H, _, _, cx| a.blocked_write(GuardedWrite::delete_webauthn(&id), cx)),
    );
    H::open_form(form, Some(w));
    cx.notify();
}

pub fn copy_image<H: ModalsHost>(url: SharedString, cx: &mut Context<H>) {
    let http = cx.http_client();
    cx.spawn(async move |this, cx| {
        use futures::AsyncReadExt;
        let mut bytes = Vec::new();
        let ok = match http.get(&url, Default::default(), true).await {
            Ok(mut r) => r.status().is_success() && r.body_mut().read_to_end(&mut bytes).await.is_ok(),
            Err(_) => false,
        };
        let png = if ok { cx.background_executor().spawn(async move { to_png(&bytes) }).await } else { None };
        let _ = this.update(cx, |a, cx| match png {
            Some(png) => {
                cx.write_to_clipboard(ClipboardItem { entries: vec![ClipboardEntry::Image(Image::from_bytes(gpui::ImageFormat::Png, png))] });
                a.parity_toast(t!("viewer.image_copied"), cx);
            }
            None => a.parity_toast(t!("viewer.image_copy_failed"), cx),
        });
    })
    .detach();
}

pub fn save_file_as<H: ModalsHost>(url: SharedString, name: String, cx: &mut Context<H>) {
    let dir = phoenix_base::paths::downloads_dir();
    let rx = cx.prompt_for_new_path(&dir, Some(&name));
    let http = cx.http_client();
    cx.spawn(async move |this, cx| {
        use futures::AsyncReadExt;
        let Ok(Ok(Some(path))) = rx.await else { return };
        let mut bytes = Vec::new();
        let ok = match http.get(&url, Default::default(), true).await {
            Ok(mut r) => r.status().is_success() && r.body_mut().read_to_end(&mut bytes).await.is_ok(),
            Err(_) => false,
        };
        let written = ok && cx.background_executor().spawn(async move { std::fs::write(path, bytes).is_ok() }).await;
        if !written {
            let _ = this.update(cx, |a, cx| a.parity_toast(t!("viewer.save_failed"), cx));
        }
    })
    .detach();
}

fn to_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

pub fn pip_items(streams: Vec<(Id, String)>, prefer: fn(Id)) -> Vec<MenuItem> {
    streams
        .into_iter()
        .map(|(u, name)| {
            MenuItem::action(t!("pip.switch_stream", username = name), None, move |_, w: &mut Window, _: &mut App| {
                prefer(u);
                w.refresh();
            })
        })
        .collect()
}
