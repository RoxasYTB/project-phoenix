use std::cell::{Cell, RefCell};

use gpui::{AnyElement, Context, FontWeight, Hsla, IntoElement, ParentElement, SharedString, Styled, Window, div, img, prelude::*, rgba};

use phoenix_model::Id;
use phoenix_modals_ui::color_popout;
use phoenix_modals_ui::server_settings::{roles::GRADIENTS, section_index};
use phoenix_text::fonts::{name_paint, role_fill};
use phoenix_theme::{c, generated::idx, icons::clan_badges, tok, z};
use phoenix_ui_kit::a11y::A11yExt as _;
use phoenix_ui_kit::controls::{BtnKind, button};
use phoenix_ui_kit::tag::Tag as _;

use crate::boost_layer::BoostHost;
use crate::boost_powerups::{Powerup, ROLE_STYLES_SKU, SERVER_TAG_SKU};

const WIDTH_WITH_EXAMPLE: f32 = 850.;
const WIDTH: f32 = 480.;
const HEIGHT: f32 = 600.;
const EXAMPLE_W: f32 = 500.;
const HEART_BADGE: u32 = 7;
const SAMPLE_TAG: &str = "GGEZ";

thread_local! {
    static OPEN: RefCell<Option<String>> = const { RefCell::new(None) };
    static BADGE: Cell<u32> = const { Cell::new(HEART_BADGE) };
    static COLORS: Cell<RoleSample> = const { Cell::new(RoleSample::DEFAULT) };
}

const DEFAULT_ROLE_COLOR: u32 = 0x99AAB5;
const POPOUT_KEYS: [&str; 2] = ["perk-role-0", "perk-role-1"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoleSample {
    pub primary: u32,
    pub secondary: Option<u32>,
}

impl RoleSample {
    pub const DEFAULT: Self = Self { primary: DEFAULT_ROLE_COLOR, secondary: None };

    pub fn preset(i: usize) -> Self {
        let (_, a, b) = GRADIENTS[i % GRADIENTS.len()];
        Self { primary: a, secondary: Some(b) }
    }

    pub fn picked(self, end: usize, color: u32) -> Self {
        let secondary = self.secondary.unwrap_or(self.primary);
        match end {
            0 => Self { primary: color, secondary: Some(secondary) },
            _ => Self { primary: self.primary, secondary: Some(color) },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Inactive,
    Activated,
    TierOverride,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Footer {
    pub toggle: bool,
    pub configure: Option<&'static str>,
}

pub fn footer(sku: &str, status: Status) -> Footer {
    let section = match sku {
        SERVER_TAG_SKU => Some("menu.gs.tag"),
        ROLE_STYLES_SKU => Some("menu.gs.roles"),
        _ => None,
    };
    Footer { toggle: status != Status::TierOverride, configure: section.filter(|_| status != Status::Inactive) }
}

pub fn open(sku: &str) {
    OPEN.with(|o| *o.borrow_mut() = Some(sku.to_owned()));
    BADGE.with(|b| b.set(HEART_BADGE));
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as usize / 1000);
    COLORS.with(|c| c.set(RoleSample::preset(seed)));
}

pub fn close() {
    OPEN.with(|o| *o.borrow_mut() = None);
    if POPOUT_KEYS.iter().any(|k| color_popout::is_open(k)) {
        color_popout::close();
    }
}

pub fn opened() -> Option<String> {
    OPEN.with(|o| o.borrow().clone())
}

fn tk(i: usize) -> Hsla {
    c(tok(i))
}

fn text(size: f32, line: f32, weight: FontWeight, color: usize, s: impl Into<SharedString>) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).font_weight(weight).text_color(tk(color)).child(s.into())
}

fn face(index: usize) -> AnyElement {
    match phoenix_theme::icons::art::tag_adopt_avatars() {
        Some(a) => img(a[index].clone()).size_full().into_any_element(),
        None => div().size_full().rounded_full().bg(tk(idx::BACKGROUND_MOD_STRONG)).into_any_element(),
    }
}

fn tag_example<H: BoostHost>(cx: &mut Context<H>) -> gpui::Div {
    let selected = BADGE.with(Cell::get);
    let art = clan_badges::file(selected, None, None).map(|p| img(p).size(z(12.)).into_any_element());
    let chip = H::tag_chip(SAMPLE_TAG, art).tag(move || format!("boost-perk-chip-{selected}"));
    let message = H::tag_message_row(face(0), "Roka".into(), idx::BRAND_400, phoenix_i18n::t!("boost.pw.sample"), Some(chip.into_any_element()), true);
    let mut rows = div().flex().flex_col().gap(z(8.));
    for kinds in clan_badges::DISPLAY.chunks(5) {
        let mut row = div().flex().gap(z(8.));
        for &kind in kinds {
            row = row.child(
                div()
                    .id(("boost-perk-badge", kind as usize))
                    .tag(move || format!("boost-perk-badge-{kind}"))
                    .size(z(48.))
                    .rounded(z(4.))
                    .border_1()
                    .border_color(tk(if kind == selected { idx::BRAND_400 } else { idx::BORDER_SUBTLE }))
                    .bg(tk(idx::BACKGROUND_MOD_MUTED))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .a11y_toggle(gpui::Role::RadioButton, kind == selected, move || phoenix_i18n::t!(clan_badges::label_key(kind)))
                    .child(match clan_badges::file(kind, None, None) {
                        Some(p) => img(p).size(z(24.)).into_any_element(),
                        None => text(9., 11., FontWeight::MEDIUM, idx::TEXT_SUBTLE, phoenix_i18n::t!(clan_badges::label_key(kind))).w_full().text_center().into_any_element(),
                    })
                    .on_click(cx.listener(move |_, _, _, cx| {
                        BADGE.with(|b| b.set(kind));
                        cx.notify();
                    })),
            );
        }
        rows = rows.child(row);
    }
    div().flex().flex_col().items_center().gap(z(32.)).child(message).child(rows)
}

fn pick_color<H: BoostHost>(end: usize, window: &mut Window, cx: &mut Context<H>) {
    let now = COLORS.with(Cell::get);
    let current = if end == 0 { now.primary } else { now.secondary.unwrap_or(now.primary) };
    color_popout::toggle(
        POPOUT_KEYS[end],
        current,
        true,
        move |v, cx| {
            COLORS.with(|c| c.set(c.get().picked(end, v)));
            cx.refresh_windows();
        },
        window,
        cx,
    );
    cx.notify();
}

fn dropper<H: BoostHost>(end: usize, color: u32, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let label = move || phoenix_i18n::t!(if end == 0 { "a11y.color_primary" } else { "a11y.color_secondary" });
    div()
        .id(("boost-perk-dropper", end))
        .relative()
        .size(z(34.))
        .p(z(1.))
        .rounded_full()
        .bg(gpui::white())
        .cursor_pointer()
        .tag(move || format!("boost-perk-dropper-{end}"))
        .a11y_button(label)
        .on_click(cx.listener(move |_, _, window, cx| pick_color(end, window, cx)))
        .child(div().size_full().rounded_full().bg(gpui::rgb(color)).flex().items_center().justify_center().child(gpui::svg().path(phoenix_theme::icons::path("server/dropper")).size(z(14.)).text_color(gpui::white())))
        .children(color_popout::render(POPOUT_KEYS[end], (34., 34.)))
}

fn role_example<H: BoostHost>(cx: &mut Context<H>) -> gpui::Div {
    let colors = COLORS.with(Cell::get);
    let (a, b) = (colors.primary, colors.secondary.unwrap_or(colors.primary));
    let name = name_paint::NameText::new("Cherry".into(), z(0.), Some(role_fill([a, b, a], z(100.))));
    let message = div()
        .flex()
        .gap(z(12.))
        .child(div().size(z(40.)).flex_none().rounded_full().overflow_hidden().child(face(2)))
        .child(
            div()
                .flex()
                .flex_col()
                .child(div().flex().tag(move || format!("boost-perk-name-{a:06x}")).text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).child(name))
                .child(text(16., 20., FontWeight::MEDIUM, idx::TEXT_DEFAULT, phoenix_i18n::t!("boost.pw.sample"))),
        );
    let plain = colors == RoleSample::DEFAULT;
    let default_pill = div()
        .id("boost-perk-default-color")
        .w(z(56.))
        .h(z(72.))
        .flex_none()
        .rounded(z(8.))
        .border_2()
        .border_color(if plain { tk(idx::TEXT_STRONG) } else { gpui::transparent_black() })
        .bg(gpui::rgb(DEFAULT_ROLE_COLOR))
        .cursor_pointer()
        .tag(|| "boost-perk-default-color".into())
        .a11y_toggle(gpui::Role::RadioButton, plain, || phoenix_i18n::t!("boost.pw.default_color"))
        .on_click(cx.listener(|_, _, _, cx| {
            COLORS.with(|c| c.set(RoleSample::DEFAULT));
            cx.notify();
        }));
    let custom = div()
        .w(z(100.))
        .h(z(72.))
        .flex_none()
        .rounded(z(8.))
        .bg(gpui::linear_gradient(90., gpui::linear_color_stop(gpui::rgb(a), 0.), gpui::linear_color_stop(gpui::rgb(b), 1.)))
        .flex()
        .items_center()
        .justify_between()
        .px(z(10.))
        .child(dropper(0, a, cx))
        .child(dropper(1, b, cx));
    let mut rows = div().flex().flex_col().gap(z(8.));
    for (r, list) in GRADIENTS.chunks(6).enumerate() {
        let mut row = div().flex().gap(z(8.));
        for (n, &(label, a, b)) in list.iter().enumerate() {
            let i = r * 6 + n;
            let on = colors == RoleSample::preset(i);
            row = row.child(
                div()
                    .id(("boost-perk-gradient", i))
                    .tag(move || format!("boost-perk-gradient-{i}"))
                    .size(z(32.))
                    .rounded(z(8.))
                    .border_2()
                    .border_color(if on { tk(idx::TEXT_STRONG) } else { gpui::transparent_black() })
                    .bg(gpui::linear_gradient(180., gpui::linear_color_stop(gpui::rgb(a), 0.), gpui::linear_color_stop(gpui::rgb(b), 1.)))
                    .cursor_pointer()
                    .a11y_toggle(gpui::Role::RadioButton, on, move || label.into())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        COLORS.with(|c| c.set(RoleSample::preset(i)));
                        cx.notify();
                    })),
            );
        }
        rows = rows.child(row);
    }
    let picker = div().flex().gap(z(8.)).child(default_pill).child(custom).child(rows);
    div().flex().flex_col().items_center().gap(z(32.)).child(message).child(picker)
}

fn cooldown_label(days: u64) -> SharedString {
    if days == 1 { phoenix_i18n::t!("boost.pw.cooldown_one") } else { phoenix_i18n::t!("boost.pw.cooldown", n = days) }
}

fn gem() -> gpui::Svg {
    gpui::svg().path(phoenix_theme::icons::path("boost")).size(z(16.)).flex_none()
}

fn toggle_button<H: BoostHost>(p: &Powerup, active: bool, compact: bool, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let label = if active { phoenix_i18n::t!("boost.pw.deactivate") } else { phoenix_i18n::t!("boost.pw.activate") };
    let (kind, color) = if active { (BtnKind::Secondary, idx::CONTROL_SECONDARY_TEXT_DEFAULT) } else { (BtnKind::Primary, idx::CONTROL_PRIMARY_TEXT_DEFAULT) };
    let spoken = label.clone();
    let count = if compact { p.cost.to_string().into() } else { crate::boost_powerups::cost_label(p.cost) };
    let shown = if compact { SharedString::default() } else { format!("{label} \u{2022}").into() };
    button("boost-perk-toggle", shown, kind)
        .tag(|| "boost-perk-toggle".into())
        .a11y_button(move || spoken.clone())
        .gap(z(4.))
        .child(gem().text_color(tk(color)))
        .child(count)
        .on_click(cx.listener(move |a, _, _, cx| a.stub(&label, cx)))
}

pub fn render<H: BoostHost>(app: &H, guild: Id, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    let sku = opened()?;
    let (p, status) = crate::boost_powerups::lookup(app, guild, &sku, cx)?;
    let viewport = window.viewport_size();
    let vw = f32::from(viewport.width) / phoenix_theme::zoom();
    let vh = f32::from(viewport.height) / phoenix_theme::zoom();
    let example = match p.sku.as_str() {
        SERVER_TAG_SKU => Some(tag_example::<H>(cx)),
        ROLE_STYLES_SKU => Some(role_example::<H>(cx)),
        _ => None,
    };
    let width = if example.is_some() { WIDTH_WITH_EXAMPLE } else { WIDTH }.min(vw - 32.);
    let height = HEIGHT.min(vh - 32.);
    let art = p.animated.clone().unwrap_or_else(|| p.image.clone());
    let actions = footer(&p.sku, status);
    let active = status != Status::Inactive;
    let mut row = div().mt(z(24.)).flex().gap(z(8.));
    if actions.toggle {
        let compact = actions.configure.is_some();
        let b = toggle_button(&p, active, compact, cx);
        row = row.child(if compact { b } else { b.flex_1() });
    }
    if let Some(section) = actions.configure {
        row = row.child(
            button("boost-perk-configure", phoenix_i18n::t!("boost.pw.configure"), BtnKind::Primary)
                .tag(|| "boost-perk-configure".into())
                .flex_1()
                .on_click(cx.listener(move |a, _, _, cx| {
                    close();
                    crate::boost_layer::close();
                    a.open_server_settings(guild, section_index(section), cx);
                    cx.notify();
                })),
        );
    }
    let content = div()
        .w_full()
        .p(z(32.))
        .flex()
        .flex_col()
        .child(text(20., 24., FontWeight::SEMIBOLD, idx::TEXT_STRONG, p.title.clone()))
        .child(text(16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT, p.description.clone()).mt(z(4.)))
        .when_some(p.cooldown, |d, days| {
            d.child(
                div()
                    .mt(z(8.))
                    .flex()
                    .items_center()
                    .gap(z(4.))
                    .tag(|| "boost-perk-cooldown".into())
                    .child(gpui::svg().path(phoenix_theme::icons::path("info")).size(z(12.)).flex_none().text_color(tk(idx::TEXT_MUTED)))
                    .child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_MUTED, cooldown_label(days)).flex_1().min_w_0()),
            )
        })
        .child(row);
    let sidebar = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .when(!art.is_empty(), |d| d.child(img(SharedString::from(art)).w(z(286.)).max_h_full().object_fit(gpui::ObjectFit::Contain))),
        )
        .child(content);
    let close_btn = div()
        .id("boost-perk-close")
        .absolute()
        .top(z(16.))
        .right(z(16.))
        .size(z(32.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .tag(|| "boost-perk-close".into())
        .a11y_button(|| phoenix_i18n::t!("common.close"))
        .on_click(cx.listener(|_, _, _, cx| {
            close();
            cx.notify();
        }))
        .child(gpui::svg().path(phoenix_theme::icons::path("close-small")).size(z(24.)).text_color(tk(idx::ICON_DEFAULT)));
    Some(
        div()
            .id("boost-perk-scrim")
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x000000b3))
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|_, _, _, cx| {
                close();
                cx.notify();
            }))
            .child(
                div()
                    .id("boost-perk-modal")
                    .occlude()
                    .tag(|| "boost-perk-modal".into())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .relative()
                    .w(z(width))
                    .h(z(height))
                    .rounded(z(12.))
                    .overflow_hidden()
                    .bg(tk(idx::BACKGROUND_BASE_LOW))
                    .border_1()
                    .border_color(tk(idx::BORDER_SUBTLE))
                    .shadow_lg()
                    .flex()
                    .child(sidebar)
                    .when_some(example, |d, e| {
                        d.child(
                            div()
                                .w(z(EXAMPLE_W.min(width / 2. + 75.)))
                                .flex_none()
                                .h_full()
                                .bg(tk(idx::BACKGROUND_BASE_LOWEST))
                                .flex()
                                .items_center()
                                .justify_center()
                                .tag(|| "boost-perk-example".into())
                                .child(e),
                        )
                    })
                    .child(close_btn),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn footer_follows_the_perk_status() {
        assert_eq!(footer(SERVER_TAG_SKU, Status::Inactive), Footer { toggle: true, configure: None });
        assert_eq!(footer(SERVER_TAG_SKU, Status::Activated), Footer { toggle: true, configure: Some("menu.gs.tag") });
        assert_eq!(footer(ROLE_STYLES_SKU, Status::TierOverride), Footer { toggle: false, configure: Some("menu.gs.roles") });
        assert_eq!(footer("1479204648718958665", Status::Activated), Footer { toggle: true, configure: None });
    }

    #[test]
    fn the_modal_opens_with_the_client_defaults_and_closes() {
        BADGE.with(|b| b.set(0));
        COLORS.with(|c| c.set(RoleSample::DEFAULT));
        open(SERVER_TAG_SKU);
        assert_eq!(opened().as_deref(), Some(SERVER_TAG_SKU));
        assert_eq!(BADGE.with(Cell::get), HEART_BADGE);
        assert!((0..GRADIENTS.len()).any(|i| COLORS.with(Cell::get) == RoleSample::preset(i)));
        close();
        assert_eq!(opened(), None);
    }

    #[test]
    fn a_picked_color_replaces_one_end_of_the_sample() {
        let start = RoleSample::DEFAULT;
        assert_eq!(start.picked(0, 0x112233), RoleSample { primary: 0x112233, secondary: Some(DEFAULT_ROLE_COLOR) });
        assert_eq!(RoleSample::preset(0).picked(1, 0x112233), RoleSample { primary: 0xAA3B3B, secondary: Some(0x112233) });
    }
}
