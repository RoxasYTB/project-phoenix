use parking_lot::RwLock;
use phoenix_backend::backend::Backend as _;
use phoenix_host::AppHost;

pub use phoenix_backend::types::subscriptions::{Member, Squad, Credit, Subs, Subscription};
pub use phoenix_backend::types::subscriptions::{NITRO_APP, parse_credits};
pub use phoenix_backend::types::subscriptions::{plan};
pub use phoenix_backend::types::subscriptions::{OWNER, parse_subscriptions};

pub const DISCORD_SUBSCRIPTIONS: &str = "https://discord.com/settings/subscriptions";
pub const DISCORD_BILLING: &str = "https://discord.com/settings/billing";

static DATA: RwLock<Option<Subs>> = RwLock::new(None);

pub fn get() -> Option<Subs> {
    DATA.read().clone()
}

pub fn set(s: Subs) {
    *DATA.write() = Some(s);
}

pub fn fetch<H: AppHost>(app: &H, cx: &mut gpui::Context<H>) {
    if DATA.read().is_some() {
        return;
    }
    let fut = app.backend().subscriptions();
    phoenix_host::for_account(app, fut, cx, |_, res, cx| {
        if let Ok(Some(s)) = res {
            set(s);
            cx.notify();
        }
    });
}

pub(crate) fn drop_account_data() {
    *DATA.write() = None;
}

pub fn months_label(n: u32) -> gpui::SharedString {
    if n == 1 { phoenix_i18n::t!("sp.su.month1") } else { phoenix_i18n::t!("sp.su.months", n = n) }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn personal_subscriptions_distinguish_missing_data_and_read_active_periods() {
        let v = json!([
            {"status": 1, "items": [{"plan_id": "511651880837840896"}], "current_period_end": "2099-12-27T12:00:00Z"},
            {"status": 3, "items": [{"plan_id": "978380692553465866"}], "current_period_end": "2099-12-29T12:00:00Z"},
            {"status": 2, "items": [{"plan_id": "511651880837840896"}], "current_period_end": "2099-12-31T12:00:00Z"},
            {"status": 4, "items": [{"plan_id": "511651880837840896"}]}
        ]);
        let subscriptions = super::parse_subscriptions(&v).unwrap();
        assert_eq!(subscriptions.len(), 3);
        assert_eq!(subscriptions[0].plan, "sp.su.plan_nitro_month");
        assert!(subscriptions[0].period_end.is_some());
        assert!(subscriptions[1].canceled);
        assert!(subscriptions[2].period_end.is_none());
        assert!(super::parse_subscriptions(&json!({})).is_none());
    }

    #[test]
    fn credits_group_per_plan() {
        let v = json!([
            {"type": 6, "consumed": false, "subscription_plan": {"id": "978380692553465866"}},
            {"type": 11, "consumed": false, "sku_id": "521847234246082599"},
            {"type": 6, "consumed": true, "subscription_plan": {"id": "978380692553465866"}},
            {"type": 6, "subscription_plan": {"id": "511651880837840896"}},
            {"type": 6, "consumed": false, "subscription_plan": {"id": "978380692553465866"}}
        ]);
        let c = super::parse_credits(&v);
        assert_eq!(c.len(), 2);
        assert_eq!((c[0].plan, c[0].tier, c[0].months), ("sp.su.plan_basic_month", 0, 2));
        assert_eq!((c[1].tier, c[1].months), (2, 1));
    }
}
