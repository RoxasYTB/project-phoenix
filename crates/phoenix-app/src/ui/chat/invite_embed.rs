use gpui::{AnyElement, Context, Entity};

use phoenix_backend::types::account::age_may_block;

use crate::{
    app::PhoenixApp,
    model::Id,
    ui::modals::{
        Modal,
        accept_invite::over_guild_cap,
        birthday,
        invite_age::{self, Gate, Resume},
    },
    ui::home::data::{NavRequest, RelationshipKind},
};

pub use phoenix_chat_ui::{invite_embed::*, invite_kit::*};

impl PhoenixApp {
    pub fn accept_embed_invite(
        &mut self,
        code: String,
        nsfw_level: u8,
        guild: Option<Id>,
        channel: Option<Id>,
        cx: &mut gpui::Context<Self>,
    ) {
        if guild.is_some_and(|g| !self.guilds.iter().any(|x| x.id == g)) {
            let resume = Resume::Embed { code: code.clone(), nsfw_level, guild, channel };
            match invite_age::current_gate(nsfw_level, true) {
                Gate::Adults => {
                    invite_age::open(resume);
                    cx.notify();
                    return;
                }
                Gate::Birthday => {
                    birthday::offer_invite();
                    cx.notify();
                    return;
                }
                Gate::Pass => {}
            }
        }
        self.join_embed_invite(code, nsfw_level, guild, channel, cx);
    }

    pub fn join_embed_invite(&mut self, code: String, nsfw_level: u8, guild: Option<Id>, channel: Option<Id>, cx: &mut gpui::Context<Self>) {
        if guild.is_some_and(|g| !self.guilds.iter().any(|x| x.id == g)) && over_guild_cap(self.guilds.len(), self.backend.premium_tier2(), self.me.flags) {
            crate::actions::open_modal(Modal::GuildCap, None);
            cx.notify();
            return;
        }
        self.nav_request(NavRequest::AcceptInvite(code, "Invite Button Embed"), cx, move |this, res, cx| {
            match res {
                Ok(_) => {
                    if let Some(g) = guild {
                        this.go_to_invite(g, channel, cx);
                    }
                }
                Err(e) if age_may_block(nsfw_level) => {
                    invite_age::open_refused(&e.0);
                    cx.notify();
                }
                Err(_) => {}
            }
        });
    }

    pub fn go_to_invite(&mut self, guild: Id, channel: Option<Id>, cx: &mut gpui::Context<Self>) {
        if !self.guilds.iter().any(|g| g.id == guild) {
            return;
        }
        self.parity.inbox.open = false;
        self.select_guild(Some(guild), cx);
        if let Some(ch) = channel.filter(|ch| self.channels.contains_key(ch)) {
            self.select_channel(ch, cx);
        }
    }
}

impl InviteHost for PhoenixApp {
    fn refresh_invite(&self, needle: &str) {
        super::rows::refresh_containing(self, needle);
    }

    fn invite_accept(&mut self, code: String, nsfw_level: u8, guild: Option<Id>, channel: Option<Id>, cx: &mut Context<Self>) {
        self.accept_embed_invite(code, nsfw_level, guild, channel, cx);
    }

    fn invite_goto(&mut self, guild: Id, channel: Option<Id>, cx: &mut Context<Self>) {
        self.go_to_invite(guild, channel, cx);
    }

    fn invite_open_dm(&mut self, user: Id, cx: &mut Context<Self>) {
        self.open_dm_with(user, cx);
    }

    fn invite_is_friend(&self, user: Id) -> bool {
        self.nav.relationship(user).is_some_and(|r| r.kind == RelationshipKind::Friend)
    }

    fn invite_group_members(&self, channel: Id) -> Option<Vec<Id>> {
        self.nav.extras.get(&channel).map(|e| e.members.clone())
    }

    fn invite_select_channel(&mut self, channel: Id, cx: &mut Context<Self>) {
        self.select_channel(channel, cx);
    }

    fn invite_voice_user_row(&self, entity: &Entity<Self>, user: Id) -> AnyElement {
        crate::ui::voice_panel::voice_user_row(self, entity, user)
    }

    fn invite_rsvped(event: Id) -> bool {
        crate::ui::events::rsvped(event)
    }

    fn invite_toggle_rsvp(&mut self, guild: Id, event: Id, cx: &mut Context<Self>) {
        crate::ui::events::toggle_rsvp(self, guild, event, cx);
    }
}
