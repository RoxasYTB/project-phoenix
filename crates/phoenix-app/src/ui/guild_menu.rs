use crate::theme::z;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::{app::PhoenixApp, model::Id};

pub fn render(app: &PhoenixApp, guild: Id, top: f32, cx: &mut Context<PhoenixApp>) -> AnyElement {
    let items = crate::ui::nav_menus::guild_dropdown(app, guild, cx);
    render_items(items, top, cx)
}

pub fn render_favorites(app: &PhoenixApp, top: f32, cx: &mut Context<PhoenixApp>) -> AnyElement {
    let items = phoenix_menus_ui::nav_build::NavBuildHost::favorites_items(app, &cx.entity());
    render_items(items, top, cx)
}

fn render_items(items: Vec<crate::ui::context_menu::MenuItem>, top: f32, cx: &mut Context<PhoenixApp>) -> AnyElement {
    let e = cx.entity();
    let dismiss: crate::ui::context_menu::Dismiss = std::rc::Rc::new(move |_, cx| {
        e.update(cx, |a, cx| {
            a.nav.guild_menu = false;
            cx.notify();
        })
    });
    let menu = div()
        .id("guild-menu-backdrop")
        .absolute()
        .inset_0()
        .on_click(cx.listener(|a, _, _, cx| {
            a.nav.guild_menu = false;
            cx.notify();
        }))
        .child(outside_click_watch(cx))
        .child(
            div().absolute().top(px(top)).left_0().right_0().flex().justify_center().child(
                div()
                    .w(z(220.))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(crate::ui::context_menu::panel("guild-menu", items, dismiss)),
            ),
        );
    gpui::deferred(menu).with_priority(1).into_any_element()
}

fn outside_click_watch(cx: &mut Context<PhoenixApp>) -> impl IntoElement {
    let weak = cx.entity().downgrade();
    gpui::canvas(
        |b: gpui::Bounds<gpui::Pixels>, _, _| b,
        move |sidebar, _, window, _| {
            let weak = weak.clone();
            phoenix_ui_kit::context_menu::note_view_height(window);
            window.on_mouse_event(move |ev: &gpui::MouseDownEvent, phase, _, cx| {
                if phase != gpui::DispatchPhase::Bubble {
                    return;
                }
                let _ = weak.update(cx, |a, cx| {
                    if phoenix_nav_ui::header_menu::closes_on_mouse_down(a.nav.guild_menu, sidebar, ev.position) {
                        a.nav.guild_menu = false;
                        cx.notify();
                    }
                });
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
