//! Veyro core: profile model, share-link parsing, config synthesis, and runtime orchestration.

pub mod config;
pub mod model;
pub mod parser;
pub mod service;
pub mod store;
pub mod system;
pub mod window_policy;

pub use service::VeyroService;
