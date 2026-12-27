use phoenix_api::rest::guard::{GuardedWrite, set_writes_enabled};
use phoenix_api::{ClientProperties, Error, RestClient};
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
    (RestClient::with_base(Some("test-token".into()), ClientProperties::linux_desktop(), base), requests)
}

#[tokio::test]
async fn the_birthday_is_one_authorized_patch_and_a_refusal_names_the_field() {
    assert!(set_writes_enabled(true), "writes cannot be enabled inside an agent session");
    let write = GuardedWrite::date_of_birth("2000-01-31");

    let (rest, mut requests) = server("200 OK", r#"{"id":"1","username":"me","nsfw_allowed":true}"#).await;
    let reply = rest.guarded_write(&write).await.unwrap();
    assert_eq!(reply["nsfw_allowed"], true);
    let request = requests.recv().await.unwrap();
    let (head, body) = request.split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("PATCH /users/@me HTTP/1.1\r\n"), "{head}");
    assert!(head.to_ascii_lowercase().contains("\r\nauthorization: test-token"), "{head}");
    assert_eq!(body, r#"{"date_of_birth":"2000-01-31"}"#);
    assert!(requests.try_recv().is_err());

    let refusal = r#"{"message":"Invalid Form Body","code":50035,"errors":{"date_of_birth":{"_errors":[{"code":"X","message":"Too young"}]}}}"#;
    let (rest, mut requests) = server("400 Bad Request", refusal).await;
    let Err(Error::Api { status: 400, body, .. }) = rest.guarded_write(&write).await else { panic!("the refusal is an API error") };
    assert_eq!(body.field_error("date_of_birth").as_deref(), Some("Too young"));
    assert!(requests.recv().await.is_some());
    assert!(requests.try_recv().is_err());
    set_writes_enabled(false);
}
