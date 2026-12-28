use phoenix_api::rest::guard::{GuardedWrite, set_writes_enabled};
use phoenix_api::{ClientProperties, Error, RestClient};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

async fn server(status: &'static str, reply: &'static str) -> (RestClient, mpsc::UnboundedReceiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (seen, requests) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = sock.read(&mut chunk).await.unwrap_or(0);
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf).into_owned();
                let complete = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                    let length = head.to_ascii_lowercase().lines().find_map(|l| l.strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()));
                    body.len() >= length.unwrap_or(0)
                });
                if n == 0 || complete {
                    break;
                }
            }
            let _ = seen.send(String::from_utf8_lossy(&buf).into_owned());
            let response = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{reply}", reply.len());
            let _ = sock.write_all(response.as_bytes()).await;
        }
    });
    (RestClient::with_base(None, ClientProperties::linux_desktop(), base).without_retries(), requests)
}

fn writes() -> [(GuardedWrite, &'static str, serde_json::Value); 4] {
    [
        (
            GuardedWrite::suspended_age_request("sut", &json!(3), &json!("K_ID")),
            "POST /safety-hub/suspended/request-verification/v2 HTTP/1.1\r\n",
            json!({ "token": "sut", "method": 3, "vendor": "K_ID" }),
        ),
        (
            GuardedWrite::suspended_age_check("sut", 1700000000),
            "POST /safety-hub/suspended/check-verification/v2 HTTP/1.1\r\n",
            json!({ "token": "sut", "requested_at": 1700000000 }),
        ),
        (GuardedWrite::suspended_manual_review("sut"), "POST /age-verification/suspended/manual-review HTTP/1.1\r\n", json!({ "token": "sut" })),
        (
            GuardedWrite::suspended_request_review("sut", 5, Some(3), "note"),
            "PUT /safety-hub/suspended/request-review/5 HTTP/1.1\r\n",
            json!({ "signal": 3, "user_input": "note", "token": "sut" }),
        ),
    ]
}

#[tokio::test]
async fn suspended_writes_are_one_unauthorized_request_each_and_nothing_when_closed() {
    set_writes_enabled(false);
    let (rest, mut requests) = server("200 OK", "{}").await;
    for (write, _, _) in writes() {
        assert!(rest.guarded_write(&write).await.unwrap_err().is_write_blocked());
    }
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(requests.try_recv().is_err());

    assert!(set_writes_enabled(true), "writes cannot be enabled inside an agent session");
    for (write, line, expected) in writes() {
        rest.guarded_write(&write).await.unwrap();
        let request = requests.recv().await.unwrap();
        let (head, body) = request.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with(line), "{head}");
        assert!(!head.to_ascii_lowercase().contains("\r\nauthorization:"), "{head}");
        assert_eq!(serde_json::from_str::<serde_json::Value>(body).unwrap(), expected);
        assert!(requests.try_recv().is_err());
    }

    let (rest, mut requests) = server("500 Internal Server Error", "{}").await;
    let failed = rest.guarded_write(&GuardedWrite::suspended_age_check("sut", 1)).await;
    assert!(matches!(failed, Err(Error::Api { status: 500, .. })), "{failed:?}");
    assert!(requests.recv().await.is_some());
    assert!(requests.try_recv().is_err());
    set_writes_enabled(false);
}
