# `mail-agent-llm` provider interface

Status: ready for workspace enrollment. No Rig type appears anywhere in this
crate; the engine sees only `agent_api::ChatModel`.

## Direct OpenAI-compatible client

```rust
use agent_api::{ChatModel, ChatRequest};
use mail_agent_llm::{OpenAiCompatConfig, OpenAiCompatModel};

// OpenRouter
let config = OpenAiCompatConfig::openrouter(api_key, "openai/gpt-5");
// Ollama / LM Studio / vLLM / any compatible server
let config = OpenAiCompatConfig::new("http://127.0.0.1:11434/v1", "qwen3")
    .header("x-custom", "value");

let model = OpenAiCompatModel::new(config)?;
let stream = model.stream(ChatRequest::new(messages), cancel).await?;
```

Presets: `openrouter`, `ollama`, `lm_studio`, plus `new(base_url, model)`.
A custom `reqwest::Client` can be injected with
`OpenAiCompatModel::with_client(config, client)`; this is the slot for the
shared `crates/net` client (proxy, OS trust store, timeouts).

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
cancellation.
