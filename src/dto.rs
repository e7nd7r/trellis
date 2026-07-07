use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    #[serde(rename = "displayName")]
    pub display_name: String,
    pub desc: String,
    #[serde(rename = "idOrganization")]
    pub id_organization: Option<String>,
    pub url: String,
    pub website: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Board {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub closed: bool,
    pub url: String,
    #[serde(rename = "idOrganization")]
    pub id_organization: Option<String>,
}

/// List DTO - represents a Trello list as returned from API
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct List {
    pub id: String,
    pub name: String,
    pub closed: bool,
    pub pos: f64,
    #[serde(rename = "idBoard")]
    pub id_board: String,
    pub subscribed: Option<bool>,
}

/// Label DTO - represents a Trello label as returned from API
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Label {
    pub id: String,
    #[serde(rename = "idBoard")]
    pub id_board: String,
    pub name: String,
    pub color: Option<String>,
}

/// Card badges - metadata about a card
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CardBadges {
    #[serde(rename = "attachmentsByType")]
    pub attachments_by_type: Option<AttachmentsByType>,
    pub location: Option<bool>,
    pub votes: Option<i32>,
    #[serde(rename = "viewingMemberVoted")]
    pub viewing_member_voted: Option<bool>,
    pub subscribed: Option<bool>,
    pub fogbugz: Option<String>,
    #[serde(rename = "checkItems")]
    pub check_items: Option<i32>,
    #[serde(rename = "checkItemsChecked")]
    pub check_items_checked: Option<i32>,
    pub comments: Option<i32>,
    pub attachments: Option<i32>,
    pub description: Option<bool>,
    pub due: Option<String>,
    pub start: Option<String>,
    #[serde(rename = "dueComplete")]
    pub due_complete: Option<bool>,
}

/// Attachments grouped by type
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachmentsByType {
    pub trello: Option<TrelloAttachments>,
}

/// Trello-specific attachment counts
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrelloAttachments {
    pub board: Option<i32>,
    pub card: Option<i32>,
}

/// Card DTO - represents a Trello card as returned from API
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub closed: bool,
    #[serde(rename = "idBoard")]
    pub id_board: String,
    #[serde(rename = "idList")]
    pub id_list: String,
    #[serde(rename = "idLabels")]
    pub id_labels: Vec<String>,
    pub labels: Vec<Label>,
    pub badges: Option<CardBadges>,
    pub pos: f64,
    pub url: String,
    #[serde(rename = "shortUrl")]
    pub short_url: String,
    pub subscribed: Option<bool>,
    #[serde(rename = "dateLastActivity")]
    pub date_last_activity: Option<String>,
    /// Start date (ISO 8601 format)
    pub start: Option<String>,
    /// Due date (ISO 8601 format)
    pub due: Option<String>,
    /// Whether the due date is complete
    #[serde(rename = "dueComplete")]
    pub due_complete: Option<bool>,
}
