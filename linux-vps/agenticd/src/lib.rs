//! AgenticOS Linux engine (`agenticd`).
//!
//! A root-level daemon, run by systemd, that takes a task, lets a model work on a
//! repository through a few plain tools, and records every step in order.
//!
//! Design rules:
//! - Zero system prompt: the daemon never adds hidden instructions. A system
//!   prompt is sent only when a provider or a task sets one explicitly.
//! - Provider agnostic: any OpenAI-compatible or Anthropic-compatible endpoint,
//!   including custom ones, is added from the web panel or `agenticctl`.
//! - Keys stay inside AgenticOS: they live in the state directory (mode 0600)
//!   and are never returned by the API.

pub mod agent;
pub mod auth;
pub mod coding;
pub mod events;
pub mod github;
pub mod proctrace;
pub mod providers;
pub mod store;
pub mod sysstate;
pub mod tools;
pub mod web;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
