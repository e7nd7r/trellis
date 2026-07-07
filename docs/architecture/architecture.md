# Trellis Architecture

Trellis is a command-line interface and MCP server for Trello with semantic search capabilities powered by vector embeddings.

## Table of Contents

- [Component Documentation](#component-documentation)
- [System Architecture](#system-architecture)
- [Core Components](#core-components)
- [Data Flow](#data-flow)
- [Module Organization](#module-organization)
- [Design Principles](#design-principles)
- [Key Technologies](#key-technologies)
- [Configuration](#configuration)
- [Testing Strategy](#testing-strategy)
- [Performance Considerations](#performance-considerations)
- [Getting Started](#getting-started)
- [Further Reading](#further-reading)

## Component Documentation

Detailed guides for each major component:

### [Embeddings Engine](architecture/embeddings.md)
Flexible, trait-based architecture for generating text embeddings using multiple backend providers.
- **Backends**: FastEmbed (local), Ollama (self-hosted), Voyage AI (cloud)
- **Features**: Batch processing, multiple models, thread-safe operations
- **Use cases**: Semantic search, card indexing, similarity matching

### [Vector Database](architecture/vector-database.md)
SQLite-backed vector database with semantic search capabilities.
- **Engine**: SQLite with vec0 extension
- **Features**: Cosine/Euclidean/DotProduct distances, metadata filtering, CRUD operations
- **Performance**: Fast local storage, no external dependencies

### [MCP Server](architecture/mcp.md)
Model Context Protocol (MCP) server implementation with dual transport support.
- **Transports**: STDIO (Claude Desktop/Code), HTTP/SSE (web clients)
- **Tools**: 11 tools for card management, search, and discovery
- **Architecture**: Vector-first design (write to Trello, read from vector DB)

### [Project Indexing](architecture/project-indexing.md)
Project-based card indexing system for semantic search.
- **Configuration**: `trello-project.toml` for board and embedding settings
- **Workflow**: Index cards → generate embeddings → semantic search
- **CLI Commands**: `project index`, `project status`

## System Architecture

### High-Level Overview

```
┌─────────────────────────────────────────────────────────────┐
│                    Trellis Application                     │
└─────────────────┬───────────────────────────────────────────┘
                  │
        ┌─────────┴─────────┐
        │                   │
        ▼                   ▼
┌───────────────┐   ┌──────────────────┐
│  CLI Layer    │   │   MCP Server     │
│  (clap)       │   │   (rmcp 0.9.x)   │
└───────┬───────┘   └────────┬─────────┘
        │                    │
        ▼                    ▼
┌────────────────────────────────────────┐
│         Business Logic Layer           │
│  - Authentication (OAuth 1.0a)         │
│  - Configuration Management            │
│  - Command Handlers                    │
│  - Project Management                  │
└──────┬──────────────────────┬──────────┘
       │                      │
       ▼                      ▼
┌─────────────┐      ┌────────────────────┐
│ Trello API  │      │  Vector Search     │
│  - Boards   │      │  - Embeddings      │
│  - Lists    │      │  - Vector DB       │
│  - Cards    │      │  - Semantic Search │
└─────────────┘      └────────────────────┘
```

## Core Components

### 1. CLI Layer (`src/cli/`)
Command-line interface for Trello operations.

**Key Commands:**
- `auth` - OAuth authentication
- `workspaces` - List workspaces
- `boards <workspace>` - List boards
- `lists <board>` - List lists
- `cards <list>` - List cards
- `card <id>` - Get single card details
- `project index` - Index board for semantic search
- `project status` - Show indexing status
- `mcp` - Start MCP server

**Implementation:**
- Uses `clap` for argument parsing
- Command routing in `cli/mod.rs`
- Handler functions in separate modules
- Supports table and JSON output formats

### 2. Trello API Client (`src/trello/`)
OAuth 1.0a authenticated API client.

**Features:**
- Workspace/board/list/card fetchers
- Read operations (GET requests)
- Write operations (POST/PUT for card creation/updates)
- OAuth token management
- Error handling with descriptive messages

**Pattern:**
All API fetchers follow a consistent pattern:
1. Create OAuth secrets and token
2. Make authenticated HTTP request
3. Parse JSON response into DTOs
4. Return `Result<T>`

### 3. Embeddings Engine (`src/embeddings/`)
Trait-based architecture for text embeddings.

**Core Trait:**
```rust
pub trait EmbeddingProvider: Send + Sync {
    fn new(config: ProviderConfig) -> Result<Self> where Self: Sized;
    fn dimension(&self) -> usize;
    fn embed(&self, text: &str) -> Result<Vec<f32>>;
    fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>>;
    fn info(&self) -> ProviderInfo;
    fn health_check(&self) -> Result<bool>;
}
```

**Backends:**
- **FastEmbed** - Local (no API key, 10+ models)
- **Ollama** - Self-hosted (GPU support)
- **Voyage AI** - Cloud (Anthropic recommended)

**Facade:**
```rust
pub struct Embedder<P: EmbeddingProvider> {
    provider: P,
}
```

### 4. Vector Database (`src/vectordb/`)
SQLite-backed vector storage with semantic search.

**Core Trait:**
```rust
pub trait VectorDB {
    fn create_collection(&mut self, name: &str, dimension: usize, distance: Distance) -> Result<()>;
    fn upsert_point(&mut self, collection: &str, point: Point) -> Result<()>;
    fn search(&self, collection: &str, query: &Query) -> Result<Vec<SearchResult>>;
    fn delete_point(&mut self, collection: &str, id: &str) -> Result<()>;
    fn get_point(&self, collection: &str, id: &str) -> Result<Option<Point>>;
}
```

**Features:**
- Cosine/Euclidean/DotProduct similarity
- Metadata as JSON payloads
- Sub-millisecond search (<10k vectors)
- SQLite with `sqlite-vec` extension

### 5. MCP Server (`src/mcp/`)
Model Context Protocol server for AI assistants.

**Architecture:**
```rust
#[derive(Clone)]
pub struct TrelloMcpServer {
    consumer_key: String,
    consumer_secret: String,
    tool_router: ToolRouter<TrelloMcpServer>,
}
```

**20+ MCP Tools:**

**Write Operations:**
- `create_card` - Create card with auto-indexing
- `update_card` - Update card with re-indexing
- `move_card` - Move card between lists
- `delete_card` - Delete card and remove from index
- `mark_task_completed` - Mark due date as complete

**Search Operations:**
- `search_cards` - Semantic search with type/status filters
- `get_card_by_id` - Get specific card from index
- `get_cards_by_ids` - Batch retrieve multiple cards
- `get_card_tree` - Get card with all descendants

**Project Management:**
- `get_project_context` - List all configured boards
- `get_board_context` - Get lists and labels for a board
- `index_project` - Index all board cards
- `get_project_status` - Show indexing stats
- `check_reindex_status` - Check if collections need reindex
- `reindex_card` - Re-index specific card

**Analysis:**
- `validate_frontmatter` - Validate card hierarchy and frontmatter
- `generate_roadmap` - Generate YAML roadmap from cards

**Documentation:**
- `index_documentation` - Index markdown files
- `search_documentation` - Semantic search over docs
- `get_document` - Retrieve document by ID

**Discovery:**
- `list_workspaces` - List Trello workspaces
- `list_boards` - List boards in workspace
- `list_lists` - List lists in board

**Transports:**
- **STDIO** - For Claude Desktop/Code (`rmcp::transport::stdio()`)
- **HTTP/SSE** - For web clients (Axum server on configurable port)

### 6. Project Management (`src/project_config/`)
Board indexing with `trello-project.toml` configuration.

**Workflow:**
1. Create `trello-project.toml` with board ID and settings
2. Run `trellis project index` to fetch and embed cards
3. Use MCP tools or CLI for semantic search

**Configuration:**
- Board selection (multi-board support)
- Embedding provider (FastEmbed/Ollama/Voyage)
- Vector database settings
- Model selection
- Timezone override

### 7. Models (`src/models/`)
Shared models for vector database payloads and card metadata.

**card_payload.rs:**
- `BoardContext` - Board name and list mapping for enrichment
- `create_card_payload()` - Create enriched payload for vector DB
- `create_searchable_text()` - Combine card fields for embedding
- `format_card_dates()` - Format UTC dates to local time + UTC display

**frontmatter.rs:**
- `Frontmatter` - Card hierarchy metadata (type, parent, weight)
- `parse_frontmatter()` - Extract frontmatter from card description
- `build_description()` - Serialize frontmatter back to description
- `merge_frontmatter()` - Merge updates with existing frontmatter

### 8. DateTime Utilities (`src/datetime.rs`)
Timezone resolution and date/time formatting.

**Functions:**
- `get_effective_timezone()` - Resolve timezone (project > user > system)
- `get_effective_tz()` - Get parsed Tz with UTC fallback
- `local_to_utc()` / `date_to_utc()` - Convert local dates to UTC for API
- `format_datetime_local()` - Format as "2025-01-15 17:00 PST (01:00 UTC)"
- `extract_date_local()` - Extract local date from UTC datetime

## Data Flow

### Traditional CLI Flow
```
User → CLI Command → Trello API → Display Results (Table/JSON)
```

Example:
```bash
$ trellis boards <workspace-id>
→ Parses command
→ Authenticates with OAuth
→ Fetches boards from Trello API
→ Formats as table/JSON
→ Displays to user
```

### Vector-First MCP Flow

**Write Path:**
```
AI Assistant → MCP Tool (create_card)
  → Trello API (create card)
  → Auto-Index (generate embedding)
  → Vector DB (store)
  → Return card to AI
```

**Read Path:**
```
AI Assistant → MCP Tool (search_cards)
  → Vector DB (semantic search)
  → Return matching cards to AI
```

This design minimizes Trello API calls and enables semantic search.

### Project Indexing Flow
```
$ trellis project index
  → Read trello-project.toml
  → Fetch all cards from board (Trello API)
  → Generate embeddings (FastEmbed/Ollama/Voyage)
  → Store in vector database
  → Display indexing stats
```

## Module Organization

```
src/
├── main.rs                    # Application entry point
├── auth.rs                    # OAuth 1.0a authentication
├── config.rs                  # Configuration management
├── dto.rs                     # Data Transfer Objects
│
├── cli/                       # CLI layer
│   ├── mod.rs                 # CLI routing and types
│   ├── auth.rs                # Auth command handler
│   ├── workspaces.rs          # Workspaces command
│   ├── boards.rs              # Boards command
│   ├── lists.rs               # Lists command
│   ├── cards.rs               # Cards command
│   ├── card.rs                # Single card command
│   └── project.rs             # Project indexing command
│
├── trello/                    # Trello API client
│   ├── mod.rs                 # Module exports
│   ├── client.rs              # TrelloClient
│   ├── workspaces.rs          # Workspace fetcher
│   ├── boards.rs              # Boards fetcher
│   ├── lists.rs               # Lists fetcher
│   └── cards.rs               # Cards fetcher (with write ops)
│
├── embeddings/                # Embeddings engine
│   ├── mod.rs                 # EmbeddingProvider trait, Embedder
│   ├── types.rs               # Config types, ProviderInfo
│   ├── fastembed.rs           # FastEmbed backend
│   ├── ollama.rs              # Ollama backend
│   └── voyage.rs              # Voyage AI backend
│
├── vectordb/                  # Vector database
│   ├── mod.rs                 # VectorDB trait, types
│   └── sqlite.rs              # SQLite implementation
│
├── mcp/                       # MCP server
│   ├── mod.rs                 # Module exports
│   ├── server.rs              # TrelloMcpServer
│   ├── types.rs               # MCP-specific types
│   ├── logging.rs             # Error logging utilities
│   ├── transport/             # Transport layer
│   │   ├── mod.rs             # Transport exports
│   │   └── http.rs            # HTTP/SSE transport
│   └── tools/                 # MCP tools
│       ├── trello/            # Trello-specific tools
│       │   ├── mod.rs         # Error helpers, status derivation
│       │   ├── write.rs       # Create/update/move/delete cards
│       │   ├── search.rs      # Semantic search, get_card_by_id
│       │   ├── index.rs       # Project indexing
│       │   ├── indexing.rs    # Auto-indexing helper
│       │   ├── discovery.rs   # Workspace/board/list discovery
│       │   └── analysis.rs    # Frontmatter validation, card tree, roadmap
│       └── documentation/     # Documentation tools
│           ├── mod.rs         # Module exports
│           ├── index.rs       # Index documentation
│           ├── search.rs      # Search documentation
│           └── status.rs      # Indexing status
│
├── models/                    # Shared models for vector DB
│   ├── mod.rs                 # Module exports
│   ├── card_payload.rs        # Card payload creation & date formatting
│   └── frontmatter.rs         # YAML frontmatter parsing & building
│
├── datetime.rs                # Timezone resolution & date utilities
│
├── project_config/            # Project configuration
│   └── mod.rs                 # trello-project.toml handling
│
├── tui/                       # Terminal UI (ratatui)
│   ├── mod.rs                 # TUI exports
│   └── app.rs                 # Main TUI application
│
└── widgets/                   # Reusable UI components
    ├── mod.rs                 # Widget exports
    ├── spinner.rs             # Loading spinner
    └── card.rs                # Card widget
```

## Design Principles

### 1. Separation of Concerns
Each module has a single, well-defined responsibility:
- **CLI**: Command parsing and user interaction
- **Trello**: API communication
- **Embeddings**: Text to vector transformation
- **VectorDB**: Vector storage and search
- **MCP**: AI assistant integration

Clear layer boundaries prevent coupling and improve testability.

### 2. Trait-Based Abstractions
Common patterns use traits for extensibility:
- `EmbeddingProvider`: Support multiple embedding backends
- `VectorDB`: Support multiple vector database engines
- `ServerHandler`: MCP server implementation

Benefits:
- Easy to add new implementations
- Compile-time polymorphism
- Type-safe generic facade pattern

### 3. Type Safety
- Strong typing throughout (no stringly-typed APIs)
- `Result<T>` for error handling
- Serde for safe serialization
- JSON schema validation for MCP tools
- No `unwrap()` in production code

### 4. Modularity
- Each component is independently testable
- Clear module boundaries
- Minimal coupling between layers
- Dependency injection pattern

### 5. Configuration Over Hard-Coding
- User config: `~/.config/trellis/config.toml`
- Project config: `trello-project.toml`
- MCP config: `.claude/mcp.json`
- Environment variables for sensitive data (API keys)

## Key Technologies

### Core Dependencies
- **clap**: CLI argument parsing with derive macros
- **tokio**: Async runtime
- **reqwest**: HTTP client with OAuth 1.0a support
- **serde** / **serde_json**: Serialization
- **color-eyre**: Better error messages

### Embeddings
- **fastembed**: Local embedding models
- **reqwest**: HTTP clients for Ollama and Voyage

### Vector Database
- **rusqlite**: SQLite bindings
- **sqlite-vec**: Vector extension for SQLite

### MCP Server
- **rmcp**: MCP protocol implementation (v0.9.x)
- **axum**: HTTP server for SSE transport
- **schemars**: JSON schema generation for tool parameters

### TUI
- **ratatui**: Terminal UI framework
- **crossterm**: Terminal manipulation

## Configuration

### User Configuration (`~/.config/trellocli/config.toml`)
OAuth credentials, API tokens, and default timezone.

```toml
consumer_key = "app-consumer-key"
consumer_secret = "app-consumer-secret"
timezone = "America/Los_Angeles"  # Optional: IANA timezone

[credentials]
token = "user-oauth-token"
token_secret = "user-oauth-token-secret"
```

### Project Configuration (`trello-project.toml`)
Board and embedding settings for project indexing.

```toml
name = "My Project"
description = "Project description"
timezone = "America/New_York"  # Optional: overrides user timezone

[[boards]]
id = "trello-board-id"
name = "Board Name"

[vectordb]
engine = "sqlite"
path = ".trello-vectors.db"
distance = "cosine"  # or "euclidean", "dotproduct"

[embedding]
# Option 1: FastEmbed (local, no API key)
provider = "fastembed"
model = "bge-small-en-v1.5-q"
show_download_progress = true

# Option 2: Ollama (self-hosted)
# provider = "ollama"
# base_url = "http://localhost:11434"
# model = "mxbai-embed-large"

# Option 3: Voyage AI (cloud)
# provider = "voyage"
# api_key_env = "VOYAGE_API_KEY"
# model = "voyage-code-2"

# Optional: Index documentation
[[collections]]
name = "docs"
source = "./docs"
patterns = ["**/*.md"]
```

### MCP Configuration (`.claude/mcp.json`)
Claude Desktop/Code integration.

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

## Testing Strategy

### Unit Tests
- All business logic has unit tests
- Trait implementations tested in isolation
- Mocked dependencies where needed
- Tests in same file as implementation

### Integration Tests
- Excluded by default (require API credentials)
- Can be run with `--ignored` flag
- Test real API interactions
- Require environment variables for credentials

### Coverage
- Target: >80% line coverage
- Run: `cargo llvm-cov --html`
- Reports in `target/llvm-cov/html/index.html`
- Excludes: auth.rs (interactive), tui/* (UI)

## Performance Considerations

### Embeddings
- **FastEmbed**: 10-50ms per embedding (CPU-dependent)
- **Ollama**: 20-100ms (network + GPU)
- **Voyage**: 50-200ms (network latency)
- **Batch processing**: Up to 256 items (FastEmbed), 128 (Voyage)
- **Model size**: ~100MB cached locally (FastEmbed)

### Vector Database
- **Search**: Sub-millisecond for <10k vectors
- **Storage**: ~1KB per card (embedding + metadata)
- **Indexing**: Brute-force (no HNSW yet)
- **Database file**: ~1MB per 1000 cards

### MCP Server
- **STDIO**: Direct process communication (fastest)
- **HTTP/SSE**: Network overhead (~5-10ms per request)
- **Auto-indexing**: Adds ~50-100ms to write operations
- **Concurrent clients**: HTTP supports multiple, STDIO single

## Getting Started

### 1. Authenticate
```bash
cargo run -- auth
```
Opens browser for OAuth flow, saves credentials to `~/.config/trellis/config.toml`.

### 2. Explore Trello Data
```bash
cargo run -- workspaces
cargo run -- boards <workspace-id>
cargo run -- lists <board-id>
cargo run -- cards <list-id>
```

### 3. Set Up Project Indexing
Create `trello-project.toml`:
```toml
[project]
board_id = "your-board-id"

[vectordb]
engine = "sqlite"
path = ".trello-vectors.db"
distance = "Cosine"

[embedding]
provider = "fastembed"
model = "BGESmallENV15"
```

Index your board:
```bash
cargo run -- project index
cargo run -- project status
```

### 4. Start MCP Server
```bash
# For Claude Desktop/Code
cargo run -- mcp --transport stdio

# For web clients
cargo run -- mcp --transport http --port 3000
```

## Further Reading

- **[Embeddings Engine](architecture/embeddings.md)** - Detailed embedding documentation
- **[Vector Database](architecture/vector-database.md)** - Vector DB implementation guide
- **[MCP Server](architecture/mcp.md)** - Complete MCP server reference
- **[Project Indexing](architecture/project-indexing.md)** - Indexing workflow and configuration
- **[Development Patterns](patterns.md)** - Coding patterns and best practices
- **[Testing Guide](testing.md)** - Comprehensive testing documentation
- **[Code Conventions](code-conventions.md)** - Code style and standards
- **[Adding Features](adding-features.md)** - Step-by-step feature development

---

**Last Updated**: 2025-12-29
