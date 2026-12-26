# 回归测试脚本

依赖：Python 3（仅标准库）。

## 1. CLI 冒烟测试（不需要网络）

```bash
python3 test/cli_smoke.py --bin ./target/release/rssust
```

会检查：
- `--help` / `--version`
- `list` 输出路由
- `show_config` / `config` / `print_config` 能打印配置（TOML）

## 2. HTTP 服务回归测试（默认不打外网路由）

先启动服务（另一个终端）：

```bash
./target/release/rssust
```

再跑：

```bash
python3 test/http_regression.py --base http://127.0.0.1:7878
```

会检查：
- `/`、`/favicon.ico`、`/docs/index.html`（若存在）
- `HEAD` 不返回 body，但 `Content-Length` 存在
- 未注册路由返回 404
- 可选：`/status`（仅当配置开启）

要测试某个真实路由（会访问外网/上游）：

```bash
python3 test/http_regression.py --base http://127.0.0.1:7878 --route /solidot --route /spacexsi_news?limit=2
```

## 3. 一键本地回归（构建 + CLI + 起服务测 HTTP）

```bash
bash test/run_regression.sh
```

可通过环境变量覆盖：
- `BIN=./target/release/rssust`
- `PORT=7878`

## 4. FFI 动态桥接与钩子（需 `ffi-dynamic` feature）

```bash
cargo build --lib --features ffi-dynamic
python3 test/ffi_dynamic_example.py --lib target/debug/librssust.so
```

会检查 `catch_unwind` 转接层、全部工具函数转发、`ROUTE` 钩子接管/回退/错误映射、`SERVE` 钩子接管/回退，以及用 `FETCH` 钩子离线替换 crates.io 上游。无需外网。

## 5. FFI 服务端插件加载（需 `ffi-plugins` feature）

```bash
cargo build --features ffi-plugins
python3 test/ffi_plugin_smoke.py --bin ./target/debug/rssust
```

会编译一个测试 C 插件放到临时 `plugins/`，验证 `/from_plugin` 路由与插件加载日志。需要本机 `cc`/`gcc`。
