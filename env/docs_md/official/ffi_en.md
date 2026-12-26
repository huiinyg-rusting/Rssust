# FFI Usage

### [简体中文](ffi_cn.md)

Rssust exposes a synchronous C ABI that can be called from C, C++, and other languages that support the C ABI. It accepts a route path and optional query parameters, executes the route, and returns an HTTP-style status code with the response body.

## Building the shared library

Build the release library from the repository root:

```sh
cargo build --release --lib
```

On Linux, the output is `target/release/librssust.so`. `Cargo.toml` builds both `rlib` and `cdylib`: the former is for Rust linking, while the latter is for FFI consumers.

## Exported interface

```c
#include <stdint.h>

typedef struct Report {
    int32_t status;
    char *message;
} Report;

Report request_from_ffi(const char *request);
void free_report_message(char *message);
```

- `request_from_ffi` accepts a NUL-terminated UTF-8 route path, optionally followed by a query string, such as `/crates_new?count=1`. The caller owns the input string; it must remain valid for the duration of the call. Rssust does not modify or free it.
- `Report` is returned using the C ABI layout. A `status` of `200` indicates success. An unregistered or disabled route normally returns `404`; other route or internal errors normally return `500`, depending on the error type.
- `message` is a NUL-terminated UTF-8 string allocated by Rssust. On success it is usually RSS XML; on failure it contains an error message. It may be null, so check it before use.
- After use, call `free_report_message(report.message)` exactly once. The function accepts a null pointer. Do not release this allocation with C/C++ `free` or `delete`.
- The FFI boundary catches Rust panics that unwind and attempts to return a `500` report. This does not cover process aborts or other failures that cannot unwind.

## C++ example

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

Compile and run on Linux (assuming the source file is named `ffi_example.cpp`):

```sh
c++ -std=c++17 ffi_example.cpp \
  -L target/release -lrssust \
  -Wl,-rpath,"$PWD/target/release" \
  -o ffi_example
./ffi_example
```

This example requests crates.io and therefore requires network access. If the upstream service or network is unavailable, the response may contain an error instead of RSS.

## Experimental `ffi-dynamic` feature (bridge and hooks)

Default builds do not export these symbols. Enabling the feature only adds standalone modules; the default `extern_bindings` and `easyuser` implementations are unchanged:

```sh
cargo build --lib --features ffi-dynamic
```

Two new modules:

- `src/ffi_bridge.rs`: every exported entry is wrapped in `catch_unwind`, converting panics into `500 Report` / `null` / `-1`, and forwards to existing implementations: `rssust_bridge_route`, `rssust_bridge_free`, `rssust_ffi_alloc`, `rssust_ffi_dup`, `rssust_ffi_abi_version`, plus pure CPU helpers (`rssust_bridge_param_get`, `sanitize_xml_text`, `strip_script_style`, `resolve_url`, `truncate`, `now`, `rfc3339_to_rss`, `date_str_to_rss`, `rssust_bridge_build_rss`).
- `src/ffi_hooks.rs`: decoupled replacement hooks for `SERVE` (replace the accept loop), `FETCH` (replace upstream scraping), and `ROUTE` (override route dispatch). Each slot holds at most one callback; passing null clears it. Returning `-1` (`rssust_hook_fallback()`) declines takeover and falls back to the default logic. Symbols: `rssust_hook_set_serve` / `set_fetch` / `set_route`, `rssust_hook_serve_takeover`, `rssust_hook_clear` / `clear_all`, `rssust_hook_abi_version`, `rssust_hook_free_report_message`.

### Callback signatures and memory contract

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

- Return `-1` to fall back, `200` for a successful takeover with the body written to `*out_message`, or any other value as an error status. `body` and `out_message` may be null; other input strings stay valid only for the duration of the call.
- `*out_message` must be allocated by `rssust_ffi_alloc` / `rssust_ffi_dup` (never C `malloc`); Rssust copies it and immediately frees it with `free_report_message`. Strings returned by `rssust_bridge_*` must be freed with `rssust_bridge_free` or `free_report_message`.
- The `SERVE` hook is triggered automatically at startup of an `rssust` binary built with this feature, or explicitly by an external C host calling `rssust_hook_serve_takeover()` after registering it (returns `1` on takeover, `0` on fallback). That function is synchronous and needs no Tokio runtime in the host; the host then owns its accept loop and can dispatch requests through `request_from_ffi` / `rssust_bridge_route`.
- Callbacks run on Tokio blocking threads under `config.server.timeout`; they must be thread-safe and non-blocking (a timeout returns an error on the Rust side but cannot kill a stuck C thread).
- `catch_unwind` only covers Rust unwind panics; `panic=abort`, C++ exceptions, `abort()`, segfaults, SIGKILL/OOM, and host crashes are not catchable. Use a separate worker process + IPC if host crashes must be isolated.

Run `python3 test/ffi_dynamic_example.py --lib target/debug/librssust.so` to verify the bridge and hook takeover/fallback (the FETCH hook demonstrates offline replacement of the crates.io upstream).

## Experimental `ffi-plugins` feature (server-side plugin loading)

`ffi-plugins` depends on `ffi-dynamic` and adds `libloading`. At startup, an enabled `rssust` binary scans platform shared libraries in `plugins/` next to the executable (`.so` / `.dylib` / `.dll`); `RSSUST_PLUGIN=/abs/path/plugin.so` loads a single plugin explicitly. Each plugin exports:

```c
uint32_t rssust_plugin_init(const PluginHostApi *api);
```

The return value must equal `api->abi_version` (currently `1`) or the plugin is skipped with a warning. `PluginHostApi` exposes only function pointers (register ROUTE/FETCH/SERVE hooks, `ffi_alloc/ffi_dup/free`, `bridge_route`), so plugins do not need to link back to `librssust.so`. Loaded libraries stay resident for process lifetime; plugin errors or ABI mismatches do not prevent server startup.

Run `python3 test/ffi_plugin_smoke.py --bin ./target/debug/rssust` (builds a test plugin and verifies the `/from_plugin` route).

