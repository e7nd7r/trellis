use color_eyre::Result;
use tabled::{Table, Tabled};

use crate::config::ConfigManager;
use crate::dto::List;
use crate::trello::{self, TrelloClient};

use super::widgets::Spinner;
use super::{AppConfig, OutputFormat};

#[derive(Tabled)]
struct ListRow {
    #[tabled(rename = "Name")]
    name: String,
    #[tabled(rename = "ID")]
    id: String,
    #[tabled(rename = "Status")]
    status: String,
    #[tabled(rename = "Position")]
    position: String,
}

impl From<List> for ListRow {
    fn from(list: List) -> Self {
        Self {
            name: list.name,
            id: list.id,
            status: if list.closed {
                "Archived".to_string()
            } else {
                "Active".to_string()
            },
            position: format!("{:.0}", list.pos),
        }
    }
}

pub async fn handle_lists(config: &AppConfig, board_id: &str, format: &OutputFormat) -> Result<()> {
    let config_manager = ConfigManager::new()?;

    let auth = config_manager.get_credentials()?.ok_or_else(|| {
        color_eyre::eyre::eyre!("Not authenticated. Please run 'auth' command first.")
    })?;

    let client = TrelloClient::new(
        config.consumer_key.clone(),
        config.consumer_secret.clone(),
        auth,
    );

    let spinner = Spinner::new("Fetching lists...");

    let lists = trello::get_lists(&client, board_id).await?;

    spinner.finish();

    let output = format_lists(lists, format);
    println!("{}", output);

    Ok(())
}

fn format_lists(lists: Vec<List>, format: &OutputFormat) -> String {
    match format {
        OutputFormat::Json => serde_json::to_string_pretty(&lists).unwrap(),
        OutputFormat::Yaml => serde_yaml::to_string(&lists).unwrap(),
        OutputFormat::Table => {
            if lists.is_empty() {
                "No lists found.".to_string()
            } else {
                let rows: Vec<ListRow> = lists.into_iter().map(ListRow::from).collect();
                Table::new(rows).to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_list_row_conversion_active() {
        let list = List {
            id: "list123".to_string(),
            name: "To Do".to_string(),
            closed: false,
            pos: 16384.0,
            id_board: "board123".to_string(),
            subscribed: Some(false),
        };

        let row = ListRow::from(list);
        assert_eq!(row.name, "To Do");
        assert_eq!(row.id, "list123");
        assert_eq!(row.status, "Active");
        assert_eq!(row.position, "16384");
    }

    #[test]
    fn test_list_row_conversion_archived() {
        let list = List {
            id: "list456".to_string(),
            name: "Done".to_string(),
            closed: true,
            pos: 32768.0,
            id_board: "board123".to_string(),
            subscribed: None,
        };

        let row = ListRow::from(list);
        assert_eq!(row.status, "Archived");
    }

    #[test]
    fn test_format_lists_json() {
        let lists = vec![List {
            id: "1".to_string(),
            name: "To Do".to_string(),
            closed: false,
            pos: 1024.0,
            id_board: "board1".to_string(),
            subscribed: Some(false),
        }];

        let output = format_lists(lists, &OutputFormat::Json);
        assert!(output.contains("\"id\": \"1\""));
        assert!(output.contains("\"name\": \"To Do\""));
        assert!(output.contains("\"closed\": false"));
    }

    #[test]
    fn test_format_lists_table() {
        let lists = vec![List {
            id: "1".to_string(),
            name: "In Progress".to_string(),
            closed: false,
            pos: 2048.0,
            id_board: "board1".to_string(),
            subscribed: Some(true),
        }];

        let output = format_lists(lists, &OutputFormat::Table);
        assert!(output.contains("In Progress"));
        assert!(output.contains("Active"));
        assert!(output.contains("Name"));
    }

    #[test]
    fn test_format_lists_empty() {
        let lists = vec![];
        let output = format_lists(lists, &OutputFormat::Table);
        assert_eq!(output, "No lists found.");
    }

    #[test]
    fn test_format_lists_multiple() {
        let lists = vec![
            List {
                id: "1".to_string(),
                name: "To Do".to_string(),
                closed: false,
                pos: 1024.0,
                id_board: "board1".to_string(),
                subscribed: Some(false),
            },
            List {
                id: "2".to_string(),
                name: "Done".to_string(),
                closed: true,
                pos: 2048.0,
                id_board: "board1".to_string(),
                subscribed: None,
            },
        ];

        let output = format_lists(lists, &OutputFormat::Table);
        assert!(output.contains("To Do"));
        assert!(output.contains("Done"));
        assert!(output.contains("Active"));
        assert!(output.contains("Archived"));
    }
}
