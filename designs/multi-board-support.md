# Multi-Board Support Design

**Status:** Implemented ✅
**Created:** 2025-12-06
**Author:** Claude Code

## Decisions Summary

| Section | Decision |
|---------|----------|
| Q1: Configuration Strategy | **Option B** - Board objects with metadata (`[[boards]]`) |
| Q2: Collection Organization | **Option A** - One collection per board (enables future board-specific workflows) |
| Q3: Search Experience | **Option B** - board_id required, agent receives context about each board |
| Q4: Write Operations | **Agent infers** - Agent determines target board from context |
| Q5: Indexing Strategy | **Option B** - Selective indexing + MCP supports all boards + auto-index on write |
| Q6: Backward Compatibility | **Version-based** - Store app version in DB, mismatch deletes and recreates |
| Q7: Discovery & Navigation | **Option B** - `get_project_context()` returns summaries, `get_board_context(board_id)` for details |

## Overview

This design document explores adding support for multiple Trello boards within a single Trellis project. Currently, `trello-project.toml` supports only a single `board_id`, limiting users to one board per project.

## Problem Statement

Users often work with multiple related Trello boards:
- **Team structure**: Development, Marketing, Operations boards in one workspace
- **Project phases**: Planning, Sprint, Archive boards
- **Cross-functional**: Feature board + Bug board + Documentation board

Currently, users must either:
1. Create separate `trello-project.toml` files per board
2. Manually switch board_id configuration
3. Run separate Trellis instances

This creates friction for semantic search across related work.

## Current Architecture

### Configuration (trello-project.toml)
```toml
name = "Trellis Development"
board_id = "692d0e2fbbb6b18c34fe2491"  # Single board only
```

### Vector Database Organization
- One collection per project: `project_trellis_development`
- Cards stored with `board_id` in payload metadata
- No filtering infrastructure currently implemented

### Key Files
| File | Current Role |
|------|--------------|
| `src/project_config.rs` | Parses single `board_id` |
| `src/vectordb/sqlite.rs` | Single collection operations |
| `src/mcp/tools/trello/index.rs` | Indexes one board |
| `src/mcp/tools/trello/search.rs` | Search without board filtering |

---

## Ideation Questions

### Configuration Strategy

**Q1: How should multiple boards be configured?**

**Option A: Flat board array**
```toml
name = "Company Workspace"
boards = ["board_id_1", "board_id_2", "board_id_3"]
```
- Simple, minimal config
- No per-board customization
- Board names fetched from API

**Option B: Board objects with metadata** ✅ SELECTED
```toml
name = "Company Workspace"

[[boards]]
id = "board_id_1"
name = "Development"
description = "Engineering tasks"

[[boards]]
id = "board_id_2"
name = "Marketing"
description = "Marketing campaigns"
```
- More verbose
- Allows offline board naming
- Supports per-board configuration

**Option C: Workspace-based auto-discovery**
```toml
name = "Company Workspace"
workspace_id = "workspace_id"
include_boards = ["board_id_1", "board_id_2"]  # Optional filter
exclude_boards = ["archive_board_id"]           # Optional exclusion
```
- Discovers boards automatically
- Can index entire workspace
- More dynamic

**Questions to resolve:**
- Should we support per-board embedding configurations?
- Should boards be auto-discovered or explicitly listed?
- How do we handle boards the user doesn't have access to?

---

### Collection Organization

**Q2: How should cards be organized in the vector database?**

**Option A: One collection per board** ✅ SELECTED
```
Collection: board_692d0e2fbbb6b18c34fe2491
Collection: board_abc123def456789
```
- Clear separation
- Independent re-indexing
- More SQLite tables
- Enables future board-specific workflows

**Option B: Single collection with board_id filter**
```
Collection: project_company_workspace
  - All cards from all boards
  - Filter by payload.board_id during search
```
- Simpler schema
- Unified search by default
- Requires filter implementation

**Option C: Hybrid - configurable per project**
```toml
[vectordb]
strategy = "per_board"  # or "unified"
```
- Maximum flexibility
- More complexity

**Questions to resolve:**
- Do users typically want to search across boards or within one board?
- What's the performance impact of collection-per-board vs filtering?
- Should collection strategy be configurable or opinionated?

---

### Search Experience

**Q3: How should multi-board search work?**

**Option A: Default to all boards, optional filter**
```rust
search_cards(query: "authentication bug")  // Searches all boards
search_cards(query: "authentication bug", board_id: "...")  // Single board
```

**Option B: Require explicit board selection** ✅ SELECTED
```rust
search_cards(query: "authentication bug", board_id: "...")  // Required
search_all_boards(query: "authentication bug")  // Explicit cross-board
```
- Agent receives context about each board to make informed decisions

**Option C: Context-aware defaults**
```rust
// If user recently worked on a board, default to that
// If no context, search all boards
search_cards(query: "authentication bug")
```

**Questions to resolve:**
- What's the expected default behavior?
- Should search results show board context (board name, board color)?
- How to handle result ranking across boards with different activity levels?

---

### Write Operations

**Q4: How should card creation work with multiple boards?**

**Option A: Explicit board/list selection**
```rust
create_card(
    list_id: "...",  // List implies board
    name: "New task"
)
```
- No change from current behavior
- User must know the list_id

**Option B: Board + list selection**
```rust
create_card(
    board_id: "...",  // Optional, for validation
    list_id: "...",
    name: "New task"
)
```
- Board_id validates list belongs to it
- Better error messages

**Option C: Named board/list selection**
```rust
create_card(
    board: "Development",  // By name or ID
    list: "To Do",         // By name or ID
    name: "New task"
)
```
- More user-friendly
- Requires name resolution
- Ambiguity if multiple lists named "To Do"

**Decision: Agent Infers Board** ✅ SELECTED
- Agent uses board context (from `get_project_context()`) to determine the appropriate board
- Agent infers target board based on card content/nature
- List ID still required for the actual API call

---

### Indexing Strategy

**Q5: How should multi-board indexing work?**

**Option A: Index all boards together**
```bash
trellis project index  # Indexes all configured boards
```
- Simple command
- May be slow for many boards

**Option B: Selective board indexing** ✅ SELECTED
```bash
trellis project index                    # All boards
trellis project index --board board_id   # Single board
trellis project index --boards b1,b2     # Multiple specific boards
```
- More control
- MCP tool supports indexing all boards at once
- Auto-index on card creation/update (routes to correct board collection)

**Option C: Incremental/smart indexing**
```bash
trellis project index  # Only indexes changed boards
```
- Efficient
- Requires change tracking per board
- More complex implementation

**Questions to resolve:**
- How often do users need to re-index?
- Should we track last-indexed timestamps per board?
- What's the expected latency for indexing 10+ boards?

---

### Backward Compatibility

**Q6: How do we handle migration from single to multi-board?**

**Option A: Auto-migration on startup**
```toml
# Old format
board_id = "abc123"

# Auto-converted internally to:
boards = [{ id = "abc123" }]
```
- Seamless upgrade
- Old configs continue to work

**Option B: Explicit migration required**
```bash
trellis project migrate  # Converts config format
```
- User controls migration timing
- Cleaner separation

**Option C: Deprecation warning**
```
Warning: Single board_id is deprecated. Please update to:
[[boards]]
id = "abc123"
```
- Gradual transition
- Config format eventually changes

**Decision: Version-based Database Recreation** ✅ SELECTED
- Store major version in `~/.trellis/version`
- On startup, compare stored major version with app's current major version
- Recreate DB if: major version mismatch OR version file missing (first run after this change)
- Minor/patch version changes don't trigger recreation
- No schema migrations needed - clean slate approach

---

### Discovery & Navigation

**Q7: How should get_project_context work with multiple boards?**

**Option A: Return all boards' context**
```json
{
  "project_name": "Company",
  "boards": [
    {
      "id": "board1",
      "name": "Development",
      "lists": [...],
      "labels": [...]
    },
    {
      "id": "board2",
      "name": "Marketing",
      "lists": [...],
      "labels": [...]
    }
  ]
}
```
- Complete picture
- Large response for many boards

**Option B: Summary + detail on demand** ✅ SELECTED
```rust
get_project_context()       // Returns board summaries (id, name, description) for ALL boards
get_board_context(board_id) // Returns full board details (lists, labels)
```
- Lighter initial response
- Two-step workflow
- Agent gets full project context to understand where to search/write

**Option C: Paginated/filtered context**
```rust
get_project_context(boards: ["board1", "board2"])  // Specific boards
```
- Flexible
- More parameters

**Questions to resolve:**
- How much data should get_project_context return?
- Is board selection per-call better than global defaults?
- Should labels be merged across boards or kept separate?

---

## Technical Considerations

### Version Tracking

Store app version in dotfiles:
```
~/.trellis/version    # Contains major version (e.g., "2")
```

On startup:
1. Read `~/.trellis/version`
2. Compare **major version** with app's current major version
3. If major version mismatch OR version file missing:
   - Delete `.trello-vectors.db`
   - Prompt user to re-index
   - Update version file
4. Minor/patch version changes: no action needed

No schema migrations needed - database is recreated only on major version change.

### Filter Implementation

The codebase has `Filter` and `FilterCondition` types but they're not implemented:
```rust
// src/vectordb/types.rs - EXISTS but unused
pub struct Filter {
    pub conditions: Vec<FilterCondition>,
    pub operator: FilterOperator,
}
```

This needs to be completed for board filtering.

### Performance Considerations

- Collection count: SQLite handles many tables well, but thousands may be an issue
- Cross-board search: May need to query multiple collections and merge results
- Indexing: Parallel indexing of multiple boards could speed things up

---

## Resolved Questions Summary

| # | Question | Decision |
|---|----------|----------|
| 1 | Config format | Board objects with metadata (`[[boards]]`) |
| 2 | Collection strategy | One collection per board |
| 3 | Search default | board_id required, agent receives context |
| 4 | Create behavior | Agent infers board from context |
| 5 | Index granularity | Selective + all boards + auto-index on write |
| 6 | Migration path | Version in DB, mismatch deletes/recreates |
| 7 | Context response | Summary + on-demand details |

---

## Next Steps

1. Update `ProjectConfig` to support `[[boards]]` array
2. Implement one collection per board in vectordb
3. Add `get_board_context(board_id)` MCP tool
4. Update `get_project_context()` to return all board summaries
5. Add version tracking in `~/.trellis/version`
6. Update CLI with `--board` flag for selective indexing
7. Update search tools to require board_id parameter

---

## Manual Testing Results (2025-12-07)

### Prerequisites
- [x] Configure `trello-project.toml` with multiple boards ✅
- [x] Ensure Trello authentication is configured (`trellis auth`) ✅

### CLI Tests

#### Project Indexing
- [x] `trellis project index` - indexes ALL configured boards ✅
- [x] `trellis project index --board <valid_id>` - indexes only specified board ✅
- [x] `trellis project index --board <id1> --board <id2>` - indexes multiple specific boards ✅
- [x] `trellis project index --board <invalid_id>` - shows error with available boards ✅
- [x] `trellis project status` - shows per-board indexing status ✅

### MCP Tool Tests

#### Discovery Tools
- [x] `get_project_context` - returns project info + board summaries for ALL boards ✅
- [x] `get_board_context(board_id)` - returns full details (lists, labels) for specific board ✅
- [x] `get_board_context(invalid_id)` - returns error with helpful message ✅

#### Search Tools
- [x] `search_cards(query, board_id)` - searches within specific board ✅
- [x] `search_cards(query, invalid_board_id)` - returns error ✅
- [x] `get_card_by_id(card_id)` - finds card across all indexed boards ✅
- [x] `get_cards_by_ids(card_ids)` - batch retrieval works ✅
- [x] `get_cards_by_ids` with mixed valid/invalid IDs - returns found cards + not_found list ✅

#### Indexing Tools
- [x] `index_project` (no params) - indexes all configured boards ✅
- [x] `index_project(board_id)` - indexes only specified board ✅
- [x] `index_project(invalid_board_id)` - returns error ✅
- [x] `reindex_card(card_id)` - reindexes card in correct board collection ✅

#### Write Operations
- [x] `create_card(list_id, name)` - creates card and auto-indexes to correct board collection ✅
- [x] `update_card(card_id, ...)` - updates and reindexes in correct collection ✅
- [x] `move_card(card_id, list_id)` - moves card between lists (same board) ✅

### Version/Migration Tests
- [x] Delete `~/.trellis/version` and restart - triggers DB recreation warning ✅
- [x] Modify major version in file - triggers DB recreation on next startup ✅

### Bug Fixed During Testing
- `src/vectordb/sqlite.rs:61` - `reset()` was dropping wrong table name (`_collection_metadata` instead of `__collections`)

---

## Appendix: Files Requiring Changes

| File | Change Type | Priority |
|------|-------------|----------|
| `src/project_config.rs` | Config parsing for `[[boards]]` | High |
| `src/vectordb/sqlite.rs` | Collection-per-board support | High |
| `src/mcp/tools/trello/index.rs` | Multi-board indexing | High |
| `src/mcp/tools/trello/search.rs` | Board filtering | High |
| `src/mcp/tools/trello/discovery.rs` | `get_board_context()` + context updates | Medium |
| `src/mcp/tools/trello/write.rs` | Validation | Low |
| `src/mcp/server.rs` | Version check on startup | Medium |
| `src/cli/project.rs` | CLI `--board` flag | Medium |
| `~/.trellis/version` | New file for version tracking | Medium |
