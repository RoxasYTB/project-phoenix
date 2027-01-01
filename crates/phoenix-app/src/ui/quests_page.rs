use gpui::{AnyElement, App, Context, Pixels, Point, SharedString, Window};

use crate::app::PhoenixApp;
pub use phoenix_shop_ui::host::QuestHost;
pub use phoenix_shop_ui::quests::*;

impl QuestHost for PhoenixApp {
    fn run_quest_cta(&mut self, cta: &Cta, cx: &mut Context<Self>) {
        match cta {
            Cta::Enroll(id) => self.quest_enroll(*id, QUEST_HOME_DESKTOP, cx),
            Cta::Claim(id) => self.quest_claim(*id, QUEST_HOME_DESKTOP, cx),
            Cta::Open(url) => cx.open_url(url),
            Cta::Preview(l) => self.stub(l, cx),
            Cta::Video { quest: id, enroll } => {
                if *enroll {
                    self.quest_enroll(*id, QUEST_HOME_DESKTOP, cx);
                }
                if let Some(q) = quest(*id) {
                    self.open_quest_video(q, cx);
                }
            }
        }
    }

    fn open_quest_menu(quest: Quest, at: Point<Pixels>, window: &mut Window) {
        crate::ui::extra_menus::open(crate::ui::extra_menus::Target::QuestMore(Box::new(quest)), at, window);
    }

    fn verified_check_badge() -> AnyElement {
        crate::ui::discovery::verified_check_badge()
    }

    fn quest_enroll(&mut self, id: u64, location: u8, cx: &mut Context<Self>) {
        let fut = self.backend.quest_write(crate::actions::guard::GuardedWrite::quest_enroll(id, location));
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |a, cx| match res {
                Ok(status) => {
                    set_status(&status);
                    cx.notify();
                }
                Err(_) => a.parity_toast(crate::t!("acct.blocked"), cx),
            });
        })
        .detach();
    }

    fn quest_claim(&mut self, id: u64, location: u8, cx: &mut Context<Self>) {
        if !begin_claim(id) {
            return;
        }
        let fut = self.backend.quest_write(crate::actions::guard::GuardedWrite::quest_claim(id, location));
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            end_claim(id);
            let _ = this.update(cx, |a, cx| match res {
                Ok(reply) => {
                    if !claim_reply(id, &reply) {
                        a.parity_toast(crate::t!("login_mfa.error_generic"), cx);
                    }
                    cx.notify();
                }
                Err(_) => a.parity_toast(crate::t!("acct.blocked"), cx),
            });
        })
        .detach();
    }

    fn quest_video_player(key: SharedString, src: SharedString, poster: SharedString, portrait: bool, width: f32, cx: &App) -> Option<AnyElement> {
        use phoenix_chat_ui::video_player as player;
        player::supported().then(|| player::attachment(player::Spec { key, src, poster, layout: player::Layout::Single, portrait, width, radius: 0., viewer: None }, cx))
    }

    fn open_quest_bar_menu(quest: Quest, at: Point<Pixels>, window: &mut Window) {
        crate::ui::extra_menus::open(crate::ui::extra_menus::Target::QuestBarMore(Box::new(quest)), at, window);
    }

    fn quest_bar_menu_open() -> bool {
        matches!(crate::ui::extra_menus::opened(), Some(crate::ui::extra_menus::Target::QuestBarMore(_)))
    }

    fn close_quest_modal() {
        crate::actions::close_modal();
    }
}
