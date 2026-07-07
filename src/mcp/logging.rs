//! MCP Server Logging
//!
//! This module provides file-based logging for the MCP server.
//! Logs are written to `~/.trellis/logs/mcp-server.log` by default.
//!
//! ## Environment Variables
//!
//! - `TRELLIS_LOG`: Log level filter (e.g., `debug`, `info`, `warn`, `error`)
//! - `TRELLIS_LOG_DIR`: Directory for log files (defaults to `~/.trellis/logs`)
//!
//! ## Usage
//!
//! ```rust,ignore
//! use trellis::mcp::logging::McpLogger;
//!
//! // Initialize at MCP server startup
//! let _guard = McpLogger::init()?;
//!
//! // Use tracing macros throughout the code
//! tracing::info!("MCP server started");
//! tracing::debug!(tool_name = "search_cards", "Tool invoked");
//! tracing::error!(error = %e, "Operation failed");
//! ```

use std::fs;
use std::future::Future;
use std::path::PathBuf;
use std::time::Instant;

use color_eyre::Result;
use rmcp::ErrorData as McpError;
use rmcp::model::CallToolResult;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::{EnvFilter, fmt, prelude::*};

/// MCP Logger configuration and guard
///
/// The guard must be kept alive for the duration of the program to ensure
/// all log messages are flushed to the file.
pub struct McpLogger {
    _guard: WorkerGuard,
}

impl McpLogger {
    /// Initialize the MCP logger with file-based output
    ///
    /// This sets up:
    /// - Daily rolling log files in `~/.trellis/logs/` (or `TRELLIS_LOG_DIR`)
    /// - Log level from `TRELLIS_LOG` env var (defaults to `info`)
    /// - Non-blocking async writes for performance
    /// - File and line number in log output
    ///
    /// Returns a guard that must be kept alive for the program duration.
    pub fn init() -> Result<Self> {
        let log_dir = Self::get_log_directory()?;

        // Ensure log directory exists with appropriate permissions
        fs::create_dir_all(&log_dir)?;

        // Set restrictive permissions on Unix (0700 for directory)
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let permissions = fs::Permissions::from_mode(0o700);
            fs::set_permissions(&log_dir, permissions)?;
        }

        // Create hourly rolling file appender
        let file_appender = tracing_appender::rolling::hourly(&log_dir, "mcp-server.log");
        let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

        // Get log level from environment or default to info
        let filter =
            EnvFilter::try_from_env("TRELLIS_LOG").unwrap_or_else(|_| EnvFilter::new("info"));

        // Build the subscriber
        tracing_subscriber::registry()
            .with(filter)
            .with(
                fmt::layer()
                    .with_writer(non_blocking)
                    .with_ansi(false)
                    .with_file(true)
                    .with_line_number(true)
                    .with_thread_ids(true)
                    .with_target(true),
            )
            .init();

        tracing::info!(
            log_dir = %log_dir.display(),
            "MCP server logging initialized"
        );

        Ok(McpLogger { _guard: guard })
    }

    /// Get the log directory from environment or use default
    fn get_log_directory() -> Result<PathBuf> {
        // Check for TRELLIS_LOG_DIR environment variable
        if let Ok(dir) = std::env::var("TRELLIS_LOG_DIR") {
            return Ok(PathBuf::from(dir));
        }

        // Default to ~/.trellis/logs
        let home = dirs::home_dir()
            .ok_or_else(|| color_eyre::eyre::eyre!("Could not determine home directory"))?;

        Ok(home.join(".trellis").join("logs"))
    }
}

// ============================================================================
// Tool Invocation Logging
// ============================================================================

/// Extract the full error chain from an error
///
/// Walks through the error's source chain and collects all error messages.
/// This helps diagnose the root cause of failures.
pub fn error_chain(e: &dyn std::error::Error) -> Vec<String> {
    let mut chain = vec![e.to_string()];
    let mut source = e.source();
    while let Some(s) = source {
        chain.push(s.to_string());
        source = s.source();
    }
    chain
}

/// Format error chain as a readable string
pub fn format_error_chain(e: &dyn std::error::Error) -> String {
    let chain = error_chain(e);
    if chain.len() == 1 {
        chain[0].clone()
    } else {
        chain.join(" -> ")
    }
}

/// Redact sensitive fields from JSON parameters
///
/// Replaces values of known sensitive fields with "[REDACTED]"
pub fn redact_sensitive(params: &serde_json::Value) -> serde_json::Value {
    let sensitive_fields = [
        "api_key",
        "token",
        "password",
        "secret",
        "access_token",
        "consumer_secret",
    ];

    match params {
        serde_json::Value::Object(map) => {
            let mut redacted = serde_json::Map::new();
            for (key, value) in map {
                if sensitive_fields
                    .iter()
                    .any(|&f| key.to_lowercase().contains(f))
                {
                    redacted.insert(
                        key.clone(),
                        serde_json::Value::String("[REDACTED]".to_string()),
                    );
                } else {
                    redacted.insert(key.clone(), redact_sensitive(value));
                }
            }
            serde_json::Value::Object(redacted)
        }
        serde_json::Value::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(redact_sensitive).collect())
        }
        other => other.clone(),
    }
}

/// Extract contextual information from parameters for logging
///
/// Pulls out key identifiers like card_id, list_id, query, etc.
fn extract_context(params: &serde_json::Value) -> Vec<(&'static str, String)> {
    let mut context = Vec::new();

    if let serde_json::Value::Object(map) = params {
        // Card operations
        if let Some(serde_json::Value::String(id)) = map.get("card_id") {
            context.push(("card_id", id.clone()));
        }
        if let Some(serde_json::Value::String(id)) = map.get("list_id") {
            context.push(("list_id", id.clone()));
        }

        // Search operations
        if let Some(serde_json::Value::String(q)) = map.get("query") {
            // Truncate long queries for logging
            let truncated = if q.len() > 50 {
                format!("{}...", &q[..50])
            } else {
                q.clone()
            };
            context.push(("query", truncated));
        }

        // Collection/indexing operations
        if let Some(serde_json::Value::String(name)) = map.get("collection_name") {
            context.push(("collection", name.clone()));
        }

        // Board/workspace operations
        if let Some(serde_json::Value::String(id)) = map.get("board_id") {
            context.push(("board_id", id.clone()));
        }
        if let Some(serde_json::Value::String(id)) = map.get("workspace_id") {
            context.push(("workspace_id", id.clone()));
        }

        // Document operations
        if let Some(serde_json::Value::String(id)) = map.get("document_id") {
            context.push(("document_id", id.clone()));
        }
    }

    context
}

/// Log a tool invocation with timing and result status
///
/// This wrapper logs:
/// - Tool name and parameters (redacted) at invocation
/// - Contextual fields (card_id, list_id, query, etc.)
/// - Execution duration
/// - Success or failure status with error details and error chain
pub async fn log_tool_call<F, Fut>(
    tool_name: &str,
    params: &serde_json::Value,
    tool_fn: F,
) -> std::result::Result<CallToolResult, McpError>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = std::result::Result<CallToolResult, McpError>>,
{
    let start = Instant::now();

    // Extract context for structured logging
    let context = extract_context(params);

    // Log invocation at INFO level with context
    if context.is_empty() {
        tracing::info!(tool_name = %tool_name, "Tool invoked");
    } else {
        // Format context as key=value pairs
        let context_str: Vec<String> = context
            .iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect();
        tracing::info!(
            tool_name = %tool_name,
            context = %context_str.join(", "),
            "Tool invoked"
        );
    }

    // Log parameters at DEBUG level (redacted)
    let redacted_params = redact_sensitive(params);
    tracing::debug!(
        tool_name = %tool_name,
        params = %redacted_params,
        "Tool parameters"
    );

    // Execute the tool
    let result = tool_fn().await;

    let duration_ms = start.elapsed().as_millis();

    // Log result
    match &result {
        Ok(call_result) => {
            if call_result.is_error.unwrap_or(false) {
                tracing::warn!(
                    tool_name = %tool_name,
                    duration_ms = %duration_ms,
                    "Tool completed with error flag"
                );
            } else {
                tracing::info!(
                    tool_name = %tool_name,
                    duration_ms = %duration_ms,
                    "Tool completed successfully"
                );
            }
        }
        Err(e) => {
            // Log with error chain if data contains additional info
            let error_details = if let Some(data) = &e.data {
                format!("{}", data)
            } else {
                String::new()
            };

            if error_details.is_empty() {
                tracing::error!(
                    tool_name = %tool_name,
                    duration_ms = %duration_ms,
                    error_code = ?e.code,
                    error_message = %e.message,
                    "Tool failed"
                );
            } else {
                tracing::error!(
                    tool_name = %tool_name,
                    duration_ms = %duration_ms,
                    error_code = ?e.code,
                    error_message = %e.message,
                    error_details = %error_details,
                    "Tool failed"
                );
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_log_directory_default() {
        // Use temp_env to safely unset the env var for this test
        temp_env::with_var_unset("TRELLIS_LOG_DIR", || {
            let dir = McpLogger::get_log_directory().unwrap();
            assert!(dir.ends_with(".trellis/logs") || dir.ends_with(".trellis\\logs"));
        });
    }

    #[test]
    fn test_get_log_directory_from_env() {
        temp_env::with_var("TRELLIS_LOG_DIR", Some("/tmp/custom-logs"), || {
            let dir = McpLogger::get_log_directory().unwrap();
            assert_eq!(dir, PathBuf::from("/tmp/custom-logs"));
        });
    }

    #[test]
    fn test_redact_sensitive_simple() {
        let params = serde_json::json!({
            "name": "test",
            "api_key": "secret123",
            "token": "mytoken"
        });

        let redacted = redact_sensitive(&params);

        assert_eq!(redacted["name"], "test");
        assert_eq!(redacted["api_key"], "[REDACTED]");
        assert_eq!(redacted["token"], "[REDACTED]");
    }

    #[test]
    fn test_redact_sensitive_nested() {
        let params = serde_json::json!({
            "config": {
                "api_key": "secret123",
                "endpoint": "https://api.example.com"
            }
        });

        let redacted = redact_sensitive(&params);

        assert_eq!(redacted["config"]["api_key"], "[REDACTED]");
        assert_eq!(redacted["config"]["endpoint"], "https://api.example.com");
    }

    #[test]
    fn test_redact_sensitive_array() {
        let params = serde_json::json!([
            {"name": "item1", "password": "pass1"},
            {"name": "item2", "password": "pass2"}
        ]);

        let redacted = redact_sensitive(&params);

        assert_eq!(redacted[0]["name"], "item1");
        assert_eq!(redacted[0]["password"], "[REDACTED]");
        assert_eq!(redacted[1]["name"], "item2");
        assert_eq!(redacted[1]["password"], "[REDACTED]");
    }

    #[test]
    fn test_redact_sensitive_case_insensitive() {
        let params = serde_json::json!({
            "API_KEY": "secret",
            "Consumer_Secret": "secret2"
        });

        let redacted = redact_sensitive(&params);

        assert_eq!(redacted["API_KEY"], "[REDACTED]");
        assert_eq!(redacted["Consumer_Secret"], "[REDACTED]");
    }

    #[test]
    fn test_error_chain_single() {
        let error = std::io::Error::new(std::io::ErrorKind::NotFound, "file not found");
        let chain = error_chain(&error);
        assert_eq!(chain.len(), 1);
        assert_eq!(chain[0], "file not found");
    }

    #[test]
    fn test_format_error_chain_single() {
        let error = std::io::Error::new(std::io::ErrorKind::NotFound, "file not found");
        let formatted = format_error_chain(&error);
        assert_eq!(formatted, "file not found");
    }

    #[test]
    fn test_extract_context_card_operation() {
        let params = serde_json::json!({
            "card_id": "abc123",
            "list_id": "def456",
            "name": "Test Card"
        });

        let context = extract_context(&params);
        assert_eq!(context.len(), 2);
        assert!(
            context
                .iter()
                .any(|(k, v)| *k == "card_id" && v == "abc123")
        );
        assert!(
            context
                .iter()
                .any(|(k, v)| *k == "list_id" && v == "def456")
        );
    }

    #[test]
    fn test_extract_context_search_operation() {
        let params = serde_json::json!({
            "query": "find all cards about logging",
            "collection_name": "trello"
        });

        let context = extract_context(&params);
        assert_eq!(context.len(), 2);
        assert!(
            context
                .iter()
                .any(|(k, v)| *k == "query" && v == "find all cards about logging")
        );
        assert!(
            context
                .iter()
                .any(|(k, v)| *k == "collection" && v == "trello")
        );
    }

    #[test]
    fn test_extract_context_long_query_truncated() {
        let long_query = "a".repeat(100);
        let params = serde_json::json!({
            "query": long_query
        });

        let context = extract_context(&params);
        assert_eq!(context.len(), 1);
        let (_, query_value) = &context[0];
        assert!(query_value.len() <= 53); // 50 chars + "..."
        assert!(query_value.ends_with("..."));
    }

    #[test]
    fn test_extract_context_empty_params() {
        let params = serde_json::json!({});
        let context = extract_context(&params);
        assert!(context.is_empty());
    }

    #[test]
    fn test_extract_context_non_object() {
        let params = serde_json::json!("just a string");
        let context = extract_context(&params);
        assert!(context.is_empty());
    }
}
