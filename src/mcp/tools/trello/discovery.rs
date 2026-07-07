//! Trello discovery tools for MCP server
//!
//! These tools help AI assistants navigate Trello structure (workspaces, boards, lists).
//! They return minimal metadata only - no card content.

use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, Content};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::config::ConfigManager;
use crate::mcp::server::TrelloMcpServer;
use crate::project_config::ProjectConfigManager;
use crate::trello::TrelloClient;

use super::{internal_error, invalid_params, invalid_request};

/// Parameters for listing boards
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ListBoardsParams {
    /// Workspace ID to list boards from
    pub workspace_id: String,
}

/// Parameters for listing lists
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ListListsParams {
    /// Board ID to list lists from
    pub board_id: String,
}

/// Parameters for getting board context
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct GetBoardContextParams {
    /// Board ID to get full context for
    pub board_id: String,
}

/// List all workspaces
pub async fn list_workspaces(
    server: &TrelloMcpServer,
    _arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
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

    // Fetch workspaces
    let workspaces = crate::trello::get_workspaces(&client)
        .await
        .map_err(|e| internal_error(format!("Failed to fetch workspaces: {}", e)))?;

    // Return minimal metadata only
    let metadata: Vec<_> = workspaces
        .iter()
        .map(|w| {
            serde_json::json!({
                "id": w.id,
                "name": w.name,
                "display_name": w.display_name,
            })
        })
        .collect();

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&metadata).map_err(|e| internal_error(e.to_string()))?,
    )]))
}

/// List boards in a workspace
pub async fn list_boards(
    server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: ListBoardsParams = serde_json::from_value(arguments)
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

    // Fetch boards
    let boards = crate::trello::get_boards(&client, &params.workspace_id)
        .await
        .map_err(|e| internal_error(format!("Failed to fetch boards: {}", e)))?;

    // Return minimal metadata only
    let metadata: Vec<_> = boards
        .iter()
        .map(|b| {
            serde_json::json!({
                "id": b.id,
                "name": b.name,
                "closed": b.closed,
            })
        })
        .collect();

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&metadata).map_err(|e| internal_error(e.to_string()))?,
    )]))
}

/// List lists in a board
pub async fn list_lists(
    server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: ListListsParams = serde_json::from_value(arguments)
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

    // Fetch lists
    let lists = crate::trello::get_lists(&client, &params.board_id)
        .await
        .map_err(|e| internal_error(format!("Failed to fetch lists: {}", e)))?;

    // Return minimal metadata only
    let metadata: Vec<_> = lists
        .iter()
        .map(|l| {
            serde_json::json!({
                "id": l.id,
                "name": l.name,
                "closed": l.closed,
                "pos": l.pos,
            })
        })
        .collect();

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&metadata).map_err(|e| internal_error(e.to_string()))?,
    )]))
}

/// Get the current project board information from trello-project.toml
pub async fn get_project_board(
    server: &TrelloMcpServer,
    _arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Load project configuration
    let project_manager = ProjectConfigManager::new().map_err(|e| internal_error(e.to_string()))?;

    let project_config = project_manager
        .load()
        .map_err(|e| invalid_request(format!(
            "Failed to load project configuration: {}. Make sure trello-project.toml exists in the current directory.",
            e
        )))?;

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

    // Fetch the board details from Trello
    // TODO: Support multi-board - return summary of all boards
    let board = crate::trello::get_board(&client, project_config.first_board_id())
        .await
        .map_err(|e| internal_error(format!("Failed to fetch board: {}", e)))?;

    // Return board metadata along with project configuration details
    let response = serde_json::json!({
        "project_name": project_config.name,
        "project_description": project_config.description,
        "board": {
            "id": board.id,
            "name": board.name,
            "url": board.url,
            "closed": board.closed,
        }
    });

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&response).map_err(|e| internal_error(e.to_string()))?,
    )]))
}

/// Get comprehensive context about the project including all configured boards
/// This is the primary tool agents should use to understand available boards before performing operations
/// Returns board summaries (id, name, description) for all boards - use get_board_context for full details
pub async fn get_project_context(
    server: &TrelloMcpServer,
    _arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Load project configuration
    let project_manager = ProjectConfigManager::new().map_err(|e| internal_error(e.to_string()))?;

    let project_config = project_manager
        .load()
        .map_err(|e| invalid_request(format!(
            "Failed to load project configuration: {}. Make sure trello-project.toml exists in the current directory.",
            e
        )))?;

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

    // Fetch all configured boards
    let configured_boards = project_config.get_boards();
    let mut board_summaries = Vec::new();

    for board_config in configured_boards {
        match crate::trello::get_board(&client, &board_config.id).await {
            Ok(board) => {
                board_summaries.push(serde_json::json!({
                    "id": board.id,
                    "name": board.name,
                    "description": board.desc,
                    "url": board.url,
                    "closed": board.closed,
                }));
            }
            Err(e) => {
                // Include error info but don't fail completely
                board_summaries.push(serde_json::json!({
                    "id": board_config.id,
                    "name": board_config.name.clone(),
                    "error": format!("Failed to fetch board: {}", e),
                }));
            }
        }
    }

    // Build response with all board summaries
    let response = serde_json::json!({
        "project": {
            "name": project_config.name,
            "description": project_config.description,
        },
        "boards": board_summaries,
        "hint": "Use get_board_context(board_id) to get full details (lists, labels) for a specific board"
    });

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&response).map_err(|e| internal_error(e.to_string()))?,
    )]))
}

/// Get full context for a specific board including lists and labels
/// This complements get_project_context which returns board summaries
pub async fn get_board_context(
    server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: GetBoardContextParams = serde_json::from_value(arguments)
        .map_err(|e| invalid_params(format!("Invalid parameters: {}", e)))?;

    // Load project configuration to validate board_id
    let project_manager = ProjectConfigManager::new().map_err(|e| internal_error(e.to_string()))?;

    let project_config = project_manager
        .load()
        .map_err(|e| invalid_request(format!(
            "Failed to load project configuration: {}. Make sure trello-project.toml exists in the current directory.",
            e
        )))?;

    // Verify board_id is configured in the project
    if project_config.get_board(&params.board_id).is_none() {
        return Err(invalid_request(format!(
            "Board '{}' is not configured in this project. Use get_project_context to see available boards.",
            params.board_id
        )));
    }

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

    // Fetch board details
    let board = crate::trello::get_board(&client, &params.board_id)
        .await
        .map_err(|e| internal_error(format!("Failed to fetch board: {}", e)))?;

    // Fetch lists
    let lists = crate::trello::get_lists(&client, &params.board_id)
        .await
        .map_err(|e| internal_error(format!("Failed to fetch lists: {}", e)))?;

    // Fetch labels
    let labels = crate::trello::get_board_labels(&client, &params.board_id)
        .await
        .map_err(|e| internal_error(format!("Failed to fetch labels: {}", e)))?;

    // Format lists metadata
    let lists_metadata: Vec<_> = lists
        .iter()
        .map(|l| {
            serde_json::json!({
                "id": l.id,
                "name": l.name,
                "closed": l.closed,
                "pos": l.pos,
            })
        })
        .collect();

    // Format labels metadata
    let labels_metadata: Vec<_> = labels
        .iter()
        .map(|l| {
            serde_json::json!({
                "id": l.id,
                "name": l.name,
                "color": l.color,
            })
        })
        .collect();

    // Build comprehensive response
    let response = serde_json::json!({
        "board": {
            "id": board.id,
            "name": board.name,
            "description": board.desc,
            "url": board.url,
            "closed": board.closed,
        },
        "lists": lists_metadata,
        "labels": labels_metadata,
    });

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&response).map_err(|e| internal_error(e.to_string()))?,
    )]))
}
