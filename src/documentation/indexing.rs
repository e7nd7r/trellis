use crate::documentation::FrontMatter;

/// Configuration for how to prepare text for embedding.
#[derive(Debug, Clone)]
pub struct EmbeddingTextConfig {
    /// Number of times to repeat tags for emphasis (1-3 recommended)
    pub tag_weight: u8,

    /// Whether to include the title in the embedding text
    pub include_title: bool,

    /// Whether to include the description in the embedding text
    pub include_description: bool,
}

impl Default for EmbeddingTextConfig {
    fn default() -> Self {
        Self {
            tag_weight: 1,
            include_title: true,
            include_description: true,
        }
    }
}

/// Prepare document text for embedding by concatenating metadata and content.
///
/// Format: `"Tags: {tags}\n\n{title}\n\n{description}\n\n{content}"`
///
/// # Arguments
/// * `front_matter` - Parsed front matter metadata
/// * `content` - Document content (without front matter)
/// * `config` - Configuration for text preparation
///
/// # Returns
/// A formatted string optimized for embedding.
///
/// # Examples
/// ```
/// use trellis::documentation::{FrontMatter, prepare_embedding_text, EmbeddingTextConfig};
///
/// let front_matter = FrontMatter {
///     title: Some("My Document".to_string()),
///     tags: vec!["rust".to_string(), "tutorial".to_string()],
///     ..Default::default()
/// };
/// let content = "This is the document content.";
///
/// let text = prepare_embedding_text(&front_matter, content, &EmbeddingTextConfig::default());
/// assert!(text.contains("Tags: rust, tutorial"));
/// assert!(text.contains("My Document"));
/// ```
pub fn prepare_embedding_text(
    front_matter: &FrontMatter,
    content: &str,
    config: &EmbeddingTextConfig,
) -> String {
    let mut parts = Vec::new();

    // Add tags with optional weighting
    if !front_matter.tags.is_empty() {
        let tags_str = front_matter.tags.join(", ");
        let weighted_tags = if config.tag_weight > 1 {
            // Repeat tags for emphasis
            let repeated: Vec<_> = (0..config.tag_weight).map(|_| tags_str.as_str()).collect();
            repeated.join(" | ")
        } else {
            tags_str
        };
        parts.push(format!("Tags: {}", weighted_tags));
    }

    // Add title if present and configured
    if config.include_title
        && let Some(title) = &front_matter.title
        && !title.is_empty()
    {
        parts.push(title.clone());
    }

    // Add description if present and configured
    if config.include_description
        && let Some(description) = &front_matter.description
        && !description.is_empty()
    {
        parts.push(description.clone());
    }

    // Add content
    let trimmed_content = content.trim();
    if !trimmed_content.is_empty() {
        parts.push(trimmed_content.to_string());
    }

    parts.join("\n\n")
}

/// Prepare document text for embedding using default configuration.
pub fn prepare_embedding_text_default(front_matter: &FrontMatter, content: &str) -> String {
    prepare_embedding_text(front_matter, content, &EmbeddingTextConfig::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_prepare_with_all_fields() {
        let front_matter = FrontMatter {
            title: Some("Test Document".to_string()),
            description: Some("A test description".to_string()),
            tags: vec!["rust".to_string(), "testing".to_string()],
            ..Default::default()
        };
        let content = "This is the content.";

        let text = prepare_embedding_text(&front_matter, content, &EmbeddingTextConfig::default());

        assert!(text.starts_with("Tags: rust, testing"));
        assert!(text.contains("Test Document"));
        assert!(text.contains("A test description"));
        assert!(text.contains("This is the content."));
    }

    #[test]
    fn test_prepare_without_tags() {
        let front_matter = FrontMatter {
            title: Some("Test Document".to_string()),
            tags: vec![],
            ..Default::default()
        };
        let content = "This is the content.";

        let text = prepare_embedding_text(&front_matter, content, &EmbeddingTextConfig::default());

        assert!(!text.contains("Tags:"));
        assert!(text.starts_with("Test Document"));
        assert!(text.contains("This is the content."));
    }

    #[test]
    fn test_prepare_without_title() {
        let front_matter = FrontMatter {
            title: None,
            tags: vec!["rust".to_string()],
            ..Default::default()
        };
        let content = "This is the content.";

        let text = prepare_embedding_text(&front_matter, content, &EmbeddingTextConfig::default());

        assert!(text.starts_with("Tags: rust"));
        assert!(text.contains("This is the content."));
    }

    #[test]
    fn test_prepare_content_only() {
        let front_matter = FrontMatter::default();
        let content = "Just content, nothing else.";

        let text = prepare_embedding_text(&front_matter, content, &EmbeddingTextConfig::default());

        assert_eq!(text, "Just content, nothing else.");
    }

    #[test]
    fn test_prepare_with_tag_weighting() {
        let front_matter = FrontMatter {
            tags: vec!["rust".to_string(), "tutorial".to_string()],
            ..Default::default()
        };
        let content = "Content here.";

        let config = EmbeddingTextConfig {
            tag_weight: 2,
            ..Default::default()
        };

        let text = prepare_embedding_text(&front_matter, content, &config);

        assert!(text.contains("Tags: rust, tutorial | rust, tutorial"));
    }

    #[test]
    fn test_prepare_with_tag_weighting_three() {
        let front_matter = FrontMatter {
            tags: vec!["api".to_string()],
            ..Default::default()
        };
        let content = "Content.";

        let config = EmbeddingTextConfig {
            tag_weight: 3,
            ..Default::default()
        };

        let text = prepare_embedding_text(&front_matter, content, &config);

        assert!(text.contains("Tags: api | api | api"));
    }

    #[test]
    fn test_prepare_without_title_config() {
        let front_matter = FrontMatter {
            title: Some("Should Not Appear".to_string()),
            tags: vec!["test".to_string()],
            ..Default::default()
        };
        let content = "Content.";

        let config = EmbeddingTextConfig {
            include_title: false,
            ..Default::default()
        };

        let text = prepare_embedding_text(&front_matter, content, &config);

        assert!(!text.contains("Should Not Appear"));
        assert!(text.contains("Tags: test"));
        assert!(text.contains("Content."));
    }

    #[test]
    fn test_prepare_without_description_config() {
        let front_matter = FrontMatter {
            title: Some("Title".to_string()),
            description: Some("Should Not Appear".to_string()),
            ..Default::default()
        };
        let content = "Content.";

        let config = EmbeddingTextConfig {
            include_description: false,
            ..Default::default()
        };

        let text = prepare_embedding_text(&front_matter, content, &config);

        assert!(text.contains("Title"));
        assert!(!text.contains("Should Not Appear"));
        assert!(text.contains("Content."));
    }

    #[test]
    fn test_prepare_trims_content() {
        let front_matter = FrontMatter::default();
        let content = "  \n  Content with whitespace  \n  ";

        let text = prepare_embedding_text(&front_matter, content, &EmbeddingTextConfig::default());

        assert_eq!(text, "Content with whitespace");
    }

    #[test]
    fn test_prepare_empty_content() {
        let front_matter = FrontMatter {
            title: Some("Title Only".to_string()),
            ..Default::default()
        };
        let content = "";

        let text = prepare_embedding_text(&front_matter, content, &EmbeddingTextConfig::default());

        assert_eq!(text, "Title Only");
    }

    #[test]
    fn test_prepare_empty_everything() {
        let front_matter = FrontMatter::default();
        let content = "";

        let text = prepare_embedding_text(&front_matter, content, &EmbeddingTextConfig::default());

        assert_eq!(text, "");
    }

    #[test]
    fn test_prepare_default_function() {
        let front_matter = FrontMatter {
            title: Some("Test".to_string()),
            tags: vec!["tag".to_string()],
            ..Default::default()
        };
        let content = "Content";

        let text = prepare_embedding_text_default(&front_matter, content);

        assert!(text.contains("Tags: tag"));
        assert!(text.contains("Test"));
        assert!(text.contains("Content"));
    }
}
