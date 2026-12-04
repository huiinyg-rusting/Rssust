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
