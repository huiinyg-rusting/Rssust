//! Rssust 二进制入口：处理 CLI 命令并启动 TCP/可选 Unix socket 服务。

use std::env;
use tokio::net::TcpListener;
use tracing::{error, info, warn};

use rssust::{config, connect::handle_connection};

/// 初始化配置与日志，处理命令行，并在需要时启动 HTTP 服务。
#[tokio::main]
async fn main() {
    rssust::logger::init();
    let args: Vec<String> = env::args().collect();
    config::init();
    let start_server = match rssust::cli::handle_cli(&args).await {
        Ok(start_server) => start_server,
        Err(error) => {
            error!("CLI command failed: {error:#}");
            std::process::exit(1);
        }
    };
    if !start_server {
        return;
    }
    let port = config::server_port();
    let addr = format!("127.0.0.1:{}", port);
    let listener = match TcpListener::bind(&addr).await {
        Ok(l) => l,
        Err(e) => {
            error!("Failed to bind port {}: {}", port, e);
            std::process::exit(1);
        }
    };
    info!("Starting server, listening on {}", addr);

    #[cfg(unix)]
    let unix_socket_path = config::unix_socket();
    #[cfg(unix)]
    let unix_task = start_unix_listener(unix_socket_path.clone());

    #[cfg(not(unix))]
    if config::unix_socket().is_some() {
        warn!(
            "[server] unix_socket is configured, but Unix domain sockets are unsupported on this platform"
        );
    }

    rssust::rate_limit::spawn_cleaner();
    #[cfg(unix)]
    let mut sigterm =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
    #[cfg(unix)]
    let mut sighup = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()).ok();
    #[cfg(unix)]
    let mut sigusr1 =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::user_defined1()).ok();
    loop {
        tokio::select! {
            result = listener.accept() => {
                match result {
                    Ok((stream, _)) => {
                        tokio::spawn(handle_connection(stream));
                    }
                    Err(e) => {
                        warn!("Failed to accept connection: {}", e);
                    }
                }
            }
            _ = tokio::signal::ctrl_c() => {
                info!("Received Ctrl-C, shutdown requested");
                break;
            }
            _ = async {
                #[cfg(unix)]
                {
                    match sigterm.as_mut() {
                        Some(s) => { s.recv().await; }
                        None => std::future::pending::<()>().await,
                    }
                }
                #[cfg(not(unix))]
                { std::future::pending::<()>().await; }
            }, if cfg!(unix) => {
                info!("Received SIGTERM, shutdown requested");
                break;
            }
            _ = async {
                #[cfg(unix)]
                {
                    match sighup.as_mut() {
                        Some(s) => { s.recv().await; }
                        None => std::future::pending::<()>().await,
                    }
                }
                #[cfg(not(unix))]
                { std::future::pending::<()>().await; }
            }, if cfg!(unix) => {
                match config::reload_from_disk() {
                    Ok(()) => info!("Config reloaded (safe fields: routes.disabled/rate_limit, server.timeout/status_route, cookie.origins/include/exclude/ignore_expired)"),
                    Err(e) => warn!("Config reload failed: {}", e),
                }
            }
            _ = async {
                #[cfg(unix)]
                {
                    match sigusr1.as_mut() {
                        Some(s) => { s.recv().await; }
                        None => std::future::pending::<()>().await,
                    }
                }
                #[cfg(not(unix))]
                { std::future::pending::<()>().await; }
            }, if cfg!(unix) => {
                let removed = rssust::rate_limit::clear_all();
                info!("Cleared {} cached upstream response(s) by SIGUSR1", removed);
            }
        }
    }
    #[cfg(unix)]
    {
        if let Some(task) = unix_task {
            task.abort();
        }
        if let Some(path) = &unix_socket_path {
            remove_unix_socket(path);
        }
    }
    info!("Server stopped.");
}

/// 启动可选的 AF_UNIX 监听并返回监听任务句柄。
///
/// 未配置 socket 路径时返回 `None`；路径被普通文件占用或监听无法创建时记录错误并退出。
#[cfg(unix)]
fn start_unix_listener(path: Option<String>) -> Option<tokio::task::JoinHandle<()>> {
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    use tokio::net::UnixListener;

    let path = path?;
    let socket_path = std::path::PathBuf::from(&path);

    // 清理上次异常退出遗留的 socket 文件；普通文件绝不删除
    match std::fs::symlink_metadata(&socket_path) {
        Ok(meta) if meta.file_type().is_socket() => {
            if let Err(e) = std::fs::remove_file(&socket_path) {
                error!("Failed to remove stale unix socket {}: {}", path, e);
                std::process::exit(1);
            }
            info!("Removed stale unix socket {}", path);
        }
        Ok(_) => {
            error!(
                "Unix socket path {} exists and is not a socket; refusing to remove it",
                path
            );
            std::process::exit(1);
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            error!("Failed to inspect unix socket {}: {}", path, e);
            std::process::exit(1);
        }
    }

    let listener = match UnixListener::bind(&socket_path) {
        Ok(l) => l,
        Err(e) => {
            error!("Failed to bind unix socket {}: {}", path, e);
            std::process::exit(1);
        }
    };
    if let Err(e) = std::fs::set_permissions(&socket_path, std::fs::Permissions::from_mode(0o660)) {
        warn!("Failed to set permissions on unix socket {}: {}", path, e);
    }
    info!("Listening on unix socket {} (mode 0660)", path);

    Some(tokio::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    tokio::spawn(handle_connection(stream));
                }
                Err(e) => warn!("Failed to accept unix connection: {}", e),
            }
        }
    }))
}

/// 移除服务关闭后遗留的 Unix socket 文件。
#[cfg(unix)]
fn remove_unix_socket(path: &str) {
    match std::fs::remove_file(path) {
        Ok(()) => info!("Removed unix socket {}", path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => warn!("Failed to remove unix socket {}: {}", path, e),
    }
}
