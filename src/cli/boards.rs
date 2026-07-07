use color_eyre::Result;
use tabled::{Table, Tabled};

use crate::config::ConfigManager;
use crate::dto::Board;
use crate::trello::{self, TrelloClient};

use super::widgets::Spinner;
use super::{AppConfig, OutputFormat};

#[derive(Tabled)]
struct BoardRow {
    #[tabled(rename = "Name")]
    name: String,
    #[tabled(rename = "ID")]
    id: String,
    #[tabled(rename = "Status")]
    status: String,
    #[tabled(rename = "URL")]
    url: String,
    #[tabled(rename = "Description")]
    description: String,
}

impl From<Board> for BoardRow {
    fn from(board: Board) -> Self {
        Self {
            name: board.name,
            id: board.id,
            status: if board.closed {
                "Closed".to_string()
            } else {
                "Open".to_string()
            },
            url: board.url,
            description: if board.desc.is_empty() {
                String::new()
            } else {
                board.desc
            },
        }
    }
}

pub async fn handle_boards(
    config: &AppConfig,
    workspace_id: &str,
    format: &OutputFormat,
) -> Result<()> {
    let config_manager = ConfigManager::new()?;

    let auth = config_manager.get_credentials()?.ok_or_else(|| {
        color_eyre::eyre::eyre!("Not authenticated. Please run 'auth' command first.")
    })?;

    let client = TrelloClient::new(
        config.consumer_key.clone(),
        config.consumer_secret.clone(),
        auth,
    );

    let spinner = Spinner::new("Fetching boards...");

    let boards = trello::get_boards(&client, workspace_id).await?;

    spinner.finish();

    let output = format_boards(boards, format);
    println!("{}", output);

    Ok(())
}

fn format_boards(boards: Vec<Board>, format: &OutputFormat) -> String {
    match format {
        OutputFormat::Json => serde_json::to_string_pretty(&boards).unwrap(),
        OutputFormat::Yaml => serde_yaml::to_string(&boards).unwrap(),
        OutputFormat::Table => {
            if boards.is_empty() {
                "No boards found.".to_string()
            } else {
                let rows: Vec<BoardRow> = boards.into_iter().map(BoardRow::from).collect();
                Table::new(rows).to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_board_row_conversion_open() {
        let board = Board {
            id: "board123".to_string(),
            name: "Test Board".to_string(),
            desc: "A test board".to_string(),
            closed: false,
            url: "https://trello.com/board".to_string(),
            id_organization: Some("org123".to_string()),
        };

        let row = BoardRow::from(board);
        assert_eq!(row.name, "Test Board");
        assert_eq!(row.id, "board123");
        assert_eq!(row.status, "Open");
        assert_eq!(row.url, "https://trello.com/board");
        assert_eq!(row.description, "A test board");
    }

    #[test]
    fn test_board_row_conversion_closed() {
        let board = Board {
            id: "board456".to_string(),
            name: "Closed Board".to_string(),
            desc: "An archived board".to_string(),
            closed: true,
            url: "https://trello.com/closed".to_string(),
            id_organization: None,
        };

        let row = BoardRow::from(board);
        assert_eq!(row.status, "Closed");
    }

    #[test]
    fn test_board_row_empty_description() {
        let board = Board {
            id: "board789".to_string(),
            name: "No Desc Board".to_string(),
            desc: "".to_string(),
            closed: false,
            url: "https://trello.com/nodesc".to_string(),
            id_organization: None,
        };

        let row = BoardRow::from(board);
        assert_eq!(row.description, "");
    }

    #[test]
    fn test_format_boards_json() {
        let boards = vec![Board {
            id: "1".to_string(),
            name: "Board 1".to_string(),
            desc: "First board".to_string(),
            closed: false,
            url: "https://trello.com/board1".to_string(),
            id_organization: Some("org1".to_string()),
        }];

        let output = format_boards(boards, &OutputFormat::Json);
        assert!(output.contains("\"id\": \"1\""));
        assert!(output.contains("\"name\": \"Board 1\""));
        assert!(output.contains("\"closed\": false"));
    }

    #[test]
    fn test_format_boards_table() {
        let boards = vec![Board {
            id: "1".to_string(),
            name: "Board 1".to_string(),
            desc: "First board".to_string(),
            closed: false,
            url: "https://trello.com/board1".to_string(),
            id_organization: Some("org1".to_string()),
        }];

        let output = format_boards(boards, &OutputFormat::Table);
        assert!(output.contains("Board 1"));
        assert!(output.contains("Open"));
        assert!(output.contains("Name"));
    }

    #[test]
    fn test_format_boards_empty() {
        let boards = vec![];
        let output = format_boards(boards, &OutputFormat::Table);
        assert_eq!(output, "No boards found.");
    }

    #[test]
    fn test_format_boards_multiple() {
        let boards = vec![
            Board {
                id: "1".to_string(),
                name: "Board 1".to_string(),
                desc: "First".to_string(),
                closed: false,
                url: "https://trello.com/board1".to_string(),
                id_organization: Some("org1".to_string()),
            },
            Board {
                id: "2".to_string(),
                name: "Board 2".to_string(),
                desc: "Second".to_string(),
                closed: true,
                url: "https://trello.com/board2".to_string(),
                id_organization: Some("org1".to_string()),
            },
        ];

        let output = format_boards(boards, &OutputFormat::Table);
        assert!(output.contains("Board 1"));
        assert!(output.contains("Board 2"));
        assert!(output.contains("Open"));
        assert!(output.contains("Closed"));
    }
}
