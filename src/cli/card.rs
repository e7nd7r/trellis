use color_eyre::Result;
use serde::Serialize;
use tabled::{Table, Tabled};

use crate::config::ConfigManager;
use crate::embeddings::{
    Embedder, EmbeddingProvider, fastembed::FastEmbedBackend, ollama::OllamaBackend,
    voyage::VoyageBackend,
};
use crate::project_config::{EmbeddingConfig, ProjectConfigManager};
use crate::trello::{self, TrelloClient};
use crate::vectordb::{ConditionType, Filter, FilterCondition, Query, VectorDB};

use super::widgets::Spinner;
use super::{AppConfig, OutputFormat};

/// Filter options for card list command
pub struct CardListFilters<'a> {
    pub query: Option<&'a str>,
    pub board: Option<&'a str>,
    pub list: Option<&'a str>,
    pub card_type: Option<&'a str>,
    pub status: Option<&'a str>,
    pub limit: Option<usize>,
}

/// Card row for table display
#[derive(Tabled)]
struct CardRow {
    #[tabled(rename = "Name")]
    name: String,
    #[tabled(rename = "ID")]
    id: String,
    #[tabled(rename = "Type")]
    card_type: String,
    #[tabled(rename = "Status")]
    status: String,
    #[tabled(rename = "Board")]
    board: String,
    #[tabled(rename = "List")]
    list: String,
}

/// Card data for JSON/YAML output
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CardOutput {
    id: String,
    name: String,
    card_type: Option<String>,
    status: String,
    board_id: String,
    board_name: String,
    list_id: String,
    list_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    score: Option<f32>,
}

pub async fn handle_card_get(
    config: &AppConfig,
    card_id: &str,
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

    let spinner = Spinner::new("Fetching card...");
    let card = trello::get_card(&client, card_id).await?;
    spinner.finish();

    let output = match format {
        OutputFormat::Json => serde_json::to_string_pretty(&card)?,
        OutputFormat::Yaml => serde_yaml::to_string(&card)?,
        OutputFormat::Table => serde_json::to_string_pretty(&card)?,
    };
    println!("{}", output);

    Ok(())
}

pub async fn handle_card_list(
    _config: &AppConfig,
    filters: CardListFilters<'_>,
    format: &OutputFormat,
) -> Result<()> {
    // Load project config
    let project_manager = ProjectConfigManager::new()?;
    let project_config = project_manager.load()?;

    // Initialize vector database
    let db = Box::<dyn VectorDB>::try_from(&project_config)?;

    // Determine which boards to search
    let boards_to_search: Vec<_> = if let Some(board_id) = filters.board {
        project_config
            .boards
            .iter()
            .filter(|b| b.id == board_id)
            .collect()
    } else {
        project_config.boards.iter().collect()
    };

    if boards_to_search.is_empty() {
        if filters.board.is_some() {
            return Err(color_eyre::eyre::eyre!(
                "Board not found in project configuration"
            ));
        }
        return Err(color_eyre::eyre::eyre!(
            "No boards configured in trello-project.toml"
        ));
    }

    let spinner = Spinner::new("Searching cards...");

    // Generate query embedding if semantic search is requested
    let query_vector = if let Some(query_text) = filters.query {
        let provider_config = project_config.embedding.to_provider_config()?;

        let vector = match &project_config.embedding {
            EmbeddingConfig::FastEmbed { .. } => {
                let backend = FastEmbedBackend::new(provider_config)?;
                let embedder = Embedder::new(backend);
                embedder.embed(query_text)?
            }
            EmbeddingConfig::Ollama { .. } => {
                let backend = OllamaBackend::new(provider_config)?;
                let embedder = Embedder::new(backend);
                embedder.embed(query_text)?
            }
            EmbeddingConfig::Voyage { .. } => {
                let backend = VoyageBackend::new(provider_config)?;
                let embedder = Embedder::new(backend);
                embedder.embed(query_text)?
            }
        };
        Some(vector)
    } else {
        None
    };

    // Build filter from CLI options
    let filter = {
        let mut f = Filter::new();
        if let Some(list_id) = filters.list {
            f = f.must(FilterCondition::new(
                "list_id",
                ConditionType::Eq(serde_json::json!(list_id)),
            ));
        }
        if let Some(card_type) = filters.card_type {
            f = f.must(FilterCondition::new(
                "card_type",
                ConditionType::Eq(serde_json::json!(card_type)),
            ));
        }
        if let Some(status) = filters.status {
            f = f.must(FilterCondition::new(
                "status",
                ConditionType::Eq(serde_json::json!(status)),
            ));
        }
        if f.must.is_empty() { None } else { Some(f) }
    };

    let mut all_cards: Vec<CardOutput> = Vec::new();

    for board in &boards_to_search {
        let collection_name = ProjectConfigManager::board_collection_name(&board.id);

        // Check if collection exists
        if !db.collection_exists(&collection_name)? {
            continue;
        }

        // Build query with filters
        let query = Query {
            vector: query_vector.clone(),
            limit: filters.limit,
            score_threshold: if query_vector.is_some() {
                Some(0.3)
            } else {
                None
            },
            filter: filter.clone(),
        };

        // Search
        let results = db.search(&collection_name, &query)?;

        for result in results {
            let payload = match &result.point.payload {
                Some(p) => p,
                None => continue,
            };

            let id = result.point.id.clone();
            let name = payload
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("Untitled")
                .to_string();

            let list_id = payload
                .get("list_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            let card_type = payload
                .get("card_type")
                .and_then(|v| v.as_str())
                .map(String::from);

            let list_name = payload
                .get("list_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            let status = payload
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("planned")
                .to_string();

            all_cards.push(CardOutput {
                id,
                name,
                card_type,
                status,
                board_id: board.id.clone(),
                board_name: board.name.clone(),
                list_id,
                list_name,
                score: if query_vector.is_some() {
                    Some(result.score)
                } else {
                    None
                },
            });
        }
    }

    spinner.finish();

    // Format output
    match format {
        OutputFormat::Table => {
            if all_cards.is_empty() {
                println!("No cards found.");
            } else {
                let rows: Vec<CardRow> = all_cards
                    .iter()
                    .map(|c| CardRow {
                        name: truncate_string(&c.name, 40),
                        id: c.id.clone(),
                        card_type: c.card_type.clone().unwrap_or_else(|| "-".to_string()),
                        status: c.status.clone(),
                        board: truncate_string(&c.board_name, 20),
                        list: truncate_string(&c.list_name, 15),
                    })
                    .collect();
                println!("{}", Table::new(rows));
                println!("\nTotal: {} cards", all_cards.len());
            }
        }
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&all_cards)?);
        }
        OutputFormat::Yaml => {
            println!("{}", serde_yaml::to_string(&all_cards)?);
        }
    }

    Ok(())
}

fn truncate_string(s: &str, max_len: usize) -> String {
    if s.len() <= max_len {
        s.to_string()
    } else {
        format!("{}...", &s[..max_len - 3])
    }
}
