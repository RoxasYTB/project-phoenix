use gpui::{Context, SharedString};
use phoenix_api::rest::guild_manage::{AdminCall, ThreadEdit, ThreadMemberPatch};
use phoenix_backend::{
    backend::{Backend, BackendError},
    types::actions::{ActionReply, ActionRequest},
};
use phoenix_host::AppHost;
use phoenix_model::{Channel, Id, ThreadInfo};
use serde_json::Value;

use crate::thread::{Place, archive_edit, lock_steps, mute_patch, pin_edit, sf, unarchive_edit};

pub trait ActionHost: AppHost + phoenix_host::SharedHost {
    fn close_chat_menu(&mut self);
    fn action_guild_channels(&self, guild: Id) -> &[Id];
    fn channel_mut(&mut self, id: Id) -> Option<&mut Channel>;
    fn member_roles_mut(&mut self, guild: Id, user: Id) -> Option<&mut Vec<Id>>;

    fn action(&mut self, req: ActionRequest, cx: &mut Context<Self>, done: impl FnOnce(&mut Self, Result<ActionReply, BackendError>, &mut Context<Self>) + 'static) {
        let fut = <Self::Backend as Backend>::action(&**self.backend(), req);
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |this, cx| {
                done(this, res, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn send_action(&mut self, req: ActionRequest, ok: Option<SharedString>, cx: &mut Context<Self>) {
        self.action(req, cx, move |a, r, cx| match r {
            Ok(_) => {
                if let Some(ok) = ok {
                    a.toast(ok, cx)
                }
            }
            Err(e) => a.toast(e.0.into(), cx),
        });
    }

    fn admin(&mut self, call: AdminCall, cx: &mut Context<Self>, done: impl FnOnce(&mut Self, Result<Value, String>, &mut Context<Self>) + 'static) {
        self.action(ActionRequest::Admin(call), cx, move |a, r, cx| {
            done(
                a,
                match r {
                    Ok(ActionReply::Json(v)) => Ok(v),
                    Ok(_) => Ok(Value::Null),
                    Err(e) => Err(e.0),
                },
                cx,
            )
        });
    }

    fn admin_toast(&mut self, call: AdminCall, ok: Option<SharedString>, cx: &mut Context<Self>) {
        self.admin(call, cx, move |a, r, cx| match r {
            Ok(_) => {
                if let Some(ok) = ok {
                    a.toast(ok, cx)
                }
            }
            Err(e) => a.toast(e.into(), cx),
        });
    }

    fn thread_state(&self, thread: Id) -> ThreadInfo {
        <Self::Backend as Backend>::thread_info(&**self.backend(), thread).unwrap_or_default()
    }

    fn thread_call(&mut self, call: AdminCall, cx: &mut Context<Self>) {
        self.admin(call, cx, |a, r, cx| {
            if let Err(e) = r {
                a.toast(e.into(), cx);
            }
            a.rebuild_sidebar();
            cx.notify();
        });
    }

    fn thread_edits(&mut self, thread: Id, mut steps: Vec<ThreadEdit>, cx: &mut Context<Self>) {
        if steps.is_empty() {
            return;
        }
        let first = steps.remove(0);
        self.admin(AdminCall::EditThread { thread: sf(thread), edit: first }, cx, move |a, r, cx| match r {
            Ok(_) => a.thread_edits(thread, steps, cx),
            Err(e) => a.toast(e.into(), cx),
        });
    }

    fn set_thread_archived(&mut self, thread: Id, archived: bool, cx: &mut Context<Self>) {
        let edit = if archived { archive_edit(false) } else { unarchive_edit(false) };
        self.thread_edits(thread, vec![edit], cx);
    }

    fn set_thread_locked(&mut self, thread: Id, lock: bool, cx: &mut Context<Self>) {
        let archived = self.thread_state(thread).archived;
        self.thread_edits(thread, lock_steps(archived, lock), cx);
    }

    fn set_thread_pinned(&mut self, thread: Id, pin: bool, cx: &mut Context<Self>) {
        let st = self.thread_state(thread);
        self.thread_edits(thread, vec![pin_edit(st.flags, st.archived, pin)], cx);
    }

    fn set_thread_tags(&mut self, thread: Id, tags: Vec<Id>, cx: &mut Context<Self>) {
        let edit = ThreadEdit { applied_tags: Some(tags.into_iter().map(sf).collect()), ..Default::default() };
        self.thread_edits(thread, vec![edit], cx);
    }

    fn join_thread(&mut self, thread: Id, place: Place, cx: &mut Context<Self>) {
        self.thread_call(AdminCall::JoinThread { thread: sf(thread), location: place.location().into() }, cx);
    }

    fn leave_thread(&mut self, thread: Id, place: Place, cx: &mut Context<Self>) {
        self.thread_call(AdminCall::LeaveThread { thread: sf(thread), location: place.location().into() }, cx);
    }

    fn add_me_to_thread(&mut self, thread: Id, cx: &mut Context<Self>) {
        let me = self.me().id;
        self.thread_call(AdminCall::AddThreadMember { thread: sf(thread), user: sf(me), location: "Members".into() }, cx);
    }

    fn set_thread_notify(&mut self, thread: Id, level: u8, cx: &mut Context<Self>) {
        self.thread_member_settings(thread, ThreadMemberPatch::Flags(level), cx);
    }

    fn mute_thread_for(&mut self, thread: Id, window: i64, cx: &mut Context<Self>) {
        self.thread_member_settings(thread, mute_patch(window, chrono::Utc::now()), cx);
    }

    fn thread_member_settings(&mut self, thread: Id, patch: ThreadMemberPatch, cx: &mut Context<Self>) {
        let (join, patch) = thread_member_calls(self.thread_state(thread).joined, thread, patch);
        let Some(join) = join else {
            self.thread_call(patch, cx);
            return;
        };
        self.admin(join, cx, move |a, r, cx| match r {
            Ok(_) => a.thread_call(patch, cx),
            Err(e) => a.toast(e.into(), cx),
        });
    }

    fn unmute_thread(&mut self, thread: Id, cx: &mut Context<Self>) {
        self.thread_call(AdminCall::ThreadMemberSettings { thread: sf(thread), patch: ThreadMemberPatch::Muted(false) }, cx);
    }
}

fn thread_member_calls(joined: bool, thread: Id, patch: ThreadMemberPatch) -> (Option<AdminCall>, AdminCall) {
    let join = (!joined).then(|| AdminCall::JoinThread { thread: sf(thread), location: "Change Notification Settings".into() });
    (join, AdminCall::ThreadMemberSettings { thread: sf(thread), patch })
}

#[cfg(test)]
mod notify_tests {
    use phoenix_api::rest::guild_manage::build;

    use super::*;

    #[test]
    fn thread_notification_level_joins_first_then_patches_the_flags() {
        for flags in [2, 4, 8] {
            let (join, patch) = thread_member_calls(false, Id(5), ThreadMemberPatch::Flags(flags));
            assert!(build(&join.unwrap()).path.starts_with("/channels/5/thread-members/@me?location="));
            let r = build(&patch);
            assert_eq!(r.path, "/channels/5/thread-members/@me/settings");
            assert_eq!(r.body.unwrap(), serde_json::json!({ "flags": flags }));
        }
        assert!(thread_member_calls(true, Id(5), ThreadMemberPatch::Flags(2)).0.is_none());
    }
}
