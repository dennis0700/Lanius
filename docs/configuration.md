# Configuration

Lanius is configured entirely through environment variables (a `.env` file
in the working directory is also loaded automatically via `dotenvy`, if
present). `Config::from_env()` reads them once at startup, falling back to
`Config::default()` for anything unset or unparseable (a warning is logged
for unparseable values, not a hard failure). `Config::validate()` then runs
once before the server starts serving traffic and refuses to start on an
insecure/invalid configuration.

`crates/lanius-core/src/config.rs` is the single source of truth for every
default; this table mirrors it.

## Server

| Variable | Default | Purpose |
|---|---|---|
| `SERVER_HOST` | `127.0.0.1` | Bind address for the gateway's HTTP server. Loopback-only by default; set `0.0.0.0` to listen on all interfaces (the container image does). |
| `SERVER_PORT` | `18000` | Bind port. |
| `PROXY_API_KEY` | *(none — required)* | Bearer key clients must present to Lanius (`Authorization: Bearer` or `x-api-key`). Startup fails if it is unset, empty, or a value published in the docs/examples. Generate one with `openssl rand -hex 32`. |
| `MAX_CONCURRENT_REQUESTS` | `128` | Maximum number of authenticated API requests served at once. Further requests get `503` with `Retry-After: 1`. A streaming response holds its slot until the stream ends. |
| `MAX_REQUEST_BODY_BYTES` | `52428800` (50 MiB) | Largest accepted request body; larger requests get `413`. |

The API key is checked from the request headers before the body is read,
so unauthenticated requests are rejected without reading or parsing their
body. Only `GET /` and `GET /health` are public. Request headers must arrive
within 30 seconds, the body may pause for at most 30 seconds between chunks,
and the whole body must arrive within 300 seconds (fixed values).

## Kiro / AWS connection

| Variable | Default | Purpose |
|---|---|---|
| `KIRO_REGION` | `us-east-1` | AWS region used to build Kiro/OIDC endpoint URL templates. Validation fails if empty. |
| `VPN_PROXY_URL` | unset | Optional HTTP/HTTPS/SOCKS5 proxy for all upstream Kiro requests. Must start with `http://`, `https://`, `socks5://`, or `socks5h://`. |

## Credentials

| Variable | Default | Purpose |
|---|---|---|
| `KIRO_API_KEY` | unset | Kiro API key (`ksk_...`) for headless/CI use; separate multiple keys with commas. Keys are selected by hashed session affinity, with failover on upstream authentication, network, rate-limit, server, or first-stream setup failures. With several keys, every key's credit usage is checked at startup and every 5 minutes: a key whose credits are used up while overage is disabled, or whose overage has also reached the `overageCap` Kiro reports (or that gets Kiro's `MONTHLY_REQUEST_COUNT` error) is removed from load balancing until it has credits again; if every key is exhausted, requests still go to the session's own key. API keys override every other credential source and are never refreshed or persisted; Lanius adds the `TokenType: API_KEY` header and skips profile ARN lookup (see [auth.md](auth.md#api-key-headless-mode)). All keys must match `KIRO_REGION`. |
| `REFRESH_TOKEN` | unset | Refresh token used to authenticate with Kiro (seeds `Credentials`; may be overridden by a file/SQLite source). |
| `PROFILE_ARN` | unset | Optional AWS IAM profile ARN associated with the refresh token. |
| `KIRO_CREDS_FILE` | unset | Path to a Kiro desktop JSON credentials file (`~` expanded). |
| `KIRO_CLI_DB_FILE` | unset | Path to the Kiro CLI's SQLite database, an alternate credential source that takes priority over `KIRO_CREDS_FILE` when both are set. |
| `SQLITE_READONLY` | `false` | When `true`, refreshed credentials are never written back to the SQLite database. |

See [auth.md](auth.md) for how these sources are merged and prioritized.

## Request handling

| Variable | Default | Purpose |
|---|---|---|
| `TOOL_DESCRIPTION_MAX_LENGTH` | `10000` | Max length of a tool description before it's moved into the system prompt instead (see [conversion.md](conversion.md)). |
| `TRUNCATION_RECOVERY` | `true` | Whether truncated tool/content output triggers the recovery-prompt flow (see [truncation.md](truncation.md)). |
| `KIRO_MAX_PAYLOAD_BYTES` | `600000` | Maximum request payload size, in bytes (Kiro's own counting method), sent upstream. |
| `AUTO_TRIM_PAYLOAD` | `false` | When `true`, oversized payloads are automatically trimmed (dropping oldest history) rather than rejected. |
| `WEB_SEARCH_ENABLED` | `true` | Whether OpenAI-style requests get a `web_search` tool that Lanius executes through Kiro's native search. Anthropic requests use it whenever they offer the server `web_search_*` tool. |

## Timeouts and retries

| Variable | Default | Purpose |
|---|---|---|
| `FIRST_TOKEN_TIMEOUT` | `15` (seconds, float) | How long to wait for the first byte of a streaming response before failing. |
| `STREAMING_READ_TIMEOUT` | `300` (seconds, float) | How long to wait between subsequent chunks before failing a stall mid-stream. |
| `FIRST_TOKEN_MAX_RETRIES` | `3` | Max attempts made while waiting for the first streamed token. |

Non-streaming requests additionally use a fixed 300s total timeout and a
30s connect timeout (not configurable via environment variable; see
`upstream::client::NON_STREAM_REQUEST_TIMEOUT`/`CONNECT_TIMEOUT`).
`MAX_RETRIES` (3) and `BASE_RETRY_DELAY` (1s, exponential) govern the
403/429/5xx retry policy — also not currently environment-configurable.

## Logging and debugging

| Variable | Default | Purpose |
|---|---|---|
| `LOG_LEVEL` | `INFO` | `tracing` verbosity (upper-cased automatically). Honors `RUST_LOG` if set, taking priority. |
| `DEBUG_MODE` | `off` | `off` \| `errors` \| `all` — extra internal debug logging/dumping. Case-insensitive; unrecognized values fall back to `off`. |
| `DEBUG_DIR` | `debug_logs` | Directory debug dumps are written to when `DEBUG_MODE` is enabled. |

## Excluding models

| Variable | Default | Purpose |
|---|---|---|
| `EXCLUDED_MODELS` | unset | Comma-separated model names or `*` patterns to turn off, e.g. `EXCLUDED_MODELS="qwen3-*,glm-5,claude-opus-4.5"`. Excluded models are left out of `GET /v1/models` and `lanius models`, and requests for them on `/v1/chat/completions`, `/v1/responses` and `/v1/messages` get `400`. Matching is case-insensitive and runs on the normalized name, so `claude-sonnet-4-6`, `claude-sonnet-4.6` and `claude-sonnet-4-6-20260101` are the same model. An alias is excluded when its own name or its target matches. |

Example: `EXCLUDED_MODELS="gpt-*,deepseek-3.2" lanius`. See
[model-catalog.md](model-catalog.md#excluded-models) for the matching rules.

## Model aliases and hiding

`model_aliases` and `hidden_from_list` are not currently environment
variables — they're populated from `config::default_model_aliases()`
(`auto-kiro` -> `auto`) and `config::default_hidden_from_list()` (`["auto"]`)
respectively. See [model-catalog.md](model-catalog.md) for how they're
used.

## Validation rules

`Config::validate()` fails startup (returns `GatewayError::Config`) if:

- `PROXY_API_KEY` is unset, empty or whitespace-only, or one of the
  published example values (such as `change-me-to-a-long-random-value`).
- `KIRO_REGION` is empty or whitespace-only.
- `SERVER_PORT` is `0`.
- `MAX_CONCURRENT_REQUESTS` or `MAX_REQUEST_BODY_BYTES` is `0`.
- `VPN_PROXY_URL` is set but doesn't start with one of the four accepted
  schemes.

`server::serve` and `server::spawn` run the same checks themselves (`spawn`
accepts port `0` for an ephemeral port), so embedding applications cannot
start an insecure gateway by skipping `validate()`.

## URL templates

Every Kiro/AWS endpoint URL is built from a `{region}`-templated constant
in `config.rs`:

| Constant | Template | Used for |
|---|---|---|
| `KIRO_REFRESH_URL_TEMPLATE` | `https://prod.{region}.auth.desktop.kiro.dev/refreshToken` | Kiro desktop token refresh |
| `AWS_SSO_OIDC_URL_TEMPLATE` | `https://oidc.{region}.amazonaws.com/token` | AWS SSO OIDC token refresh |
| `KIRO_API_HOST_TEMPLATE` | `https://runtime.{region}.kiro.dev` | Chat and `InvokeMCP` (web search) |
| `KIRO_MANAGEMENT_HOST_TEMPLATE` | `https://management.{region}.kiro.dev` | Profiles, model listing, usage limits, `GetProfile` |

These are exposed as `Config::refresh_url()`, `Config::oidc_url()`,
`Config::api_host()`, `Config::management_host()` and
`Config::generate_assistant_response_url()`. See
[compatibility.md](compatibility.md#kiro-hosts) for which operation uses
which host.
