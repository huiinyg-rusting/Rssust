# FFI 调用说明

### [English](ffi_en.md)

Rssust 提供基于 C ABI 的同步接口，可供 C、C++ 等支持 C ABI 的语言调用。该接口接收路由路径和查询参数，执行对应路由，并返回 HTTP 风格的状态码和响应内容。

## 构建动态库

在仓库根目录构建 release 动态库：

```sh
cargo build --release --lib
```

Linux 下产物为 `target/release/librssust.so`。`Cargo.toml` 同时配置了 `rlib` 和 `cdylib`：前者供 Rust 程序链接，后者供 FFI 使用。

## 导出接口

```c
typedef struct Report {
    int32_t status;
    char *message;
} Report;

Report request_from_ffi(const char *request);
void free_report_message(char *message);
```

- `request_from_ffi` 接收 NUL 结尾的 UTF-8 路由路径，可附带查询字符串，例如 `/crates_new?count=1`。输入字符串由调用方持有，调用期间必须有效；Rssust 不会释放或修改它。
- 返回的 `Report` 按 C ABI 布局传递。`status` 为 `200` 表示成功；未注册或被禁用的路由通常返回 `404`；其他路由错误或内部错误通常返回 `500`，具体状态取决于错误类型。
- `message` 是由 Rssust 分配的 UTF-8、NUL 结尾字符串。成功时通常是 RSS XML，失败时是错误信息。它可能为 null，调用方使用前必须检查。
- 返回后应且只应调用一次 `free_report_message(report.message)` 释放消息。该释放函数接受 null 指针；不要用 C/C++ 的 `free` 或 `delete` 释放这块内存。
- FFI 边界会捕获可展开的 Rust panic，并尝试以 `500` 报告；这不包括进程中止等无法展开的情况。

## C++ 示例

```cpp
#include <cstdint>
#include <iostream>

extern "C" {
struct Report {
    std::int32_t status;
    char* message;
};

Report request_from_ffi(const char* request);
void free_report_message(char* message);
}

int main() {
    const char request[] = "/crates_new?count=1";
    Report report = request_from_ffi(request);

    std::cout << "status: " << report.status << '\n';
    if (report.message != nullptr) {
        std::cout << report.message << '\n';
        free_report_message(report.message);
    }
}
```

Linux 下编译并运行（假定 C++ 源文件名为 `ffi_example.cpp`）：

```sh
c++ -std=c++17 ffi_example.cpp \
  -L target/release -lrssust \
  -Wl,-rpath,"$PWD/target/release" \
  -o ffi_example
./ffi_example
```

该示例会请求 crates.io，因而需要可用的网络连接；上游服务或网络异常时，返回内容可能是错误报告，而不是 RSS。

## 实验性 `ffi-dynamic` feature（转接桥与钩子）

默认构建不包含这些导出符号。启用后只新增独立模块，默认 `extern_bindings` 与 `easyuser` 实现不变：

```sh
cargo build --lib --features ffi-dynamic
```

新增两个模块：

- `src/ffi_bridge.rs`：每个导出入口自带 `catch_unwind` 防护，把 panic 转成 `500 Report` / `null` / `-1`，只转接到已有实现，包括 `rssust_bridge_route`、`rssust_bridge_free`、`rssust_ffi_alloc`、`rssust_ffi_dup`、`rssust_ffi_abi_version`，以及纯 CPU 工具（`rssust_bridge_param_get`、`sanitize_xml_text`、`strip_script_style`、`resolve_url`、`truncate`、`now`、`rfc3339_to_rss`、`date_str_to_rss`、`rssust_bridge_build_rss`）。
- `src/ffi_hooks.rs`：解耦的替换型钩子注册表，支持 `SERVE`（替换监听循环）、`FETCH`（替换爬虫上游）、`ROUTE`（覆盖路由分发）。每个槽位最多一个回调，传入 null 即清空；回调返回 `-1`（`rssust_hook_fallback()`）表示放弃接管并回退默认逻辑。相关符号：`rssust_hook_set_serve` / `set_fetch` / `set_route`、`rssust_hook_serve_takeover`、`rssust_hook_clear` / `clear_all`、`rssust_hook_abi_version`、`rssust_hook_free_report_message`。

### 回调签名与内存契约

```c
#define HOOK_FALLBACK (-1)
#define HOOK_SERVE 1
#define HOOK_FETCH 2
#define HOOK_ROUTE 3

typedef int32_t (*ServeHook)(void);
typedef int32_t (*FetchHook)(const char *method, const char *url,
                             const char *headers_json, const char *body,
                             char **out_message);
typedef int32_t (*RouteHook)(const char *path, const char *query_json,
                             char **out_message);
```

- 回调返回 `-1` 表示回退；`200` 表示接管成功，消息写入 `*out_message`；其他值作为错误状态码/错误信息处理。`body`、`out_message` 可为 null，其余字符串指针在调用期间由 Rssust 持有。
- `*out_message` 必须由 `rssust_ffi_alloc` / `rssust_ffi_dup` 分配（不可使用 C `malloc`）；Rssust 读取后立即用 `free_report_message` 释放。`rssust_bridge_*` 返回的字符串同样用 `rssust_bridge_free` 或 `free_report_message` 释放。
- `SERVE` 钩子可在启用该 feature 编译的 `rssust` 二进制启动时自动触发，也可由外部 C 宿主注册后调用 `rssust_hook_serve_takeover()` 主动触发（返回 `1` 表示钩子已接管、`0` 表示回退）；该函数同步执行、不要求宿主自带 Tokio runtime，之后由宿主自行负责监听循环并调用 `request_from_ffi` / `rssust_bridge_route` 处理请求。
- 回调在 Tokio blocking 线程执行并受 `config.server.timeout` 超时约束；必须线程安全，不得阻塞过久（超时只能让 Rust 侧返回错误，无法终止卡住的 C 线程）。
- `catch_unwind` 只覆盖 Rust unwind panic；`panic=abort`、C++ 异常、`abort()`、段错误、SIGKILL/OOM 和宿主崩溃无法捕获。若需要隔离宿主崩溃，请使用独立 worker 进程 + IPC。

可运行 `python3 test/ffi_dynamic_example.py --lib target/debug/librssust.so` 验证桥接与三个钩子的接管/回退（FETCH 钩子演示离线替换 crates.io 上游）。

## 实验性 `ffi-plugins` feature（服务端插件加载）

`ffi-plugins` 依赖 `ffi-dynamic` 并新增 `libloading`。启用后 `rssust` 服务启动时会扫描可执行文件同目录 `plugins/` 下的平台动态库（`.so` / `.dylib` / `.dll`），也支持 `RSSUST_PLUGIN=/abs/path/plugin.so` 显式加载单个插件。每个插件导出：

```c
uint32_t rssust_plugin_init(const PluginHostApi *api);
```

返回值必须等于 `api->abi_version`（当前 `1`）才视为加载成功；否则跳过并记录告警。`PluginHostApi` 只传函数指针（注册 ROUTE/FETCH/SERVE 钩子、`ffi_alloc/ffi_dup/free`、`bridge_route`），插件不必反向链接 `librssust.so`。库会常驻进程，避免已注册回调失效；插件出错/版本不匹配不阻止服务启动。

可运行 `python3 test/ffi_plugin_smoke.py --bin ./target/debug/rssust`（会编译一个测试插件并验证 `/from_plugin` 路由）。

