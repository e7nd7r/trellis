//! Database models for vector storage
//!
//! This module contains models and helpers for data stored in the vector database.

mod card_payload;
mod frontmatter;

pub use card_payload::{
    BoardContext, create_card_payload, create_searchable_text, format_card_dates,
};
pub use frontmatter::{
    Frontmatter, FrontmatterError, ParsedDescription, build_description, merge_frontmatter,
    parse_frontmatter, try_parse_frontmatter,
};
