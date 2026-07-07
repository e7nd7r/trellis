//! Documentation status MCP tool
//!
//! Provides the `check_reindex_status` tool for checking if documentation
//! collections need re-indexing due to configuration changes.

use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, Content};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::mcp::server::TrelloMcpServer;
use crate::project_config::{
    EmbeddingConfig, ProjectConfigManager, check_config_changes, get_collections_needing_reindex,
};
use crate::vectordb::VectorDB;

use super::internal_error;

/// Parameters for check_reindex_status (no parameters needed)
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[schemars(
    title = "CheckReindexStatusParams",
    description = "Parameters for checking reindex status (no parameters required)"
)]
pub struct CheckReindexStatusParams {}

/// Status of a single collection
#[derive(Debug, Serialize)]
pub struct CollectionStatus {
    /// Name of the collection
    pub name: String,
    /// Whether this collection needs re-indexing
    pub needs_reindex: bool,
    /// Reason for re-indexing (if applicable)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Number of items in the collection
    pub item_count: usize,
    /// Current embedding provider
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embedding_provider: Option<String>,
    /// Current embedding model
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embedding_model: Option<String>,
}

/// Overall reindex status response
#[derive(Debug, Serialize)]
pub struct ReindexStatusResponse {
    /// Status of all collections
    pub collections: Vec<CollectionStatus>,
    /// Summary: total collections
    pub total_collections: usize,
    /// Summary: collections needing reindex
    pub collections_needing_reindex: usize,
}

/// Helper function to extract provider and model from EmbeddingConfig
fn get_embedding_info(config: &EmbeddingConfig) -> (String, String) {
    match config {
        EmbeddingConfig::FastEmbed { model, .. } => ("fastembed".to_string(), model.clone()),
        EmbeddingConfig::Ollama { model, .. } => ("ollama".to_string(), model.clone()),
        EmbeddingConfig::Voyage { model, .. } => ("voyage".to_string(), model.clone()),
    }
}

/// Check which collections need re-indexing due to configuration changes.
/// Returns status for all collections in the project.
pub async fn check_reindex_status(
    _server: &TrelloMcpServer,
    _arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Load project config
    let project_manager = ProjectConfigManager::new().map_err(|e| internal_error(e.to_string()))?;
    let project_config = project_manager
        .load()
        .map_err(|e| internal_error(format!("Failed to load project config: {}", e)))?;

    // Initialize database
    let mut db = Box::<dyn VectorDB>::try_from(&project_config)
        .map_err(|e| internal_error(format!("Failed to initialize database: {}", e)))?;

    // Check for config changes (this also updates the database flags)
    let config_changes = check_config_changes(&project_config, db.as_mut())
        .map_err(|e| internal_error(format!("Failed to check config changes: {}", e)))?;

    // Get collections that need reindexing (including those flagged previously)
    let _collections_needing_reindex = get_collections_needing_reindex(db.as_ref())
        .map_err(|e| internal_error(format!("Failed to get reindex status: {}", e)))?;

    // Get all collections from the database
    let all_collections = db
        .list_collections()
        .map_err(|e| internal_error(format!("Failed to list collections: {}", e)))?;

    // Get embedding info from config
    let (provider, model) = get_embedding_info(&project_config.embedding);

    // Build status for each collection
    let mut collection_statuses: Vec<CollectionStatus> = Vec::new();

    for collection_name in &all_collections {
        let info = db
            .collection_info(collection_name)
            .map_err(|e| internal_error(e.to_string()))?;

        let item_count = db
            .count_points(collection_name)
            .map_err(|e| internal_error(e.to_string()))?;

        // Check if this collection is in the changes list (for reason)
        let change_info = config_changes.iter().find(|c| &c.name == collection_name);

        let (needs_reindex, reason) = if let Some(change) = change_info {
            if change.is_new {
                (true, Some("new_collection".to_string()))
            } else {
                (true, Some("embedding_config_changed".to_string()))
            }
        } else if let Some(info) = &info {
            if info.needs_reindex {
                (true, Some("flagged_for_reindex".to_string()))
            } else {
                (false, None)
            }
        } else {
            (false, None)
        };

        collection_statuses.push(CollectionStatus {
            name: collection_name.clone(),
            needs_reindex,
            reason,
            item_count,
            embedding_provider: Some(provider.clone()),
            embedding_model: Some(model.clone()),
        });
    }

    // Also add new collections that don't exist yet in the database
    for change in &config_changes {
        if change.is_new && !all_collections.contains(&change.name) {
            collection_statuses.push(CollectionStatus {
                name: change.name.clone(),
                needs_reindex: true,
                reason: Some("new_collection".to_string()),
                item_count: 0,
                embedding_provider: Some(provider.clone()),
                embedding_model: Some(model.clone()),
            });
        }
    }

    let total = collection_statuses.len();
    let needing_reindex = collection_statuses
        .iter()
        .filter(|c| c.needs_reindex)
        .count();

    let response = ReindexStatusResponse {
        collections: collection_statuses,
        total_collections: total,
        collections_needing_reindex: needing_reindex,
    };

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&response).map_err(|e| internal_error(e.to_string()))?,
    )]))
}
