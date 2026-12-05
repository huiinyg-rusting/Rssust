use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::Path;
use std::sync::{Mutex, OnceLock, RwLock, RwLockReadGuard};
use std::thread;
use std::time::Duration;
use tracing::{info, warn};

static CONFIG: OnceLock<RwLock<Config>> = OnceLock::new();
static CONFIG_UPDATE: Mutex<()> = Mutex::new(());

pub fn init() {
    let path = match exe_config_path() {
        Some(p) => p,
        None => return,
    };
    if !path.exists() {
        // config.toml 不存在时生成默认配置；max_concurrent 填入实际 CPU 核心数作为基数
        let default_config = format!(
            "[server]\nport = 7878\nmax_concurrent = {}\ntimeout = 60\nstatus_route = false\n# unix_socket = \"/run/rssust.sock\"\n\n[routes]\ndisabled = []\nrate_limit = {{}}\n\n[cookie]\norigins = [\"https://bilibili.com\"]",
            detect_cpu_cores()
        );
        match fs::write(&path, default_config) {
            Ok(()) => info!(
                "Config file not found, created default config: {}",
                path.display()
            ),
            Err(e) => warn!("Failed to create default config {}: {}", path.display(), e),
        }
    }
}

fn read_config() -> Config {
    let path = match exe_config_path() {
        Some(p) => p,
        None => return Config::default(),
    };
    let content = match fs::read_to_string(&path) {
        Ok(c) => c,
        Err(e) => {
            warn!("Can't read {}: {}; using defaults", path.display(), e);
            return Config::default();
        }
    };
    match toml::from_str(&content) {
        Ok(c) => c,
        Err(e) => {
            warn!("Invalid config {}: {}; using defaults", path.display(), e);
            Config::default()
        }
    }
}

fn cached() -> RwLockReadGuard<'static, Config> {
    CONFIG
        .get_or_init(|| RwLock::new(read_config()))
        .read()
        .expect("configuration cache lock is poisoned")
}

fn exe_config_path() -> Option<std::path::PathBuf> {
    let exe = env::current_exe().ok()?;
    Some(exe.parent()?.join("config.toml"))
}

/* 检测物理/逻辑 CPU 核心数，作为默认并发基数和默认配置模板的占位值 */
fn detect_cpu_cores() -> u8 {
    match thread::available_parallelism() {
        Ok(threads) => {
            let n = threads.get().try_into().unwrap_or(u8::MAX);
            debug_assert!(n >= 1);
            n
        }
        Err(e) => {
            warn!(
                "Failed to get CPU core count, defaulting to 1 thread: {}",
                e
            );
            1
        }
    }
}

#[derive(serde::Deserialize, serde::Serialize, Clone, Default)]
pub struct Config {
    pub server: Option<ServerConfig>,
    pub routes: Option<RoutesConfig>,
    pub cookie: Option<CookieConfig>,
}

#[derive(serde::Deserialize, serde::Serialize, Clone, Default)]
pub struct ServerConfig {
    pub port: Option<u16>,
    pub max_concurrent: Option<u32>,
    pub timeout: Option<u64>,
    /* 是否开放 /status 状态页（默认 false 关闭） */
    pub status_route: Option<bool>,
    /* 额外的 AF_UNIX 监听地址（如 "/run/rssust.sock"）；空或未配置则只监听 TCP */
    pub unix_socket: Option<String>,
}

#[derive(serde::Deserialize, serde::Serialize, Clone, Default)]
pub struct RoutesConfig {
    pub disabled: Option<Vec<String>>,
    /// 路由名 -> 缓存/限流间隔（秒）
    pub rate_limit: Option<HashMap<String, u64>>,
}

#[derive(serde::Deserialize, serde::Serialize, Clone, Default)]
pub struct CookieConfig {
    /// 需要导出的网址列表（`rssust cookie <browser>` 会导出这些站点的 cookies）
    pub origins: Option<Vec<String>>,
}

fn write_config(path: &Path, config: &Config) -> anyhow::Result<()> {
    let content = toml::to_string_pretty(config)?;
    fs::write(path, content)
        .map_err(|e| anyhow::anyhow!("Failed to write config {}: {}", path.display(), e))?;
    Ok(())
}

fn update_config_and_save(
    cache: &RwLock<Config>,
    path: &Path,
    update: impl FnOnce(&mut Config),
) -> anyhow::Result<()> {
    let _update_guard = CONFIG_UPDATE
        .lock()
        .map_err(|_| anyhow::anyhow!("Configuration update lock is poisoned"))?;
    let mut updated = cache
        .read()
        .map_err(|_| anyhow::anyhow!("Configuration cache lock is poisoned"))?
        .clone();
    update(&mut updated);

    let mut current = cache
        .write()
        .map_err(|_| anyhow::anyhow!("Configuration cache lock is poisoned"))?;
    write_config(path, &updated)?;
    *current = updated;
    Ok(())
}

/// 修改当前配置并保存；写盘成功后刷新运行时缓存。
pub fn update_and_save(update: impl FnOnce(&mut Config)) -> anyhow::Result<()> {
    let path = exe_config_path()
        .ok_or_else(|| anyhow::anyhow!("Failed to determine the config file path"))?;
    let cache = CONFIG.get_or_init(|| RwLock::new(read_config()));
    update_config_and_save(cache, &path, update)?;
    info!("Saved and refreshed config: {}", path.display());
    Ok(())
}

/// 用传入的完整配置替换当前配置并保存。
pub fn save_and_reload(config: Config) -> anyhow::Result<()> {
    update_and_save(move |current| *current = config)
}

/// 返回当前运行时配置的 TOML 表示。
pub fn current_config_toml() -> anyhow::Result<String> {
    Ok(toml::to_string_pretty(&*cached())?)
}

pub fn server_port() -> u16 {
    cached()
        .server
        .as_ref()
        .and_then(|s: &ServerConfig| s.port)
        .unwrap_or(7878)
}

///并发上限：max_concurrent * 2（默认 CPU 核心数 * 2）
pub fn max_concurrent() -> u32 {
    let base = cached()
        .server
        .as_ref()
        .and_then(|s: &ServerConfig| s.max_concurrent)
        .unwrap_or_else(|| detect_cpu_cores() as u32);
    base.saturating_mul(2).max(1)
}

///上游请求超时（秒）
pub fn request_timeout() -> Duration {
    Duration::from_secs(
        cached()
            .server
            .as_ref()
            .and_then(|s: &ServerConfig| s.timeout)
            .unwrap_or(60),
    )
}

pub fn is_route_disabled(route: &str) -> bool {
    cached()
        .routes
        .as_ref()
        .and_then(|r: &RoutesConfig| r.disabled.as_ref())
        .is_some_and(|v| v.iter().any(|d| d == route))
}

/// 该路由的上游响应缓存间隔（秒）；未配置则返回 None（不缓存）。
pub fn rate_limit_secs(route: &str) -> Option<u64> {
    cached()
        .routes
        .as_ref()
        .and_then(|r: &RoutesConfig| r.rate_limit.as_ref())
        .and_then(|m| m.get(route).copied())
}

/// `rssust cookie` 需要导出的网址列表（`[cookie].origins`）。
pub fn cookie_origins() -> Vec<String> {
    cached()
        .cookie
        .as_ref()
        .and_then(|c: &CookieConfig| c.origins.as_ref())
        .cloned()
        .unwrap_or_default()
}

/// 是否开放 `/status` 状态页（`[server] status_route`，默认 false=关闭）
pub fn status_route_enabled() -> bool {
    cached()
        .server
        .as_ref()
        .and_then(|s: &ServerConfig| s.status_route)
        .unwrap_or(false)
}

/// 可选的 AF_UNIX 监听地址（`[server] unix_socket`）；`None` 表示未启用。
pub fn unix_socket() -> Option<String> {
    cached()
        .server
        .as_ref()
        .and_then(|s: &ServerConfig| s.unix_socket.as_ref())
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(str::to_string)
}
