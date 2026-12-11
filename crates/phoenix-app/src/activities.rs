use std::cell::RefCell;
use std::time::Duration;

use futures::{AsyncReadExt, StreamExt, channel::mpsc};
use gpui::http_client::{AsyncBody, Request};
use gpui::{AsyncApp, Context, IntoElement, ParentElement, SharedString, Styled, WeakEntity, div, prelude::*};
use phoenix_activity::frame::Launch;
use phoenix_activity::host::{FromHost, ToHost};
use phoenix_activity::rpc::{self, Bridge, Call, Out};
use phoenix_activity::session::Window as ActivityWindow;
use serde_json::{Value, json};

use crate::app::PhoenixApp;
use crate::model::{Id, User};
use crate::theme::z;
use crate::ui::controls::{BtnKind, button};

pub const API: &str = "https://discord.com/api/v9";
const WAIT_STEPS: u32 = 60;
const WAIT_STEP: Duration = Duration::from_millis(250);
const WATCH: Duration = Duration::from_secs(2);

struct Running {
    application: u64,
    channel: u64,
    guild: u64,
    name: SharedString,
    window: ActivityWindow,
    bridge: Bridge,
}

thread_local! {
    static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) };
    static LAUNCHING: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

pub fn running() -> Option<u64> {
    RUNNING.with(|r| r.borrow().as_ref().map(|r| r.application))
}

pub fn close() {
    RUNNING.with(|r| r.borrow_mut().take());
}

fn avatar_hash(user: &User) -> Option<String> {
    let crate::model::ImageRef::Url(u) = &user.avatar else { return None };
    let tail = u.split("/avatars/").nth(1)?;
    let file = tail.split('/').nth(1)?;
    Some(file.split(['.', '?']).next()?.to_owned()).filter(|h| !h.is_empty())
}

pub fn user_json(user: &User) -> Value {
    let global = (user.display_name != user.name && !user.display_name.is_empty()).then(|| user.display_name.to_string());
    json!({
        "id": user.id.0.to_string(),
        "username": user.name.to_string(),
        "discriminator": "0",
        "global_name": global,
        "avatar": avatar_hash(user),
        "avatar_decoration_data": null,
        "bot": user.bot,
        "flags": user.flags,
        "premium_type": 0,
    })
}

fn participants(app: &PhoenixApp, guild: u64, application: u64, channel: u64) -> Vec<Value> {
    let live = phoenix_model::guild_live::get(guild);
    let users = live.activities.iter().find(|((_, a), act)| *a == application && act.channel == Some(channel)).map(|(_, act)| act.users.clone()).unwrap_or_default();
    users
        .into_iter()
        .map(|u| {
            let id = Id(u);
            let user = if id == app.me.id { Some(&app.me) } else { app.users.get(&id) };
            let mut v = user.map(user_json).unwrap_or_else(|| json!({ "id": u.to_string() }));
            if let Some(nick) = app.member_nick_in(Some(Id(guild)), id) {
                v["nickname"] = json!(nick.to_string());
            }
            v
        })
        .collect()
}

fn find_instance(guild: u64, channel: u64, application: u64, me: u64) -> Option<(String, String, String)> {
    let live = phoenix_model::guild_live::get(guild);
    live.activities.iter().find(|((_, a), act)| *a == application && act.channel == Some(channel) && act.users.contains(&me)).and_then(|((location, _), act)| {
        let launch = act.launch_id.clone()?;
        let instance = act.instance_id.clone().unwrap_or_else(|| launch.clone());
        Some((location.clone(), launch, instance))
    })
}

pub fn launch(app: &mut PhoenixApp, application: Id, name: SharedString, cx: &mut Context<PhoenixApp>) {
    let Some(channel) = app.vc.voice_channel else {
        app.parity_toast(crate::t!("activity.need_voice"), cx);
        return;
    };
    let Some(guild) = app.channel_guild(channel) else {
        app.parity_toast(crate::t!("activity.need_voice"), cx);
        return;
    };
    if !phoenix_activity::host::supported() {
        app.parity_toast(crate::t!("activity.no_webview"), cx);
        return;
    }
    if running() == Some(application.0) || LAUNCHING.get() == Some(application.0) {
        return;
    }
    close();
    LAUNCHING.set(Some(application.0));
    let me = app.me.id.0;
    let fut = app.backend.activity_launch(channel, application, Some(guild), phoenix_backend::session::session_id());
    cx.spawn(async move |this: WeakEntity<PhoenixApp>, cx: &mut AsyncApp| {
        let started = fut.await;
        let mut found = None;
        if started.is_ok() {
            for _ in 0..WAIT_STEPS {
                if let Some(f) = find_instance(guild.0, channel.0, application.0, me) {
                    found = Some(f);
                    break;
                }
                cx.background_executor().timer(WAIT_STEP).await;
            }
        }
        LAUNCHING.set(None);
        let _ = this.update(cx, |app, cx| match found {
            Some((location, launch_id, instance)) => open(app, application.0, channel.0, guild.0, name, location, launch_id, instance, cx),
            None => {
                if let Err(e) = &started {
                    tracing::warn!(error = %e.0, "activity launch refused");
                }
                app.parity_toast(crate::t!("activity.failed"), cx);
            }
        });
    })
    .detach();
}

#[allow(clippy::too_many_arguments)]
fn open(app: &mut PhoenixApp, application: u64, channel: u64, guild: u64, name: SharedString, location: String, launch_id: String, instance: String, cx: &mut Context<PhoenixApp>) {
    let launch = Launch {
        application_id: application,
        instance_id: instance.clone(),
        launch_id,
        location_id: location,
        guild_id: Some(guild),
        channel_id: channel,
        frame_id: Launch::new_frame_id(),
        locale: phoenix_i18n::locale().to_owned(),
        dark: true,
        proxy_ticket: None,
    };
    let ch = app.channels.get(&Id(channel));
    let channel_json = json!({
        "id": channel.to_string(),
        "guild_id": guild.to_string(),
        "type": 2,
        "name": ch.map(|c| c.name.to_string()).unwrap_or_default(),
        "position": ch.map_or(0, |c| c.position),
        "bitrate": 64000,
        "user_limit": 0,
        "voice_states": [],
        "messages": [],
    });
    let ctx = rpc::Context {
        application_id: application,
        instance_id: instance,
        user: user_json(&app.me),
        channel: channel_json,
        participants: participants(app, guild, application, channel),
        locale: phoenix_i18n::locale().to_owned(),
        permissions: "0".to_owned(),
    };
    let Ok(exe) = std::env::current_exe() else { return };
    let (tx, mut rx) = mpsc::unbounded::<FromHost>();
    let page = ToHost::Open { html: launch.page(), base: launch.base_uri(), title: name.to_string(), width: 1280, height: 720 };
    let window = match ActivityWindow::spawn(&exe, &page, move |m| {
        let _ = tx.unbounded_send(m);
    }) {
        Ok(w) => w,
        Err(e) => {
            tracing::warn!(error = %e, "activity window did not start");
            app.parity_toast(crate::t!("activity.no_webview"), cx);
            return;
        }
    };
    RUNNING.with(|r| *r.borrow_mut() = Some(Running { application, channel, guild, name, window, bridge: Bridge::new(ctx) }));
    cx.spawn(async move |this: WeakEntity<PhoenixApp>, cx: &mut AsyncApp| {
        while let Some(m) = rx.next().await {
            let done = matches!(m, FromHost::Closed | FromHost::Failed(_));
            if this.update(cx, |app, cx| on_host(app, application, m, cx)).is_err() || done {
                break;
            }
        }
    })
    .detach();
    cx.spawn(async move |this: WeakEntity<PhoenixApp>, cx: &mut AsyncApp| {
        loop {
            cx.background_executor().timer(WATCH).await;
            if running() != Some(application) {
                break;
            }
            let Ok(stay) = this.update(cx, |app, _| app.vc.voice_channel == Some(Id(channel))) else { break };
            if !stay {
                close();
                break;
            }
        }
    })
    .detach();
}

fn send(post: Value) {
    RUNNING.with(|r| {
        if let Some(r) = r.borrow().as_ref() {
            r.window.send(&ToHost::Post(post));
        }
    });
}

fn on_host(app: &mut PhoenixApp, application: u64, m: FromHost, cx: &mut Context<PhoenixApp>) {
    if running() != Some(application) {
        return;
    }
    match m {
        FromHost::Ready => {}
        FromHost::Message(v) => {
            let (guild, channel) = RUNNING.with(|r| r.borrow().as_ref().map(|r| (r.guild, r.channel))).unwrap_or_default();
            let fresh = participants(app, guild, application, channel);
            let (update, outs) = RUNNING.with(|r| {
                let mut r = r.borrow_mut();
                let Some(run) = r.as_mut() else { return (None, Vec::new()) };
                let update = run.bridge.set_participants(fresh);
                (update, run.bridge.handle(&v))
            });
            if let Some(u) = update {
                send(u);
            }
            for out in outs {
                match out {
                    Out::Post(p) => send(p),
                    Out::Call(call) => handle_call(app, application, call, cx),
                    Out::Close => close(),
                }
            }
        }
        FromHost::Failed(e) => {
            tracing::warn!(error = %e, "activity window failed");
            close();
            app.parity_toast(crate::t!("activity.no_webview"), cx);
        }
        FromHost::Closed => close(),
    }
}

fn handle_call(app: &mut PhoenixApp, application: u64, call: Call, cx: &mut Context<PhoenixApp>) {
    match call {
        Call::OpenLink { nonce, url } => {
            cx.open_url(&url);
            send(rpc::reply("OPEN_EXTERNAL_LINK", &nonce, json!({ "opened": true })));
        }
        Call::Authenticate { nonce, token } => authenticate(nonce, token, cx),
        Call::Authorize { nonce, args } => {
            let query: Vec<String> = rpc::authorize_query(application, &args).into_iter().map(|(k, v)| format!("{k}={}", phoenix_backend::rest::discovery::encode(&v))).collect();
            let query = query.join("&");
            let scopes: Vec<String> = rpc::authorize_query(application, &args).into_iter().find(|(k, _)| k == "scope").map(|(_, v)| v.split(' ').filter(|s| !s.is_empty()).map(str::to_owned).collect()).unwrap_or_default();
            let fut = app.backend.activity_authorize(query.clone(), None);
            cx.spawn(async move |this: WeakEntity<PhoenixApp>, cx: &mut AsyncApp| {
                let info = fut.await;
                let _ = this.update(cx, |app, cx| match info {
                    Ok(v) => consent(app, application, nonce, query, scopes, &v, cx),
                    Err(_) => send(rpc::error("AUTHORIZE", Some(&nonce), rpc::code::OAUTH2_ERROR, "OAuth2 Error")),
                });
            })
            .detach();
        }
    }
}

fn authenticate(nonce: String, token: String, cx: &mut Context<PhoenixApp>) {
    let http = cx.http_client();
    cx.spawn(async move |_, _cx: &mut AsyncApp| {
        let req = Request::builder().uri(format!("{API}/oauth2/@me")).header("Authorization", format!("Bearer {token}")).body(AsyncBody::default());
        let mut body = Vec::new();
        let ok = match req {
            Ok(req) => match http.send(req).await {
                Ok(resp) if resp.status().is_success() => resp.into_body().read_to_end(&mut body).await.is_ok(),
                _ => false,
            },
            Err(_) => false,
        };
        let parsed = ok.then(|| serde_json::from_slice::<Value>(&body).ok()).flatten();
        match parsed {
            Some(me) => send(rpc::reply(
                "AUTHENTICATE",
                &nonce,
                json!({ "access_token": token, "user": me["user"], "scopes": me["scopes"], "expires": me["expires"], "application": me["application"] }),
            )),
            None => send(rpc::error("AUTHENTICATE", Some(&nonce), 4009, "Invalid token")),
        }
    })
    .detach();
}

struct Consent {
    application: u64,
    nonce: String,
    query: String,
    name: SharedString,
    scopes: Vec<String>,
}

fn consent(_app: &mut PhoenixApp, application: u64, nonce: String, query: String, scopes: Vec<String>, info: &Value, cx: &mut Context<PhoenixApp>) {
    let name: SharedString = info["application"]["name"]
        .as_str()
        .map(|s| SharedString::from(s.to_owned()))
        .or_else(|| RUNNING.with(|r| r.borrow().as_ref().map(|r| r.name.clone())))
        .unwrap_or_default();
    let state = Consent { application, nonce, query, name, scopes };
    phoenix_modals_ui::view::Simple::new(state, render_consent).open(None);
    cx.notify();
}

fn render_consent(_app: &PhoenixApp, s: &Consent, cx: &mut Context<PhoenixApp>) -> gpui::AnyElement {
    let all: Vec<&str> = s.scopes.iter().map(String::as_str).collect();
    let rows = s.scopes.iter().map(|sc| {
        div().py(z(6.)).text_size(z(14.)).line_height(z(18.)).child(phoenix_modals_ui::app_install::scope_text(sc, &all))
    });
    let body = div()
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(div().text_size(z(12.)).line_height(z(16.)).child(crate::t!("oauth.scopes_title_trusted", app = s.name.clone())))
        .children(rows)
        .into_any_element();
    let (application, nonce, query) = (s.application, s.nonce.clone(), s.query.clone());
    let deny_nonce = nonce.clone();
    let footer = div()
        .flex()
        .justify_end()
        .gap(z(8.))
        .w_full()
        .child(button("activity-auth-cancel", crate::t!("oauth.cancel"), BtnKind::Secondary).on_click(cx.listener(move |_, _, _, cx| {
            crate::actions::close_modal();
            send(rpc::error("AUTHORIZE", Some(&deny_nonce), rpc::code::OAUTH2_ERROR, "User cancelled the authorization"));
            cx.notify();
        })))
        .child(button("activity-auth-ok", crate::t!("oauth.authorize"), BtnKind::Primary).on_click(cx.listener(move |app, _, _, cx| {
            crate::actions::close_modal();
            authorize(app, application, nonce.clone(), query.clone(), cx);
            cx.notify();
        })));
    crate::ui::modals::card(440., s.name.clone(), Some(crate::t!("oauth.header_account")), body, Some(footer.into_any_element()), cx)
}

fn authorize(app: &mut PhoenixApp, application: u64, nonce: String, query: String, cx: &mut Context<PhoenixApp>) {
    if running() != Some(application) {
        return;
    }
    let (guild, channel) = RUNNING.with(|r| r.borrow().as_ref().map(|r| (r.guild, r.channel))).unwrap_or_default();
    let body = json!({
        "authorize": true,
        "permissions": "0",
        "location_context": { "guild_id": guild.to_string(), "channel_id": channel.to_string(), "channel_type": 2 },
    });
    let fut = app.backend.activity_authorize(query, Some(body));
    cx.spawn(async move |_, _cx: &mut AsyncApp| {
        let code = fut.await.ok().and_then(|v| v["location"].as_str().and_then(rpc::code_from_location));
        match code {
            Some(code) => send(rpc::reply("AUTHORIZE", &nonce, json!({ "code": code }))),
            None => send(rpc::error("AUTHORIZE", Some(&nonce), rpc::code::OAUTH2_ERROR, "OAuth2 Error")),
        }
    })
    .detach();
}
