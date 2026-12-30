use phoenix_api::{
    remote_auth::{self, RemoteAuthEvent},
    rest::settings::{self as api_settings, PreloadedUserSettings, SettingChange, Theme},
};

use std::{
    future::Future,
    pin::Pin,
    sync::atomic::{AtomicBool, Ordering},
};

use super::*;
use phoenix_backend::types::auth::WebauthnFailure;
use zeroize::Zeroizing;
use phoenix_theme::Density;
use phoenix_backend::types::auth::BirthdayFailure;
use phoenix_backend::types::auth::MfaMethod;
use phoenix_backend::types::auth::MfaOptions;
use phoenix_backend::types::auth::{LocationMetadata, PromoEmailOptIn, RegisterFailure, RegisterRequest};
use phoenix_api::rest::auth::{LocationMetadataReply, RegisterBody};
use phoenix_backend::types::auth::RemoteAuthUpdate;
use phoenix_theme::AppTheme;
use phoenix_backend::types::synced::SettingsPatch;
use phoenix_backend::types::synced::SyncedSettings;

pub(super) fn mfa_required(inner: &Inner, ticket: String, login_instance_id: Option<String>, opts: MfaOptions, webauthn: Option<String>) -> Result<ReadyData, BackendError> {
    *inner.mfa_ticket.lock() = Some(Secret::new(ticket));
    *inner.mfa_instance.lock() = login_instance_id;
    *inner.mfa_opts.lock() = opts;
    *inner.mfa_webauthn.lock() = webauthn;
    Err(err(""))
}

pub(super) async fn password_login(rest: &RestClient, login: &str, password: &str, undelete: bool) -> Result<phoenix_api::rest::LoginResponse, ApiError> {
    rest.login_undelete(login, password, undelete, None).await
}

pub(super) fn keep_suspended(inner: &Inner, e: ApiError) -> ApiError {
    if let ApiError::Api { body, .. } = &e
        && let Some(t) = body.suspended_user_token.as_deref()
    {
        *inner.suspended_token.lock() = Some(Secret::new(t.to_owned()));
    }
    e
}

fn phone_err(e: ApiError) -> BackendError {
    match &e {
        ApiError::Api { body, .. } if !body.message.is_empty() => err(body.message.clone()),
        _ => err(String::new()),
    }
}

pub(super) fn violation(c: phoenix_api::rest::auth::SafetyClassification) -> Option<phoenix_backend::backend::Violation> {
    Some(phoenix_backend::backend::Violation {
        id: c.id.parse().ok()?,
        description: c.description,
        expires: c
            .max_expiration_time
            .as_deref()
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
            .map(|t| t.with_timezone(&chrono::Utc)),
        guild: c.guild_metadata.map(|g| (g.name, g.member_type == Some(1))),
        explainer_link: c.explainer_link,
        appealed: c.appeal_status.is_some_and(|s| !s.is_null()),
        coppa: c.is_coppa.unwrap_or(false),
        flagged: c.flagged_content.and_then(|f| f.into_iter().next()).and_then(flagged),
    })
}

fn flagged(f: phoenix_api::rest::auth::SafetyFlaggedContent) -> Option<phoenix_backend::backend::FlaggedMessage> {
    let attachments: Vec<String> = f.attachments.into_iter().map(|a| a.filename).filter(|n| phoenix_backend::backend::flagged_media(n)).collect();
    if f.kind != "message" || (f.content.is_empty() && attachments.is_empty()) {
        return None;
    }
    Some(phoenix_backend::backend::FlaggedMessage { content: f.content, attachments })
}

fn suspended_hub(hub: phoenix_api::rest::auth::SafetyHub) -> phoenix_backend::backend::SuspendedHub {
    let violations = hub.classifications.into_iter().chain(hub.guild_classifications.unwrap_or_default()).filter_map(violation).collect();
    let eligibility = hub.appeal_eligibility.unwrap_or_default();
    phoenix_backend::backend::SuspendedHub {
        state: hub.account_standing.state,
        violations,
        appeal_eligible: hub.is_appeal_eligible,
        dsa_eligible: hub.is_dsa_eligible.unwrap_or(false),
        age_verify: eligibility.iter().any(|e| matches!(e, 3 | 4)),
        age_verify_global: eligibility.contains(&4),
        underage_decided: hub.manual_review_decided_underage.unwrap_or(false),
        manual_fallback: hub.manual_review_fallback_enabled.unwrap_or(false),
        username: hub.username.unwrap_or_default(),
    }
}

fn review_err(e: ApiError) -> BackendError {
    match &e {
        ApiError::Api { body, .. } if body.code == phoenix_backend::backend::DSA_APPEAL_REQUEST_DEFLECTION => err(phoenix_i18n::t!("login.appeal.not_eligible").to_string()),
        _ => err(phoenix_i18n::t!("login.appeal.error").to_string()),
    }
}

pub(super) fn hub_err(e: ApiError) -> BackendError {
    match &e {
        ApiError::Api { status: 400, body, .. } if body.code == 20087 => err(phoenix_backend::backend::SUSPENDED_EXPIRED),
        _ => err(String::new()),
    }
}

fn blocked_err() -> BackendError {
    err(phoenix_i18n::t!("acct.blocked").to_string())
}

fn age_methods(reply: phoenix_api::rest::auth::AgeMethodsReply) -> phoenix_backend::backend::AgeMethods {
    let methods = reply
        .methods
        .into_iter()
        .map(|m| phoenix_backend::backend::AgeMethod {
            method: m.method,
            vendor: m.vendor,
            title: m.title.unwrap_or_default(),
            description: m.description.unwrap_or_default(),
            provided_by: m.provided_by.unwrap_or_default(),
        })
        .collect();
    phoenix_backend::backend::AgeMethods { methods, footer: reply.footer_message.unwrap_or_default(), outage: reply.outage_banner_message.unwrap_or_default() }
}

fn age_page(reply: &serde_json::Value) -> Result<String, BackendError> {
    reply["verification_webview_url"]
        .as_str()
        .filter(|u| u.starts_with("https://"))
        .map(str::to_owned)
        .ok_or_else(|| err(phoenix_i18n::t!("login.age.failed").to_string()))
}

fn manual_review_reply(reply: &serde_json::Value) -> Result<phoenix_backend::backend::ManualReviewReply, BackendError> {
    use phoenix_backend::backend::ManualReviewReply;
    Ok(match reply["status"].as_str() {
        Some("submitted") => ManualReviewReply::Submitted,
        Some("decided_teen") => ManualReviewReply::DecidedTeen {
            range: reply["teen_age_range"].as_str().unwrap_or_default().to_owned(),
            passed: reply["decided_passed"].as_bool().unwrap_or(false),
        },
        _ => ManualReviewReply::Page(age_page(reply)?),
    })
}

fn age_err(e: ApiError) -> BackendError {
    match e {
        ApiError::WriteBlocked { .. } => blocked_err(),
        e => hub_err(e),
    }
}

fn age_check(status: u64) -> Option<phoenix_backend::backend::AgeCheck> {
    use phoenix_backend::backend::AgeCheck;
    match status {
        1 => Some(AgeCheck::Pending),
        2 => Some(AgeCheck::Verified),
        3 => Some(AgeCheck::OtherViolations),
        4 => Some(AgeCheck::Underage),
        5 => Some(AgeCheck::ManualReview),
        _ => None,
    }
}

fn age_reply(reply: Result<serde_json::Value, ApiError>) -> Result<phoenix_backend::backend::AgeCheck, BackendError> {
    reply.map_err(age_err)?["status"].as_u64().and_then(age_check).ok_or_else(|| err(String::new()))
}

fn suspended_client(inner: &Inner) -> Result<(Secret, RestClient), BackendError> {
    let token = inner.suspended_token.lock().clone().ok_or_else(|| err(phoenix_backend::backend::SUSPENDED_EXPIRED))?;
    Ok((token, RestClient::with_base(None, inner.props.clone(), inner.api_base.clone()).without_retries()))
}

fn key_failure(e: phoenix_webauthn::Error) -> WebauthnFailure {
    use phoenix_webauthn::Error as Key;
    match e {
        Key::Unsupported => WebauthnFailure::Unsupported,
        Key::NoDevice => WebauthnFailure::NoDevice,
        Key::NoAnswer => WebauthnFailure::NoAnswer,
        Key::NoAccess => WebauthnFailure::NoAccess,
        Key::NoCredential => WebauthnFailure::NoCredential,
        Key::PinRequired(left) => WebauthnFailure::PinRequired(left),
        Key::PinNotSet => WebauthnFailure::PinNotSet,
        Key::PinInvalid(left) => WebauthnFailure::PinInvalid(left),
        Key::PinBlocked => WebauthnFailure::PinBlocked,
        Key::PinUnplug => WebauthnFailure::PinUnplug,
        Key::Timeout => WebauthnFailure::Timeout,
        Key::Cancelled => WebauthnFailure::Cancelled,
        Key::Other => WebauthnFailure::Other,
    }
}

const INVALID_TICKET: u32 = 60006;

fn mfa_err(e: ApiError) -> BackendError {
    match &e {
        ApiError::RateLimited { .. } => BackendError::rate_limited(api_err(e)),
        ApiError::CaptchaRequired { .. } => api_err(e),
        ApiError::Api { body, .. } if body.code == INVALID_TICKET => BackendError::expired_ticket(&body.message),
        ApiError::Api { status: 400..=499, body, .. } if !body.message.is_empty() => BackendError::rejected(&body.message),
        ApiError::Api { body, .. } if !body.message.is_empty() => err(body.message.clone()),
        ApiError::Http(_) => BackendError::offline(phoenix_i18n::t!("login.network_error")),
        _ => err(phoenix_i18n::t!("login_mfa.error_generic").to_string()),
    }
}

const LOCATION_TIMEOUT: Duration = Duration::from_secs(5);
const REGISTER_FIELDS: [&str; 6] = ["email", "phone", "username", "password", "global_name", "date_of_birth"];

fn location_of(reply: LocationMetadataReply) -> LocationMetadata {
    LocationMetadata {
        consent_required: reply.consent_required.unwrap_or(true),
        minimum_age: None,
        promo_email: reply.promotional_email_opt_in.map(|p| PromoEmailOptIn { required: p.required, pre_checked: p.pre_checked }),
    }
}

fn register_failure(e: ApiError) -> RegisterFailure {
    let network = || RegisterFailure::Message(phoenix_i18n::t!("login.network_error").to_string());
    let generic = || phoenix_i18n::t!("login_mfa.error_generic").to_string();
    match e {
        ApiError::RateLimited { retry_after, .. } => {
            RegisterFailure::RetryAfter((retry_after.as_secs() + u64::from(retry_after.subsec_nanos() > 0)).max(1))
        }
        ApiError::CaptchaRequired { .. } => RegisterFailure::Message(phoenix_i18n::t!("login.captcha_failed").to_string()),
        ApiError::Http(_) => network(),
        ApiError::Api { body, .. } => {
            let fields: Vec<(String, String)> = REGISTER_FIELDS
                .iter()
                .flat_map(|key| {
                    body.errors
                        .as_ref()
                        .and_then(|e| e.get(key)?.get("_errors")?.as_array())
                        .into_iter()
                        .flatten()
                        .filter_map(move |e| Some(((*key).to_owned(), e.get("message")?.as_str()?.to_owned())))
                })
                .collect();
            if !fields.is_empty() {
                return RegisterFailure::Fields(fields);
            }
            let message = body.errors.as_ref().and_then(first_field_error).filter(|m| !m.is_empty());
            RegisterFailure::Message(message.or_else(|| Some(body.message.clone()).filter(|m| !m.is_empty())).unwrap_or_else(generic))
        }
        _ => RegisterFailure::Message(generic()),
    }
}

fn journal_name(name: &str, allowed: fn(char) -> bool) -> &str {
    if !name.is_empty() && name.len() <= 64 && name.chars().all(allowed) { name } else { "?" }
}

fn register_refusal(e: &ApiError, body: &RegisterBody, header_fp: Option<&str>, cookies: &[String]) -> String {
    let (status, reply) = match e {
        ApiError::Api { status, body, .. } => (status.to_string(), Some(body)),
        ApiError::CaptchaRequired { body, .. } => ("captcha".to_owned(), Some(body)),
        ApiError::RateLimited { .. } => ("429".to_owned(), None),
        ApiError::Http(_) => ("network".to_owned(), None),
        _ => ("unreadable".to_owned(), None),
    };
    let code = reply.map_or(0, |r| r.code);
    let mut fields = Vec::new();
    if let Some(errors) = reply.and_then(|r| r.errors.as_ref()?.as_object()) {
        for (field, value) in errors {
            let list = if field == "_errors" { value.as_array() } else { value.get("_errors").and_then(|v| v.as_array()) };
            let field = journal_name(field, |c| c.is_ascii_lowercase() || c == '_');
            for error in list.into_iter().flatten() {
                let code = error.get("code").and_then(|c| c.as_str()).unwrap_or_default();
                let code = journal_name(code, |c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
                fields.push(format!("{field}/{code}"));
            }
        }
    }
    let sent = serde_json::to_value(body).unwrap_or_default();
    let shape: Vec<String> = [
        "fingerprint",
        "email",
        "username",
        "global_name",
        "password",
        "invite",
        "consent",
        "phone_token",
        "date_of_birth",
        "gift_code_sku_id",
        "guild_template_code",
        "promotional_email_opt_in",
    ]
    .iter()
    .map(|key| {
        let state = match sent.get(key) {
            None => "absent",
            Some(serde_json::Value::Null) => "null",
            Some(serde_json::Value::String(s)) if s.is_empty() => "empty",
            Some(_) => "filled",
        };
        format!("{key} {state}")
    })
    .collect();
    let header = match header_fp {
        None => "absent",
        Some(fp) if fp == body.fingerprint => "same",
        Some(_) => "different",
    };
    let cookies: Vec<&str> = cookies.iter().map(|c| journal_name(c, |c| c.is_ascii_alphanumeric() || c == '_' || c == '-')).collect();
    format!(
        "register refused: status {status} code {code} fields={} body [{}] fp_header {header} cookies [{}]",
        fields.join(","),
        shape.join(", "),
        cookies.join(",")
    )
}

pub(super) async fn create_account(inner: &Inner, req: &RegisterRequest) -> Result<Secret, RegisterFailure> {
    let rest = inner.register_client();
    let fingerprint = tokio::time::timeout(LOCATION_TIMEOUT, rest.ensure_fingerprint()).await.ok().flatten();
    let Some(fingerprint) = fingerprint else {
        return Err(RegisterFailure::Message(phoenix_i18n::t!("login.network_error").to_string()));
    };
    rest.set_referer_route("/register");
    let body = RegisterBody {
        fingerprint: &fingerprint,
        email: &req.email,
        username: &req.username,
        global_name: &req.global_name,
        password: &req.password,
        invite: None,
        consent: req.consent,
        phone_token: None,
        date_of_birth: &req.date_of_birth,
        gift_code_sku_id: None,
        guild_template_code: None,
        promotional_email_opt_in: req.promotional_email_opt_in,
    };
    rest.register(&body).await.map(Secret::new).map_err(|e| {
        tracing::warn!("{}", register_refusal(&e, &body, rest.fingerprint().as_deref(), &rest.cookie_names()));
        register_failure(e)
    })
}

impl DiscordBackend {
    pub(super) fn location_metadata_impl(&self) -> BoxFuture<LocationMetadata> {
        self.spawn(move |inner| async move {
            let rest = inner.register_client();
            let read = async {
                rest.ensure_fingerprint().await;
                rest.set_referer_route("/register");
                rest.location_metadata().await
            };
            let reply = tokio::time::timeout(LOCATION_TIMEOUT, read).await;
            Ok(reply.ok().and_then(Result::ok).map(location_of).unwrap_or_default())
        })
    }

    pub(super) fn register_impl(&self, req: RegisterRequest) -> BoxFuture<Result<ReadyData, RegisterFailure>> {
        let mut cancelled = self.inner.register_cancel.subscribe();
        let commits = self.inner.commits.load(std::sync::atomic::Ordering::SeqCst);
        self.spawn(move |inner| async move {
            let closed = cancelled.clone();
            let state = inner.clone();
            let wanted = move || !closed.has_changed().unwrap_or(true) && state.commits.load(std::sync::atomic::Ordering::SeqCst) == commits;
            let token = tokio::select! {
                biased;
                _ = cancelled.changed() => return Err(BackendError::superseded()),
                token = create_account(&inner, &req) => token,
            };
            if !wanted() {
                return Err(BackendError::superseded());
            }
            let token = match token {
                Ok(token) => token,
                Err(failure) => return Ok(Err(failure)),
            };
            inner.register_rest.lock().take();
            match connect_while(inner, token, true, wanted).await {
                Err(e) if e.is_superseded() => Err(e),
                res => Ok(res.map_err(|_| RegisterFailure::Message(phoenix_i18n::t!("register.created_login").to_string()))),
            }
        })
    }

    pub(super) fn mfa_options_impl(&self) -> MfaOptions {
        *self.inner.mfa_opts.lock()
    }

    pub(super) fn login_mfa_impl(&self, method: MfaMethod, code: String) -> BoxFuture<ReadyData> {
        self.spawn(move |inner| async move {
            let ticket = inner.mfa_ticket.lock().clone().ok_or_else(|| err(phoenix_i18n::t!("login_mfa.error_generic").to_string()))?;
            let instance = inner.mfa_instance.lock().clone();
            let rest = RestClient::unauthenticated(inner.props.clone());
            let token = rest
                .login_mfa(method.api(), ticket.expose(), &code, instance.as_deref())
                .await
                .map_err(|e| keep_suspended(&inner, e))
                .map_err(|e| match &e {
                    ApiError::Api { body, .. } if body.suspended_user_token.is_some() => {
                        phoenix_backend::backend::BackendError::account(phoenix_backend::backend::AccountStatus::Suspended)
                    }
                    _ => mfa_err(e),
                })?;
            inner.mfa_ticket.lock().take();
            inner.mfa_instance.lock().take();
            inner.mfa_webauthn.lock().take();
            connect(inner, Secret::new(token), true).await
        })
    }

    pub(super) fn webauthn_impl(&self, pin: Option<String>, window: Option<isize>) -> Pin<Box<dyn Future<Output = Result<String, WebauthnFailure>> + Send + 'static>> {
        let pin = pin.map(Zeroizing::new);
        let Some(challenge) = self.inner.mfa_webauthn.lock().clone() else {
            return Box::pin(async { Err(WebauthnFailure::Other) });
        };
        let cancel = Arc::new(AtomicBool::new(false));
        std::mem::replace(&mut *self.inner.key_cancel.lock(), cancel.clone()).store(true, Ordering::SeqCst);
        let lane = self.inner.key_lane.clone();
        let (done, wait) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _one_at_a_time = lane.lock();
            let pin = pin.as_ref().map(|p| p.as_str());
            let _ = done.send(phoenix_webauthn::sign_in(&challenge, pin, window, &cancel).map_err(key_failure));
        });
        Box::pin(async move { wait.await.unwrap_or(Err(WebauthnFailure::Other)) })
    }

    pub(super) fn authorize_ip_impl(&self, login: String, code: String) -> BoxFuture<()> {
        self.spawn(move |inner| async move {
            let rest = RestClient::unauthenticated(inner.props.clone());
            rest.ensure_fingerprint().await;
            let token = rest.verify_phone(login.trim(), &code).await.map_err(phone_err)?;
            rest.authorize_ip(&token).await.map_err(phone_err)
        })
    }

    pub(super) fn resend_phone_code_impl(&self, login: String) -> BoxFuture<()> {
        self.spawn(move |inner| async move {
            let rest = RestClient::unauthenticated(inner.props.clone());
            rest.ensure_fingerprint().await;
            rest.resend_phone_code(login.trim()).await.map_err(phone_err)
        })
    }

    pub(super) fn suspended_hub_impl(&self) -> BoxFuture<phoenix_backend::backend::SuspendedHub> {
        self.spawn(move |inner| async move {
            let (token, rest) = suspended_client(&inner)?;
            let hub = rest.suspended_safety_hub(token.expose()).await.map_err(hub_err)?;
            Ok(suspended_hub(hub))
        })
    }

    pub(super) fn suspended_age_methods_impl(&self) -> BoxFuture<phoenix_backend::backend::AgeMethods> {
        self.spawn(move |inner| async move {
            let (token, rest) = suspended_client(&inner)?;
            let reply = rest.suspended_age_methods(token.expose()).await.map_err(hub_err)?;
            Ok(age_methods(reply))
        })
    }

    pub(super) fn suspended_age_request_impl(&self, method: phoenix_backend::backend::AgeMethod) -> BoxFuture<String> {
        self.spawn(move |inner| async move {
            let (token, rest) = suspended_client(&inner)?;
            let w = phoenix_backend::guard::GuardedWrite::suspended_age_request(token.expose(), &method.method, &method.vendor);
            let reply = rest.guarded_write(&w).await.map_err(age_err)?;
            age_page(&reply)
        })
    }

    pub(super) fn suspended_age_check_impl(&self, requested_at: i64) -> BoxFuture<phoenix_backend::backend::AgeCheck> {
        self.spawn(move |inner| async move {
            let (token, rest) = suspended_client(&inner)?;
            let w = phoenix_backend::guard::GuardedWrite::suspended_age_check(token.expose(), requested_at);
            age_reply(rest.guarded_write(&w).await)
        })
    }

    pub(super) fn suspended_manual_review_impl(&self) -> BoxFuture<phoenix_backend::backend::ManualReviewReply> {
        self.spawn(move |inner| async move {
            let (token, rest) = suspended_client(&inner)?;
            let w = phoenix_backend::guard::GuardedWrite::suspended_manual_review(token.expose());
            let reply = rest.guarded_write(&w).await.map_err(age_err)?;
            manual_review_reply(&reply)
        })
    }

    pub(super) fn safety_hub_impl(&self) -> BoxFuture<phoenix_backend::backend::SuspendedHub> {
        self.with_session(move |_, s| async move { s.rest.safety_hub().await.map(suspended_hub).map_err(hub_err) })
    }

    pub(super) fn request_review_impl(&self, violation: u64, signal: Option<u8>, note: String) -> BoxFuture<()> {
        self.with_session(move |_, s| async move {
            let w = phoenix_backend::guard::GuardedWrite::safety_request_review(violation, signal, &note);
            s.rest.guarded_write(&w).await.map(drop).map_err(|e| match e {
                ApiError::WriteBlocked { .. } => crate::api_err(e),
                e => review_err(e),
            })
        })
    }

    pub(super) fn request_suspended_review_impl(&self, violation: u64, signal: Option<u8>, note: String) -> BoxFuture<()> {
        self.spawn(move |inner| async move {
            let (token, rest) = suspended_client(&inner)?;
            let w = phoenix_backend::guard::GuardedWrite::suspended_request_review(token.expose(), violation, signal, &note);
            rest.guarded_write(&w).await.map(drop).map_err(|e| match e {
                ApiError::WriteBlocked { .. } => blocked_err(),
                e => review_err(e),
            })
        })
    }

    pub(super) fn submit_birthday_impl(&self, date: String) -> BoxFuture<Result<(), BirthdayFailure>> {
        self.with_session(move |inner, s| async move {
            Ok(submit_birthday(&s.rest, &date).await.map(|user| {
                if let Some(u) = user {
                    phoenix_backend::types::account::update_from_user(&u);
                    inner.emit(AppEvent::MeUpdate(crate::convert::user(&u)));
                }
            }))
        })
    }

    pub(super) fn send_mfa_sms_impl(&self) -> BoxFuture<String> {
        self.spawn(move |inner| async move {
            let ticket = inner.mfa_ticket.lock().clone().ok_or_else(|| err(phoenix_i18n::t!("login_mfa.error_generic").to_string()))?;
            let rest = RestClient::unauthenticated(inner.props.clone());
            rest.login_mfa_sms_send(ticket.expose()).await.map_err(mfa_err)
        })
    }

    pub(super) fn cancel_remote_auth_impl(&self) {
        if let Some(h) = self.inner.remote_auth.lock().take() {
            h.abort();
        }
    }

    pub(super) fn remote_auth_impl(&self) -> BoxFuture<ReadyData> {
        self.cancel_remote_auth_impl();
        self.spawn(move |inner| async move {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let rest = RestClient::unauthenticated(inner.props.clone());
            rest.ensure_fingerprint().await;
            let task = tokio::spawn(remote_auth::run(rest, tx, None));
            *inner.remote_auth.lock() = Some(task.abort_handle());
            while let Some(ev) = rx.recv().await {
                match ev {
                    RemoteAuthEvent::Qr(url) => inner.emit(AppEvent::RemoteAuth(RemoteAuthUpdate::Qr(url))),
                    RemoteAuthEvent::Scanned { user_id, avatar, username, .. } => {
                        let avatar = phoenix_backend::session::scanned_avatar(&user_id, avatar.as_deref());
                        inner.emit(AppEvent::RemoteAuth(RemoteAuthUpdate::Scanned { username, avatar }))
                    }
                    RemoteAuthEvent::Token(t) => {
                        inner.remote_auth.lock().take();
                        return connect(inner, Secret::new(t), true).await;
                    }
                    RemoteAuthEvent::Cancelled => return Err(err("")),
                }
            }
            match task.await {
                Ok(Err(e)) if e.captcha().is_some() => Err(err(phoenix_i18n::t!("login.captcha_failed").to_string())),
                Ok(Err(e)) => {
                    tracing_warn(&format!("remote auth failed: {}", short(&e)));
                    Err(err(phoenix_i18n::t!("login.qr_error").to_string()))
                }
                _ => Err(err("")),
            }
        })
    }

    pub(super) fn load_settings_impl(&self) -> BoxFuture<SyncedSettings> {
        self.with_session(move |inner, s| async move {
            let raw = s.rest.settings_proto().await;
            let json = match raw {
                Ok(_) => None,
                Err(_) => Some(s.rest.get_settings_json().await.map_err(api_err)?),
            };
            same_account(&inner, &s)?;
            let mut out = match json {
                Some(v) => synced_json(&v),
                None => synced_raw(&raw.map_err(api_err)?)?,
            };
            s.rest.set_locale(&out.locale);
            let consent = s.rest.get_consent().await.ok();
            same_account(&inner, &s)?;
            super::science::apply_consents(consent.as_ref());
            let email = s.rest.get_email_settings().await.ok();
            out.rest = phoenix_backend::types::synced_map::read_rest(consent.as_ref(), email.as_ref());
            Ok(out)
        })
    }

    pub(super) fn save_settings_impl(&self, patch: SettingsPatch) -> BoxFuture<SyncedSettings> {
        self.with_session(move |inner, s| async move {
            let read = |raw: &[u8]| {
                same_account(&inner, &s)?;
                synced_raw(raw)
            };
            if let SettingsPatch::Rest(id, v) = &patch {
                use phoenix_backend::types::synced_map::Rest;
                use phoenix_backend::types::synced_map::rest;
                match rest(id).map(|r| r.0) {
                    Some(Rest::Consent(k)) => {
                        s.rest.set_consent(k, *v).await.map_err(api_err)?;
                        same_account(&inner, &s)?;
                        if k == "usage_statistics" {
                            phoenix_api::rest::science::set_usage_statistics(*v);
                        }
                    }
                    Some(Rest::Email(k)) => s.rest.patch_email_setting(k, *v).await.map(|_| ()).map_err(api_err)?,
                    None => return Err(err(format!("unknown setting {id}"))),
                }
                let raw = s.rest.settings_proto().await.map_err(api_err)?;
                let mut out = read(&raw)?;
                out.rest.insert(*id, *v);
                return Ok(out);
            }
            if patch == SettingsPatch::UnsubscribeMarketing {
                use phoenix_backend::types::synced_map::MARKETING_EMAILS;
                use phoenix_backend::types::synced_map::marketing_categories;
                s.rest.unsubscribe_marketing_emails(&marketing_categories()).await.map_err(api_err)?;
                let raw = s.rest.settings_proto().await.map_err(api_err)?;
                let mut out = read(&raw)?;
                for id in MARKETING_EMAILS {
                    out.rest.insert(id, false);
                }
                return Ok(out);
            }
            if let SettingsPatch::JoinSound(guild, sound) = patch {
                let raw = s.rest.edit_settings_proto(move |raw| api_settings::with_guild_join_sound(&raw, guild, sound)).await.map_err(api_err)?;
                return read(&raw);
            }
            if let SettingsPatch::GuildPrivacy { guild, dms, activity } = patch {
                let raw = s.rest.edit_settings_proto(move |raw| api_settings::with_guild_restrictions(&raw, guild, dms, activity)).await.map_err(api_err)?;
                return read(&raw);
            }
            if let SettingsPatch::ActivityRestricted(ids) = &patch {
                let ids = ids.clone();
                let raw = s.rest.edit_settings_proto(move |raw| api_settings::with_activity_restricted(&raw, &ids)).await.map_err(api_err)?;
                return read(&raw);
            }
            if let SettingsPatch::RaidAlerts(g, a) = &patch {
                let raw = s.rest.save_guild_raid_alerts(*g, *a).await.map_err(api_err)?;
                return read(&raw);
            }
            if let SettingsPatch::Favorites(f) = &patch {
                let raw = s.rest.patch_favorites(f).await.map_err(api_err)?;
                return read(&raw);
            }
            let change = match &patch {
                SettingsPatch::Theme(t) => SettingChange::Theme(theme_to_api(*t)),
                SettingsPatch::Compact(b) => SettingChange::Compact(*b),
                SettingsPatch::DeveloperMode(b) => SettingChange::DeveloperMode(*b),
                SettingsPatch::Locale(l) => SettingChange::Locale(l.to_string()),
                SettingsPatch::AllowServerDms(b) => SettingChange::DefaultGuildsRestricted(!*b),
                SettingsPatch::Rest(..) | SettingsPatch::UnsubscribeMarketing | SettingsPatch::Favorites(..) | SettingsPatch::RaidAlerts(..) | SettingsPatch::JoinSound(..) | SettingsPatch::GuildPrivacy { .. } | SettingsPatch::ActivityRestricted(..) => unreachable!("handled above"),
                SettingsPatch::Proto(id, v) => {
                    phoenix_backend::types::synced_map::change(id, *v).ok_or_else(|| err(format!("unknown setting {id}")))?
                }
                SettingsPatch::Density(d) => SettingChange::UiDensity(density_to_proto(*d)),
            };
            let raw = s.rest.patch_setting_raw(&change).await.map_err(api_err)?;
            let r = read(&raw);
            if let Ok(set) = &r {
                s.rest.set_locale(&set.locale);
            }
            r
        })
    }
}

fn same_account(inner: &Inner, s: &std::sync::Arc<Session>) -> Result<(), phoenix_backend::backend::BackendError> {
    let now = inner.session()?;
    if std::sync::Arc::ptr_eq(&now, s) {
        return Ok(());
    }
    let (now, asked) = (now.adapter.lock().me, s.adapter.lock().me);
    if now == asked { Ok(()) } else { Err(err("")) }
}

fn short(e: &phoenix_api::Error) -> String {
    let s = e.to_string();
    s.chars().take(120).collect()
}

fn theme_to_api(t: AppTheme) -> Theme {
    match t {
        AppTheme::Dark => Theme::Dark,
        AppTheme::Light => Theme::Light,
        AppTheme::Ash => Theme::Ash,
        AppTheme::Onyx => Theme::Onyx,
    }
}

fn synced_raw(raw: &[u8]) -> Result<SyncedSettings, phoenix_backend::backend::BackendError> {
    let p = PreloadedUserSettings::decode_raw(raw).map_err(api_err)?;
    let mut s = synced(&p);
    s.proto = phoenix_backend::types::synced_map::read_all(raw);
    if let Some(e) = phoenix_api::rest::settings::custom_status_expires_ms(raw) {
        s.proto.insert(phoenix_backend::types::status::EXPIRES_KEY, e);
    }
    s.favorites = phoenix_api::rest::favorites::Favorites::from_settings(raw);
    s.join_sounds = api_settings::guild_join_sounds(raw);
    s.raid_alerts = phoenix_api::rest::settings::guild_raid_alerts(raw);
    s.custom_theme = phoenix_api::rest::settings::custom_user_theme(raw).and_then(|t| phoenix_theme::client_theme::CustomTheme::parse(&t.colors, t.angle, t.base_mix));
    Ok(s)
}

fn synced_json(v: &serde_json::Value) -> SyncedSettings {
    SyncedSettings { partial: true, ..synced(&api_settings::from_json(v)) }
}

pub fn synced(p: &PreloadedUserSettings) -> SyncedSettings {
    let d = SyncedSettings::default();
    phoenix_backend::types::account::set_activity_restricted(p.privacy.as_ref().map(|x| x.activity_restricted_guild_ids.clone()).unwrap_or_default());
    phoenix_backend::types::account::set_dm_restricted(p.privacy.as_ref().map(|x| x.restricted_guild_ids.clone()).unwrap_or_default());
    SyncedSettings {
        loaded: true,
        partial: false,
        theme: match p.theme() {
            Theme::Dark => AppTheme::Dark,
            Theme::Light => AppTheme::Light,
            Theme::Ash => AppTheme::Ash,
            Theme::Onyx => AppTheme::Onyx,
        },
        compact: p.compact(),
        developer_mode: p.developer_mode(),
        locale: p.locale().filter(|l| !l.is_empty()).map(|l| l.to_owned().into()).unwrap_or(d.locale),
        allow_server_dms: !p.default_guilds_restricted(),
        proto: Default::default(),
        rest: Default::default(),
        density: density_from_proto(p.ui_density()).unwrap_or(d.density),
        favorites: Default::default(),
        custom_theme: None,
        join_sounds: Default::default(),
        raid_alerts: Default::default(),
        responsive_density: p.ui_density() == 3,
    }
}

fn density_from_proto(v: i32) -> Option<Density> {
    match v {
        1 => Some(Density::Compact),
        2 => Some(Density::Cozy),
        0 | 3 | 4 => Some(Density::Default),
        _ => None,
    }
}

fn density_to_proto(d: Density) -> i32 {
    match d {
        Density::Compact => 1,
        Density::Cozy => 2,
        Density::Default => 4,
    }
}

pub(super) fn on_gateway(s: &Session, ev: &GatewayEvent) {
    if let GatewayEvent::Unknown { name, data } = ev
        && (name.starts_with("STAGE_INSTANCE_") || name.starts_with("GUILD_SCHEDULED_EVENT_") || name == "EMBEDDED_ACTIVITY_UPDATE_V2")
    {
        phoenix_model::guild_live::on_event(name, data);
        if name == "EMBEDDED_ACTIVITY_UPDATE_V2" {
            crate::activities::publish(data);
        }
    }
    let me = s.adapter.lock().me;
    phoenix_backend::hooks::on_gateway(&s.notify.lock(), &s.cache, me, ev);
    match ev {
        GatewayEvent::Unknown { name, data } if name == "USER_GUILD_SETTINGS_UPDATE" => std::sync::Arc::make_mut(&mut s.notify.lock()).update(data),
        GatewayEvent::Ready(_) => {
            for g in s.cache.guilds() {
                phoenix_model::guild_live::load(g.id.0, &g.stage_instances, &g.guild_scheduled_events, &g.activity_instances);
            }
        }
        GatewayEvent::ReadySupplemental(r) => {
            for g in &r.guilds {
                phoenix_model::guild_live::load_activities(g.id.0, &g.activity_instances);
            }
        }
        GatewayEvent::GuildDelete(g) => phoenix_model::guild_live::forget(g.id.0),
        GatewayEvent::GuildCreate(g) | GatewayEvent::GuildUpdate(g) => {
            if matches!(ev, GatewayEvent::GuildCreate(_)) {
                phoenix_model::guild_live::load(g.id.0, &g.stage_instances, &g.guild_scheduled_events, &g.activity_instances);
            }
            if let Some(d) = g.properties.default_message_notifications {
                std::sync::Arc::make_mut(&mut s.notify.lock()).set_default(g.id.0, phoenix_backend::types::notify_prefs::Level::from_default(Some(d)));
            }
        }
        _ => {}
    }
}

impl DiscordBackend {
    pub(super) fn auth_sessions_impl(&self) -> BoxFuture<Option<Vec<phoenix_backend::types::sessions::Session>>> {
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, "/auth/sessions", None).await.map_err(api_err)?;
            Ok(v.get("user_sessions").is_some().then(|| phoenix_backend::types::sessions::parse(&v)))
        })
    }

    pub(super) fn deauthorize_app_impl(&self, token_id: u64) -> BoxFuture<()> {
        self.with_session(move |_, s| async move {
            let (_, path) = phoenix_backend::types::authorized_apps::deauth_request(token_id);
            s.rest.request_json(reqwest::Method::DELETE, &path, None).await.map_err(api_err)?;
            Ok(())
        })
    }

    pub(super) fn account_standing_impl(&self) -> BoxFuture<Option<u64>> {
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, "/safety-hub/@me", None).await.map_err(api_err)?;
            Ok(v.get("account_standing").and_then(|a| a.get("state")).and_then(serde_json::Value::as_u64))
        })
    }

    pub(super) fn family_links_impl(&self) -> BoxFuture<Option<Vec<phoenix_backend::types::family::FamilyLink>>> {
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, "/users/@me/linked-users", None).await.map_err(api_err)?;
            Ok(phoenix_backend::types::family::parse(&v))
        })
    }

    pub(super) fn logout_sessions_impl(&self, hashes: Vec<String>) -> BoxFuture<()> {
        self.with_session(move |_, s| async move {
            let Some((_, path, body)) = phoenix_backend::types::sessions::logout_request(&hashes) else { return Ok(()) };
            s.rest.request_json(reqwest::Method::POST, path, Some(body)).await.map_err(api_err)?;
            Ok(())
        })
    }
}

impl DiscordBackend {
    pub(super) fn billing_impl(&self) -> BoxFuture<Option<phoenix_backend::types::billing::Billing>> {
        use phoenix_backend::types::billing as b;
        self.with_session(move |_, s| async move {
            let get = |p: String| {
                let rest = s.rest.clone();
                async move { rest.request_json(reqwest::Method::GET, &p, None).await.ok() }
            };
            let raw_sources = get("/users/@me/billing/payment-sources".into()).await.unwrap_or(serde_json::Value::Null);
            let sources = b::mark_default(b::parse_sources(&raw_sources));
            let history = get(b::history_path(None, b::FIRST_PAGE)).await.map(|v| b::parse_history(&v));
            let failed = history.is_none();
            let b::History { receipts: payments, cursor } = history.unwrap_or_default();
            let code = get("/users/@me/billing/country-code".into())
                .await
                .and_then(|v| v.get("country_code").and_then(serde_json::Value::as_str).map(str::to_owned));
            let country = b::source_country(&raw_sources, code);
            Ok(Some(b::Billing { country, sources, payments, cursor, failed }))
        })
    }

    pub(super) fn activity_test_mode_impl(&self, app: phoenix_model::Id) -> BoxFuture<Option<String>> {
        self.with_session(move |_, s| async move {
            if s.rest.request_json(reqwest::Method::GET, &format!("/activities/{}/test-mode", app.0), None).await.is_err() {
                return Ok(None);
            }
            let name = s
                .rest
                .request_json(reqwest::Method::GET, &format!("/oauth2/applications/{}/rpc", app.0), None)
                .await
                .ok()
                .and_then(|v| v.get("name").and_then(serde_json::Value::as_str).map(str::to_owned));
            Ok(Some(name.unwrap_or_else(|| app.0.to_string())))
        })
    }

    pub(super) fn billing_history_impl(&self, before: Option<String>, limit: u32) -> BoxFuture<Option<phoenix_backend::types::billing::History>> {
        use phoenix_backend::types::billing as b;
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, &b::history_path(before.as_deref(), limit), None).await.map_err(api_err)?;
            Ok(Some(b::parse_history(&v)))
        })
    }

    pub(super) fn subscriptions_impl(&self) -> BoxFuture<Option<phoenix_backend::types::subscriptions::Subs>> {
        
        self.with_session(move |_, s| async move {
            let get = |p: String| {
                let rest = s.rest.clone();
                async move { rest.request_json(reqwest::Method::GET, &p, None).await.ok() }
            };
            let me = s.cache.current_user().map(|u| u.id.0).unwrap_or(0);
            let mut squad = None;
            if let Some(m) = get("/users/@me/premium-group/membership".into()).await
                && let Some(id) = m.get("subscription_id").and_then(serde_json::Value::as_str)
                && let Some(v) = get(format!("/users/@me/billing/subscriptions/{id}/members")).await
            {
                squad = Some(crate::squad::parse_members(&v, me));
            }
            let credits = get(format!("/users/@me/applications/{}/entitlements?exclude_consumed=true", phoenix_backend::types::subscriptions::NITRO_APP))
                .await
                .map(|v| phoenix_backend::types::subscriptions::parse_credits(&v))
                .unwrap_or_default();
            let personal = get("/users/@me/billing/subscriptions".into()).await
                .and_then(|value| phoenix_backend::types::subscriptions::parse_subscriptions(&value));
            Ok(Some(phoenix_backend::types::subscriptions::Subs { squad, credits, personal }))
        })
    }
}

impl DiscordBackend {
    pub(super) fn guild_affinities_impl(&self) -> BoxFuture<Vec<phoenix_model::Id>> {
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, "/users/@me/affinities/guilds", None).await.map_err(api_err)?;
            Ok(parse_guild_affinities(&v))
        })
    }

    pub(super) fn user_affinities_impl(&self) -> BoxFuture<Vec<phoenix_backend::types::friends::Affinity>> {
        self.with_session(move |_, s| async move {
            let consent = s.rest.get_consent().await.map_err(api_err)?;
            if !phoenix_backend::types::friends::personalization_consented(&consent) {
                return Ok(Vec::new());
            }
            let v = s.rest.request_json(reqwest::Method::GET, "/users/@me/affinities/v2/users", None).await.map_err(api_err)?;
            Ok(phoenix_backend::types::friends::parse_affinities(&v))
        })
    }

    pub(super) fn authorized_apps_impl(&self) -> BoxFuture<Option<Vec<phoenix_backend::types::authorized_apps::AuthorizedApp>>> {
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, "/oauth2/tokens", None).await.map_err(api_err)?;
            Ok(Some(phoenix_backend::types::authorized_apps::parse(&v)))
        })
    }
    pub(super) fn user_connections_impl(&self) -> BoxFuture<Option<Vec<phoenix_backend::types::connections::LinkedAccount>>> {
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, "/users/@me/connections", None).await.map_err(api_err)?;
            Ok(Some(phoenix_backend::types::connections::parse(&v)))
        })
    }

    pub(super) fn partner_perk_impl(&self) -> BoxFuture<Option<phoenix_backend::types::partner_perk::PartnerPerk>> {
        self.with_session(move |_, s| async move {
            use phoenix_backend::types::partner_perk::{UNKNOWN_ACTIVATION, parse, status_path};
            match s.rest.request_json(reqwest::Method::GET, &status_path(), None).await {
                Ok(v) => Ok(parse(&v)),
                Err(ApiError::Api { body, .. }) if body.code == UNKNOWN_ACTIVATION => Ok(None),
                Err(e) => Err(api_err(e)),
            }
        })
    }

    pub(super) fn connection_authorize_impl(&self, path: String) -> BoxFuture<Option<String>> {
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, &path, None).await.map_err(api_err)?;
            Ok(v.get("url").and_then(serde_json::Value::as_str).filter(|u| u.starts_with("https://")).map(str::to_owned))
        })
    }
}

async fn submit_birthday(rest: &RestClient, date: &str) -> Result<Option<phoenix_api::models::User>, BirthdayFailure> {
    let w = phoenix_backend::guard::GuardedWrite::date_of_birth(date);
    let reply = rest.guarded_write(&w).await.map_err(birthday_failure)?;
    Ok(serde_json::from_value(reply).ok())
}

fn birthday_failure(e: ApiError) -> BirthdayFailure {
    if matches!(e, ApiError::WriteBlocked { .. }) {
        return BirthdayFailure::Message(phoenix_i18n::t!("acct.blocked").to_string());
    }
    if let ApiError::Api { body, raw, .. } = &e {
        let flat = serde_json::from_str::<serde_json::Value>(raw).unwrap_or_default();
        let field = |name: &str| body.field_error(name).or_else(|| flat.get(name)?.get(0)?.as_str().map(str::to_owned));
        if let Some(message) = field("date_of_birth") {
            return BirthdayFailure::Underage(message);
        }
        if field("username").is_some() {
            return BirthdayFailure::Message(phoenix_i18n::t!("birthday.invalid_username").to_string());
        }
    }
    BirthdayFailure::Message(crate::api_err(e).0)
}

#[cfg(test)]
mod birthday_tests {
    use super::*;

    fn api(body: &str) -> ApiError {
        ApiError::Api { status: 400, body: Box::new(serde_json::from_str(body).unwrap_or_default()), raw: body.to_owned() }
    }

    #[test]
    fn a_date_of_birth_error_means_too_young() {
        let nested = r#"{"message":"Invalid Form Body","code":50035,"errors":{"date_of_birth":{"_errors":[{"code":"X","message":"Too young"}]}}}"#;
        assert_eq!(birthday_failure(api(nested)), BirthdayFailure::Underage("Too young".into()));
        assert_eq!(birthday_failure(api(r#"{"date_of_birth":["Too young"]}"#)), BirthdayFailure::Underage("Too young".into()));
        assert_eq!(birthday_failure(api(r#"{"message":"Nope","code":0}"#)), BirthdayFailure::Message(crate::api_err(api(r#"{"message":"Nope","code":0}"#)).0));
        assert_eq!(
            birthday_failure(api(r#"{"username":["bad"]}"#)),
            BirthdayFailure::Message(phoenix_i18n::t!("birthday.invalid_username").to_string())
        );
    }

    #[tokio::test]
    async fn the_birthday_is_not_sent_while_writes_are_disabled() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let rest = RestClient::with_base(Some("test-token".into()), phoenix_api::ClientProperties::linux_desktop(), base);
        let refused = submit_birthday(&rest, "2000-01-31").await.unwrap_err();
        assert_eq!(refused, BirthdayFailure::Message(phoenix_i18n::t!("acct.blocked").to_string()));
        let accepted = tokio::time::timeout(std::time::Duration::from_millis(200), listener.accept()).await;
        assert!(accepted.is_err(), "a refused write opened a connection");
    }
}

pub fn parse_guild_affinities(v: &serde_json::Value) -> Vec<phoenix_model::Id> {
    v.get("guild_affinities")
        .and_then(serde_json::Value::as_array)
        .map(|a| a.iter().filter_map(|e| e.get("guild_id")?.as_str()?.parse().ok().map(phoenix_model::Id)).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod density_tests {
    use super::*;

    #[test]
    fn an_unset_density_reads_as_default_like_the_client() {
        assert_eq!(density_from_proto(0), Some(Density::Default));
        assert_eq!(density_from_proto(1), Some(Density::Compact));
        assert_eq!(density_from_proto(2), Some(Density::Cozy));
        assert_eq!(density_from_proto(3), Some(Density::Default));
        assert_eq!(density_from_proto(4), Some(Density::Default));
        assert_eq!(density_from_proto(9), None);
    }
}

#[cfg(test)]
mod affinity_tests {
    #[test]
    fn keeps_the_server_order() {
        let v = serde_json::json!({"guild_affinities": [{"guild_id": "30", "affinity": 1.5}, {"guild_id": "10", "affinity": 9.0}, {"affinity": 2.0}]});
        assert_eq!(super::parse_guild_affinities(&v), vec![phoenix_model::Id(30), phoenix_model::Id(10)]);
    }
}

#[cfg(test)]
mod mfa_tests {
    use super::*;
    use phoenix_api::error::ApiErrorBody;

    fn api(status: u16, code: u32, message: &str) -> ApiError {
        ApiError::Api { status, body: Box::new(ApiErrorBody { code, message: message.into(), ..Default::default() }), raw: String::new() }
    }

    #[test]
    fn login_mfa_errors_show_what_the_client_shows() {
        let refused = mfa_err(api(400, 60008, "Invalid two-factor code"));
        assert!(refused.is_rejected());
        assert_eq!(refused.user_message(), "Invalid two-factor code");
        assert!(mfa_err(api(400, 60006, "Invalid two-factor auth ticket")).is_expired_ticket());
        assert!(!mfa_err(api(500, 0, "boom")).is_rejected());
        assert_eq!(mfa_err(api(401, 0, "")).0, phoenix_i18n::t!("login_mfa.error_generic").to_string());
        let limited = mfa_err(ApiError::RateLimited { retry_after: std::time::Duration::from_secs(30), global: false });
        assert!(limited.is_rate_limited() && limited.0.contains("30"));
        let captcha = mfa_err(ApiError::CaptchaRequired { sitekey: None, body: Box::default() });
        assert!(captcha.0.contains("captcha"));
    }

    #[test]
    fn invalid_form_body_shows_the_field_messages_not_the_generic_one() {
        let body: ApiErrorBody = serde_json::from_str(
            r#"{"message":"Corps de formulaire non valide","code":50035,"errors":{"login":{"_errors":[{"code":"INVALID_LOGIN","message":"Identifiant ou mot de passe invalide."}]},"password":{"_errors":[{"code":"INVALID_LOGIN","message":"Identifiant ou mot de passe invalide."}]}}}"#,
        )
        .unwrap();
        let e = super::super::login_err(ApiError::Api { status: 400, body: Box::new(body), raw: String::new() });
        let (login, password) = BackendError::field_errors(&e.0).unwrap();
        assert_eq!(login, Some("Identifiant ou mot de passe invalide."));
        assert_eq!(password, Some("Identifiant ou mot de passe invalide."));
        let only_pw: ApiErrorBody = serde_json::from_str(
            r#"{"message":"Invalid Form Body","code":50035,"errors":{"password":{"_errors":[{"code":"BASE_TYPE_REQUIRED","message":"This field is required"}]}}}"#,
        )
        .unwrap();
        let e = super::super::login_err(ApiError::Api { status: 400, body: Box::new(only_pw), raw: String::new() });
        assert_eq!(BackendError::field_errors(&e.0), Some((None, Some("This field is required"))));
        let birthday: ApiErrorBody = serde_json::from_str(
            r#"{"message":"Invalid Form Body","code":50035,"errors":{"date_of_birth":{"_errors":[{"code":"DATE_TYPE","message":"You need to be 13 or older"}]}}}"#,
        )
        .unwrap();
        let e = super::super::login_err(ApiError::Api { status: 400, body: Box::new(birthday), raw: String::new() });
        assert_eq!(BackendError::field_errors(&e.0), Some((Some("You need to be 13 or older"), None)));
        let bare = super::super::login_err(api(400, 50035, "Invalid Form Body"));
        assert!(BackendError::field_errors(&bare.0).is_none());
        assert_eq!(bare.0, "Invalid Form Body");
        let captcha = super::super::login_err(ApiError::CaptchaRequired { sitekey: Some("k".into()), body: Box::default() });
        assert!(!captcha.0.contains("Some(") && !captcha.0.contains("sitekey"));
    }

    #[test]
    fn login_states_follow_the_client() {
        use phoenix_backend::backend::AccountStatus;
        assert_eq!(super::super::login_err(api(400, 20013, "Account disabled")).account_status(), Some(AccountStatus::Disabled));
        assert_eq!(
            super::super::login_err(api(400, 20011, "Account scheduled for deletion")).account_status(),
            Some(AccountStatus::ScheduledForDeletion)
        );
        let location: ApiErrorBody = serde_json::from_str(
            r#"{"message":"Invalid Form Body","code":50035,"errors":{"login":{"_errors":[{"code":"ACCOUNT_LOGIN_VERIFICATION_EMAIL","message":"New login location detected, please check your e-mail."}]}}}"#,
        )
        .unwrap();
        let e = super::super::login_err(ApiError::Api { status: 400, body: Box::new(location), raw: String::new() });
        assert_eq!(BackendError::field_errors(&e.0), Some((Some("New login location detected, please check your e-mail."), None)));
        let limited = super::super::login_err(ApiError::RateLimited { retry_after: std::time::Duration::from_secs(12), global: false });
        assert!(limited.0.contains("12") && limited.account_status().is_none());
    }
}

#[cfg(test)]
mod register_tests {
    use super::*;
    use phoenix_api::error::ApiErrorBody;

    fn api(status: u16, body: serde_json::Value) -> ApiError {
        let body: ApiErrorBody = serde_json::from_value(body).unwrap();
        ApiError::Api { status, body: Box::new(body), raw: String::new() }
    }

    fn message(key: &str) -> RegisterFailure {
        RegisterFailure::Message(phoenix_i18n::t(key, &[]).to_string())
    }

    #[test]
    fn every_refusal_reaches_the_form() {
        let limited = |ms| register_failure(ApiError::RateLimited { retry_after: Duration::from_millis(ms), global: false });
        assert_eq!(limited(1200), RegisterFailure::RetryAfter(2));
        assert_eq!(limited(0), RegisterFailure::RetryAfter(1));
        let captcha = ApiError::CaptchaRequired { sitekey: None, body: Default::default() };
        assert_eq!(register_failure(captcha), message("login.captcha_failed"));
        let fields = serde_json::json!({"code": 50035, "message": "Invalid Form Body", "errors": {
            "email": {"_errors": [{"message": "Taken."}, {"message": "Invalid."}]},
            "date_of_birth": {"_errors": [{"message": "Too young."}]},
        }});
        assert_eq!(
            register_failure(api(400, fields)),
            RegisterFailure::Fields(vec![
                ("email".into(), "Taken.".into()),
                ("email".into(), "Invalid.".into()),
                ("date_of_birth".into(), "Too young.".into()),
            ])
        );
        let other = serde_json::json!({"message": "Invalid Form Body", "errors": {"invite": {"_errors": [{"message": "Bad invite."}]}}});
        assert_eq!(register_failure(api(400, other)), RegisterFailure::Message("Bad invite.".into()));
        assert_eq!(register_failure(api(403, serde_json::json!({"message": "Nope"}))), RegisterFailure::Message("Nope".into()));
        assert_eq!(register_failure(api(502, serde_json::json!({}))), message("login_mfa.error_generic"));
        assert_eq!(register_failure(ApiError::Protocol("x".into())), message("login_mfa.error_generic"));
    }
}

#[cfg(test)]
mod age_tests {
    use super::*;
    use phoenix_backend::backend::{AgeCheck, SUSPENDED_EXPIRED};

    fn refusal(status: u16, body: &str) -> ApiError {
        ApiError::Api { status, body: Box::new(serde_json::from_str(body).unwrap_or_default()), raw: body.to_owned() }
    }

    #[test]
    fn every_status_has_its_own_outcome_and_errors_stay_errors() {
        let check = |status: u64| age_reply(Ok(serde_json::json!({ "status": status }))).map_err(|e| e.0);
        assert_eq!(check(1), Ok(AgeCheck::Pending));
        assert_eq!(check(2), Ok(AgeCheck::Verified));
        assert_eq!(check(3), Ok(AgeCheck::OtherViolations));
        assert_eq!(check(4), Ok(AgeCheck::Underage));
        assert_eq!(check(5), Ok(AgeCheck::ManualReview));
        assert_eq!(check(9), Err(String::new()));
        let expired = age_reply(Err(refusal(400, r#"{"message":"expired","code":20087}"#))).unwrap_err();
        assert_eq!(expired.0, SUSPENDED_EXPIRED);
        assert_eq!(age_reply(Err(refusal(500, "{}"))).unwrap_err().0, "");
    }

    #[test]
    fn the_method_list_keeps_the_footer_the_banner_and_the_provider() {
        let reply = serde_json::from_str(r#"{"methods":[{"method":1,"vendor":2,"title":"t","provided_by":"p"}],"footer_message":"f","outage_banner_message":"o"}"#).unwrap();
        let list = age_methods(reply);
        assert_eq!((list.footer.as_str(), list.outage.as_str(), list.methods[0].provided_by.as_str()), ("f", "o", "p"));
    }

    #[test]
    fn manual_review_answers_and_pages_are_told_apart() {
        use phoenix_backend::backend::ManualReviewReply;
        let read = |body: &str| manual_review_reply(&serde_json::from_str(body).unwrap());
        assert_eq!(read(r#"{"status":"submitted"}"#).unwrap(), ManualReviewReply::Submitted);
        assert_eq!(
            read(r#"{"status":"decided_teen","teen_age_range":"13-15","decided_passed":true}"#).unwrap(),
            ManualReviewReply::DecidedTeen { range: "13-15".into(), passed: true }
        );
        assert_eq!(read(r#"{"verification_webview_url":"https://x.test/"}"#).unwrap(), ManualReviewReply::Page("https://x.test/".into()));
        for bad in [r#"{}"#, r#"{"verification_webview_url":"file:///etc/passwd"}"#] {
            assert_eq!(read(bad).unwrap_err().0, phoenix_i18n::t!("login.age.failed"));
        }
    }

    #[test]
    fn only_eligibility_four_makes_the_age_check_global() {
        let hub = |codes: &str| suspended_hub(serde_json::from_str(&format!(r#"{{"appeal_eligibility":{codes}}}"#)).unwrap());
        assert!(hub("[3]").age_verify && !hub("[3]").age_verify_global);
        assert!(hub("[4]").age_verify && hub("[4]").age_verify_global);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn settings_read_from_the_json_fallback_are_marked_partial() {
        let s = super::synced_json(&serde_json::json!({"default_guilds_restricted": true}));
        assert!(s.loaded && s.partial && !s.allow_server_dms);
        assert!(!super::synced_raw(&[]).unwrap().partial);
    }
}
