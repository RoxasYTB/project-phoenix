use std::sync::atomic::{AtomicUsize, Ordering};

use futures_util::{SinkExt, StreamExt};
use phoenix_backend::backend::Backend;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;

use super::*;
use crate::store::MemoryStore;

type OnMe = Arc<dyn Fn() + Send + Sync>;

const REFUSED: &str = "Your session is no longer valid. Please log in again.";

#[derive(Default)]
struct Accounts {
    main: MemoryStore,
    account: MemoryStore,
}

impl TokenStore for Accounts {
    fn load(&self) -> Result<Option<Secret>, String> {
        self.main.load()
    }
    fn save(&self, token: &Secret) -> Result<(), String> {
        self.main.save(token)
    }
    fn clear(&self) -> Result<(), String> {
        self.main.clear()
    }
    fn load_account(&self, _: u64) -> Result<Option<Secret>, String> {
        self.account.load()
    }
    fn save_account(&self, _: u64, token: &Secret) -> Result<(), String> {
        self.account.save(token)
    }
    fn clear_account(&self, _: u64) -> Result<(), String> {
        self.account.clear()
    }
}

fn accounts() -> Arc<Accounts> {
    let store = Arc::new(Accounts::default());
    store.main.save(&Secret::new("dead-token")).unwrap();
    store.account.save(&Secret::new("dead-token")).unwrap();
    store
}

async fn refusing_rest(on_me: OnMe) -> String {
    fake_rest("401 Unauthorized", r#"{"message":"401: Unauthorized","code":0}"#, on_me).await
}

fn value(store: &MemoryStore) -> Option<String> {
    store.load().unwrap().map(|t| t.expose().to_owned())
}

async fn fake_rest(me_status: &'static str, me_body: &'static str, on_me: OnMe) -> String {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let on_me = on_me.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16384];
                let mut len = 0;
                while !buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut buf[len..]).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => len += n,
                    }
                }
                let me = buf[..len].starts_with(b"GET /users/@me ");
                if me {
                    on_me();
                }
                let (status, body) = if me { (me_status, me_body) } else { ("200 OK", "{}") };
                let resp = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}", body.len());
                let _ = s.write_all(resp.as_bytes()).await;
            });
        }
    });
    base
}

async fn fake_gateway(close: Option<u16>) -> (String, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", l.local_addr().unwrap());
    let connections = Arc::new(AtomicUsize::new(0));
    let count = connections.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = l.accept().await {
            count.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let Ok(mut ws) = tokio_tungstenite::accept_async(tcp).await else { return };
                if let Some(code) = close {
                    let _ = ws.send(WsMessage::Close(Some(CloseFrame { code: code.into(), reason: "Authentication failed.".into() }))).await;
                }
                while let Some(Ok(_)) = ws.next().await {}
            });
        }
    });
    (url, connections)
}

fn backend(api_base: String, gateway_url: String, store: Arc<dyn TokenStore>) -> DiscordBackend {
    let inner = Inner {
        rt: phoenix_api::net::handle(),
        sink: Mutex::new(None),
        session: Mutex::new(None),
        mfa_ticket: Mutex::new(None),
        mfa_instance: Mutex::new(None),
        mfa_opts: Mutex::new(Default::default()),
        suspended_token: Mutex::new(None),
        remote_auth: Mutex::new(None),
        pre_rest: Mutex::new(None),
        register_rest: Mutex::new(None),
        register_cancel: Default::default(),
        pre_session_pages: Mutex::new(Vec::new()),
        store,
        commits: Default::default(),
        saved_token: Mutex::new(None),
        props: ClientProperties::default(),
        api_base,
        gateway_url,
    };
    DiscordBackend { inner: Arc::new(inner) }
}

async fn refused(login: BoxFuture<ReadyData>) {
    let res = tokio::time::timeout(Duration::from_secs(20), login).await.expect("the refusal must end the login");
    let Err(e) = res else { panic!("a refused token cannot log in") };
    assert_eq!(e.user_message(), REFUSED);
}

async fn assert_refused(rest: String, gateway: String) {
    let store = accounts();
    let b = backend(rest, gateway, store.clone());
    static NEXT: AtomicUsize = AtomicUsize::new(990_000);
    let channel = NEXT.fetch_add(1, Ordering::SeqCst) as u64;
    msg_cache::put_with(channel, &[], true);
    assert!(msg_cache::peek(channel).is_some());
    refused(b.restore_session().unwrap()).await;
    assert!(msg_cache::peek(channel).is_none(), "the refused account's messages are dropped");
    assert_eq!(value(&store.main), None, "the dead token is forgotten");
    assert!(b.inner.session.lock().is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rest_401_at_startup_returns_to_login() {
    let rest = refusing_rest(Arc::new(|| {})).await;
    let (gateway, _) = fake_gateway(None).await;
    assert_refused(rest, gateway).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_4004_close_at_startup_returns_to_login_without_reconnecting() {
    let rest = fake_rest("200 OK", r#"{"id":"1","username":"a","discriminator":"0"}"#, Arc::new(|| {})).await;
    let (gateway, connections) = fake_gateway(Some(4004)).await;
    assert_refused(rest, gateway).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(connections.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_saved_while_restoring_survives_the_refusal() {
    let store = accounts();
    let other = store.clone();
    let rest = refusing_rest(Arc::new(move || other.main.save(&Secret::new("valid-token")).unwrap())).await;
    let (gateway, _) = fake_gateway(None).await;
    let b = backend(rest, gateway, store.clone());
    refused(b.restore_session().unwrap()).await;
    assert_eq!(value(&store.main).as_deref(), Some("valid-token"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_account_switch_only_forgets_the_refused_token() {
    let store = accounts();
    let rest = refusing_rest(Arc::new(|| {})).await;
    let (gateway, _) = fake_gateway(None).await;
    refused(backend(rest, gateway.clone(), store.clone()).switch_account(1)).await;
    assert_eq!(value(&store.account), None);

    let store = accounts();
    let other = store.clone();
    let rest = refusing_rest(Arc::new(move || other.account.save(&Secret::new("valid-token")).unwrap())).await;
    refused(backend(rest, gateway, store.clone()).switch_account(1)).await;
    assert_eq!(value(&store.account).as_deref(), Some("valid-token"));
}

async fn token_rest() -> String {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16384];
                let mut len = 0;
                while !buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut buf[len..]).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => len += n,
                    }
                }
                let head = String::from_utf8_lossy(&buf[..len]).into_owned();
                let me = head.starts_with("GET /users/@me ");
                let (status, body) = match me {
                    true if head.contains("dead-token") => ("401 Unauthorized", r#"{"message":"401: Unauthorized","code":0}"#),
                    true => ("200 OK", r#"{"id":"2","username":"b","discriminator":"0"}"#),
                    false => ("200 OK", "{}"),
                };
                let resp = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}", body.len());
                let _ = s.write_all(resp.as_bytes()).await;
            });
        }
    });
    base
}

async fn ready_gateway() -> String {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((tcp, _)) = l.accept().await {
            tokio::spawn(async move {
                let Ok(mut ws) = tokio_tungstenite::accept_async(tcp).await else { return };
                let hello = r#"{"op":10,"d":{"heartbeat_interval":45000}}"#;
                let ready = r#"{"op":0,"s":1,"t":"READY","d":{"v":9,"user":{"id":"2","username":"b","discriminator":"0"},"session_id":"s","guilds":[]}}"#;
                if ws.send(WsMessage::Text(hello.into())).await.is_err() {
                    return;
                }
                let _ = ws.next().await;
                let _ = ws.send(WsMessage::Text(ready.into())).await;
                while let Some(Ok(_)) = ws.next().await {}
            });
        }
    });
    url
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_switch_keeps_the_running_session_and_its_token() {
    let store = accounts();
    store.main.save(&Secret::new("valid-token")).unwrap();
    store.account.save(&Secret::new("valid-token")).unwrap();
    let b = backend(token_rest().await, ready_gateway().await, store.clone());
    tokio::time::timeout(Duration::from_secs(20), b.switch_account(2)).await.unwrap().unwrap();
    let session = b.inner.session.lock().clone().unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    store.account.save(&Secret::new("dead-token")).unwrap();
    refused(b.switch_account(3)).await;
    assert!(b.inner.session.lock().clone().is_some_and(|s| Arc::ptr_eq(&s, &session)));
    assert_eq!(value(&store.main).as_deref(), Some("valid-token"));
    b.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_restore_that_fails_after_a_switch_is_superseded() {
    let store = accounts();
    store.account.save(&Secret::new("valid-token")).unwrap();
    let commits = Arc::new(Mutex::new(None::<Arc<Inner>>));
    let seen = commits.clone();
    let rest = refusing_rest(Arc::new(move || {
        if let Some(inner) = seen.lock().as_ref() {
            inner.commits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }))
    .await;
    let (gateway, _) = fake_gateway(None).await;
    let b = backend(rest, gateway, store.clone());
    *commits.lock() = Some(b.inner.clone());
    let res = tokio::time::timeout(Duration::from_secs(20), b.restore_session().unwrap()).await.unwrap();
    assert!(res.err().unwrap().is_superseded());
    assert_eq!(value(&store.main), None, "the dead token is still forgotten");
}

type Requests = Arc<Mutex<Vec<(String, String)>>>;

async fn register_rest(me_status: &'static str) -> (String, Requests) {
    register_server(me_status, ("201 Created", r#"{"token":"new-token"}"#), Duration::ZERO).await
}

async fn register_server(me_status: &'static str, reply: (&'static str, &'static str), delay: Duration) -> (String, Requests) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let requests = Requests::default();
    let seen = requests.clone();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let seen = seen.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16384];
                let mut len = 0;
                let (head, sent) = loop {
                    match s.read(&mut buf[len..]).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => len += n,
                    }
                    let text = String::from_utf8_lossy(&buf[..len]).into_owned();
                    let Some((head, sent)) = text.split_once("\r\n\r\n") else { continue };
                    let head = head.to_ascii_lowercase();
                    let want = head.lines().find_map(|l| l.strip_prefix("content-length:")?.trim().parse::<usize>().ok()).unwrap_or(0);
                    if sent.len() >= want {
                        break (head, sent.to_owned());
                    }
                };
                let post = head.starts_with("post /auth/register ");
                let (status, body) = if head.starts_with("get /experiments") {
                    ("200 OK", r#"{"fingerprint":"fp.test","assignments":[]}"#)
                } else if head.starts_with("get /auth/location-metadata ") {
                    ("200 OK", r#"{"consent_required":false,"promotional_email_opt_in":{"required":true,"pre_checked":true}}"#)
                } else if post {
                    reply
                } else if head.starts_with("get /users/@me ") {
                    (me_status, r#"{"id":"2","username":"b","discriminator":"0"}"#)
                } else {
                    ("200 OK", "{}")
                };
                seen.lock().push((head, sent));
                if post {
                    tokio::time::sleep(delay).await;
                }
                let resp = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}", body.len());
                let _ = s.write_all(resp.as_bytes()).await;
            });
        }
    });
    (base, requests)
}

fn registration() -> phoenix_backend::types::auth::RegisterRequest {
    phoenix_backend::types::auth::RegisterRequest {
        email: "new@phoenix.test".into(),
        username: "newuser".into(),
        password: "correct horse".into(),
        date_of_birth: "2000-01-02".into(),
        consent: true,
        ..Default::default()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn register_creates_the_account_then_connects() {
    let store = Arc::new(Accounts::default());
    let (rest, requests) = register_rest("200 OK").await;
    let b = backend(rest, ready_gateway().await, store.clone());
    assert!(!b.registration_available());
    let meta = b.location_metadata().await.unwrap();
    assert!(!meta.consent_required);
    assert!(meta.promo_email.is_some_and(|p| p.required && p.pre_checked));
    let res = tokio::time::timeout(Duration::from_secs(20), b.register(registration())).await.unwrap().unwrap();
    assert!(res.is_ok());
    let posts: Vec<_> = requests.lock().iter().filter(|r| r.0.starts_with("post /auth/register ")).cloned().collect();
    assert_eq!(posts.len(), 1);
    let body: serde_json::Value = serde_json::from_str(&posts[0].1).unwrap();
    assert_eq!(body["fingerprint"], "fp.test");
    assert!(posts[0].0.contains("x-fingerprint: fp.test"));
    assert!(!posts[0].0.contains("authorization:"));
    assert_eq!(value(&store.main).as_deref(), Some("new-token"));
    assert!(b.inner.register_rest.lock().is_none());
    b.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_created_account_that_cannot_log_in_says_so() {
    let (rest, _) = register_rest("401 Unauthorized").await;
    let b = backend(rest, ready_gateway().await, Arc::new(Accounts::default()));
    let res = tokio::time::timeout(Duration::from_secs(20), b.register(registration())).await.unwrap().unwrap();
    let message = phoenix_i18n::t!("register.created_login").to_string();
    assert_eq!(res.err(), Some(phoenix_backend::types::auth::RegisterFailure::Message(message)));
}

#[derive(Clone, Default)]
struct Journal(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Journal {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn a_refused_registration_is_journaled_without_personal_data() {
    let refusal = r#"{"message":"Invalid Form Body","code":50035,"errors":{"email":{"_errors":[{"code":"EMAIL_ALREADY_REGISTERED","message":"server text new@phoenix.test"}]},"username":{"_errors":[{"code":"newuser is taken","message":"x"}]}}}"#;
    let (rest, requests) = register_server("200 OK", ("400 Bad Request", refusal), Duration::ZERO).await;
    let b = backend(rest, String::new(), Arc::new(Accounts::default()));
    let journal = Journal::default();
    let writer = journal.clone();
    let subscriber = tracing_subscriber::fmt().with_ansi(false).with_max_level(tracing::Level::WARN).with_writer(move || writer.clone()).finish();
    let guard = tracing::subscriber::set_default(subscriber);
    assert!(crate::account::create_account(&b.inner, &registration()).await.is_err());
    drop(guard);
    assert_eq!(posts(&requests), 1);
    let log = String::from_utf8(journal.0.lock().clone()).unwrap();
    let log = phoenix_base::logging::redact(&log);
    for kept in [
        "status 400 code 50035",
        "fields=email/EMAIL_ALREADY_REGISTERED,username/?",
        "email filled",
        "password filled",
        "global_name empty",
        "invite null",
        "phone_token absent",
        "guild_template_code absent",
        "promotional_email_opt_in absent",
        "fingerprint filled",
        "fp_header same",
    ] {
        assert!(log.contains(kept), "{kept} missing from {log}");
    }
    for secret in ["new@phoenix.test", "newuser", "correct horse", "2000-01-02", "fp.test", "server text", "Invalid Form Body"] {
        assert!(!log.contains(secret), "{secret} leaked");
    }
}

fn posts(requests: &Requests) -> usize {
    requests.lock().iter().filter(|r| r.0.starts_with("post /auth/register ")).count()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rate_limited_registration_is_not_sent_again_before_its_deadline() {
    let (rest, requests) = register_server("200 OK", ("429 Too Many Requests", r#"{"retry_after":30}"#), Duration::ZERO).await;
    let b = backend(rest, ready_gateway().await, Arc::new(Accounts::default()));
    for _ in 0..2 {
        let res = tokio::time::timeout(Duration::from_secs(3), b.register(registration())).await.expect("no sleeping").unwrap();
        assert!(matches!(res.err(), Some(phoenix_backend::types::auth::RegisterFailure::RetryAfter(1..=30))));
        b.cancel_register();
    }
    assert_eq!(posts(&requests), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_closed_registration_never_replaces_another_session() {
    let store = Arc::new(Accounts::default());
    let (rest, requests) = register_server("200 OK", ("201 Created", r#"{"token":"new-token"}"#), Duration::from_millis(500)).await;
    let b = backend(rest, ready_gateway().await, store.clone());
    let late = b.register(registration());
    while posts(&requests) == 0 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    b.cancel_register();
    b.login(Credentials::Token("other-token".into())).await.unwrap();
    let session = b.inner.session.lock().clone().unwrap();
    assert!(late.await.err().unwrap().is_superseded());
    let unsent = b.register(registration());
    b.cancel_register();
    assert!(unsent.await.err().unwrap().is_superseded());
    let late = b.register(registration());
    b.inner.commits.fetch_add(1, Ordering::SeqCst);
    assert!(late.await.err().unwrap().is_superseded());
    assert!(b.inner.session.lock().clone().is_some_and(|s| Arc::ptr_eq(&s, &session)));
    assert_eq!(value(&store.main).as_deref(), Some("other-token"));
    b.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_silent_server_does_not_hang_the_form() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        let mut open = Vec::new();
        while let Ok((s, _)) = l.accept().await {
            open.push(s);
        }
    });
    let b = backend(base, ready_gateway().await, Arc::new(Accounts::default()));
    let both = async { tokio::join!(b.location_metadata(), b.register(registration())) };
    let (meta, res) = tokio::time::timeout(Duration::from_secs(12), both).await.expect("bounded");
    assert!(meta.unwrap().consent_required);
    let message = phoenix_i18n::t!("login.network_error").to_string();
    assert_eq!(res.unwrap().err(), Some(phoenix_backend::types::auth::RegisterFailure::Message(message)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_suspended_account_writes_nothing_while_the_guard_is_closed() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let b = backend(base, "ws://127.0.0.1:1".into(), accounts());
    *b.inner.suspended_token.lock() = Some(Secret::new("sut"));
    let refused = [
        b.request_suspended_review(1, Some(0), String::new()).await.err(),
        b.suspended_age_request(Default::default()).await.err(),
        b.suspended_age_check(1700000000).await.err(),
        b.suspended_manual_review().await.err(),
    ];
    for error in refused {
        let message = error.expect("the guard refuses the write").0;
        assert_eq!(message, phoenix_i18n::t!("acct.blocked"));
    }
    assert!(tokio::time::timeout(Duration::from_millis(200), listener.accept()).await.is_err(), "a refused write opened a connection");
}

fn logouts(requests: &Requests) -> Vec<(String, String)> {
    requests.lock().iter().filter(|r| r.0.starts_with("post /auth/logout ")).cloned().collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn logging_out_revokes_the_session_then_forgets_it() {
    let store = Arc::new(Accounts::default());
    let (rest, requests) = register_rest("200 OK").await;
    let b = backend(rest, ready_gateway().await, store.clone());
    tokio::time::timeout(Duration::from_secs(20), b.login(Credentials::Token("valid-token".into()))).await.unwrap().unwrap();
    tokio::time::timeout(Duration::from_secs(20), b.logout()).await.unwrap().unwrap();
    let posts = logouts(&requests);
    assert_eq!(posts.len(), 1);
    assert!(posts[0].0.contains("authorization: valid-token\r\n"));
    let body: serde_json::Value = serde_json::from_str(&posts[0].1).unwrap();
    assert_eq!(body, serde_json::json!({ "provider": null, "voip_provider": null }));
    assert_eq!(value(&store.main), None);
    assert!(b.inner.session.lock().is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unreachable_server_still_logs_out_locally() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let connections = Arc::new(AtomicUsize::new(0));
    let count = connections.clone();
    tokio::spawn(async move {
        let mut open = Vec::new();
        while let Ok((s, _)) = l.accept().await {
            count.fetch_add(1, Ordering::SeqCst);
            open.push(s);
        }
    });
    let store = accounts();
    let b = backend(base, "ws://127.0.0.1:1".into(), store.clone());
    let done = b.logout();
    tokio::time::timeout(Duration::from_secs(2), async {
        while value(&store.main).is_some() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the token is erased without waiting for the server");
    tokio::time::timeout(Duration::from_secs(12), done).await.expect("bounded").unwrap();
    assert_eq!(connections.load(Ordering::SeqCst), 1, "the saved token is revoked without a session");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn switching_accounts_never_revokes() {
    let store = Arc::new(Accounts::default());
    let (rest, requests) = register_rest("200 OK").await;
    let b = backend(rest, ready_gateway().await, store.clone());
    for token in ["first-token", "second-token"] {
        tokio::time::timeout(Duration::from_secs(20), b.login(Credentials::Token(token.into()))).await.unwrap().unwrap();
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    store.account.save(&Secret::new("first-token")).unwrap();
    tokio::time::timeout(Duration::from_secs(20), b.switch_account(2)).await.unwrap().unwrap();
    assert!(logouts(&requests).is_empty());
    b.shutdown();
}
