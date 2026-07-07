use color_eyre::Result;
use tabled::{Table, Tabled};

use crate::config::ConfigManager;
use crate::dto::Workspace;
use crate::trello::{self, TrelloClient};

use super::widgets::Spinner;
use super::{AppConfig, OutputFormat};

#[derive(Tabled)]
struct WorkspaceRow {
    #[tabled(rename = "Name")]
    name: String,
    #[tabled(rename = "ID")]
    id: String,
    #[tabled(rename = "URL")]
    url: String,
    #[tabled(rename = "Website")]
    website: String,
    #[tabled(rename = "Description")]
    description: String,
}

impl From<Workspace> for WorkspaceRow {
    fn from(workspace: Workspace) -> Self {
        Self {
            name: workspace.display_name,
            id: workspace.id,
            url: workspace.url,
            website: workspace
                .website
                .filter(|w| !w.is_empty())
                .unwrap_or_default(),
            description: if workspace.desc.is_empty() {
                String::new()
            } else {
                workspace.desc
            },
        }
    }
}

pub async fn handle_workspaces(config: &AppConfig, format: &OutputFormat) -> Result<()> {
    let config_manager = ConfigManager::new()?;

    let auth = config_manager.get_credentials()?.ok_or_else(|| {
        color_eyre::eyre::eyre!("Not authenticated. Please run 'auth' command first.")
    })?;

    let client = TrelloClient::new(
        config.consumer_key.clone(),
        config.consumer_secret.clone(),
        auth,
    );

    let spinner = Spinner::new("Fetching workspaces...");

    let workspaces = trello::get_workspaces(&client).await?;

    spinner.finish();

    let output = format_workspaces(workspaces, format);
    println!("{}", output);

    Ok(())
}

fn format_workspaces(workspaces: Vec<Workspace>, format: &OutputFormat) -> String {
    match format {
        OutputFormat::Json => serde_json::to_string_pretty(&workspaces).unwrap(),
        OutputFormat::Yaml => serde_yaml::to_string(&workspaces).unwrap(),
        OutputFormat::Table => {
            if workspaces.is_empty() {
                "No workspaces found.".to_string()
            } else {
                let rows: Vec<WorkspaceRow> =
                    workspaces.into_iter().map(WorkspaceRow::from).collect();
                Table::new(rows).to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_workspace_row_conversion() {
        let workspace = Workspace {
            id: "123".to_string(),
            name: "test".to_string(),
            display_name: "Test Workspace".to_string(),
            desc: "A test workspace".to_string(),
            id_organization: Some("org123".to_string()),
            url: "https://trello.com/test".to_string(),
            website: Some("https://example.com".to_string()),
        };

        let row = WorkspaceRow::from(workspace);
        assert_eq!(row.name, "Test Workspace");
        assert_eq!(row.id, "123");
        assert_eq!(row.url, "https://trello.com/test");
        assert_eq!(row.website, "https://example.com");
        assert_eq!(row.description, "A test workspace");
    }

    #[test]
    fn test_workspace_row_empty_website() {
        let workspace = Workspace {
            id: "123".to_string(),
            name: "test".to_string(),
            display_name: "Test Workspace".to_string(),
            desc: "A test workspace".to_string(),
            id_organization: None,
            url: "https://trello.com/test".to_string(),
            website: Some("".to_string()),
        };

        let row = WorkspaceRow::from(workspace);
        assert_eq!(row.website, "");
    }

    #[test]
    fn test_workspace_row_empty_description() {
        let workspace = Workspace {
            id: "123".to_string(),
            name: "test".to_string(),
            display_name: "Test Workspace".to_string(),
            desc: "".to_string(),
            id_organization: None,
            url: "https://trello.com/test".to_string(),
            website: None,
        };

        let row = WorkspaceRow::from(workspace);
        assert_eq!(row.description, "");
    }

    #[test]
    fn test_format_workspaces_json() {
        let workspaces = vec![Workspace {
            id: "1".to_string(),
            name: "ws1".to_string(),
            display_name: "Workspace 1".to_string(),
            desc: "First workspace".to_string(),
            id_organization: Some("org1".to_string()),
            url: "https://trello.com/ws1".to_string(),
            website: Some("https://example.com".to_string()),
        }];

        let output = format_workspaces(workspaces, &OutputFormat::Json);
        assert!(output.contains("\"id\": \"1\""));
        assert!(output.contains("\"displayName\": \"Workspace 1\""));
    }

    #[test]
    fn test_format_workspaces_table() {
        let workspaces = vec![Workspace {
            id: "1".to_string(),
            name: "ws1".to_string(),
            display_name: "Workspace 1".to_string(),
            desc: "First workspace".to_string(),
            id_organization: Some("org1".to_string()),
            url: "https://trello.com/ws1".to_string(),
            website: Some("https://example.com".to_string()),
        }];

        let output = format_workspaces(workspaces, &OutputFormat::Table);
        assert!(output.contains("Workspace 1"));
        assert!(output.contains("Name"));
    }

    #[test]
    fn test_format_workspaces_empty() {
        let workspaces = vec![];
        let output = format_workspaces(workspaces, &OutputFormat::Table);
        assert_eq!(output, "No workspaces found.");
    }
}
