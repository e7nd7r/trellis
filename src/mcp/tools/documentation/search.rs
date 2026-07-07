//! Documentation search MCP tool
//!
//! Provides the `search_documentation` tool for semantic search
//! through indexed documentation files.

use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, Content};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::embeddings::EmbeddingProvider;
use crate::embeddings::fastembed::FastEmbedBackend;
use crate::mcp::server::TrelloMcpServer;
use crate::project_config::ProjectConfigManager;
use crate::vectordb::{Query, VectorDB};

use super::{internal_error, invalid_params, resource_not_found};

/// Parameters for searching documentation
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[schemars(
    title = "SearchDocumentationParams",
    description = "Parameters for searching documentation"
)]
pub struct SearchDocumentationParams {
    /// Natural language search query
    pub query: String,

    /// Collection name to search (defaults to "documentation")
    #[serde(default)]
    pub collection_name: Option<String>,

    /// Maximum number of results to return (default: 10)
    #[serde(default = "default_limit")]
    pub limit: usize,

    /// Minimum similarity score (0.0 to 1.0, default: 0.5)
    #[serde(default = "default_min_score")]
    pub min_score: f32,
}

/// Parameters for getting a document by ID
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[schemars(
    title = "GetDocumentParams",
    description = "Parameters for getting a document by ID"
)]
pub struct GetDocumentParams {
    /// Document ID (as returned by search_documentation)
    pub document_id: String,

    /// Collection name (defaults to "documentation")
    #[serde(default)]
    pub collection_name: Option<String>,
}

fn default_limit() -> usize {
    10
}

fn default_min_score() -> f32 {
    0.5
}

/// A single documentation search result (minimal info)
#[derive(Debug, Serialize)]
pub struct DocSearchResult {
    /// Similarity score (0.0 to 1.0)
    pub score: f32,
    /// Document ID (use with get_document to fetch full content)
    pub document_id: String,
    /// Document title from front matter
    pub title: String,
}

/// Search documentation using semantic search.
/// Returns minimal results (document_id, title, score).
/// Use get_document to fetch full content.
pub async fn search_documentation(
    _server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: SearchDocumentationParams = serde_json::from_value(arguments)
        .map_err(|e| invalid_params(format!("Invalid parameters: {}", e)))?;

    // Load project config
    let project_manager = ProjectConfigManager::new().map_err(|e| internal_error(e.to_string()))?;
    let project_config = project_manager
        .load()
        .map_err(|e| internal_error(format!("Failed to load project config: {}", e)))?;

    // Initialize database
    let db = Box::<dyn VectorDB>::try_from(&project_config)
        .map_err(|e| internal_error(format!("Failed to initialize database: {}", e)))?;

    let collection_name = params
        .collection_name
        .unwrap_or_else(|| "documentation".to_string());

    // Check if collection exists
    if !db
        .collection_exists(&collection_name)
        .map_err(|e| internal_error(e.to_string()))?
    {
        return Err(resource_not_found(format!(
            "Collection '{}' not found. Run 'index_documentation' first.",
            collection_name
        )));
    }

    // Initialize embedding provider
    let provider_config = project_config
        .embedding
        .to_provider_config()
        .map_err(|e| internal_error(format!("Failed to create embedding config: {}", e)))?;

    let embedder = FastEmbedBackend::new(provider_config)
        .map_err(|e| internal_error(format!("Failed to initialize embedder: {}", e)))?;

    // Generate query embedding
    let query_vector = embedder
        .embed(&params.query)
        .map_err(|e| internal_error(format!("Failed to generate query embedding: {}", e)))?;

    // Build query
    let query = Query {
        vector: Some(query_vector),
        limit: Some(params.limit),
        score_threshold: Some(params.min_score),
        filter: None,
    };

    // Search
    let results = db
        .search(&collection_name, &query)
        .map_err(|e| internal_error(format!("Search failed: {}", e)))?;

    // Format results - only return minimal info (document_id, title, score)
    let search_results: Vec<DocSearchResult> = results
        .iter()
        .filter_map(|result| {
            let payload = result.point.payload.as_ref()?;

            let document_id = payload
                .get("document_id")
                .and_then(|v| v.as_str())
                .unwrap_or(&result.point.id)
                .to_string();

            let title = payload
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("Untitled")
                .to_string();

            Some(DocSearchResult {
                score: result.score,
                document_id,
                title,
            })
        })
        .collect();

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&search_results).map_err(|e| internal_error(e.to_string()))?,
    )]))
}

/// Get a document by its ID from the vector database.
/// Returns full document content and metadata.
pub async fn get_document(
    _server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: GetDocumentParams = serde_json::from_value(arguments)
        .map_err(|e| invalid_params(format!("Invalid parameters: {}", e)))?;

    // Load project config
    let project_manager = ProjectConfigManager::new().map_err(|e| internal_error(e.to_string()))?;
    let project_config = project_manager
        .load()
        .map_err(|e| internal_error(format!("Failed to load project config: {}", e)))?;

    // Initialize database
    let db = Box::<dyn VectorDB>::try_from(&project_config)
        .map_err(|e| internal_error(format!("Failed to initialize database: {}", e)))?;

    let collection_name = params
        .collection_name
        .unwrap_or_else(|| "documentation".to_string());

    // Get document by ID
    let point = db
        .get_point(&collection_name, &params.document_id)
        .map_err(|e| internal_error(e.to_string()))?
        .ok_or_else(|| {
            resource_not_found(format!(
                "Document '{}' not found in collection '{}'",
                params.document_id, collection_name
            ))
        })?;

    // Return document data from payload
    let doc_data = point.payload.unwrap_or(serde_json::json!({}));

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&doc_data).map_err(|e| internal_error(e.to_string()))?,
    )]))
}
