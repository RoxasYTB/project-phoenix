use gpui::{AnyElement, Context, SharedString};
use phoenix_api::rest::reporting::ReportTarget;

pub use phoenix_modals_ui::{report::*, report_view::*};

use super::Modal;
use crate::{
    actions::{ActionReply, ActionRequest, with_modal},
    app::PhoenixApp,
    model::{Id, Message, User},
};

impl PhoenixApp {
    pub fn open_report(&mut self, target: ReportTarget, cx: &mut gpui::Context<Self>) {
        crate::actions::open_modal(Modal::Report(Report::new(target)), None);
        self.action(ActionRequest::ReportMenu(target), cx, |_, r, _| {
            with_modal(|m| {
                if let Some(Modal::Report(rep)) = m {
                    match r {
                        Ok(ActionReply::ReportMenu(menu)) => rep.set_menu(menu),
                        Err(e) => rep.load_error = Some(e.0.into()),
                        _ => {}
                    }
                }
            });
        });
        cx.notify();
    }

    fn report_go_inner(&mut self, label: String, node: u64, cx: &mut gpui::Context<Self>) {
        let req = with_modal(|m| match m {
            Some(Modal::Report(r)) => r.go(label, node),
            _ => None,
        });
        if let Some(req) = req {
            self.report_send_inner(req, false, cx);
        }
        cx.notify();
    }

    fn report_submit_inner(&mut self, cx: &mut gpui::Context<Self>) {
        let req = with_modal(|m| match m {
            Some(Modal::Report(r)) => r.submit(),
            _ => None,
        });
        if let Some(req) = req {
            self.report_send_inner(req, true, cx);
        }
        cx.notify();
    }

    fn report_send_inner(&mut self, req: ActionRequest, navigate: bool, cx: &mut gpui::Context<Self>) {
        self.action(req, cx, move |a, res, cx| {
            let ok = res.is_ok();
            let target = with_modal(|m| {
                if let Some(Modal::Report(r)) = m {
                    let res = res.map(|_| ()).map_err(|e| e.0);
                    if navigate {
                        r.submitted(res);
                    } else if res.is_err() {
                        r.error = Some(crate::t!("report.error"));
                    }
                    Some(r.target)
                } else {
                    None
                }
            });
            if ok && let Some(ReportTarget::FirstDm { channel, .. }) = target {
                a.close_reported_request(Id(channel.0), cx);
            }
        });
    }

    fn close_reported_request(&mut self, ch: Id, cx: &mut gpui::Context<Self>) {
        self.nav.message_requests.retain(|c| *c != ch);
        self.nav.spam_requests.retain(|c| *c != ch);
        if self.nav.request_panel == Some(ch) {
            self.nav.request_panel = None;
            crate::ui::chat::state::ChatActionsHost::close_thread(self, cx);
        }
        self.nav_request(crate::ui::home::data::NavRequest::CloseDm(ch), cx, |_, _, _| {});
        cx.notify();
    }
}

impl ReportHost for PhoenixApp {
    fn with_report<R>(f: impl FnOnce(&mut Report) -> R) -> Option<R> {
        with_modal(|m| match m {
            Some(Modal::Report(r)) => Some(f(r)),
            _ => None,
        })
    }

    fn reported_message(&self, channel: Id, message: Id) -> Option<&Message> {
        self.messages.get(&channel)?.msgs.iter().find(|m| m.id == message)
    }

    fn report_group_dm(&self, channel: Id) -> bool {
        crate::ui::dm_profile_panel::is_group_dm(self, channel)
    }

    fn report_name(&self, name: SharedString, user: Option<&User>, size: f32, in_guild: bool, gradient: Option<[u32; 3]>) -> AnyElement {
        crate::fonts::role_name_text(name, user, size, in_guild, gradient, false)
    }


    fn is_blocked(&self, user: Id) -> bool {
        self.nav.is_blocked(user)
    }

    fn is_ignored(&self, user: Id) -> bool {
        self.nav.is_ignored(user) || crate::actions::user::is_ignored(user)
    }

    fn block_user(&mut self, user: Id, cx: &mut Context<Self>) {
        self.relationship_action(user, crate::ui::home::data::RelAction::Block, cx);
    }

    fn mute_dm(&mut self, dm: Id, cx: &mut Context<Self>) {
        self.apply_nav_mute(None, Some(dm), true, None, cx);
    }

    fn open_privacy_settings(&mut self, cx: &mut Context<Self>) {
        crate::ui::settings::open(self, cx);
        if let Some(s) = self.settings.as_mut() {
            s.page = crate::ui::settings::Page::PrivacySafety;
        }
    }

    fn report_go(&mut self, label: String, node: u64, cx: &mut Context<Self>) {
        self.report_go_inner(label, node, cx);
    }

    fn report_submit(&mut self, cx: &mut Context<Self>) {
        self.report_submit_inner(cx);
    }
}
