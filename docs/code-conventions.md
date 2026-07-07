# Code Conventions

This document describes the coding standards, naming conventions, and development workflows for the Trello CLI project.

## Table of Contents

1. [Naming Conventions](#naming-conventions)
2. [File Organization](#file-organization)
3. [Import Organization](#import-organization)
4. [Error Handling](#error-handling)
5. [Documentation](#documentation)
6. [Formatting and Linting](#formatting-and-linting)
7. [Git Workflow](#git-workflow)
8. [Code Review Guidelines](#code-review-guidelines)

---

## Naming Conventions

### General Principles

- Use clear, descriptive names
- Prefer full words over abbreviations (except common ones like `id`, `url`)
- Names should reveal intent and purpose

### Modules

Use `snake_case` for module names:

```rust
mod auth;
mod config;
mod trello;
mod board_detail;  // Multi-word modules
```

**Examples**:
- ✅ `cli`, `trello`, `board_detail`
- ❌ `CLI`, `Trello`, `boardDetail`

### Structs and Enums

Use `PascalCase` for type names:

```rust
struct TrelloClient { }
struct WorkspaceRow { }
enum OutputFormat { }
enum Commands { }
```

**Examples**:
- ✅ `TrelloClient`, `CardWidget`, `BoardDetailComponent`
- ❌ `trelloClient`, `card_widget`, `boarddetailcomponent`

### Functions and Methods

Use `snake_case` for function names:

```rust
fn get_workspaces() -> Result<Vec<Workspace>> { }
fn handle_board_detail() -> Result<()> { }
fn format_cards() -> String { }
```

**Naming Patterns**:
- `get_*` - Fetch data from API
- `handle_*` - CLI command handlers
- `format_*` - Format data for display
- `render_*` - UI rendering functions
- `parse_*` - Parse/convert data

**Examples**:
- ✅ `get_boards`, `handle_auth`, `format_json`
- ❌ `getBoards`, `HandleAuth`, `formatJSON`

### Variables

Use `snake_case` for variable names:

```rust
let consumer_key = config.consumer_key;
let workspace_id = "abc123";
let selected_index = 0;
```

**Examples**:
- ✅ `auth_token`, `board_id`, `scroll_offset`
- ❌ `authToken`, `boardID`, `ScrollOffset`

### Constants

Use `SCREAMING_SNAKE_CASE` for constants:

```rust
const DEFAULT_TIMEOUT: u64 = 30;
const MAX_RETRIES: usize = 3;
const API_BASE_URL: &str = "https://api.trello.com/1";
```

**Examples**:
- ✅ `DEFAULT_PORT`, `MAX_CARDS`, `OAUTH_CALLBACK_URL`
- ❌ `defaultPort`, `MaxCards`, `oauth_callback_url`

### Type Parameters

Use single capital letters or `PascalCase`:

```rust
struct Container<T> { }
fn process<T, U>(input: T) -> U { }

// Or descriptive names for clarity
struct Widget<'a, TData> {
    data: &'a TData,
}
```

---

## File Organization

### Standard File Structure

```rust
// 1. Imports (grouped and sorted)
use std::collections::HashMap;
use std::path::PathBuf;

use color_eyre::Result;
use serde::{Deserialize, Serialize};

use crate::config::ConfigManager;
use crate::dto::Workspace;

use super::AppConfig;

// 2. Type definitions
#[derive(Debug, Clone)]
pub struct MyStruct {
    field: String,
}

// 3. Implementations
impl MyStruct {
    pub fn new(field: String) -> Self {
        Self { field }
    }

    pub fn method(&self) -> &str {
        &self.field
    }
}

// 4. Trait implementations
impl Display for MyStruct {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "{}", self.field)
    }
}

// 5. Free functions
pub fn helper_function() -> Result<String> {
    Ok("result".to_string())
}

// 6. Tests (at end of file)
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_something() {
        // ...
    }
}
```

### Module Files (`mod.rs`)

Module files should:
1. Declare submodules
2. Re-export public API
3. Include module-level documentation

```rust
// src/cli/mod.rs

//! CLI module for command-line interface and handlers.
//!
//! This module provides the CLI structure and command handlers
//! for interacting with the Trello API.

mod auth;
mod boards;
mod board_detail;
mod workspaces;

pub use auth::handle_auth;
pub use boards::handle_boards;
pub use board_detail::handle_board_detail;
pub use workspaces::handle_workspaces;

// Shared types
#[derive(Debug, Clone, ValueEnum)]
pub enum OutputFormat {
    Table,
    Json,
}
```

---

## Import Organization

### Import Groups

Organize imports into groups, separated by blank lines:

```rust
// 1. Standard library
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

// 2. External crates (alphabetically)
use clap::{Parser, Subcommand};
use color_eyre::Result;
use serde::{Deserialize, Serialize};
use tokio::runtime::Runtime;

// 3. Internal crate imports
use crate::config::ConfigManager;
use crate::dto::{Board, Card, Workspace};
use crate::trello::TrelloClient;

// 4. Parent/sibling module imports
use super::{AppConfig, OutputFormat};
use super::utils::format_date;
```

### Import Sorting

Within each group, sort alphabetically:

```rust
// ✅ Sorted alphabetically
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

// ❌ Not sorted
use std::time::Duration;
use std::path::PathBuf;
use std::collections::HashMap;
```

### Grouping Related Imports

Use curly braces for related imports:

```rust
// ✅ Grouped
use serde::{Deserialize, Serialize};
use ratatui::{Frame, layout::Rect, widgets::Widget};

// ❌ Separate lines (when related)
use serde::Deserialize;
use serde::Serialize;
```

---

## Error Handling

### Function Signatures

All fallible functions return `Result<T>`:

```rust
use color_eyre::Result;

// ✅ Return Result for fallible operations
pub fn load_config() -> Result<Config> {
    // ...
}

pub async fn fetch_boards(client: &TrelloClient) -> Result<Vec<Board>> {
    // ...
}

// ✅ Don't return Result for infallible operations
pub fn format_name(name: &str) -> String {
    name.to_uppercase()
}
```

### Error Propagation

Use the `?` operator for clean error propagation:

```rust
// ✅ Use ? operator
pub async fn fetch_and_format() -> Result<String> {
    let data = fetch_data().await?;
    let formatted = format_data(data)?;
    Ok(formatted)
}

// ❌ Don't use explicit match for simple propagation
pub async fn fetch_and_format() -> Result<String> {
    let data = match fetch_data().await {
        Ok(d) => d,
        Err(e) => return Err(e),
    };
    // ...
}
```

### Adding Context

Provide context for user-facing errors:

```rust
use color_eyre::eyre::eyre;

// ✅ Add helpful context
pub fn load_credentials() -> Result<Authorization> {
    let config = ConfigManager::new()?;
    config.get_credentials()?.ok_or_else(|| {
        eyre!("Not authenticated. Please run 'auth' command first.")
    })
}

// ❌ Generic error without context
pub fn load_credentials() -> Result<Authorization> {
    let config = ConfigManager::new()?;
    config.get_credentials()?.ok_or_else(|| {
        eyre!("Missing credentials")
    })
}
```

### When to Use `.unwrap()`

Only use `.unwrap()` in specific cases:

```rust
// ✅ In tests
#[test]
fn test_something() {
    let data = create_data().unwrap();
    assert_eq!(data.field, "value");
}

// ✅ In formatting (acceptable panic)
fn format_json(data: &Data) -> String {
    serde_json::to_string_pretty(data).unwrap()
}

// ✅ After explicit checks
fn safe_access(opt: Option<String>) -> String {
    if opt.is_none() {
        return String::new();
    }
    opt.unwrap() // Safe
}

// ❌ In production code without checks
fn process(data: Option<Data>) -> Data {
    data.unwrap() // Could panic!
}
```

### Error Types

Use appropriate error types:

```rust
// ✅ Use color_eyre::Result for application errors
pub fn handle_command() -> Result<()> {
    // ...
}

// ✅ Use std::io::Result for I/O operations (if needed)
pub fn read_file(path: &Path) -> std::io::Result<String> {
    std::fs::read_to_string(path)
}
```

---

## Documentation

### Module Documentation

Use `//!` for module-level docs:

```rust
// src/cli/mod.rs

//! CLI module for command-line interface.
//!
//! This module provides command-line argument parsing and routing
//! for all application commands.
//!
//! # Example
//!
//! ```
//! let cli = Cli::new();
//! cli.run(&config).await?;
//! ```
```

### Public API Documentation

Use `///` for public items:

```rust
/// Represents a Trello API client with OAuth authentication.
///
/// The client stores consumer credentials and OAuth tokens,
/// and provides methods for making authenticated API requests.
///
/// # Example
///
/// ```
/// let client = TrelloClient::new(
///     consumer_key,
///     consumer_secret,
///     auth,
/// );
/// ```
pub struct TrelloClient {
    // ...
}

/// Fetches all boards for a given workspace.
///
/// # Arguments
///
/// * `client` - Authenticated Trello client
/// * `workspace_id` - ID of the workspace
///
/// # Returns
///
/// A vector of boards belonging to the workspace
///
/// # Errors
///
/// Returns an error if the API request fails or response parsing fails
pub async fn get_boards(
    client: &TrelloClient,
    workspace_id: &str,
) -> Result<Vec<Board>> {
    // ...
}
```

### Implementation Comments

Use `//` for implementation details:

```rust
impl TrelloClient {
    pub fn new(key: String, secret: String, auth: Authorization) -> Self {
        // Create reqwest client with 30-second timeout
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap(); // Safe: only fails if TLS backend is missing

        Self {
            consumer_key: key,
            consumer_secret: secret,
            authorization: auth,
            client,
        }
    }
}
```

### Comment Style

```rust
// ✅ Explain "why", not "what"
// Filter out empty websites to avoid displaying blank cells
let website = workspace.website
    .filter(|w| !w.is_empty())
    .unwrap_or_default();

// ❌ Obvious comments
// Get the name from the workspace
let name = workspace.name;
```

---

## Formatting and Linting

### Rustfmt

Use default `rustfmt` settings:

```bash
# Format all code
cargo fmt

# Check formatting without modifying
cargo fmt -- --check
```

**Key Settings** (default):
- Max line length: 100 characters
- Indent: 4 spaces
- Tab width: 4 spaces

### Clippy

Run clippy to catch common mistakes:

```bash
# Run clippy
cargo clippy

# Fail on warnings (for CI)
cargo clippy -- -D warnings
```

**Common Clippy Fixes**:

```rust
// ✅ Use if-let for single pattern match
if let Some(value) = option {
    process(value);
}

// ❌ Don't use match for single pattern
match option {
    Some(value) => process(value),
    None => {}
}

// ✅ Use .map() for Option transformations
let result = option.map(|x| x * 2);

// ❌ Don't use match for simple transformation
let result = match option {
    Some(x) => Some(x * 2),
    None => None,
};
```

### Line Length

Keep lines under 100 characters:

```rust
// ✅ Break long function calls
let result = some_long_function_name(
    first_argument,
    second_argument,
    third_argument,
);

// ✅ Break long chains
let result = data
    .iter()
    .filter(|x| x.is_valid())
    .map(|x| x.value())
    .collect();

// ❌ Long single line
let result = some_long_function_name(first_argument, second_argument, third_argument, fourth_argument);
```

---

## Git Workflow

### Commit Message Format

Use conventional commit format:

```
type: short description

Longer description if needed (wrap at 72 characters)

- Bullet points for details
- Additional context
```

**Types**:
- `feat`: New feature
- `fix`: Bug fix
- `docs`: Documentation changes
- `test`: Adding/updating tests
- `refactor`: Code refactoring
- `style`: Formatting changes
- `chore`: Maintenance tasks

**Examples**:

```bash
git commit -m "feat: add cards command with table/json output"

git commit -m "fix: handle empty workspace descriptions in table view"

git commit -m "test: add coverage for board formatting edge cases"

git commit -m "docs: update architecture for new TUI components"

git commit -m "refactor: extract formatting logic into pure functions"
```

### Pre-commit Checklist

Before committing, always run:

```bash
# 1. Format code
cargo fmt

# 2. Check for common mistakes
cargo clippy

# 3. Run tests
cargo test

# 4. Ensure it builds
cargo build

# Optional: Check coverage
./coverage.sh
```

### Branch Naming

Use descriptive branch names:

```bash
# Feature branches
git checkout -b feat/add-card-detail-view
git checkout -b feat/implement-search

# Bug fix branches
git checkout -b fix/empty-list-crash
git checkout -b fix/oauth-timeout

# Documentation branches
git checkout -b docs/update-testing-guide
```

### Commit Size

Keep commits focused and atomic:

```bash
# ✅ Good: Single logical change
git commit -m "feat: add card widget with label rendering"

# ✅ Good: Complete feature with tests
git commit -m "feat: add boards command with table/json output

- Add Board DTO
- Add get_boards API fetcher
- Add boards CLI handler
- Add formatting and tests
- Update CLI routing"

# ❌ Bad: Multiple unrelated changes
git commit -m "fix stuff and add features"
```

---

## Code Review Guidelines

### Self-Review Checklist

Before requesting review:

- [ ] Code follows naming conventions
- [ ] All tests pass (`cargo test`)
- [ ] No clippy warnings (`cargo clippy`)
- [ ] Code is formatted (`cargo fmt`)
- [ ] Added tests for new functionality
- [ ] Updated documentation if needed
- [ ] No commented-out code
- [ ] No debug prints left in code

### What to Look For

**Functionality**:
- Does it solve the intended problem?
- Are there any edge cases not handled?
- Is error handling appropriate?

**Code Quality**:
- Is the code readable and maintainable?
- Are names descriptive?
- Is the code properly organized?
- Are there any obvious bugs?

**Testing**:
- Are there sufficient tests?
- Do tests cover edge cases?
- Are tests meaningful?

**Documentation**:
- Is the public API documented?
- Are complex parts explained?
- Is the documentation accurate?

### Providing Feedback

Be constructive and specific:

```
✅ "Consider extracting this into a helper function for reusability:

   fn format_label(label: &Label) -> String {
       // ...
   }"

❌ "This is bad."

✅ "This could panic if the vector is empty. Consider using .get(0)
   instead of indexing:

   items.get(0).copied().unwrap_or_default()"

❌ "Will crash."
```

---

## Best Practices Summary

### Do:

- ✅ Follow established conventions consistently
- ✅ Write self-documenting code with clear names
- ✅ Add tests for new functionality
- ✅ Document public APIs
- ✅ Handle errors gracefully
- ✅ Run formatter and linter before committing
- ✅ Write focused, atomic commits
- ✅ Keep functions small and focused

### Don't:

- ❌ Use cryptic abbreviations
- ❌ Leave commented-out code
- ❌ Mix multiple unrelated changes in one commit
- ❌ Ignore clippy warnings
- ❌ Use `.unwrap()` without justification
- ❌ Skip writing tests
- ❌ Copy-paste code instead of extracting functions
- ❌ Commit unformatted code

---

## Quick Reference

### Naming Quick Guide

| Item | Convention | Example |
|------|------------|---------|
| Module | `snake_case` | `board_detail` |
| Struct/Enum | `PascalCase` | `TrelloClient` |
| Function | `snake_case` | `get_boards` |
| Variable | `snake_case` | `workspace_id` |
| Constant | `SCREAMING_SNAKE_CASE` | `DEFAULT_PORT` |
| Type Param | `PascalCase` or `T` | `TData` or `T` |

### Pre-commit Commands

```bash
cargo fmt && cargo clippy && cargo test && cargo build
```

### Commit Message Template

```
<type>: <short description>

<longer description>

<footer>
```

---

**Last Updated**: 2025-11-28
