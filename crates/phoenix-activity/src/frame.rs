use serde_json::{Value, json};

pub const PARENT_ORIGIN: &str = "https://discord.com";
pub const SANDBOX: &str = "allow-pointer-lock allow-scripts allow-same-origin allow-forms";
pub const ALLOW: &str = "autoplay; encrypted-media";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launch {
    pub application_id: u64,
    pub instance_id: String,
    pub launch_id: String,
    pub location_id: String,
    pub guild_id: Option<u64>,
    pub channel_id: u64,
    pub frame_id: String,
    pub locale: String,
    pub dark: bool,
    pub proxy_ticket: Option<String>,
}

impl Launch {
    pub fn new_frame_id() -> String {
        uuid::Uuid::new_v4().to_string()
    }

    pub fn origin(&self) -> String {
        format!("https://{}.discordsays.com", self.application_id)
    }

    pub fn params(&self) -> Vec<(&'static str, String)> {
        let mut p = vec![
            ("instance_id", self.instance_id.clone()),
            ("location_id", self.location_id.clone()),
            ("launch_id", self.launch_id.clone()),
            ("referrer_id", String::new()),
            ("custom_id", String::new()),
            ("theme", if self.dark { "dark" } else { "light" }.to_owned()),
            ("ui_density", "default".to_owned()),
            ("message_display_compact", "false".to_owned()),
            ("font_scale", "1".to_owned()),
            ("reduced_motion", "false".to_owned()),
            ("high_contrast", "false".to_owned()),
            ("forced_colors", "false".to_owned()),
            ("underline_links", "false".to_owned()),
            ("hide_personal_information", "false".to_owned()),
        ];
        if let Some(g) = self.guild_id {
            p.push(("guild_id", g.to_string()));
        }
        p.push(("channel_id", self.channel_id.to_string()));
        if let Some(t) = &self.proxy_ticket {
            p.push(("discord_proxy_ticket", t.clone()));
        }
        p.push(("frame_id", self.frame_id.clone()));
        p.push(("platform", "desktop".to_owned()));
        p.push(("discord_shim", "1".to_owned()));
        p
    }

    pub fn url(&self) -> String {
        let query: Vec<String> = self.params().into_iter().map(|(k, v)| format!("{k}={}", encode(&v))).collect();
        format!("{}/?{}", self.origin(), query.join("&"))
    }

    pub fn hello(&self) -> Value {
        let params: serde_json::Map<String, Value> = self.params().into_iter().map(|(k, v)| (k.to_owned(), Value::String(v))).collect();
        json!([crate::rpc::op::HELLO, params])
    }

    pub fn base_uri(&self) -> String {
        format!("{PARENT_ORIGIN}/activities/{}", self.application_id)
    }

    pub fn page(&self) -> String {
        let src = html_attr(&self.url());
        let origin = js_string(&self.origin());
        let hello = self.hello().to_string();
        format!(
            "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>html,body{{margin:0;height:100%;background:#000;overflow:hidden}}iframe{{border:0;width:100%;height:100%;display:block}}</style></head><body>\
<iframe id=\"f\" src=\"{src}\" sandbox=\"{SANDBOX}\" allow=\"{ALLOW}\" referrerpolicy=\"origin\"></iframe>\
<script>(()=>{{const f=document.getElementById('f');const o={origin};\
f.addEventListener('load',()=>f.contentWindow.postMessage({hello},o));\
addEventListener('message',e=>{{if(e.source===f.contentWindow&&e.origin===o)webkit.messageHandlers.phoenix.postMessage(JSON.stringify(e.data));}});\
window.__phoenixDeliver=m=>f.contentWindow.postMessage(m,o);}})();</script></body></html>"
        )
    }
}

fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn html_attr(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn js_string(s: &str) -> String {
    Value::String(s.to_owned()).to_string().replace("</", "<\\/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch() -> Launch {
        Launch {
            application_id: 880218394199220334,
            instance_id: "i-1".into(),
            launch_id: "77".into(),
            location_id: "gc-1-2".into(),
            guild_id: Some(1),
            channel_id: 2,
            frame_id: "f-1".into(),
            locale: "fr".into(),
            dark: true,
            proxy_ticket: None,
        }
    }

    #[test]
    fn the_frame_url_carries_the_client_query() {
        let u = launch().url();
        assert!(u.starts_with("https://880218394199220334.discordsays.com/?instance_id=i-1&location_id=gc-1-2&launch_id=77"));
        assert!(u.contains("&theme=dark&"));
        assert!(u.contains("&guild_id=1&channel_id=2&frame_id=f-1&platform=desktop&discord_shim=1"));
        assert!(!u.contains("discord_proxy_ticket"));
    }

    #[test]
    fn the_host_page_only_relays_its_own_frame() {
        let p = launch().page();
        assert!(p.contains("sandbox=\"allow-pointer-lock allow-scripts allow-same-origin allow-forms\""));
        assert!(p.contains("e.source===f.contentWindow&&e.origin===o"));
        assert!(p.contains("\"https://880218394199220334.discordsays.com\""));
        assert!(p.contains("[3,{"));
        assert_eq!(encode("a b&c"), "a%20b%26c");
    }
}
