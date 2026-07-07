//! Card payload model for vector database indexing
//!
//! This module provides the single source of truth for card payload structure
//! used by both MCP tools and CLI indexing.

use std::collections::HashMap;

use serde_json::json;

use crate::datetime::{format_datetime_local, get_effective_tz};
use crate::dto::{Card, List};
use crate::models::parse_frontmatter;
use crate::roadmap::derive_status_from_list;

/// Context information for enriching card payloads during indexing
#[derive(Debug, Clone, Default)]
pub struct BoardContext {
    /// Board name
    pub board_name: String,
    /// Map of list_id -> list_name for quick lookup
    pub lists: HashMap<String, String>,
}

impl BoardContext {
    /// Create a new BoardContext from board name and lists
    pub fn new(board_name: String, lists: &[List]) -> Self {
        let list_map = lists
            .iter()
            .map(|l| (l.id.clone(), l.name.clone()))
            .collect();
        Self {
            board_name,
            lists: list_map,
        }
    }

    /// Get list name by ID
    pub fn get_list_name(&self, list_id: &str) -> Option<&str> {
        self.lists.get(list_id).map(|s| s.as_str())
    }
}

/// Create the enriched payload for a card
///
/// This is the single source of truth for card payload structure.
/// Used by both MCP tools and CLI indexing.
pub fn create_card_payload(card: &Card, context: Option<&BoardContext>) -> serde_json::Value {
    // Get list_name and board_name from context if available
    let list_name = context.and_then(|ctx| ctx.get_list_name(&card.id_list).map(String::from));
    let board_name = context.map(|ctx| ctx.board_name.clone());

    // Extract frontmatter fields
    let parsed = parse_frontmatter(&card.desc);
    let card_type = parsed.frontmatter.card_type;
    let parent_id = parsed.frontmatter.parent;
    let weight = parsed.frontmatter.weight;

    // Derive status from list name
    let status = list_name
        .as_ref()
        .map(|ln| match derive_status_from_list(ln) {
            crate::roadmap::CardStatus::Completed => "completed",
            crate::roadmap::CardStatus::InProgress => "in-progress",
            crate::roadmap::CardStatus::Planned => "planned",
        });

    // Extract badges info for summary
    let badges = card.badges.as_ref();

    // Create payload with card metadata (enriched with context)
    // Prefer top-level start/due fields, fallback to badges for compatibility
    let start_date = card
        .start
        .clone()
        .or_else(|| badges.and_then(|b| b.start.clone()));
    let due_date = card
        .due
        .clone()
        .or_else(|| badges.and_then(|b| b.due.clone()));
    let due_complete = card
        .due_complete
        .or_else(|| badges.and_then(|b| b.due_complete));

    json!({
        "card_id": card.id,
        "name": card.name,
        "desc": card.desc,
        "card_type": card_type,
        "parent_id": parent_id,
        "weight": weight,
        "status": status,
        "board_id": card.id_board,
        "board_name": board_name,
        "list_id": card.id_list,
        "list_name": list_name,
        "url": card.url,
        "labels": card.labels.iter().map(|l| json!({
            "name": l.name,
            "color": l.color,
        })).collect::<Vec<_>>(),
        "comments_count": badges.and_then(|b| b.comments),
        "attachments_count": badges.and_then(|b| b.attachments),
        "checklist_items_total": badges.and_then(|b| b.check_items),
        "checklist_items_completed": badges.and_then(|b| b.check_items_checked),
        "has_description": badges.and_then(|b| b.description),
        "start_date": start_date,
        "due_date": due_date,
        "due_date_completed": due_complete,
        "closed": card.closed,
        "pos": card.pos,
        "last_activity_date": card.date_last_activity,
    })
}

/// Create searchable text from card by combining relevant fields
pub fn create_searchable_text(card: &Card) -> String {
    let mut parts = Vec::new();

    // Add card name (most important)
    if !card.name.is_empty() {
        parts.push(card.name.clone());
    }

    // Add description
    if !card.desc.is_empty() {
        parts.push(card.desc.clone());
    }

    // Add label names
    let label_names: Vec<String> = card
        .labels
        .iter()
        .filter(|l| !l.name.is_empty())
        .map(|l| l.name.clone())
        .collect();

    if !label_names.is_empty() {
        parts.push(format!("Labels: {}", label_names.join(", ")));
    }

    parts.join(" | ")
}

/// Transform date fields in card payload to show local time + UTC
///
/// Formats `due_date`, `start_date`, and `last_activity_date` fields
/// to display as "YYYY-MM-DD HH:MM TZ (HH:MM UTC)" format.
pub fn format_card_dates(mut card_data: serde_json::Value) -> serde_json::Value {
    let tz = get_effective_tz();

    if let Some(obj) = card_data.as_object_mut() {
        // Format due_date
        if let Some(due) = obj.get("due_date").and_then(|v| v.as_str()) {
            obj.insert(
                "due_date".to_string(),
                serde_json::Value::String(format_datetime_local(due, &tz)),
            );
        }

        // Format start_date
        if let Some(start) = obj.get("start_date").and_then(|v| v.as_str()) {
            obj.insert(
                "start_date".to_string(),
                serde_json::Value::String(format_datetime_local(start, &tz)),
            );
        }

        // Format last_activity_date
        if let Some(activity) = obj.get("last_activity_date").and_then(|v| v.as_str()) {
            obj.insert(
                "last_activity_date".to_string(),
                serde_json::Value::String(format_datetime_local(activity, &tz)),
            );
        }
    }

    card_data
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::Label;

    fn make_test_card() -> Card {
        Card {
            id: "123".to_string(),
            name: "Task Name".to_string(),
            desc: "Task description here".to_string(),
            closed: false,
            id_board: "board1".to_string(),
            id_list: "list1".to_string(),
            id_labels: vec!["label1".to_string()],
            labels: vec![Label {
                id: "label1".to_string(),
                id_board: "board1".to_string(),
                name: "Important".to_string(),
                color: Some("red".to_string()),
            }],
            badges: None,
            pos: 1.0,
            url: "https://trello.com/c/123".to_string(),
            short_url: "https://trello.com/c/123".to_string(),
            subscribed: None,
            date_last_activity: None,
            start: None,
            due: None,
            due_complete: None,
        }
    }

    #[test]
    fn test_create_searchable_text_full() {
        let card = make_test_card();
        let text = create_searchable_text(&card);
        assert_eq!(
            text,
            "Task Name | Task description here | Labels: Important"
        );
    }

    #[test]
    fn test_create_searchable_text_no_desc() {
        let mut card = make_test_card();
        card.desc = "".to_string();
        card.labels = vec![];

        let text = create_searchable_text(&card);
        assert_eq!(text, "Task Name");
    }

    #[test]
    fn test_create_card_payload_without_context() {
        let card = make_test_card();
        let payload = create_card_payload(&card, None);

        assert_eq!(payload["card_id"], "123");
        assert_eq!(payload["name"], "Task Name");
        assert!(payload["board_name"].is_null());
        assert!(payload["list_name"].is_null());
    }

    #[test]
    fn test_create_card_payload_with_context() {
        let card = make_test_card();
        let lists = vec![List {
            id: "list1".to_string(),
            name: "In Progress".to_string(),
            closed: false,
            pos: 1.0,
            id_board: "board1".to_string(),
            subscribed: None,
        }];
        let context = BoardContext::new("My Board".to_string(), &lists);
        let payload = create_card_payload(&card, Some(&context));

        assert_eq!(payload["card_id"], "123");
        assert_eq!(payload["board_name"], "My Board");
        assert_eq!(payload["list_name"], "In Progress");
    }
}
