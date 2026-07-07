# Project Indexing

The project indexing feature allows you to create vector embeddings of all cards in a Trello board and local documentation files, enabling semantic search and AI-powered retrieval.

## Overview

Instead of manually specifying board IDs and embedding providers via CLI flags, you create a `trello-project.toml` configuration file in your project directory. This file defines:

- The Trello board to index
- The embedding provider to use (FastEmbed, Ollama, or Voyage AI)
- Project metadata (name, description)
- **Documentation collections** (markdown files with optional front matter)

## Quick Start

### 1. Create Configuration File

Copy the example configuration:

```bash
cp trello-project.toml.example trello-project.toml
```

Edit `trello-project.toml`:

```toml
name = "My Project"
board_id = "abc123xyz"
description = "My awesome project board"

[vectordb]
engine = "sqlite"
path = ".trello-vectors.db"
distance = "cosine"

[embedding]
provider = "fastembed"
model = "bge-small-en-v1.5-q"
show_download_progress = true
```

### 2. Index Cards

Run the index command from your project directory:

```bash
trellis project index
```

This will:
- Fetch all cards from the specified board
- Generate embeddings for each card
- Store vectors in the configured database

### 3. Check Status

View which cards are indexed:

```bash
trellis project status
```

This shows a table of all cards with their indexing status.

## Configuration Reference

### Project Settings

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `name` | String | Yes | Project name (used for collection naming) |
| `board_id` | String | Yes | Trello board ID to index |
| `description` | String | No | Optional project description |
| `vectordb` | Object | Yes | Vector database configuration |
| `embedding` | Object | Yes | Embedding provider configuration |

### Vector Database Configuration

| Field | Type | Required | Default | Description |
|-------|------|----------|---------|-------------|
| `engine` | String | Yes | - | Database engine (currently only "sqlite") |
| `path` | String | Yes | - | Path to database file (relative or absolute) |
| `distance` | String | No | "cosine" | Distance metric: "cosine", "euclidean", or "dot" |

**Distance Metrics:**
- `cosine` - Measures angular similarity (recommended for most embeddings)
- `euclidean` - Measures straight-line distance in vector space
- `dot` - Dot product similarity (assumes normalized vectors)

### Embedding Providers

#### FastEmbed (Local)

Best for: Privacy, offline use, no API costs

```toml
[vectordb]
engine = "sqlite"
path = ".trello-vectors.db"
distance = "cosine"

[embedding]
provider = "fastembed"
model = "bge-small-en-v1.5-q"
show_download_progress = true
```

**Available Models:**
- `bge-small-en-v1.5` - 384 dimensions, good quality
- `bge-small-en-v1.5-q` - 384 dimensions, quantized (faster)
- `bge-base-en-v1.5` - 768 dimensions, better quality
- `bge-large-en-v1.5` - 1024 dimensions, best quality
- `all-minilm-l6-v2` - 384 dimensions
- `nomic-embed-text-v1.5` - 768 dimensions
- `multilingual-e5-large` - 1024 dimensions (multilingual)

#### Ollama (Self-Hosted)

Best for: GPU acceleration, custom models

```toml
[vectordb]
engine = "sqlite"
path = ".trello-vectors.db"
distance = "cosine"

[embedding]
provider = "ollama"
base_url = "http://localhost:11434"
model = "mxbai-embed-large"
timeout_secs = 30
```

**Setup:**
```bash
# Install Ollama
brew install ollama  # macOS
# or download from https://ollama.ai

# Pull model
ollama pull mxbai-embed-large

# Run server
ollama serve
```

**Available Models:**
- `mxbai-embed-large` - 1024 dimensions
- `nomic-embed-text` - 768 dimensions
- `all-minilm` - 384 dimensions

#### Voyage AI (Cloud)

Best for: Production use, highest quality

```toml
[vectordb]
engine = "sqlite"
path = ".trello-vectors.db"
distance = "cosine"

[embedding]
provider = "voyage"
model = "voyage-2"
api_key_env = "VOYAGE_API_KEY"
```

**Setup:**
```bash
export VOYAGE_API_KEY="your-api-key-here"
```

**Available Models:**
- `voyage-2` - 1024 dimensions (general purpose)
- `voyage-code-2` - 1536 dimensions (code-optimized)
- `voyage-lite-02-instruct` - 1024 dimensions (lightweight)

## Database Storage

### Configuration

The vector database is explicitly configured in `trello-project.toml`:

```toml
[vectordb]
engine = "sqlite"           # Database engine
path = ".trello-vectors.db" # Database file location
distance = "cosine"         # Distance metric
```

### Path Handling

- **Relative paths**: Resolved relative to the current directory
  - Example: `.trello-vectors.db` → `./project-dir/.trello-vectors.db`
- **Absolute paths**: Used as-is
  - Example: `/var/data/vectors.db`

### Collection Naming

Each project gets its own collection: `project_{sanitized_name}`

Project names are sanitized for use in collection names:
- Spaces become underscores
- Special characters become underscores
- Converted to lowercase

Example: `"My Project 2024"` → `project_my_project_2024`

### Distance Metrics

Choose the appropriate metric for your use case:

- **Cosine** (recommended): Measures angle between vectors, ignoring magnitude
  - Best for: Most embedding models, text similarity
  - Range: -1 to 1 (higher is more similar)

- **Euclidean**: Measures straight-line distance in vector space
  - Best for: When vector magnitude matters
  - Range: 0 to ∞ (lower is more similar)

- **Dot Product**: Computes dot product of vectors
  - Best for: Normalized vectors, some specific models
  - Range: -∞ to ∞ (higher is more similar)

## Indexing Process

When you run `trellis project index`:

1. **Fetch Cards**: Retrieves all cards from the board
2. **Create Searchable Text**: Combines card name, description, and labels
3. **Generate Embeddings**: Creates vector representations
4. **Store Vectors**: Saves to SQLite database with metadata
5. **Update Tracking**: Marks cards as indexed

### Searchable Text Format

Each card is converted to searchable text:

```
{Card Name} | {Description} | Labels: {Label1, Label2}
```

Example:
```
Implement authentication | Add OAuth2 login flow | Labels: Backend, Priority
```

### Metadata Stored

Each indexed card includes:
- `card_id`: Trello card ID
- `name`: Card name
- `desc`: Card description
- `board_id`: Board ID
- `list_id`: List ID
- `url`: Card URL
- `labels`: Array of label names
- `closed`: Whether card is archived
- `pos`: Card position

## Re-indexing

Running `project index` again will:
- Update existing card embeddings
- Add new cards
- Keep removed cards in the database (they won't match board cards in status)

## Commands

### `project index`

Index all cards from the configured board.

```bash
trellis project index
```

**Output:**
```
Project: My Project
Board ID: abc123

Fetching cards from board...
Found 42 cards

Initializing embedding provider...
Using FastEmbed model: bge-small-en-v1.5-q (dimension: 384)

Initializing vector database...
Engine: SQLite (sqlite-vec)
Creating collection 'project_my_project'...
Distance metric: Cosine

Indexing 42 cards...
[====================] 42/42

Indexing complete!
  New cards indexed: 38
  Cards updated: 4
  Total cards in collection: 42

Database location: .trello-vectors.db
```

### `project status`

Show indexing status of all cards.

```bash
trellis project status
```

**Output:**
```
Project: My Project
Board ID: abc123
Vector DB Engine: SQLite (sqlite-vec)

Collection: project_my_project
Dimension: 384
Distance metric: Cosine
Total indexed cards: 42

Indexed Cards:

┌─────────────────────────────┬──────────────┬──────────────┐
│ Name                        │ Status       │ ID           │
├─────────────────────────────┼──────────────┼──────────────┤
│ Implement authentication    │ ✓ Indexed    │ abc123       │
│ Add user dashboard          │ ✓ Indexed    │ def456       │
│ Fix login bug               │ Not indexed  │ ghi789       │
└─────────────────────────────┴──────────────┴──────────────┘

Summary: 41/42 cards indexed
```

## Troubleshooting

### Configuration not found

**Error:** `Project configuration not found`

**Solution:** Create `trello-project.toml` in the current directory

### Invalid board ID

**Error:** `API request failed with status 404`

**Solution:** Check that `board_id` in your config is correct. Get it from the board URL.

### Ollama connection refused

**Error:** `Ollama server not responding`

**Solution:**
```bash
# Start Ollama
ollama serve

# Check if model is available
ollama list
```

### Voyage API key not found

**Error:** `Environment variable 'VOYAGE_API_KEY' not found`

**Solution:**
```bash
export VOYAGE_API_KEY="your-key-here"
```

### Out of memory (FastEmbed)

**Solution:** Use a smaller model:
- Switch from `bge-large-en-v1.5` to `bge-small-en-v1.5-q`

## Example Workflow

```bash
# 1. Set up project
cd my-project
cp path/to/trello-project.toml.example trello-project.toml

# 2. Edit configuration
vim trello-project.toml
# Set board_id, choose embedding provider

# 3. Index cards
trellis project index

# 4. Check status
trellis project status

# 5. Re-index after board changes
trellis project index
```

## Best Practices

### Choosing an Embedding Provider

- **Development/Testing**: Use FastEmbed (free, fast, offline)
- **GPU Available**: Use Ollama for better performance
- **Production**: Use Voyage AI for best quality

### Model Selection

- **Small projects (<100 cards)**: Use any model
- **Large projects (>1000 cards)**: Use quantized models for speed
- **Multilingual**: Use `multilingual-e5-large`
- **Code-heavy descriptions**: Use `voyage-code-2` (Voyage only)

### Update Frequency

- Re-index after significant board changes
- For active boards, consider weekly re-indexing
- Automation: Add to CI/CD or use cron job

## Documentation Indexing

In addition to Trello cards, you can index local documentation files (markdown) for semantic search.

### Collections Configuration

Add `[[collections]]` sections to your `trello-project.toml`:

```toml
[project]
name = "My Project"
board_id = "abc123xyz"

[vectordb]
engine = "sqlite"
path = ".trello-vectors.db"
distance = "cosine"

[embedding]
provider = "fastembed"
model = "bge-small-en-v1.5-q"

# Documentation collection
[[collections]]
name = "docs"
content_type = "documentation"
source = "./docs"
patterns = ["**/*.md"]

# Multiple collections supported
[[collections]]
name = "designs"
content_type = "documentation"
source = "./designs"
patterns = ["*.md"]

# Collection with custom embedding provider
[[collections]]
name = "api-docs"
content_type = "documentation"
source = "./api"
patterns = ["**/*.md"]
[collections.embedding]
provider = "voyage"
model = "voyage-2"
api_key_env = "VOYAGE_API_KEY"
```

### Collection Fields

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `name` | String | Yes | Collection name (used for filtering searches) |
| `content_type` | String | Yes | Type of content: `"documentation"` or `"cards"` |
| `source` | String | Yes | Root directory containing documents |
| `patterns` | Array | No | Glob patterns to match files (defaults to `["**/*.md"]`) |
| `embedding` | Object | No | Override default embedding provider |
| `distance` | String | No | Override default distance metric |

### Glob Patterns

- `*.md` - Markdown files in root directory only
- `**/*.md` - All markdown files recursively
- `docs/**/*.md` - All markdown in docs/ subdirectory
- `*.{md,txt}` - Multiple extensions

### Front Matter Support

Documents can include YAML or TOML front matter for metadata:

**YAML Front Matter:**
```markdown
---
title: Getting Started Guide
description: How to set up and configure the project
tags:
  - tutorial
  - setup
  - beginner
---

# Getting Started

Content here...
```

**TOML Front Matter:**
```markdown
+++
title = "API Reference"
description = "Complete API documentation"
tags = ["api", "reference"]
+++

# API Reference

Content here...
```

### Searchable Text Generation

Documents are converted to searchable text combining:
1. **Title** (from front matter or filename)
2. **Description** (from front matter)
3. **Tags** (repeated for weighting)
4. **Content** (full document body)

Example generated text:
```
Getting Started Guide | How to set up and configure the project | Tags: tutorial, setup, beginner | # Getting Started...
```

### Incremental Indexing

The documentation indexer supports incremental updates:

- **New files**: Automatically indexed
- **Changed files**: Re-indexed (detected via content hash)
- **Deleted files**: Removed from index
- **Unchanged files**: Skipped (fast re-indexing)

### CLI Commands

```bash
# Index all collections (Trello + documentation)
trellis project index

# Check indexing status
trellis project status
```

### MCP Tools for Documentation

Two new MCP tools support documentation search:

#### `index_documentation`
Index a documentation collection from the project config.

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

**Error cases:**
- Collection not found in `trello-project.toml`
- Collection missing required `source` field

**Use when:**
- Initial setup after adding `[[collections]]` to config
- After adding/modifying documentation files
- Periodic full re-indexing

#### `search_documentation`
Search indexed documentation using natural language.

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
  "limit": 5
}
```

**Returns:**
- Document title, description, tags
- File path (relative to source)
- Content snippet
- Similarity score

### Config Change Detection

The system automatically detects when collection configuration changes:

- **Embedding provider changed**: Triggers full re-index
- **Distance metric changed**: Triggers full re-index
- **Patterns changed**: Re-discovers files
- **Source directory changed**: Re-indexes from new location

Check status with:
```bash
trellis project status
```

This shows which collections need re-indexing due to config changes.

### Performance

Benchmark results (100 documents, varied sizes):

| Operation | Target | Result |
|-----------|--------|--------|
| Index 100 docs | < 30s | 0.78s |
| Search query | < 500ms | 0.73ms |
| Document discovery | < 100ms | 0.44ms |
| Incremental re-index | < 500ms | 95ms |

## Future Enhancements

Planned features:
- [ ] `project search` - Semantic search across indexed cards
- [ ] `project sync` - Incremental updates (only changed cards)
- [ ] `project export` - Export embeddings for external use
- [ ] Multiple board support
- [ ] Custom field indexing
- [ ] Attachment text extraction
