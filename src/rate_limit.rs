//! 上游响应缓存与路由级限流作用域。
//!
//! 请求缓存由任务本地作用域提供 TTL，并在路由失败时清理本次触及的缓存项。

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tracing::{debug, info, warn};

type CacheEntry = (Instant, String);

static CACHE: OnceLock<Mutex<HashMap<String, CacheEntry>>> = OnceLock::new();

struct CacheScopeCtx {
    ttl: Option<Duration>,
    touched: Mutex<Vec<String>>,
}

tokio::task_local! {
    static CACHE_CTX: CacheScopeCtx;
}

/// 返回进程内共享的上游响应缓存。
fn cache() -> &'static Mutex<HashMap<String, CacheEntry>> {
    CACHE.get_or_init(|| {
        info!("Rate-limit cache initialized");
        Mutex::new(HashMap::new())
    })
}

/// 获取缓存锁；若锁中毒则记录错误并恢复可访问的缓存内容。
fn lock_cache() -> MutexGuard<'static, HashMap<String, CacheEntry>> {
    match cache().lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            warn!("Rate-limit cache lock was poisoned; recovering cached entries");
            cache().clear_poison();
            poisoned.into_inner()
        }
    }
}

/// 根据请求方法、URL 和请求头构造稳定的缓存键。
///
/// 请求头会排序，因此相同头部以不同顺序传入时仍得到相同的键。
pub fn make_key(method: &str, url: &str, headers: &[(&str, &str)]) -> String {
    if headers.is_empty() {
        return format!("{}|{}", method, url);
    }
    let mut hs: Vec<(String, String)> = headers
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    hs.sort();
    let h = hs
        .iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join("&");
    format!("{}|{}|{}", method, url, h)
}

/// 返回当前异步任务缓存作用域配置的 TTL；作用域外返回 `None`。
pub fn current_ttl() -> Option<Duration> {
    CACHE_CTX.try_with(|c| c.ttl).ok().flatten()
}

/// 将缓存键记录到当前作用域，供失败时清理。
fn record_touched(key: &str) {
    let _ = CACHE_CTX.try_with(|c| {
        let mut touched = match c.touched.lock() {
            Ok(guard) => guard,
            Err(poisoned) => {
                warn!("Cache scope lock was poisoned; recovering touched keys");
                c.touched.clear_poison();
                poisoned.into_inner()
            }
        };
        touched.push(key.to_string());
    });
}

/// 读取未过期的缓存内容，并移除已过期的缓存项。
pub fn get_cached(key: &str, ttl: Duration) -> Option<String> {
    let mut map = lock_cache();
    match map.get(key) {
        Some((created, body)) if created.elapsed() < ttl => {
            let body = body.clone();
            drop(map);
            record_touched(key);
            Some(body)
        }
        _ => {
            map.remove(key);
            None
        }
    }
}

/// 保存响应正文，并将该缓存项登记到当前作用域。
pub fn store(key: &str, body: &str) {
    lock_cache().insert(key.to_string(), (Instant::now(), body.to_string()));
    record_touched(key);
}

/// 移除当前缓存作用域中触及的所有缓存项。
///
/// 在路由生成失败时调用，避免失败请求留下不完整或不应复用的缓存。
pub fn cleanup_on_error() {
    let keys = match CACHE_CTX.try_with(|c| {
        let mut touched = match c.touched.lock() {
            Ok(guard) => guard,
            Err(poisoned) => {
                warn!("Cache scope lock was poisoned; recovering touched keys");
                c.touched.clear_poison();
                poisoned.into_inner()
            }
        };
        std::mem::take(&mut *touched)
    }) {
        Ok(keys) => keys,
        Err(_) => return,
    };
    if keys.is_empty() {
        return;
    }
    let mut map = lock_cache();
    for k in &keys {
        map.remove(k);
    }
    debug!(
        "Cleared {} cached upstream responses after route error",
        keys.len()
    );
}

/// 返回当前缓存项数量。
pub fn len() -> usize {
    lock_cache().len()
}

/// 清空全部上游响应缓存，返回被清理的条目数。
pub fn clear_all() -> usize {
    let mut map = lock_cache();
    let count = map.len();
    map.clear();
    if count > 0 {
        info!("Cleared {} cached upstream responses", count);
    }
    count
}

/// 启动后台清理任务，每分钟移除超过十分钟的缓存项。
pub fn spawn_cleaner() {
    tokio::spawn(async {
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        loop {
            interval.tick().await;
            let now = Instant::now();
            let mut map = lock_cache();
            let before = map.len();
            map.retain(|_, (created, _)| now.duration_since(*created) < Duration::from_secs(600));
            if map.len() != before {
                debug!(
                    "Rate-limit cache swept: {} -> {} entries",
                    before,
                    map.len()
                );
            }
        }
    });
}

/// 在带有指定 TTL 的任务本地缓存作用域中执行异步操作。
pub async fn with_cache_scope<T>(
    ttl: Option<Duration>,
    f: impl std::future::Future<Output = T>,
) -> T {
    CACHE_CTX
        .scope(
            CacheScopeCtx {
                ttl,
                touched: Mutex::new(Vec::new()),
            },
            f,
        )
        .await
}
