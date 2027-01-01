use chrono::Local;
use gpui::{AppContext, Context, SharedString};
use phoenix_api::{models::Snowflake, rest::guild_manage::AdminCall};

pub use phoenix_chat_ui::scheduled::*;
pub use phoenix_chat_ui::scheduled_view::{ScheduledHost, bar, menu_items, render};

use crate::{
    actions::{ActionRequest, open_modal, with_modal},
    app::PhoenixApp,
    model::Id,
    ui::modals::Modal,
};

impl ScheduledHost for PhoenixApp {
    fn with_picker(f: &mut dyn FnMut(&mut Picker)) {
        with_modal(|m| {
            if let Some(Modal::Schedule(p)) = m {
                f(p);
            }
        });
    }

    fn drop_modal() {
        crate::actions::close_modal();
    }

    fn restore_poll(at: Option<Option<i64>>) {
        crate::ui::modals::poll_create::restore(at);
    }

    fn close_attach_menu(&mut self) {
        self.chat.attach_menu = false;
    }

    fn open_schedule(&mut self, channel: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_schedule(self, channel, cx)
    }

    fn reschedule(&mut self, id: Id, at: i64, cx: &mut Context<Self>) {
        PhoenixApp::reschedule(self, id, at, cx)
    }
}

pub use phoenix_inbox_ui::state::SchedEdit;

impl PhoenixApp {
    pub fn open_schedule(&mut self, channel: Id, cx: &mut Context<Self>) {
        let editing = draft(channel).is_some();
        let at = draft(channel).unwrap_or_else(|| default_at(Local::now()));
        open_modal(
            Modal::Schedule(Picker {
                channel,
                at,
                editing,
                open: None,
                existing: None,
                month: None,
                reminder: None,
                poll: false,
            }),
            None,
        );
        cx.notify();
    }

    pub fn open_custom_reminder(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        self.chat.menu = None;
        if self.is_local_message(channel, msg) {
            cx.notify();
            return;
        }
        let at = Local::now().timestamp();
        open_modal(
            Modal::Schedule(Picker {
                channel,
                at,
                editing: false,
                open: None,
                existing: None,
                month: None,
                reminder: Some(msg),
                poll: false,
            }),
            None,
        );
        cx.notify();
    }

    pub fn edit_scheduled_time(&mut self, id: Id, at: i64, cx: &mut Context<Self>) {
        open_modal(
            Modal::Schedule(Picker {
                channel: Id(0),
                at,
                editing: true,
                open: None,
                existing: Some(id),
                month: None,
                reminder: None,
                poll: false,
            }),
            None,
        );
        cx.notify();
    }

    fn scheduled_call(&mut self, call: AdminCall, toast: SharedString, cx: &mut Context<Self>) {
        self.action(ActionRequest::Admin(call), cx, move |a, r, cx| {
            match r {
                Ok(_) => a.parity_toast(toast, cx),
                Err(e) => a.parity_toast(e.0, cx),
            }
            a.reload_scheduled(cx);
        });
    }

    pub fn reschedule(&mut self, id: Id, at: i64, cx: &mut Context<Self>) {
        let call = AdminCall::EditScheduled {
            id: Snowflake(id.0),
            at: Some(iso(at)),
            content: None,
            flags: None,
        };
        self.scheduled_call(call, crate::t!("sched.updated"), cx);
    }

    pub fn scheduled_send_now(&mut self, id: Id, cx: &mut Context<Self>) {
        self.scheduled_call(
            AdminCall::SendScheduledNow {
                id: Snowflake(id.0),
            },
            crate::t!("sched.sent"),
            cx,
        );
    }

    pub fn edit_scheduled_message(
        &mut self,
        id: Id,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let Some(m) = self.parity.inbox.scheduled.iter().find(|m| m.id == id) else {
            return;
        };
        let (content, flags) = (m.content.clone(), m.flags);
        let input = cx.new(|cx| gpui_component::input::InputState::new(window, cx));
        input.update(cx, |s, cx| {
            s.set_value(content, window, cx);
            s.focus(window, cx);
        });
        let sub = cx.subscribe_in(
            &input,
            window,
            |this, _, ev: &gpui_component::input::InputEvent, window, cx| {
                if let gpui_component::input::InputEvent::PressEnter { shift: false, .. } = ev {
                    this.save_scheduled_edit(window, cx);
                }
            },
        );
        self.parity.inbox.sched_edit = Some(SchedEdit {
            id,
            flags,
            input,
            _sub: sub,
        });
        cx.notify();
    }

    pub fn cancel_scheduled_edit(&mut self, _: &mut gpui::Window, cx: &mut Context<Self>) {
        self.parity.inbox.sched_edit = None;
        cx.notify();
    }

    pub fn save_scheduled_edit(&mut self, _: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(ed) = self.parity.inbox.sched_edit.take() else {
            return;
        };
        let text = ed.input.read(cx).value().trim().to_string();
        if text.is_empty() {
            self.cancel_scheduled(ed.id, cx);
            return;
        }
        if let Some(m) = self
            .parity
            .inbox
            .scheduled
            .iter_mut()
            .find(|m| m.id == ed.id)
        {
            if m.content.as_ref() == text.as_str() {
                cx.notify();
                return;
            }
            m.content = text.clone().into();
        }
        self.scheduled_call(
            edit_content_call(ed.id, text, ed.flags),
            crate::t!("sched.updated"),
            cx,
        );
        cx.notify();
    }

    pub fn cancel_scheduled(&mut self, id: Id, cx: &mut Context<Self>) {
        self.parity.inbox.scheduled.retain(|m| m.id != id);
        self.scheduled_call(
            AdminCall::DeleteScheduled {
                id: Snowflake(id.0),
            },
            crate::t!("sched.cancelled"),
            cx,
        );
    }

    pub fn send_scheduled(
        &mut self,
        channel: Id,
        at: i64,
        mut message: phoenix_api::rest::CreateMessage,
        files: Vec<phoenix_backend::backend::Upload>,
        cx: &mut Context<Self>,
    ) {
        set_draft(channel, None);
        if files.is_empty() {
            self.create_scheduled(channel, at, &message, cx);
        } else {
            let upload = self.backend.upload_attachments(channel, files);
            cx.spawn(async move |this, cx| {
                let res = upload.await;
                let _ = this.update(cx, |a, cx| match res {
                    Ok(attachments) => {
                        message.attachments = attachments;
                        a.create_scheduled(channel, at, &message, cx);
                    }
                    Err(e) => a.parity_toast(crate::t!("sched.failed", e = e.0), cx),
                });
            })
            .detach();
        }
        cx.notify();
    }

    fn create_scheduled(&mut self, channel: Id, at: i64, message: &phoenix_api::rest::CreateMessage, cx: &mut Context<Self>) {
        let call = create_call(channel, at, message);
        self.action(ActionRequest::Admin(call), cx, move |a, r, cx| match r {
            Ok(_) => a.parity_toast(done_text(at), cx),
            Err(e) => a.parity_toast(crate::t!("sched.failed", e = e.0), cx),
        });
    }
}
