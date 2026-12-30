pub use phoenix_forum_ui::backdrop;
pub mod add_server;
pub use phoenix_ui_kit::bidi;
pub mod guild_template;
pub mod a11y;
pub mod region;
pub use phoenix_modals_ui::save_batch;
pub use phoenix_ui_kit::unsaved;
pub use phoenix_ui_kit::spinner;
pub mod boot;
pub use phoenix_nav_ui::guild_badge;
pub mod join_flow;
pub mod member_application;
pub mod autocomplete;
pub mod avatar_deco;
pub mod mobile_status;
pub use phoenix_theme::profile_theme;
pub mod profile_games;
pub mod profile_board;
pub mod profile_bot;
pub mod profile_roles;
pub mod profile_wishlist;
pub mod call_activity;
pub mod call_popout;
pub mod game_overlay;
pub mod call_menus;
pub mod call_toasts;
pub mod call_layout;
pub mod call_view;
pub mod incoming_call;
pub mod dm_call;
pub mod pip;
pub use phoenix_nav_ui::channel_dnd;
pub mod chat;
pub mod code_copy;
pub mod components;
pub mod community;
pub mod guide;
pub use phoenix_forum_ui::events;
pub use phoenix_ui_kit::focus_ring;
pub mod favorites;
pub mod forum;
pub mod group_dm;
pub mod inbox;
pub use phoenix_inbox_ui::inbox_unreads;
pub use phoenix_ui_kit::context_menu;
pub use phoenix_ui_kit::controls;
pub mod guild_menu;
pub mod home;
pub mod locale_inputs;
pub mod invite;
pub mod image_viewer;
pub mod login;
pub mod login_appeal;
pub mod login_gate;
pub mod login_mfa;
pub mod settings;
pub mod easter;
pub mod extra_menus;
pub mod members;
pub mod mod_view;
pub mod activity_traits;
pub mod nameplate;
pub mod profile_fx;
pub use phoenix_ui_kit::modal;
pub mod pickers;
pub mod modals;
pub mod profile;
pub mod tag_popout;
pub mod dm_profile_panel;
pub use phoenix_chat_ui::avatar_color;
pub use phoenix_ui_kit::squircle;
pub mod stage;
pub mod fade_image;
pub use phoenix_profile_ui::profile_bg;
pub mod profile_note;
pub mod profile_voice;
pub mod profile_toolbar;
pub mod shop_look;
pub mod quest_bar;
pub mod quest_modals;
pub mod profile_bio;
pub use phoenix_nav_ui::rail_dnd;
pub mod search;
pub mod search_filters;
pub mod search_query;
pub mod server_bar;
pub mod server_pages;
pub mod sidebar;
pub use phoenix_nav_ui::sidebar_resize;
pub use phoenix_nav_ui::thread_more;
pub use phoenix_forum_ui::thread_resize;
pub mod states;
pub use phoenix_ui_kit::popout_motion;
pub use phoenix_ui_kit::hover_icon;
pub mod status_picker;
pub use phoenix_ui_kit::status_svg;
pub mod blob_mask;
pub mod role_dot;
pub mod role_gradient;
pub mod switcher;
pub mod nav_menus;
pub use phoenix_forum_ui::thread_menu;
pub mod thread_create;
pub mod title_bar;
pub use phoenix_shell_ui::window_chrome;
pub use phoenix_ui_kit::tooltip;
pub mod wave;
pub mod channel_unread_bar;
pub mod user_menu;
pub mod view_as;
pub mod voice_effects;
pub use phoenix_chat_ui::burst;
pub mod test_mode;
pub mod voice_elsewhere;
pub mod no_input;
pub mod game_mention;
pub mod camera_preview;
pub mod device_suggest;
pub mod safety_detail;
pub mod voice_panel;
pub mod go_live;
pub mod voice_row;
pub mod boost_layer;
pub mod app_profile;
#[cfg(test)]
mod app_profile_tests;
pub mod discovery;
pub mod quests_page;
pub mod shop_page;
#[cfg(test)]
mod shop_page_tests;
pub mod emoji_text;
pub use phoenix_modals_ui::file_pick;
pub use phoenix_shell_ui::shake;

use gpui::{Div, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};

use crate::{
    model::{Presence, User},
    theme::presence_color,
};

pub use phoenix_ui_kit::icon::icon;
pub use phoenix_nav_ui::channel_list::badge;
pub use phoenix_shell_ui::widgets::{icon_button, typing_cutout_colored, typing_dot_frame, typing_geometry};

pub use phoenix_ui_kit::avatar::{
    avatar, avatar_cdn, avatar_hover, avatar_ref, avatar_with_status, avatar_with_status_deco, avatar_with_status_deco_hover, avatar_with_status_overlay, avatar_with_status_speaking, status_dot, TypingGeometry,
};

pub fn avatar_typing(user: Option<&User>, size: f32, p: Presence, deco: Option<SharedString>) -> Div {
    typing_cutout(
        div().relative().size(px(size)).child(avatar_hover(user, size, false)).when_some(deco, |d, src| d.child(avatar_deco::layer(src, size))),
        size,
        p,
    )
}

pub fn typing_cutout(content: impl IntoElement, size: f32, p: Presence) -> Div {
    typing_cutout_colored(content, size, presence_color(p))
}
