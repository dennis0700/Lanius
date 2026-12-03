> [English](../configuration.md) | 简体中文

# 配置

Lanius 完全通过环境变量进行配置（如果工作目录中存在 `.env` 文件，也会通过 `dotenvy` 自动加载）。`Config::from_env()` 在启动时读取一次环境变量，对于未设置或无法解析的项，回退到 `Config::default()`（无法解析的值会记录一条警告，而不会直接失败）。随后，`Config::validate()` 会在服务器开始处理流量之前运行一次，如果配置不安全或无效则拒绝启动。

`crates/lanius-core/src/config.rs` 是所有默认值的唯一事实来源；下表与其保持一致。

## 服务器

| 变量 | 默认值 | 用途 |
|---|---|---|
| `SERVER_HOST` | `127.0.0.1` | 网关 HTTP 服务器的绑定地址。默认只监听本机回环地址；设为 `0.0.0.0` 可监听所有网卡（容器镜像已这样设置）。 |
| `SERVER_PORT` | `18000` | 绑定端口。 |
| `PROXY_API_KEY` | *（无，必须设置）* | 客户端访问 Lanius 时必须提供的密钥（`Authorization: Bearer` 或 `x-api-key`）。未设置、为空，或使用文档/示例中公开过的值时拒绝启动。可用 `openssl rand -hex 32` 生成。 |
| `MAX_CONCURRENT_REQUESTS` | `128` | 同时处理的已认证 API 请求上限。超出的请求返回 `503` 和 `Retry-After: 1`。流式响应在流结束前一直占用名额。 |
| `MAX_REQUEST_BODY_BYTES` | `52428800`（50 MiB） | 允许的最大请求体，超出返回 `413`。 |

密钥在读取请求体之前就根据请求头校验，未认证的请求不会被读取或解析请求体。只有 `GET /` 和 `GET /health` 是公开的。请求头须在 30 秒内收完，请求体两段数据之间最多停顿 30 秒，整个请求体须在 300 秒内收完（固定值）。

## Kiro / AWS 连接

| 变量 | 默认值 | 用途 |
|---|---|---|
| `KIRO_REGION` | `us-east-1` | 用于构建 Kiro/OIDC 端点 URL 模板的 AWS 区域。为空时校验失败。 |
| `VPN_PROXY_URL` | 未设置 | 可选的 HTTP/HTTPS/SOCKS5 代理，用于所有上游 Kiro 请求。必须以 `http://`、`https://`、`socks5://` 或 `socks5h://` 开头。 |

## 凭据

| 变量 | 默认值 | 用途 |
|---|---|---|
| `KIRO_API_KEY` | 未设置 | 用于 headless/CI 的 Kiro API Key（`ksk_...`），多个 Key 用逗号分隔。按 `x-session-id`、OpenAI `user`、Anthropic `metadata.user_id` 或首条消息哈希后分配并保持会话粘性；上游认证、网络、限流、5xx 或首段流建立失败时尝试其他 Key。配置多个 Key 时，启动时及之后每 5 分钟检查一次各 Key 的 credit 用量：credit 已用完且未开启 overage、或 overage 也已达到 Kiro 返回的 `overageCap`（或上游返回 `MONTHLY_REQUEST_COUNT`）的 Key 会从负载均衡中摘除，恢复额度后自动加回；若所有 Key 都已耗尽，请求仍发往会话原本的 Key。Key 会覆盖其他凭据来源，不会被刷新或持久化；所有 Key 必须属于同一个 `KIRO_REGION`。 |
| `REFRESH_TOKEN` | 未设置 | 用于向 Kiro 认证的 refresh token（作为 `Credentials` 的初始值；可能被文件/SQLite 来源覆盖）。 |
| `PROFILE_ARN` | 未设置 | 与该 refresh token 关联的可选 AWS IAM profile ARN。 |
| `KIRO_CREDS_FILE` | 未设置 | Kiro 桌面版 JSON 凭据文件的路径（会展开 `~`）。 |
| `KIRO_CLI_DB_FILE` | 未设置 | Kiro CLI 的 SQLite 数据库路径，这是另一种凭据来源，两者同时设置时优先于 `KIRO_CREDS_FILE`。 |
| `SQLITE_READONLY` | `false` | 为 `true` 时，刷新后的凭据永远不会写回 SQLite 数据库。 |

这些来源如何合并及确定优先级，参见 [auth.md](auth.md)。

## 请求处理

| 变量 | 默认值 | 用途 |
|---|---|---|
| `TOOL_DESCRIPTION_MAX_LENGTH` | `10000` | 工具描述的最大长度，超过后会改为移入系统提示词（参见 [conversion.md](conversion.md)）。 |
| `TRUNCATION_RECOVERY` | `true` | 工具/内容输出被截断时是否触发恢复提示流程（参见 [truncation.md](truncation.md)）。 |
| `KIRO_MAX_PAYLOAD_BYTES` | `600000` | 发送到上游的请求 payload 最大大小，单位为字节（按 Kiro 自身的计算方式）。 |
| `AUTO_TRIM_PAYLOAD` | `false` | 为 `true` 时，超大的 payload 会被自动裁剪（丢弃最早的历史记录），而不是被拒绝。 |
| `WEB_SEARCH_ENABLED` | `true` | 是否为 OpenAI 风格的请求提供一个由 Lanius 通过 Kiro 原生搜索执行的 `web_search` 工具。Anthropic 请求只要提供了服务端 `web_search_*` 工具就会使用它。 |

## 超时与重试

| 变量 | 默认值 | 用途 |
|---|---|---|
| `FIRST_TOKEN_TIMEOUT` | `15`（秒，浮点数） | 等待流式响应第一个字节的最长时间，超时即失败。 |
| `STREAMING_READ_TIMEOUT` | `300`（秒，浮点数） | 后续分块之间的最长等待时间，超时则判定流中途停滞并失败。 |
| `FIRST_TOKEN_MAX_RETRIES` | `3` | 等待第一个流式 token 时的最大尝试次数。 |

非流式请求还额外使用固定的 300 秒总超时和 30 秒连接超时（无法通过环境变量配置；参见 `upstream::client::NON_STREAM_REQUEST_TIMEOUT`/`CONNECT_TIMEOUT`）。`MAX_RETRIES`（3）和 `BASE_RETRY_DELAY`（1 秒，指数退避）控制 403/429/5xx 的重试策略，目前同样无法通过环境变量配置。

## 日志与调试

| 变量 | 默认值 | 用途 |
|---|---|---|
| `LOG_LEVEL` | `INFO` | `tracing` 日志详细程度（自动转为大写）。如果设置了 `RUST_LOG`，则以其为准。 |
| `DEBUG_MODE` | `off` | `off` \| `errors` \| `all`：额外的内部调试日志/转储。不区分大小写；无法识别的值回退为 `off`。 |
| `DEBUG_DIR` | `debug_logs` | 启用 `DEBUG_MODE` 时调试转储的写入目录。 |

## 排除模型

| 变量 | 默认值 | 作用 |
|---|---|---|
| `EXCLUDED_MODELS` | 未设置 | 逗号分隔的模型名或 `*` 通配模式，用来关闭这些模型，例如 `EXCLUDED_MODELS="qwen3-*,glm-5,claude-opus-4.5"`。被排除的模型不会出现在 `GET /v1/models` 和 `lanius models` 中，在 `/v1/chat/completions`、`/v1/responses` 和 `/v1/messages` 上请求它们会得到 `400`。匹配不区分大小写，并且基于规范化后的名称，所以 `claude-sonnet-4-6`、`claude-sonnet-4.6` 和 `claude-sonnet-4-6-20260101` 视为同一个模型。别名本身的名称或其目标匹配时，该别名也会被排除。 |

示例：`EXCLUDED_MODELS="gpt-*,deepseek-3.2" lanius`。匹配规则参见 [model-catalog.md](model-catalog.md#排除模型)。

## 模型别名与隐藏

`model_aliases` 和 `hidden_from_list` 目前不是环境变量，它们分别由 `config::default_model_aliases()`（`auto-kiro` -> `auto`）和 `config::default_hidden_from_list()`（`["auto"]`）填充。它们的用法参见 [model-catalog.md](model-catalog.md)。

## 校验规则

在以下情况下，`Config::validate()` 会使启动失败（返回 `GatewayError::Config`）：

- `PROXY_API_KEY` 未设置、为空或仅含空白字符，或是公开的示例值（如 `change-me-to-a-long-random-value`）。
- `KIRO_REGION` 为空或仅含空白字符。
- `SERVER_PORT` 为 `0`。
- `MAX_CONCURRENT_REQUESTS` 或 `MAX_REQUEST_BODY_BYTES` 为 `0`。

`server::serve` 和 `server::spawn` 自身也会执行同样的校验（`spawn` 允许端口 `0` 以绑定临时端口），嵌入方即使不调用 `validate()` 也无法启动不安全的网关。
- 设置了 `VPN_PROXY_URL`，但它不以四种可接受的协议之一开头。

## URL 模板

每个 Kiro/AWS 端点 URL 都由 `config.rs` 中带 `{region}` 模板的常量构建：

| 常量 | 模板 | 用途 |
|---|---|---|
| `KIRO_REFRESH_URL_TEMPLATE` | `https://prod.{region}.auth.desktop.kiro.dev/refreshToken` | Kiro 桌面版 token 刷新 |
| `AWS_SSO_OIDC_URL_TEMPLATE` | `https://oidc.{region}.amazonaws.com/token` | AWS SSO OIDC token 刷新 |
| `KIRO_API_HOST_TEMPLATE` | `https://runtime.{region}.kiro.dev` | 聊天和 `InvokeMCP`（web 搜索） |
| `KIRO_MANAGEMENT_HOST_TEMPLATE` | `https://management.{region}.kiro.dev` | profile、模型列表、用量限制、`GetProfile` |

它们通过 `Config::refresh_url()`、`Config::oidc_url()`、`Config::api_host()`、`Config::management_host()` 和 `Config::generate_assistant_response_url()` 对外提供。每个操作用哪个主机，参见 [compatibility.md](compatibility.md#kiro-主机)。
