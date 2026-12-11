use std::rc::Rc;
use crate::ui::chat::state::ChatActionsHost;

use gpui::{AnyElement, Context};

use crate::{app::PhoenixApp, model::Id, ui::context_menu::MenuItem};

pub use phoenix_menus_ui::{
    extra::{boost_bar_items, mod_view_role_items, profile_items, sound_items, wishlist_add_items, wishlist_more_items},
    simple::{ACKNOWLEDGEMENTS_URL, PRIVACY_URL, SUPPORT_URL, TERMS_URL, attachment_link_items, dm_more_items, profile_role_items, settings_more_items, viewer_items},
    builders::{channel_mention_items, friend_row_items, image_items, insert_mention, role_mention_items},
    announce::{announce_flags, announcement_items, set_announce, wishlist_public},
    items::{act, copy, native_link_items},
    links::{
        NITRO_SKU, SLASH_SUGGEST, SPELLCHECK, SPELLCHECK_ARTICLE, WISHLIST_ARTICLE, attachment_id, contact_of, file_name, link_keys, quest_link,
        sized, spellcheck_article_url, wishlist_article_url,
    },
    textarea::{SpellMenu, SpellTarget, TextareaEntry, textarea_layout},
    extra_view::{Area, ExtraMenusHost, search_result_items, security_key_items, spell_target, spellcheck_on, textarea_items},
    extra_state::{Target, close, open, open_textarea, opened},
};

type Ent = gpui::Entity<PhoenixApp>;

thread_local! {
    static SB_VOLUME_DRAG: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
}

pub fn soundboard_volume_items(app: &PhoenixApp, e: &Ent, guild: Option<Id>, cx: &mut Context<PhoenixApp>) -> Vec<MenuItem> {
    use crate::theme::{c, generated::idx, tok, z};
    use gpui::{IntoElement as _, ParentElement as _, Styled as _, div};
    let volume = SB_VOLUME_DRAG.with(|d| d.get()).unwrap_or_else(|| crate::voice::soundboard::setting_volume(app));
    let on_slide: crate::ui::settings::voice::OnSlide = Rc::new(|app, fraction, done, cx| {
        let volume = (fraction * 100.).round();
        SB_VOLUME_DRAG.with(|d| d.set((!done).then_some(volume)));
        if done {
            crate::ui::settings::save(app, crate::ui::settings::SettingsPatch::Proto("sb-volume", u64::from(volume.to_bits())), cx);
        }
        cx.notify();
    });
    let mut items = vec![MenuItem::Custom(
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .p(z(8.))
                    .text_size(z(14.))
                    .line_height(z(18.))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(c(tok(idx::TEXT_STRONG)))
                    .child(crate::t!("soundboard.volume")),
            )
            .child(div().px(z(8.)).mt(z(-4.)).child(crate::ui::settings::voice::slider(
                "menu-soundboard-volume",
                volume / 100.,
                format!("{volume:.0}%").into(),
                Some((tok(idx::SLIDER_INDICATOR_BACKGROUND), tok(idx::SLIDER_TRACK_BACKGROUND))),
                on_slide,
                cx,
            )))
            .pb(z(4.))
            .into_any_element(),
    )];
    if let Some(g) = guild.filter(|g| g.0 != 0)
        && crate::ui::inbox::has_perm(app.backend.guild_permissions(g), crate::ui::modals::server_settings::MANAGE_GUILD_EXPRESSIONS)
    {
        let section = crate::ui::modals::server_settings::section_index("menu.gs.soundboard");
        items.push(act(e, crate::t!("menu.server_settings"), move |a, _, cx| {
            crate::ui::pickers::soundboard::close(cx);
            a.open_server_settings(g, section, cx)
        }));
    }
    items
}

fn member_activity_items(app: &PhoenixApp, e: &Ent) -> Vec<MenuItem> {
    let key = phoenix_members_ui::view::ACTIVITY_HIDDEN;
    let hidden = app.prefs.local.flag(key, false);
    let e = e.clone();
    vec![
        MenuItem::check(crate::t!("members.hide_activity_cards"), hidden, move |_, _, cx: &mut gpui::App| {
            e.update(cx, |a, cx| {
                a.prefs.local.ui.insert(key.into(), u64::from(!hidden));
                a.prefs.local.save();
                a.lists.member_list.remeasure();
                cx.notify();
            })
        })
        .with_icon("eye-slash"),
    ]
}

fn feed_card_items(app: &PhoenixApp, e: &Ent, user: Id, application: Option<Id>) -> Vec<MenuItem> {
    let mut items = vec![act(e, crate::t!("menu.feed_profile"), move |a, _, cx| a.open_profile_modal(user, cx))];
    if app.prefs.synced.developer_mode {
        items.push(MenuItem::Separator);
        items.push(copy(crate::t!("common.copy_user_id"), user.0.to_string()).with_icon("id"));
        if let Some(id) = application {
            items.push(copy(crate::t!("menu.copy_application_id"), id.0.to_string()).with_icon("id"));
        }
    }
    items
}

pub fn render(app: &PhoenixApp, cx: &mut Context<PhoenixApp>) -> Option<AnyElement> {
    let (target, pos) = phoenix_menus_ui::extra_state::current()?;
    let e = cx.entity();
    let items = match &target {
        Target::Textarea => textarea_items(app, &e, cx),
        Target::FriendRow(u) => friend_row_items(&e, *u),
        Target::ProfileOverflow { user, guild } => {
            crate::ui::shop_look::prefetch(app, *user, cx);
            profile_items(app, &e, *user, *guild)
        }
        Target::ShopLook(u) => {
            crate::ui::shop_look::prefetch(app, *u, cx);
            crate::ui::shop_look::button_items(app, &e, *u)
        }
        Target::FriendActions(u) => crate::ui::profile_toolbar::friend_action_items(app, &e, *u),
        Target::EditProfile(g) => crate::ui::profile_toolbar::edit_profile_items(&e, *g),
        Target::AvatarEdit => phoenix_profile_ui::edit_menus::avatar_items(app, &e),
        Target::BannerEdit => phoenix_profile_ui::edit_menus::banner_items(app, &e),
        Target::Viewer => {
            let v = cx.try_global::<crate::media::MediaState>().and_then(|m| m.viewer.clone())?;
            viewer_items(&e, &v, app.prefs.synced.developer_mode)
        }
        Target::SettingsMore => settings_more_items(&e),
        Target::DmMore => dm_more_items(&e),
        Target::Image(url) => image_items(&e, url.clone()),
        Target::WishlistAdd => wishlist_add_items(&e),
        Target::WishlistMore(w) => wishlist_more_items(&e, w.clone()),
        Target::AnnouncementSend { channel, can_thread } => announcement_items(*channel, *can_thread),
        Target::ModViewRoles { user, guild } => mod_view_role_items(app, &e, *user, *guild),
        Target::QuestMore(q) => phoenix_menus_ui::extra_view::quest_items(&e, q),
        Target::QuestBarMore(q) => phoenix_menus_ui::extra_view::quest_bar_items(&e, q),
        Target::SecurityKey { id, name, last } => security_key_items(&e, id.clone(), name.clone(), *last),
        Target::BoostBar(g) => boost_bar_items(app, &e, *g),
        Target::SearchResult { channel, msg, author, pinned, kind, link } => {
            search_result_items(app, &e, *channel, *msg, *author, *pinned, *kind, link.clone())
        }
        Target::Sound { id, guild } => sound_items(app, &e, *id, *guild),
        Target::SoundboardVolume(guild) => soundboard_volume_items(app, &e, *guild, cx),
        Target::PipSwitch { channel, shown } => phoenix_menus_ui::extra_state::pip_items(
            crate::ui::pip::watched_streams(app, *channel)
                .into_iter()
                .filter(|u| u != shown)
                .map(|u| (u, app.users.get(&u).map(|x| x.display_name.to_string()).unwrap_or_default()))
                .collect(),
            crate::ui::pip::prefer_stream,
        ),
        Target::AttachmentLink { url, name } => attachment_link_items(url, name),
        Target::ChannelMention(ch) => channel_mention_items(app, &e, *ch),
        Target::RoleMention { guild, role } => role_mention_items(app, &e, *guild, *role),
        Target::ProfileRole(role) => profile_role_items(role.0),
        Target::MemberActivity => member_activity_items(app, &e),
        Target::FeedCard { user, app: application } => feed_card_items(app, &e, *user, *application),
        Target::Role { guild, role } => crate::ui::modals::server_settings::roles::menu_items(app, &e, *guild, *role),
    };
    phoenix_menus_ui::extra_state::place(&target, pos, items)
}

impl PhoenixApp {
    pub fn blocked_write(&mut self, w: crate::actions::guard::GuardedWrite, cx: &mut Context<Self>) {
        let fut = self.backend.guarded_write(w);
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |a, cx| {
                if res.is_err() {
                    a.parity_toast(crate::t!("acct.blocked"), cx);
                }
            });
        })
        .detach();
    }
}

impl ExtraMenusHost for PhoenixApp {
    fn composer_area(&self) -> Area {
        self.composer.clone()
    }

    fn toggle_local_flag(&mut self, key: &'static str, default: bool, cx: &mut Context<Self>) {
        let v = !self.prefs.local.flag(key, default);
        self.prefs.local.ui.insert(key.into(), v as u64);
        self.prefs.local.save();
        cx.notify();
    }

    fn hide_quest_bar(&mut self, quest: u64, cx: &mut Context<Self>) {
        crate::ui::quest_bar::hide(quest);
        self.prefs.local.ui.insert(crate::ui::quest_bar::hidden_pref_key(quest), 1);
        self.prefs.local.save();
        self.blocked_write(crate::actions::guard::GuardedWrite::quest_dismiss(quest, crate::ui::quest_bar::QUEST_BAR_V2), cx);
        cx.notify();
    }

    fn set_synced_flag(&mut self, key: &'static str, on: bool, cx: &mut Context<Self>) {
        let w = crate::ui::settings::synced_map::bool_wire(&self.prefs.synced.proto, key, on);
        crate::ui::settings::save(self, crate::ui::settings::SettingsPatch::Proto(key, w), cx);
    }

    fn pin_search_result(&mut self, channel: Id, msg: Id, pinned: bool, skip: bool, cx: &mut Context<Self>) {
        let found = self.find_msg(channel, msg).cloned().or_else(|| self.chat.search_menu_msg.clone().filter(|m| m.id == msg));
        match found {
            Some(mut m) => {
                m.pinned = pinned;
                self.request_pin_message(channel, m, skip, cx)
            }
            None => self.set_pinned_by_id(channel, msg, !pinned, cx),
        }
    }

    fn mark_unread_at(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        self.mark_unread_by_id(channel, msg, cx)
    }

    fn delete_at(&mut self, channel: Id, msg: Id, skip: bool, cx: &mut Context<Self>) {
        self.request_delete(channel, msg, skip, cx)
    }

    fn open_quest_why(&mut self, quest: crate::ui::quests_page::Quest, cx: &mut Context<Self>) {
        self.open_quest_disclosure(quest, cx)
    }
}
