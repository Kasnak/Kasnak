//! # kasnak-ai
//!
//! AI layer (owned by the **AI team**), desktop only (PLAN.md §11):
//! - provider abstraction: OpenAI-compatible (OpenAI, Ollama, LM Studio, llama.cpp, vLLM,
//!   OpenRouter), Anthropic and Google Gemini;
//! - API keys in the OS keychain;
//! - the assistant: chat with tool calling that edits the design through `kasnak-engine`
//!   commands (one undo step per assistant turn);
//! - vision suggestions for auto-digitized regions.
