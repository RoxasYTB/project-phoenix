use std::rc::Rc;

use gpui::Context;
use phoenix_api::rest::reporting::ReportTarget;

use super::{ActionReply, ActionRequest, open_modal};
use crate::{
    app::PhoenixApp,
    model::{Id, Reaction},
    ui::modals::{Field, Form, Modal, forward::Forward},
};

pub use phoenix_backend::reminders::{REMINDERS, due_for, next_monday_9am, tomorrow_9am};

pub use phoenix_actions::reminders::list as reminders;

impl PhoenixApp {
    pub fn open_forward(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        self.chat.menu = None;
        if self.is_local_message(channel, msg) {
            cx.notify();
            return;
        }
        open_modal(Modal::Forward(Forward::new(channel, msg)), None);
        cx.notify();
    }

    pub fn open_thread_form(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        self.chat.menu = None;
        let initial: String = self
            .messages
            .get(&channel)
            .and_then(|x| x.msgs.iter().find(|m| m.id == msg))
            .map(|m| m.content.chars().take(40).collect())
            .unwrap_or_default();
        open_modal(
            Modal::Form(Form {
                title: crate::t!("thread.create_title"),
                subtitle: None,
                fields: vec![Field::new(crate::t!("thread.name"), crate::t!("thread.name_placeholder"), initial)],
                choices: Vec::new(),
                choice: None,
                check: None,
                submit: crate::t!("thread.create"),
                danger: false,
                preview: None,
                width: 440.,
                on_submit: Rc::new(move |a, v, _, cx| {
                    let name = v.into_iter().next().unwrap_or_default();
                    a.action(ActionRequest::CreateThread { channel, msg, name }, cx, |a, r, cx| match r {
                        Ok(ActionReply::Channel(id)) => {
                            a.parity_toast(crate::t!("thread.created"), cx);
                            a.select_channel(id, cx);
                        }
                        Ok(_) => {}
                        Err(e) => a.parity_toast(e.0, cx),
                    });
                }),
            }),
            None,
        );
        cx.notify();
    }

    pub fn remove_reactions(&mut self, channel: Id, msg: Id, emoji: Option<Reaction>, cx: &mut Context<Self>) {
        self.chat.menu = None;
        if let Some(m) = self.messages.get_mut(&channel).and_then(|x| x.msgs.iter_mut().find(|m| m.id == msg)) {
            match &emoji {
                Some(e) => m.reactions.retain(|r| r.emoji != e.emoji || r.emoji_id != e.emoji_id),
                None => m.reactions.clear(),
            }
        }
        self.action_toast(ActionRequest::RemoveReactions { channel, msg, emoji }, None, cx);
        cx.notify();
    }

    pub fn report_message(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        self.chat.menu = None;
        let t = ReportTarget::Message { channel: crate::discord_backend::convert::sf(channel), message: crate::discord_backend::convert::sf(msg) };
        self.open_report(t, cx);
    }

    pub fn clear_reminder(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        phoenix_actions::reminders::forget(msg);
        self.parity_request(crate::commands::ParityRequest::SetSaved { channel, message: msg, saved: false }, cx, |_, _, _| {});
        cx.notify();
    }
}
