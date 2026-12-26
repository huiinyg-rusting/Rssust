//! `ffi-plugins` feature 下的服务端插件加载。
//!
//! 启动时扫描可执行文件同目录 `plugins/` 中的动态库（扩展名取平台 `DLL_EXTENSION`），
//! 调用导出的 `rssust_plugin_init(api)`，由插件通过 [`PluginHostApi`] 注册钩子。
//! 单个插件加载失败或 ABI 版本不匹配只记警告并跳过，不影响其余插件与默认行为。
//!
//! 插件不需要链接 `librssust.so`：所有宿主能力通过 API 表传入，避免动态符号导出差异。
//! 加载后的 `Library` 常驻进程，防止钩子函数指针悬空；卸载插件需重启进程。

use crate::extern_bindings::Report;
use crate::ffi_bridge::guard;
use crate::ffi_bridge::{
    rssust_bridge_free, rssust_bridge_route, rssust_ffi_alloc, rssust_ffi_dup,
};
use crate::ffi_hooks::{
    FetchHookFn, RouteHookFn, ServeHookFn, rssust_hook_clear_all, rssust_hook_set_fetch,
    rssust_hook_set_route, rssust_hook_set_serve,
};
use libloading::{Library, Symbol};
use std::ffi::c_char;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use tracing::{info, warn};

/// 插件 ABI 版本；插件的 `rssust_plugin_init` 必须返回该值才算加载成功。
pub const PLUGIN_ABI_VERSION: u32 = 1;

/// 传给插件 `rssust_plugin_init` 的宿主 API 表（按 C ABI 布局）。
#[repr(C)]
pub struct PluginHostApi {
    pub abi_version: u32,
    pub set_route: extern "C" fn(Option<RouteHookFn>),
    pub set_fetch: extern "C" fn(Option<FetchHookFn>),
    pub set_serve: extern "C" fn(Option<ServeHookFn>),
    pub clear_all: extern "C" fn(),
    pub ffi_alloc: extern "C" fn(usize) -> *mut c_char,
    pub ffi_dup: unsafe extern "C" fn(*const c_char) -> *mut c_char,
    pub free: unsafe extern "C" fn(*mut c_char),
    pub bridge_route: unsafe extern "C" fn(*const c_char) -> Report,
}

static HOST_API: PluginHostApi = PluginHostApi {
    abi_version: PLUGIN_ABI_VERSION,
    set_route: rssust_hook_set_route,
    set_fetch: rssust_hook_set_fetch,
    set_serve: rssust_hook_set_serve,
    clear_all: rssust_hook_clear_all,
    ffi_alloc: rssust_ffi_alloc,
    ffi_dup: rssust_ffi_dup,
    free: rssust_bridge_free,
    bridge_route: rssust_bridge_route,
};

/// 插件入口符号名。
const INIT_SYMBOL: &[u8] = b"rssust_plugin_init\0";

/// 保持已加载插件常驻，避免注册到钩子的函数指针随 `Library` 释放而失效。
fn loaded_libraries() -> &'static Mutex<Vec<Library>> {
    static LOADED: OnceLock<Mutex<Vec<Library>>> = OnceLock::new();
    LOADED.get_or_init(|| Mutex::new(Vec::new()))
}

fn plugins_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.to_path_buf()))
        .unwrap_or_default()
        .join("plugins")
}

fn plugin_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(single) = std::env::var_os("RSSUST_PLUGIN") {
        let path = PathBuf::from(single);
        if !path.as_os_str().is_empty() {
            paths.push(path);
        }
    }
    let dir = plugins_dir();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let ext = std::env::consts::DLL_EXTENSION;
        paths.extend(
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| {
                    path.is_file() && path.extension().and_then(|e| e.to_str()) == Some(ext)
                }),
        );
    }
    paths.sort();
    paths.dedup();
    paths
}

/// 加载 `plugins/` 下的全部插件；失败时仅记录警告，保证服务仍按默认逻辑启动。
pub fn load_plugins() {
    let paths = plugin_paths();
    if paths.is_empty() {
        return;
    }
    info!(
        "Scanning {} plugin candidate(s) in {}",
        paths.len(),
        plugins_dir().display()
    );
    for path in paths {
        guard((), || load_one(&path));
    }
}

fn load_one(path: &PathBuf) {
    // SAFETY: 动态库由插件提供者控制，与 FFI 回调风险一致；init 调用被 guard 包裹。
    unsafe {
        let library = match Library::new(path) {
            Ok(library) => library,
            Err(e) => {
                warn!("Failed to load plugin {}: {}", path.display(), e);
                return;
            }
        };
        let init: Symbol<unsafe extern "C" fn(*const PluginHostApi) -> u32> =
            match library.get(INIT_SYMBOL) {
                Ok(symbol) => symbol,
                Err(e) => {
                    warn!(
                        "Plugin {} missing rssust_plugin_init: {}",
                        path.display(),
                        e
                    );
                    return;
                }
            };
        let version = init(&HOST_API);
        if version != PLUGIN_ABI_VERSION {
            warn!(
                "Plugin {} ABI version {} != {}; skipped",
                path.display(),
                version,
                PLUGIN_ABI_VERSION
            );
            return;
        }
        match loaded_libraries().lock() {
            Ok(mut loaded) => loaded.push(library),
            Err(poisoned) => {
                warn!("Plugin registry lock was poisoned; recovering");
                loaded_libraries().clear_poison();
                poisoned.into_inner().push(library);
            }
        }
        info!("Loaded plugin {}", path.display());
    }
}

/// 返回已成功加载的插件数量（供测试与诊断使用）。
pub fn loaded_count() -> usize {
    match loaded_libraries().lock() {
        Ok(loaded) => loaded.len(),
        Err(poisoned) => {
            loaded_libraries().clear_poison();
            poisoned.into_inner().len()
        }
    }
}

/// 确保 `PluginHostApi` 保持 C ABI 布局。
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_api_layout() {
        assert_eq!(HOST_API.abi_version, PLUGIN_ABI_VERSION);
        assert_eq!(
            std::mem::size_of::<PluginHostApi>() % std::mem::align_of::<PluginHostApi>(),
            0
        );
    }
}
