//! Roadmap generation from Trello card hierarchy
//!
//! This module provides shared roadmap generation logic used by both
//! the CLI command and MCP tool.

use std::collections::HashMap;

use color_eyre::Result;
use serde::Serialize;

use crate::config::ConfigManager;
use crate::dto::Card;
use crate::models::Frontmatter;
use crate::project_config::ProjectConfigManager;
use crate::trello::{TrelloClient, get_board_cards, get_lists};

/// Card status derived from list name
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CardStatus {
    Completed,
    InProgress,
    Planned,
}

/// Derive status from list name
pub fn derive_status_from_list(list_name: &str) -> CardStatus {
    let name_lower = list_name.to_lowercase();

    if name_lower.contains("done")
        || name_lower.contains("complete")
        || name_lower.contains("finished")
        || name_lower.contains("closed")
        || name_lower.contains("released")
        || name_lower.contains("shipped")
    {
        CardStatus::Completed
    } else if name_lower.contains("progress")
        || name_lower.contains("doing")
        || name_lower.contains("review")
        || name_lower.contains("testing")
        || name_lower.contains("active")
        || name_lower.contains("current")
    {
        CardStatus::InProgress
    } else {
        CardStatus::Planned
    }
}

/// A roadmap item (initiative, epic, feature, or task)
#[derive(Debug, Clone, Serialize)]
pub struct RoadmapItem {
    /// Unique identifier (board ID for initiatives, card ID for others)
    pub id: String,
    /// Display name
    pub name: String,
    /// Start date (ISO 8601 date format)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    /// End date (ISO 8601 date format)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
    /// Current status
    pub status: CardStatus,
    /// Item type: initiative, epic, feature, task, chore, docs
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub item_type: Option<String>,
    /// Trello card ID for tracked items
    #[serde(rename = "trackId", skip_serializing_if = "Option::is_none")]
    pub track_id: Option<String>,
    /// Weight for sizing/ordering (0-100)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<u32>,
    /// Child items
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<RoadmapItem>,
}

/// The full roadmap structure (matches platform RoadmapChart format)
#[derive(Debug, Serialize)]
pub struct RoadmapRoot {
    /// All roadmap items (initiatives at root level)
    pub roadmap: Vec<RoadmapItem>,
}

/// Roadmap statistics
#[derive(Debug, Clone, Serialize)]
pub struct RoadmapStats {
    pub total_cards: usize,
    pub initiatives: usize,
    pub epics: usize,
    pub features: usize,
    pub tasks: usize,
    pub chores: usize,
    pub docs: usize,
    pub uncategorized: usize,
}

/// Result of roadmap generation
pub struct GenerateRoadmapResult {
    pub roadmap: RoadmapRoot,
    pub stats: RoadmapStats,
}

/// Extract date portion from UTC datetime string (no timezone conversion).
fn extract_date(datetime: Option<&String>) -> Option<String> {
    datetime.map(|dt| {
        if let Some(t_idx) = dt.find('T') {
            dt[..t_idx].to_string()
        } else {
            dt.clone()
        }
    })
}

/// Try to parse frontmatter from card description
fn try_parse_frontmatter(desc: &str) -> Option<Frontmatter> {
    if desc.is_empty() {
        return None;
    }
    let parsed = crate::models::parse_frontmatter(desc);
    let fm = parsed.frontmatter;
    // Return Some only if frontmatter has any meaningful content
    if fm.parent.is_some() || fm.card_type.is_some() || fm.weight.is_some() {
        Some(fm)
    } else {
        None
    }
}

/// Internal struct for card data with status
struct CardData {
    id: String,
    name: String,
    card_type: Option<String>,
    weight: Option<u32>,
    start: Option<String>,
    end: Option<String>,
    status: CardStatus,
}

/// Recursive tree builder
fn build_roadmap_tree(
    card_id: &str,
    card_data: &HashMap<String, CardData>,
    children_map: &HashMap<String, Vec<String>>,
) -> Option<RoadmapItem> {
    let data = card_data.get(card_id)?;

    let children: Vec<RoadmapItem> = children_map
        .get(card_id)
        .map(|kids| {
            kids.iter()
                .filter_map(|id| build_roadmap_tree(id, card_data, children_map))
                .collect()
        })
        .unwrap_or_default();

    Some(RoadmapItem {
        id: data.id.clone(),
        name: data.name.clone(),
        start: data.start.clone(),
        end: data.end.clone(),
        status: data.status,
        item_type: data.card_type.clone(),
        track_id: Some(data.id.clone()),
        weight: data.weight,
        children,
    })
}

/// Process cards from a board into roadmap items
fn process_board_cards(
    cards: &[Card],
    list_map: &HashMap<String, String>,
    board_id: &str,
    board_name: &str,
    stats: &mut RoadmapStats,
) -> RoadmapItem {
    let mut card_data: HashMap<String, CardData> = HashMap::new();
    let mut children_map: HashMap<String, Vec<String>> = HashMap::new();
    let mut root_cards: Vec<String> = Vec::new();
    let mut chore_cards: Vec<RoadmapItem> = Vec::new();

    // Track date ranges for initiative rollup
    let mut earliest_start: Option<String> = None;
    let mut latest_end: Option<String> = None;
    let mut has_in_progress = false;
    let mut all_completed = true;

    for card in cards {
        let fm = try_parse_frontmatter(&card.desc);

        let card_type = fm.as_ref().and_then(|f| f.card_type.clone());
        let weight = fm.as_ref().and_then(|f| f.weight);
        let parent = fm.as_ref().and_then(|f| f.parent.clone());

        // Count by type (for stats)
        match card_type.as_deref() {
            Some("epic") => stats.epics += 1,
            Some("feature") => stats.features += 1,
            Some("task") => stats.tasks += 1,
            Some("chore") => stats.chores += 1,
            Some("docs") => stats.docs += 1,
            _ => stats.uncategorized += 1,
        }

        // Skip docs items - they don't appear in the roadmap
        if card_type.as_deref() == Some("docs") {
            continue;
        }

        // Derive status from list name
        let list_name = list_map
            .get(&card.id_list)
            .map(|s| s.as_str())
            .unwrap_or("");
        let status = derive_status_from_list(list_name);

        // Track initiative-level status (exclude chores from status calculation)
        if card_type.as_deref() != Some("chore") {
            if status == CardStatus::InProgress {
                has_in_progress = true;
            }
            if status != CardStatus::Completed {
                all_completed = false;
            }
        }

        // Extract dates (UTC - consumer handles timezone)
        let start = extract_date(card.start.as_ref());
        let end = extract_date(card.due.as_ref());

        // Track date ranges for initiative rollup (exclude chores)
        if card_type.as_deref() != Some("chore") {
            if let Some(ref s) = start
                && (earliest_start.is_none() || s < earliest_start.as_ref().unwrap())
            {
                earliest_start = Some(s.clone());
            }
            if let Some(ref e) = end
                && (latest_end.is_none() || e > latest_end.as_ref().unwrap())
            {
                latest_end = Some(e.clone());
            }
        }

        // Handle chores separately - collect them for the virtual Chores item
        if card_type.as_deref() == Some("chore") {
            chore_cards.push(RoadmapItem {
                id: card.id.clone(),
                name: card.name.clone(),
                start,
                end,
                status,
                item_type: Some("chore".to_string()),
                track_id: Some(card.id.clone()),
                weight,
                children: vec![],
            });
            continue;
        }

        // Track parent-child relationships for non-chore items
        if let Some(ref parent_id) = parent {
            children_map
                .entry(parent_id.clone())
                .or_default()
                .push(card.id.clone());
        } else {
            root_cards.push(card.id.clone());
        }

        card_data.insert(
            card.id.clone(),
            CardData {
                id: card.id.clone(),
                name: card.name.clone(),
                card_type,
                weight,
                start,
                end,
                status,
            },
        );
    }

    stats.total_cards += cards.len();

    // Determine initiative status based on children (excluding chores)
    let initiative_status = if all_completed && !card_data.is_empty() {
        CardStatus::Completed
    } else if has_in_progress {
        CardStatus::InProgress
    } else {
        CardStatus::Planned
    };

    // Build root items for this board (children of the initiative)
    let mut children: Vec<RoadmapItem> = root_cards
        .iter()
        .filter_map(|id| build_roadmap_tree(id, &card_data, &children_map))
        .collect();

    // Add virtual "Chores" item if there are any chores
    if !chore_cards.is_empty() {
        let chores_all_completed = chore_cards
            .iter()
            .all(|c| c.status == CardStatus::Completed);
        let chores_has_in_progress = chore_cards
            .iter()
            .any(|c| c.status == CardStatus::InProgress);
        let chores_status = if chores_all_completed {
            CardStatus::Completed
        } else if chores_has_in_progress {
            CardStatus::InProgress
        } else {
            CardStatus::Planned
        };

        children.push(RoadmapItem {
            id: format!("{}-chores", board_id),
            name: "Chores".to_string(),
            start: None,
            end: None,
            status: chores_status,
            item_type: Some("chore".to_string()),
            track_id: None,
            weight: None,
            children: chore_cards,
        });
    }

    // Create initiative item for this board
    RoadmapItem {
        id: board_id.to_string(),
        name: board_name.to_string(),
        start: earliest_start,
        end: latest_end,
        status: initiative_status,
        item_type: Some("initiative".to_string()),
        track_id: None,
        weight: None,
        children,
    }
}

/// Generate a roadmap from all project boards
pub async fn generate_roadmap(
    consumer_key: &str,
    consumer_secret: &str,
) -> Result<GenerateRoadmapResult> {
    // Load project config
    let project_manager = ProjectConfigManager::new()?;
    let project_config = project_manager.load()?;

    // Load credentials and create client
    let config_manager = ConfigManager::new()?;
    let auth = config_manager
        .get_credentials()?
        .ok_or_else(|| color_eyre::eyre::eyre!("Not authenticated. Run 'trellis auth' first."))?;

    let client = TrelloClient::new(consumer_key.to_string(), consumer_secret.to_string(), auth);

    let mut stats = RoadmapStats {
        total_cards: 0,
        initiatives: 0,
        epics: 0,
        features: 0,
        tasks: 0,
        chores: 0,
        docs: 0,
        uncategorized: 0,
    };

    let mut initiatives: Vec<RoadmapItem> = Vec::new();

    // Process each board
    for board in &project_config.boards {
        // Fetch lists to build list_id -> list_name map for status derivation
        let lists = get_lists(&client, &board.id).await?;

        let list_map: HashMap<String, String> = lists
            .iter()
            .map(|l| (l.id.clone(), l.name.clone()))
            .collect();

        // Fetch cards
        let cards = get_board_cards(&client, &board.id).await?;

        // Process this board into a roadmap initiative
        let initiative = process_board_cards(&cards, &list_map, &board.id, &board.name, &mut stats);
        initiatives.push(initiative);
    }

    stats.initiatives = initiatives.len();

    let roadmap = RoadmapRoot {
        roadmap: initiatives,
    };

    Ok(GenerateRoadmapResult { roadmap, stats })
}
