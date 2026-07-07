use std::collections::HashMap;

use color_eyre::Result;
use serde::{Deserialize, Serialize};

/// Front matter metadata extracted from a document.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FrontMatter {
    /// Document title
    #[serde(default)]
    pub title: Option<String>,

    /// Document description
    #[serde(default)]
    pub description: Option<String>,

    /// Publication or creation date
    #[serde(default)]
    pub date: Option<String>,

    /// Document status (e.g., draft, published, archived)
    #[serde(default)]
    pub status: Option<String>,

    /// Author name or identifier
    #[serde(default)]
    pub author: Option<String>,

    /// List of tags/categories
    #[serde(default)]
    pub tags: Vec<String>,

    /// Custom fields not covered by standard fields
    #[serde(flatten)]
    pub custom: HashMap<String, serde_json::Value>,
}

/// A parsed document with front matter and content separated.
#[derive(Debug, Clone)]
pub struct ParsedDocument {
    /// Extracted front matter metadata
    pub front_matter: FrontMatter,

    /// The document content without front matter
    pub content: String,

    /// The format of the front matter (yaml, toml, or none)
    pub format: FrontMatterFormat,
}

/// The format used for front matter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrontMatterFormat {
    /// YAML front matter delimited by `---`
    Yaml,
    /// TOML front matter delimited by `+++`
    Toml,
    /// No front matter detected
    None,
}

/// Parse a document and extract front matter metadata.
///
/// Supports both YAML (`---`) and TOML (`+++`) front matter delimiters.
///
/// # Arguments
/// * `content` - The full document content including front matter
///
/// # Returns
/// A `ParsedDocument` containing the front matter and remaining content.
///
/// # Examples
/// ```
/// use trellis::documentation::parse_document;
///
/// let doc = r#"---
/// title: My Document
/// tags:
///   - rust
///   - tutorial
/// ---
/// # Hello World
/// This is the content.
/// "#;
///
/// let parsed = parse_document(doc).unwrap();
/// assert_eq!(parsed.front_matter.title, Some("My Document".to_string()));
/// assert_eq!(parsed.front_matter.tags, vec!["rust", "tutorial"]);
/// ```
pub fn parse_document(content: &str) -> Result<ParsedDocument> {
    let trimmed = content.trim_start();

    // Check for YAML front matter (---)
    if trimmed.starts_with("---") {
        return parse_yaml_front_matter(content);
    }

    // Check for TOML front matter (+++)
    if trimmed.starts_with("+++") {
        return parse_toml_front_matter(content);
    }

    // No front matter detected
    Ok(ParsedDocument {
        front_matter: FrontMatter::default(),
        content: content.to_string(),
        format: FrontMatterFormat::None,
    })
}

/// Parse YAML front matter from content.
fn parse_yaml_front_matter(content: &str) -> Result<ParsedDocument> {
    let trimmed = content.trim_start();

    // Find the opening delimiter
    let after_open = match trimmed.strip_prefix("---") {
        Some(rest) => rest,
        None => {
            return Ok(ParsedDocument {
                front_matter: FrontMatter::default(),
                content: content.to_string(),
                format: FrontMatterFormat::None,
            });
        }
    };

    // Skip the newline after opening delimiter
    let after_open = after_open.strip_prefix('\n').unwrap_or(after_open);
    let after_open = after_open.strip_prefix("\r\n").unwrap_or(after_open);

    // Find the closing delimiter
    let (yaml_content, remaining) = match find_closing_delimiter(after_open, "---") {
        Some((yaml, rest)) => (yaml, rest),
        None => {
            // No closing delimiter - treat as no front matter
            return Ok(ParsedDocument {
                front_matter: FrontMatter::default(),
                content: content.to_string(),
                format: FrontMatterFormat::None,
            });
        }
    };

    // Parse YAML
    let front_matter: FrontMatter = if yaml_content.trim().is_empty() {
        FrontMatter::default()
    } else {
        serde_yaml::from_str(yaml_content)
            .map_err(|e| color_eyre::eyre::eyre!("Failed to parse YAML front matter: {}", e))?
    };

    Ok(ParsedDocument {
        front_matter,
        content: remaining.to_string(),
        format: FrontMatterFormat::Yaml,
    })
}

/// Parse TOML front matter from content.
fn parse_toml_front_matter(content: &str) -> Result<ParsedDocument> {
    let trimmed = content.trim_start();

    // Find the opening delimiter
    let after_open = match trimmed.strip_prefix("+++") {
        Some(rest) => rest,
        None => {
            return Ok(ParsedDocument {
                front_matter: FrontMatter::default(),
                content: content.to_string(),
                format: FrontMatterFormat::None,
            });
        }
    };

    // Skip the newline after opening delimiter
    let after_open = after_open.strip_prefix('\n').unwrap_or(after_open);
    let after_open = after_open.strip_prefix("\r\n").unwrap_or(after_open);

    // Find the closing delimiter
    let (toml_content, remaining) = match find_closing_delimiter(after_open, "+++") {
        Some((toml, rest)) => (toml, rest),
        None => {
            // No closing delimiter - treat as no front matter
            return Ok(ParsedDocument {
                front_matter: FrontMatter::default(),
                content: content.to_string(),
                format: FrontMatterFormat::None,
            });
        }
    };

    // Parse TOML
    let front_matter: FrontMatter = if toml_content.trim().is_empty() {
        FrontMatter::default()
    } else {
        toml::from_str(toml_content)
            .map_err(|e| color_eyre::eyre::eyre!("Failed to parse TOML front matter: {}", e))?
    };

    Ok(ParsedDocument {
        front_matter,
        content: remaining.to_string(),
        format: FrontMatterFormat::Toml,
    })
}

/// Find the closing delimiter and return (front_matter_content, remaining_content).
fn find_closing_delimiter<'a>(content: &'a str, delimiter: &str) -> Option<(&'a str, &'a str)> {
    // Look for the delimiter at the start of a line
    for (idx, line) in content.lines().enumerate() {
        if line.trim() == delimiter {
            // Calculate byte offset
            let mut byte_offset = 0;
            for (i, l) in content.lines().enumerate() {
                if i == idx {
                    break;
                }
                byte_offset += l.len() + 1; // +1 for newline
            }

            let front_matter = &content[..byte_offset];
            let after_delimiter = &content[byte_offset + line.len()..];
            // Skip the newline after closing delimiter
            let remaining = after_delimiter
                .strip_prefix('\n')
                .or_else(|| after_delimiter.strip_prefix("\r\n"))
                .unwrap_or(after_delimiter);

            return Some((front_matter.trim_end(), remaining));
        }
    }
    None
}

/// Extract a title from markdown content by finding the first H1 header.
///
/// Looks for a line starting with `# ` (ATX-style H1 header) and returns
/// the text after the `# ` prefix, trimmed of leading/trailing whitespace.
///
/// # Arguments
/// * `content` - The markdown content to search
///
/// # Returns
/// `Some(title)` if an H1 header is found, `None` otherwise.
///
/// # Examples
/// ```
/// use trellis::documentation::extract_title_from_content;
///
/// let content = "Some intro text\n\n# My Title\n\nBody content";
/// assert_eq!(extract_title_from_content(content), Some("My Title".to_string()));
///
/// let no_title = "No headers here, just text.";
/// assert_eq!(extract_title_from_content(no_title), None);
/// ```
pub fn extract_title_from_content(content: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(title) = trimmed.strip_prefix("# ") {
            let title = title.trim();
            if !title.is_empty() {
                return Some(title.to_string());
            }
        }
    }
    None
}

/// Extract a title from a file path by using the file stem (name without extension).
///
/// Converts kebab-case and snake_case to title case with spaces.
///
/// # Arguments
/// * `path` - The file path to extract the title from
///
/// # Returns
/// A human-readable title derived from the filename.
///
/// # Examples
/// ```
/// use std::path::Path;
/// use trellis::documentation::extract_title_from_path;
///
/// assert_eq!(extract_title_from_path(Path::new("/docs/my-document.md")), "my document");
/// assert_eq!(extract_title_from_path(Path::new("/docs/hello_world.md")), "hello world");
/// ```
pub fn extract_title_from_path(path: &std::path::Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .replace(['-', '_'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_yaml_front_matter() {
        let content = r#"---
title: Test Document
description: A test document
tags:
  - rust
  - testing
---
# Content

This is the body."#;

        let parsed = parse_document(content).unwrap();
        assert_eq!(parsed.format, FrontMatterFormat::Yaml);
        assert_eq!(parsed.front_matter.title, Some("Test Document".to_string()));
        assert_eq!(
            parsed.front_matter.description,
            Some("A test document".to_string())
        );
        assert_eq!(parsed.front_matter.tags, vec!["rust", "testing"]);
        assert!(parsed.content.starts_with("# Content"));
    }

    #[test]
    fn test_parse_toml_front_matter() {
        let content = r#"+++
title = "Test Document"
description = "A test document"
tags = ["rust", "testing"]
+++
# Content

This is the body."#;

        let parsed = parse_document(content).unwrap();
        assert_eq!(parsed.format, FrontMatterFormat::Toml);
        assert_eq!(parsed.front_matter.title, Some("Test Document".to_string()));
        assert_eq!(
            parsed.front_matter.description,
            Some("A test document".to_string())
        );
        assert_eq!(parsed.front_matter.tags, vec!["rust", "testing"]);
        assert!(parsed.content.starts_with("# Content"));
    }

    #[test]
    fn test_parse_no_front_matter() {
        let content = r#"# Just Content

This document has no front matter."#;

        let parsed = parse_document(content).unwrap();
        assert_eq!(parsed.format, FrontMatterFormat::None);
        assert!(parsed.front_matter.title.is_none());
        assert!(parsed.front_matter.tags.is_empty());
        assert_eq!(parsed.content, content);
    }

    #[test]
    fn test_parse_empty_yaml_front_matter() {
        let content = r#"---
---
# Content"#;

        let parsed = parse_document(content).unwrap();
        assert_eq!(parsed.format, FrontMatterFormat::Yaml);
        assert!(parsed.front_matter.title.is_none());
        assert!(parsed.content.starts_with("# Content"));
    }

    #[test]
    fn test_parse_empty_toml_front_matter() {
        let content = r#"+++
+++
# Content"#;

        let parsed = parse_document(content).unwrap();
        assert_eq!(parsed.format, FrontMatterFormat::Toml);
        assert!(parsed.front_matter.title.is_none());
        assert!(parsed.content.starts_with("# Content"));
    }

    #[test]
    fn test_parse_custom_fields_yaml() {
        let content = r#"---
title: Test
custom_field: custom value
another_field: 123
---
Content"#;

        let parsed = parse_document(content).unwrap();
        assert_eq!(parsed.front_matter.title, Some("Test".to_string()));
        assert_eq!(
            parsed.front_matter.custom.get("custom_field"),
            Some(&serde_json::Value::String("custom value".to_string()))
        );
        assert_eq!(
            parsed.front_matter.custom.get("another_field"),
            Some(&serde_json::Value::Number(123.into()))
        );
    }

    #[test]
    fn test_parse_custom_fields_toml() {
        let content = r#"+++
title = "Test"
custom_field = "custom value"
another_field = 123
+++
Content"#;

        let parsed = parse_document(content).unwrap();
        assert_eq!(parsed.front_matter.title, Some("Test".to_string()));
        assert_eq!(
            parsed.front_matter.custom.get("custom_field"),
            Some(&serde_json::Value::String("custom value".to_string()))
        );
        assert_eq!(
            parsed.front_matter.custom.get("another_field"),
            Some(&serde_json::Value::Number(123.into()))
        );
    }

    #[test]
    fn test_parse_all_standard_fields_yaml() {
        let content = r#"---
title: Full Document
description: All fields present
date: "2024-01-15"
status: published
author: Test Author
tags:
  - one
  - two
---
Content"#;

        let parsed = parse_document(content).unwrap();
        assert_eq!(parsed.front_matter.title, Some("Full Document".to_string()));
        assert_eq!(
            parsed.front_matter.description,
            Some("All fields present".to_string())
        );
        assert_eq!(parsed.front_matter.date, Some("2024-01-15".to_string()));
        assert_eq!(parsed.front_matter.status, Some("published".to_string()));
        assert_eq!(parsed.front_matter.author, Some("Test Author".to_string()));
        assert_eq!(parsed.front_matter.tags, vec!["one", "two"]);
    }

    #[test]
    fn test_parse_unclosed_yaml_delimiter() {
        let content = r#"---
title: Test
# This has no closing delimiter

Content continues"#;

        let parsed = parse_document(content).unwrap();
        // Should treat as no front matter since delimiter is not closed
        assert_eq!(parsed.format, FrontMatterFormat::None);
        assert_eq!(parsed.content, content);
    }

    #[test]
    fn test_parse_unclosed_toml_delimiter() {
        let content = r#"+++
title = "Test"
# This has no closing delimiter

Content continues"#;

        let parsed = parse_document(content).unwrap();
        // Should treat as no front matter since delimiter is not closed
        assert_eq!(parsed.format, FrontMatterFormat::None);
        assert_eq!(parsed.content, content);
    }

    #[test]
    fn test_parse_whitespace_before_front_matter() {
        let content = r#"
---
title: Test
---
Content"#;

        let parsed = parse_document(content).unwrap();
        assert_eq!(parsed.format, FrontMatterFormat::Yaml);
        assert_eq!(parsed.front_matter.title, Some("Test".to_string()));
    }

    #[test]
    fn test_invalid_yaml_returns_error() {
        let content = r#"---
title: [invalid yaml
  - unclosed
---
Content"#;

        let result = parse_document(content);
        assert!(result.is_err());
    }

    #[test]
    fn test_invalid_toml_returns_error() {
        let content = r#"+++
title = [invalid toml
+++
Content"#;

        let result = parse_document(content);
        assert!(result.is_err());
    }

    #[test]
    fn test_extract_title_from_content_h1() {
        let content = "Some intro text\n\n# My Title\n\nBody content";
        assert_eq!(
            extract_title_from_content(content),
            Some("My Title".to_string())
        );
    }

    #[test]
    fn test_extract_title_from_content_first_h1() {
        let content = "# First Title\n\n# Second Title";
        assert_eq!(
            extract_title_from_content(content),
            Some("First Title".to_string())
        );
    }

    #[test]
    fn test_extract_title_from_content_no_h1() {
        let content = "No headers here\n\n## H2 Header\n\nJust text.";
        assert_eq!(extract_title_from_content(content), None);
    }

    #[test]
    fn test_extract_title_from_content_empty_h1() {
        let content = "#    \n\nContent";
        assert_eq!(extract_title_from_content(content), None);
    }

    #[test]
    fn test_extract_title_from_content_indented_h1() {
        let content = "   # Indented Title\n\nContent";
        assert_eq!(
            extract_title_from_content(content),
            Some("Indented Title".to_string())
        );
    }

    #[test]
    fn test_extract_title_from_path_kebab_case() {
        use std::path::Path;
        assert_eq!(
            extract_title_from_path(Path::new("/docs/my-document.md")),
            "my document"
        );
    }

    #[test]
    fn test_extract_title_from_path_snake_case() {
        use std::path::Path;
        assert_eq!(
            extract_title_from_path(Path::new("/docs/hello_world.md")),
            "hello world"
        );
    }

    #[test]
    fn test_extract_title_from_path_mixed() {
        use std::path::Path;
        assert_eq!(
            extract_title_from_path(Path::new("/docs/my_cool-doc.md")),
            "my cool doc"
        );
    }

    #[test]
    fn test_extract_title_from_path_no_special_chars() {
        use std::path::Path;
        assert_eq!(
            extract_title_from_path(Path::new("/docs/README.md")),
            "README"
        );
    }
}
