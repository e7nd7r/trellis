# Models Refactoring Plan

**Status:** Proposed
**Created:** 2025-12-07

## Overview

Extract duplicated code and data structures into the `src/models/` folder to centralize domain models shared between MCP and CLI, reduce duplication, and improve maintainability.

## Current State

We recently created `src/models/card_payload.rs` to centralize card payload creation logic that was duplicated between MCP tools and CLI. This pattern should be extended to other areas of the codebase.

## Refactoring Candidates

### 1. Metadata JSON Builders (High Priority)

**Problem:** Repeated `json!({...})` macros construct metadata objects for API responses in multiple locations.

**Locations:**
- `src/mcp/tools/trello/discovery.rs` - Workspace, Board, List, Label metadata
- `src/mcp/tools/trello/index.rs` - Board result metadata
- `src/mcp/tools/documentation/index.rs` - Documentation metadata

**Solution:** Create `src/models/responses.rs` with typed structs:
```rust
pub struct WorkspaceSummary { id, name, display_name }
pub struct BoardSummary { id, name, description, closed, url }
pub struct ListSummary { id, name, closed, pos }
pub struct LabelSummary { id, name, color }
```

### 2. MCP Error Builders (Medium Priority)

**Problem:** Identical error creation helper functions duplicated in two modules.

**Locations:**
- `src/mcp/tools/trello/mod.rs` - `internal_error()`, `invalid_params()`, `invalid_request()`, `resource_not_found()`
- `src/mcp/tools/documentation/mod.rs` - Same functions duplicated

**Solution:** Create `src/models/mcp_errors.rs` with shared error builders.

### 3. Search Result Models (Medium Priority)

**Problem:** Search result types defined in MCP types but are really domain models.

**Locations:**
- `src/mcp/types.rs` - `SearchResult`
- `src/mcp/tools/documentation/search.rs` - `DocSearchResult` (duplicates pattern)

**Solution:** Create `src/models/search_results.rs` with unified search result types.

### 4. Operation Result Models (Low-Medium Priority)

**Problem:** MCP operation result types couple response format to MCP layer.

**Locations:**
- `src/mcp/types.rs` - `IndexingStatus`, `CreateCardResult`, `UpdateCardResult`, `CardInfo`

**Solution:** Move to `src/models/operation_results.rs`.

### 5. Tool Parameter Models (Low Priority)

**Problem:** Query parameter structs scattered across tool files.

**Locations:**
- `src/mcp/tools/trello/discovery.rs` - `ListBoardsParams`, etc.
- `src/mcp/tools/trello/search.rs` - `SearchCardsParams`, etc.
- `src/mcp/tools/trello/write.rs` - `CreateCardParams`, etc.

**Solution:** Create `src/models/tool_params/` directory with organized parameter types.

### 6. Client Factory Pattern (Low Priority)

**Problem:** Repeated 8-line pattern for creating authenticated Trello client in 20+ locations.

**Solution:** Create helper function in `src/trello/` or `src/models/client_factory.rs`.

## Out of Scope (CLI-specific)

The following are CLI-specific and should be refactored within `src/cli/` module, not models:

- **Display Row Converters** (`CardRow`, `BoardRow`, etc.) - Only used for CLI table output
- **Format Functions** (`format_cards()`, etc.) - CLI presentation logic

## Proposed Structure

```
src/models/
├── mod.rs
├── card_payload.rs        # (existing) Card indexing payload
├── responses.rs           # API response metadata types
├── mcp_errors.rs          # MCP error builders
├── search_results.rs      # Search result types
├── operation_results.rs   # CRUD operation results
└── tool_params/           # MCP tool parameters (optional)
    ├── mod.rs
    ├── trello.rs
    └── documentation.rs
```

## Implementation Order

1. **Metadata JSON Builders** - High impact, clear scope
2. **MCP Error Builders** - Removes obvious duplication
3. **Search Result Models** - Improves consistency
4. **Operation Result Models** - Better separation of concerns
5. **Tool Parameter Models** - Organization improvement (optional)
6. **Client Factory** - Code cleanup (optional)

## Benefits

- **Single source of truth** for data structures
- **Reduced duplication** across MCP tools
- **Easier schema changes** - update in one place
- **Better testability** - models can be unit tested
- **Cleaner tool code** - focused on orchestration
