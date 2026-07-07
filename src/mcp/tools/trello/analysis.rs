//! Trello analysis tools for MCP server
//!
//! These tools help analyze and validate card data, particularly frontmatter.

use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, Content};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use crate::config::ConfigManager;
use crate::datetime::{format_datetime_local, get_effective_tz};
use crate::mcp::server::TrelloMcpServer;
use crate::models::try_parse_frontmatter;
use crate::project_config::ProjectConfigManager;
use crate::trello::{TrelloClient, get_board_cards, get_lists};

use super::{CardStatus, derive_status_from_list, internal_error, invalid_request};

/// Parameters for validating frontmatter (optional board filter)
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ValidateFrontmatterParams {
    /// Optional board ID to validate only that board. If not provided, validates all boards.
    #[serde(default)]
    pub board_id: Option<String>,
}

/// A card issue found during validation
#[derive(Debug, Serialize)]
pub struct CardIssue {
    /// Card ID
    pub id: String,
    /// Error description
    pub error: String,
}

/// Per-board validation summary
#[derive(Debug, Serialize)]
pub struct BoardSummary {
    pub board_id: String,
    pub board_name: String,
    pub total: usize,
    pub valid: usize,
    pub invalid: usize,
    /// Cards without frontmatter (need to be classified)
    pub uncategorized: usize,
    /// Tasks without a parent
    pub orphan_tasks: usize,
    pub broken_refs: usize,
    /// IDs of uncategorized cards
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub uncategorized_ids: Vec<String>,
}

/// Overall validation summary
#[derive(Debug, Serialize)]
pub struct ValidationSummary {
    /// Total cards analyzed across all boards
    pub total: usize,
    /// Cards with valid frontmatter
    pub valid: usize,
    /// Cards with invalid frontmatter (syntax errors)
    pub invalid: usize,
    /// Cards without frontmatter (need to be classified)
    pub uncategorized: usize,
    /// Tasks without a parent
    pub orphan_tasks: usize,
    /// Cards with invalid parent references
    pub broken_refs: usize,
    /// Parents whose children weights sum > 100
    pub weight_errors: usize,
    /// Per-board breakdown
    pub boards: Vec<BoardSummary>,
}

/// Full validation result
#[derive(Debug, Serialize)]
pub struct ValidateFrontmatterResult {
    /// Summary statistics
    pub summary: ValidationSummary,
    /// Cards with issues (invalid syntax or broken refs)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<CardIssue>,
}

/// Validate frontmatter for all cards across all boards (or a specific board)
pub async fn validate_frontmatter(
    server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: ValidateFrontmatterParams =
        serde_json::from_value(arguments).unwrap_or(ValidateFrontmatterParams { board_id: None });

    // Load project config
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

    // Determine which boards to validate
    let boards_to_validate: Vec<(String, String)> = if let Some(board_id) = params.board_id {
        let board_name = project_config
            .get_board(&board_id)
            .map(|b| b.name.clone())
            .unwrap_or_else(|| "Unknown".to_string());
        vec![(board_id, board_name)]
    } else {
        project_config
            .boards
            .iter()
            .map(|b| (b.id.clone(), b.name.clone()))
            .collect()
    };

    // Collect all card IDs across all boards for cross-board parent validation
    let mut all_card_ids: HashSet<String> = HashSet::new();
    let mut cards_by_board: HashMap<String, Vec<crate::dto::Card>> = HashMap::new();

    // First pass: fetch all cards
    for (board_id, _) in &boards_to_validate {
        let cards = get_board_cards(&client, board_id).await.map_err(|e| {
            internal_error(format!(
                "Failed to fetch cards from board {}: {}",
                board_id, e
            ))
        })?;

        for card in &cards {
            all_card_ids.insert(card.id.clone());
        }
        cards_by_board.insert(board_id.clone(), cards);
    }

    // Second pass: validate all cards and build parent->children weight map
    let mut total_valid = 0;
    let mut total_invalid = 0;
    let mut total_uncategorized = 0;
    let mut total_orphan_tasks = 0;
    let mut total_broken_refs = 0;
    let mut total_weight_errors = 0;
    let mut board_summaries: Vec<BoardSummary> = Vec::new();
    let mut all_issues: Vec<CardIssue> = Vec::new();

    // Map of parent_id -> Vec<(child_id, weight)>
    let mut children_weights: HashMap<String, Vec<(String, u32)>> = HashMap::new();

    for (board_id, board_name) in &boards_to_validate {
        let cards = cards_by_board.get(board_id).unwrap();

        let mut valid_count = 0;
        let mut invalid_count = 0;
        let mut uncategorized_count = 0;
        let mut orphan_task_count = 0;
        let mut broken_ref_count = 0;
        let mut uncategorized_ids: Vec<String> = Vec::new();

        for card in cards {
            match try_parse_frontmatter(&card.desc) {
                Ok(Some(parsed)) => {
                    let fm = &parsed.frontmatter;

                    // Track child weights for parent validation
                    if let (Some(parent_id), Some(weight)) = (&fm.parent, fm.weight) {
                        children_weights
                            .entry(parent_id.clone())
                            .or_default()
                            .push((card.id.clone(), weight));
                    }

                    // Check if parent reference is valid (across all boards)
                    let broken_parent = fm.parent.as_ref().filter(|p| !all_card_ids.contains(*p));

                    if let Some(parent_id) = broken_parent {
                        broken_ref_count += 1;
                        all_issues.push(CardIssue {
                            id: card.id.clone(),
                            error: format!("Broken parent ref: {}", parent_id),
                        });
                    } else {
                        // Check if task is missing parent (only tasks require parents)
                        let is_task = fm.card_type.as_deref() == Some("task");
                        let missing_parent = is_task && fm.parent.is_none();

                        if missing_parent {
                            orphan_task_count += 1;
                            all_issues.push(CardIssue {
                                id: card.id.clone(),
                                error: "Task without parent".to_string(),
                            });
                        } else {
                            valid_count += 1;
                        }
                    }
                }
                Ok(None) => {
                    // No frontmatter = uncategorized
                    uncategorized_count += 1;
                    uncategorized_ids.push(card.id.clone());
                }
                Err(err) => {
                    invalid_count += 1;
                    all_issues.push(CardIssue {
                        id: card.id.clone(),
                        error: err.to_string(),
                    });
                }
            }
        }

        board_summaries.push(BoardSummary {
            board_id: board_id.clone(),
            board_name: board_name.clone(),
            total: cards.len(),
            valid: valid_count,
            invalid: invalid_count,
            uncategorized: uncategorized_count,
            orphan_tasks: orphan_task_count,
            broken_refs: broken_ref_count,
            uncategorized_ids,
        });

        total_valid += valid_count;
        total_invalid += invalid_count;
        total_uncategorized += uncategorized_count;
        total_orphan_tasks += orphan_task_count;
        total_broken_refs += broken_ref_count;
    }

    // Third pass: validate children weight sums (must be <= 100)
    for (parent_id, children) in &children_weights {
        let total_weight: u32 = children.iter().map(|(_, w)| w).sum();
        if total_weight > 100 {
            total_weight_errors += 1;
            all_issues.push(CardIssue {
                id: parent_id.clone(),
                error: format!("Children weights sum to {} (max 100)", total_weight),
            });
        }
    }

    let total = total_valid + total_invalid + total_uncategorized + total_orphan_tasks;

    let result = ValidateFrontmatterResult {
        summary: ValidationSummary {
            total,
            valid: total_valid,
            invalid: total_invalid,
            uncategorized: total_uncategorized,
            orphan_tasks: total_orphan_tasks,
            broken_refs: total_broken_refs,
            weight_errors: total_weight_errors,
            boards: board_summaries,
        },
        issues: all_issues,
    };

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&result).map_err(|e| internal_error(e.to_string()))?,
    )]))
}

// ===== Card Tree =====

/// Parameters for getting a card's subtree
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct GetCardTreeParams {
    /// Card ID to get the tree for (typically an epic)
    pub card_id: String,
}

/// A node in the card tree
#[derive(Debug, Serialize)]
pub struct CardTreeNode {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_type: Option<String>,
    /// Start date (local time with UTC, e.g., "2025-01-15 17:00 PST (01:00 UTC)")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    /// Due date (local time with UTC, e.g., "2025-01-20 17:00 PST (01:00 UTC)")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    /// Whether the due date is marked complete
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_complete: Option<bool>,
    /// List name (e.g., "In Progress", "Done!")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list_name: Option<String>,
    /// Status derived from list name
    pub status: CardStatus,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<CardTreeNode>,
}

/// Result of getting a card tree
#[derive(Debug, Serialize)]
pub struct GetCardTreeResult {
    pub tree: CardTreeNode,
    /// Total number of cards in the tree (including root)
    pub total_cards: usize,
}

/// Get a card and all its descendants as a tree
pub async fn get_card_tree(
    server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    let params: GetCardTreeParams = serde_json::from_value(arguments)
        .map_err(|e| super::invalid_params(format!("Invalid parameters: {}", e)))?;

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

    // First, get the root card to find its board
    let root_card = crate::trello::get_card(&client, &params.card_id)
        .await
        .map_err(|e| internal_error(format!("Failed to fetch card: {}", e)))?;

    // Fetch lists to build list_id -> list_name map for status derivation
    let lists = get_lists(&client, &root_card.id_board)
        .await
        .map_err(|e| internal_error(format!("Failed to fetch lists: {}", e)))?;

    let list_map: HashMap<String, String> = lists
        .iter()
        .map(|l| (l.id.clone(), l.name.clone()))
        .collect();

    // Fetch all cards from the board
    let cards = get_board_cards(&client, &root_card.id_board)
        .await
        .map_err(|e| internal_error(format!("Failed to fetch board cards: {}", e)))?;

    // Build parent -> children map
    let mut children_map: HashMap<String, Vec<&crate::dto::Card>> = HashMap::new();
    let mut card_map: HashMap<&str, &crate::dto::Card> = HashMap::new();

    for card in &cards {
        card_map.insert(&card.id, card);

        // Parse frontmatter to get parent
        if let Ok(Some(parsed)) = try_parse_frontmatter(&card.desc)
            && let Some(parent_id) = parsed.frontmatter.parent
        {
            children_map.entry(parent_id).or_default().push(card);
        }
    }

    // Get effective timezone for date formatting
    let tz = get_effective_tz();

    // Recursively build tree
    fn build_tree(
        card_id: &str,
        card_map: &HashMap<&str, &crate::dto::Card>,
        children_map: &HashMap<String, Vec<&crate::dto::Card>>,
        list_map: &HashMap<String, String>,
        tz: &chrono_tz::Tz,
    ) -> Option<CardTreeNode> {
        let card = card_map.get(card_id)?;

        // Get card type from frontmatter
        let card_type = try_parse_frontmatter(&card.desc)
            .ok()
            .flatten()
            .and_then(|parsed| parsed.frontmatter.card_type);

        // Get list name and derive status
        let list_name = list_map.get(&card.id_list).cloned();
        let status = derive_status_from_list(list_name.as_deref().unwrap_or(""));

        // Format dates with local time + UTC
        let start = card.start.as_ref().map(|s| format_datetime_local(s, tz));
        let due = card.due.as_ref().map(|d| format_datetime_local(d, tz));

        let children: Vec<CardTreeNode> = children_map
            .get(card_id)
            .map(|kids| {
                kids.iter()
                    .filter_map(|c| build_tree(&c.id, card_map, children_map, list_map, tz))
                    .collect()
            })
            .unwrap_or_default();

        Some(CardTreeNode {
            id: card.id.clone(),
            name: card.name.clone(),
            card_type,
            start,
            due,
            due_complete: card.due_complete,
            list_name,
            status,
            children,
        })
    }

    let tree = build_tree(&params.card_id, &card_map, &children_map, &list_map, &tz)
        .ok_or_else(|| internal_error("Card not found in board"))?;

    // Count total cards
    fn count_nodes(node: &CardTreeNode) -> usize {
        1 + node.children.iter().map(count_nodes).sum::<usize>()
    }

    let result = GetCardTreeResult {
        total_cards: count_nodes(&tree),
        tree,
    };

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&result).map_err(|e| internal_error(e.to_string()))?,
    )]))
}
