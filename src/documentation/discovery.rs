use std::collections::HashSet;
use std::path::{Path, PathBuf};

use color_eyre::Result;
use glob::glob;

/// Result of document discovery containing found files and any errors encountered.
#[derive(Debug, Clone)]
pub struct DiscoveryResult {
    /// Successfully discovered document paths (absolute)
    pub files: Vec<PathBuf>,

    /// Patterns that failed to match or had errors
    pub errors: Vec<DiscoveryError>,
}

/// An error encountered during document discovery.
#[derive(Debug, Clone)]
pub struct DiscoveryError {
    /// The pattern that caused the error
    pub pattern: String,

    /// Description of what went wrong
    pub message: String,
}

/// Discover documents matching the given glob patterns.
///
/// # Arguments
/// * `base_path` - The base directory to resolve relative patterns from
/// * `patterns` - Glob patterns to match (e.g., `["**/*.md", "docs/*.txt"]`)
///
/// # Returns
/// A `DiscoveryResult` containing all matched files and any errors.
///
/// # Examples
/// ```no_run
/// use std::path::Path;
/// use trellis::documentation::discover_documents;
///
/// let result = discover_documents(Path::new("."), &["docs/**/*.md"]).unwrap();
/// for file in result.files {
///     println!("Found: {}", file.display());
/// }
/// ```
pub fn discover_documents(
    base_path: &Path,
    patterns: &[impl AsRef<str>],
) -> Result<DiscoveryResult> {
    let mut files = HashSet::new();
    let mut errors = Vec::new();

    let base_path = if base_path.is_absolute() {
        base_path.to_path_buf()
    } else {
        std::env::current_dir()?.join(base_path)
    };

    for pattern in patterns {
        let pattern_str = pattern.as_ref();

        // Resolve pattern relative to base path
        let full_pattern = if Path::new(pattern_str).is_absolute() {
            pattern_str.to_string()
        } else {
            base_path.join(pattern_str).to_string_lossy().to_string()
        };

        match glob(&full_pattern) {
            Ok(paths) => {
                for entry in paths {
                    match entry {
                        Ok(path) => {
                            // Only include files, not directories
                            if path.is_file() {
                                // Convert to absolute path
                                let abs_path = if path.is_absolute() {
                                    path
                                } else {
                                    std::env::current_dir()?.join(&path)
                                };
                                files.insert(abs_path);
                            }
                        }
                        Err(e) => {
                            errors.push(DiscoveryError {
                                pattern: pattern_str.to_string(),
                                message: format!("Error reading path: {}", e),
                            });
                        }
                    }
                }
            }
            Err(e) => {
                errors.push(DiscoveryError {
                    pattern: pattern_str.to_string(),
                    message: format!("Invalid glob pattern: {}", e),
                });
            }
        }
    }

    // Convert to sorted Vec for deterministic output
    let mut files: Vec<PathBuf> = files.into_iter().collect();
    files.sort();

    Ok(DiscoveryResult { files, errors })
}

/// Discover documents from multiple source directories with patterns.
///
/// # Arguments
/// * `sources` - List of (base_path, patterns) tuples
///
/// # Returns
/// A `DiscoveryResult` containing all matched files from all sources.
pub fn discover_from_sources(
    sources: &[(impl AsRef<Path>, &[impl AsRef<str>])],
) -> Result<DiscoveryResult> {
    let mut all_files = HashSet::new();
    let mut all_errors = Vec::new();

    for (base_path, patterns) in sources {
        let result = discover_documents(base_path.as_ref(), patterns)?;
        all_files.extend(result.files);
        all_errors.extend(result.errors);
    }

    let mut files: Vec<PathBuf> = all_files.into_iter().collect();
    files.sort();

    Ok(DiscoveryResult {
        files,
        errors: all_errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};
    use tempfile::TempDir;

    fn create_test_files(dir: &Path) -> Result<()> {
        // Create directory structure:
        // dir/
        //   doc1.md
        //   doc2.md
        //   readme.txt
        //   subdir/
        //     nested.md
        //     other.txt
        //   deep/
        //     level1/
        //       level2/
        //         deep.md

        File::create(dir.join("doc1.md"))?;
        File::create(dir.join("doc2.md"))?;
        File::create(dir.join("readme.txt"))?;

        fs::create_dir_all(dir.join("subdir"))?;
        File::create(dir.join("subdir/nested.md"))?;
        File::create(dir.join("subdir/other.txt"))?;

        fs::create_dir_all(dir.join("deep/level1/level2"))?;
        File::create(dir.join("deep/level1/level2/deep.md"))?;

        Ok(())
    }

    #[test]
    fn test_discover_single_pattern() {
        let temp_dir = TempDir::new().unwrap();
        create_test_files(temp_dir.path()).unwrap();

        let result = discover_documents(temp_dir.path(), &["*.md"]).unwrap();

        assert_eq!(result.files.len(), 2);
        assert!(result.errors.is_empty());

        let names: Vec<_> = result
            .files
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap())
            .collect();
        assert!(names.contains(&"doc1.md"));
        assert!(names.contains(&"doc2.md"));
    }

    #[test]
    fn test_discover_recursive_pattern() {
        let temp_dir = TempDir::new().unwrap();
        create_test_files(temp_dir.path()).unwrap();

        let result = discover_documents(temp_dir.path(), &["**/*.md"]).unwrap();

        assert_eq!(result.files.len(), 4);
        assert!(result.errors.is_empty());

        let names: Vec<_> = result
            .files
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap())
            .collect();
        assert!(names.contains(&"doc1.md"));
        assert!(names.contains(&"doc2.md"));
        assert!(names.contains(&"nested.md"));
        assert!(names.contains(&"deep.md"));
    }

    #[test]
    fn test_discover_multiple_patterns() {
        let temp_dir = TempDir::new().unwrap();
        create_test_files(temp_dir.path()).unwrap();

        let result = discover_documents(temp_dir.path(), &["*.md", "*.txt"]).unwrap();

        assert_eq!(result.files.len(), 3);
        assert!(result.errors.is_empty());

        let names: Vec<_> = result
            .files
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap())
            .collect();
        assert!(names.contains(&"doc1.md"));
        assert!(names.contains(&"doc2.md"));
        assert!(names.contains(&"readme.txt"));
    }

    #[test]
    fn test_discover_subdirectory_pattern() {
        let temp_dir = TempDir::new().unwrap();
        create_test_files(temp_dir.path()).unwrap();

        let result = discover_documents(temp_dir.path(), &["subdir/*.md"]).unwrap();

        assert_eq!(result.files.len(), 1);
        assert!(result.errors.is_empty());

        let name = result.files[0].file_name().unwrap().to_str().unwrap();
        assert_eq!(name, "nested.md");
    }

    #[test]
    fn test_discover_no_matches() {
        let temp_dir = TempDir::new().unwrap();
        create_test_files(temp_dir.path()).unwrap();

        let result = discover_documents(temp_dir.path(), &["*.rs"]).unwrap();

        assert!(result.files.is_empty());
        assert!(result.errors.is_empty());
    }

    #[test]
    fn test_discover_deduplicates() {
        let temp_dir = TempDir::new().unwrap();
        create_test_files(temp_dir.path()).unwrap();

        // Both patterns will match doc1.md and doc2.md
        let result = discover_documents(temp_dir.path(), &["*.md", "doc*.md"]).unwrap();

        // Should only have 2 files, not 4
        assert_eq!(result.files.len(), 2);
    }

    #[test]
    fn test_discover_returns_absolute_paths() {
        let temp_dir = TempDir::new().unwrap();
        create_test_files(temp_dir.path()).unwrap();

        let result = discover_documents(temp_dir.path(), &["*.md"]).unwrap();

        for path in &result.files {
            assert!(path.is_absolute(), "Path should be absolute: {:?}", path);
        }
    }

    #[test]
    fn test_discover_invalid_pattern() {
        let temp_dir = TempDir::new().unwrap();

        let result = discover_documents(temp_dir.path(), &["[invalid"]).unwrap();

        assert!(result.files.is_empty());
        assert_eq!(result.errors.len(), 1);
        assert!(result.errors[0].message.contains("Invalid glob pattern"));
    }

    #[test]
    fn test_discover_from_multiple_sources() {
        let temp_dir1 = TempDir::new().unwrap();
        let temp_dir2 = TempDir::new().unwrap();

        File::create(temp_dir1.path().join("file1.md")).unwrap();
        File::create(temp_dir2.path().join("file2.md")).unwrap();

        let sources: Vec<(&Path, &[&str])> =
            vec![(temp_dir1.path(), &["*.md"]), (temp_dir2.path(), &["*.md"])];

        let result = discover_from_sources(&sources).unwrap();

        assert_eq!(result.files.len(), 2);

        let names: Vec<_> = result
            .files
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap())
            .collect();
        assert!(names.contains(&"file1.md"));
        assert!(names.contains(&"file2.md"));
    }

    #[test]
    fn test_discover_excludes_directories() {
        let temp_dir = TempDir::new().unwrap();
        create_test_files(temp_dir.path()).unwrap();

        // Pattern that could match both files and directories
        let result = discover_documents(temp_dir.path(), &["*"]).unwrap();

        // Should only contain files, not directories
        for path in &result.files {
            assert!(path.is_file(), "Should only contain files: {:?}", path);
        }
    }

    #[test]
    fn test_discover_deep_nesting() {
        let temp_dir = TempDir::new().unwrap();
        create_test_files(temp_dir.path()).unwrap();

        let result = discover_documents(temp_dir.path(), &["deep/**/*.md"]).unwrap();

        assert_eq!(result.files.len(), 1);
        let name = result.files[0].file_name().unwrap().to_str().unwrap();
        assert_eq!(name, "deep.md");
    }
}
