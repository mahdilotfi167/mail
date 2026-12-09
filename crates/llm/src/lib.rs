//! Provider implementations behind [`agent_api::ChatModel`].
//!
//! The direct OpenAI-compatible implementation is the D3 path: it speaks
//! OpenRouter, Ollama, LM Studio, vLLM and OpenAI Chat Completions through a
//! base URL. Rig stays behind this same trait when the environment can build
//! it; no provider type escapes this crate.

pub mod config;
pub mod openai_compat;

pub use config::OpenAiCompatConfig;
pub use openai_compat::OpenAiCompatModel;
