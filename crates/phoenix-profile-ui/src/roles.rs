use gpui::{Context, Div, ParentElement, Pixels, Point, SharedString, Styled, Window, div, img, prelude::*, px};

use phoenix_host::AppHost;
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, role_color, tok, z};
use phoenix_ui_kit::tag::Tag as _;

use crate::parts::{FULL_ROLE_ROW_W, ROLE_ROW_W, role_pill_w, roles_fit};

pub trait RolesHost: AppHost {
    fn ui_font() -> &'static str;
    fn role_removable(&self, guild: Id, target: Id, role: &phoenix_model::Role) -> bool;
    fn can_manage_roles(&self, guild: Id) -> bool;
    fn member_role_ids(&self, guild: Id, user: Id) -> Vec<Id>;
    fn guild_roles(&self, guild: Id) -> Option<&[phoenix_model::Role]>;
    fn add_profile_role(&mut self, guild: Id, user: Id, role: &phoenix_model::Role, cx: &mut Context<Self>);
    fn remove_profile_role(&mut self, guild: Id, user: Id, role: &phoenix_model::Role, cx: &mut Context<Self>);
    fn open_role_menu(role: Id, pos: Point<Pixels>, window: &mut Window);
}

thread_local! {
    static ROLES_EXPANDED: std::cell::RefCell<std::collections::HashSet<Id>> = std::cell::RefCell::new(std::collections::HashSet::new());
}

fn role_circle(r: &phoenix_model::Role) -> Div {
    role_dot(r).mx(z(4.))
}


fn role_text_w<H: RolesHost>(cx: &gpui::App, s: &str) -> f32 {
    let ts = cx.text_system();
    let id = ts.resolve_font(&gpui::font(H::ui_font()));
    s.chars().map(|ch| ts.advance(id, px(12.), ch).map(|a| f32::from(a.width)).unwrap_or(0.)).sum()
}

pub fn role_dot(r: &phoenix_model::Role) -> Div {
    let dot = div().size(z(12.)).flex_none();
    let Some([a, b, t]) = phoenix_backend::role_gradient::get(r.id) else {
        return dot.rounded_full().bg(role_color(r.color.or(Some(0x99AAB5))));
    };
    let rgb = |v: u32| gpui::Hsla::from(gpui::rgb(v));
    let disc = |from: u32, to: u32, lo: f32, hi: f32| {
        div().size(z(12.)).flex_none().rounded_full().bg(gpui::linear_gradient(90., gpui::linear_color_stop(rgb(from), lo), gpui::linear_color_stop(rgb(to), hi)))
    };
    dot.flex()
        .child(div().w(z(6.)).h_full().overflow_hidden().child(disc(a, b, 0., 0.5)))
        .child(div().w(z(6.)).h_full().overflow_hidden().child(div().ml(z(-6.)).child(disc(b, t, 0.5, 1.))))
}

pub fn roles_block<H: RolesHost>(app: &H, guild: Option<Id>, uid: Id, roles: Vec<phoenix_model::Role>, all: bool, cx: &mut Context<H>) -> Div {
    let entity = cx.entity();
    let removable: Vec<bool> = roles.iter().map(|r| guild.is_some_and(|g| app.role_removable(g, uid, r))).collect();
    let widths: Vec<f32> = roles
        .iter()
        .zip(&removable)
        .map(|(r, rm)| role_pill_w(role_text_w::<H>(cx, &r.name), r, *rm))
        .collect();
    let expanded = ROLES_EXPANDED.with(|e| e.borrow().contains(&uid));
    let total = roles.len();
    let can_add = guild.is_some_and(|g| app.can_manage_roles(g));
    let add_w = if can_add { 28. } else { 0. };
    let expand_w = 2. + 6. + 8. + role_text_w::<H>(cx, &format!("+{total}")) + 4.;
    let second_row = (ROLE_ROW_W - expand_w - add_w).max(60.);
    let (shown, row2) = if expanded || all { (total, total) } else { roles_fit(&widths, second_row) };
    let toggle = (!all && (shown < total || expanded)).then(|| {
        let label = if expanded { phoenix_i18n::t!("profile.roles_collapse") } else { phoenix_i18n::t!("profile.roles_view_all") };
        div()
            .id(("profile-roles-toggle", uid.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .min_h(z(24.))
            .min_w(z(24.))
            .when(expanded, |d| d.px(z(4.)))
            .when(!expanded, |d| d.pl(z(6.)).pr(z(8.)))
            .rounded(z(8.))
            .border_1()
            .border_color(c(tok(idx::USER_PROFILE_BORDER)))
            .text_size(z(12.))
            .line_height(z(16.))
            .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
            .cursor_pointer()
            .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))).text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER))))
            .tooltip(phoenix_ui_kit::tooltip::tip(label))
            .on_click(move |_, w, cx| {
                cx.stop_propagation();
                ROLES_EXPANDED.with(|e| {
                    let mut e = e.borrow_mut();
                    if !e.remove(&uid) {
                        e.insert(uid);
                    }
                });
                w.refresh();
            })
            .map(|d| {
                if expanded {
                    d.child(gpui::svg().path(phoenix_theme::icons::path("chevron-small-left")).size(z(16.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))))
                } else {
                    d.child(SharedString::from(format!("+{}", total - shown)))
                }
            })
    });
    let label = total == 0;
    let add_btn = can_add.then(|| {
        let e = entity.clone();
        div()
            .id(("profile-roles-add", uid.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(z(2.))
            .h(z(24.))
            .min_w(z(24.))
            .when(label, |d| d.pr(z(4.)))
            .rounded(z(8.))
            .cursor_pointer()
            .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
            .hover(|s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER))))
            .relative()
            .when(!label, |d| d.tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("profile.add_role"))))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                if let Some(g) = guild {
                    e.update(cx, |_, cx| crate::role_picker::open(g, uid, window, cx));
                }
            })
            .child(
                gpui::canvas(|b, w, _| crate::role_picker::note_anchor(b, w.viewport_size()), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .group("profile-roles-add")
            .child(
                gpui::svg()
                    .path(phoenix_theme::icons::path("plus-small"))
                    .size(z(18.))
                    .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
                    .group_hover("profile-roles-add", |s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER)))),
            )
            .when(label, |d| d.child(div().text_size(z(12.)).line_height(z(16.)).child(phoenix_i18n::t!("profile.add_role"))))
    });
    let dev = app.synced().developer_mode;
    div().mt(z(2.)).flex().flex_wrap().gap(z(4.)).node("list", || "profile-roles".into()).children(roles.into_iter().take(shown).enumerate().map(|(i, r)| {
        let cap = if all { FULL_ROLE_ROW_W } else if !expanded && shown < total && i >= row2 { second_row } else { ROLE_ROW_W };
        let clipped = widths.get(i).is_some_and(|w| *w > cap);
        let remove = guild.filter(|g| app.role_removable(*g, uid, &r)).map(|g| {
            let e = entity.clone();
            let role = r.clone();
            let group = SharedString::from(format!("profile-role-remove-{}", r.id.0));
            div()
                .id(("profile-role-remove", r.id.0))
                .group(group.clone())
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(z(24.))
                .my(z(-1.))
                .mr(z(-1.))
                .rounded(z(4.))
                .cursor_pointer()
                .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("profile.remove_role")))
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    e.update(cx, |a, cx| a.remove_profile_role(g, uid, &role, cx));
                })
                .child(
                    gpui::svg()
                        .path(phoenix_theme::icons::path("close-small"))
                        .size(z(12.))
                        .text_color(c(tok(idx::ICON_SUBTLE)))
                        .group_hover(group, |s| s.text_color(c(tok(idx::ICON_STRONG)))),
                )
        });
        div()
            .flex()
            .items_center()
            .min_h(z(24.))
            .max_w(z(cap))
            .pl(z(2.))
            .when(remove.is_none(), |d| d.pr(z(8.)))
            .rounded(z(8.))
            .border_1()
            .border_color(c(tok(idx::USER_PROFILE_BORDER)))
            .text_size(z(12.))
            .line_height(z(16.))
            .text_color(c(tok(idx::TEXT_DEFAULT)))
            .node_opt("badge", phoenix_ui_kit::tag::seq("profile-role-pill"))
            .when(dev, |d| {
                let role = r.id;
                d.on_mouse_down(gpui::MouseButton::Right, move |ev, w, cx| {
                    cx.stop_propagation();
                    H::open_role_menu(role, ev.position, w)
                })
            })
            .child(role_circle(&r))
            .when(r.connection, |d| {
                d.child(gpui::svg().path(phoenix_theme::icons::path("link")).size(z(12.)).mr(z(4.)).flex_none().text_color(c(tok(idx::ICON_DEFAULT))))
            })
            .child(div().min_w_0().text_ellipsis().whitespace_nowrap().overflow_hidden().child(r.name.clone()))
            .when_some(r.icon.clone(), |d, u| {
                d.child(div().flex_none().ml(z(4.)).child(img(u).size(z(12.)).object_fit(gpui::ObjectFit::Contain)))
            })
            .children(remove)
            .when(clipped, |d| {
                use phoenix_ui_kit::tooltip::Tipped as _;
                d.relative().tip(r.name.clone())
            })
    })).children(toggle).children(add_btn).children(can_add.then(|| crate::role_picker::render(app, uid, cx)).flatten())
}
