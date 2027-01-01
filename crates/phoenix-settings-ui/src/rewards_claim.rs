use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, FontWeight, IntoElement, ObjectFit, ParentElement, SharedString, Styled, StyledImage as _, div, prelude::*};
use parking_lot::RwLock;

use phoenix_backend::backend::Backend as _;
use phoenix_backend::guard::GuardedWrite;
use phoenix_backend::types::partner_perk::{PartnerPerk, XBOX_PERK, parse};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::a11y::A11yExt as _;
use phoenix_ui_kit::controls::{self, BtnKind};

use phoenix_host::AppHost;

const LOGO: &str = "https://cdn.discordapp.com/assets/content/7ade8acce1774614eee4dbeb37b20b44fe7cb2a2b70b5107413ed7ee724e1344.png";
const ART: &str = "https://cdn.discordapp.com/assets/content/b565e9fbc877550c994314613b3d30af48001372642b027b45bd577f71a86442.png";
const TERMS_ARTICLE: &str = "39188406147479";
const REDIRECT_FRESH: Duration = Duration::from_secs(5 * 60);
const WIDTH: f32 = 960.;
const HEIGHT: f32 = 562.;
const SIDE: f32 = 321.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Unclaimed,
    Activating,
    Claimed,
    Removing,
}

pub fn stage(perk: Option<&PartnerPerk>) -> Stage {
    match perk.map(|p| p.state) {
        Some(1 | 2) => Stage::Activating,
        Some(3) => Stage::Claimed,
        Some(6) => Stage::Removing,
        _ => Stage::Unclaimed,
    }
}

#[derive(Default)]
struct State {
    open: bool,
    confirm: bool,
    loaded: bool,
    failed: bool,
    busy: bool,
    perk: Option<PartnerPerk>,
    received: Option<Instant>,
    error: Option<SharedString>,
}

impl State {
    fn needs_status(&self) -> bool {
        !self.busy && (!self.loaded || self.failed || matches!(stage(self.perk.as_ref()), Stage::Activating | Stage::Removing))
    }

    fn settle(&mut self, reply: Option<Option<PartnerPerk>>, now: Instant) {
        self.loaded = true;
        self.failed = reply.is_none();
        if let Some(mut perk) = reply {
            let kept = self.perk.as_ref().and_then(|p| p.redirect.clone()).filter(|_| stage(self.perk.as_ref()) == Stage::Activating);
            let pending = perk.as_mut().filter(|p| p.redirect.is_none() && stage(Some(p)) == Stage::Activating);
            match pending.zip(kept) {
                Some((p, url)) => p.redirect = Some(url),
                None => self.received = Some(now),
            }
            self.perk = perk;
        }
    }

    fn loading(&self) -> bool {
        self.busy || !self.loaded
    }

    fn fresh_redirect(&self, now: Instant) -> Option<String> {
        let fresh = self.received.is_some_and(|at| now.duration_since(at) < REDIRECT_FRESH);
        self.perk.as_ref().and_then(|p| p.redirect.clone()).filter(|_| fresh)
    }
}

static STATE: RwLock<State> = RwLock::new(State { open: false, confirm: false, loaded: false, failed: false, busy: false, perk: None, received: None, error: None });

pub fn close() -> bool {
    let mut s = STATE.write();
    if s.confirm {
        s.confirm = false;
        return true;
    }
    std::mem::take(&mut s.open)
}

pub fn reset() {
    let mut s = STATE.write();
    s.open = false;
    s.confirm = false;
}

pub fn on_entitlement(perk: Option<PartnerPerk>) {
    STATE.write().settle(Some(perk), Instant::now());
}

pub(crate) fn drop_account_data() {
    *STATE.write() = State::default();
}

pub fn failure(writes_enabled: bool) -> SharedString {
    let why = if writes_enabled { phoenix_i18n::t!("sp.cn.claim.error") } else { phoenix_i18n::t!("acct.blocked") };
    format!("{why} {}", phoenix_i18n::t!("sp.cn.claim.elsewhere")).into()
}

pub fn open<H: AppHost>(app: &mut H, cx: &mut Context<H>) {
    let fetch = {
        let mut s = STATE.write();
        s.open = true;
        s.error = None;
        let fetch = s.needs_status();
        s.busy |= fetch;
        fetch
    };
    if fetch {
        let fut = app.backend().partner_perk();
        phoenix_host::for_account(app, fut, cx, |_, res, cx| {
            let mut s = STATE.write();
            s.busy = false;
            s.settle(res.ok(), Instant::now());
            cx.notify();
        });
    }
    cx.notify();
}

fn send<H: AppHost>(app: &mut H, write: GuardedWrite, open_redirect: bool, cx: &mut Context<H>) {
    {
        let mut s = STATE.write();
        if s.busy {
            return;
        }
        s.busy = true;
        s.error = None;
    }
    let cancel = write == GuardedWrite::partner_perk_cancel(XBOX_PERK);
    let fut = app.backend().guarded_json(write);
    phoenix_host::for_account(app, fut, cx, move |_, res, cx| {
        let mut s = STATE.write();
        s.busy = false;
        match res {
            Ok(reply) if cancel => {
                s.perk = Some(PartnerPerk { state: 6, redirect: parse(&reply).and_then(|p| p.redirect) });
                s.received = None;
            }
            Ok(reply) => {
                s.perk = parse(&reply);
                s.received = Some(Instant::now());
                if let Some(url) = s.perk.as_ref().and_then(|p| p.redirect.as_deref()).filter(|_| open_redirect) {
                    cx.open_url(url);
                }
            }
            Err(_) => s.error = Some(failure(phoenix_backend::guard::writes_enabled())),
        }
        cx.notify();
    });
    cx.notify();
}

fn claim<H: AppHost>(app: &mut H, cx: &mut Context<H>) {
    let url = STATE.read().fresh_redirect(Instant::now());
    match url {
        Some(url) => cx.open_url(&url),
        None => send(app, GuardedWrite::partner_perk_claim(XBOX_PERK), true, cx),
    }
}

fn terms_url() -> String {
    format!("https://support.discord.com/hc/{}/articles/{TERMS_ARTICLE}", phoenix_i18n::locale().to_lowercase())
}

fn text(size: f32, line: f32, col: usize, t: impl IntoElement) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).text_color(c(tok(col))).child(t)
}

fn icon(name: &str, size: f32, col: usize) -> gpui::Svg {
    gpui::svg().path(phoenix_theme::icons::path(name)).flex_none().size(z(size)).text_color(c(tok(col)))
}

fn note(t: SharedString) -> gpui::Div {
    div()
        .mt(z(8.))
        .flex()
        .items_start()
        .gap(z(4.))
        .child(icon("info", 10., idx::TEXT_SUBTLE).mt(z(3.)))
        .child(text(12., 16., idx::TEXT_SUBTLE, t).flex_1().min_w_0().font_weight(FontWeight::MEDIUM))
}

fn side<H: AppHost>(cx: &mut Context<H>) -> gpui::Div {
    let (current, loading, error) = {
        let s = STATE.read();
        (stage(s.perk.as_ref()), s.loading(), s.error.clone())
    };
    let terms = phoenix_i18n::t!("sp.cn.claim.terms");
    let body: SharedString = format!("{} {terms}", phoenix_i18n::t!("sp.cn.claim.body")).into();
    let range = body.len() - terms.len()..body.len();
    let link = gpui::HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() };
    let styled = gpui::StyledText::new(body).with_highlights(vec![(range.clone(), link)]);
    let body = gpui::InteractiveText::new("xbox-claim-terms", styled).on_click(vec![range], |_, _, cx| cx.open_url(&terms_url()));
    let (label, kind, disclaimer) = match current {
        Stage::Unclaimed => (phoenix_i18n::t!("sp.cn.claim.claim"), BtnKind::Primary, None),
        Stage::Activating => (phoenix_i18n::t!("sp.cn.claim.claim"), BtnKind::Primary, Some(phoenix_i18n::t!("sp.cn.claim.pending"))),
        Stage::Claimed => (phoenix_i18n::t!("sp.cn.claim.remove"), BtnKind::CriticalSecondary, Some(phoenix_i18n::t!("sp.cn.claim.delay"))),
        Stage::Removing => (phoenix_i18n::t!("sp.cn.claim.removing"), BtnKind::CriticalSecondary, Some(phoenix_i18n::t!("sp.cn.claim.delay"))),
    };
    let disabled = loading || current == Stage::Removing;
    let button = controls::button("xbox-claim-cta", label, kind)
        .w_full()
        .h(z(40.))
        .when(disabled, |d| d.opacity(0.5).cursor_default())
        .when(!disabled, |d| {
            d.on_click(cx.listener(move |app, _, _, cx| {
                if current == Stage::Claimed {
                    STATE.write().confirm = true;
                    cx.notify();
                } else {
                    claim(app, cx);
                }
            }))
        });
    div()
        .w(z(SIDE))
        .flex_none()
        .h_full()
        .p(z(24.))
        .flex()
        .flex_col()
        .justify_between()
        .rounded_l(z(12.))
        .bg(gpui::linear_gradient(
            150.,
            gpui::linear_color_stop(c(tok(idx::BACKGROUND_BASE_LOWER)).blend(gpui::rgba(0x054b1666).into()), 0.),
            gpui::linear_color_stop(c(tok(idx::BACKGROUND_BASE_LOWER)), 1.),
        ))
        .child(gpui::img(SharedString::from(LOGO)).w(z(160.)).h(z(20.)).object_fit(ObjectFit::Contain))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .mb(z(24.))
                        .flex()
                        .flex_col()
                        .gap(z(4.))
                        .child(text(24., 32., idx::TEXT_STRONG, phoenix_i18n::t!("sp.cn.claim.title")).font_weight(FontWeight::SEMIBOLD))
                        .child(text(14., 18., idx::TEXT_SUBTLE, body).font_weight(FontWeight::MEDIUM)),
                )
                .child(button)
                .children(disclaimer.map(note))
                .children(error.map(note)),
        )
}

fn perks() -> gpui::Div {
    let row = |name: &str, key: &str| {
        div()
            .p(z(12.))
            .rounded(z(8.))
            .bg(c(tok(idx::BACKGROUND_MOD_NORMAL)))
            .flex()
            .items_center()
            .child(icon(name, 18., idx::ICON_STRONG).mr(z(6.)).opacity(0.8))
            .child(text(16., 20., idx::TEXT_DEFAULT, phoenix_i18n::t!(key)).min_w_0().font_weight(FontWeight::MEDIUM))
    };
    div()
        .relative()
        .flex_1()
        .p(z(20.))
        .flex()
        .flex_col()
        .justify_center()
        .gap(z(8.))
        .child(row("server/server-grid", "sp.cn.claim.games"))
        .child(row("settings/cloud", "sp.cn.claim.cloud"))
        .child(
            row("gift", "sp.cn.claim.shop").child(
                div()
                    .id("xbox-claim-shop-tip")
                    .a11y_button(|| phoenix_i18n::t!("sp.cn.claim.shop_tip"))
                    .ml(z(4.))
                    .opacity(0.6)
                    .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("sp.cn.claim.shop_tip")))
                    .child(icon("info", 12., idx::ICON_DEFAULT)),
            ),
        )
        .child(row("screen-stream", "sp.cn.claim.library"))
}

fn partner_side<H: AppHost>(cx: &mut Context<H>) -> gpui::Div {
    let base: gpui::Hsla = c(tok(idx::BACKGROUND_BASE_LOWEST));
    div()
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .rounded_r(z(12.))
        .bg(base)
        .flex()
        .flex_col()
        .child(div().w_full().h(z(320.)).flex_none().overflow_hidden().child(gpui::img(SharedString::from(ART)).size_full().object_fit(ObjectFit::Cover)))
        .child(div().absolute().top(z(230.)).left_0().w_full().h(z(51.)).bg(gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(base.opacity(0.), 0.),
            gpui::linear_color_stop(base, 1.),
        )))
        .child(div().absolute().top(z(280.)).left_0().w_full().bottom_0().bg(base))
        .child(perks())
        .child(
            div()
                .id("xbox-claim-close")
                .a11y_button(|| phoenix_i18n::t!("common.close"))
                .absolute()
                .top(z(16.))
                .right(z(16.))
                .size(z(32.))
                .rounded(z(8.))
                .bg(gpui::rgba(0x00000066))
                .hover(|d| d.bg(gpui::rgba(0x00000099)))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_click(cx.listener(|_, _, _, cx| {
                    close();
                    cx.notify();
                }))
                .child(gpui::svg().path(phoenix_theme::icons::path("close")).size(z(18.)).text_color(gpui::white())),
        )
}

fn dismiss<H: AppHost>(cx: &mut Context<H>) -> phoenix_ui_kit::modal::Action {
    let e = cx.entity();
    Rc::new(move |_, cx| {
        close();
        e.update(cx, |_, cx| cx.notify());
    })
}

pub fn modal<H: AppHost>(cx: &mut Context<H>) -> Option<AnyElement> {
    let (open, confirm) = {
        let s = STATE.read();
        (s.open, s.confirm)
    };
    if !open {
        return None;
    }
    let cancel = dismiss(cx);
    if confirm {
        let e = cx.entity();
        return Some(phoenix_ui_kit::modal::confirm(phoenix_ui_kit::modal::Confirm {
            title: phoenix_i18n::t!("sp.cn.claim.remove_title"),
            body: vec![phoenix_i18n::t!("sp.cn.claim.remove_body").into_any_element()],
            confirm_label: phoenix_i18n::t!("sp.cn.claim.remove"),
            danger: true,
            on_confirm: Rc::new(move |_, cx| {
                STATE.write().confirm = false;
                e.update(cx, |a, cx| send(a, GuardedWrite::partner_perk_cancel(XBOX_PERK), false, cx));
            }),
            on_cancel: cancel,
        }));
    }
    let card = div()
        .w(z(WIDTH))
        .h(z(HEIGHT))
        .max_w_full()
        .rounded(z(12.))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .overflow_hidden()
        .flex()
        .child(side(cx))
        .child(partner_side(cx));
    Some(phoenix_ui_kit::modal::frame_named("xbox-claim", Some(phoenix_i18n::t!("sp.cn.claim.title")), cancel, card))
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_backend::types::partner_perk::{XBOX_SKU, from_entitlement, status_path};

    fn perk(state: u64, redirect: Option<&str>) -> PartnerPerk {
        PartnerPerk { state, redirect: redirect.map(str::to_owned) }
    }

    #[test]
    fn the_requests_match_the_client() {
        let claim = GuardedWrite::partner_perk_claim(XBOX_PERK);
        assert_eq!((claim.method.as_str(), claim.path.as_str()), ("POST", "/users/@me/partner-perks/1"));
        assert_eq!(claim.body, Some(serde_json::json!({})));
        let cancel = GuardedWrite::partner_perk_cancel(XBOX_PERK);
        assert_eq!((cancel.method.as_str(), cancel.path.as_str(), cancel.body), ("DELETE", "/users/@me/partner-perks/1", None));
        assert_eq!(status_path(), "/users/@me/partner-perks/1/activation-status");
    }

    #[test]
    fn the_reply_gives_the_stage_and_only_an_https_redirect() {
        let reply = serde_json::json!({"perk": 1, "state": 2, "redirect": {"url": "https://www.xbox.com/xbox-game-pass/partner"}});
        assert_eq!(parse(&reply), Some(perk(2, Some("https://www.xbox.com/xbox-game-pass/partner"))));
        assert_eq!(parse(&serde_json::json!({"state": 1, "redirect": {"url": "file:///etc"}})), Some(perk(1, None)));
        assert_eq!(parse(&serde_json::Value::Null), None);
        let stages: Vec<Stage> = (1..=6).map(|s| stage(Some(&perk(s, None)))).collect();
        use Stage::*;
        assert_eq!(stages, [Activating, Activating, Claimed, Unclaimed, Unclaimed, Removing]);
        assert_eq!(stage(None), Unclaimed);
    }

    #[test]
    fn a_redirect_is_reused_for_five_minutes() {
        let at = Instant::now();
        let s = State { loaded: true, perk: Some(perk(2, Some("https://a"))), received: Some(at), ..Default::default() };
        assert_eq!(s.fresh_redirect(at + Duration::from_secs(299)).as_deref(), Some("https://a"));
        assert_eq!(s.fresh_redirect(at + REDIRECT_FRESH), None);
    }

    #[test]
    fn a_pending_read_keeps_the_redirect_and_its_age() {
        let at = Instant::now();
        let later = at + Duration::from_secs(60);
        let mut s = State::default();
        s.settle(Some(Some(perk(1, Some("https://a")))), at);
        s.settle(Some(Some(perk(2, None))), later);
        assert_eq!(s.perk, Some(perk(2, Some("https://a"))));
        assert_eq!(s.fresh_redirect(later).as_deref(), Some("https://a"));
        assert_eq!(s.fresh_redirect(at + REDIRECT_FRESH), None);
        s.settle(Some(Some(perk(3, None))), later);
        assert_eq!(s.perk, Some(perk(3, None)));
    }

    #[test]
    fn the_status_is_read_again_while_pending_or_after_a_failed_read() {
        let now = Instant::now();
        assert!(State::default().needs_status());
        for (state, again) in [(1, true), (2, true), (3, false), (4, false), (6, true)] {
            assert_eq!(State { loaded: true, perk: Some(perk(state, None)), ..Default::default() }.needs_status(), again, "{state}");
        }
        let mut s = State::default();
        s.settle(None, now);
        assert!(s.needs_status() && !s.loading());
        s.settle(Some(None), now);
        assert!(!s.needs_status() && !s.loading());
    }

    #[test]
    fn gateway_entitlements_move_the_stage() {
        let of = |event: &str, data: serde_json::Value| from_entitlement(event, &data).map(|p| stage(p.as_ref()));
        let live = serde_json::json!({"sku_id": XBOX_SKU, "ends_at": null});
        assert_eq!(of("ENTITLEMENT_CREATE", live.clone()), Some(Stage::Claimed));
        assert_eq!(of("ENTITLEMENT_DELETE", live.clone()), Some(Stage::Unclaimed));
        assert_eq!(of("ENTITLEMENT_UPDATE", serde_json::json!({"sku_id": XBOX_SKU, "ends_at": "2020-01-01T00:00:00+00:00", "fulfillment_status": 5})), Some(Stage::Removing));
        assert_eq!(of("ENTITLEMENT_UPDATE", serde_json::json!({"sku_id": XBOX_SKU, "ends_at": "2020-01-01T00:00:00+00:00", "fulfillment_status": 6})), Some(Stage::Unclaimed));
        assert_eq!(of("ENTITLEMENT_UPDATE", serde_json::json!({"sku_id": "1", "ends_at": null})), None);
        assert_eq!(of("ENTITLEMENTS_GIFT", live), None);
    }

    #[test]
    fn a_failure_says_why_and_where_else_to_go() {
        let elsewhere = phoenix_i18n::t!("sp.cn.claim.elsewhere");
        for (on, why) in [(false, "acct.blocked"), (true, "sp.cn.claim.error")] {
            let msg = failure(on);
            assert!(msg.starts_with(phoenix_i18n::t!(why).as_ref()) && msg.ends_with(elsewhere.as_ref()));
        }
    }
}
