//! Documentation-specific MCP tools
//!
//! This module provides tools for indexing and searching documentation through the MCP server:
//! - `index`: Index documentation files from configured sources
//! - `search`: Semantic search through indexed documentation
//! - `status`: Check indexing status and collection info

use rmcp::ErrorData as McpError;

pub mod index;
pub mod search;
pub mod status;

/// Helper function to create an internal error with consistent formatting
pub fn internal_error(message: impl Into<String>) -> McpError {
    McpError::internal_error(
        "internal_error",
        Some(serde_json::json!({
            "message": message.into()
        })),
    )
}

/// Helper function to create an invalid params error with consistent formatting
pub fn invalid_params(message: impl Into<String>) -> McpError {
    McpError::invalid_params(
        "invalid_params",
        Some(serde_json::json!({
            "message": message.into()
        })),
    )
}

/// Helper function to create a resource not found error with consistent formatting
pub fn resource_not_found(message: impl Into<String>) -> McpError {
    McpError::resource_not_found(
        "resource_not_found",
        Some(serde_json::json!({
            "message": message.into()
        })),
    )
}
