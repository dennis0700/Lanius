> [English](../gui.md) | 简体中文

# 桌面应用（`lanius-gui`）

`lanius-desktop` 是基于 Slint 的桌面封装，它在**进程内**运行 `lanius-core` 网关（而不是作为单独的子进程），并提供用于配置、实时日志、模型列表和用量查看的 UI。它本身不包含任何协议逻辑，所有请求/响应相关的处理都在 `lanius-core` 中；这个 crate 只负责展示和控制该引擎。

## 模块一览

```
main.rs          entry point: window/runtime bootstrap, tray event pump,
                 Slint callback wiring (delegates to controller.rs)
controller.rs    Controller — the hub tying everything below together
server.rs        ServerManager — embedded gateway lifecycle (start/stop),
                 AppConfig -> lanius_core::Config translation
config.rs        AppConfig — persisted GUI settings (superset of what
                 lanius_core::Config needs, e.g. auth method selection)
api.rs           HTTP client for the *running* gateway's own API
                 (usage, models, health) — talks to itself over loopback
process.rs       port-conflict detection/resolution before (re)starting
i18n.rs / tr_generated.rs   translated strings (Slint Tr global + tray)
log_capture.rs   tracing Layer that feeds the GUI's log view
logs.rs          log line post-processing (ANSI stripping, timestamp split)
tray.rs          native tray icon/menu
examples.rs      generated code-snippet examples shown in the UI
autostart.rs     OS-level "launch at login" registration
updater.rs       自我更新：检查 GitHub 发布版本、验签下载、
                 替换 macOS .app 包并重启（按平台 cfg 区分）
macos.rs         macOS-specific Dock visibility toggling (cfg-gated)
ui/              Slint UI definitions (.slint files)
```

## `Controller`：中枢

`Controller`（位于 `controller.rs`）是将 UI 状态、嵌入式网关、i18n、托盘以及后台维护任务连接在一起的唯一对象。`main.rs` 只创建一个实例，并用 `Arc` 包装，因为它会在每个 Slint 回调和每个派生的后台任务之间共享。`Controller` 上的每个公共异步方法都设计为从 Slint 回调中作为独立的 Tokio 任务派生；它们都不假定自己运行在特定线程上，但所有 UI 修改都会通过 `Controller::with_ui`（调用 Slint 的 `upgrade_in_event_loop`）转交到 Slint UI 线程上执行。

从 `Controller` 的角度来看：
- **`server.rs` 的 `ServerManager`** 负责嵌入式网关的生命周期，由 `self.server: Mutex<ServerManager>` 持有。
- **`config.rs`** 是该 controller 读写的持久化设置。
- **`api.rs`** 是网关启动后，controller 与*正在运行*的网关自身 HTTP API（用量、模型、健康检查）通信的方式。也就是说，GUI 同时也是其嵌入式网关的客户端。
- **`process.rs`** 在（重新）启动前检测并解决端口冲突。
- **`tray.rs`** 是间接驱动的：`Controller` 从不直接操作 `Tray` 句柄（它不在这个线程上）；而是把更新暂存到 `self.tray: Arc<StdMutex<TrayShared>>` 中，由 `main.rs` 的托盘定时器回调取出并应用。`TrayShared` 的字段都是一次性请求（应用时使用 `Option::take`/`mem::take`），因此 `Controller` 无需持有真正的托盘句柄即可与托盘线程通信。
- **`ui_state.rs`** 负责在 `Controller` 的领域类型（`AppConfig`、`UsageSummary`、处理后的日志行）与 Slint 生成的结构体类型之间进行转换。

## `ServerManager`：嵌入式网关生命周期

`ServerManager`（位于 `server.rs`）封装了 `lanius_core::server::spawn`/`GatewayHandle`（参见 `crates/lanius-core/src/server.rs`），用于启动/停止网关，并跟踪展示给 UI 的 `ServerStatus`（`"stopped"`/`"starting"`/`"running"`/`"error"`，以及绑定的端口和可能的错误信息）。

`build_gateway_config` 是转换层，负责把 GUI 自身的 `AppConfig`（它还额外建模了诸如“选择了哪种认证方式”这类 `lanius_core::Config` 无需直接了解的内容）转换为核心网关能够理解的实际 `lanius_core::Config`。只会复制所选认证方式对应的凭证字段：Kiro CLI 数据库、凭证文件、刷新令牌或 Kiro API Key（`ksk_...`，映射到 `kiro_api_key`，参见 [auth.md](auth.md)）。API Key 输入框只接受一个 Key：桌面版绑定单个账号，填写逗号分隔的多个 Key 会在保存和启动时被拒绝（多 Key 负载均衡仅用于 CLI / 服务端部署）。

这里产生的状态/日志消息与 `log_capture.rs` 基于 `tracing` 的捕获共用同一个 `LogBuffer`，因此网关生命周期事件（已启动、已停止、端口冲突等）会与运行中网关产生的普通 `tracing::info!`/`warn!`/`error!` 日志行一起显示在 GUI 的日志视图中。

## 自我更新

`updater.rs` 封装了 `lanius_core::update`（与 `lanius-cli` 共用的发布版本查询与验签下载逻辑，见 `crates/lanius-core/src/update.rs`），并在其上实现桌面端特有的安装步骤。`controller.rs` 中的 `Controller::check_for_updates`/`install_update` 是唯二的调用入口：

- `Controller::bootstrap` 启动的后台任务会在 `AppConfig::auto_check_updates` 开启时，每 24 小时（首次有一段启动延迟）检查一次 GitHub；设置页的“立即检查”按钮也会调用同一个 `check_for_updates` 方法。
- 发现新版本后，侧边栏会显示一个可点击的提示徽标，设置页的“更新”卡片会出现“更新并重启”按钮。不会自动安装——必须由用户点击其中之一。
- `install_update` 会下载并用 `minisign` 验证发布包的签名，把当前的 `Lanius.app` 替换为新版本（会先备份旧版本，如果替换失败会自动回滚），然后关闭嵌入式网关并重新启动进入新版本。
- 目前只有 macOS 提供桌面版构建，所以 `updater.rs` 中真正的包替换逻辑都在 `#[cfg(target_os = "macos")]` 之后；在其他平台上，或者当前运行的 app 不是正常安装的包时（例如仍处于 macOS 的应用程序转移隔离路径中，或其所在目录不可写），`install_update` 会回退为在浏览器中打开发布页面。

发布包会在 CI 中用 `minisign` 签名（见 `.github/workflows/macos-build.yml` 的 “Sign update archive” 步骤），使用的是 `crates/lanius-core/src/update.rs` 中 `RELEASE_PUBLIC_KEY` 对应私钥（该公钥也同步保存在 `deploy/lanius-release.pub`，供需要手动验证发布包的人使用）。私钥只保存在 `MINISIGN_SECRET_KEY` 这个 GitHub Actions secret 中；生成和配置方法见该 workflow 文件。

## UI（Slint）

`main.rs` 调用 `slint::include_modules!()`，引入由 `ui/*.slint` 编译而来的 Slint UI 定义（`MainWindow`、`ConfigForm`、`Tr` 以及整个 crate 中引用的其他生成类型）。这要求 Slint 构建脚本（`build.rs`）成功运行，而这又要求构建时存在平台的 GUI 工具包依赖。实际的构建要求请参见根目录的 [README.md](../../README.zh-CN.md#构建)。

`ui/views/` 中每个主要 UI 区域（设置、模型、侧边栏、通用控件）各有一个 `.slint` 文件；`ui/generated/tr.slint` 是生成的翻译表，与 `tr_generated.rs` 配合使用。

模型页的每一行都有一个启用开关。关闭某个模型会把它的 id 加入 `AppConfig::excluded_models`（保存在 `config.json` 中），`build_gateway_config` 再把它作为 `Config::excluded_models` 传给网关。`Controller::set_model_enabled` 同时通过 `GatewayHandle::model_filter` 把改动应用到正在运行的网关，因此不需要重启。模型页请求的是 `/v1/models?include_excluded=true`，所以被排除的模型仍然显示，可以重新打开。在 `excluded_models` 中手写的 `*` 模式依然有效；开关只会添加和删除精确的 id。

## i18n

`i18n.rs`/`tr_generated.rs` 提供翻译后的字符串，同时推送到 Slint 的 `Tr` 全局对象（绑定到 UI 中）和托盘菜单标签。`crates/lanius-gui/i18n/{en,zh}.json` 是翻译源文件；`tr_generated.rs` 由它们生成（生成步骤见该 crate 的构建工具），且必须保持同步。任一语言中存在的每个键，至少都必须在 `en.json` 中存在，因为英文是缺失翻译时的回退语言。

## 测试

`ui_tests.rs`（位于 `#[cfg(test)]` 之后，在 `main.rs` 中注册）覆盖了该 crate 中不依赖 Slint 的逻辑：配置映射、日志处理、进程/端口检测，以及 `api.rs` 中对用量/模型 API 响应的解析。`crates/lanius-cli/tests/gui_api_contract.rs` 是一个跨 crate 的集成测试，断言 `lanius-gui` 的配置映射以及对网关 spawn/handle 的使用方式与 `lanius_core` 实际期望的保持兼容。它专门用于在无需构建完整 Slint UI 的情况下，捕获两个 crate 之间的偏差。
