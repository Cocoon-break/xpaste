//! 由 Swift 管理 StoreKit 的生命周期。回调同步返回是否已接收，交易交付成功后才 finish。
use std::ffi::{CStr, CString, c_char};
use std::sync::OnceLock;

type Receiver = dyn Fn(&str) -> bool + Send + Sync;
static RECEIVER: OnceLock<Box<Receiver>> = OnceLock::new();

unsafe extern "C" {
    fn xp_store_start(ids: *const c_char, receive: extern "C" fn(*const c_char) -> i32);
    fn xp_store_reload();
    fn xp_store_perform(id: *const c_char, free: i32);
}

extern "C" fn receive(message: *const c_char) -> i32 {
    std::panic::catch_unwind(|| {
        // SAFETY: Swift 的 withCString 在本次同步回调返回前保持指针有效。
        let Ok(json) = unsafe { CStr::from_ptr(message) }.to_str() else {
            return 0;
        };
        i32::from(RECEIVER.get().is_some_and(|f| f(json)))
    })
    .unwrap_or(0)
}

pub fn start(ids: &[&str], handler: impl Fn(&str) -> bool + Send + Sync + 'static) {
    assert!(!ids.is_empty() && ids.iter().all(|id| !id.is_empty() && !id.contains('\n')));
    let ids = CString::new(ids.join("\n")).expect("商品 ID 含空字符");
    if RECEIVER.set(Box::new(handler)).is_ok() {
        // SAFETY: Swift 在启动异步任务前复制全部标识，回调具有静态生命周期。
        unsafe { xp_store_start(ids.as_ptr(), receive) };
    }
}

pub fn reload() {
    // SAFETY: 无参数，任务在 Swift 主执行器上执行。
    unsafe { xp_store_reload() };
}

/// 由后端选定商品。None 专用于用户主动发起的恢复购买。
pub fn perform(product: Option<(&str, bool)>) {
    let (id, free) = product.unwrap_or_default();
    assert!(product.is_none() || !id.is_empty());
    let id = CString::new(id).expect("商品 ID 含空字符");
    // SAFETY: Swift 在返回前复制字符串，不保留 Rust 指针。
    unsafe { xp_store_perform(id.as_ptr(), i32::from(free)) };
}
