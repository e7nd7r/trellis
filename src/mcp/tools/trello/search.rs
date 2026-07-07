//! Trello search tools for MCP server
//!
//! These tools provide semantic search capabilities through the vector database.
//! This is the primary way for AI assistants to read card data.
//!
//! Search is board-specific: each board has its own collection in the vector database.

use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, Content};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::embeddings::{
    Embedder, EmbeddingProvider, fastembed::FastEmbedBackend, ollama::OllamaBackend,
    voyage::VoyageBackend,
};
use crate::mcp::server::TrelloMcpServer;
use crate::mcp::types::SearchResult;
use crate::models::format_card_dates;
use crate::project_config::{EmbeddingConfig, ProjectConfigManager};
use crate::vectordb::{ConditionType, Filter, FilterCondition, Query, VectorDB};

use super::{internal_error, invalid_params, operational_error};

/// Parameters for searching cards
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[schemars(
    title = "SearchCardsParams",
    description = "Parameters for searching cards"
)]
pub struct SearchCardsParams {
    /// Natural language search query (optional - if not provided, returns all cards matching filters)
    #[serde(default)]
    pub query: Option<String>,
    /// Board ID to search within (required - use get_project_context to see available boards)
    pub board_id: String,
    /// Maximum number of results to return
    #[serde(default = "default_limit")]
    pub limit: u64,
    /// Minimum similarity score (0.0 to 1.0, only applies when query is provided)
    #[serde(default = "default_min_score")]
    pub min_score: f32,
    /// Filter by list ID
    #[serde(default)]
    pub filter_list: Option<String>,
    /// Filter by label names
    #[serde(default)]
    pub filter_labels: Option<Vec<String>>,
    /// Filter by card type (epic, feature, task, chore, docs)
    #[serde(default, rename = "type")]
    pub filter_type: Option<String>,
    /// Filter by status (completed, in-progress, planned)
    #[serde(default)]
    pub filter_status: Option<String>,
}

/// Parameters for getting a card by ID
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct GetCardByIdParams {
    /// Trello card ID
    pub card_id: String,
}

/// Parameters for getting multiple cards by IDs
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct GetCardsByIdsParams {
    /// List of Trello card IDs to retrieve
    pub card_ids: Vec<String>,
}

fn default_limit() -> u64 {
    10
}

fn default_min_score() -> f32 {
    0.5
}

/// Search cards using semantic search within a specific board.
/// If no query is provided, returns all cards matching the filters.
pub async fn search_cards(
    _server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: SearchCardsParams = serde_json::from_value(arguments)
        .map_err(|e| invalid_params(format!("Invalid parameters: {}", e)))?;

    // Load project config
    let project_manager = ProjectConfigManager::new().map_err(|e| internal_error(e.to_string()))?;
    let project_config = project_manager
        .load()
        .map_err(|e| internal_error(format!("Failed to load project config: {}", e)))?;

    // Verify board_id is configured in the project
    if project_config.get_board(&params.board_id).is_none() {
        return Ok(operational_error(format!(
            "Board '{}' is not configured in this project. Use get_project_context to see available boards.",
            params.board_id
        )));
    }

    // Initialize database
    let db = Box::<dyn VectorDB>::try_from(&project_config)
        .map_err(|e| internal_error(format!("Failed to initialize database: {}", e)))?;

    // Use board-specific collection
    let collection_name = ProjectConfigManager::board_collection_name(&params.board_id);

    // Check if collection exists
    if !db
        .collection_exists(&collection_name)
        .map_err(|e| internal_error(e.to_string()))?
    {
        return Ok(operational_error(format!(
            "Board '{}' has not been indexed yet. Run 'index_project' first.",
            params.board_id
        )));
    }

    // Build filter from params
    let filter = {
        let mut f = Filter::new();
        if let Some(ref list_id) = params.filter_list {
            f = f.must(FilterCondition::new(
                "list_id",
                ConditionType::Eq(serde_json::json!(list_id)),
            ));
        }
        if let Some(ref card_type) = params.filter_type {
            f = f.must(FilterCondition::new(
                "card_type",
                ConditionType::Eq(serde_json::json!(card_type)),
            ));
        }
        if let Some(ref status) = params.filter_status {
            f = f.must(FilterCondition::new(
                "status",
                ConditionType::Eq(serde_json::json!(status)),
            ));
        }
        if f.must.is_empty() { None } else { Some(f) }
    };

    // Build query based on whether a search query is provided
    let query = if let Some(ref query_text) = params.query {
        // Get provider config and create embedder
        let provider_config = project_config
            .embedding
            .to_provider_config()
            .map_err(|e| internal_error(e.to_string()))?;

        // Generate query embedding based on provider type
        let query_vector = match &project_config.embedding {
            EmbeddingConfig::FastEmbed { .. } => {
                let backend = FastEmbedBackend::new(provider_config)
                    .map_err(|e| internal_error(e.to_string()))?;
                let embedder = Embedder::new(backend);
                embedder
                    .embed(query_text)
                    .map_err(|e| internal_error(e.to_string()))?
            }
            EmbeddingConfig::Ollama { .. } => {
                let backend = OllamaBackend::new(provider_config)
                    .map_err(|e| internal_error(e.to_string()))?;
                let embedder = Embedder::new(backend);
                embedder
                    .embed(query_text)
                    .map_err(|e| internal_error(e.to_string()))?
            }
            EmbeddingConfig::Voyage { .. } => {
                let backend = VoyageBackend::new(provider_config)
                    .map_err(|e| internal_error(e.to_string()))?;
                let embedder = Embedder::new(backend);
                embedder
                    .embed(query_text)
                    .map_err(|e| internal_error(e.to_string()))?
            }
        };

        Query {
            vector: Some(query_vector),
            limit: Some(params.limit as usize),
            score_threshold: Some(params.min_score),
            filter: filter.clone(),
        }
    } else {
        // No query provided - return all cards matching filters
        Query {
            vector: None,
            limit: Some(params.limit as usize),
            score_threshold: None,
            filter,
        }
    };

    // Search
    let results = db
        .search(&collection_name, &query)
        .map_err(|e| internal_error(format!("Search failed: {}", e)))?;

    // Format results - card_type and status are already in payload
    let search_results: Vec<SearchResult> = results
        .iter()
        .filter_map(|result| {
            let payload = result.point.payload.as_ref()?;
            let id = result.point.id.clone();
            let title = payload
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("Untitled")
                .to_string();

            let card_type = payload
                .get("card_type")
                .and_then(|v| v.as_str())
                .map(String::from);

            let status = payload
                .get("status")
                .and_then(|v| v.as_str())
                .map(String::from);

            Some(SearchResult {
                score: result.score,
                id,
                title,
                card_type,
                status,
            })
        })
        .collect();

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&search_results).map_err(|e| internal_error(e.to_string()))?,
    )]))
}

/// Get a card by its ID from the vector database.
/// Searches across all configured board collections to find the card.
pub async fn get_card_by_id(
    _server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: GetCardByIdParams = serde_json::from_value(arguments)
        .map_err(|e| invalid_params(format!("Invalid parameters: {}", e)))?;

    // Load project config
    let project_manager = ProjectConfigManager::new().map_err(|e| internal_error(e.to_string()))?;
    let project_config = project_manager
        .load()
        .map_err(|e| internal_error(format!("Failed to load project config: {}", e)))?;

    // Initialize database
    let db = Box::<dyn VectorDB>::try_from(&project_config)
        .map_err(|e| internal_error(format!("Failed to initialize database: {}", e)))?;

    // Search across all board collections for the card
    for board in project_config.get_boards() {
        let collection_name = ProjectConfigManager::board_collection_name(&board.id);

        // Skip if collection doesn't exist
        if !db
            .collection_exists(&collection_name)
            .map_err(|e| internal_error(e.to_string()))?
        {
            continue;
        }

        // Try to get the card from this collection
        if let Some(point) = db
            .get_point(&collection_name, &params.card_id)
            .map_err(|e| internal_error(e.to_string()))?
        {
            // Return card data from payload with formatted dates
            let card_data = point.payload.unwrap_or(serde_json::json!({}));
            let formatted_data = format_card_dates(card_data);

            return Ok(CallToolResult::success(vec![Content::text(
                serde_json::to_string_pretty(&formatted_data)
                    .map_err(|e| internal_error(e.to_string()))?,
            )]));
        }
    }

    // Card not found in any indexed collection
    Ok(operational_error(format!(
        "Card '{}' not found in any indexed board",
        params.card_id
    )))
}

/// Get multiple cards by their IDs from the vector database.
/// Searches across all configured board collections to find each card.
/// Returns found cards and lists any IDs that were not found.
pub async fn get_cards_by_ids(
    _server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: GetCardsByIdsParams = serde_json::from_value(arguments)
        .map_err(|e| invalid_params(format!("Invalid parameters: {}", e)))?;

    if params.card_ids.is_empty() {
        return Err(invalid_params("card_ids cannot be empty".to_string()));
    }

    // Load project config
    let project_manager = ProjectConfigManager::new().map_err(|e| internal_error(e.to_string()))?;
    let project_config = project_manager
        .load()
        .map_err(|e| internal_error(format!("Failed to load project config: {}", e)))?;

    // Initialize database
    let db = Box::<dyn VectorDB>::try_from(&project_config)
        .map_err(|e| internal_error(format!("Failed to initialize database: {}", e)))?;

    // Collect all board collections
    let mut collections: Vec<String> = Vec::new();
    for board in project_config.get_boards() {
        let collection_name = ProjectConfigManager::board_collection_name(&board.id);
        if db
            .collection_exists(&collection_name)
            .map_err(|e| internal_error(e.to_string()))?
        {
            collections.push(collection_name);
        }
    }

    // Find each card
    let mut found_cards: Vec<serde_json::Value> = Vec::new();
    let mut not_found: Vec<String> = Vec::new();

    for card_id in &params.card_ids {
        let mut card_found = false;

        for collection_name in &collections {
            if let Some(point) = db
                .get_point(collection_name, card_id)
                .map_err(|e| internal_error(e.to_string()))?
            {
                let card_data = point.payload.unwrap_or(serde_json::json!({}));
                found_cards.push(format_card_dates(card_data));
                card_found = true;
                break;
            }
        }

        if !card_found {
            not_found.push(card_id.clone());
        }
    }

    // Build response
    let response = serde_json::json!({
        "cards": found_cards,
        "not_found": not_found,
        "found_count": found_cards.len(),
        "requested_count": params.card_ids.len(),
    });

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&response).map_err(|e| internal_error(e.to_string()))?,
    )]))
}
