use serde_json::Value;

pub const XBOX_PERK: u8 = 1;
pub const UNKNOWN_ACTIVATION: u32 = 10138;
pub const XBOX_SKU: &str = "1476683556242718862";
const CANCELLING_FULFILLMENTS: [u64; 3] = [3, 5, 8];

#[derive(Clone, Debug, PartialEq)]
pub struct PartnerPerk {
    pub state: u64,
    pub redirect: Option<String>,
}

pub fn from_entitlement(event: &str, data: &Value) -> Option<Option<PartnerPerk>> {
    if !matches!(event, "ENTITLEMENT_CREATE" | "ENTITLEMENT_UPDATE" | "ENTITLEMENT_DELETE") || data.get("sku_id")?.as_str()? != XBOX_SKU {
        return None;
    }
    if event == "ENTITLEMENT_DELETE" || data.get("deleted").and_then(Value::as_bool).unwrap_or(false) {
        return Some(None);
    }
    let running = data.get("ends_at").and_then(Value::as_str).is_none_or(|t| chrono::DateTime::parse_from_rfc3339(t).is_ok_and(|t| t > chrono::Utc::now()));
    let state = if running {
        Some(3)
    } else {
        data.get("fulfillment_status").and_then(Value::as_u64).filter(|s| CANCELLING_FULFILLMENTS.contains(s)).map(|_| 6)
    };
    Some(state.map(|state| PartnerPerk { state, redirect: None }))
}

pub fn status_path() -> String {
    format!("/users/@me/partner-perks/{XBOX_PERK}/activation-status")
}

pub fn parse(v: &Value) -> Option<PartnerPerk> {
    Some(PartnerPerk {
        state: v.get("state")?.as_u64()?,
        redirect: v.pointer("/redirect/url").and_then(Value::as_str).filter(|u| u.starts_with("https://")).map(str::to_owned),
    })
}
