use gpui::Context;
use phoenix_api::rest::collectibles::LookSku;

use crate::app::PhoenixApp;
use crate::model::Id;
use crate::ui::home::data::RelationshipKind;
use crate::ui::modals::Modal;
use phoenix_shop_ui::buy::{self, State};
pub use phoenix_shop_ui::host::ShopHost;
pub use phoenix_shop_ui::model::*;
pub use phoenix_shop_ui::page::*;

pub fn wishlist_write(sku: u64, current: Option<&crate::ui::profile_wishlist::WishItem>) -> crate::actions::guard::GuardedWrite {
    let sku = sku.to_string();
    match current {
        Some(it) => crate::actions::guard::GuardedWrite::wishlist_remove_sku(&it.wishlist, &sku),
        None => crate::actions::guard::GuardedWrite::wishlist_add_sku(&sku),
    }
}

impl PhoenixApp {
    pub fn open_shop_product(&mut self, l: LookSku, cx: &mut Context<Self>) {
        crate::ui::extra_menus::close();
        self.people.modal = None;
        self.people.popout = None;
        crate::ui::modals::simple(l, phoenix_shop_ui::pdp::render).open(None);
        cx.notify();
    }
}

impl ShopHost for PhoenixApp {
    fn shop_visible(&self) -> bool {
        self.sel.guild.is_none() && self.nav.home == crate::ui::home::data::HomeView::Shop
    }

    fn open_shop_product(&mut self, look: LookSku, cx: &mut Context<Self>) {
        PhoenixApp::open_shop_product(self, look, cx);
    }

    fn open_game_product(&mut self, product: phoenix_shop_ui::game_pdp::Product, cx: &mut Context<Self>) {
        crate::ui::extra_menus::close();
        self.people.popout = None;
        phoenix_shop_ui::game_pdp::reset();
        crate::ui::modals::simple(product, phoenix_shop_ui::game_pdp::render).open(None);
        cx.notify();
    }

    fn product_video(key: gpui::SharedString, src: gpui::SharedString, poster: gpui::SharedString, muted: bool, opening: u64, cx: &gpui::App) -> Option<gpui::AnyElement> {
        use phoenix_chat_ui::video_player as player;
        player::supported().then(|| player::showcase(key, src, poster, muted, opening, cx))
    }

    fn open_shop_purchase(&mut self, look: LookSku, gift: bool, cx: &mut Context<Self>) {
        crate::ui::extra_menus::close();
        self.people.popout = None;
        crate::actions::open_modal(Modal::ShopPurchase(Box::new(State { look, gift, recipient: None, step: buy::first_step(gift) })), None);
        cx.notify();
    }

    fn write_wish(&mut self, sku: u64, current: Option<&crate::ui::profile_wishlist::WishItem>, cx: &mut Context<Self>) {
        self.blocked_write(wishlist_write(sku, current), cx);
    }

    fn confirm_shop_purchase(&mut self, cx: &mut Context<Self>) {
        let premium = self.backend.has_premium();
        let balance = orbs_balance(self, cx);
        let mut write = None;
        <Self as ShopHost>::edit_purchase(|st| {
            if buy::can_confirm(st) {
                write = buy::charge(&st.look, premium, balance).map(|(amount, cur)| crate::actions::guard::GuardedWrite::sku_purchase(st.look.sku, st.gift, amount, &cur));
            }
        });
        if let Some(w) = write {
            self.blocked_write(w, cx);
        }
    }

    fn edit_purchase(f: impl FnOnce(&mut State)) {
        crate::actions::with_modal(|m| {
            if let Some(Modal::ShopPurchase(st)) = m {
                f(st);
            }
        });
    }

    fn shop_friends(&self) -> Vec<Id> {
        self.nav.relationships.iter().filter(|r| r.kind == RelationshipKind::Friend).map(|r| r.user).collect()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn card_heart_adds_or_removes_through_the_guard() {
        let add = super::wishlist_write(42, None);
        assert_eq!((add.method.as_str(), add.path.as_str()), ("POST", "/users/@me/wishlist/items"));
        let it = crate::ui::profile_wishlist::WishItem { sku: "42".into(), wishlist: "9".into(), ..Default::default() };
        let rm = super::wishlist_write(42, Some(&it));
        assert_eq!((rm.method.as_str(), rm.path.as_str()), ("DELETE", "/users/@me/wishlists/9/items/42"));
        assert!(!crate::actions::guard::read_only_write(&rm) && !crate::actions::guard::read_only_write(&add));
    }
}
