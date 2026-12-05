use std::env;
use tokio::net::TcpListener;
use tracing::{error, info, warn};

use rssust::{config, connect::handle_connection};

#[cfg(feature = "cookie")]
use cookie_scoop::BrowserName;
#[cfg(feature = "cookie")]
use rssust::cookies::extract_cookies_to_json;
#[cfg(feature = "docs")]
use rssust::doc::doc_generate;

#[tokio::main]
async fn main() {
    rssust::logger::init();
    config::init();
    let args: Vec<String> = env::args().collect();
    let subcommand = args.get(1).map(String::as_str);

    #[cfg(feature = "docs")]
    if subcommand == Some("docs") {
        info!("Generating docs HTML");
        match doc_generate() {
            Ok(()) => info!("DOCS:Done"),
            Err(e) => error!("Docs generation failed: {}", e),
        }
        return;
    }
    #[cfg(feature = "cookie")]
    if matches!(subcommand, Some("cookie" | "cookies")) {
        info!("Exporting browser cookies");
        match extract_cookies_to_json(match args.get(2).expect("没有指明浏览器").as_str() {
            "firefox" => BrowserName::Firefox,
            "chrome" | "chromium" | "chromebeta" => BrowserName::Chrome,
            #[cfg(target_os = "macos")]
            "safari" => BrowserName::Safari,
            #[cfg(target_os = "windows")]
            "edge" => BrowserName::Edge,
            _ => panic!("浏览器未知"),
        })
        .await
        {
            Ok(()) => info!("Cookies exported successfully"),
            Err(e) => error!("Cookie export failed: {}", e),
        }
        return;
    }
    if let Some(cmd) = subcommand {
        eprintln!("Unknown subcommand: {}", cmd);
        print_usage();
        std::process::exit(1);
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
                        Some(s) => {
                            s.recv().await;
                        }
                        None => std::future::pending::<()>().await,
                    }
                }
                #[cfg(not(unix))]
                {
                    std::future::pending::<()>().await;
                }
            }, if cfg!(unix) => {
                info!("Received SIGTERM, shutdown requested");
                break;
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

/// 启动可选的 AF_UNIX 监听；返回监听任务的句柄。返回 `None` 表示未配置。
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

#[cfg(unix)]
fn remove_unix_socket(path: &str) {
    match std::fs::remove_file(path) {
        Ok(()) => info!("Removed unix socket {}", path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => warn!("Failed to remove unix socket {}: {}", path, e),
    }
}

fn print_usage() {
    eprintln!("Usage: rssust [docs] [cookie <browser>]");
    eprintln!("  (no args)           start the RSS server");
    #[cfg(feature = "docs")]
    eprintln!("  docs                generate documentation HTML");
    #[cfg(feature = "cookie")]
    eprintln!("  cookie <browser>    export browser cookies (firefox/chrome/edge/safari)");
}
