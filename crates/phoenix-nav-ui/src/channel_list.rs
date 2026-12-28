use gpui::{AnyElement, App, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};
use phoenix_backend::state::lists::SidebarRow;
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{c, generated::idx, space, tok, z};
use phoenix_ui_kit::icon::{Icon, icon};
pub use phoenix_ui_kit::count_badge::badge;

pub const ROW_RADIUS: f32 = 8.;

pub fn t(i: usize) -> gpui::Hsla {
    c(tok(i))
}

pub fn channel_icon(kind: ChannelKind) -> Icon {
    match kind {
        ChannelKind::Text | ChannelKind::Category => Icon::Hash,
        ChannelKind::Voice => Icon::Speaker,
        ChannelKind::Announcement => Icon::Megaphone,
        ChannelKind::Forum => Icon::Forum,
        ChannelKind::Stage => Icon::Stage,
    }
}

pub fn drop_empty_categories(rows: &[SidebarRow], collapsed: &std::collections::HashSet<Id>) -> Vec<SidebarRow> {
    rows.iter()
        .enumerate()
        .filter(|(i, r)| match r {
            SidebarRow::Category(cat) => !collapsed.contains(cat) && matches!(rows.get(i + 1), Some(SidebarRow::Channel(_))),
            _ => true,
        })
        .map(|(_, r)| *r)
        .collect()
}

#[derive(Clone)]
pub struct DraggedChannel {
    pub id: Id,
    pub name: SharedString,
}

impl gpui::Render for DraggedChannel {
    fn render(&mut self, _w: &mut gpui::Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
            .h(z(32.))
            .px(z(8.))
            .rounded(z(4.))
            .flex()
            .items_center()
            .bg(t(idx::BACKGROUND_SURFACE_HIGH))
            .text_size(z(16.))
            .line_height(z(20.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(t(idx::INTERACTIVE_TEXT_ACTIVE))
            .opacity(0.8)
            .child(self.name.clone())
    }
}

pub fn reorder_line(after: bool) -> gpui::Div {
    let line = div()
        .absolute()
        .left(z(8.))
        .right_0()
        .h(z(4.))
        .rounded(z(2.))
        .bg(t(idx::GREEN_360))
        .shadow(vec![gpui::BoxShadow {
            color: t(idx::OPACITY_BLACK_40),
            offset: gpui::point(px(0.), px(0.)),
            blur_radius: z(3.),
            spread_radius: px(0.),
            inset: false,
        }]);
    if after { line.bottom(z(-2.)) } else { line.top(z(-2.)) }
}

pub fn text_badge(label: SharedString, bg: usize, fg: usize) -> gpui::Div {
    div()
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .px(z(8.))
        .rounded_full()
        .bg(t(bg))
        .text_color(t(fg))
        .text_size(z(12.))
        .line_height(z(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(SharedString::from(label.to_uppercase()))
}

pub fn lock_icon_name(kind: ChannelKind) -> Option<&'static str> {
    Some(match kind {
        ChannelKind::Text => "text-lock",
        ChannelKind::Voice => "voice-lock",
        ChannelKind::Announcement => "announcement-lock",
        ChannelKind::Forum => "forum-lock",
        ChannelKind::Stage => "stage-lock",
        ChannelKind::Category => return None,
    })
}

pub fn channel_icon_override(kind: ChannelKind, rules: bool, locked: bool) -> Option<&'static str> {
    if rules { Some("rules-channel") } else { lock_icon_name(kind).filter(|_| locked) }
}

pub fn decorated_icon(kind: ChannelKind, special: Option<&'static str>, color: gpui::Hsla, locked: bool, nsfw: bool, bg: gpui::Hsla) -> AnyElement {
    div()
        .relative()
        .size(z(20.))
        .flex_none()
        .map(|d| match special.or_else(|| channel_icon_override(kind, false, locked && !nsfw)) {
            Some(name) => d.child(gpui::svg().path(phoenix_theme::icons::path(name)).size(z(20.)).flex_none().text_color(color)),
            None => d.child(icon(channel_icon(kind), 20., color)),
        })
        .when(nsfw, |d| {
            d.child(
                div()
                    .absolute()
                    .right(z(-3.))
                    .top(z(-3.))
                    .size(z(11.))
                    .rounded_full()
                    .bg(bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(z(9.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(color)
                    .child("!"),
            )
        })
        .into_any_element()
}

pub fn user_limit_pill(users: u32, limit: u32) -> AnyElement {
    let cell = |txt: String| {
        div()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(z(12.))
            .line_height(z(16.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(t(idx::INTERACTIVE_TEXT_DEFAULT))
            .child(txt)
    };
    let slant = gpui::canvas(
        |_, _, _| {},
        |b, _, window, _| {
            let (x, y, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.height));
            let w = f32::from(b.size.width);
            let mut pb = gpui::PathBuilder::fill();
            pb.move_to(gpui::point(gpui::px(x + w), gpui::px(y)));
            pb.line_to(gpui::point(gpui::px(x + w), gpui::px(y + h)));
            pb.line_to(gpui::point(gpui::px(x), gpui::px(y + h)));
            pb.close();
            if let Ok(p) = pb.build() {
                window.paint_path(p, t(idx::BACKGROUND_MOD_STRONG));
            }
        },
    )
    .absolute()
    .top_0()
    .left(z(-6.))
    .w(z(6.))
    .h_full();
    div()
        .flex_none()
        .ml(z(12.))
        .pr(z(4.))
        .child(
            div()
                .h(z(20.))
                .flex()
                .overflow_hidden()
                .rounded(z(phoenix_theme::generated::global::RADIUS_MD))
                .border_1()
                .border_color(t(idx::BORDER_NORMAL))
                .bg(t(idx::BACKGROUND_BASE_LOW))
                .child(cell(format!("{users:02}")).when(users < 100 && limit < 100, |d| d.w(z(28.))).px(z(4.)))
                .child(
                    cell(format!("{limit:02}"))
                        .relative()
                        .min_w(z(20.))
                        .pl(z(2.))
                        .pr(z(4.))
                        .rounded_r(z(phoenix_theme::generated::global::RADIUS_MD - 1.))
                        .bg(t(idx::BACKGROUND_MOD_STRONG))
                        .child(slant),
                ),
        )
        .into_any_element()
}

pub fn top_line(e: impl IntoElement, connected: bool) -> AnyElement {
    if connected {
        div().self_start().mt(z(4.)).h(z(space::channels_name_lh())).flex().items_center().flex_none().child(e).into_any_element()
    } else {
        e.into_any_element()
    }
}

pub fn boost_goal_max(features: &[String]) -> u32 {
    const TIER_3: u32 = 14;
    const PERKS: u32 = 3 + 3 + 3 + 5 + 3 + 2 + 3;
    let base = if features.iter().any(|f| f == "PREMIUM_TIER_3_OVERRIDE") { 0 } else { TIER_3 };
    base + PERKS
}

pub type BoostOpen = Box<dyn Fn(&mut Window, &mut App)>;
pub type BoostMenu = Box<dyn Fn(gpui::Point<gpui::Pixels>, &mut Window, &mut App)>;

pub fn boost_goal(count: u32, enabled: bool, max: u32, on_open: BoostOpen, on_menu: Option<BoostMenu>) -> Option<gpui::AnyElement> {
    if !enabled || count == 0 {
        return None;
    }
    let pct = (count as f32 / max as f32).min(1.);
    let pink = t(idx::GUILD_BOOSTING_PINK_REFRESH);
    let text = |s: SharedString| {
        div()
            .text_size(z(12.))
            .line_height(z(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(t(idx::TEXT_DEFAULT))
            .text_ellipsis()
            .child(s)
    };
    let count_text: SharedString = if count >= max {
        phoenix_i18n::t!("guild.boost_goal.count_done", n = count)
    } else {
        phoenix_i18n::t!("guild.boost_goal.count", n = count, max = max)
    };
    let key = phoenix_ui_kit::hover::key("boost-goal");
    let grow_ms = phoenix_base::prefs::motion(200).as_millis() as u64;
    Some(
        div().w_full().pl(z(8.)).pr(z(8.)).mb(z(12.)).child(phoenix_ui_kit::hover::track(
        div()
            .id("boost-goal")
            .group("boost-goal")
            .on_click(move |_, w, cx| {
                on_open(w, cx);
                w.refresh();
            })
            .when_some(on_menu, |d, menu| {
                d.on_mouse_down(gpui::MouseButton::Right, move |ev, w, cx| {
                    cx.stop_propagation();
                    menu(ev.position, w, cx);
                })
            })
            .w_full()
            .pt(z(4.))
            .px(z(4.))
            .pb(z(16.))
            .border_b_1()
            .border_color(t(idx::BORDER_SUBTLE))
            .cursor_pointer()
            .child(
                div()
                    .relative()
                    .h(z(26.))
                    .child(phoenix_ui_kit::hover::eased_fade(
                        key,
                        grow_ms,
                        phoenix_ui_kit::hover::EASE,
                        div().absolute().inset_0().rounded_full().bg(t(idx::BACKGROUND_BASE_LOW)).child(
                        div().absolute().top_0().bottom_0().left_0().w(gpui::relative(pct)).p(z(2.)).child(
                        div()
                            .size_full()
                            .rounded_full()
                            .bg(gpui::linear_gradient(
                                270.,
                                gpui::linear_color_stop(pink.opacity(0.4), 0.),
                                gpui::linear_color_stop(pink.opacity(0.1), 1.),
                            ))
                            .group_hover("boost-goal", |s| {
                                s.bg(gpui::linear_gradient(
                                    270.,
                                    gpui::linear_color_stop(pink.opacity(0.7), 0.),
                                    gpui::linear_color_stop(pink.opacity(0.25), 1.),
                                ))
                            })
                            .shadow(phoenix_ui_kit::shadow::low_shadow()),
                        ),
                        ),
                        |d, k| d.top(z(-1.3 * k)).bottom(z(-1.3 * k)).left(gpui::relative(-0.01 * k)).right(gpui::relative(-0.01 * k)),
                    ))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(z(8.))
                            .right(z(8.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(z(8.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(z(2.))
                                    .min_w_0()
                                    .child(text(phoenix_i18n::t!("guild.boost_goal.title")))
                                    .when(count >= max, |d| d.child(text("\u{1F389}".into()))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(z(2.))
                                    .flex_none()
                                    .opacity(0.7)
                                    .group_hover("boost-goal", |s| s.opacity(1.))
                                    .child(text(count_text))
                                    .child(
                                        gpui::svg()
                                            .path(phoenix_theme::icons::path("chevron-right"))
                                            .size(z(12.))
                                            .flex_none()
                                            .text_color(t(idx::TEXT_DEFAULT)),
                                    ),
                            ),
                    ),
            ),
            key,
        ))
        .into_any_element(),
    )
}

pub fn dm_row_h() -> f32 {
    [38., 42., 48.][phoenix_theme::density() as usize]
}
