use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use phoenix_api::rest::settings::{SettingChange, merge_settings_proto};
use phoenix_api::{ClientProperties, RestClient};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

const THEME_A_DEV_ON: [u8; 6] = [0x6a, 0x04, 0x08, 0x01, 0x10, 0x01];
const THEME_B_DEV_ON: [u8; 6] = [0x6a, 0x04, 0x08, 0x02, 0x10, 0x01];
const THEME_B_DEV_OFF: [u8; 6] = [0x6a, 0x04, 0x08, 0x02, 0x10, 0x00];
const OTHER: [u8; 4] = [0x72, 0x02, 0x08, 0x07];

struct Request {
    method: String,
    body: String,
    sock: TcpStream,
}

impl Request {
    async fn reply(mut self, status: &str, proto: &[u8]) {
        let body = format!("{{\"settings\":\"{}\",\"message\":\"no\",\"code\":1}}", STANDARD.encode(proto));
        let response = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}", body.len());
        self.sock.write_all(response.as_bytes()).await.unwrap();
    }

    fn sent(&self) -> Vec<u8> {
        let v: serde_json::Value = serde_json::from_str(&self.body).unwrap();
        STANDARD.decode(v["settings"].as_str().unwrap()).unwrap()
    }
}

async fn server() -> (RestClient, mpsc::UnboundedReceiver<Request>) {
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
            let text = String::from_utf8_lossy(&buf).into_owned();
            let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
            let method = head.split(' ').next().unwrap_or_default().to_owned();
            let _ = seen.send(Request { method, body: body.to_owned(), sock });
        }
    });
    let rest = RestClient::with_base(Some("test-token".into()), ClientProperties::linux_desktop(), base).without_retries();
    (rest, requests)
}

fn seed(rest: &RestClient, proto: &[u8]) {
    rest.seed_settings_proto(Some(&STANDARD.encode(proto)), true);
}

fn dispatch(rest: &RestClient, proto: &[u8], partial: bool) {
    rest.apply_settings_proto(Some(&STANDARD.encode(proto)), partial);
}

fn write(rest: &RestClient, dev: bool) -> tokio::task::JoinHandle<phoenix_api::Result<Vec<u8>>> {
    let rest = rest.clone();
    tokio::spawn(async move { rest.patch_setting_raw(&SettingChange::DeveloperMode(dev)).await })
}

fn edit(rest: &RestClient) -> tokio::task::JoinHandle<phoenix_api::Result<Vec<u8>>> {
    let rest = rest.clone();
    tokio::spawn(async move {
        rest.edit_settings_proto(|raw| {
            let off = [0x6a, 0x04, raw[2], raw[3], 0x10, 0x00];
            off.into_iter().chain(raw[6..].iter().copied()).collect()
        })
        .await
    })
}

#[tokio::test]
async fn a_write_after_a_dispatch_patches_the_copy_without_reading() {
    let (rest, mut requests) = server().await;
    seed(&rest, &THEME_A_DEV_ON);
    dispatch(&rest, &THEME_B_DEV_ON, true);
    let done = edit(&rest);
    let patch = requests.recv().await.unwrap();
    assert_eq!(patch.method, "PATCH");
    assert_eq!(patch.sent(), THEME_B_DEV_OFF);
    patch.reply("200 OK", &THEME_B_DEV_OFF).await;
    assert_eq!(done.await.unwrap().unwrap(), THEME_B_DEV_OFF);
    assert_eq!(rest.settings_proto().await.unwrap(), THEME_B_DEV_OFF);
    assert!(requests.try_recv().is_err());
}

#[tokio::test]
async fn a_write_after_a_cut_reads_once_and_a_resume_trusts_the_copy_again() {
    let (rest, mut requests) = server().await;
    seed(&rest, &THEME_A_DEV_ON);
    rest.set_settings_proto_live(false);
    let done = edit(&rest);
    let get = requests.recv().await.unwrap();
    assert_eq!(get.method, "GET");
    get.reply("200 OK", &THEME_B_DEV_ON).await;
    let patch = requests.recv().await.unwrap();
    assert_eq!(patch.method, "PATCH");
    patch.reply("200 OK", &THEME_B_DEV_OFF).await;
    done.await.unwrap().unwrap();
    rest.set_settings_proto_live(true);
    let done = write(&rest, true);
    let patch = requests.recv().await.unwrap();
    assert_eq!(patch.method, "PATCH");
    patch.reply("200 OK", &THEME_B_DEV_ON).await;
    done.await.unwrap().unwrap();
    assert!(requests.try_recv().is_err());
}

#[tokio::test]
async fn a_dispatch_during_the_patch_keeps_or_drops_the_reply() {
    for (during, kept) in [(THEME_B_DEV_OFF.to_vec(), true), (THEME_A_DEV_ON.to_vec(), false)] {
        let (rest, mut requests) = server().await;
        seed(&rest, &THEME_B_DEV_ON);
        let done = edit(&rest);
        let patch = requests.recv().await.unwrap();
        dispatch(&rest, &during, true);
        patch.reply("200 OK", &THEME_B_DEV_OFF).await;
        done.await.unwrap().unwrap();
        let next = write(&rest, false);
        if !kept {
            let get = requests.recv().await.unwrap();
            assert_eq!(get.method, "GET");
            get.reply("200 OK", &THEME_B_DEV_OFF).await;
        }
        let patch = requests.recv().await.unwrap();
        assert_eq!(patch.method, "PATCH");
        patch.reply("200 OK", &THEME_B_DEV_OFF).await;
        next.await.unwrap().unwrap();
        assert!(requests.try_recv().is_err());
    }
}

#[tokio::test]
async fn a_failed_patch_drops_the_copy() {
    let (rest, mut requests) = server().await;
    seed(&rest, &THEME_A_DEV_ON);
    let done = edit(&rest);
    requests.recv().await.unwrap().reply("400 Bad Request", &[]).await;
    assert!(done.await.unwrap().is_err());
    let done = edit(&rest);
    let get = requests.recv().await.unwrap();
    assert_eq!(get.method, "GET");
    get.reply("200 OK", &THEME_B_DEV_ON).await;
    requests.recv().await.unwrap().reply("200 OK", &THEME_B_DEV_OFF).await;
    done.await.unwrap().unwrap();
}

#[test]
fn partial_updates_replace_their_fields_and_full_ones_replace_everything() {
    let base = [THEME_A_DEV_ON.as_slice(), &OTHER].concat();
    let merged = merge_settings_proto(Some(&base), &THEME_B_DEV_ON, true).unwrap();
    assert_eq!(merged, [THEME_B_DEV_ON.as_slice(), &OTHER].concat());
    assert_eq!(merge_settings_proto(Some(&base), &THEME_B_DEV_ON, false).unwrap(), THEME_B_DEV_ON);
    assert_eq!(merge_settings_proto(None, &THEME_B_DEV_ON, true), None);
    assert_eq!(merge_settings_proto(Some(&base), &[0x6a, 0x09], true), None);
    assert_eq!(merge_settings_proto(Some(&base), &[0x6a, 0x09], false), None);
}
