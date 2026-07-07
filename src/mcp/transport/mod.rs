//! Transport layer for MCP server

pub mod http;
pub mod stdio;

pub use http::{HttpConfig, create_http_server};
