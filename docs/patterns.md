# Development Patterns

This document describes common patterns and best practices used throughout the Trello CLI codebase. Following these patterns ensures consistency, maintainability, and testability.

## Table of Contents

1. [CLI Command Handler Pattern](#cli-command-handler-pattern)
2. [API Fetcher Pattern](#api-fetcher-pattern)
3. [UI Component Pattern](#ui-component-pattern)
4. [Widget Pattern](#widget-pattern)
5. [Testing Pattern](#testing-pattern)
6. [Error Handling Pattern](#error-handling-pattern)
7. [Module Organization Pattern](#module-organization-pattern)

---

## CLI Command Handler Pattern

Every CLI command handler follows a consistent structure for predictability and testability.

### Pattern Structure

```rust
// 1. Display Row Struct (for table formatting)
#[derive(Tabled)]
struct ResourceRow {
    #[tabled(rename = "Display Name")]
    field_name: String,
    // ... other fields
}

// 2. From Implementation (DTO → Row conversion)
impl From<Resource> for ResourceRow {
    fn from(resource: Resource) -> Self {
        Self {
            field_name: resource.source_field,
            // Handle optional/empty fields
            optional_field: resource.optional_field
                .filter(|f| !f.is_empty())
                .unwrap_or_default(),
        }
    }
}

// 3. Handler Function (main command logic)
pub async fn handle_resource(
    config: &AppConfig,
    resource_id: &str,
    format: &OutputFormat,
) -> Result<()> {
    // Step 1: Load credentials
    let config_manager = ConfigManager::new()?;
    let auth = config_manager.get_credentials()?.ok_or_else(|| {
        color_eyre::eyre::eyre!("Not authenticated. Please run 'auth' command first.")
    })?;

    // Step 2: Create client
    let client = TrelloClient::new(
        config.consumer_key.clone(),
        config.consumer_secret.clone(),
        auth,
    );

    // Step 3: Fetch data with spinner
    let spinner = Spinner::new("Fetching resources...");
    let resources = trello::get_resources(&client, resource_id).await?;
    spinner.finish();

    // Step 4: Format and print output
    let output = format_resources(resources, format);
    println!("{}", output);

    Ok(())
}

// 4. Formatting Function (pure function for testing)
fn format_resources(resources: Vec<Resource>, format: &OutputFormat) -> String {
    match format {
        OutputFormat::Json => serde_json::to_string_pretty(&resources).unwrap(),
        OutputFormat::Table => {
            if resources.is_empty() {
                "No resources found.".to_string()
            } else {
                let rows: Vec<ResourceRow> = resources
                    .into_iter()
                    .map(ResourceRow::from)
                    .collect();
                Table::new(rows).to_string()
            }
        }
    }
}

// 5. Tests
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resource_row_conversion() { /* ... */ }

    #[test]
    fn test_format_resources_json() { /* ... */ }

    #[test]
    fn test_format_resources_table() { /* ... */ }

    #[test]
    fn test_format_resources_empty() { /* ... */ }
}
```

### Key Principles

1. **Separation of I/O and Logic**: Keep formatting logic separate from I/O operations
2. **Testable Pure Functions**: Extract formatting into pure functions that can be tested
3. **Consistent User Experience**: Show spinner during I/O, clear messaging for errors
4. **Error Context**: Provide helpful error messages with context

### Example: Workspaces Handler

See `src/cli/workspaces.rs` for a complete implementation following this pattern.

---

## API Fetcher Pattern

All Trello API fetchers follow a standard pattern for OAuth authentication and request handling.

### Pattern Structure

```rust
use color_eyre::Result;
use reqwest_oauth1::OAuthClientProvider;

use crate::dto::Resource;
use super::client::TrelloClient;

pub async fn get_resources(
    client: &TrelloClient,
    parent_id: &str,
) -> Result<Vec<Resource>> {
    // 1. Create OAuth secrets and token
    let secrets = reqwest_oauth1::Secrets::new(
        client.consumer_key(),
        client.consumer_secret()
    );
    let token = secrets.token(
        &client.auth().token,
        &client.auth().token_secret
    );

    // 2. Build request URL
    let url = format!(
        "https://api.trello.com/1/parents/{}/resources",
        parent_id
    );

    // 3. Make authenticated request
    let resp = client
        .client()
        .clone()
        .oauth1(token)
        .get(&url)
        .query(&[
            ("fields", "id,name,desc"),  // Specify fields needed
            ("other_param", "value"),
        ])
        .send()
        .await?;

    // 4. Parse JSON response
    let resources: Vec<Resource> = resp.json().await?;
    Ok(resources)
}
```

### Key Principles

1. **OAuth Every Request**: Create fresh OAuth token for each request
2. **Explicit Fields**: Request only the fields you need via query params
3. **Type Safety**: Parse directly into DTOs defined in `dto.rs`
4. **Error Propagation**: Use `?` operator to propagate errors up to handlers

### Trello API Patterns

**Get user's resources:**
```rust
let url = "https://api.trello.com/1/members/me/resources";
```

**Get parent's children:**
```rust
let url = format!("https://api.trello.com/1/parents/{}/children", parent_id);
```

**Common query parameters:**
```rust
.query(&[
    ("fields", "all"),           // Get all fields
    ("fields", "id,name,desc"),  // Get specific fields
    ("filter", "open"),          // Filter results
    ("limit", "100"),            // Limit result count
])
```

---

## UI Component Pattern

Interactive TUI components built with ratatui follow a specific pattern for state management and rendering.

### Pattern Structure

```rust
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    Frame,
};

pub struct ComponentName {
    // State
    data: Vec<Data>,
    selected_index: usize,
    scroll_offset: usize,
    // ... other state
}

impl ComponentName {
    /// Create a new component with initial state
    pub fn new(data: Vec<Data>) -> Self {
        Self {
            data,
            selected_index: 0,
            scroll_offset: 0,
        }
    }

    /// Handle keyboard input
    /// Returns true if should exit, false otherwise
    pub fn handle_key_event(&mut self, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => true, // Exit

            KeyCode::Left | KeyCode::Char('h') => {
                self.move_left();
                false
            }

            KeyCode::Right | KeyCode::Char('l') => {
                self.move_right();
                false
            }

            KeyCode::Up | KeyCode::Char('k') => {
                self.scroll_up();
                false
            }

            KeyCode::Down | KeyCode::Char('j') => {
                self.scroll_down();
                false
            }

            _ => false,
        }
    }

    /// Render the component to the terminal
    pub fn render(&mut self, frame: &mut Frame, area: Rect) {
        // Create layouts
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),      // Header
                Constraint::Min(0),         // Content
                Constraint::Length(1),      // Footer
            ])
            .split(area);

        // Render header
        self.render_header(frame, chunks[0]);

        // Render main content
        self.render_content(frame, chunks[1]);

        // Render footer
        self.render_footer(frame, chunks[2]);
    }

    // Private helper methods
    fn move_left(&mut self) { /* ... */ }
    fn move_right(&mut self) { /* ... */ }
    fn scroll_up(&mut self) { /* ... */ }
    fn scroll_down(&mut self) { /* ... */ }

    fn render_header(&self, frame: &mut Frame, area: Rect) { /* ... */ }
    fn render_content(&mut self, frame: &mut Frame, area: Rect) { /* ... */ }
    fn render_footer(&self, frame: &mut Frame, area: Rect) { /* ... */ }
}
```

### Component Lifecycle

```rust
// In the handler (e.g., cli/board_detail.rs)
pub async fn handle_component(config: &AppConfig, id: &str) -> Result<()> {
    // 1. Fetch data
    let data = fetch_data(&client, id).await?;

    // 2. Create component
    let mut component = ComponentName::new(data);

    // 3. Setup terminal
    let mut terminal = ratatui::init();
    terminal.clear()?;

    // 4. Event loop
    loop {
        // Render
        terminal.draw(|frame| {
            component.render(frame, frame.area());
        })?;

        // Handle input
        if crossterm::event::poll(std::time::Duration::from_millis(100))? {
            if let crossterm::event::Event::Key(key) = crossterm::event::read()? {
                if component.handle_key_event(key) {
                    break; // Exit requested
                }
            }
        }
    }

    // 5. Restore terminal
    ratatui::restore();

    Ok(())
}
```

### Key Principles

1. **Immutable Props, Mutable State**: Data passed in is immutable, internal state is mutable
2. **Keyboard Navigation**: Support both arrow keys and vim keys (hjkl)
3. **Bounded Scrolling**: Ensure scrolling doesn't go out of bounds
4. **Responsive Layout**: Use constraints that adapt to terminal size
5. **Clean Exit**: Always restore terminal state on exit

---

## Widget Pattern

Reusable widgets encapsulate rendering logic for specific UI elements.

### Pattern Structure

```rust
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Paragraph, Widget},
};

pub struct WidgetName<'a> {
    data: &'a Data,
    // ... configuration
}

impl<'a> WidgetName<'a> {
    /// Create a new widget instance
    pub fn new(data: &'a Data) -> Self {
        Self { data }
    }

    /// Builder pattern for optional configuration
    pub fn with_style(mut self, style: Style) -> Self {
        // Configure style
        self
    }
}

impl<'a> Widget for WidgetName<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        // Rendering logic
        // 1. Create block/container
        let block = Block::default()
            .borders(Borders::ALL)
            .title(self.data.title.as_str());

        // 2. Calculate inner area
        let inner_area = block.inner(area);

        // 3. Render block
        block.render(area, buf);

        // 4. Render content in inner area
        let content = Paragraph::new(self.data.content.as_str());
        content.render(inner_area, buf);
    }
}
```

### Usage Example

```rust
// In a component's render method
let widget = WidgetName::new(&data)
    .with_style(Style::default().fg(Color::Blue));

frame.render_widget(widget, area);
```

### Key Principles

1. **Stateless**: Widgets should be stateless rendering helpers
2. **Borrowed Data**: Use references to avoid unnecessary cloning
3. **Builder Pattern**: Allow optional configuration via builder methods
4. **Composable**: Widgets can contain other widgets
5. **Respect Area**: Always render within the provided `Rect`

### Example: Card Widget

See `src/widgets/card.rs` for a complete widget implementation with:
- Rounded borders
- Label indicators
- Badge rendering
- Text wrapping

---

## Testing Pattern

Tests follow a consistent structure to ensure comprehensive coverage of business logic.

### Handler Testing Pattern

```rust
#[cfg(test)]
mod tests {
    use super::*;

    // Helper function to create test data
    fn create_test_resource() -> Resource {
        Resource {
            id: "test123".to_string(),
            name: "Test Resource".to_string(),
            desc: "A test description".to_string(),
            // ... other fields
        }
    }

    #[test]
    fn test_row_conversion_with_all_fields() {
        // Arrange
        let resource = create_test_resource();

        // Act
        let row = ResourceRow::from(resource);

        // Assert
        assert_eq!(row.name, "Test Resource");
        assert_eq!(row.description, "A test description");
    }

    #[test]
    fn test_row_conversion_with_empty_optional() {
        // Arrange
        let resource = Resource {
            optional_field: Some("".to_string()),
            ..create_test_resource()
        };

        // Act
        let row = ResourceRow::from(resource);

        // Assert
        assert_eq!(row.optional_field, ""); // Or default value
    }

    #[test]
    fn test_format_json_output() {
        // Arrange
        let resources = vec![create_test_resource()];

        // Act
        let output = format_resources(resources, &OutputFormat::Json);

        // Assert
        assert!(output.contains("\"name\": \"Test Resource\""));
        assert!(output.contains("\"id\": \"test123\""));
    }

    #[test]
    fn test_format_table_output() {
        // Arrange
        let resources = vec![create_test_resource()];

        // Act
        let output = format_resources(resources, &OutputFormat::Table);

        // Assert
        assert!(output.contains("Test Resource"));
        assert!(output.contains("test123"));
    }

    #[test]
    fn test_format_empty_resources() {
        // Arrange
        let resources = vec![];

        // Act
        let output = format_resources(resources, &OutputFormat::Table);

        // Assert
        assert_eq!(output, "No resources found.");
    }
}
```

### What to Test

**✅ DO Test:**
- Data transformations (DTO → Row conversions)
- Formatting functions (table/JSON output)
- Edge cases (empty strings, None values, special characters)
- Boolean conversions ("true"/"false" strings, status fields)
- Client initialization and getters

**❌ DON'T Test:**
- DTOs (serialization handled by serde)
- UI widgets (complex to test, minimal logic)
- OAuth flow (interactive, not unit-testable)
- API fetchers (would require mocking, focus on handler tests)
- Main function and CLI routing

### Test Organization

```rust
#[cfg(test)]
mod tests {
    use super::*;

    // Group related tests
    mod row_conversion {
        use super::*;

        #[test]
        fn with_all_fields() { /* ... */ }

        #[test]
        fn with_missing_optional() { /* ... */ }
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

## Error Handling Pattern

Consistent error handling across the codebase ensures good user experience.

### Function Signatures

```rust
use color_eyre::Result;

// All fallible functions return Result<T>
pub fn fallible_operation() -> Result<String> {
    // ... operation that might fail
    Ok(result)
}

pub async fn async_fallible_operation() -> Result<Vec<Data>> {
    // ... async operation that might fail
    Ok(data)
}
```

### Error Propagation

```rust
// Use ? operator for clean error propagation
pub async fn fetch_and_process() -> Result<ProcessedData> {
    let raw_data = fetch_data().await?;  // Propagate fetch errors
    let processed = process_data(raw_data)?;  // Propagate processing errors
    Ok(processed)
}
```

### Adding Context

```rust
use color_eyre::eyre::eyre;

// Provide context for user-facing errors
pub fn load_config() -> Result<Config> {
    let config = ConfigManager::new()?
        .get_credentials()?
        .ok_or_else(|| {
            eyre!("Not authenticated. Please run 'auth' command first.")
        })?;

    Ok(config)
}
```

### When to Use `.unwrap()`

```rust
// ✅ OK in tests
#[test]
fn test_something() {
    let data = create_data().unwrap();
    assert_eq!(data.field, expected);
}

// ✅ OK in formatting (acceptable panic)
fn format_json(data: Vec<Data>) -> String {
    serde_json::to_string_pretty(&data).unwrap()
}

// ✅ OK after explicit checks
fn safe_unwrap(opt: Option<String>) -> String {
    if opt.is_none() {
        return String::new();
    }
    opt.unwrap() // Safe because we checked above
}

// ❌ NOT OK in production code without checks
fn unsafe_operation(data: Option<Data>) -> Data {
    data.unwrap() // Could panic!
}
```

---

## Module Organization Pattern

Modules are organized to keep related functionality together while maintaining clear boundaries.

### File Structure

```
module_name/
├── mod.rs           # Public API exports and module documentation
├── types.rs         # Shared types used across the module (optional)
├── feature_a.rs     # Specific feature implementation
├── feature_b.rs     # Another feature implementation
└── utils.rs         # Internal utilities (optional)
```

### Module mod.rs Pattern

```rust
// src/module_name/mod.rs

//! Module-level documentation
//!
//! Describe what this module does and how to use it.

mod feature_a;
mod feature_b;
mod utils;  // Private utilities

// Re-export public API
pub use feature_a::PublicType;
pub use feature_a::public_function;
pub use feature_b::AnotherPublicType;

// Internal types stay private
pub(crate) use utils::internal_helper;
```

### Visibility Modifiers

```rust
// Public API - available to all crates
pub struct PublicStruct { /* ... */ }

// Crate-internal - available within this crate only
pub(crate) struct InternalStruct { /* ... */ }

// Module-internal - available within this module only
pub(super) fn helper_function() { /* ... */ }

// Private - available in this file only
fn private_function() { /* ... */ }
```

### Import Organization

```rust
// 1. Standard library imports
use std::collections::HashMap;
use std::path::PathBuf;

// 2. External crate imports (grouped and sorted)
use color_eyre::Result;
use serde::{Deserialize, Serialize};
use tokio::runtime::Runtime;

// 3. Internal crate imports
use crate::config::ConfigManager;
use crate::dto::{Board, Card};

// 4. Relative imports (from parent/sibling modules)
use super::{AppConfig, OutputFormat};
use super::utils::format_date;
```

---

## Best Practices Summary

### Do:
- ✅ Follow established patterns for consistency
- ✅ Extract pure functions for testability
- ✅ Provide helpful error messages with context
- ✅ Use type safety to prevent errors
- ✅ Document public APIs with `///` comments
- ✅ Test data transformations and business logic
- ✅ Keep functions focused and single-purpose

### Don't:
- ❌ Mix I/O and business logic
- ❌ Use `.unwrap()` in production code without checks
- ❌ Create untestable code with hidden dependencies
- ❌ Ignore error cases
- ❌ Over-engineer simple solutions
- ❌ Test framework code (serde, ratatui, etc.)

---

**Last Updated**: 2025-11-28
