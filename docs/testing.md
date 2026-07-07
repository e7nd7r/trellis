# Testing Guide

This document describes the testing strategy, conventions, and best practices for the Trello CLI application.

## Table of Contents

1. [Testing Philosophy](#testing-philosophy)
2. [What to Test](#what-to-test)
3. [Test Structure](#test-structure)
4. [Running Tests](#running-tests)
5. [Coverage Goals](#coverage-goals)
6. [Writing Good Tests](#writing-good-tests)
7. [Common Testing Patterns](#common-testing-patterns)

---

## Testing Philosophy

### Focus on Business Logic

We prioritize testing:
- **Data transformations** - DTO to display row conversions
- **Formatting logic** - Table and JSON output generation
- **Edge cases** - Empty data, null values, special characters
- **Business rules** - Status calculations, field mappings

We avoid testing:
- **Framework code** - serde serialization, ratatui rendering
- **I/O operations** - File system access, network requests
- **Interactive flows** - OAuth authentication, terminal input
- **UI widgets** - Complex to test, minimal logic

### Testability Through Design

Code is designed to be testable:
```rust
// ✅ Testable: Pure function
fn format_resources(resources: Vec<Resource>, format: &OutputFormat) -> String {
    // No I/O, just transformation
}

// ❌ Hard to test: I/O mixed with logic
fn print_resources(resources: Vec<Resource>) {
    println!("{}", format_to_table(resources)); // Can't test stdout
}
```

---

## What to Test

### ✅ DO Test

**Data Transformations**:
```rust
#[test]
fn test_workspace_row_conversion() {
    let workspace = Workspace { /* ... */ };
    let row = WorkspaceRow::from(workspace);
    assert_eq!(row.name, "Expected Name");
}
```

**Formatting Functions**:
```rust
#[test]
fn test_format_json() {
    let data = vec![create_test_data()];
    let output = format_data(data, &OutputFormat::Json);
    assert!(output.contains("\"field\": \"value\""));
}
```

**Edge Cases**:
```rust
#[test]
fn test_empty_optional_field() {
    let resource = Resource {
        optional: Some("".to_string()),
        ..default()
    };
    let row = ResourceRow::from(resource);
    assert_eq!(row.optional, ""); // Or default value
}
```

**Boolean Conversions**:
```rust
#[test]
fn test_status_open() {
    let card = Card { closed: false, ..default() };
    let row = CardRow::from(card);
    assert_eq!(row.status, "Open");
}
```

**Client Initialization**:
```rust
#[test]
fn test_client_creation() {
    let client = TrelloClient::new("key".to_string(), "secret".to_string(), auth);
    assert_eq!(client.consumer_key(), "key");
}
```

### ❌ DON'T Test

**Framework Serialization**:
```rust
// ❌ Don't test serde
#[test]
fn test_workspace_serialization() {
    let workspace = Workspace { /* ... */ };
    let json = serde_json::to_string(&workspace).unwrap();
    // serde is already tested by its authors
}
```

**UI Rendering**:
```rust
// ❌ Don't test ratatui rendering
#[test]
fn test_widget_render() {
    let widget = CardWidget::new(&card);
    // ratatui rendering is complex and framework-tested
}
```

**API Calls**:
```rust
// ❌ Don't test actual API calls (without mocking)
#[test]
fn test_get_boards() {
    let boards = get_boards(&client).await;
    // Requires network, API key, mocking server
}
```

**Interactive Flows**:
```rust
// ❌ Don't test OAuth flow
#[test]
fn test_authentication() {
    let auth = authenticator.get_authorization().await;
    // Requires browser, user interaction, callback server
}
```

---

## Test Structure

### File Organization

Tests live in the same file as the code they test:

```rust
// src/cli/workspaces.rs

// ... implementation code ...

#[cfg(test)]
mod tests {
    use super::*;

    // Helper functions
    fn create_test_workspace() -> Workspace {
        Workspace {
            id: "test123".to_string(),
            name: "Test Workspace".to_string(),
            // ... other fields
        }
    }

    // Test functions
    #[test]
    fn test_workspace_row_conversion() {
        // ...
    }

    #[test]
    fn test_format_workspaces_json() {
        // ...
    }
}
```

### Test Function Structure

Follow the **Arrange-Act-Assert** pattern:

```rust
#[test]
fn test_something() {
    // Arrange: Set up test data
    let input = create_test_data();
    let expected = "expected result";

    // Act: Perform the operation
    let result = function_under_test(input);

    // Assert: Verify the result
    assert_eq!(result, expected);
}
```

### Grouping Related Tests

Use nested modules for organization:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    mod row_conversion {
        use super::*;

        #[test]
        fn with_all_fields() { /* ... */ }

        #[test]
        fn with_missing_optional() { /* ... */ }

        #[test]
        fn with_empty_string() { /* ... */ }
    }

    mod formatting {
        use super::*;

        #[test]
        fn json_output() { /* ... */ }

        #[test]
        fn table_output() { /* ... */ }

        #[test]
        fn empty_data() { /* ... */ }
    }
}
```

---

## Running Tests

### Basic Commands

```bash
# Run all tests
cargo test

# Run tests with output (see println! statements)
cargo test -- --nocapture

# Run a specific test
cargo test test_workspace_row_conversion

# Run tests in a specific module
cargo test cli::workspaces::tests

# Run tests matching a pattern
cargo test format_
```

### Code Coverage

```bash
# Generate coverage report (HTML)
./coverage.sh

# Or manually:
cargo llvm-cov --all-features --workspace --html

# View report
open target/llvm-cov/html/index.html
```

### Pre-commit Workflow

```bash
# Before committing, always run:
cargo fmt          # Format code
cargo clippy       # Lint code
cargo test         # Run tests
cargo build        # Ensure it compiles
```

---

## Coverage Goals

### Target Coverage by Module

- **CLI Handlers** (`src/cli/*`): **75-85%**
  - High coverage for formatting functions
  - Lower coverage for I/O-heavy handler functions

- **TrelloClient** (`src/trello/client.rs`): **90%+**
  - Simple getter methods, easy to test

- **Data Transformations**: **90%+**
  - Row conversions, field mappings

- **Overall Project**: **50%+**
  - Excludes auth flow, main.rs, widgets

### What Reduces Coverage

These are acceptable:
- **OAuth flow** in `src/auth.rs` - Interactive, not testable
- **Main function** in `src/main.rs` - Entry point, minimal logic
- **Widgets** in `src/widgets/*` - UI rendering, complex to test
- **TUI components** in `src/ui/*` - Event loops, rendering
- **API fetchers** in `src/trello/*` - Network I/O (would need mocking)

### Viewing Coverage

```bash
# Generate HTML report
./coverage.sh

# Open in browser
open target/llvm-cov/html/index.html
```

Look for:
- **Red lines** - Not covered by tests
- **Green lines** - Covered by tests
- **Yellow lines** - Partially covered

---

## Writing Good Tests

### Test Naming

Use descriptive names that explain what is being tested:

```rust
// ✅ Good: Clear what is being tested
#[test]
fn test_workspace_row_conversion_with_empty_website() { }

#[test]
fn test_format_boards_returns_no_boards_message_when_empty() { }

// ❌ Bad: Unclear what is being tested
#[test]
fn test_workspace() { }

#[test]
fn test_1() { }
```

### Helper Functions

Extract common setup into helper functions:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    // Helper to create test data
    fn create_test_board() -> Board {
        Board {
            id: "board123".to_string(),
            name: "Test Board".to_string(),
            desc: "A test board".to_string(),
            url: "https://trello.com/b/board123".to_string(),
            id_organization: Some("org123".to_string()),
        }
    }

    // Helper with customization
    fn create_board_with_name(name: &str) -> Board {
        Board {
            name: name.to_string(),
            ..create_test_board()
        }
    }

    #[test]
    fn test_something() {
        let board = create_test_board();
        // ...
    }

    #[test]
    fn test_something_else() {
        let board = create_board_with_name("Custom Name");
        // ...
    }
}
```

### Testing Error Cases

Test both success and error paths:

```rust
#[test]
fn test_parse_valid_date() {
    let result = parse_date("2025-01-01");
    assert!(result.is_ok());
    assert_eq!(result.unwrap(), expected_date);
}

#[test]
fn test_parse_invalid_date() {
    let result = parse_date("invalid");
    assert!(result.is_err());
}
```

### Assertions

Use appropriate assertion macros:

```rust
// Equality
assert_eq!(actual, expected);
assert_ne!(actual, unexpected);

// Boolean conditions
assert!(condition);
assert!(!condition);

// String contains
assert!(output.contains("expected substring"));

// Result/Option checking
assert!(result.is_ok());
assert!(result.is_err());
assert!(option.is_some());
assert!(option.is_none());

// Custom messages
assert_eq!(
    actual,
    expected,
    "Expected {} but got {}",
    expected,
    actual
);
```

---

## Common Testing Patterns

### Pattern 1: Row Conversion Tests

Test DTO to display row transformations:

```rust
#[test]
fn test_card_row_conversion_with_all_fields() {
    // Arrange
    let card = Card {
        id: "card123".to_string(),
        name: "Test Card".to_string(),
        desc: "Description".to_string(),
        id_board: "board123".to_string(),
        id_list: "list123".to_string(),
        url: "https://trello.com/c/card123".to_string(),
        closed: false,
        labels: vec![],
        badges: Default::default(),
    };

    // Act
    let row = CardRow::from(card);

    // Assert
    assert_eq!(row.name, "Test Card");
    assert_eq!(row.id, "card123");
    assert_eq!(row.status, "Open");
}

#[test]
fn test_card_row_conversion_closed() {
    let card = Card {
        closed: true,
        ..create_test_card()
    };

    let row = CardRow::from(card);

    assert_eq!(row.status, "Closed");
}
```

### Pattern 2: JSON Formatting Tests

Test JSON output generation:

```rust
#[test]
fn test_format_boards_json() {
    // Arrange
    let boards = vec![
        Board {
            id: "1".to_string(),
            name: "Board 1".to_string(),
            desc: "First".to_string(),
            url: "https://trello.com/b/1".to_string(),
            id_organization: Some("org1".to_string()),
        }
    ];

    // Act
    let output = format_boards(boards, &OutputFormat::Json);

    // Assert
    assert!(output.contains("\"name\": \"Board 1\""));
    assert!(output.contains("\"id\": \"1\""));
    assert!(output.contains("\"desc\": \"First\""));
}
```

### Pattern 3: Table Formatting Tests

Test table output generation:

```rust
#[test]
fn test_format_workspaces_table() {
    // Arrange
    let workspaces = vec![create_test_workspace()];

    // Act
    let output = format_workspaces(workspaces, &OutputFormat::Table);

    // Assert
    assert!(output.contains("Test Workspace"));
    assert!(output.contains("https://example.com"));
}
```

### Pattern 4: Empty Data Tests

Test handling of empty collections:

```rust
#[test]
fn test_format_boards_empty() {
    // Arrange
    let boards = vec![];

    // Act
    let output = format_boards(boards, &OutputFormat::Table);

    // Assert
    assert_eq!(output, "No boards found.");
}
```

### Pattern 5: Optional Field Tests

Test handling of `Option<T>` fields:

```rust
#[test]
fn test_workspace_row_with_empty_website() {
    // Arrange
    let workspace = Workspace {
        website: Some("".to_string()),
        ..create_test_workspace()
    };

    // Act
    let row = WorkspaceRow::from(workspace);

    // Assert
    assert_eq!(row.website, ""); // Empty string filtered to default
}

#[test]
fn test_workspace_row_with_none_website() {
    // Arrange
    let workspace = Workspace {
        website: None,
        ..create_test_workspace()
    };

    // Act
    let row = WorkspaceRow::from(workspace);

    // Assert
    assert_eq!(row.website, "");
}
```

### Pattern 6: Client Tests

Test client initialization and methods:

```rust
#[test]
fn test_trello_client_creation() {
    // Arrange
    let consumer_key = "test_key".to_string();
    let consumer_secret = "test_secret".to_string();
    let auth = Authorization {
        token: "token".to_string(),
        token_secret: "secret".to_string(),
    };

    // Act
    let client = TrelloClient::new(
        consumer_key.clone(),
        consumer_secret.clone(),
        auth.clone(),
    );

    // Assert
    assert_eq!(client.consumer_key(), "test_key");
    assert_eq!(client.consumer_secret(), "test_secret");
    assert_eq!(client.auth().token, "token");
}
```

---

## Test-Driven Development (TDD)

For new features, consider writing tests first:

1. **Write a failing test** that describes desired behavior
2. **Implement minimal code** to make the test pass
3. **Refactor** while keeping tests green
4. **Repeat** for next feature

Example:

```rust
// 1. Write failing test
#[test]
fn test_format_cards_with_labels() {
    let card = Card {
        labels: vec![
            Label { name: "Bug".to_string(), color: "red".to_string() }
        ],
        ..create_test_card()
    };

    let row = CardRow::from(card);

    assert_eq!(row.labels, "Bug");
}

// 2. Implement to make it pass
impl From<Card> for CardRow {
    fn from(card: Card) -> Self {
        let labels = card.labels
            .iter()
            .map(|l| l.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");

        Self {
            // ... other fields
            labels,
        }
    }
}

// 3. Test passes, move on to next feature
```

---

## Continuous Integration

When setting up CI (GitHub Actions, etc.):

```yaml
# .github/workflows/test.yml
name: Tests

on: [push, pull_request]

jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v2
      - uses: actions-rs/toolchain@v1
        with:
          toolchain: stable
      - name: Run tests
        run: cargo test
      - name: Check formatting
        run: cargo fmt -- --check
      - name: Run clippy
        run: cargo clippy -- -D warnings
      - name: Generate coverage
        run: |
          cargo install cargo-llvm-cov
          cargo llvm-cov --all-features --workspace --lcov --output-path lcov.info
      - name: Upload coverage
        uses: codecov/codecov-action@v2
        with:
          files: lcov.info
```

---

## Troubleshooting Tests

### Tests Fail After Refactor

```bash
# Run specific failing test with output
cargo test test_name -- --nocapture

# Check what changed
git diff HEAD~1
```

### Coverage Not Generating

```bash
# Ensure llvm-tools installed
rustup component add llvm-tools-preview

# Clean and rebuild
cargo clean
cargo llvm-cov --all-features --workspace
```

### Slow Tests

```bash
# Run tests in parallel (default)
cargo test

# Run tests sequentially (for debugging)
cargo test -- --test-threads=1
```

---

**Last Updated**: 2025-11-28
