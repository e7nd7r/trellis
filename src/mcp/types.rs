//! MCP-specific types and schemas

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

/// Transport type for MCP server
#[derive(ValueEnum, Clone, Debug)]
pub enum TransportType {
    /// STDIO transport for local desktop AI assistants
    Stdio,
    /// HTTP transport for web-based integrations
    Http,
}

/// Configuration for HTTP transport
#[derive(Debug, Clone)]
pub struct HttpConfig {
    pub port: u16,
}

/// Status of card indexing operation
#[derive(Debug, Serialize, Deserialize)]
pub struct IndexingStatus {
    pub card_id: String,
    pub indexed: bool,
    pub dimension: usize,
    pub provider: String,
}

/// Result of a card creation operation
#[derive(Debug, Serialize, Deserialize)]
pub struct CreateCardResult {
    pub card: CardInfo,
    pub indexing: IndexingStatus,
}

/// Result of a card update operation
#[derive(Debug, Serialize, Deserialize)]
pub struct UpdateCardResult {
    pub card: CardInfo,
    pub indexing: IndexingStatus,
}

/// Simplified card information for MCP responses
#[derive(Debug, Serialize, Deserialize)]
pub struct CardInfo {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub url: String,
    pub list_id: String,
}

/// Search result with score and minimal card information
/// This is designed to minimize context usage. Use get_card_by_id to retrieve full card details.
#[derive(Debug, Serialize, Deserialize)]
pub struct SearchResult {
    pub score: f32,
    pub id: String,
    pub title: String,
    /// Card type from frontmatter (epic, feature, task, chore, docs)
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub card_type: Option<String>,
    /// Card status derived from list name (completed, in-progress, planned)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}
