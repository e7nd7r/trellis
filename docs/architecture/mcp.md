# Trellis MCP Server - Architecture & Implementation Guide

## Overview

Trellis implements a Model Context Protocol (MCP) server that enables AI assistants to interact with Trello boards through semantic search and CRUD operations. The implementation uses **rmcp 0.9.x** with dual transport support (STDIO and HTTP/SSE) and follows a **vector-first architecture**.

## Table of Contents

- [Architecture](#architecture)
- [Setup](#setup)
- [Available Tools](#available-tools)
- [Transport Options](#transport-options)
- [Implementation Details](#implementation-details)
- [Usage Examples](#usage-examples)
- [Troubleshooting](#troubleshooting)

## Architecture

### Vector-First Design

The MCP server follows a write-then-index pattern that separates write and read operations:

```
┌─────────────────────────────────────────────────────────────┐
│                       AI Assistant                          │
└──────────────┬──────────────────────────────────┬───────────┘
               │                                  │
        WRITE  │                           READ   │
               │                                  │
               ▼                                  ▼
      ┌────────────────┐                ┌──────────────────┐
      │  Trello API    │                │  Vector Search   │
      │  (create/      │                │  (semantic       │
      │   update/move) │                │   queries)       │
      └────────┬───────┘                └──────────────────┘
               │                                  ▲
               │ Auto-index                       │
               ▼                                  │
      ┌─────────────────────────────────────────────┐
      │        Vector Database (SQLite)             │
      │  - Card embeddings (title + desc + labels)  │
      │  - Full card metadata as JSON               │
      │  - Supports semantic similarity search      │
      └─────────────────────────────────────────────┘
```

### Key Principles

1. **Write Operations** → Trello API → Automatic indexing to vector DB
2. **Read Operations** → Vector DB only (semantic search)
3. **Single Source of Truth** → Vector database contains all indexed cards
4. **Context-Aware** → Natural language queries find relevant cards

### Benefits

- **Semantic Discovery**: Find cards by concept, not just keywords
- **Rate Limit Friendly**: Minimize Trello API calls (only writes hit API)
- **Offline Search**: Query indexed cards without network calls
- **Consistent Interface**: All reads go through same semantic search
- **Auto-Sync**: Write operations automatically update the index

## Setup

### Prerequisites

1. **Rust Installation**
   ```bash
   # Install Rust if not already installed
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

2. **Trello Authentication**
   ```bash
   cargo run -- auth
   ```
   This will:
   - Open Trello OAuth flow in browser
   - Store credentials in `~/.config/trellis/config.toml`
   - Save consumer key, consumer secret, token, and token secret

3. **Project Configuration**

   Create `trello-project.toml` in your project root:
   ```toml
   [project]
   name = "My Project"
   description = "Project description"
   board_id = "your_board_id_here"

   [vectordb]
   engine = "sqlite"
   path = ".trello-vectors.db"
   distance = "Cosine"

   [embedding]
   # Option 1: FastEmbed (local, no API key needed)
   provider = "fastembed"
   model = "BGESmallENV15"
   show_download_progress = false

   # Option 2: Ollama (self-hosted)
   # provider = "ollama"
   # base_url = "http://localhost:11434"
   # model = "nomic-embed-text"

   # Option 3: Voyage AI (cloud API)
   # provider = "voyage"
   # api_key = "your-api-key"
   # model = "voyage-2"
   ```

4. **Initial Indexing**
   ```bash
   cargo run -- project index
   ```
   This will:
   - Fetch all cards from the configured board
   - Generate embeddings for each card
   - Store in the vector database

5. **Verify Setup**
   ```bash
   cargo run -- project status
   ```
   Should show indexed card count and database info.

### Claude Desktop/Code Integration

For automatic MCP server discovery in Claude Desktop or Claude Code:

Create `.mcp.json` in your project:
```json
{
  "mcpServers": {
    "trellis": {
      "command": "./target/release/trellis",
      "args": [
        "mcp",
        "--transport",
        "stdio"
      ],
      "env": {}
    }
  }
}
```

**Note:** This uses the release binary for better performance. Make sure to build it first:
```bash
cargo build --release
```

Alternatively, for development, you can use `cargo run`:
```json
{
  "mcpServers": {
    "trellis": {
      "command": "cargo",
      "args": ["run", "--quiet", "--", "mcp", "--transport", "stdio"],
      "env": {}
    }
  }
}
```

When you open this project in Claude Code, the Trellis MCP server will be available automatically.

## Available Tools

The MCP server provides 14 tools organized into 5 categories:

### Write Operations (with Auto-Indexing)

#### `create_card`
Create a new card in a Trello list with automatic indexing.

**Parameters:**
- `list_id` (required): Target list ID
- `name` (required): Card title
- `desc` (optional): Card description in Markdown
- `labels` (optional): Array of label IDs
- `pos` (optional): Position ("top", "bottom", or number)

**Example:**
```json
{
  "list_id": "5f8a1b2c3d4e5f6g7h8i9j0k",
  "name": "Implement user authentication",
  "desc": "Add OAuth2 login flow with Google and GitHub providers",
  "labels": ["label_id_1", "label_id_2"],
  "pos": "top"
}
```

#### `update_card`
Update an existing card's properties with automatic re-indexing.

**Parameters:**
- `card_id` (required): Card ID to update
- `name` (optional): New card title
- `desc` (optional): New card description
- `id_list` (optional): Move to different list
- `labels` (optional): New label IDs (replaces existing)

**Example:**
```json
{
  "card_id": "abc123def456",
  "name": "Implement OAuth2 authentication",
  "desc": "Updated scope to include GitHub and Google providers"
}
```

#### `move_card`
Move a card to a different list with index update.

**Parameters:**
- `card_id` (required): Card ID to move
- `list_id` (required): Target list ID
- `pos` (optional): Position in new list

**Example:**
```json
{
  "card_id": "abc123def456",
  "list_id": "xyz789uvw012",
  "pos": "top"
}
```

### Search Operations (Semantic Search)

#### `search_cards`
Search indexed cards using natural language queries.

**Parameters:**
- `query` (required): Natural language search query
- `limit` (optional): Max results (default: 10)
- `min_score` (optional): Minimum similarity score 0.0-1.0 (default: 0.5)
- `filter_list` (optional): Filter by list ID
- `filter_labels` (optional): Filter by label names

**Example:**
```json
{
  "query": "authentication bugs that need fixing",
  "limit": 5,
  "min_score": 0.6,
  "filter_labels": ["bug", "high-priority"]
}
```

**Response includes:**
- Card title, description, labels
- List name and board name
- Similarity score
- Card URL

#### `get_card_by_id`
Retrieve a specific card from the index by ID.

**Parameters:**
- `card_id` (required): Trello card ID

**Example:**
```json
{
  "card_id": "abc123def456"
}
```

### Project Management

#### `index_project`
Index all cards from the board specified in `trello-project.toml`.

**Parameters:** None

**Use when:**
- Initial setup
- After manual card changes in Trello UI
- Periodic full re-indexing

#### `get_project_status`
Show indexing status and statistics.

**Parameters:** None

**Returns:**
- Total indexed cards
- Database path and size
- Embedding provider info
- Last index time

#### `reindex_card`
Manually re-index a specific card.

**Parameters:**
- `card_id` (required): Card ID to re-index

**Use when:**
- Card was updated outside MCP (in Trello UI)
- Verifying specific card is indexed correctly

### Discovery

#### `list_workspaces`
List all available Trello workspaces.

**Parameters:** None

**Returns:** Array of workspaces with ID and name.

#### `list_boards`
List boards within a workspace.

**Parameters:**
- `workspace_id` (required): Workspace ID

**Returns:** Array of boards with ID, name, and URL.

#### `list_lists`
List lists within a board.

**Parameters:**
- `board_id` (required): Board ID

**Returns:** Array of lists with ID, name, position, and status.

#### `get_project_board`
Get the current project board information from the `trello-project.toml` configuration.

**Parameters:** None

**Returns:** Project and board metadata including:
- `project_name`: Name of the project from config
- `project_description`: Optional project description
- `board`: Board details (id, name, url, closed status)

**Example Response:**
```json
{
  "project_name": "Trellis Development",
  "project_description": "Development and task tracking for the Trellis CLI project",
  "board": {
    "id": "692d0e2fbbb6b18c34fe2491",
    "name": "Trellis Dev Board",
    "url": "https://trello.com/b/692d0e2fbbb6b18c34fe2491",
    "closed": false
  }
}
```

**Use when:**
- AI agent needs to discover the current project board automatically
- Verifying which board is configured for the project
- Getting board information without manually browsing workspaces and boards

### Documentation Tools

#### `index_documentation`
Index a documentation collection defined in `trello-project.toml`.

**Parameters:**
- `collection_name` (required): Name of the collection to index (must match a `[[collections]]` entry)
- `base_path` (optional): Override the collection's source directory
- `patterns` (optional): Override the collection's glob patterns
- `force_reindex` (optional): Force re-indexing even if documents haven't changed

**Example:**
```json
{
  "collection_name": "docs"
}
```

**Returns:** Indexing statistics:
- `indexed`: Number of new documents indexed
- `updated`: Number of changed documents re-indexed
- `skipped`: Number of unchanged documents skipped
- `deleted`: Number of removed documents cleaned up
- `failed`: Number of documents that failed to index

**Error cases:**
- Collection not found in `trello-project.toml`
- Collection missing required `source` field

**Use when:**
- Initial setup after adding `[[collections]]` to config
- After adding, modifying, or deleting documentation files
- Periodic full re-indexing

#### `search_documentation`
Search indexed documentation using natural language queries.

**Parameters:**
- `query` (required): Natural language search query
- `collection` (optional): Filter by collection name
- `limit` (optional): Max results (default: 10)
- `min_score` (optional): Minimum similarity score 0.0-1.0 (default: 0.5)

**Example:**
```json
{
  "query": "how to configure authentication",
  "collection": "docs",
  "limit": 5,
  "min_score": 0.6
}
```

**Returns:**
- `title`: Document title (from front matter or filename)
- `description`: Document description (if available)
- `tags`: Array of tags (if available)
- `file_path`: Relative path to the document
- `collection`: Collection name
- `score`: Similarity score (0.0-1.0)
- `snippet`: Content preview

**Use when:**
- Finding relevant documentation for a task
- Discovering related guides or references
- Answering questions about project documentation

## Transport Options

### STDIO Transport (Default)

For local AI assistants like Claude Desktop/Code.

**Start server:**
```bash
cargo run -- mcp --transport stdio
```

**Characteristics:**
- Uses standard input/output
- JSON-RPC over stdio
- Single client connection
- Automatic cleanup on exit

**Best for:**
- Claude Desktop integration
- Claude Code MCP servers
- Local development

### HTTP/SSE Transport

For web-based clients and remote access.

**Start server:**
```bash
cargo run -- mcp --transport http --port 3000
```

**Access endpoint:**
```
http://127.0.0.1:3000/mcp
```

**Characteristics:**
- Server-Sent Events (SSE) for streaming
- Multiple concurrent clients
- RESTful HTTP interface
- Graceful shutdown on Ctrl+C

**Best for:**
- Web applications
- Multiple clients
- Remote access
- Testing with MCP Inspector

## Implementation Details

### Module Structure

```
src/mcp/
├── mod.rs                          # Module exports and documentation
├── server.rs                       # TrelloMcpServer with tool definitions
├── types.rs                        # MCP-specific types (TransportType, etc.)
├── transport/
│   ├── mod.rs                      # Transport layer exports
│   ├── stdio.rs                    # STDIO transport (not used - handled by rmcp)
│   └── http.rs                     # HTTP/SSE transport with Axum
└── tools/
    ├── mod.rs                      # Tool helpers (error functions)
    └── trello/
        ├── mod.rs                  # Trello tools exports
        ├── write.rs                # create_card, update_card, move_card
        ├── search.rs               # search_cards, get_card_by_id
        ├── index.rs                # index_project, get_project_status, reindex_card
        ├── indexing.rs             # Auto-indexing helper (shared logic)
        └── discovery.rs            # list_workspaces, list_boards, list_lists, get_project_board
```

### Key Components

#### Server (src/mcp/server.rs)

```rust
#[derive(Clone)]
pub struct TrelloMcpServer {
    consumer_key: String,
    consumer_secret: String,
    tool_router: ToolRouter<TrelloMcpServer>,
}

#[tool_router]
impl TrelloMcpServer {
    #[tool(description = "...")]
    async fn create_card(&self, Parameters(params): Parameters<CreateCardParams>)
        -> Result<CallToolResult, McpError> {
        // Implementation delegates to tools/trello/write.rs
    }
    // ... 11 more tools (write, search, project, discovery)
}

#[tool_handler]
impl ServerHandler for TrelloMcpServer {
    fn get_info(&self) -> ServerInfo {
        // Server metadata and capabilities
    }
}
```

**Design notes:**
- Uses `#[tool_router]` macro from rmcp 0.9.x
- Each tool is an `async fn` with `#[tool]` attribute
- Tools use `Parameters<T>` wrapper for JSON schema validation
- Actual implementation delegated to separate modules for organization

#### Auto-Indexing (src/mcp/tools/trello/indexing.rs)

```rust
pub async fn auto_index_card(
    consumer_key: &str,
    consumer_secret: &str,
    card_id: &str,
) -> Result<(), McpError> {
    // 1. Load project config (trello-project.toml)
    // 2. Initialize embedding provider (FastEmbed/Ollama/Voyage)
    // 3. Fetch card from Trello API
    // 4. Generate embedding from title + description + labels
    // 5. Upsert to vector database with full metadata
}
```

**Called by:**
- `create_card` (after card creation)
- `update_card` (after updates)
- `move_card` (after moving to new list)
- `reindex_card` (manual re-indexing)

#### Error Handling Helpers (src/mcp/tools/trello/mod.rs)

```rust
pub fn internal_error(message: impl Into<String>) -> McpError {
    McpError::internal_error("internal_error", Some(serde_json::json!({
        "message": message.into()
    })))
}

pub fn invalid_params(message: impl Into<String>) -> McpError { /* ... */ }
pub fn invalid_request(message: impl Into<String>) -> McpError { /* ... */ }
pub fn resource_not_found(message: impl Into<String>) -> McpError { /* ... */ }
```

**Usage:**
```rust
// Instead of:
.map_err(|e| McpError::internal_error("code", Some(json!({...}))))?

// Use:
.map_err(|e| internal_error(e.to_string()))?
```

### Dependencies

From `Cargo.toml`:

```toml
# MCP Server
rmcp = { version = "0.9", features = [
    "server",
    "macros",
    "transport-io",
    "transport-streamable-http-server"
] }
schemars = "1.1"    # JSON schema generation for Parameters<T>
axum = "0.8"        # HTTP server for SSE transport
```

### CLI Integration

From `src/cli/mod.rs`:

```rust
enum Commands {
    // ... other commands
    Mcp {
        #[arg(short, long, value_enum, default_value = "stdio")]
        transport: crate::mcp::TransportType,
        #[arg(short, long, default_value = "3000")]
        port: u16,
    },
}
```

**Command handling:**
```rust
Commands::Mcp { transport, port } => {
    match transport {
        TransportType::Stdio => {
            TrelloMcpServer::new()?
                .serve(rmcp::transport::stdio())
                .await?
                .waiting()
                .await?;
        }
        TransportType::Http => {
            let config = HttpConfig { port: *port };
            crate::mcp::transport::create_http_server(config).await?;
        }
    }
}
```

## Usage Examples

### Example 1: Create and Search Cards

```bash
# Start MCP server (STDIO for Claude Desktop)
cargo run -- mcp --transport stdio
```

In Claude Desktop:
```
User: Create a card in list "abc123" called "Fix login bug"
      with description "Users can't login with Google OAuth"

AI: [Uses create_card tool]
    → Calls Trello API to create card
    → Auto-indexes card to vector database
    → Returns created card with ID and URL

User: Find all authentication-related bugs

AI: [Uses search_cards tool with query "authentication bugs"]
    → Searches vector database semantically
    → Returns the "Fix login bug" card (plus others)
    → Includes similarity scores and metadata
```

### Example 2: Project Management Workflow

```bash
# 1. Initial setup
cargo run -- auth                    # Authenticate with Trello
# Create trello-project.toml with your board_id
cargo run -- project index           # Index all existing cards

# 2. Start MCP server for Claude
cargo run -- mcp --transport stdio

# 3. In Claude Desktop, you can now:
#    - Search cards: "Find cards about database performance"
#    - Create cards: "Create a card to optimize SQL queries"
#    - Update cards: "Update card xyz to add label 'in-progress'"
#    - Move cards: "Move card abc to the 'Done' list"
```

### Example 3: HTTP Transport for Web Apps

```bash
# Start HTTP server
cargo run -- mcp --transport http --port 3000
```

**Test with curl:**
```bash
# List available tools
curl -X POST http://127.0.0.1:3000/mcp \
  -H "Content-Type: application/json" \
  -d '{
    "jsonrpc": "2.0",
    "method": "tools/list",
    "id": 1
  }'

# Search cards
curl -X POST http://127.0.0.1:3000/mcp \
  -H "Content-Type: application/json" \
  -d '{
    "jsonrpc": "2.0",
    "method": "tools/call",
    "params": {
      "name": "search_cards",
      "arguments": {
        "query": "urgent bugs",
        "limit": 5
      }
    },
    "id": 2
  }'
```

### Example 4: Discovery Workflow

```bash
# Find your board_id for trello-project.toml

# In Claude Desktop with MCP server running:
AI: [Uses list_workspaces]
    → Shows all your Trello workspaces

User: Show boards in workspace "xyz"

AI: [Uses list_boards with workspace_id="xyz"]
    → Shows all boards in that workspace

User: Show lists in board "abc"

AI: [Uses list_lists with board_id="abc"]
    → Shows all lists (To Do, In Progress, Done, etc.)

# Copy the board_id to trello-project.toml
# Then run: cargo run -- project index
```

### Example 5: Using get_project_board for Automatic Discovery

```bash
# After setting up trello-project.toml with your board_id

# In Claude Desktop with MCP server running:
User: What board is this project using?

AI: [Uses get_project_board]
    → Returns:
    {
      "project_name": "Trellis Development",
      "project_description": "Development and task tracking...",
      "board": {
        "id": "692d0e2fbbb6b18c34fe2491",
        "name": "Trellis Dev Board",
        "url": "https://trello.com/b/692d0e2fbbb6b18c34fe2491",
        "closed": false
      }
    }

User: Create a task for implementing document indexing

AI: [Uses get_project_board to get board info]
    [Uses list_lists to find appropriate list]
    [Uses create_card to create the task]
    → Task created and automatically indexed!

# This workflow eliminates manual board/list discovery
# The AI agent knows exactly where to create cards
```

## Logging & Debugging

The MCP server includes comprehensive file-based logging for debugging and troubleshooting. Logs are written to files (not stdout/stderr) to avoid interfering with the STDIO transport.

### Log Configuration

#### Environment Variables

| Variable | Description | Default |
|----------|-------------|---------|
| `TRELLIS_LOG` | Log level filter | `info` |
| `TRELLIS_LOG_DIR` | Directory for log files | `~/.trellis/logs` |

#### Log Levels

Set the log level using the `TRELLIS_LOG` environment variable:

```bash
# Debug level - most verbose
TRELLIS_LOG=debug cargo run -- mcp --transport stdio

# Info level (default) - tool invocations and results
TRELLIS_LOG=info cargo run -- mcp --transport stdio

# Warning level - only warnings and errors
TRELLIS_LOG=warn cargo run -- mcp --transport stdio

# Error level - only errors
TRELLIS_LOG=error cargo run -- mcp --transport stdio

# Module-specific filtering
TRELLIS_LOG="info,trellis::mcp=debug" cargo run -- mcp --transport stdio
```

#### Log Location

By default, logs are written to `~/.trellis/logs/mcp-server.log.<timestamp>` with hourly rotation.

To use a custom log directory:
```bash
TRELLIS_LOG_DIR=/tmp/my-logs cargo run -- mcp --transport stdio
```

### Log Format

Each log entry includes:
- **Timestamp**: ISO 8601 format (UTC)
- **Level**: DEBUG, INFO, WARN, ERROR
- **Thread ID**: For concurrent operations
- **File/Line**: Source code location
- **Message**: Descriptive message with structured fields

Example log output:
```
2025-12-02T10:15:30.123Z  INFO ThreadId(01) trellis::mcp::server: MCP server logging initialized log_dir=/Users/user/.trellis/logs
2025-12-02T10:15:30.456Z  INFO ThreadId(01) trellis::mcp::server: Initializing Trellis MCP server
2025-12-02T10:15:31.000Z  INFO ThreadId(14) trellis::mcp::logging: Tool invoked tool_name=search_cards context=query=logging feature
2025-12-02T10:15:31.184Z  INFO ThreadId(14) trellis::mcp::logging: Tool completed successfully tool_name=search_cards duration_ms=184
```

### What's Logged

#### Tool Invocations (INFO level)
- Tool name
- Contextual fields (card_id, list_id, query, collection_name, etc.)
- Execution duration in milliseconds
- Success/failure status

#### Parameters (DEBUG level)
- Redacted parameters (sensitive fields like api_key, token, password are replaced with `[REDACTED]`)

#### Errors (ERROR level)
- Error code and message
- Error details if available

### Reading Logs

```bash
# View latest log file
cat ~/.trellis/logs/mcp-server.log.*

# Follow logs in real-time (while server is running)
tail -f ~/.trellis/logs/mcp-server.log.*

# Search for errors
grep ERROR ~/.trellis/logs/mcp-server.log.*

# Search for specific tool
grep "search_cards" ~/.trellis/logs/mcp-server.log.*
```

### Common Log Patterns

#### Successful Tool Invocation
```
Tool invoked tool_name=get_project_context
Tool completed successfully tool_name=get_project_context duration_ms=1165
```

#### Tool with Context
```
Tool invoked tool_name=search_cards context=query=authentication bugs
Tool completed successfully tool_name=search_cards duration_ms=184
```

#### Tool Failure
```
Tool invoked tool_name=create_card context=list_id=abc123
Tool failed tool_name=create_card duration_ms=50 error_code=InternalError error_message="Failed to create card"
```

### Security Considerations

- **Sensitive data is redacted**: API keys, tokens, passwords, and secrets are replaced with `[REDACTED]` in logs
- **Restrictive permissions**: Log directory is created with 0700 permissions (owner read/write/execute only)
- **No stdout/stderr**: Logs go to files only, preserving the MCP STDIO transport

## Testing MCP Server with JSON-RPC

You can test the MCP server directly using JSON-RPC over stdio without needing Claude Desktop or a full MCP client. This is useful for debugging, CI/CD pipelines, and validating tool behavior.

### Basic Test Pattern

The MCP protocol requires:
1. An `initialize` request with protocol version and client info
2. A `notifications/initialized` notification (required to proceed)
3. Your actual tool calls

```bash
# Build the release binary first
cargo build --release

# Send JSON-RPC messages via stdin
(
echo '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}'
echo '{"jsonrpc":"2.0","method":"notifications/initialized"}'
echo '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_project_status","arguments":{}}}'
sleep 2
) | ./target/release/trellis mcp 2>/dev/null
```

### Testing Documentation Indexing

```bash
# Delete old database to force fresh index
rm -f .trello-vectors.db

# Index and search documentation
(
echo '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}'
echo '{"jsonrpc":"2.0","method":"notifications/initialized"}'
echo '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"index_documentation","arguments":{"collection_name":"docs"}}}'
sleep 5
echo '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"search_documentation","arguments":{"query":"embedding providers","collection_name":"docs","limit":3}}}'
sleep 2
) | ./target/release/trellis mcp 2>/dev/null
```

### Expected Output

Each JSON-RPC request returns a response on a new line:

```json
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05","capabilities":{"tools":{}},"serverInfo":{"name":"rmcp","version":"0.9.1"}}}
{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"{...indexing stats...}"}],"isError":false}}
{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"[{\"score\":0.88,\"document_id\":\"...\",\"title\":\"...\"}]"}],"isError":false}}
```

### Parsing Results with jq

Extract and format specific fields:

```bash
# Get just the search results
(
echo '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}'
echo '{"jsonrpc":"2.0","method":"notifications/initialized"}'
echo '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search_cards","arguments":{"query":"authentication","limit":5}}}'
sleep 2
) | ./target/release/trellis mcp 2>/dev/null \
  | grep '"id":2' \
  | jq -r '.result.content[0].text' \
  | jq '.[].title'
```

### Listing Available Tools

```bash
(
echo '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}'
echo '{"jsonrpc":"2.0","method":"notifications/initialized"}'
echo '{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}'
sleep 1
) | ./target/release/trellis mcp 2>/dev/null | grep '"id":2'
```

### Testing Write Operations

```bash
# Create a card (requires valid list_id from your board)
(
echo '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}'
echo '{"jsonrpc":"2.0","method":"notifications/initialized"}'
echo '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"create_card","arguments":{"list_id":"YOUR_LIST_ID","name":"Test Card","desc":"Created via JSON-RPC"}}}'
sleep 3
) | ./target/release/trellis mcp 2>/dev/null
```

### Common Issues

**Server exits after first message:**
- Make sure to send `notifications/initialized` after the `initialize` request
- Use `sleep` to keep stdin open while processing

**No output:**
- Check stderr for errors: remove `2>/dev/null` temporarily
- Verify the binary is built and trello-project.toml exists

**Tool returns error:**
- Check the `isError` field in the response
- Error details are in `result.content[0].text`

## Troubleshooting

### Server Not Starting

**Symptom:** Error when running `cargo run -- mcp`

**Solutions:**

1. **Not authenticated**
   ```bash
   cargo run -- auth
   ```
   Follow the browser flow to authenticate.

2. **Missing project config**
   ```
   Error: Project configuration not found
   ```
   Create `trello-project.toml` in project root (see Setup section).

3. **Build errors**
   ```bash
   cargo clean
   cargo build
   ```

### Search Returns No Results

**Symptom:** `search_cards` returns empty array

**Solutions:**

1. **Check indexing status**
   ```bash
   cargo run -- project status
   ```
   Should show > 0 indexed cards.

2. **Re-index project**
   ```bash
   cargo run -- project index
   ```

3. **Verify board_id**
   - Use `list_workspaces` and `list_boards` tools
   - Confirm `board_id` in `trello-project.toml` is correct

4. **Lower min_score**
   ```json
   {
     "query": "your query",
     "min_score": 0.3
   }
   ```
   Default is 0.5, try 0.3 for broader results.

### Authentication Errors

**Symptom:** "Not authenticated" or "Invalid credentials"

**Solutions:**

1. **Re-authenticate**
   ```bash
   cargo run -- auth
   ```

2. **Check config file**
   ```bash
   cat ~/.config/trellis/config.toml
   ```
   Should have `token` and `token_secret` filled.

3. **Verify consumer key/secret**
   - Consumer key should be in config
   - Consumer secret should be set

### Auto-Indexing Not Working

**Symptom:** Cards created via `create_card` don't appear in searches

**Solutions:**

1. **Check logs**
   Run with verbose output:
   ```bash
   RUST_LOG=debug cargo run -- mcp --transport stdio
   ```

2. **Verify project config**
   Ensure `trello-project.toml` has:
   - Correct `board_id`
   - Valid embedding provider configuration
   - Writable `vectordb.path`

3. **Manual re-index**
   ```bash
   cargo run -- project index
   ```

4. **Check embedding provider**
   - **FastEmbed**: First run downloads model (~100MB)
   - **Ollama**: Ensure Ollama is running (`ollama serve`)
   - **Voyage**: Check API key is valid

### HTTP Transport Issues

**Symptom:** Can't connect to `http://127.0.0.1:3000/mcp`

**Solutions:**

1. **Port already in use**
   ```bash
   cargo run -- mcp --transport http --port 8080
   ```
   Use a different port.

2. **Firewall blocking**
   Allow port 3000 in firewall settings.

3. **Wrong endpoint**
   Ensure you're accessing `/mcp` path:
   ```
   http://127.0.0.1:3000/mcp  ✓
   http://127.0.0.1:3000      ✗
   ```

### Claude Desktop Not Detecting MCP Server

**Symptom:** Trellis tools not available in Claude Desktop

**Solutions:**

1. **Check .claude/mcp.json**
   Ensure file exists in project root with correct command.

2. **Restart Claude Desktop**
   MCP configs are loaded on startup.

3. **Check logs**
   Claude Desktop → Help → View Logs
   Look for MCP server initialization errors.

4. **Test server manually**
   ```bash
   cargo run -- mcp --transport stdio
   ```
   Should start without errors.

## Advanced Topics

### Custom Embedding Providers

You can configure different embedding providers in `trello-project.toml`:

**FastEmbed (Local, No API Key):**
```toml
[embedding]
provider = "fastembed"
model = "BGESmallENV15"
show_download_progress = false
```

**Ollama (Self-Hosted):**
```toml
[embedding]
provider = "ollama"
base_url = "http://localhost:11434"
model = "nomic-embed-text"
```

**Voyage AI (Cloud API):**
```toml
[embedding]
provider = "voyage"
api_key = "your-voyage-api-key"
model = "voyage-2"
```

### Vector Database Configuration

**Distance Metrics:**
```toml
[vectordb]
distance = "Cosine"    # Good for text similarity (default)
# distance = "Euclidean"  # Geometric distance
# distance = "DotProduct" # Faster, assumes normalized vectors
```

**Database Path:**
```toml
[vectordb]
path = ".trello-vectors.db"      # Relative to project root
# path = "/tmp/vectors.db"         # Absolute path
# path = "~/.trellis/vectors.db"  # Home directory
```

### Performance Tuning

**Search Performance:**
- Lower `min_score` = more results, lower precision
- Higher `min_score` = fewer results, higher precision
- `limit` parameter controls max results returned

**Indexing Performance:**
- FastEmbed: ~10-50 cards/second (local)
- Ollama: ~5-20 cards/second (depends on model)
- Voyage: ~50-100 cards/second (API, rate limited)

**Database Size:**
- ~1KB per card (metadata + embedding)
- 1000 cards ≈ 1MB database file
- No automatic cleanup (delete `.trello-vectors.db` to reset)

## API Reference

### rmcp 0.9.x Patterns

**Tool Definition:**
```rust
#[tool(description = "Tool description")]
async fn tool_name(
    &self,
    Parameters(params): Parameters<ParamsStruct>,
) -> Result<CallToolResult, McpError>
```

**Success Response:**
```rust
Ok(CallToolResult::success(vec![
    Content::text(serde_json::to_string_pretty(&result)?)
]))
```

**Error Response:**
```rust
Err(McpError::invalid_params("error_code", Some(json!({
    "message": "Error description"
}))))
```

**Error Types:**
- `internal_error` - Server-side errors
- `invalid_params` - Bad parameters from client
- `invalid_request` - Malformed request
- `resource_not_found` - Resource doesn't exist

## Development

### Building from Source

```bash
git clone https://github.com/yourusername/trellis.git
cd trellis
cargo build --release
```

### Running Tests

```bash
cargo test
```

### Code Structure Guidelines

- **server.rs**: Only tool definitions with `#[tool]` macros
- **tools/trello/*.rs**: Actual implementation logic
- **indexing.rs**: Shared auto-indexing code (avoid duplication)
- **mod.rs**: Error helper functions

### Adding New Tools

1. **Define in server.rs:**
   ```rust
   #[tool(description = "New tool")]
   async fn new_tool(&self, Parameters(params): Parameters<NewToolParams>)
       -> Result<CallToolResult, McpError> {
       trello::module::new_tool(self, serde_json::to_value(params)?).await
   }
   ```

2. **Implement in tools/trello/module.rs:**
   ```rust
   pub async fn new_tool(
       server: &TrelloMcpServer,
       args: Value,
   ) -> Result<CallToolResult, McpError> {
       // Implementation
   }
   ```

3. **Add parameters struct:**
   ```rust
   #[derive(Deserialize, JsonSchema)]
   pub struct NewToolParams {
       pub field: String,
   }
   ```

## Conclusion

The Trellis MCP server provides a robust, semantic-search-powered interface to Trello boards. The vector-first architecture ensures fast, context-aware card discovery while minimizing API calls. With dual transport support, it works seamlessly with both local AI assistants (Claude Desktop/Code) and web applications.

For questions or issues, see:
- **GitHub Issues**: https://github.com/anthropics/claude-code/issues
- **MCP Documentation**: https://modelcontextprotocol.io
- **rmcp Crate**: https://docs.rs/rmcp