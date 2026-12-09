# `mail-agent-llm` provider interface

Status: ready for workspace enrollment. No Rig type appears anywhere in this
crate; the engine sees only `agent_api::ChatModel`.

## Direct OpenAI-compatible client

```rust
use agent_api::{ChatModel, ChatRequest};
use mail_agent_llm::{OpenAiCompatConfig, OpenAiCompatModel};

// OpenRouter (https is required for a remote endpoint)
let config = OpenAiCompatConfig::openrouter(api_key, "openai/gpt-5");
// Local on-device model: loopback IP literal, no proxy, local-only guard
let config = OpenAiCompatConfig::local("http://127.0.0.1:11434/v1", "qwen3");
// Ollama / LM Studio presets are local-only too
let config = OpenAiCompatConfig::ollama("qwen3");
// Non-local OpenAI-compatible server (remote http is rejected)
let config = OpenAiCompatConfig::new("https://gateway.example/v1", "model")
    .header("x-custom", "value");

let model = OpenAiCompatModel::new(config)?;
let stream = model.stream(ChatRequest::new(messages), cancel).await?;
```

Presets: `openrouter`, `ollama`, `lm_studio`, `local`, plus
`new(base_url, model)`. `OpenAiCompatConfig::validate()` is the preflight for
onboarding; it does not open a connection.

A custom `reqwest::Client` can be injected with
`OpenAiCompatModel::with_client(config, client)` for a non-local provider; this
is the slot for the shared `crates/net` client (proxy, OS trust store,
timeouts). The injected client must not follow redirects, and the caller owns
proxy policy. Local-only configs are rejected by `with_client` because the
adapter cannot prove that an injected client bypasses proxies; use
`OpenAiCompatModel::new`, which forbids redirects and applies `no_proxy()`.

## Safety rules

- `http` is allowed only for loopback. Remote providers must use `https`.
- Local-only mode (`local`, `ollama`, `lm_studio`, or `.local_only()`)
  requires a literal loopback IP (`127.0.0.0/8`, `::1`; `localhost` is not
  accepted), rejects query parameters, and builds the client with
  `no_proxy()`. `with_client` rejects local-only configs because it cannot
  prove that an injected client bypasses proxies.
- URL credentials and fragments are rejected. Model ids and endpoints are
  validated before any request.
- Redirect responses (3xx) are surfaced as typed errors, never followed.
- `connect_timeout` (default 10s) and `read_timeout` (default 300s, reset per
  read) bound transports; cancellation is honored while waiting for response
  headers and throughout the stream.
- Error messages are fixed and typed; they never include the API key, the
  prompt, or the provider response body. SSE parse errors and provider error
  objects are reduced to safe messages. `Debug` on the config and model
  redacts the key, header values and URL query.

## Mapping

- `ChatRequest.system` becomes a `system` message.
- `ChatMessage` roles map to `system`/`user`/`assistant`/`tool`; assistant
  tool calls become `tool_calls`, tool results become one `tool` message per
  result with the original call id.
- `ToolSpec` becomes a `function` tool with the JSON Schema unchanged.
- `ToolChoice::{Auto,None,Required}` maps to `auto`/`none`/`required`.
- Streaming `delta.content`, `delta.reasoning_content`/`reasoning`,
  `delta.tool_calls[].function.arguments` map to `TextDelta`,
  `ReasoningDelta`, `ToolCallArgs`; the final call is emitted from
  `[DONE]`/finish with parsed JSON. Usage and OpenRouter cost map to `Usage`.
- HTTP 401/403, 429, 5xx, timeouts and malformed SSE map to typed
  `LlmError`; cancellation yields `LlmErrorKind::Cancelled`.

## Rig

Rig 0.47.2 was evaluated and the adapter seam is `ChatModel`. It was not
compiled into this delivery: the environment has no OpenSSL development files
for `rig-reqwest`'s `native-tls`, and building its `rustls` path
(`aws-lc-sys`) exhausted the container disk. The mapping is mechanical:
`ChatRequest` → `CompletionRequest`, `ToolSpec` → `ToolDefinition`,
`ModelEvent` ← Rig `StreamEvent` + final `CompletionResponse.usage`. Keep that
code inside `crates/llm` and behind a non-default feature when the build
environment can support it.

## Tests

`crates/llm/tests/openai_compat.rs` starts a loopback SSE server and covers
text, reasoning, parallel tool-call fragments, final parsed calls, usage,
OpenRouter cost, request headers, typed authentication errors, and
cancellation. It also covers URL validation (scheme, credentials, remote
`http`, local-only loopback literals), redirect refusal, and that a provider
error body never reaches `LlmError`. No test contacts a real provider.
