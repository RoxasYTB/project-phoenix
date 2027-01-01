use gpui::{AnyElement, Context, IntoElement, SharedString, div, prelude::*};
use phoenix_api::rest::experiments::{AGE_GATE_INVITE, apex, bucket};
use phoenix_backend::types::account::AccountInfo;
use phoenix_login_ui::register::AGE_GATE_ARTICLE;
use phoenix_ui_kit::controls::{BtnKind, button};

use super::{Modal, accept_invite};
use crate::{
    actions::{close_modal, open_modal, with_modal},
    app::PhoenixApp,
    model::Id,
};

const WIDTH: f32 = 440.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    Adults,
    Birthday,
    Pass,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgeGroup {
    Adult,
    Teen,
    Unverified,
}

pub enum Resume {
    Embed { code: String, nsfw_level: u8, guild: Option<Id>, channel: Option<Id> },
    Window(Box<accept_invite::State>),
}

struct Prompt {
    resume: Option<Resume>,
}

pub fn gate(nsfw_level: u8, from_chat: bool, account: &AccountInfo, experiment: bool) -> Gate {
    if !matches!(nsfw_level, 1 | 3) {
        Gate::Pass
    } else if account.age_gated && experiment {
        Gate::Adults
    } else if from_chat && account.recent && account.adult.is_none() {
        Gate::Birthday
    } else {
        Gate::Pass
    }
}

pub fn current_gate(nsfw_level: u8, from_chat: bool) -> Gate {
    let experiment = bucket(&apex(), AGE_GATE_INVITE) == 1;
    gate(nsfw_level, from_chat, &crate::ui::settings::account::info(), experiment)
}

pub fn age_group(status: Option<u32>) -> AgeGroup {
    match status {
        Some(3 | 4) => AgeGroup::Adult,
        Some(2 | 5) => AgeGroup::Teen,
        _ => AgeGroup::Unverified,
    }
}

pub fn open(resume: Resume) {
    super::simple(Prompt { resume: Some(resume) }, render).exposed().open(None);
}

fn update<R>(f: impl FnOnce(&mut Prompt) -> R) -> Option<R> {
    with_modal(|m| match m {
        Some(Modal::View(v)) => v.state()?.downcast_mut::<Prompt>().map(f),
        _ => None,
    })
}

#[cfg(test)]
pub fn is_open() -> bool {
    update(|_| ()).is_some()
}

fn take() -> Option<Resume> {
    let resume = update(|p| p.resume.take()).flatten()?;
    close_modal();
    Some(resume)
}

pub fn confirm(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    if age_group(crate::ui::settings::account::info().age_status) != AgeGroup::Adult {
        cx.open_url(AGE_GATE_ARTICLE);
        back(app, cx);
        return;
    }
    match take() {
        Some(Resume::Embed { code, nsfw_level, guild, channel }) => {
            app.join_embed_invite(code, nsfw_level, guild, channel, cx);
        }
        Some(Resume::Window(s)) => {
            open_modal(Modal::AcceptInvite(s), None);
            accept_invite::accept(app, true, cx);
        }
        None => {}
    }
    cx.notify();
}

pub fn back(_: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    if let Some(Resume::Window(s)) = take() {
        open_modal(Modal::AcceptInvite(s), None);
    }
    cx.notify();
}

pub fn escape(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) -> bool {
    let open = update(|_| ()).is_some();
    if open {
        back(app, cx);
    }
    open
}

fn render(_: &PhoenixApp, _: &Prompt, cx: &mut Context<PhoenixApp>) -> AnyElement {
    let group = age_group(crate::ui::settings::account::info().age_status);
    let (subtitle, label) = match group {
        AgeGroup::Adult => (crate::t!("invite.age.adult"), crate::t!("invite.age.continue")),
        AgeGroup::Teen => (with_help(crate::t!("invite.age.teen")), crate::t!("invite.age_help.learn")),
        AgeGroup::Unverified => (with_help(crate::t!("invite.age.unverified")), crate::t!("invite.age_help.learn")),
    };
    let teen = group == AgeGroup::Teen;
    let kinds = if teen { (BtnKind::Primary, BtnKind::Secondary) } else { (BtnKind::Secondary, BtnKind::Primary) };
    let go_back = button("invite-age-back", crate::t!("invite.age.back"), kinds.0)
        .debug_selector(|| "invite-age-back".into())
        .flex_1()
        .on_click(cx.listener(|a, _, _, cx| back(a, cx)));
    let proceed = button("invite-age-confirm", label, kinds.1)
        .debug_selector(|| "invite-age-confirm".into())
        .flex_1()
        .on_click(cx.listener(|a, _, _, cx| confirm(a, cx)));
    let row = div().flex_1().flex().gap(phoenix_theme::z(8.));
    let footer = if teen { row.child(proceed).child(go_back) } else { row.child(go_back).child(proceed) };
    let owner = cx.entity();
    let dismiss: phoenix_ui_kit::modal::Action = std::rc::Rc::new(move |_, cx| owner.update(cx, back));
    super::card_with(WIDTH, crate::t!("invite.age.title"), Some(subtitle), div().into_any_element(), Some(footer.into_any_element()), dismiss)
}

fn with_help(text: SharedString) -> SharedString {
    format!("{text} {}", crate::t!("invite.age_help.verify")).into()
}

struct Refusal {
    error: String,
}

pub fn open_refused(error: &str) {
    super::simple(Refusal { error: error.to_owned() }, render_refused).exposed().open(None);
}

#[cfg(test)]
pub fn refusal() -> Option<String> {
    with_modal(|m| match m {
        Some(Modal::View(v)) => v.state()?.downcast_ref::<Refusal>().map(|r| r.error.clone()),
        _ => None,
    })
}

pub fn learn_more(cx: &mut Context<PhoenixApp>) {
    cx.open_url(AGE_GATE_ARTICLE);
    close_modal();
    cx.notify();
}

fn render_refused(_: &PhoenixApp, r: &Refusal, cx: &mut Context<PhoenixApp>) -> AnyElement {
    let dismiss_button = button("invite-refused-back", crate::t!("invite.age.back"), BtnKind::Secondary)
        .debug_selector(|| "invite-refused-back".into())
        .flex_1()
        .on_click(cx.listener(|_, _, _, cx| {
            close_modal();
            cx.notify();
        }));
    let learn = button("invite-refused-learn", crate::t!("invite.age_help.learn"), BtnKind::Primary)
        .debug_selector(|| "invite-refused-learn".into())
        .flex_1()
        .on_click(cx.listener(|_, _, _, cx| learn_more(cx)));
    let footer = div().flex_1().flex().gap(phoenix_theme::z(8.)).child(dismiss_button).child(learn);
    let owner = cx.entity();
    let dismiss: phoenix_ui_kit::modal::Action = std::rc::Rc::new(move |_, cx| {
        owner.update(cx, |_, cx| {
            close_modal();
            cx.notify();
        })
    });
    let text = crate::t!("invite.age_help.refused", error = r.error);
    super::card_with(WIDTH, crate::t!("invite.age.title"), Some(text), div().into_any_element(), Some(footer.into_any_element()), dismiss)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_age_restricted_servers_are_gated() {
        let recent = AccountInfo { recent: true, ..Default::default() };
        assert_eq!(gate(3, true, &recent, false), Gate::Birthday);
        assert_eq!(gate(1, true, &recent, false), Gate::Birthday);
        assert_eq!(gate(0, true, &recent, true), Gate::Pass);
        assert_eq!(gate(2, true, &recent, true), Gate::Pass);
        assert_eq!(gate(3, false, &recent, false), Gate::Pass);
        assert_eq!(gate(3, true, &AccountInfo::default(), false), Gate::Pass);
        assert_eq!(gate(3, true, &AccountInfo { adult: Some(false), ..recent.clone() }, false), Gate::Pass);
        let gated = AccountInfo { age_gated: true, ..recent };
        assert_eq!(gate(3, true, &gated, true), Gate::Adults);
        assert_eq!(gate(3, false, &gated, true), Gate::Adults);
        assert_eq!(gate(3, false, &gated, false), Gate::Pass);
        assert_eq!([Some(3), Some(5), Some(1), None].map(age_group), [AgeGroup::Adult, AgeGroup::Teen, AgeGroup::Unverified, AgeGroup::Unverified]);
    }
}
