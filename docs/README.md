# Trellis Documentation

Welcome to the Trellis documentation. Trellis is a Rust-based CLI and MCP server for Trello with semantic search capabilities powered by vector embeddings.

## Quick Start

```bash
# 1. Authenticate with Trello
cargo run -- auth

# 2. Explore your Trello data
cargo run -- workspaces
cargo run -- boards <workspace-id>
cargo run -- lists <board-id>
cargo run -- cards <list-id>

# 3. Set up semantic search
# Create trello-project.toml, then:
cargo run -- project index
cargo run -- project status

# 4. Start MCP server (for Claude Desktop/Code)
cargo run -- mcp --transport stdio
```

## Documentation

### Core Architecture

**[Architecture](architecture/architecture.md)** - Complete system architecture
- System overview and design principles
- All 6 core components (CLI, API, Embeddings, Vector DB, MCP, Projects)
- Data flow patterns
- Module organization
- Getting started guide

#### Component Details

- **[Embeddings Engine](architecture/embeddings.md)** - Text-to-vector transformation
  - FastEmbed (local), Ollama (self-hosted), Voyage AI (cloud)
  - 10+ models, batch processing, thread-safe operations

- **[Vector Database](architecture/vector-database.md)** - SQLite-backed semantic search
  - Cosine/Euclidean/DotProduct similarity
  - Metadata filtering, sub-millisecond search

- **[MCP Server](architecture/mcp.md)** - AI assistant integration
  - 14 tools for card management, semantic search, and documentation
  - STDIO (Claude Desktop) and HTTP/SSE (web) transports

- **[Project Indexing](architecture/project-indexing.md)** - Board and documentation indexing
  - Configuration with `trello-project.toml`
  - CLI commands and usage
  - **Documentation collections** with YAML/TOML front matter
  - Incremental indexing with change detection

### Development Guides

**[Development Patterns](patterns.md)** - Common patterns and best practices
- Module organization
- Error handling
- Testing patterns
- Code structure

**[Adding Features](adding-features.md)** - Step-by-step feature development
- CLI commands
- API integrations
- UI components
- MCP tools

**[Testing Guide](testing.md)** - Testing strategy and coverage
- Unit tests
- Integration tests
- Coverage goals (>80%)
- Running tests

**[Code Conventions](code-conventions.md)** - Coding standards
- Naming conventions
- File organization
- Documentation style
- Git workflow

### Examples

**[Code Examples](examples/)** - Working code samples
- `embeddings_vectordb_integration.rs` - Full embeddings + vector DB example

## Technology Stack

### Core
- **Language**: Rust (edition 2024)
- **CLI**: clap (derive macros)
- **Async**: tokio
- **HTTP**: reqwest (OAuth 1.0a)
- **Errors**: color-eyre

### Embeddings & Search
- **fastembed**: Local embedding models
- **rusqlite** + **sqlite-vec**: Vector database
- **rmcp**: MCP server (v0.9.x)
- **axum**: HTTP/SSE transport

### UI
- **ratatui**: Terminal UI framework
- **crossterm**: Terminal manipulation
- **indicatif**: Progress indicators

## Key Features

### 1. Trello CLI
Full command-line interface for Trello operations:
- OAuth 1.0a authentication
- Workspace, board, list, and card management
- Table and JSON output formats
- Interactive TUI for board details

### 2. Semantic Search
Vector-based semantic search over Trello cards and documentation:
- Natural language queries
- Multiple embedding backends
- Fast SQLite storage
- Project-based indexing
- **Documentation collections** with front matter support

### 3. MCP Server
Model Context Protocol server for AI assistants:
- 20+ tools (create, update, search, discover, analysis, documentation)
- Auto-indexing on writes
- Dual transport (STDIO, HTTP/SSE)
- Claude Desktop/Code integration

### 4. Card Hierarchy & Roadmaps
Structured card organization with YAML frontmatter:
- **Types**: epic, feature, task, chore, docs
- **Parent-child relationships** via frontmatter
- **Status derivation** from list names (completed, in-progress, planned)
- **Roadmap generation** to YAML format
- **Frontmatter validation** for hierarchy integrity

### 5. Timezone Support
Configurable date/time handling:
- User-level timezone in `~/.config/trellocli/config.toml`
- Project-level override in `trello-project.toml`
- System timezone fallback
- Display format: `2025-01-15 17:00 PST (01:00 UTC)`

## Project Structure

```
trellis/
├── src/
│   ├── main.rs           # Entry point
│   ├── lib.rs            # Library exports
│   ├── auth.rs           # OAuth 1.0a authentication
│   ├── config.rs         # User configuration
│   ├── datetime.rs       # Timezone and date utilities
│   ├── dto.rs            # Data transfer objects
│   ├── project_config.rs # Project configuration
│   ├── version.rs        # Version info
│   │
│   ├── cli/              # Command handlers
│   ├── trello/           # API client
│   ├── embeddings/       # Embedding providers
│   ├── vectordb/         # Vector storage
│   ├── mcp/              # MCP server
│   │   └── tools/
│   │       ├── trello/   # Card tools (search, write, analysis)
│   │       └── documentation/  # Doc tools
│   ├── models/           # Shared models for vector DB
│   │   ├── card_payload.rs   # Card payload creation & formatting
│   │   └── frontmatter.rs    # YAML frontmatter parsing
│   ├── documentation/    # Doc discovery & indexing
│   └── tui/              # Terminal UI
│
├── docs/
│   ├── architecture/     # Architecture documentation
│   ├── examples/         # Code examples
│   └── *.md              # Development guides
│
└── tests/                # Integration tests
```

## Configuration Files

### User Config (`~/.config/trellocli/config.toml`)
OAuth credentials, API tokens, and default timezone (created by `auth` command).

```toml
consumer_key = "your-consumer-key"
consumer_secret = "your-consumer-secret"
timezone = "America/Los_Angeles"  # Optional: default timezone

[credentials]
token = "oauth-token"
token_secret = "oauth-token-secret"
```

### Project Config (`trello-project.toml`)
Board, embedding, and documentation settings for semantic search:
```toml
name = "My Project"
description = "Project description"
timezone = "America/New_York"  # Optional: overrides user timezone

[[boards]]
id = "your-board-id"
name = "Board Name"

[vectordb]
engine = "sqlite"
path = ".trello-vectors.db"
distance = "cosine"

[embedding]
provider = "fastembed"  # or "ollama", "voyage"
model = "bge-small-en-v1.5-q"

# Optional: Index documentation files
[[collections]]
name = "docs"
source = "./docs"
patterns = ["**/*.md"]
```

### MCP Config (`.mcp.json`)
Claude Desktop/Code integration:
```json
{
  "mcpServers": {
    "trellis": {
      "command": "./target/release/trellis",
      "args": ["mcp", "--transport", "stdio"]
    }
  }
}
```

Build the release binary first: `cargo build --release`

## Development Workflow

```bash
# Run tests
cargo test

# Check code quality
cargo fmt && cargo clippy

# Generate coverage report
cargo llvm-cov --html
# Open target/llvm-cov/html/index.html

# Build release
cargo build --release
```

## Design Philosophy

Trellis demonstrates:
- **Clean Architecture** - Clear separation of concerns
- **Trait-Based Design** - Extensible provider patterns
- **Type Safety** - Strong typing, Result<T> for errors
- **Modularity** - Independent, testable components
- **Configuration** - TOML files, not hard-coded values

## Getting Help

When working on this codebase:

1. **Understand the system** → Read [Architecture](architecture/architecture.md)
2. **Learn the patterns** → Review [Development Patterns](patterns.md)
3. **Add features** → Follow [Adding Features](adding-features.md)
4. **Write tests** → Check [Testing Guide](testing.md)
5. **Follow standards** → Use [Code Conventions](code-conventions.md)

## Performance

- **Embeddings**: 10-50ms per card (FastEmbed, local)
- **Vector Search**: Sub-millisecond for <10k cards
- **MCP STDIO**: Direct process communication (fastest)
- **Database**: ~1MB per 1000 indexed cards

## Contributing

1. Fork and clone the repository
2. Read the architecture documentation
3. Follow code conventions
4. Write tests for new features
5. Ensure >80% code coverage
6. Submit pull request

---

**Version**: 0.1.0
**Rust Edition**: 2024
**Last Updated**: 2025-12-29
