//! Trello write tools for MCP server
//!
//! These tools handle Trello write operations (create/update cards) and automatically
//! index the results in the vector database.

use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, Content};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::config::ConfigManager;
use crate::datetime::{date_to_utc, get_effective_timezone};
use crate::mcp::server::TrelloMcpServer;
use crate::mcp::types::{CardInfo, CreateCardResult, UpdateCardResult};
use crate::models::{Frontmatter, build_description, merge_frontmatter, parse_frontmatter};
use crate::project_config::ProjectConfigManager;
use crate::trello::{TrelloClient, get_card, get_lists};

use super::indexing::{self, BoardContext};
use super::{internal_error, invalid_params, invalid_request};

/// Convert due_date and due_time to UTC datetime string for Trello API
fn convert_due_to_utc(
    due_date: Option<&str>,
    due_time: Option<&str>,
) -> Result<Option<String>, McpError> {
    match due_date {
        Some(date) => {
            let tz = get_effective_timezone()
                .map_err(|e| internal_error(format!("Failed to get timezone: {}", e)))?;
            let utc = date_to_utc(date, due_time, &tz)
                .map_err(|e| invalid_params(format!("Invalid due date/time: {}", e)))?;
            Ok(Some(utc))
        }
        None => Ok(None),
    }
}

/// Parameters for creating a card
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct CreateCardParams {
    /// Target list ID where the card will be created
    pub list_id: String,
    /// Card title/name
    pub name: String,
    /// Card description in Markdown format. Do NOT include YAML frontmatter - it is auto-generated from parent, card_type, and weight fields.
    #[serde(default)]
    pub desc: Option<String>,
    /// Label IDs to apply to the card
    #[serde(default)]
    pub labels: Option<Vec<String>>,
    /// Position in the list ("top", "bottom", or a number)
    #[serde(default)]
    pub pos: Option<String>,
    /// Start date (YYYY-MM-DD format, e.g., "2025-01-15"). Time is not supported for start dates.
    #[serde(default)]
    pub start: Option<String>,
    /// Due date in YYYY-MM-DD format (e.g., "2025-01-20"). Converted to UTC using configured timezone.
    #[serde(default)]
    pub due_date: Option<String>,
    /// Due time in HH:MM 24-hour format (e.g., "17:00"). Defaults to "17:00" if not specified.
    #[serde(default)]
    pub due_time: Option<String>,
    /// Parent card ID for hierarchy (stored in frontmatter)
    #[serde(default)]
    pub parent: Option<String>,
    /// Card type: "epic", "feature", or "task" (stored in frontmatter)
    #[serde(default)]
    pub card_type: Option<String>,
    /// Weight for ordering/sizing (stored in frontmatter)
    #[serde(default)]
    pub weight: Option<u32>,
}

/// Parameters for updating a card
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct UpdateCardParams {
    /// Card ID to update
    pub card_id: String,
    /// New card title/name
    #[serde(default)]
    pub name: Option<String>,
    /// New card description in Markdown format. Do NOT include YAML frontmatter - it is auto-managed via parent, card_type, and weight fields.
    #[serde(default)]
    pub desc: Option<String>,
    /// New label IDs (replaces existing labels)
    #[serde(default)]
    pub labels: Option<Vec<String>>,
    /// Move to a different list
    #[serde(default)]
    pub id_list: Option<String>,
    /// Start date (YYYY-MM-DD format, e.g., "2025-01-15"). Time is not supported for start dates.
    #[serde(default)]
    pub start: Option<String>,
    /// Due date in YYYY-MM-DD format (e.g., "2025-01-20"). Converted to UTC using configured timezone.
    #[serde(default)]
    pub due_date: Option<String>,
    /// Due time in HH:MM 24-hour format (e.g., "17:00"). Defaults to "17:00" if not specified.
    #[serde(default)]
    pub due_time: Option<String>,
    /// Mark due date as complete (true/false)
    #[serde(default)]
    pub due_complete: Option<bool>,
    /// Parent card ID for hierarchy (stored in frontmatter, merged with existing)
    #[serde(default)]
    pub parent: Option<String>,
    /// Card type: "epic", "feature", or "task" (stored in frontmatter, merged with existing)
    #[serde(default)]
    pub card_type: Option<String>,
    /// Weight for ordering/sizing (stored in frontmatter, merged with existing)
    #[serde(default)]
    pub weight: Option<u32>,
}

/// Parameters for moving a card
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct MoveCardParams {
    /// Card ID to move
    pub card_id: String,
    /// Target list ID
    pub list_id: String,
    /// Position in the new list ("top", "bottom", or a number)
    #[serde(default)]
    pub pos: Option<String>,
}

/// Parameters for deleting a card
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct DeleteCardParams {
    /// Card ID to delete
    pub card_id: String,
}

/// Create a new card in Trello and auto-index it
pub async fn create_card(
    server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: CreateCardParams = serde_json::from_value(arguments)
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

    let client = TrelloClient::new(
        server.consumer_key().to_string(),
        server.consumer_secret().to_string(),
        auth,
    );

    // Build frontmatter if any metadata fields are provided
    let frontmatter = Frontmatter {
        parent: params.parent.clone(),
        card_type: params.card_type.clone(),
        weight: params.weight,
    };

    // Build description with frontmatter
    let description = if frontmatter.is_empty() {
        params.desc.clone()
    } else {
        Some(build_description(
            &frontmatter,
            params.desc.as_deref().unwrap_or(""),
        ))
    };

    // Convert due date/time to UTC
    let due_utc = convert_due_to_utc(params.due_date.as_deref(), params.due_time.as_deref())?;

    // Create card via Trello API
    let card = crate::trello::create_card(
        &client,
        &params.list_id,
        &params.name,
        description.as_deref(),
        params.labels.as_ref(),
        params.pos.as_deref(),
        params.start.as_deref(),
        due_utc.as_deref(),
    )
    .await
    .map_err(|e| internal_error(format!("Failed to create card: {}", e)))?;

    // Build board context for enriched payload
    let context = if let Some(board_config) = project_config.get_board(&card.id_board) {
        let lists = get_lists(&client, &card.id_board)
            .await
            .map_err(|e| internal_error(format!("Failed to fetch lists: {}", e)))?;
        Some(BoardContext::new(board_config.name.clone(), &lists))
    } else {
        None
    };

    // Auto-index the card with context
    let index_status = indexing::auto_index_card(&card, context.as_ref())
        .await
        .map_err(|e| internal_error(format!("Card created but indexing failed: {}", e)))?;

    // Build result
    let result = CreateCardResult {
        card: CardInfo {
            id: card.id.clone(),
            name: card.name.clone(),
            desc: card.desc.clone(),
            url: card.url.clone(),
            list_id: card.id_list.clone(),
        },
        indexing: index_status,
    };

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&result).map_err(|e| internal_error(e.to_string()))?,
    )]))
}

/// Update an existing card and re-index it
pub async fn update_card(
    server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: UpdateCardParams = serde_json::from_value(arguments)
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

    let client = TrelloClient::new(
        server.consumer_key().to_string(),
        server.consumer_secret().to_string(),
        auth,
    );

    // Check if we need to handle frontmatter (any metadata fields or desc provided)
    let has_frontmatter_updates =
        params.parent.is_some() || params.card_type.is_some() || params.weight.is_some();

    // Build the final description with merged frontmatter if needed
    let final_desc = if has_frontmatter_updates || params.desc.is_some() {
        // Fetch existing card to get current description
        let existing_card = get_card(&client, &params.card_id)
            .await
            .map_err(|e| internal_error(format!("Failed to fetch existing card: {}", e)))?;

        // Parse existing frontmatter
        let parsed = parse_frontmatter(&existing_card.desc);

        // Build new frontmatter from params
        let new_frontmatter = Frontmatter {
            parent: params.parent.clone(),
            card_type: params.card_type.clone(),
            weight: params.weight,
        };

        // Merge frontmatter (new values override existing)
        let merged_frontmatter = merge_frontmatter(&parsed.frontmatter, &new_frontmatter);

        // Determine the content: use new desc if provided, otherwise keep existing content
        let content = params.desc.as_deref().unwrap_or(&parsed.content);

        // Build the final description
        Some(build_description(&merged_frontmatter, content))
    } else {
        None
    };

    // Convert due date/time to UTC
    let due_utc = convert_due_to_utc(params.due_date.as_deref(), params.due_time.as_deref())?;

    // Update card via Trello API
    let card = crate::trello::update_card(
        &client,
        &params.card_id,
        params.name.as_deref(),
        final_desc.as_deref(),
        params.id_list.as_deref(),
        params.labels.as_ref(),
        params.start.as_deref(),
        due_utc.as_deref(),
        params.due_complete,
    )
    .await
    .map_err(|e| internal_error(format!("Failed to update card: {}", e)))?;

    // Build board context for enriched payload
    let context = if let Some(board_config) = project_config.get_board(&card.id_board) {
        let lists = get_lists(&client, &card.id_board)
            .await
            .map_err(|e| internal_error(format!("Failed to fetch lists: {}", e)))?;
        Some(BoardContext::new(board_config.name.clone(), &lists))
    } else {
        None
    };

    // Re-index the card with updated data and context
    let index_status = indexing::auto_index_card(&card, context.as_ref())
        .await
        .map_err(|e| internal_error(format!("Card updated but re-indexing failed: {}", e)))?;

    // Build result
    let result = UpdateCardResult {
        card: CardInfo {
            id: card.id.clone(),
            name: card.name.clone(),
            desc: card.desc.clone(),
            url: card.url.clone(),
            list_id: card.id_list.clone(),
        },
        indexing: index_status,
    };

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&result).map_err(|e| internal_error(e.to_string()))?,
    )]))
}

/// Move a card to a different list and update its index
pub async fn move_card(
    server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: MoveCardParams = serde_json::from_value(arguments)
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

    let client = TrelloClient::new(
        server.consumer_key().to_string(),
        server.consumer_secret().to_string(),
        auth,
    );

    // Move card by updating its list_id
    let card = crate::trello::update_card(
        &client,
        &params.card_id,
        None,
        None,
        Some(&params.list_id),
        None,
        None,
        None,
        None,
    )
    .await
    .map_err(|e| internal_error(format!("Failed to move card: {}", e)))?;

    // Build board context for enriched payload
    let context = if let Some(board_config) = project_config.get_board(&card.id_board) {
        let lists = get_lists(&client, &card.id_board)
            .await
            .map_err(|e| internal_error(format!("Failed to fetch lists: {}", e)))?;
        Some(BoardContext::new(board_config.name.clone(), &lists))
    } else {
        None
    };

    // Re-index with updated list metadata and context
    let index_status = indexing::auto_index_card(&card, context.as_ref())
        .await
        .map_err(|e| internal_error(format!("Card moved but re-indexing failed: {}", e)))?;

    // Build result
    let result = UpdateCardResult {
        card: CardInfo {
            id: card.id.clone(),
            name: card.name.clone(),
            desc: card.desc.clone(),
            url: card.url.clone(),
            list_id: card.id_list.clone(),
        },
        indexing: index_status,
    };

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&result).map_err(|e| internal_error(e.to_string()))?,
    )]))
}

/// Delete a card and remove it from the index
pub async fn delete_card(
    server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: DeleteCardParams = serde_json::from_value(arguments)
        .map_err(|e| invalid_params(format!("Invalid parameters: {}", e)))?;

    // Load credentials and create client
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

    // Delete card via Trello API
    crate::trello::delete_card(&client, &params.card_id)
        .await
        .map_err(|e| internal_error(format!("Failed to delete card: {}", e)))?;

    // Remove from vector index
    let removed = indexing::remove_card_from_index(&params.card_id)
        .await
        .unwrap_or(false);

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&serde_json::json!({
            "card_id": params.card_id,
            "deleted": true,
            "removed_from_index": removed,
        }))
        .map_err(|e| internal_error(e.to_string()))?,
    )]))
}

/// Parameters for marking a task as completed
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[schemars(
    title = "MarkTaskCompletedParams",
    description = "Parameters for marking a task as completed"
)]
pub struct MarkTaskCompletedParams {
    /// Card ID to mark as completed
    pub card_id: String,
}

/// Mark a task as completed by setting dueComplete=true
pub async fn mark_task_completed(
    server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: MarkTaskCompletedParams = serde_json::from_value(arguments)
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

    let client = TrelloClient::new(
        server.consumer_key().to_string(),
        server.consumer_secret().to_string(),
        auth,
    );

    // Mark due as complete
    let card = crate::trello::update_card(
        &client,
        &params.card_id,
        None,
        None,
        None,
        None,
        None,
        None,
        Some(true),
    )
    .await
    .map_err(|e| internal_error(format!("Failed to mark task completed: {}", e)))?;

    // Build board context for enriched payload
    let context = if let Some(board_config) = project_config.get_board(&card.id_board) {
        let lists = get_lists(&client, &card.id_board)
            .await
            .map_err(|e| internal_error(format!("Failed to fetch lists: {}", e)))?;
        Some(BoardContext::new(board_config.name.clone(), &lists))
    } else {
        None
    };

    // Re-index with updated status
    let index_status = indexing::auto_index_card(&card, context.as_ref())
        .await
        .map_err(|e| {
            internal_error(format!(
                "Task marked completed but re-indexing failed: {}",
                e
            ))
        })?;

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&serde_json::json!({
            "card_id": card.id,
            "name": card.name,
            "due_complete": true,
            "indexed": index_status.indexed,
        }))
        .map_err(|e| internal_error(e.to_string()))?,
    )]))
}
