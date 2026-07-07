mod auth;
mod boards;
mod card;
mod config;
mod lists;
mod project;
mod widgets;
mod workspaces;

use crate::tui;

use clap::{Parser, Subcommand, ValueEnum};
use color_eyre::Result;

use crate::config::AppConfig;

#[derive(Debug, Clone, ValueEnum)]
pub enum OutputFormat {
    Table,
    Json,
    Yaml,
}

#[derive(Parser)]
#[command(name = "trellis")]
#[command(version)]
#[command(about = "A CLI tool for interacting with Trello", long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Configure Trello API credentials
    Config {
        /// Consumer key
        consumer_key: String,
        /// Consumer secret
        consumer_secret: String,
    },
    /// Authenticate with Trello
    Auth,
    /// Get all Trello workspaces
    Workspaces {
        /// Output format (table or json)
        #[arg(short, long, value_enum, default_value = "table")]
        format: OutputFormat,
    },
    /// Get boards within a workspace
    Boards {
        /// Workspace ID
        workspace_id: String,
        /// Output format (table or json)
        #[arg(short, long, value_enum, default_value = "table")]
        format: OutputFormat,
    },
    /// Get lists within a board
    Lists {
        /// Board ID
        board_id: String,
        /// Output format (table or json)
        #[arg(short, long, value_enum, default_value = "table")]
        format: OutputFormat,
    },
    /// Card operations (get, list/search)
    Card {
        #[command(subcommand)]
        command: CardCommands,
    },
    /// Project management commands
    Project {
        #[command(subcommand)]
        command: ProjectCommands,
    },
    /// Start MCP (Model Context Protocol) server
    Mcp {
        /// Transport type (stdio or http)
        #[arg(short, long, value_enum, default_value = "stdio")]
        transport: crate::mcp::TransportType,
        /// Port for HTTP transport
        #[arg(short, long, default_value = "3000")]
        port: u16,
    },
}

#[derive(Subcommand)]
enum ProjectCommands {
    /// Index all cards from the board specified in trello-project.toml
    Index {
        /// Index only a specific board by ID (can be specified multiple times)
        #[arg(short, long)]
        board: Vec<String>,
    },
    /// Show status of indexed cards
    Status,
    /// Generate a roadmap from card hierarchy
    Roadmap {
        /// Output format (json or yaml, table not supported)
        #[arg(short, long, value_enum, default_value = "yaml")]
        format: OutputFormat,
        /// Output file path (prints to stdout if not specified)
        #[arg(short, long)]
        output: Option<String>,
    },
}

#[derive(Subcommand)]
enum CardCommands {
    /// Get detailed information about a card by ID
    Get {
        /// Card ID
        card_id: String,
        /// Output format
        #[arg(short, long, value_enum, default_value = "json")]
        format: OutputFormat,
    },
    /// List/search cards across project boards
    List {
        /// Search query (substring match)
        #[arg(short, long)]
        query: Option<String>,
        /// Filter by board ID (default: all project boards)
        #[arg(short, long)]
        board: Option<String>,
        /// Filter by list ID
        #[arg(short = 'L', long)]
        list: Option<String>,
        /// Filter by card type (epic, feature, task, chore, docs)
        #[arg(short = 't', long)]
        card_type: Option<String>,
        /// Filter by status (completed, in-progress, planned)
        #[arg(short, long)]
        status: Option<String>,
        /// Maximum number of results (omit for all)
        #[arg(short = 'n', long)]
        limit: Option<usize>,
        /// Output format
        #[arg(short, long, value_enum, default_value = "table")]
        format: OutputFormat,
    },
}

impl Default for Cli {
    fn default() -> Self {
        Self::new()
    }
}

impl Cli {
    pub fn new() -> Self {
        Self::parse()
    }

    pub async fn run(&self, config: Option<&AppConfig>) -> Result<()> {
        match &self.command {
            None => {
                let config = config.ok_or_else(|| {
                    color_eyre::eyre::eyre!(
                        "API credentials not configured. Run: trello config <key> <secret>"
                    )
                })?;
                tui::handle_tui(config).await
            }
            Some(Commands::Config {
                consumer_key,
                consumer_secret,
            }) => config::handle_config(consumer_key, consumer_secret).await,
            Some(Commands::Auth) => {
                let config = config.ok_or_else(|| {
                    color_eyre::eyre::eyre!(
                        "API credentials not configured. Run: trello config <key> <secret>"
                    )
                })?;
                auth::handle_auth(config).await
            }
            Some(Commands::Workspaces { format }) => {
                let config = config.ok_or_else(|| {
                    color_eyre::eyre::eyre!(
                        "API credentials not configured. Run: trello config <key> <secret>"
                    )
                })?;
                workspaces::handle_workspaces(config, format).await
            }
            Some(Commands::Boards {
                workspace_id,
                format,
            }) => {
                let config = config.ok_or_else(|| {
                    color_eyre::eyre::eyre!(
                        "API credentials not configured. Run: trello config <key> <secret>"
                    )
                })?;
                boards::handle_boards(config, workspace_id, format).await
            }
            Some(Commands::Lists { board_id, format }) => {
                let config = config.ok_or_else(|| {
                    color_eyre::eyre::eyre!(
                        "API credentials not configured. Run: trello config <key> <secret>"
                    )
                })?;
                lists::handle_lists(config, board_id, format).await
            }
            Some(Commands::Card { command }) => {
                let config = config.ok_or_else(|| {
                    color_eyre::eyre::eyre!(
                        "API credentials not configured. Run: trello config <key> <secret>"
                    )
                })?;
                match command {
                    CardCommands::Get { card_id, format } => {
                        card::handle_card_get(config, card_id, format).await
                    }
                    CardCommands::List {
                        query,
                        board,
                        list,
                        card_type,
                        status,
                        limit,
                        format,
                    } => {
                        let filters = card::CardListFilters {
                            query: query.as_deref(),
                            board: board.as_deref(),
                            list: list.as_deref(),
                            card_type: card_type.as_deref(),
                            status: status.as_deref(),
                            limit: *limit,
                        };
                        card::handle_card_list(config, filters, format).await
                    }
                }
            }
            Some(Commands::Project { command }) => {
                let config = config.ok_or_else(|| {
                    color_eyre::eyre::eyre!(
                        "API credentials not configured. Run: trello config <key> <secret>"
                    )
                })?;
                match command {
                    ProjectCommands::Index { board } => {
                        let board_filter = if board.is_empty() {
                            None
                        } else {
                            Some(board.clone())
                        };
                        project::handle_project_index(config, board_filter.as_deref()).await
                    }
                    ProjectCommands::Status => project::handle_project_status(config).await,
                    ProjectCommands::Roadmap { format, output } => {
                        project::handle_project_roadmap(config, format, output.as_deref()).await
                    }
                }
            }
            Some(Commands::Mcp { transport, port }) => {
                use crate::mcp::{McpLogger, TransportType, server::TrelloMcpServer};
                use rmcp::ServiceExt;

                // Initialize logging first (guard must be kept alive)
                let _log_guard = match McpLogger::init() {
                    Ok(guard) => Some(guard),
                    Err(e) => {
                        // Log to stderr since file logging failed
                        eprintln!("[Trellis] Warning: Failed to initialize logging: {}", e);
                        None
                    }
                };

                // Start server based on transport type
                match transport {
                    TransportType::Stdio => {
                        tracing::info!("Starting MCP server with STDIO transport");
                        eprintln!("Starting MCP server with STDIO transport...");

                        // Create MCP server and serve with STDIO transport
                        let service = TrelloMcpServer::new()?
                            .serve(rmcp::transport::stdio())
                            .await
                            .map_err(|e| {
                                tracing::error!(error = %e, "Failed to start MCP server");
                                color_eyre::eyre::eyre!("Failed to start MCP server: {}", e)
                            })?;

                        tracing::info!("MCP server started successfully, waiting for connections");

                        // Wait for service to complete
                        service.waiting().await.map_err(|e| {
                            tracing::error!(error = %e, "MCP server error");
                            color_eyre::eyre::eyre!("MCP server error: {}", e)
                        })?;

                        tracing::info!("MCP server shutting down");
                        Ok(())
                    }
                    TransportType::Http => {
                        tracing::info!(port = port, "Starting MCP server with HTTP/SSE transport");
                        eprintln!(
                            "Starting MCP server with HTTP/SSE transport on port {}...",
                            port
                        );

                        // Create HTTP config
                        let config = crate::mcp::transport::HttpConfig { port: *port };

                        // Start HTTP server (handles everything internally)
                        crate::mcp::transport::create_http_server(config).await
                    }
                }
            }
        }
    }
}
