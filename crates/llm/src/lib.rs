//! Provider implementations behind [`agent_api::ChatModel`].
//!
//! The direct OpenAI-compatible implementation is the D3 path: it speaks
//! OpenRouter, Ollama, LM Studio, vLLM and OpenAI Chat Completions through a
//! base URL. Rig stays behind this same trait when the environment can build
//! it; no provider type escapes this crate.
//!
//! Hardening rules for the adapter:
//!
//! - remote endpoints must use `https`; `http` is accepted only for loopback;
//! - local-only mode requires a loopback IP literal and disables proxies;
//! - redirects are never followed;
//! - errors carry a typed status and a fixed message, never a key, prompt or
//!   provider response body.

pub mod auth;
pub mod catalog;
pub mod codex;
pub mod config;
pub mod openai_compat;
pub mod redacting;

pub use catalog::{ConnectionReport, ModelSummary};
pub use config::OpenAiCompatConfig;
pub use openai_compat::OpenAiCompatModel;
pub use redacting::{RedactingModel, RedactionStats};

mod http;

#[cfg(test)]
mod mock_http;
