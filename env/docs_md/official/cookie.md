# cookies 配置指南  
因为有些路由需要cookies,而cookies又不好分发，故作此教程以告诉导出哪个网站的cookies,又或者是否需要登录或者额外配置,cookies 示例格式：  
Because some routes require cookies, and cookies are hard to distribute, this tutorial was made to show how to export cookies from a website, or whether login or additional setup is needed. Example cookie format:  
 {  
   "name": "session_id",  
   "value": "abc123",  
   "domain": ".example.com",  
   "path": "/",  
   "secure": true,  
   "httpOnly": true,  
   "sameSite": "Lax",  
   "expirationDate": 1893456000  
 }  

You can use the browser plugin Cookie-Editor to export it, or use the built-in CLI command:

```
rssust cookie <browser>
```
子命令写 `cookie` 或 `cookies` 都可以。

Supported browsers: `firefox`, `chrome` (`chromium`/`chromebeta` 也映射到 chrome)（macOS: `safari`，Windows: `edge`）

Example:
```
./env/rssust cookie chrome
```

导出域名**无需手工注册**，按以下顺序自动推导并去重（只取需要 Cookie 的域名，不全量抓取上游）：
1. 运行时实际请求过的上游 origin（本进程内）；
2. 编译期注入的 cookie origin：路由源码中显式标记 `// rssust-cookie-origin: https://example.com`（独立二进制也生效）；
3. `cookies.json` 中已有条目的域名（用于刷新）；
4. 可选的 `[cookie] origins`（仅作额外补充）。

若以上都为空，`rssust cookie <browser>` 会报错提示先配置 `origins` 或补充标记。
Export origins are derived automatically (only cookie-needed domains, not all upstreams): runtime-observed origins → build-time `// rssust-cookie-origin:` markers embedded in the binary → domains already in `cookies.json` → optional `[cookie].origins`.

## Cookie 筛选 / Filtering

导出（`rssust cookie <browser>`）与读取 `cookies.json` 生成请求头时都按 `[cookie]` 规则筛选（重载配置后立即生效；导出会同时剔除已不符合规则的旧条目）：

```toml
[cookie]
include = ["SESSDATA", "bilibili.com"]   # 仅保留 name/domain 命中任意子串的 Cookie；空=不限
exclude = ["_ga", "track"]                # 丢弃 name/domain 命中任意子串的 Cookie
ignore_expired = true                     # 默认 true，跳过 expirationDate 已过期的 Cookie
```

额外规则：`secure` Cookie 只会用于 `https://` 请求头；同名 Cookie 只保留第一条；按目标 URL 筛选时会校验域名（带前导点允许子域）和路径（RFC 6265）。Cookie **不会自动附加到所有请求**：需要登录态的路由显式调用 `easyuser::cookie_header_for_url(&url)` 并把返回的 `Cookie` 头加入请求头，这样缓存键也会包含 Cookie，避免登录态串味。

When building a `Cookie` header, `[cookie]` rules are applied (effective immediately after config reload): `include` allowlist, `exclude` denylist (substring match on name/domain), and expiry filtering. `secure` cookies are only sent to HTTPS URLs; duplicate names are deduplicated. URL-aware selection also checks domain (leading dot allows subdomains) and RFC 6265 path matching. Cookies are **not** attached to every request automatically: routes that need login state explicitly call `easyuser::cookie_header_for_url(&url)` and add the returned `Cookie` header (so the cache key includes it too).

Tips: Linux 下 firefox 可能因为上游 crate 的问题需要链接文件夹修复  
## Bilibili  
bilibili.com  
无需登录，访客 cookies 即可  
注意：`bilibili_video_reply` 需要登录后的 cookies（需包含 SESSDATA）
