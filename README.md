<div align=center>  <img src="/Readme Image Hosting/2026-07-10_16-19.png" width=8%></div>

### [English HERE](env/docs_md/official/guide_en.md)
## [在线文档](https://huiinyg-rusting.github.io/Rssust/guide_cn.html)
# What is Rssust? 
Rssust是一个使用Rust语言做的**信息聚合转换软件**，希望让每个人在桌面电脑上使用网站转RSS这项技术，类似于Rsshub，***但目前还在开发***，
## 我们希望得到你的帮助
厌倦了**庞大的内存占用，缓慢的运行速度与自建门槛极高**以及**依赖于别人**建的Rsshub服务器但是有一天居然停服了，或者你干脆就是个**Rust迷**？

虽然现在Rssust的路由和RSShub的路由在数量上不是一个量级，但是这样提供了一个先例，也许借助AI技术，可以使Rssust的路由数量得到增长，但这可能有点抄袭的嫌疑，所以还是要求AI自己生成好了。所以如果这**侵犯了你的权利**，请邮件并且找所有可能的方式联系我，我会尽快处理。

如果你想自己做一个路由可以点这里：[路由制作指南——中文](/env/docs_md/official/new_router_cn.md)
这里是目前服务器支持的ROUTERS,你的左侧Router一栏都是，但这里有一些分类[ROUTERS](/env/docs_md/official/routes.md)
## 对于一般用户使用：
### 安装：
值得一提的是，运行时，可执行文件同目录（env）的结构如下所示：
```sh
env/
├── config.toml          # 配置文件，首次启动自动创建
├── cookies.json         # 可选，需要 cookies 的路由才会用到
├── docs/                # 运行 ./env/rssust docs 自动生成的 HTML 文档（无需手动维护）
├── docs_md/
│   ├── .......md
│   ├── SUMMARY.md
│   └── official
│       └── ......md
├── index/
│   ├── 404.html
│   └── index.html
├── scripts              # 可选，需要编译时开启 scripts feature
│   └── .......rhai
└── rssust
```
比较严苛
### 二进制：
运行二进制十分简单：在 release 下载平台包（`rssust-<版本>-<平台>.zip`），解压后启动即可。平台包默认不含文档；文档可单独下载 `rssust-<版本>-docs.zip` 解压到可执行文件同目录，或运行 `rssust docs download` 自动下载。发布产物同时附带 `SHA256SUMS.txt` 可用于校验。

> 提示：下载文档时请使用与当前二进制相同版本的程序（`rssust --version` 查看），这样会下载匹配版本的文档。
### 从源码构建：
Linux用户：
```sh
git clone https://github.com/huiinyg-rusting/Rssust
cd Rssust
./build.sh
```
`build.sh` 会依次执行：`cargo build --release` → 把二进制拷到 `env/` → `./env/rssust cookie firefox`（按 config.toml 的 origins 导出 cookies）→ `./env/rssust docs` → 启动服务器。
开发调试用 `./build_dev.sh`（fmt + debug 编译 + 拷贝 + 启动，不导出 cookies）。
想用 rhai 脚本写路由（不写 Rust），编译时额外加 `--features scripts`：
```sh
cargo build --release --features scripts
```
脚本放进 exe 同目录的 `scripts/`，文件名即路由名，写法见[脚本路由说明](env/docs_md/official/script_route_cn.md)。

然后没有版本更新的时候，你可以输入如下命令来更新html文档以及从浏览器抓取cookies（导出范围由 `config.toml` 的 `[cookie] origins` 决定，默认只有 bilibili；详见[cookie 配置指南](env/docs_md/official/cookie.md)）：
```sh
cd Rssust
./env/rssust cookie firefox
./env/rssust docs
./env/rssust
```

常用诊断/维护命令：
```sh
./env/rssust check /github_trending?since=daily   # 本地执行路由，输出耗时/条目数/错误
./env/rssust clear_cache                           # 清空内存中的上游响应缓存
./env/rssust reload_config                         # 重载 config.toml 的安全项
```
`reload_config` 仅即时生效：`routes.disabled`、`routes.rate_limit`、`server.timeout`、`server.status_route`、`cookie.origins`；`port/unix_socket/max_concurrent` 需重启。Unix 下也可用 `SIGHUP` 重载配置、`SIGUSR1` 清空缓存。
来启动
Windows用户：CMD（未经验证）
```shell
git clone https://github.com/huiinyg-rusting/Rssust
cd Rssust
cargo build --release --features scripts
robocopy .\target\release .\env rssust.exe /IF
.\env\rssust.exe cookie firefox
.\env\rssust.exe docs
.\env\rssust.exe
```
## 主页

<div align=center>  <img src="/Readme Image Hosting/2026-07-10_16-19_1.png" width=45%></div>

## 文档页面

<div align=center>  <img src="/Readme Image Hosting/2026-07-10_16-20.png" width=45%></div>

## 使用示例（后面两张是使用Mr RSS客户端，在此鸣谢）

<div align=center>  <img src="/Readme Image Hosting/2026-07-10_16-21.png" width=45%></div>
<div align=center>  <img src="/Readme Image Hosting/2026-07-10_16-24 (1).png" width=45%></div>

## THE END
