//! Frontmatter parsing and building for card descriptions
//!
//! Cards can have YAML frontmatter in their descriptions to define
//! hierarchy and metadata for roadmap generation.
//!
//! Format:
//! ```yaml
//! ---
//! parent: <trello_card_id>
//! type: epic|feature|task
//! weight: <number>
//! ---
//!
//! Actual description here...
//! ```

use serde::{Deserialize, Serialize};
use std::fmt;

/// Frontmatter metadata for a card
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Frontmatter {
    /// Parent card ID (Trello card ID)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Card type: epic, feature, or task
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub card_type: Option<String>,
    /// Weight for ordering/sizing
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<u32>,
}

impl Frontmatter {
    /// Check if frontmatter has any values set
    pub fn is_empty(&self) -> bool {
        self.parent.is_none() && self.card_type.is_none() && self.weight.is_none()
    }
}

/// Error type for frontmatter parsing
#[derive(Debug, Clone)]
pub enum FrontmatterError {
    /// Has opening delimiter but missing closing delimiter
    MissingClosingDelimiter,
    /// YAML parsing failed
    YamlParseError(String),
}

impl fmt::Display for FrontmatterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrontmatterError::MissingClosingDelimiter => {
                write!(f, "Frontmatter has opening '---' but missing closing '---'")
            }
            FrontmatterError::YamlParseError(msg) => {
                write!(f, "YAML parse error: {}", msg)
            }
        }
    }
}

impl std::error::Error for FrontmatterError {}

/// Result of parsing a description with potential frontmatter
#[derive(Debug, Clone)]
pub struct ParsedDescription {
    /// Extracted frontmatter (if any)
    pub frontmatter: Frontmatter,
    /// The description content without frontmatter
    pub content: String,
}

/// Try to parse frontmatter from a card description with detailed errors.
///
/// Returns:
/// - `Ok(Some(parsed))` if frontmatter was found and parsed successfully
/// - `Ok(None)` if no frontmatter delimiter was found
/// - `Err(error)` if frontmatter delimiter was found but parsing failed
pub fn try_parse_frontmatter(
    description: &str,
) -> Result<Option<ParsedDescription>, FrontmatterError> {
    let trimmed = description.trim();

    // Check if it starts with frontmatter delimiter
    if !trimmed.starts_with("---") {
        return Ok(None);
    }

    // Find the closing delimiter
    let after_first = &trimmed[3..];
    if let Some(end_idx) = after_first.find("\n---") {
        let yaml_content = after_first[..end_idx].trim();
        let remaining = after_first[end_idx + 4..].trim();

        // Try to parse the YAML
        match serde_yaml::from_str::<Frontmatter>(yaml_content) {
            Ok(fm) => Ok(Some(ParsedDescription {
                frontmatter: fm,
                content: remaining.to_string(),
            })),
            Err(e) => Err(FrontmatterError::YamlParseError(e.to_string())),
        }
    } else {
        // Has opening --- but no closing ---
        Err(FrontmatterError::MissingClosingDelimiter)
    }
}

/// Parse frontmatter from a card description.
///
/// Returns the frontmatter and the remaining description content.
/// If parsing fails, returns default frontmatter and the original content.
///
/// For detailed error information, use [`try_parse_frontmatter`] instead.
pub fn parse_frontmatter(description: &str) -> ParsedDescription {
    match try_parse_frontmatter(description) {
        Ok(Some(parsed)) => parsed,
        Ok(None) | Err(_) => ParsedDescription {
            frontmatter: Frontmatter::default(),
            content: description.to_string(),
        },
    }
}

/// Build a description with frontmatter
///
/// If frontmatter is empty, returns just the content.
pub fn build_description(frontmatter: &Frontmatter, content: &str) -> String {
    if frontmatter.is_empty() {
        return content.to_string();
    }

    // Serialize frontmatter to YAML
    let yaml = serde_yaml::to_string(frontmatter)
        .unwrap_or_default()
        .trim()
        .to_string();

    if content.is_empty() {
        format!("---\n{}\n---", yaml)
    } else {
        format!("---\n{}\n---\n\n{}", yaml, content)
    }
}

/// Merge new frontmatter values with existing ones
///
/// New values override existing ones, but None values preserve existing.
pub fn merge_frontmatter(existing: &Frontmatter, updates: &Frontmatter) -> Frontmatter {
    Frontmatter {
        parent: updates.parent.clone().or_else(|| existing.parent.clone()),
        card_type: updates
            .card_type
            .clone()
            .or_else(|| existing.card_type.clone()),
        weight: updates.weight.or(existing.weight),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_no_frontmatter() {
        let desc = "Just a regular description";
        let parsed = parse_frontmatter(desc);
        assert!(parsed.frontmatter.is_empty());
        assert_eq!(parsed.content, "Just a regular description");
    }

    #[test]
    fn test_parse_with_frontmatter() {
        let desc = r#"---
parent: abc123
type: feature
weight: 10
---

This is the actual description."#;

        let parsed = parse_frontmatter(desc);
        assert_eq!(parsed.frontmatter.parent, Some("abc123".to_string()));
        assert_eq!(parsed.frontmatter.card_type, Some("feature".to_string()));
        assert_eq!(parsed.frontmatter.weight, Some(10));
        assert_eq!(parsed.content, "This is the actual description.");
    }

    #[test]
    fn test_build_description_empty_frontmatter() {
        let fm = Frontmatter::default();
        let result = build_description(&fm, "My description");
        assert_eq!(result, "My description");
    }

    #[test]
    fn test_build_description_with_frontmatter() {
        let fm = Frontmatter {
            parent: Some("abc123".to_string()),
            card_type: Some("task".to_string()),
            weight: None,
        };
        let result = build_description(&fm, "My description");
        assert!(result.starts_with("---\n"));
        assert!(result.contains("parent: abc123"));
        assert!(result.contains("type: task"));
        assert!(result.ends_with("My description"));
    }

    #[test]
    fn test_merge_frontmatter() {
        let existing = Frontmatter {
            parent: Some("old_parent".to_string()),
            card_type: Some("feature".to_string()),
            weight: Some(5),
        };
        let updates = Frontmatter {
            parent: Some("new_parent".to_string()),
            card_type: None,
            weight: Some(10),
        };
        let merged = merge_frontmatter(&existing, &updates);
        assert_eq!(merged.parent, Some("new_parent".to_string()));
        assert_eq!(merged.card_type, Some("feature".to_string())); // preserved
        assert_eq!(merged.weight, Some(10)); // updated
    }
}
