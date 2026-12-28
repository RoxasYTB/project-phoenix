use parking_lot::RwLock;
use phoenix_backend::backend::Backend as _;
use phoenix_host::AppHost;
use serde_json::Value;
pub use phoenix_backend::types::billing::{Source, ReceiptIcon, Payment, Refund, History, Billing};
pub use phoenix_backend::types::billing::{FIRST_PAGE, s, parse_sources, source_country, mark_default, parse_history, history_path};
pub use phoenix_backend::types::billing::{money, int, source_label, parse_receipt};
pub use phoenix_backend::types::billing::{group};
pub use phoenix_backend::types::billing::{parse_refund};

pub const POLICY_GIFT: u64 = 2;
pub const POLICY_IN_GAME: u64 = 5;

pub const NEXT_PAGE: u32 = 10;
pub const PER_PAGE: usize = 10;

static DATA: RwLock<Option<Billing>> = RwLock::new(None);

pub fn get() -> Option<Billing> {
    DATA.read().clone()
}

pub fn set(b: Billing) {
    *DATA.write() = Some(b);
}

pub fn fetch<H: AppHost>(app: &H, cx: &mut gpui::Context<H>) {
    if DATA.read().is_some() {
        return;
    }
    let fut = app.backend().billing();
    phoenix_host::for_account(app, fut, cx, |_, res, cx| {
        if let Ok(Some(b)) = res {
            set(b);
            cx.notify();
        }
    });
}

pub(crate) fn drop_account_data() {
    *DATA.write() = None;
    *OPEN.write() = None;
    PAGE.store(0, std::sync::atomic::Ordering::Relaxed);
    LOADING.store(false, std::sync::atomic::Ordering::Relaxed);
}

pub fn parse_payments(v: &Value) -> Vec<Payment> {
    parse_history(v).receipts
}

pub fn num_pages(n: usize) -> usize {
    n.div_ceil(PER_PAGE).max(1)
}

pub fn page(list: &[Payment], i: usize) -> &[Payment] {
    let a = (i * PER_PAGE).min(list.len());
    &list[a..((i + 1) * PER_PAGE).min(list.len())]
}

pub fn wants_more(i: usize, n: usize) -> bool {
    i + 2 >= num_pages(n)
}

static PAGE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static OPEN: RwLock<Option<String>> = RwLock::new(None);
static LOADING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn current_page() -> usize {
    PAGE.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn is_open(id: &str) -> bool {
    OPEN.read().as_deref() == Some(id)
}

pub fn toggle(id: &str) {
    let mut o = OPEN.write();
    *o = if o.as_deref() == Some(id) { None } else { Some(id.to_owned()) };
}

pub fn go_to<H: AppHost>(i: usize, app: &H, cx: &mut gpui::Context<H>) {
    use std::sync::atomic::Ordering;
    PAGE.store(i, Ordering::Relaxed);
    let Some(b) = get() else { return };
    if !wants_more(i, b.payments.len()) || LOADING.load(Ordering::Relaxed) {
        return;
    }
    let Some(cursor) = b.cursor.clone() else { return };
    LOADING.store(true, Ordering::Relaxed);
    let fut = app.backend().billing_history(Some(cursor), NEXT_PAGE);
    phoenix_host::for_account(app, fut, cx, |_, res, cx| {
        LOADING.store(false, Ordering::Relaxed);
        if let Ok(Some(h)) = res {
            if let Some(b) = DATA.write().as_mut() {
                b.payments.extend(h.receipts);
                b.cursor = h.cursor;
            }
            cx.notify();
        }
    });
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn reads_the_billing_history_receipts() {
        let v = json!({"cursor": "c1", "receipts": [
            {"id": "9", "created_at": "2026-11-29T22:23:20+00:00", "currency": "eur", "is_gift": false, "status": 2, "icon": 1,
             "description": "Nitro mensuel", "subtotal": 833, "tax": 166, "total": 999, "amount_refunded": 999, "net": 0,
             "refund": {"policy": 1, "eligible": false, "window": {"days": 14, "days_since_purchase": 70}},
             "payments": [{"id": "9", "payment_source": {"type": 1, "brand": "visa"}}]},
            {"id": "8", "created_at": "2026-11-28T10:00:00+00:00", "currency": "discord_orb", "is_gift": true, "icon": 3,
             "description": "", "sku": {"name": "Brouillard magique"}, "tax": 0, "total": 1200, "amount_refunded": 0, "net": 1200, "payments": []}
        ]});
        let h = super::parse_history(&v);
        assert_eq!(h.cursor.as_deref(), Some("c1"));
        let a = &h.receipts[0];
        assert_eq!((a.icon, a.amount.as_str(), a.total.as_str()), (super::ReceiptIcon::Nitro, "0,00\u{a0}€", "9,99\u{a0}€"));
        assert_eq!(a.subtotal.as_deref(), Some("8,33\u{a0}€"));
        assert_eq!(a.refunded.as_deref(), Some("-9,99\u{a0}€"));
        assert_eq!(a.source.as_deref(), Some("Visa"));
        assert_eq!(a.refund, Some(super::Refund { policy: 1, eligible: false, window: Some((14, 70)) }));
        let b = &h.receipts[1];
        assert!(b.orbs && b.gift && b.refund.is_none());
        assert_eq!((b.description.as_str(), b.amount.as_str(), b.icon), ("Brouillard magique", "1\u{202f}200", super::ReceiptIcon::Shop));
    }

    #[test]
    fn pages_ten_receipts_and_fetches_two_pages_ahead() {
        let list = vec![super::Payment::default(); 30];
        assert_eq!(super::num_pages(30), 3);
        assert_eq!(super::history_path(None, 30), "/users/@me/billing/history?limit=30");
        assert_eq!(super::history_path(Some("c"), 10), "/users/@me/billing/history?before=c&limit=10");
        assert_eq!(super::num_pages(0), 1);
        assert_eq!(super::page(&list, 2).len(), 10);
        assert!(super::page(&list, 5).is_empty());
        assert!(!super::wants_more(0, 30));
        assert!(super::wants_more(1, 30));
    }

    #[test]
    fn parses_sources_and_payments() {
        let s = super::parse_sources(&json!([{"type": 2, "email": "a@b.c", "default": true}, {"type": 1, "brand": "visa", "last_4": "4242"}]));
        assert_eq!(s[0].brand, "PayPal");
        assert!(s[0].default);
        assert_eq!(s[1].sub, "•••• 4242");
        assert_eq!(s[1].brand, "Visa");
        let p = super::parse_payments(&json!([{"created_at": "2026-10-18T10:00:00+00:00", "amount": 4100, "amount_refunded": 0, "currency": "discord_orb", "description": "x"}]));
        assert_eq!(p[0].date, "10/18/2026");
        assert_eq!(p[0].amount, "4\u{202f}100");
        assert!(p[0].orbs);
    }
}
