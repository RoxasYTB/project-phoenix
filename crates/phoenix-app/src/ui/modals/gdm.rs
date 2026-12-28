use gpui::{Context, Entity, SharedString};
use gpui_component::input::InputState;

pub use phoenix_modals_ui::gdm::*;

use super::Modal;
use crate::{
    actions::{ActionReply, ActionRequest, open_modal, with_modal},
    app::PhoenixApp,
    model::{Id, ImageRef},
};
use phoenix_api::{models::Snowflake, rest::guild_manage::AdminCall};

pub fn prepare(m: &mut Modal, mk: &mut dyn FnMut(SharedString, &str, bool) -> Entity<InputState>) {
    match m {
        Modal::EditGroup(g) if g.name.is_none() => g.name = Some(mk(g.placeholder.clone(), &g.initial, true)),
        Modal::FolderSettings(f) if f.name.is_none() => f.name = Some(mk(crate::t!("folder.name_placeholder"), &f.initial, true)),
        _ => {}
    }
}

impl PhoenixApp {
    pub fn open_edit_group(&mut self, channel: Id, cx: &mut Context<Self>) {
        let ex = self.nav.extras.get(&channel);
        let placeholder = self.channels.get(&channel).map(|c| c.name.clone()).unwrap_or_default();
        let initial = if ex.is_some_and(|e| e.group_named) {
            ex.and_then(|e| e.group_name.clone()).unwrap_or_else(|| placeholder.clone()).to_string()
        } else {
            String::new()
        };
        let current_icon = match ex.and_then(|e| e.group_icon.clone()) {
            Some(ImageRef::Url(u)) => Some(u),
            _ => None,
        };
        open_modal(Modal::EditGroup(EditGroup { channel, initial, placeholder, current_icon, icon: None, preview: None, name: None }), None);
        cx.notify();
    }

    pub fn open_group_invites(&mut self, channel: Id, cx: &mut Context<Self>) {
        open_modal(Modal::GroupInvites(Invites { channel, list: None }), None);
        self.action(ActionRequest::Admin(AdminCall::ChannelInvites { channel: Snowflake(channel.0) }), cx, move |_, r, cx| {
            let list = match r {
                Ok(ActionReply::Json(v)) => parse_invites(&v, |u| Some(crate::discord_backend::convert::user(u))),
                _ => Vec::new(),
            };
            with_modal(|m| {
                if let Some(Modal::GroupInvites(s)) = m
                    && s.channel == channel
                {
                    s.list = Some(list);
                }
            });
            cx.notify();
        });
        cx.notify();
    }

    pub fn open_folder_settings(&mut self, id: u64, cx: &mut Context<Self>) {
        let f = self.nav.folders.iter().find(|f| f.id == Some(id));
        let initial = f.and_then(|f| f.name.clone()).map(|n| n.to_string()).unwrap_or_default();
        let color = f.and_then(|f| f.color);
        phoenix_modals_ui::color_popout::close();
        open_modal(Modal::FolderSettings(Folder { id, initial, color, name: None }), None);
        cx.notify();
    }

    pub fn move_in_rail(&mut self, item: RailRef, dest: Dest, cx: &mut Context<Self>) {
        let tree = crate::ui::inbox::folder_tree(self);
        if let Some(next) = move_tree(&tree, item, dest) {
            self.nav.folders = next;
            self.sync_guild_folders(cx);
        }
        cx.notify();
    }
}

impl GdmHost for PhoenixApp {
    fn save_edit_group(&mut self, cx: &mut Context<Self>) {
        let taken = with_modal(|m| match m.take() {
            Some(Modal::EditGroup(g)) => Some(g),
            other => {
                *m = other;
                None
            }
        });
        let Some(g) = taken else { return };
        let name = g.name.as_ref().map(|i| clamp(i, GROUP_NAME_MAX, cx)).unwrap_or_default();
        if let Some(AdminCall::EditGroupDm { name, icon, .. }) = group_patch(&g.initial, &name, &g.icon) {
            if let (Some(n), Some(ex)) = (&name, self.nav.extras.get_mut(&g.channel)) {
                ex.group_name = (!n.is_empty()).then(|| n.clone().into());
                ex.group_named = !n.is_empty();
            }
            let call = AdminCall::EditGroupDm { channel: Snowflake(g.channel.0), name, icon };
            self.action(ActionRequest::Admin(call), cx, |a, r, cx| {
                if let Err(e) = r {
                    a.parity_toast(e.0, cx);
                }
            });
        }
        cx.notify();
    }

    fn revoke_group_invite(&mut self, code: SharedString, cx: &mut Context<Self>) {
        with_modal(|m| {
            if let Some(Modal::GroupInvites(s)) = m
                && let Some(l) = &mut s.list
            {
                l.retain(|i| i.code != code);
            }
        });
        self.action(ActionRequest::Admin(AdminCall::DeleteInvite { code: code.to_string() }), cx, |_, _, _| {});
        cx.notify();
    }

    fn save_folder_settings(&mut self, cx: &mut Context<Self>) {
        let taken = with_modal(|m| match m.take() {
            Some(Modal::FolderSettings(f)) => Some(f),
            other => {
                *m = other;
                None
            }
        });
        let Some(f) = taken else { return };
        let name = f.name.as_ref().map(|i| clamp(i, FOLDER_NAME_MAX, cx)).unwrap_or_default();
        self.nav.folders = apply_folder(&self.nav.folders, f.id, &name, f.color);
        self.sync_guild_folders(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::home::data::GuildFolder;

    #[test]
    fn folder_settings_sync_as_protos() {
        let folders = vec![
            GuildFolder { id: Some(5), name: Some("Old".into()), color: Some(0xE91E63), guilds: vec![Id(1), Id(2)] },
            GuildFolder { id: None, name: None, color: None, guilds: vec![Id(3)] },
        ];
        let out = apply_folder(&folders, 5, "", Some(0x3498DB));
        let protos = crate::actions::exec::folder_protos(&out);
        assert_eq!(protos[0].guilds, vec![1, 2]);
        assert_eq!((protos[0].id, protos[0].color), (Some(5), Some(0x3498DB)));
        assert_eq!(protos[1].id, None);
    }
}
