# Trellis

Turn a Trello board into a **semantically-searchable project backend**. Trellis is a Rust [MCP](https://modelcontextprotocol.io) server — with a CLI and TUI — that lets AI assistants and humans query, create, and organize Trello cards by *meaning*, not just keywords.

Cards are embedded locally and stored in a vector database, so a search for "authentication bugs" or "performance work" returns the right cards — which you can then create, update, and move through a typed **epic → feature → task** hierarchy.

## Highlights

- **MCP server** — exposes Trello to AI assistants (Claude, etc.): project/board context, semantic card search, and card CRUD as tools.
- **Semantic search** — local, offline embeddings via [FastEmbed](https://github.com/qdrant/fastembed) (or Ollama / Voyage), stored in SQLite or Qdrant.
- **Typed cards** — epics, features, tasks, designs, chores, docs — with YAML frontmatter and parent/child hierarchy.
- **Indexing** — index board cards *and* Markdown docs/designs for retrieval.
- **Three interfaces** — MCP (stdio), a CLI, and a terminal UI.

## Quickstart

```bash
cargo build --release

# authenticate with the Trello API
trellis auth

# configure a board
cp trello-project.toml.example trello-project.toml
#   → set your board id + embedding provider

# index the board's cards
trellis project index
trellis project status
```

### Use as an MCP server

Add to your MCP client config:

```json
{
  "mcpServers": {
    "trellis": { "command": "trellis", "args": ["mcp", "--transport", "stdio"] }
  }
}
```

Then ask your assistant to search, create, and organize cards by meaning.

## Configuration

`trello-project.toml` defines your boards, embedding provider (FastEmbed / Ollama / Voyage), vector store (SQLite / Qdrant), and which docs to index. See [`trello-project.toml.example`](./trello-project.toml.example).

## License

[MIT](./LICENSE) © 2026 Esteban Dorador
