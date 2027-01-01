use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, Div, SharedString};

use crate::{app::PhoenixApp, model::Id, presence::{Profile, ProfileRequestState}};

pub use phoenix_profile_ui::dm_panel::*;
use phoenix_profile_ui::dm_view::DmProfileHost;

const PROFILE_RETRY_DELAY: Duration = Duration::from_secs(30);
pub(crate) fn ensure_profile(app: &PhoenixApp, uid: Id, cx: &mut Context<PhoenixApp>) {
    ensure_profile_in(app, uid, None, cx)
}

fn profile_missing(cached: Option<Option<Id>>, guild: Option<Id>) -> bool {
    cached.is_none_or(|have| guild.is_some() && have != guild)
}

async fn read_profile<E, F>(guild: Option<Id>, fetch: impl Fn(Option<Id>) -> F) -> Option<Profile>
where
    F: std::future::Future<Output = Result<Profile, E>>,
{
    if let Ok(profile) = fetch(guild).await {
        return Some(profile);
    }
    guild?;
    let global = fetch(None).await.ok()?;
    Some(Profile { guild, main: None, ..global })
}

fn settle(cached: Option<&Profile>, guild: Option<Id>, read: Option<Profile>) -> Option<Profile> {
    if !profile_missing(cached.map(|p| p.guild), guild) {
        return None;
    }
    read.or_else(|| {
        let old = cached?;
        let global = old.main_view().unwrap_or_else(|| old.clone());
        Some(Profile { guild, main: None, nick: None, roles: Vec::new(), joined: None, ..global })
    })
}

pub(crate) fn ensure_profile_in(app: &PhoenixApp, uid: Id, guild: Option<Id>, cx: &mut Context<PhoenixApp>) {
    if !profile_missing(app.people.profiles.get(&uid).map(|p| p.guild), guild) {
        return;
    }
    {
        let mut requests = app.people.profile_requests.borrow_mut();
        match requests.get(&uid) {
            Some(ProfileRequestState::Loading) => return,
            Some(ProfileRequestState::Failed(at)) if at.elapsed() < PROFILE_RETRY_DELAY => return,
            _ => {}
        }
        requests.insert(uid, ProfileRequestState::Loading);
    }
    let owner = app.me.id;
    let backend = app.backend.clone();
    cx.spawn(async move |this, cx| {
        let read = read_profile(guild, |g| backend.user_profile(uid, g)).await;
        let failed = read.is_none();
        let _ = this.update(cx, |app, cx| {
            if app.me.id != owner || !matches!(app.people.profile_requests.borrow().get(&uid), Some(ProfileRequestState::Loading)) {
                return;
            }
            let cached = app.people.profiles.get(&uid);
            if read.is_none() && cached.is_none() {
                app.people.profile_requests.borrow_mut().insert(uid, ProfileRequestState::Failed(Instant::now()));
            } else {
                let next = settle(cached, guild, read);
                app.people.profile_requests.borrow_mut().remove(&uid);
                if let Some(next) = next {
                    app.people.profiles.insert(uid, next);
                }
            }
            cx.notify();
        });
        if failed {
            cx.background_executor().timer(PROFILE_RETRY_DELAY).await;
            let _ = this.update(cx, |app, cx| {
                if app.me.id == owner {
                    cx.notify();
                }
            });
        }
    }).detach();
}

pub(crate) fn retry_profile(app: &mut PhoenixApp, uid: Id, cx: &mut Context<PhoenixApp>) {
    if matches!(app.people.profile_requests.borrow().get(&uid), Some(ProfileRequestState::Loading)) {
        return;
    }
    app.people.profile_requests.borrow_mut().remove(&uid);
    ensure_profile(app, uid, cx);
    cx.notify();
}

pub fn render(app: &PhoenixApp, cx: &mut Context<PhoenixApp>) -> Option<AnyElement> {
    phoenix_profile_ui::dm_view::render(app, cx)
}

pub(crate) fn activity_card(app: &PhoenixApp, a: &crate::presence::Activity, n: usize, bot: bool, uid: Id, sidebar: bool, cx: &mut Context<PhoenixApp>) -> Option<AnyElement> {
    phoenix_profile_ui::dm_view::activity_card(app, a, n, bot, uid, sidebar, cx)
}

impl DmProfileHost for PhoenixApp {
    fn ensure_profile(&self, user: Id, cx: &mut Context<Self>) {
        ensure_profile(self, user, cx)
    }

    fn profile_load_failed(&self, user: Id) -> bool {
        matches!(self.people.profile_requests.borrow().get(&user), Some(ProfileRequestState::Failed(_)))
    }

    fn relationship_kind(&self, user: Id) -> Option<crate::ui::home::data::RelationshipKind> {
        self.nav.relationship(user).map(|r| r.kind)
    }

    fn is_blocked(&self, user: Id) -> bool {
        self.nav.is_blocked(user)
    }

    fn user_ignored(&self, user: Id) -> bool {
        self.nav.is_ignored(user) || crate::actions::user::is_ignored(user)
    }

    fn game_requests_from(&self, user: Id) -> Vec<Id> {
        self.nav.game_requests.iter().filter(|(u, _)| *u == user).map(|(_, a)| *a).collect()
    }

    fn answer_game_request(&mut self, user: Id, app: Id, accept: bool, cx: &mut Context<Self>) {
        let w = if accept {
            crate::actions::guard::GuardedWrite::accept_game_friend(user.0, app.0)
        } else {
            crate::actions::guard::GuardedWrite::remove_game_relationship(user.0, app.0)
        };
        self.blocked_write(w, cx);
    }

    fn panel_fx_clock(&self) -> &phoenix_profile_ui::fx::PlaybackClock {
        &self.profile_fx_clock
    }

    fn dm_banner_buttons(&self, user: Id, cx: &mut Context<Self>) -> Div {
        crate::ui::profile::banner_buttons(self, user, None, 8., cx)
    }

    fn open_activity_link(&mut self, label: SharedString, url: String, window: &mut gpui::Window, cx: &mut Context<Self>) {
        crate::ui::modals::leave_link::click(self, &label, &url, window, cx)
    }

    fn popular_commands(&self, user: Id, cx: &mut Context<Self>) -> Vec<(SharedString, SharedString, SharedString)> {
        let ids = self.people.profiles.get(&user).map(|p| p.popular_commands.clone()).unwrap_or_default();
        if ids.is_empty() {
            return Vec::new();
        }
        phoenix_chat_ui::slash_state::ensure_loaded(self, cx);
        phoenix_chat_ui::slash_state::cached_commands(self, cx)
            .into_iter()
            .filter(|c| c.kind == 1 && !c.nsfw && c.id.parse::<u64>().is_ok_and(|id| ids.contains(&Id(id))) && !top_level_subcommands(&c.raw))
            .map(|c| (c.id.into(), c.name.into(), c.description.into()))
            .collect()
    }

    fn pick_popular_command(&mut self, id: SharedString, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(cmd) = phoenix_chat_ui::slash_state::cached_commands(self, cx).into_iter().find(|c| c.id == id.as_ref()) else { return };
        phoenix_chat_ui::slash_state::fill(self, &cmd, window, cx);
        self.composer.update(cx, |s, cx| s.focus(window, cx));
    }

    fn open_wishlist_item(&mut self, owner: Id, sku: SharedString, cx: &mut Context<Self>) {
        let Ok(id) = sku.parse::<u64>() else {
            self.open_profile_modal_at(owner, phoenix_profile_ui::card::TAB_WISHLIST, cx);
            return;
        };
        let fut = self.backend.storefront_skus(vec![id]);
        cx.spawn(async move |this, cx| {
            let found = fut.await.ok().and_then(|v| v.into_iter().find(|l| l.sku == id));
            let _ = this.update(cx, |a, cx| match found {
                Some(l) => a.open_shop_product(l, cx),
                None => a.open_profile_modal_at(owner, phoenix_profile_ui::card::TAB_WISHLIST, cx),
            });
        })
        .detach();
    }
}

fn top_level_subcommands(raw: &serde_json::Value) -> bool {
    raw.get("options").and_then(serde_json::Value::as_array).is_some_and(|o| o.iter().any(|o| matches!(o.get("type").and_then(serde_json::Value::as_u64), Some(1 | 2))))
}

impl DmPanelHost for PhoenixApp {
    fn group_dm(&self, channel: Id) -> bool {
        self.channels.get(&channel).is_none_or(|c| c.guild.is_none()) && self.nav.extras.get(&channel).is_some_and(|e| e.is_group_dm())
    }

    fn friend_nick(&self, user: Id) -> Option<SharedString> {
        self.nav.relationship(user).and_then(|r| r.nickname.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cached_profile_is_read_again_only_for_another_server() {
        assert!(profile_missing(None, None));
        assert!(profile_missing(Some(None), Some(Id(1))));
        assert!(profile_missing(Some(Some(Id(2))), Some(Id(1))));
        assert!(!profile_missing(Some(Some(Id(1))), Some(Id(1))));
        assert!(!profile_missing(Some(Some(Id(1))), None));
    }

    fn read(guild: Option<Id>, global_works: bool) -> (Option<Profile>, Vec<Option<Id>>) {
        let asked = std::cell::RefCell::new(Vec::new());
        let got = futures::executor::block_on(read_profile(guild, |g| {
            asked.borrow_mut().push(g);
            std::future::ready(if g.is_none() && global_works {
                Ok(Profile { bio: "global".into(), ..Default::default() })
            } else {
                Err(())
            })
        }));
        (got, asked.into_inner())
    }

    fn other_server() -> Profile {
        let main = phoenix_backend::types::presence::MainProfile { bio: "global".into(), ..Default::default() };
        Profile { guild: Some(Id(2)), bio: "of 2".into(), nick: Some("two".into()), roles: vec![Id(9)], joined: Some(5), main: Some(Box::new(main)), ..Default::default() }
    }

    #[test]
    fn a_failed_server_read_falls_back_to_the_global_profile_at_once() {
        let (got, asked) = read(Some(Id(1)), true);
        assert_eq!(asked, vec![Some(Id(1)), None]);
        let next = settle(Some(&other_server()), Some(Id(1)), got).unwrap();
        assert_eq!((next.guild, next.bio.as_ref(), next.main.is_none()), (Some(Id(1)), "global", true));
    }

    #[test]
    fn when_both_reads_fail_another_server_cache_is_never_relabelled() {
        let (got, asked) = read(Some(Id(1)), false);
        assert!(got.is_none());
        assert_eq!(asked, vec![Some(Id(1)), None]);
        assert!(settle(None, Some(Id(1)), None).is_none());
        let next = settle(Some(&other_server()), Some(Id(1)), None).unwrap();
        assert_eq!((next.guild, next.bio.as_ref(), next.nick, next.joined), (Some(Id(1)), "global", None, None));
        assert!(next.roles.is_empty() && next.main.is_none());
        assert_eq!(read(None, false).1, vec![None]);
    }
}
