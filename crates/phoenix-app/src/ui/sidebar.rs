
use crate::ui::tooltip::Tipped as _;
use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement, SharedString, Styled,
    div, prelude::*,
};
use phoenix_ui_kit::tag::Tag as _;

use crate::{
    app::{PhoenixApp, SidebarRow},
    assets::Icon,
    model::{ChannelKind, Id},
    theme::{Palette, c, m, z},
};
pub use phoenix_nav_ui::channel_list::*;
pub use phoenix_nav_ui::sidebar_view::{panels, panels_body, panels_frame, sync_prompt};
pub use phoenix_nav_ui::sidebar_list::{build_rows, refresh_rows, render, thread_unread, voice_sort_key, voice_user_name};

pub use phoenix_nav_ui::channel_row_parts::{channel_row_parts, is_rules_channel};

impl phoenix_nav_ui::channel_row_parts::ChannelRowHost for PhoenixApp {
    fn typing_cutout(&self, content: AnyElement, size: f32) -> AnyElement {
        crate::ui::typing_cutout(content, size, crate::model::Presence::Online).into_any_element()
    }

    fn group_dm_lead(&self, id: Id, size: f32, ring: gpui::Hsla, typing: bool) -> AnyElement {
        if typing {
            crate::ui::typing_cutout(crate::ui::group_dm::group_avatar(self, id, size, ring), size, crate::model::Presence::Online).into_any_element()
        } else {
            crate::ui::group_dm::group_avatar_with_status(self, id, size, ring)
        }
    }

    fn dm_lead(&self, id: Id, u: Option<&crate::model::User>, p: crate::model::Presence, selected: bool, typing: bool) -> AnyElement {
        let _ = selected;
        let deco = crate::ui::avatar_deco::source(u, None);
        if typing {
            return crate::ui::avatar_typing(u, 32., p, deco).node("avatar", move || format!("dm-row-avatar-{}", id.0)).into_any_element();
        }
        phoenix_ui_kit::avatar::avatar_with_status_tagged(
            u,
            32.,
            p,
            c(Palette::BG_TERTIARY),
            deco,
            false,
            None,
            phoenix_ui_kit::tag::id_for(|| format!("dm-row-avatar-{}", id.0)).map(|a| (a, format!("dm-row-status-{}", id.0))),
        )
        .into_any_element()
    }

    fn row_nickname(&self, ch: &crate::model::Channel) -> Option<SharedString> {
        crate::ui::dm_profile_panel::friend_nickname(self, ch).or_else(|| crate::ui::favorites::nickname(self, ch.id))
    }

    fn dm_sub(&self, user: Id, selected: bool) -> Option<AnyElement> {
        crate::ui::members::dm_sub_text(self, user, selected).map(|s| s.node("status", move || format!("dm-row-sub-{}", user.0)).into_any_element())
    }

    fn wave_button(&self, entity: &Entity<Self>, id: Id) -> Option<AnyElement> {
        crate::ui::wave::row_visible(self, id).map(|(name, plated)| crate::ui::wave::row_button(entity, id, name, plated).into_any_element())
    }

    fn close_dm(&mut self, id: Id, cx: &mut Context<Self>) {
        PhoenixApp::close_dm(self, id, cx);
    }

    fn channel_a11y(&self, ch: &crate::model::Channel, is_dm: bool, is_group: bool, unread: bool, name: &str) -> SharedString {
        let id = ch.id;
        let extra = self.nav.extras.get(&id);
        let info = crate::ui::a11y::ChannelInfo {
            unread,
            mentions: ch.mentions,
            locked: extra.is_some_and(|e| e.locked),
            nsfw: extra.is_some_and(|e| e.nsfw),
            voice_users: if is_dm { Vec::new() } else { ch.voice_users.iter().map(|u| voice_user_name(self, *u)).collect() },
            members: extra.map(|e| e.recipients as u32 + 1).unwrap_or(1),
            user_limit: (ch.kind == ChannelKind::Voice).then(|| self.backend.channel_user_limit(id)).flatten(),
            call_secs: (matches!(ch.kind, ChannelKind::Voice | ChannelKind::Stage) && !ch.voice_users.is_empty())
                .then(|| crate::voice::start_time::get(id.0))
                .flatten()
                .map(|st| crate::voice::start_time::now_s() - st),
            activities: if ch.kind == ChannelKind::Voice {
                crate::ui::call_activity::channel_activities(self, id).iter().filter_map(|(a, _)| crate::ui::call_activity::info(*a).name).collect()
            } else {
                Vec::new()
            },
        };
        crate::ui::a11y::channel(crate::ui::a11y::Kind::of(ch.kind, is_dm, is_group), name, &info)
    }

    fn dm_name(&self, id: Id, name: SharedString, dm_user: Option<&crate::model::User>, selected: bool) -> AnyElement {
        let hovered = crate::ui::avatar_deco::hovered(crate::ui::avatar_deco::hover_key(4, id.0));
        let effect = selected || hovered;
        let motion = if hovered {
            crate::fonts::Motion::Loop
        } else if selected {
            crate::fonts::Motion::Once
        } else {
            crate::fonts::Motion::Still
        };
        crate::fonts::styled_name(div().min_w_0().text_ellipsis(), dm_user, false)
            .child(crate::fonts::role_name_text_moving(name, dm_user, 16., false, None, effect, motion))
            .into_any_element()
    }

    fn system_tag(&self) -> AnyElement {
        crate::ui::chat::bot_tag_label(true, crate::t!("sys.official")).mt_0().into_any_element()
    }

    fn deco_guard(&self, id: Id) -> AnyElement {
        crate::ui::avatar_deco::guard(crate::ui::avatar_deco::hover_key(4, id.0))
    }
}

pub fn self_audio_controls(app: &PhoenixApp, cx: &mut Context<PhoenixApp>) -> impl IntoElement {
    use crate::ui::voice_panel::{Audio, audio_button, panel_button, panel_glyph};
    let muted = app.vc.mic_muted || app.vc.deafened;
    div()
        .flex()
        .flex_none()
        .gap(z(8.))
        .child(audio_button(
            Audio::Mic,
            if muted { Icon::MicOff } else { Icon::Mic },
            muted,
            if muted { crate::t!("voice.unmute") } else { crate::t!("voice.mute") },
            |a, cx| {
                a.vc.mic_muted = !a.vc.mic_muted;
                crate::voice::sync_self_state(a);
                cx.notify();
            },
            cx,
        ))
        .child(audio_button(
            Audio::Deafen,
            if app.vc.deafened { Icon::HeadphonesOff } else { Icon::Headphones },
            app.vc.deafened,
            if app.vc.deafened { crate::t!("voice.undeafen") } else { crate::t!("voice.deafen") },
            |a, cx| {
                a.vc.deafened = !a.vc.deafened;
                crate::voice::sync_self_state(a);
                cx.notify();
            },
            cx,
        ))
        .child(
            panel_button(
                "settings",
                crate::ui::voice_panel::lottie_glyph(
                    crate::ui::voice_panel::panel_key("settings", false),
                    crate::icons::lottie_icons::Lottie::Settings,
                    false,
                    false,
                    || panel_glyph(Icon::Gear, false),
                ),
                false,
            )
                .node("button", || "user-panel-settings".into())
                .tip(crate::t!("settings.user_settings"))
                .map(|d| crate::ui::a11y::named(d, gpui::Role::Button, || crate::t!("a11y.user_settings")))
                .on_click(cx.listener(|a, _, _, cx| crate::ui::settings::open(a, cx))),
        )
}

impl phoenix_nav_ui::sidebar_view::SidebarHost for PhoenixApp {
    fn open_favorites_add(pos: gpui::Point<gpui::Pixels>, window: &mut gpui::Window) {
        crate::ui::nav_menus::open(crate::ui::nav_menus::Target::FavoritesAdd, pos, window)
    }

    fn open_boost_bar_menu(guild: Id, pos: gpui::Point<gpui::Pixels>, window: &mut gpui::Window) {
        crate::ui::extra_menus::open(crate::ui::extra_menus::Target::BoostBar(guild), pos, window)
    }

    fn open_boost_layer(guild: Id) {
        crate::ui::boost_layer::open(guild)
    }

    fn guild_channel_ids(&self, guild: Id) -> Vec<Id> {
        self.guild_channels.get(&guild).cloned().unwrap_or_default()
    }

    fn batch_channel_update(&mut self, guild: Id, body: serde_json::Value, cx: &mut Context<Self>) {
        self.blocked_write(crate::actions::guard::GuardedWrite::batch_channel_update(guild.0, body), cx);
    }

    fn is_admin(&self, guild: Id) -> bool {
        crate::actions::has(self, Some(guild), crate::actions::ADMINISTRATOR)
    }

    fn has_guide(features: &[String]) -> bool {
        crate::ui::guide::has_guide(features)
    }

    fn guide_open(&self, cx: &App) -> bool {
        crate::ui::guide::is_open(self, cx)
    }

    fn community_open(&self, cx: &App) -> bool {
        crate::ui::community::is_open(self, cx)
    }

    fn members_open(&self) -> bool {
        phoenix_modals_ui::server_settings::members_page::is_open(self)
    }

    fn open_members(&mut self, guild: Id, cx: &mut Context<Self>) {
        if self.members_open() {
            return;
        }
        crate::ui::guide::close(cx);
        crate::ui::community::close(cx);
        phoenix_modals_ui::server_settings::members_page::open(self, guild, cx)
    }

    fn open_guide(&mut self, guild: Id, cx: &mut Context<Self>) {
        crate::ui::guide::open(self, guild, cx)
    }

    fn open_events(&mut self, guild: Id, cx: &mut Context<Self>) {
        crate::ui::events::open(self, guild, cx)
    }

    fn open_community(&mut self, guild: Id, cx: &mut Context<Self>) {
        crate::ui::community::open(self, guild, cx)
    }

    fn voice_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.vc.voice_channel.is_some().then(|| crate::ui::voice_panel::voice_panel(self, cx).into_any_element())
    }

    fn clips_activity(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.clips.active().then(|| crate::clips::activity(self, cx).into_any_element())
    }
}

impl phoenix_nav_ui::sidebar_list::SidebarListHost for PhoenixApp {
    fn channel_visible(&self, guild: Id, channel: Id) -> bool {
        crate::ui::view_as::visible(self, guild, channel)
    }

    fn view_as_active(guild: Id) -> bool {
        crate::ui::view_as::roles_for(guild).is_some()
    }

    fn favorites_rows(&mut self) -> Vec<SidebarRow> {
        crate::ui::favorites::rows(self)
    }

    fn apply_pins(rows: &mut Vec<SidebarRow>) {
        crate::actions::pins::apply(rows)
    }

    fn hidden_voice_channel(&self, user: Id) -> Option<Id> {
        self.channels.values().find(|c| c.voice_users.contains(&user) && crate::ui::voice_row::names_hidden(c.id)).map(|c| c.id)
    }

    fn discovery_sidebar(cx: &mut Context<Self>) -> Option<AnyElement> {
        crate::ui::discovery::current().is_some().then(|| crate::ui::discovery::sidebar(cx))
    }

    fn ensure_home_quests(&self, cx: &mut Context<Self>) {
        crate::ui::quests_page::ensure_loaded(self, cx);
        crate::ui::quests_page::ensure_hero(self, cx);
    }

    fn open_sidebar_blank_menu(guild: Id, pos: gpui::Point<gpui::Pixels>, window: &mut gpui::Window) {
        crate::ui::nav_menus::open(crate::ui::nav_menus::Target::SidebarBlank(guild), pos, window)
    }

    fn unread_bars(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        crate::ui::channel_unread_bar::render(self, cx)
    }

    fn guild_menu_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.nav.guild_menu {
            return None;
        }
        if self.side.favorites_view {
            return Some(crate::ui::guild_menu::render_favorites(self, m::HEADER_H + 4., cx));
        }
        self.sel.guild.map(|g| crate::ui::guild_menu::render(self, g, m::HEADER_H + 4., cx))
    }

    fn stage_audience(&self, channel: Id) -> AnyElement {
        crate::ui::voice_row::stage_audience(self, channel)
    }

    fn collapsed_voice_list(&self, users: &[Id]) -> AnyElement {
        crate::ui::voice_row::collapsed_list(self, users)
    }

    fn voice_user_row(&self, entity: &Entity<Self>, user: Id) -> AnyElement {
        crate::ui::voice_panel::voice_user_row(self, entity, user)
    }

    fn move_voice_user(&mut self, guild: Id, user: Id, target: Id, cx: &mut Context<Self>) {
        crate::actions::user::move_member(self, guild, user, target, cx);
    }
}

#[cfg(test)]
mod voice_drag_tests {
    use std::sync::Arc;

    use phoenix_nav_ui::voice_dnd::{drag_of, drop_voice_user, permits_drop};

    use crate::{app::PhoenixApp, backend::Backend, mock::MockBackend, model::ChannelKind};

    #[gpui::test]
    fn dropping_a_member_on_another_voice_channel_writes_once(cx: &mut gpui::TestAppContext) {
        let backend = Arc::new(MockBackend::synchronous());
        let ready = futures::executor::block_on(backend.login(crate::backend::Credentials::Token("x".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        let (user, target) = window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                let g = app.guilds[0].id;
                app.select_guild(Some(g), cx);
                let ids = app.guild_channels[&g].clone();
                let source = ids.iter().copied().find(|c| app.channels[c].name == "Lounge").unwrap();
                let target = ids.iter().copied().find(|c| app.channels[c].name == "Pair Programming").unwrap();
                let text = ids.iter().copied().find(|c| app.channels[c].kind == ChannelKind::Text).unwrap();
                let user = app.channels[&source].voice_users.iter().copied().find(|u| *u != app.me.id).unwrap();
                assert!(drag_of(app, user).is_none());
                backend.claim_guild(g);
                let drag = drag_of(app, user).unwrap();
                assert_eq!(drag.source, source);
                assert!(!permits_drop(app, &drag, source));
                assert!(!permits_drop(app, &drag, text));
                drop_voice_user(app, &drag, source, cx);
                drop_voice_user(app, &drag, text, cx);
                assert!(permits_drop(app, &drag, target));
                drop_voice_user(app, &drag, target, cx);
                (user, target)
            })
            .unwrap();
        cx.run_until_parked();
        assert_eq!(backend.voice_moves(), vec![(user, Some(target.0))]);
        window
            .update(cx, |app, _, _| assert!(app.channels[&target].voice_users.contains(&user)))
            .unwrap();
    }
}
