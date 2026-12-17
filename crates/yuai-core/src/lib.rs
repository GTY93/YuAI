//! YuAI 核心库：不依赖界面框架，可独立测试。

pub mod credentials;
pub mod db;
pub mod endpoint;
pub mod error;
pub mod gateway;
pub mod models;
pub mod openai;
pub mod proxy;
pub mod redact;
pub mod sse;
pub mod usage;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
