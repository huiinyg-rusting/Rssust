//! 初始化应用日志，并将依赖库的 `log` 日志桥接到 `tracing`。

use tracing_subscriber::EnvFilter;

/// 初始化日志系统。
///
/// 日志级别由 `RUST_LOG` 环境变量控制，未设置或格式无效时默认为 `info`。
/// 应用自身的 `tracing` 日志和依赖库通过 `LogTracer` 转发的 `log` 日志都会输出。
pub fn init() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    if tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_file(true)
        .with_line_number(true)
        .try_init()
        .is_err()
    {
        tracing::error!("Failed to set global tracing subscriber");
    }

    if let Err(e) = tracing_log::LogTracer::init() {
        tracing::error!("Failed to initialize LogTracer: {}", e);
    }
}
