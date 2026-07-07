//! Model Context Protocol (MCP) server implementation for Trellis
//!
//! This module provides an MCP server with dual transport support (STDIO and HTTP)
//! that enables AI assistants to interact with Trello through a vector-first architecture.
//!
//! ## Architecture
//!
//! The server follows a write-then-index pattern:
//! 1. AI writes to Trello (create/update cards)
//! 2. Cards are auto-indexed in vector database
//! 3. AI reads via semantic search (vector database only)
//!
//! ## Modules
//!
//! - `server`: MCP server implementation and handler
//! - `transport`: Transport layer (STDIO, HTTP)
//! - `tools`: MCP tool implementations (write, search, index, discovery)
//! - `types`: MCP-specific types and schemas
//! - `logging`: File-based logging for debugging

pub mod logging;
pub mod server;
pub mod tools;
pub mod transport;
pub mod types;

pub use logging::{McpLogger, error_chain, format_error_chain, log_tool_call, redact_sensitive};
pub use server::TrelloMcpServer;
pub use types::TransportType;
