use std::{future::Future, sync::OnceLock, time::Duration};

pub fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("phoenix-net").enable_all().build().expect("tokio runtime")
    })
}

pub fn handle() -> tokio::runtime::Handle {
    runtime().handle().clone()
}

pub fn block_on<F: Future>(f: F) -> F::Output {
    runtime().block_on(f)
}

pub fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(reqwest::Client::new)
}

pub async fn fetch(url: &str, timeout: Option<Duration>, user_agent: Option<&str>) -> Option<Vec<u8>> {
    let mut req = client().get(url);
    if let Some(t) = timeout {
        req = req.timeout(t);
    }
    if let Some(ua) = user_agent {
        req = req.header(reqwest::header::USER_AGENT, ua);
    }
    let r = req.send().await.ok()?;
    if !r.status().is_success() {
        return None;
    }
    Some(r.bytes().await.ok()?.to_vec())
}

pub async fn fetch_limited(url: &str, timeout: Duration, max: usize) -> Option<Vec<u8>> {
    use reqwest::header::{ACCEPT_ENCODING, USER_AGENT};
    let req = client().get(url).timeout(timeout).header(USER_AGENT, "Mozilla/5.0").header(ACCEPT_ENCODING, "br, gzip");
    let mut r = req.send().await.ok()?;
    let official = r.url().scheme() == "https" && r.url().host_str() == Some("discord.com");
    if !r.status().is_success() || !official || r.content_length().is_some_and(|n| n > max as u64) {
        return None;
    }
    let mut out = Vec::new();
    while let Some(part) = r.chunk().await.ok()? {
        if part.len() > max - out.len() {
            return None;
        }
        out.extend_from_slice(&part);
    }
    Some(out)
}

pub fn get(url: &str, timeout: Option<Duration>) -> Option<Vec<u8>> {
    block_on(fetch(url, timeout, None))
}
