use gpui::{AnyElement, Context, Window};
use phoenix_api::rest::collectibles::LookSku;
use phoenix_backend::types::wishlist::WishItem;
use phoenix_host::AppHost;

pub trait ShopHost: AppHost + phoenix_host::SharedHost {
    fn shop_visible(&self) -> bool;
    fn open_shop_product(&mut self, look: LookSku, cx: &mut Context<Self>);
    fn open_shop_purchase(&mut self, look: LookSku, gift: bool, cx: &mut Context<Self>);
    fn write_wish(&mut self, sku: u64, current: Option<&WishItem>, cx: &mut Context<Self>);
    fn confirm_shop_purchase(&mut self, cx: &mut Context<Self>);
    fn edit_purchase(f: impl FnOnce(&mut crate::buy::State));
    fn open_game_product(&mut self, product: crate::game_pdp::Product, cx: &mut Context<Self>);
    fn shop_friends(&self) -> Vec<phoenix_model::Id>;
    fn product_video(key: gpui::SharedString, src: gpui::SharedString, poster: gpui::SharedString, muted: bool, opening: u64, cx: &gpui::App) -> Option<AnyElement>;
}

pub trait QuestHost: ShopHost {
    fn run_quest_cta(&mut self, cta: &crate::quests::Cta, cx: &mut Context<Self>);
    fn open_quest_menu(quest: crate::quests::Quest, at: gpui::Point<gpui::Pixels>, window: &mut Window);
    fn verified_check_badge() -> AnyElement;
    fn quest_enroll(&mut self, id: u64, location: u8, cx: &mut Context<Self>);
    fn quest_claim(&mut self, id: u64, location: u8, cx: &mut Context<Self>);
    fn quest_video_player(key: gpui::SharedString, src: gpui::SharedString, poster: gpui::SharedString, portrait: bool, width: f32, cx: &gpui::App) -> Option<AnyElement>;
    fn open_quest_bar_menu(quest: crate::quests::Quest, at: gpui::Point<gpui::Pixels>, window: &mut Window);
    fn quest_bar_menu_open() -> bool;
    fn close_quest_modal();
}
