//! Trello-specific MCP tools
//!
//! This module provides tools for interacting with Trello through the MCP server:
//! - `write`: Create and update Trello cards with auto-indexing
//! - `search`: Semantic search through indexed cards
//! - `index`: Project indexing and management
//! - `discovery`: Browse Trello structure (workspaces, boards, lists)
//! - `analysis`: Validate frontmatter and analyze card data

use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, Content};
use serde::Serialize;

pub mod analysis;
pub mod discovery;
pub mod index;
pub mod indexing;
pub mod search;
pub mod write;

/// Card status derived from Trello list names
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CardStatus {
    Completed,
    InProgress,
    Planned,
}

impl CardStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            CardStatus::Completed => "completed",
            CardStatus::InProgress => "in-progress",
            CardStatus::Planned => "planned",
        }
    }
}

/// Derive status from list name using common Trello workflow patterns
pub fn derive_status_from_list(list_name: &str) -> CardStatus {
    let name_lower = list_name.to_lowercase();

    // Check for completed patterns
    if name_lower.contains("done")
        || name_lower.contains("complete")
        || name_lower.contains("finished")
        || name_lower.contains("shipped")
        || name_lower.contains("released")
    {
        return CardStatus::Completed;
    }

    // Check for in-progress patterns
    if name_lower.contains("progress")
        || name_lower.contains("doing")
        || name_lower.contains("working")
        || name_lower.contains("active")
        || name_lower.contains("review")
        || name_lower.contains("testing")
    {
        return CardStatus::InProgress;
    }

    // Default to planned
    CardStatus::Planned
}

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

/// Build an *operational* failure as an error tool result rather than a JSON-RPC
/// protocol error.
///
/// States like "board not indexed yet" or "board not configured" are normal
/// operating conditions, not malformed requests. Returning them via
/// [`invalid_request`] maps them to JSON-RPC `-32600`, and most MCP clients only
/// surface the bare error label — the actionable detail in `data.message` is
/// hidden from the model/user. Returning a `CallToolResult` with `is_error =
/// true` keeps the message visible (it is part of the tool result content)
/// while still signalling failure.
pub fn operational_error(message: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![Content::text(message.into())])
}

/// Helper function to create an invalid request error with consistent formatting
pub fn invalid_request(message: impl Into<String>) -> McpError {
    McpError::invalid_request(
        "invalid_request",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operational_error_is_a_visible_error_result() {
        // An operational failure must be a tool result flagged as an error
        // (is_error = true) carrying the message as content, NOT a JSON-RPC
        // protocol error whose detail clients hide.
        let result =
            operational_error("Board 'X' has not been indexed yet. Run 'index_project' first.");
        assert_eq!(result.is_error, Some(true));
        assert_eq!(result.content.len(), 1);
    }
}
