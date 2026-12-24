//! 商店渠道的唯一交易入口。前端只能选择操作，不能提交商品标识、交易或权益。
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use tauri::async_runtime::{Sender, channel};
use tauri::{AppHandle, Manager, WebviewWindow};
use xpaste_platform::storekit;
use xpaste_pro::Pro;

use crate::state::AppState;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Outcome {
    Ok,
    Failed,
    Cancelled,
    Pending,
    Unavailable,
}

#[derive(Deserialize)]
struct Product {
    id: String,
    price: String,
    free: bool,
}

#[derive(Deserialize)]
struct Transaction {
    id: String,
    purchased: i64,
}

#[derive(Deserialize)]
#[serde(tag = "event", rename_all = "camelCase")]
enum Event {
    Catalog { products: Vec<Product> },
    Invalid,
    Rights { transactions: Vec<Transaction> },
    Finished { outcome: Outcome },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pro: Pro,
    price: Option<String>,
    trial_available: bool,
    outcome: Outcome,
}

#[derive(Default)]
struct Shop {
    price: Option<String>,
    trial: bool,
    loaded: bool,
    invalid: bool,
    pending: Option<Sender<Outcome>>,
}

impl Shop {
    fn set_products(&mut self, products: Vec<Product>, buy: &str, trial: &str) {
        self.price = None;
        self.trial = false;
        for product in products {
            if product.id == buy && !product.free && !product.price.trim().is_empty() {
                self.price = Some(product.price);
            } else if product.id == trial && product.free {
                self.trial = true;
            }
        }
    }

    fn can_buy(&self, pro: &Pro, trial: bool) -> bool {
        self.loaded
            && self.price.is_some()
            && !matches!(pro, Pro::Purchased { .. } | Pro::Unavailable)
            && (!trial
                || (self.trial
                    && matches!(pro, Pro::NotStarted | Pro::Expired { reason: Some(_) })))
    }
}

fn shop(app: &AppHandle) -> MutexGuard<'_, Shop> {
    app.state::<Mutex<Shop>>()
        .inner()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn status(app: &AppHandle, outcome: Outcome) -> Status {
    let pro = app
        .state::<AppState>()
        .line()
        .status(crate::clock::now_ms() / 1000);
    let shop = shop(app);
    Status {
        trial_available: shop.can_buy(&pro, true),
        price: if shop.loaded {
            shop.price.clone()
        } else {
            None
        },
        pro,
        outcome: if shop.invalid {
            Outcome::Failed
        } else {
            outcome
        },
    }
}

fn handle(app: &AppHandle, message: &str) -> bool {
    let Ok(event) = serde_json::from_str::<Event>(message) else {
        log::warn!("StoreKit 返回格式错误");
        return false;
    };
    match event {
        Event::Catalog { products } => {
            let (buy, trial) = xpaste_pro::store_products();
            shop(app).set_products(products, &buy, &trial);
        }
        Event::Invalid => {
            let mut s = shop(app);
            s.loaded = false;
            s.invalid = true;
            xpaste_pro::store_replace(Vec::new());
            drop(s);
            super::line::changed(app);
        }
        Event::Rights { transactions } => {
            xpaste_pro::store_replace(
                transactions
                    .into_iter()
                    .map(|t| (t.id, t.purchased))
                    .collect(),
            );
            let mut s = shop(app);
            s.loaded = true;
            s.invalid = false;
            drop(s);
            super::line::changed(app);
        }
        Event::Finished { outcome } => {
            if let Some(tx) = shop(app).pending.take() {
                let _ = tx.try_send(outcome);
            }
            return true;
        }
    }
    crate::events::emit_to(app, "panel", "store-changed", ());
    true
}

pub fn start(app: AppHandle) {
    app.manage(Mutex::new(Shop::default()));
    let (buy, trial) = xpaste_pro::store_products();
    storekit::start(&[&buy, &trial], move |message| handle(&app, message));
}

fn panel(window: &WebviewWindow) -> Result<&AppHandle, &'static str> {
    if window.label() != "panel" {
        return Err(crate::locale::text(
            "请在主面板中使用商店",
            "Open the main xPaste panel to use the App Store.",
        ));
    }
    Ok(window.app_handle())
}

#[tauri::command]
pub fn store_status(window: WebviewWindow, retry: bool) -> Result<Status, &'static str> {
    let app = panel(&window)?;
    if retry && shop(app).pending.is_none() {
        storekit::reload();
    }
    Ok(status(app, Outcome::Ok))
}

async fn perform(app: &AppHandle, trial: Option<bool>) -> Status {
    let (buy_id, trial_id) = xpaste_pro::store_products();
    let (tx, mut rx) = channel(1);
    let pro = app
        .state::<AppState>()
        .line()
        .status(crate::clock::now_ms() / 1000);
    let blocked = {
        let mut s = shop(app);
        if s.pending.is_some() {
            Some(Outcome::Pending)
        } else if trial.is_some_and(|t| !s.can_buy(&pro, t)) {
            Some(Outcome::Unavailable)
        } else {
            s.pending = Some(tx);
            None
        }
    };
    if let Some(outcome) = blocked {
        return status(app, outcome);
    }
    storekit::perform(trial.map(|free| {
        (
            if free {
                trial_id.as_str()
            } else {
                buy_id.as_str()
            },
            free,
        )
    }));
    status(app, rx.recv().await.unwrap_or(Outcome::Failed))
}

#[tauri::command]
pub async fn store_buy(window: WebviewWindow, trial: bool) -> Result<Status, &'static str> {
    Ok(perform(panel(&window)?, Some(trial)).await)
}

#[tauri::command]
pub async fn store_restore(window: WebviewWindow) -> Result<Status, &'static str> {
    Ok(perform(panel(&window)?, None).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_rights_and_correct_product_types() {
        let mut shop = Shop::default();
        let product = |id: &str, free| Product {
            id: id.into(),
            price: "¥88".into(),
            free,
        };
        let new = Pro::NotStarted;
        shop.set_products(
            vec![product("sale", false), product("sample", true)],
            "sale",
            "sample",
        );
        assert!(!shop.can_buy(&new, false));
        shop.loaded = true;
        assert!(shop.can_buy(&new, true));
        assert!(shop.can_buy(&Pro::Trial { days_left: 3 }, false));
        assert!(!shop.can_buy(&Pro::Trial { days_left: 3 }, true));
        assert!(!shop.can_buy(&Pro::Expired { reason: None }, true));
        assert!(!shop.can_buy(&Pro::Purchased { major: 1 }, false));
        shop.set_products(
            vec![product("sale", true), product("sample", false)],
            "sale",
            "sample",
        );
        assert!(!shop.can_buy(&new, false));
        assert!(!shop.can_buy(&new, true));
    }

    #[test]
    fn bridge_accepts_empty_entitlements_but_rejects_broken_snapshot() {
        assert!(serde_json::from_str::<Event>(r#"{"event":"rights","transactions":[]}"#).is_ok());
        assert!(
            serde_json::from_str::<Event>(r#"{"event":"rights","transactions":[{"id":"x"}]}"#)
                .is_err()
        );
        for outcome in ["cancelled", "pending", "ok", "unavailable", "failed"] {
            let message = serde_json::json!({"event":"finished","outcome":outcome});
            assert!(serde_json::from_value::<Event>(message).is_ok());
        }
    }
}
