//! MCP server implementation

use color_eyre::Result;
use rmcp::{
    ErrorData as McpError,
    handler::server::{ServerHandler, router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, Implementation, ProtocolVersion, ServerCapabilities, ServerInfo},
    tool, tool_handler, tool_router,
};

use crate::config::ConfigManager;
use crate::project_config::{CollectionChangeInfo, ProjectConfigManager, check_config_changes};
use crate::version;

use super::logging::log_tool_call;
use super::tools::documentation;
use super::tools::trello;

/// Trellis MCP Server
///
/// This server provides AI assistants with access to Trello through a vector-first architecture.
/// Write operations go directly to Trello and trigger auto-indexing, while read operations
/// use semantic search through the vector database.
#[derive(Clone)]
pub struct TrelloMcpServer {
    consumer_key: String,
    consumer_secret: String,
    tool_router: ToolRouter<TrelloMcpServer>,
}

impl TrelloMcpServer {
    /// Create a new Trellis MCP server
    pub fn new() -> Result<Self> {
        tracing::info!("Initializing Trellis MCP server");

        let config_manager = ConfigManager::new()?;
        tracing::debug!("Configuration manager created");

        let consumer_key = config_manager.get_consumer_key()?.ok_or_else(|| {
            tracing::error!("Consumer key not configured");
            color_eyre::eyre::eyre!("Consumer key not configured")
        })?;

        let consumer_secret = config_manager.get_consumer_secret()?.ok_or_else(|| {
            tracing::error!("Consumer secret not configured");
            color_eyre::eyre::eyre!("Consumer secret not configured")
        })?;

        tracing::debug!("API credentials loaded successfully");

        // Check for config changes on startup
        if let Err(e) = Self::check_config_changes_on_startup() {
            tracing::warn!(error = %e, "Could not check config changes");
            eprintln!("[Trellis] Warning: Could not check config changes: {}", e);
        }

        tracing::info!("Trellis MCP server initialized successfully");

        Ok(Self {
            consumer_key,
            consumer_secret,
            tool_router: Self::tool_router(),
        })
    }

    /// Check for version compatibility and embedding configuration changes on startup
    fn check_config_changes_on_startup() -> Result<()> {
        tracing::debug!("Checking for version compatibility and configuration changes");

        let project_config_manager = match ProjectConfigManager::new() {
            Ok(mgr) => mgr,
            Err(_) => {
                tracing::debug!("No project config manager available");
                return Ok(());
            }
        };

        let project_config = match project_config_manager.load() {
            Ok(cfg) => {
                tracing::debug!(
                    project_name = %cfg.name,
                    boards_count = cfg.boards.len(),
                    "Project configuration loaded"
                );
                cfg
            }
            Err(_) => {
                tracing::debug!("No project configuration found");
                return Ok(());
            }
        };

        let mut db = Box::<dyn crate::vectordb::VectorDB>::try_from(&project_config)?;
        tracing::debug!("Vector database initialized");

        // Check version compatibility
        if version::needs_database_recreation()? {
            db.reset()?;
            tracing::info!("Vector database reset due to version change");
            eprintln!(
                "[Trellis] Database schema version changed. Vector database has been reset."
            );
            eprintln!("[Trellis] Run 'index_project' to re-index your cards.");
            version::write_current_version()?;
        }

        let changes = check_config_changes(&project_config, db.as_mut())?;

        if !changes.is_empty() {
            tracing::info!(
                change_count = changes.len(),
                "Embedding configuration changes detected"
            );
            Self::log_config_changes(&changes);
        } else {
            tracing::debug!("No embedding configuration changes detected");
        }

        Ok(())
    }

    /// Log configuration changes to stderr
    fn log_config_changes(changes: &[CollectionChangeInfo]) {
        eprintln!("[Trellis] Embedding configuration changes detected:");
        for change in changes {
            if change.is_new {
                eprintln!(
                    "  - Collection '{}': New collection, needs initial indexing",
                    change.name
                );
            } else {
                eprintln!(
                    "  - Collection '{}': Config hash changed, flagged for re-indexing",
                    change.name
                );
                eprintln!("    Old hash: {}...", &change.old_hash[..16]);
                eprintln!("    New hash: {}...", &change.new_hash[..16]);
            }
        }
        eprintln!("[Trellis] Run 'index_project' to update the vector index.");
    }

    /// Get the consumer key
    pub fn consumer_key(&self) -> &str {
        &self.consumer_key
    }

    /// Get the consumer secret
    pub fn consumer_secret(&self) -> &str {
        &self.consumer_secret
    }
}

#[tool_router]
impl TrelloMcpServer {
    // ===== Write Operations =====

    /// Create a new card in a Trello list. The card will be automatically indexed for semantic search.
    /// Use parent, card_type, and weight parameters to set hierarchy metadata - do NOT add frontmatter manually to desc.
    #[tool(
        description = "Create a new card in a Trello list with automatic indexing. Use parent/card_type/weight params for hierarchy - do NOT add YAML frontmatter to desc."
    )]
    async fn create_card(
        &self,
        Parameters(params): Parameters<trello::write::CreateCardParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("create_card", &params_value, || async {
            trello::write::create_card(self, params_value.clone()).await
        })
        .await
    }

    /// Update an existing card's title, description, labels, or list. Changes will be automatically re-indexed.
    /// Use parent, card_type, and weight parameters to update hierarchy metadata - do NOT add frontmatter manually to desc.
    #[tool(
        description = "Update an existing card with automatic re-indexing. Use parent/card_type/weight params for hierarchy - do NOT add YAML frontmatter to desc."
    )]
    async fn update_card(
        &self,
        Parameters(params): Parameters<trello::write::UpdateCardParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("update_card", &params_value, || async {
            trello::write::update_card(self, params_value.clone()).await
        })
        .await
    }

    /// Move a card to a different list. The card's index will be updated with new list metadata.
    #[tool(description = "Move a card to a different list with index update")]
    async fn move_card(
        &self,
        Parameters(params): Parameters<trello::write::MoveCardParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("move_card", &params_value, || async {
            trello::write::move_card(self, params_value.clone()).await
        })
        .await
    }

    /// Delete a card from Trello and remove it from the index.
    #[tool(description = "Delete a card from Trello and remove it from the vector index")]
    async fn delete_card(
        &self,
        Parameters(params): Parameters<trello::write::DeleteCardParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("delete_card", &params_value, || async {
            trello::write::delete_card(self, params_value.clone()).await
        })
        .await
    }

    /// Mark a task as completed by setting dueComplete=true.
    /// This is a convenience function - equivalent to update_card with due_complete=true.
    #[tool(description = "Mark a task as completed by setting its due date as complete")]
    async fn mark_task_completed(
        &self,
        Parameters(params): Parameters<trello::write::MarkTaskCompletedParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("mark_task_completed", &params_value, || async {
            trello::write::mark_task_completed(self, params_value.clone()).await
        })
        .await
    }

    // ===== Search Operations =====

    /// Search cards within a specific board using semantic search or filters.
    /// Query is optional - if not provided, returns all cards matching the filters.
    /// Supports filtering by card type (epic, feature, task, chore, docs) and status (completed, in-progress, planned).
    /// Returns minimal card information (id, title, type, status, score) to reduce context usage.
    /// To get full card details, use get_card_by_id.
    ///
    /// Examples:
    /// - Semantic search: {"query": "authentication bugs", "board_id": "abc123"}
    /// - Get all cards: {"board_id": "abc123", "limit": 50}
    /// - Filter by type: {"board_id": "abc123", "type": "task"}
    /// - Filter by status: {"board_id": "abc123", "filter_status": "in-progress"}
    /// - Combined: {"board_id": "abc123", "type": "feature", "filter_status": "planned"}
    #[tool(
        description = "Search cards semantically within a specific board. Requires board_id parameter. Query is optional - omit to list all cards. Filter by type (epic/feature/task/chore/docs) and filter_status (completed/in-progress/planned). Returns card IDs, titles, type, and status. Use get_card_by_id for full details."
    )]
    async fn search_cards(
        &self,
        Parameters(params): Parameters<trello::search::SearchCardsParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("search_cards", &params_value, || async {
            trello::search::search_cards(self, params_value.clone()).await
        })
        .await
    }

    /// Get full details of a specific card by ID from the vector index.
    /// This returns the complete card information including description, labels, list name, board name, and URL.
    /// Use this after search_cards to get full details of cards you're interested in.
    #[tool(
        description = "Get full details of a specific card by ID from the index. Returns complete card metadata including description, labels, list, and board information."
    )]
    async fn get_card_by_id(
        &self,
        Parameters(params): Parameters<trello::search::GetCardByIdParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("get_card_by_id", &params_value, || async {
            trello::search::get_card_by_id(self, params_value.clone()).await
        })
        .await
    }

    /// Get multiple cards by their IDs in a single call.
    /// More efficient than calling get_card_by_id multiple times.
    /// Returns found cards and lists any IDs that were not found.
    #[tool(
        description = "Get full details of multiple cards by their IDs. Returns array of cards and lists any not found."
    )]
    async fn get_cards_by_ids(
        &self,
        Parameters(params): Parameters<trello::search::GetCardsByIdsParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("get_cards_by_ids", &params_value, || async {
            trello::search::get_cards_by_ids(self, params_value.clone()).await
        })
        .await
    }

    // ===== Project Management =====

    /// Index all cards from the configured project boards (or a specific board)
    #[tool(
        description = "Index all cards from the configured project board. Optionally specify board_id to index only that board."
    )]
    async fn index_project(
        &self,
        Parameters(params): Parameters<trello::index::IndexProjectParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("index_project", &params_value, || async {
            trello::index::index_project(self, params_value.clone()).await
        })
        .await
    }

    /// Show status of indexed cards for the current project
    #[tool(description = "Show indexing status for the current project")]
    async fn get_project_status(&self) -> Result<CallToolResult, McpError> {
        log_tool_call("get_project_status", &serde_json::Value::Null, || async {
            trello::index::get_project_status(self, serde_json::Value::Null).await
        })
        .await
    }

    /// Manually re-index a specific card by ID
    #[tool(description = "Manually re-index a specific card")]
    async fn reindex_card(
        &self,
        Parameters(params): Parameters<trello::index::ReindexCardParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("reindex_card", &params_value, || async {
            trello::index::reindex_card(self, params_value.clone()).await
        })
        .await
    }

    // ===== Discovery =====

    /// List all available Trello workspaces
    #[tool(description = "List all available Trello workspaces")]
    async fn list_workspaces(&self) -> Result<CallToolResult, McpError> {
        log_tool_call("list_workspaces", &serde_json::Value::Null, || async {
            trello::discovery::list_workspaces(self, serde_json::Value::Null).await
        })
        .await
    }

    /// List boards within a specific workspace
    #[tool(description = "List boards within a workspace")]
    async fn list_boards(
        &self,
        Parameters(params): Parameters<trello::discovery::ListBoardsParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("list_boards", &params_value, || async {
            trello::discovery::list_boards(self, params_value.clone()).await
        })
        .await
    }

    /// List lists within a specific board
    #[tool(description = "List lists within a board")]
    async fn list_lists(
        &self,
        Parameters(params): Parameters<trello::discovery::ListListsParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("list_lists", &params_value, || async {
            trello::discovery::list_lists(self, params_value.clone()).await
        })
        .await
    }

    /// Get the current project board information from trello-project.toml configuration
    #[tool(description = "Get the current project board from configuration")]
    async fn get_project_board(&self) -> Result<CallToolResult, McpError> {
        log_tool_call("get_project_board", &serde_json::Value::Null, || async {
            trello::discovery::get_project_board(self, serde_json::Value::Null).await
        })
        .await
    }

    /// Get comprehensive context about the project including all configured boards.
    /// This is the RECOMMENDED tool to use at the start of any workflow to discover available boards.
    /// Returns: project info and board summaries (id, name, description, url) for ALL configured boards.
    /// Use get_board_context(board_id) to get full details (lists, labels) for a specific board.
    #[tool(
        description = "Get project context with all board summaries. USE THIS FIRST to discover available boards. Then use get_board_context(board_id) for full board details."
    )]
    async fn get_project_context(&self) -> Result<CallToolResult, McpError> {
        log_tool_call("get_project_context", &serde_json::Value::Null, || async {
            trello::discovery::get_project_context(self, serde_json::Value::Null).await
        })
        .await
    }

    /// Get full context for a specific board including all lists and labels.
    /// Use this after get_project_context to get detailed information for a board you want to work with.
    /// Returns: board details, all lists (with IDs and positions), and all labels (with IDs and colors).
    #[tool(
        description = "Get full board context including lists and labels. Use after get_project_context to get details for a specific board."
    )]
    async fn get_board_context(
        &self,
        Parameters(params): Parameters<trello::discovery::GetBoardContextParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("get_board_context", &params_value, || async {
            trello::discovery::get_board_context(self, params_value.clone()).await
        })
        .await
    }

    // ===== Documentation Tools =====

    /// Index documentation files from the specified path using glob patterns.
    /// Documents are parsed for front matter (YAML/TOML) and indexed with their metadata.
    #[tool(description = "Index documentation files into the vector database for semantic search")]
    async fn index_documentation(
        &self,
        Parameters(params): Parameters<documentation::index::IndexDocumentationParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("index_documentation", &params_value, || async {
            documentation::index::index_documentation(self, params_value.clone()).await
        })
        .await
    }

    /// Search indexed documentation using semantic search with natural language queries.
    /// Returns minimal document information (id, title, score) to reduce context usage.
    /// Use get_document to fetch full content of specific documents.
    #[tool(
        description = "Search documentation semantically using natural language. Returns document IDs and titles. Use get_document to retrieve full content."
    )]
    async fn search_documentation(
        &self,
        Parameters(params): Parameters<documentation::search::SearchDocumentationParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("search_documentation", &params_value, || async {
            documentation::search::search_documentation(self, params_value.clone()).await
        })
        .await
    }

    /// Get full details of a specific document by ID from the vector index.
    /// Returns complete document content and metadata including title, description, tags, and content.
    #[tool(
        description = "Get full details of a document by ID. Returns complete content and metadata."
    )]
    async fn get_document(
        &self,
        Parameters(params): Parameters<documentation::search::GetDocumentParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("get_document", &params_value, || async {
            documentation::search::get_document(self, params_value.clone()).await
        })
        .await
    }

    /// Check which collections need re-indexing due to configuration changes.
    /// Returns status for all collections including whether they need re-indexing and why.
    #[tool(
        description = "Check which collections need re-indexing due to configuration changes. Returns status for all collections."
    )]
    async fn check_reindex_status(&self) -> Result<CallToolResult, McpError> {
        log_tool_call("check_reindex_status", &serde_json::Value::Null, || async {
            documentation::status::check_reindex_status(self, serde_json::Value::Null).await
        })
        .await
    }

    // ===== Analysis Tools =====

    /// Validate frontmatter in card descriptions across all boards or a specific board.
    /// Reports cards with invalid YAML syntax, missing parent references, and orphan cards.
    /// Use this to identify cards that need fixing before generating roadmaps.
    #[tool(
        description = "Validate frontmatter in card descriptions. Reports syntax errors, broken parent references, and orphan cards. Validates all boards by default, or specify board_id for a single board."
    )]
    async fn validate_frontmatter(
        &self,
        Parameters(params): Parameters<trello::analysis::ValidateFrontmatterParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("validate_frontmatter", &params_value, || async {
            trello::analysis::validate_frontmatter(self, params_value.clone()).await
        })
        .await
    }

    /// Get a card and all its descendants as a tree structure.
    /// Useful for visualizing epic/feature/task hierarchy.
    #[tool(
        description = "Get a card's subtree showing all descendants. Pass an epic ID to see its features and tasks."
    )]
    async fn get_card_tree(
        &self,
        Parameters(params): Parameters<trello::analysis::GetCardTreeParams>,
    ) -> Result<CallToolResult, McpError> {
        let params_value = serde_json::to_value(&params).unwrap();
        log_tool_call("get_card_tree", &params_value, || async {
            trello::analysis::get_card_tree(self, params_value.clone()).await
        })
        .await
    }
}

#[tool_handler]
impl ServerHandler for TrelloMcpServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo {
            protocol_version: ProtocolVersion::V_2024_11_05,
            capabilities: ServerCapabilities::builder().enable_tools().build(),
            server_info: Implementation::from_build_env(),
            instructions: Some(
                r#"Trellis MCP Server - Semantic search and management for Trello cards.

## Workflow

1. **get_project_context** - Discover all boards (returns id, name, description for each)
2. **get_board_context(board_id)** - Get lists and labels for a specific board
3. **search_cards(board_id, ...)** - Find cards by meaning or filters, then get_card_by_id for details

## Using search_cards

search_cards supports both semantic search and filtering. Query is optional.

**Semantic search** (with query):
- {"query": "authentication bugs", "board_id": "abc123"}
- {"query": "performance improvements", "board_id": "abc123"}

**List all cards** (no query):
- {"board_id": "abc123", "limit": 50}

**Filter by type** (epic, feature, task, chore, docs):
- {"board_id": "abc123", "type": "task"}
- {"board_id": "abc123", "type": "feature", "filter_status": "in-progress"}

**Filter by status** (completed, in-progress, planned):
- {"board_id": "abc123", "filter_status": "planned"}

For finding specific cards by ID, use get_card_by_id(card_id) directly.
For retrieving multiple cards at once, use get_cards_by_ids(card_ids) for batch lookups."#
                    .to_string(),
            ),
        }
    }
}
