# Adding Features Guide

This guide provides step-by-step instructions for extending the Trello CLI application with new features. Follow these patterns to maintain consistency and code quality.

## Table of Contents

1. [Adding a New CLI Command](#adding-a-new-cli-command)
2. [Adding a New API Fetcher](#adding-a-new-api-fetcher)
3. [Adding a New TUI Component](#adding-a-new-tui-component)
4. [Adding a New Widget](#adding-a-new-widget)
5. [Adding a New DTO](#adding-a-new-dto)
6. [Quick Reference Checklists](#quick-reference-checklists)

---

## Adding a New CLI Command

This guide walks through adding a new command that fetches data from Trello and displays it in table or JSON format.

### Example: Adding a "Cards" Command

**Goal**: Add a command to list all cards in a board.

### Step 1: Add DTO (if needed)

If the Trello API returns data you don't have a DTO for, add it to `src/dto.rs`:

```rust
// src/dto.rs

#[derive(Debug, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub name: String,
    pub desc: String,

    #[serde(rename = "idBoard")]
    pub id_board: String,

    #[serde(rename = "idList")]
    pub id_list: String,

    pub url: String,
    pub closed: bool,

    #[serde(default)]
    pub labels: Vec<Label>,

    pub badges: CardBadges,
}
```

**Guidelines**:
- Use `#[serde(rename = "...")]` for camelCase API fields
- Use `Option<T>` for nullable fields
- Use `#[serde(default)]` for fields that might be missing
- Derive `Debug, Serialize, Deserialize`

### Step 2: Create API Fetcher

Create a new file `src/trello/cards.rs`:

```rust
// src/trello/cards.rs

use color_eyre::Result;
use reqwest_oauth1::OAuthClientProvider;

use crate::dto::Card;
use super::client::TrelloClient;

/// Fetch all cards in a board
pub async fn get_cards(
    client: &TrelloClient,
    board_id: &str,
) -> Result<Vec<Card>> {
    // 1. Create OAuth credentials
    let secrets = reqwest_oauth1::Secrets::new(
        client.consumer_key(),
        client.consumer_secret()
    );
    let token = secrets.token(
        &client.auth().token,
        &client.auth().token_secret
    );

    // 2. Build API URL
    let url = format!(
        "https://api.trello.com/1/boards/{}/cards",
        board_id
    );

    // 3. Make authenticated request
    let resp = client
        .client()
        .clone()
        .oauth1(token)
        .get(&url)
        .query(&[
            ("fields", "id,name,desc,idBoard,idList,url,closed,labels,badges"),
        ])
        .send()
        .await?;

    // 4. Parse response
    let cards: Vec<Card> = resp.json().await?;
    Ok(cards)
}
```

**Common API Endpoints**:
- User's workspaces: `https://api.trello.com/1/members/me/organizations`
- Workspace boards: `https://api.trello.com/1/organizations/{id}/boards`
- Board lists: `https://api.trello.com/1/boards/{id}/lists`
- Board cards: `https://api.trello.com/1/boards/{id}/cards`
- List cards: `https://api.trello.com/1/lists/{id}/cards`

### Step 3: Export Fetcher

Update `src/trello/mod.rs` to export your new fetcher:

```rust
// src/trello/mod.rs

mod boards;
mod cards;      // Add this
mod client;
mod lists;
mod workspaces;

pub use boards::get_boards;
pub use cards::get_cards;  // Add this
pub use client::TrelloClient;
pub use lists::get_lists;
pub use workspaces::get_workspaces;
```

### Step 4: Create CLI Handler

Create a new file `src/cli/cards.rs`:

```rust
// src/cli/cards.rs

use color_eyre::Result;
use tabled::{Table, Tabled};

use crate::config::ConfigManager;
use crate::dto::Card;
use crate::trello::{self, TrelloClient};

use super::widgets::Spinner;
use super::{AppConfig, OutputFormat};

// 1. Define display row struct
#[derive(Tabled)]
struct CardRow {
    #[tabled(rename = "Name")]
    name: String,

    #[tabled(rename = "ID")]
    id: String,

    #[tabled(rename = "Status")]
    status: String,

    #[tabled(rename = "Labels")]
    labels: String,

    #[tabled(rename = "URL")]
    url: String,
}

// 2. Implement conversion from DTO to Row
impl From<Card> for CardRow {
    fn from(card: Card) -> Self {
        let status = if card.closed {
            "Closed".to_string()
        } else {
            "Open".to_string()
        };

        let labels = card.labels
            .iter()
            .map(|l| l.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");

        Self {
            name: card.name,
            id: card.id,
            status,
            labels,
            url: card.url,
        }
    }
}

// 3. Implement handler function
pub async fn handle_cards(
    config: &AppConfig,
    board_id: &str,
    format: &OutputFormat,
) -> Result<()> {
    // Load credentials
    let config_manager = ConfigManager::new()?;
    let auth = config_manager.get_credentials()?.ok_or_else(|| {
        color_eyre::eyre::eyre!("Not authenticated. Please run 'auth' command first.")
    })?;

    // Create client
    let client = TrelloClient::new(
        config.consumer_key.clone(),
        config.consumer_secret.clone(),
        auth,
    );

    // Fetch data with spinner
    let spinner = Spinner::new("Fetching cards...");
    let cards = trello::get_cards(&client, board_id).await?;
    spinner.finish();

    // Format and print output
    let output = format_cards(cards, format);
    println!("{}", output);

    Ok(())
}

// 4. Implement formatting function (testable)
fn format_cards(cards: Vec<Card>, format: &OutputFormat) -> String {
    match format {
        OutputFormat::Json => {
            serde_json::to_string_pretty(&cards).unwrap()
        }
        OutputFormat::Table => {
            if cards.is_empty() {
                "No cards found.".to_string()
            } else {
                let rows: Vec<CardRow> = cards
                    .into_iter()
                    .map(CardRow::from)
                    .collect();
                Table::new(rows).to_string()
            }
        }
    }
}

// 5. Add tests
#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_card() -> Card {
        Card {
            id: "card123".to_string(),
            name: "Test Card".to_string(),
            desc: "Description".to_string(),
            id_board: "board123".to_string(),
            id_list: "list123".to_string(),
            url: "https://trello.com/c/card123".to_string(),
            closed: false,
            labels: vec![],
            badges: Default::default(),
        }
    }

    #[test]
    fn test_card_row_conversion_open() {
        let card = create_test_card();
        let row = CardRow::from(card);

        assert_eq!(row.name, "Test Card");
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

    #[test]
    fn test_format_cards_json() {
        let cards = vec![create_test_card()];
        let output = format_cards(cards, &OutputFormat::Json);

        assert!(output.contains("\"name\": \"Test Card\""));
        assert!(output.contains("\"id\": \"card123\""));
    }

    #[test]
    fn test_format_cards_table() {
        let cards = vec![create_test_card()];
        let output = format_cards(cards, &OutputFormat::Table);

        assert!(output.contains("Test Card"));
        assert!(output.contains("card123"));
    }

    #[test]
    fn test_format_cards_empty() {
        let cards = vec![];
        let output = format_cards(cards, &OutputFormat::Table);

        assert_eq!(output, "No cards found.");
    }
}
```

### Step 5: Register Command in CLI Module

Update `src/cli/mod.rs`:

```rust
// src/cli/mod.rs

// Add module declaration
mod auth;
mod boards;
mod board_detail;
mod cards;        // Add this
mod workspaces;

// ... existing code ...

#[derive(Subcommand)]
enum Commands {
    Auth,
    Workspaces {
        #[arg(short, long, value_enum, default_value = "table")]
        format: OutputFormat,
    },
    Boards {
        workspace_id: String,
        #[arg(short, long, value_enum, default_value = "table")]
        format: OutputFormat,
    },
    BoardDetail {
        board_id: String,
    },
    // Add this:
    Cards {
        /// Board ID to fetch cards from
        board_id: String,

        /// Output format
        #[arg(short, long, value_enum, default_value = "table")]
        format: OutputFormat,
    },
}

impl Cli {
    pub async fn run(&self, config: &AppConfig) -> Result<()> {
        match &self.command {
            Commands::Auth => auth::handle_auth(config).await,
            Commands::Workspaces { format } =>
                workspaces::handle_workspaces(config, format).await,
            Commands::Boards { workspace_id, format } =>
                boards::handle_boards(config, workspace_id, format).await,
            Commands::BoardDetail { board_id } =>
                board_detail::handle_board_detail(config, board_id).await,
            // Add this:
            Commands::Cards { board_id, format } =>
                cards::handle_cards(config, board_id, format).await,
        }
    }
}
```

### Step 6: Test Your Command

```bash
# Run tests
cargo test

# Check code quality
cargo fmt
cargo clippy

# Generate coverage
./coverage.sh

# Try the command
cargo run -- cards <board-id> --format table
cargo run -- cards <board-id> --format json
```

---

## Adding a New API Fetcher

When you need to fetch different data from Trello without adding a full CLI command.

### Step 1: Define DTO

Add to `src/dto.rs` if needed (see above).

### Step 2: Create Fetcher Function

```rust
// src/trello/resource.rs

use color_eyre::Result;
use reqwest_oauth1::OAuthClientProvider;

use crate::dto::Resource;
use super::client::TrelloClient;

pub async fn get_resources(
    client: &TrelloClient,
    parent_id: &str,
) -> Result<Vec<Resource>> {
    let secrets = reqwest_oauth1::Secrets::new(
        client.consumer_key(),
        client.consumer_secret()
    );
    let token = secrets.token(
        &client.auth().token,
        &client.auth().token_secret
    );

    let url = format!(
        "https://api.trello.com/1/parent/{}/resources",
        parent_id
    );

    let resp = client
        .client()
        .clone()
        .oauth1(token)
        .get(&url)
        .query(&[("fields", "all")])
        .send()
        .await?;

    let resources: Vec<Resource> = resp.json().await?;
    Ok(resources)
}
```

### Step 3: Export in Module

```rust
// src/trello/mod.rs

mod resource;  // Add this
pub use resource::get_resources;  // Add this
```

---

## Adding a New TUI Component

Interactive terminal UI components for rich, keyboard-driven interfaces.

### Example: Adding a Card Detail View

**Goal**: Create an interactive view showing card details with keyboard navigation.

### Step 1: Create Component File

```rust
// src/ui/card_detail.rs

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame,
};

use crate::dto::Card;

pub struct CardDetailComponent {
    card: Card,
    scroll_offset: usize,
}

impl CardDetailComponent {
    pub fn new(card: Card) -> Self {
        Self {
            card,
            scroll_offset: 0,
        }
    }

    /// Handle keyboard events
    /// Returns true if should exit
    pub fn handle_key_event(&mut self, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => true,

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

    /// Render the component
    pub fn render(&mut self, frame: &mut Frame, area: Rect) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),   // Title
                Constraint::Min(0),      // Content
                Constraint::Length(1),   // Footer
            ])
            .split(area);

        self.render_title(frame, chunks[0]);
        self.render_content(frame, chunks[1]);
        self.render_footer(frame, chunks[2]);
    }

    fn scroll_up(&mut self) {
        self.scroll_offset = self.scroll_offset.saturating_sub(1);
    }

    fn scroll_down(&mut self) {
        self.scroll_offset = self.scroll_offset.saturating_add(1);
    }

    fn render_title(&self, frame: &mut Frame, area: Rect) {
        let title = Paragraph::new(self.card.name.as_str())
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title("Card Details")
            )
            .style(Style::default().add_modifier(Modifier::BOLD));

        frame.render_widget(title, area);
    }

    fn render_content(&mut self, frame: &mut Frame, area: Rect) {
        let content = Paragraph::new(self.card.desc.as_str())
            .block(Block::default().borders(Borders::ALL))
            .wrap(Wrap { trim: true })
            .scroll((self.scroll_offset as u16, 0));

        frame.render_widget(content, area);
    }

    fn render_footer(&self, frame: &mut Frame, area: Rect) {
        let help = Paragraph::new("↑/↓: Scroll | q/ESC: Exit")
            .style(Style::default().fg(Color::DarkGray));

        frame.render_widget(help, area);
    }
}
```

### Step 2: Export Component

```rust
// src/ui/mod.rs

mod board_detail;
mod card_detail;  // Add this

pub use board_detail::BoardDetailComponent;
pub use card_detail::CardDetailComponent;  // Add this
```

### Step 3: Create CLI Handler

```rust
// src/cli/card_detail.rs

use color_eyre::Result;
use crossterm::event::{self, Event};

use crate::config::ConfigManager;
use crate::trello::{self, TrelloClient};
use crate::ui::CardDetailComponent;

use super::widgets::Spinner;
use super::AppConfig;

pub async fn handle_card_detail(
    config: &AppConfig,
    card_id: &str,
) -> Result<()> {
    // Load credentials
    let config_manager = ConfigManager::new()?;
    let auth = config_manager.get_credentials()?.ok_or_else(|| {
        color_eyre::eyre::eyre!("Not authenticated. Please run 'auth' command first.")
    })?;

    // Create client
    let client = TrelloClient::new(
        config.consumer_key.clone(),
        config.consumer_secret.clone(),
        auth,
    );

    // Fetch card data
    let spinner = Spinner::new("Fetching card details...");
    let card = trello::get_card(&client, card_id).await?;
    spinner.finish();

    // Create component
    let mut component = CardDetailComponent::new(card);

    // Setup terminal
    let mut terminal = ratatui::init();
    terminal.clear()?;

    // Event loop
    loop {
        terminal.draw(|frame| {
            component.render(frame, frame.area());
        })?;

        if event::poll(std::time::Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                if component.handle_key_event(key) {
                    break;
                }
            }
        }
    }

    // Restore terminal
    ratatui::restore();

    Ok(())
}
```

### Step 4: Register in CLI

Follow the same pattern as Step 5 in "Adding a New CLI Command" above.

---

## Adding a New Widget

Reusable rendering components for consistent UI elements.

### Example: Adding a Label Widget

**Goal**: Create a reusable widget to display colored labels.

### Step 1: Create Widget File

```rust
// src/widgets/label.rs

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    text::Span,
    widgets::Widget,
};

use crate::dto::Label;

pub struct LabelWidget<'a> {
    label: &'a Label,
    compact: bool,
}

impl<'a> LabelWidget<'a> {
    pub fn new(label: &'a Label) -> Self {
        Self {
            label,
            compact: false,
        }
    }

    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    fn parse_color(&self) -> Color {
        match self.label.color.as_str() {
            "red" => Color::Red,
            "blue" => Color::Blue,
            "green" => Color::Green,
            "yellow" => Color::Yellow,
            "orange" => Color::Rgb(255, 165, 0),
            "purple" => Color::Magenta,
            _ => Color::Gray,
        }
    }
}

impl<'a> Widget for LabelWidget<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let color = self.parse_color();
        let style = Style::default().bg(color).fg(Color::Black);

        let text = if self.compact {
            format!(" {} ", self.label.color.chars().next().unwrap().to_uppercase())
        } else {
            format!(" {} ", self.label.name)
        };

        let span = Span::styled(text, style);

        // Render at position
        buf.set_span(area.x, area.y, &span, area.width);
    }
}
```

### Step 2: Export Widget

```rust
// src/widgets/mod.rs

mod card;
mod label;    // Add this
mod spinner;

pub use card::CardWidget;
pub use label::LabelWidget;  // Add this
pub use spinner::Spinner;
```

### Step 3: Use Widget in Components

```rust
// In a component's render method
use crate::widgets::LabelWidget;

for (i, label) in self.labels.iter().enumerate() {
    let label_widget = LabelWidget::new(label).compact();
    let label_area = Rect::new(
        area.x + (i * 3) as u16,
        area.y,
        3,
        1
    );
    frame.render_widget(label_widget, label_area);
}
```

---

## Adding a New DTO

When the Trello API returns new data structures.

### Step 1: Find API Documentation

Visit [Trello API Docs](https://developer.atlassian.com/cloud/trello/rest/api-group-actions/) to understand the response structure.

### Step 2: Define Struct

Add to `src/dto.rs`:

```rust
#[derive(Debug, Serialize, Deserialize)]
pub struct NewResource {
    pub id: String,
    pub name: String,

    // Use serde rename for camelCase fields
    #[serde(rename = "displayName")]
    pub display_name: String,

    // Optional fields
    pub description: Option<String>,

    // Fields with defaults
    #[serde(default)]
    pub tags: Vec<String>,

    // Nested objects
    pub metadata: ResourceMetadata,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ResourceMetadata {
    pub created_at: String,
    pub updated_at: String,
}
```

### Step 3: Test with JSON

```rust
// Quick test to verify serde parsing
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_resource() {
        let json = r#"{
            "id": "123",
            "name": "Test",
            "displayName": "Test Resource",
            "description": null,
            "tags": ["tag1", "tag2"],
            "metadata": {
                "created_at": "2025-01-01",
                "updated_at": "2025-01-02"
            }
        }"#;

        let resource: NewResource = serde_json::from_str(json).unwrap();
        assert_eq!(resource.id, "123");
        assert_eq!(resource.display_name, "Test Resource");
    }
}
```

---

## Quick Reference Checklists

### New CLI Command Checklist

- [ ] Add DTO to `src/dto.rs` (if needed)
- [ ] Create fetcher in `src/trello/<name>.rs`
- [ ] Export fetcher in `src/trello/mod.rs`
- [ ] Create handler in `src/cli/<name>.rs`
  - [ ] Define Row struct with `#[derive(Tabled)]`
  - [ ] Implement `From<DTO>` for Row
  - [ ] Implement `handle_<name>()` function
  - [ ] Implement `format_<name>()` function
  - [ ] Add tests (row conversion, JSON, table, empty)
- [ ] Add module to `src/cli/mod.rs`
- [ ] Add command to `Commands` enum
- [ ] Add routing in `Cli::run()`
- [ ] Run `cargo test`
- [ ] Run `cargo fmt && cargo clippy`
- [ ] Update documentation

### New TUI Component Checklist

- [ ] Create component file in `src/ui/<name>.rs`
  - [ ] Define state struct
  - [ ] Implement `new()` constructor
  - [ ] Implement `handle_key_event()` method
  - [ ] Implement `render()` method
  - [ ] Implement helper methods (scroll, navigation, etc.)
- [ ] Export in `src/ui/mod.rs`
- [ ] Create CLI handler in `src/cli/<name>.rs`
  - [ ] Fetch required data
  - [ ] Create component instance
  - [ ] Setup terminal
  - [ ] Implement event loop
  - [ ] Restore terminal on exit
- [ ] Register command in `src/cli/mod.rs`
- [ ] Test keyboard navigation
- [ ] Test terminal restoration on exit

### New Widget Checklist

- [ ] Create widget file in `src/widgets/<name>.rs`
  - [ ] Define widget struct with borrowed data
  - [ ] Implement `new()` constructor
  - [ ] Implement builder methods for configuration
  - [ ] Implement `Widget` trait
- [ ] Export in `src/widgets/mod.rs`
- [ ] Use widget in components
- [ ] Test rendering in different scenarios

### New API Fetcher Checklist

- [ ] Define DTO in `src/dto.rs` (if needed)
- [ ] Create fetcher in `src/trello/<name>.rs`
  - [ ] Create OAuth secrets and token
  - [ ] Build API URL
  - [ ] Make authenticated request
  - [ ] Parse JSON response
  - [ ] Handle errors
- [ ] Export in `src/trello/mod.rs`
- [ ] Use in CLI handler or component

---

**Last Updated**: 2025-11-28
