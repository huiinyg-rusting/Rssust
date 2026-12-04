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
