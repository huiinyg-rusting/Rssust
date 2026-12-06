//! 记录服务运行时间、请求总数、失败数和逐 URL 请求计数。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::Instant;
use tracing::warn;

static START: OnceLock<Instant> = OnceLock::new();
static REQUESTS: AtomicU64 = AtomicU64::new(0);
static FAILURES: AtomicU64 = AtomicU64::new(0);
static EVERYREQUESTS: LazyLock<Mutex<HashMap<String, u64>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 初始化并返回进程启动时间。
fn start_instant() -> Instant {
    *START.get_or_init(Instant::now)
}

/// 获取请求计数表锁；锁中毒时记录错误并恢复现有计数。
fn lock_requests() -> MutexGuard<'static, HashMap<String, u64>> {
    match EVERYREQUESTS.lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            warn!("Request statistics lock was poisoned; recovering counters");
            EVERYREQUESTS.clear_poison();
            poisoned.into_inner()
        }
    }
}

/// 增加指定请求键的计数。
pub fn record_request(key: String) {
    let mut requests = lock_requests();
    requests
        .entry(key)
        .and_modify(|count| *count += 1)
        .or_insert(1);
}

/// 返回逐请求键计数的 JSON 对象。
pub fn every_requests() -> serde_json::Value {
    let requests = lock_requests();
    serde_json::to_value(&*requests)
        .unwrap_or_else(|_| serde_json::Value::Object(Default::default()))
}

/// 将服务接收的请求总数加一。
pub fn inc_request() {
    REQUESTS.fetch_add(1, Ordering::Relaxed);
}

/// 将失败请求总数加一。
pub fn inc_failure() {
    FAILURES.fetch_add(1, Ordering::Relaxed);
}

/// 返回服务启动以来接收的请求总数。
pub fn requests() -> u64 {
    REQUESTS.load(Ordering::Relaxed)
}

/// 返回服务启动以来失败的请求总数。
pub fn failures() -> u64 {
    FAILURES.load(Ordering::Relaxed)
}

/// 返回服务启动后的运行秒数。
pub fn up_secs() -> u64 {
    start_instant().elapsed().as_secs()
}
