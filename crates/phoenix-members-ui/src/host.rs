use gpui::{AnyElement, App, Context, Div, ElementId, Entity, Pixels, Point, SharedString, Window};
use phoenix_backend::{role_gradient::RoleGradient, types::{commands::InventoryEntry, presence::ListEntry}};
use phoenix_host::AppHost;
use phoenix_model::{Id, Member, User};

pub trait MembersHost: AppHost + phoenix_host::SharedHost {

    fn member_in(&self, guild: Id, user: Id) -> Option<&Member>;
    fn member_role_style(&self, guild: Id, member: &Member) -> (Option<u32>, Option<RoleGradient>);
    fn list_entries(&self, guild: Id) -> Option<&[ListEntry]>;
    fn fallback_row(&self, entity: &Entity<Self>, guild: Id, ix: usize) -> AnyElement;
    fn refresh_feed(entity: &Entity<Self>, cx: &mut App);
    fn popout_user(&self) -> Option<Id>;
    fn member_typing(&self, user: Id, offline: bool) -> bool;
    fn in_voice(&self, guild: Option<Id>, user: Id) -> bool;
    fn nav_activity(&self, user: Id) -> Option<SharedString>;
    fn feed_cards(&self, guild: Id) -> Vec<InventoryEntry>;
    fn activity_feed_shown(&self, guild: Id) -> bool;
    fn now_secs() -> i64;
    fn ago(created: i64, now: i64) -> SharedString;

    fn note_row_anchor(user: Id, bounds: gpui::Bounds<Pixels>);
    fn notify_members(entity: &Entity<Self>, cx: &mut App);
    fn remeasure_members(&mut self);
    fn deco_source(user: Option<&User>, key: Option<u64>) -> Option<SharedString>;
    fn deco_plays(key: u64) -> bool;
    fn deco_hovered(key: u64) -> bool;
    fn tag_chip(chip: Div, id: ElementId, guild: Option<Id>, tag: &(SharedString, Option<SharedString>), entity: Entity<Self>) -> AnyElement;
    fn role_name_text(name: SharedString, user: Option<&User>, size: f32, in_guild: bool, gradient: Option<RoleGradient>, moving: bool) -> AnyElement;
    fn name_text(name: SharedString, user: Option<&User>, size: f32, gradient: Option<RoleGradient>) -> AnyElement;

    fn open_member_profile(&mut self, user: Id, guild: Option<Id>, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>);
    fn insert_member_mention(&mut self, user: Id, window: &mut Window, cx: &mut Context<Self>);
    fn open_user_menu(user: Id, guild: Option<Id>, at: Point<Pixels>, window: &mut Window);
    fn open_activity_menu(at: Point<Pixels>, window: &mut Window);
    fn open_feed_card_menu(user: Id, app: Option<Id>, at: Point<Pixels>, window: &mut Window);
}
