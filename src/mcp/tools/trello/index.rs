//! Trello index management tools for MCP server
//!
//! These tools handle project indexing and re-indexing operations.

use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, Content};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::config::ConfigManager;
use crate::mcp::server::TrelloMcpServer;
use crate::project_config::ProjectConfigManager;
use crate::trello::{TrelloClient, get_board_cards, get_lists};
use crate::vectordb::VectorDB;

use super::indexing::{self, BoardContext};
use super::{internal_error, invalid_params, invalid_request};

/// Parameters for indexing the project
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct IndexProjectParams {
    /// Optional board ID to index only a specific board
    #[serde(default)]
    pub board_id: Option<String>,
}

/// Parameters for reindexing a specific card
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ReindexCardParams {
    /// Card ID to re-index
    pub card_id: String,
}

/// Index the entire project or a specific board
pub async fn index_project(
    server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters (optional board_id)
    let params: IndexProjectParams =
        serde_json::from_value(arguments).unwrap_or(IndexProjectParams { board_id: None });

    // Load project configuration
    let project_manager = ProjectConfigManager::new().map_err(|e| internal_error(e.to_string()))?;
    let project_config = project_manager
        .load()
        .map_err(|e| internal_error(e.to_string()))?;

    // Filter boards based on provided board_id
    let boards_to_index: Vec<_> = if let Some(ref board_id) = params.board_id {
        // Validate board_id is configured
        if project_config.get_board(board_id).is_none() {
            return Err(invalid_request(format!(
                "Board '{}' is not configured in this project. Use get_project_context to see available boards.",
                board_id
            )));
        }
        project_config
            .get_boards()
            .iter()
            .filter(|b| &b.id == board_id)
            .cloned()
            .collect()
    } else {
        project_config.get_boards().to_vec()
    };

    // Authenticate with Trello
    let config_manager = ConfigManager::new().map_err(|e| internal_error(e.to_string()))?;
    let auth = config_manager
        .get_credentials()
        .map_err(|e| internal_error(e.to_string()))?
        .ok_or_else(|| invalid_request("Not authenticated. Run 'trellis auth' first."))?;

    let client = TrelloClient::new(
        server.consumer_key().to_string(),
        server.consumer_secret().to_string(),
        auth,
    );

    let config_hash = project_config.calculate_default_hash();

    // First, fetch all cards and lists from selected boards (async operations)
    let mut all_board_data = Vec::new();
    for board in &boards_to_index {
        let board_id = &board.id;
        let board_name = board.name.clone();

        // Fetch all cards from this board
        let cards = get_board_cards(&client, board_id).await.map_err(|e| {
            internal_error(format!(
                "Failed to fetch cards from board {}: {}",
                board_id, e
            ))
        })?;

        // Fetch lists for board context
        let lists = get_lists(&client, board_id).await.map_err(|e| {
            internal_error(format!(
                "Failed to fetch lists from board {}: {}",
                board_id, e
            ))
        })?;

        // Create board context for enriched payloads
        let context = BoardContext::new(board_name.clone(), &lists);

        all_board_data.push((board_id.clone(), board_name, cards, context));
    }

    // Index all cards (auto_index_card handles db operations internally)
    let mut board_results = Vec::new();
    let mut total_indexed = 0;
    let mut total_failed = 0;
    let mut total_cards = 0;

    for (board_id, board_name, cards, context) in &all_board_data {
        let collection_name = ProjectConfigManager::board_collection_name(board_id);
        let card_count = cards.len();
        total_cards += card_count;

        // Index all cards using the auto-indexing helper with board context
        let mut indexed_count = 0;
        let mut failed_count = 0;

        for card in cards {
            match indexing::auto_index_card(card, Some(context)).await {
                Ok(_) => {
                    indexed_count += 1;
                    total_indexed += 1;
                }
                Err(e) => {
                    eprintln!("Failed to index card {}: {}", card.id, e);
                    failed_count += 1;
                    total_failed += 1;
                }
            }
        }

        board_results.push(serde_json::json!({
            "board_id": board_id,
            "board_name": board_name,
            "collection": collection_name,
            "total_cards": card_count,
            "indexed": indexed_count,
            "failed": failed_count,
        }));
    }

    // After all async operations, mark collections as reindexed
    let mut db = Box::<dyn VectorDB>::try_from(&project_config)
        .map_err(|e| internal_error(format!("Failed to open database: {}", e)))?;

    for (board_id, _, _, _) in &all_board_data {
        let collection_name = ProjectConfigManager::board_collection_name(board_id);
        db.mark_reindexed(&collection_name, &config_hash)
            .map_err(|e| {
                internal_error(format!("Failed to mark collection as reindexed: {}", e))
            })?;
    }

    // Cleanup orphaned board collections (only when indexing all boards)
    let mut orphaned_collections = Vec::new();
    if params.board_id.is_none() {
        let all_collections = db
            .list_collections()
            .map_err(|e| internal_error(format!("Failed to list collections: {}", e)))?;

        let configured_board_ids: std::collections::HashSet<_> = project_config
            .get_boards()
            .iter()
            .map(|b| ProjectConfigManager::board_collection_name(&b.id))
            .collect();

        for collection in all_collections {
            if collection.starts_with("board_")
                && !configured_board_ids.contains(&collection)
                && db.delete_collection(&collection).map_err(|e| {
                    internal_error(format!("Failed to delete orphaned collection: {}", e))
                })?
            {
                orphaned_collections.push(collection);
            }
        }
    }

    // Build result
    let mut result = serde_json::json!({
        "status": "success",
        "project": project_config.name,
        "boards_indexed": boards_to_index.len(),
        "boards_total": project_config.get_boards().len(),
        "board_filter": params.board_id,
        "total_cards": total_cards,
        "total_indexed": total_indexed,
        "total_failed": total_failed,
        "config_hash": &config_hash[..16],
        "boards": board_results,
    });

    if !orphaned_collections.is_empty() {
        result["orphaned_collections_removed"] = serde_json::json!(orphaned_collections);
    }

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&result).map_err(|e| internal_error(e.to_string()))?,
    )]))
}

/// Get project status with per-board collection information
pub async fn get_project_status(
    _server: &TrelloMcpServer,
    _arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Load project config
    let project_manager = ProjectConfigManager::new().map_err(|e| internal_error(e.to_string()))?;
    let project_config = project_manager
        .load()
        .map_err(|e| internal_error(e.to_string()))?;

    // Try to load database
    let db_result = Box::<dyn VectorDB>::try_from(&project_config);
    let current_hash = project_config.calculate_default_hash();

    let status = if let Ok(db) = db_result {
        // Build per-board status
        let mut board_statuses = Vec::new();
        let mut any_needs_reindex = false;
        let mut total_indexed_cards = 0;

        for board in project_config.get_boards() {
            let collection_name = ProjectConfigManager::board_collection_name(&board.id);

            let board_status = if db
                .collection_exists(&collection_name)
                .map_err(|e| internal_error(e.to_string()))?
            {
                let info = db
                    .collection_info(&collection_name)
                    .map_err(|e| internal_error(e.to_string()))?;
                let count = db
                    .count_points(&collection_name)
                    .map_err(|e| internal_error(e.to_string()))?;

                total_indexed_cards += count;

                let stored_hash = info.as_ref().map(|i| &i.embedding_config_hash);
                let needs_reindex = info.as_ref().map(|i| i.needs_reindex).unwrap_or(true);
                let hash_matches = stored_hash.map(|h| h == &current_hash).unwrap_or(false);

                if needs_reindex || !hash_matches {
                    any_needs_reindex = true;
                }

                serde_json::json!({
                    "id": board.id,
                    "name": board.name,
                    "collection": collection_name,
                    "status": if needs_reindex || !hash_matches { "needs_reindex" } else { "indexed" },
                    "indexed_cards": count,
                    "dimension": info.as_ref().map(|i| i.dimension),
                    "config_hash": stored_hash.map(|h| &h[..16.min(h.len())]),
                })
            } else {
                any_needs_reindex = true;
                serde_json::json!({
                    "id": board.id,
                    "name": board.name,
                    "collection": collection_name,
                    "status": "not_indexed",
                    "indexed_cards": 0,
                })
            };

            board_statuses.push(board_status);
        }

        serde_json::json!({
            "project": project_config.name,
            "description": project_config.description,
            "status": if any_needs_reindex { "needs_reindex" } else { "indexed" },
            "total_boards": project_config.get_boards().len(),
            "total_indexed_cards": total_indexed_cards,
            "boards": board_statuses,
            "vectordb": {
                "engine": project_config.vectordb.engine_name(),
            },
            "embedding": {
                "provider": project_config.embedding.provider_type(),
                "current_config_hash": &current_hash[..16],
            },
        })
    } else {
        let boards: Vec<_> = project_config
            .get_boards()
            .iter()
            .map(|b| {
                serde_json::json!({
                    "id": b.id,
                    "name": b.name,
                    "collection": ProjectConfigManager::board_collection_name(&b.id),
                    "status": "not_indexed",
                })
            })
            .collect();

        serde_json::json!({
            "project": project_config.name,
            "description": project_config.description,
            "status": "not_indexed",
            "total_boards": project_config.get_boards().len(),
            "boards": boards,
            "message": "Database not initialized. Run index_project to index cards.",
        })
    };

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&status).map_err(|e| internal_error(e.to_string()))?,
    )]))
}

/// Re-index a specific card
pub async fn reindex_card(
    server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: ReindexCardParams = serde_json::from_value(arguments)
        .map_err(|e| invalid_params(format!("Invalid parameters: {}", e)))?;

    // Load project config for board name lookup
    let project_manager = ProjectConfigManager::new().map_err(|e| internal_error(e.to_string()))?;
    let project_config = project_manager
        .load()
        .map_err(|e| internal_error(e.to_string()))?;

    // Load credentials and create client
    let config_manager = ConfigManager::new().map_err(|e| internal_error(e.to_string()))?;
    let auth = config_manager
        .get_credentials()
        .map_err(|e| internal_error(e.to_string()))?
        .ok_or_else(|| invalid_request("Not authenticated. Run 'trellis auth' first."))?;

    let client = crate::trello::TrelloClient::new(
        server.consumer_key().to_string(),
        server.consumer_secret().to_string(),
        auth,
    );

    // Fetch card from Trello
    let card = crate::trello::get_card(&client, &params.card_id)
        .await
        .map_err(|e| internal_error(format!("Failed to fetch card from Trello: {}", e)))?;

    // Build board context for enriched payload
    let context = if let Some(board_config) = project_config.get_board(&card.id_board) {
        // Fetch lists for the card's board
        let lists = get_lists(&client, &card.id_board)
            .await
            .map_err(|e| internal_error(format!("Failed to fetch lists: {}", e)))?;
        Some(BoardContext::new(board_config.name.clone(), &lists))
    } else {
        None
    };

    // Re-index the card with context
    let index_status = indexing::auto_index_card(&card, context.as_ref())
        .await
        .map_err(|e| internal_error(format!("Failed to re-index card: {}", e)))?;

    let result = serde_json::json!({
        "status": "success",
        "card_id": card.id,
        "card_name": card.name,
        "indexing": index_status,
    });

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&result).map_err(|e| internal_error(e.to_string()))?,
    )]))
}
