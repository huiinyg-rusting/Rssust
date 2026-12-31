//! 管理与当前可执行文件同目录的 `config.toml` 配置及其运行时缓存。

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

/// 确保可执行文件同目录存在默认配置文件。
pub fn init() {
    let path = match exe_config_path() {
        Some(p) => p,
        None => return,
    };
    if !path.exists() {
        // config.toml 不存在时生成默认配置；max_concurrent 填入实际 CPU 核心数作为基数
        let default_config = format!(
            "[server]\nport = 7878\nmax_concurrent = {}\ntimeout = 60\nstatus_route = false\n# unix_socket = \"/run/rssust.sock\"\n\n[routes]\ndisabled = []\nrate_limit = {{}}\n\n[cookie]\n# 导出域名自动推导；可选 include/exclude/ignore_expired",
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

/// 读取并解析配置文件；无法读取或解析时记录警告并使用默认配置。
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

/// 延迟初始化配置缓存，并返回其只读锁。
fn cached() -> RwLockReadGuard<'static, Config> {
    let lock = CONFIG.get_or_init(|| RwLock::new(read_config()));
    match lock.read() {
        Ok(guard) => guard,
        Err(poisoned) => {
            warn!("Configuration cache lock was poisoned; recovering current configuration");
            lock.clear_poison();
            poisoned.into_inner()
        }
    }
}

/// 返回当前可执行文件所在目录。
pub fn exe_dir() -> Option<std::path::PathBuf> {
    let exe = env::current_exe().ok()?;
    exe.parent().map(|p| p.to_path_buf())
}

/// 返回当前可执行文件同目录下的配置文件路径。
fn exe_config_path() -> Option<std::path::PathBuf> {
    Some(exe_dir()?.join("config.toml"))
}

/// 检测可用 CPU 数量，供默认并发配置使用。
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

/// 程序的顶层配置。
#[derive(serde::Deserialize, serde::Serialize, Clone, Default)]
pub struct Config {
    /// HTTP 服务和监听相关设置。
    pub server: Option<ServerConfig>,
    /// 路由启用状态及缓存间隔设置。
    pub routes: Option<RoutesConfig>,
    /// 浏览器 Cookie 导出设置。
    pub cookie: Option<CookieConfig>,
}

/// HTTP 服务相关配置，对应 `config.toml` 的 `[server]` 段。
#[derive(serde::Deserialize, serde::Serialize, Clone, Default)]
pub struct ServerConfig {
    /// HTTP 服务监听端口，默认 `7878`。
    pub port: Option<u16>,
    /// 并发基数；运行时上限为该值的两倍。
    pub max_concurrent: Option<u32>,
    /// 配置的上游请求超时秒数，默认 `60`。
    pub timeout: Option<u64>,
    /// 是否开放 `/status` 状态页，默认关闭。
    pub status_route: Option<bool>,
    /// 可选的 AF_UNIX 监听地址；未配置或为空时不启用。
    pub unix_socket: Option<String>,
}

/// 路由管理配置，对应 `config.toml` 的 `[routes]` 段。
#[derive(serde::Deserialize, serde::Serialize, Clone, Default)]
pub struct RoutesConfig {
    /// 被禁用的路由名称列表。
    pub disabled: Option<Vec<String>>,
    /// 路由名称到上游响应缓存间隔（秒）的映射。
    pub rate_limit: Option<HashMap<String, u64>>,
}

/// Cookie 导出配置，对应 `config.toml` 的 `[cookie]` 段。
#[derive(serde::Deserialize, serde::Serialize, Clone, Default)]
pub struct CookieConfig {
    /// Cookie 导出时需要访问的站点来源列表。
    pub origins: Option<Vec<String>>,
    /// 仅保留 name 或 domain 命中这些子串的 Cookie；为空表示不限。
    pub include: Option<Vec<String>>,
    /// 丢弃 name 或 domain 命中这些子串的 Cookie。
    pub exclude: Option<Vec<String>>,
    /// 是否跳过已过期的 Cookie，默认 true。
    pub ignore_expired: Option<bool>,
}

/// 将配置序列化为 TOML 并写入指定路径。
fn write_config(path: &Path, config: &Config) -> anyhow::Result<()> {
    let content = toml::to_string_pretty(config)?;
    fs::write(path, content)
        .map_err(|e| anyhow::anyhow!("Failed to write config {}: {}", path.display(), e))?;
    Ok(())
}

/// 在锁保护下更新配置副本，写入文件后再替换运行时缓存。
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

/// 用传入的完整配置替换当前配置、写入文件并刷新运行时缓存。
pub fn save_and_reload(config: Config) -> anyhow::Result<()> {
    update_and_save(move |current| *current = config)
}

/// 从磁盘重新读取 `config.toml` 并刷新运行时缓存。
///
/// 仅安全项会在运行中的服务里即时生效：`routes.disabled`、`routes.rate_limit`、
/// `server.timeout`、`server.status_route`、`cookie.origins`。
/// `server.port` / `server.unix_socket` / `server.max_concurrent` 需要重启服务。
pub fn reload_from_disk() -> anyhow::Result<()> {
    let path = exe_config_path()
        .ok_or_else(|| anyhow::anyhow!("Failed to determine the config file path"))?;
    let fresh = read_config();
    let cache = CONFIG.get_or_init(|| RwLock::new(Config::default()));
    let mut current = cache
        .write()
        .map_err(|_| anyhow::anyhow!("Configuration cache lock is poisoned"))?;
    *current = fresh;
    info!("Reloaded config from {}", path.display());
    Ok(())
}

/// 返回当前运行时配置的 TOML 表示。
pub fn current_config_toml() -> anyhow::Result<String> {
    Ok(toml::to_string_pretty(&*cached())?)
}

/// 返回 HTTP 服务端口；未配置时使用 `7878`。
pub fn server_port() -> u16 {
    cached()
        .server
        .as_ref()
        .and_then(|s: &ServerConfig| s.port)
        .unwrap_or(7878)
}

/// 返回请求并发许可上限。
///
/// 配置值会乘以二；未配置时使用可用 CPU 数量作为基数，最小上限为 1。
pub fn max_concurrent() -> u32 {
    let base = cached()
        .server
        .as_ref()
        .and_then(|s: &ServerConfig| s.max_concurrent)
        .unwrap_or_else(|| detect_cpu_cores() as u32);
    base.saturating_mul(2).max(1)
}

/// 返回配置的上游请求超时时长；未配置时使用 60 秒。
pub fn request_timeout() -> Duration {
    Duration::from_secs(
        cached()
            .server
            .as_ref()
            .and_then(|s: &ServerConfig| s.timeout)
            .unwrap_or(60),
    )
}

/// 判断指定路由是否出现在禁用列表中。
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

/// 返回 Cookie 导出使用的站点来源列表；未配置时返回空列表。
pub fn cookie_origins() -> Vec<String> {
    cached()
        .cookie
        .as_ref()
        .and_then(|c: &CookieConfig| c.origins.as_ref())
        .cloned()
        .unwrap_or_default()
}

/// 返回 Cookie 筛选的白名单子串；为空表示不限制。
pub fn cookie_include() -> Vec<String> {
    cached()
        .cookie
        .as_ref()
        .and_then(|c: &CookieConfig| c.include.as_ref())
        .cloned()
        .unwrap_or_default()
}

/// 返回 Cookie 筛选的黑名单子串。
pub fn cookie_exclude() -> Vec<String> {
    cached()
        .cookie
        .as_ref()
        .and_then(|c: &CookieConfig| c.exclude.as_ref())
        .cloned()
        .unwrap_or_default()
}

/// 是否跳过过期 Cookie；默认 true。
pub fn cookie_ignore_expired() -> bool {
    cached()
        .cookie
        .as_ref()
        .and_then(|c: &CookieConfig| c.ignore_expired)
        .unwrap_or(true)
}

/// 判断是否开放 `/status` 状态页；未配置时默认关闭。
pub fn status_route_enabled() -> bool {
    cached()
        .server
        .as_ref()
        .and_then(|s: &ServerConfig| s.status_route)
        .unwrap_or(false)
}

/// 返回修剪空白后的 AF_UNIX 监听地址；未配置或为空时返回 `None`。
pub fn unix_socket() -> Option<String> {
    cached()
        .server
        .as_ref()
        .and_then(|s: &ServerConfig| s.unix_socket.as_ref())
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::Config;

    #[test]
    fn parses_cookie_filter_fields() {
        let cfg: Config = toml::from_str(
            "[cookie]\norigins = [\"https://bilibili.com\"]\ninclude = [\"SESSDATA\"]\nexclude = [\"_ga\"]\nignore_expired = false\n",
        )
        .unwrap();
        let cookie = cfg.cookie.unwrap();
        assert_eq!(cookie.include.unwrap(), vec!["SESSDATA"]);
        assert_eq!(cookie.exclude.unwrap(), vec!["_ga"]);
        assert_eq!(cookie.ignore_expired, Some(false));
    }
}
