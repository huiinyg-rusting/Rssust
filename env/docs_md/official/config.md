# About Config
# 关于配置

The server reads `config.toml` from the same directory as the executable.
If the file does not exist, it will be auto-created with default content.

服务器从可执行文件同目录读取 `config.toml`。如果文件不存在，会在首次启动时自动创建默认配置。

## Format / 格式

```toml
[server]
port = 7878
max_concurrent = 8
timeout = 60
status_route = false
# unix_socket = "/run/rssust.sock"

[routes]
disabled = []
rate_limit = { "/scientificamerican_news" = 5, "/defenseone_news" = 1 }

[cookie]
# origins = []       # 可选补充；默认自动推导导出域名
include = []
exclude = []
ignore_expired = true
```

## Fields / 字段说明

| Field / 字段 | Type / 类型 | Default / 默认值 | Description / 描述 |
|--------------|-------------|------------------|---------------------|
| `server.port` | `int` | `7878` | 服务器监听端口。Port the server listens on. |
| `server.max_concurrent` | `int` | 自动检测的 CPU 核心数 | 并发上限基数，实际许可数为该值 × 2。Base value of the concurrency limit; the actual number of permits is this value × 2. |
| `server.timeout` | `int` | `60` | 上游请求超时（秒）。Timeout for upstream requests, in seconds. |
| `server.status_route` | `bool` | `false` | 是否开放 `/status` 状态页（服务运行信息 JSON）。默认关闭；`true` 时访问 `/status` 返回 `{"status":"ok",...}`。Whether to enable the `/status` page (runtime info JSON). Disabled by default; when `true`, `/status` returns `{"status":"ok",...}`. |
| `server.unix_socket` | `string` | 未设置（关闭） | 额外的 AF_UNIX 监听地址，如 `"/run/rssust.sock"`；TCP 监听保持不变。socket 权限固定为 `0660`，启动时自动清理同名遗留 socket，退出（Ctrl-C）时删除。留空或不设置则仅监听 TCP。Optional AF_UNIX listen path (e.g. `"/run/rssust.sock"`); TCP listening stays enabled. Socket mode is `0660`; a stale socket at the same path is cleaned on startup and the file is removed on Ctrl-C. Omit or leave empty to listen on TCP only. |
| `routes.disabled` | `string[]` | `[]` | 需要禁用的路由列表，**带前导斜杠**（如 `"/zhihu_hot"`），漏掉斜杠不生效。List of routes to disable, with the leading slash (e.g. `"/zhihu_hot"`); entries without it have no effect. |
| `routes.rate_limit` | `table` | `{}` | 路由名到缓存间隔（秒）的映射。配置后该路由的上游响应会被缓存；间隔内的重复请求直接复用缓存、不再请求上游；若解析报错则自动清理缓存。Map of route name to cache interval (seconds); caches upstream responses and avoids re-fetching within the interval, auto-cleared on parse errors. |
| `cookie.origins` | `string[]` | 自动推导 | 可选补充：`rssust cookie <browser>` 额外导出 cookies 的网址列表；默认从运行时请求/路由源码中的 `rssust-cookie-origin` 标记/已有 `cookies.json` 自动推导（不全量导出所有上游）。Optional extra export URLs; by default origins are derived from observed requests, build-time `rssust-cookie-origin` markers, and existing `cookies.json` (not all upstreams). |
| `cookie.include` | `string[]` | `[]` | Cookie 筛选白名单：仅保留 `name` 或 `domain` 命中任意子串的 Cookie；为空表示不限。Allowlist substrings matched against cookie `name`/`domain`; empty means no restriction. |
| `cookie.exclude` | `string[]` | `[]` | Cookie 筛选黑名单：丢弃 `name` 或 `domain` 命中任意子串的 Cookie。Denylist substrings matched against cookie `name`/`domain`. |
| `cookie.ignore_expired` | `bool` | `true` | 是否跳过 `expirationDate` 已过期的 Cookie。Whether to skip cookies whose `expirationDate` is in the past. |

## Examples / 示例

禁用 `zhihu_hot` 和 `bilibili_weekly` 两个路由，并手动指定并发上限与超时：

```toml
[server]
port = 8080
max_concurrent = 4
timeout = 30

[routes]
disabled = ["/zhihu_hot", "/bilibili_weekly"]
```

不指定 `max_concurrent` 时，程序自动使用检测到的 CPU 核心数；不指定 `timeout` 时默认 60 秒；不指定 `port` 时默认 `7878`：

```toml
[routes]
disabled = []
```

同时监听 TCP 和 AF_UNIX。适合由本机反向代理/Nginx 转发，避免占用公网端口：

```toml
[server]
port = 7878
unix_socket = "/run/rssust.sock"
```

```bash
curl --unix-socket /run/rssust.sock http://localhost/zhihu_hot
```

## Runtime reload / 运行时重载

Safe fields can be reloaded without restarting the server:

- `routes.disabled`
- `routes.rate_limit`
- `server.timeout`
- `server.status_route`
- `cookie.origins` / `cookie.include` / `cookie.exclude` / `cookie.ignore_expired`

Requires restart:

- `server.port`
- `server.unix_socket`
- `server.max_concurrent`

```bash
# reload config.toml from exe directory
./rssust reload_config

# Unix signal (same safe-field scope)
kill -HUP <pid>

# clear in-memory upstream response cache
./rssust clear_cache

# Unix signal
kill -USR1 <pid>
```

以下字段可在服务运行中重载（无需重启）：`routes.disabled`、`routes.rate_limit`、`server.timeout`、`server.status_route`、`cookie.origins`、`cookie.include`、`cookie.exclude`、`cookie.ignore_expired`。  
需要重启才生效：`server.port`、`server.unix_socket`、`server.max_concurrent`。可用 `rssust reload_config`（或 Unix `SIGHUP`）重载配置，用 `rssust clear_cache`（或 Unix `SIGUSR1`）清空上游响应缓存。

## Logging / 日志

The program uses `tracing` as the logging backend. Our own code uses `tracing` macros directly
(`tracing::warn!`, `tracing::error!`, etc.). The `tracing-log` bridge forwards `log` crate records
from third-party dependencies (reqwest, hyper, etc.) into the same `tracing` subscriber.

程序使用 `tracing` 作为日志后端。项目自身代码直接使用 `tracing` 宏
（`tracing::warn!`、`tracing::error!` 等）；第三方依赖（reqwest、hyper 等）仍使用
`log` crate，通过 `tracing-log` 桥接统一转发到同一个 `tracing` 订阅器输出。

Log level is controlled by the `RUST_LOG` environment variable, default is `info`.
You can also set a per-target level, e.g. `RUST_LOG=info,rssust=debug`.

日志级别通过环境变量 `RUST_LOG` 控制，默认级别为 `info`。
也可以单独指定某个模块的级别，如 `RUST_LOG=info,rssust=debug`。

```bash
# 默认 info 级别
./rssust

# 显示 debug 级别日志
RUST_LOG=debug ./rssust

# 只显示 warn 及以上的日志
RUST_LOG=warn ./rssust

# 本项目模块用 debug，第三方库保持 info
RUST_LOG=info,rssust=debug ./rssust
```
