use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use color_eyre::Result;
use indicatif::{ProgressBar, ProgressStyle};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::documentation::{
    EmbeddingTextConfig, discover_documents, extract_title_from_content, extract_title_from_path,
    parse_document, prepare_embedding_text,
};
use crate::embeddings::EmbeddingProvider;
use crate::vectordb::{Distance, Point, VectorDB};

/// Statistics from document indexing operation.
#[derive(Debug, Clone, Default)]
pub struct IndexStats {
    /// Number of documents successfully indexed (new)
    pub indexed: usize,

    /// Number of documents updated (content changed)
    pub updated: usize,

    /// Number of documents skipped (unchanged)
    pub skipped: usize,

    /// Number of documents deleted (no longer on disk)
    pub deleted: usize,

    /// Number of documents that failed to process
    pub failed: usize,

    /// Total documents discovered
    pub total_discovered: usize,

    /// List of errors encountered
    pub errors: Vec<IndexError>,
}

/// An error encountered during document indexing.
#[derive(Debug, Clone)]
pub struct IndexError {
    /// Path to the document that failed
    pub path: PathBuf,

    /// Description of what went wrong
    pub message: String,
}

/// Status of a processed document.
#[derive(Debug, Clone, PartialEq)]
enum ProcessStatus {
    /// Document was newly indexed
    New,
    /// Document content changed and was updated
    Updated,
    /// Document unchanged, skipped
    Skipped,
}

/// Result from processing a single document.
#[derive(Debug)]
struct ProcessResult {
    /// The document ID (content hash)
    doc_id: String,
    /// Processing status
    status: ProcessStatus,
}

/// Configuration for the document indexing pipeline.
#[derive(Debug, Clone)]
pub struct PipelineConfig {
    /// Base path for resolving relative glob patterns
    pub base_path: PathBuf,

    /// Glob patterns to match documentation files
    pub patterns: Vec<String>,

    /// Collection name in the vector database
    pub collection_name: String,

    /// Configuration for embedding text preparation
    pub embedding_config: EmbeddingTextConfig,

    /// Whether to show progress bar
    pub show_progress: bool,
}

/// Document indexing pipeline that processes files end-to-end.
pub struct DocumentPipeline<'a, DB: VectorDB + ?Sized, E: EmbeddingProvider> {
    db: &'a mut DB,
    embedder: &'a E,
    config: PipelineConfig,
}

impl<'a, DB: VectorDB + ?Sized, E: EmbeddingProvider> DocumentPipeline<'a, DB, E> {
    /// Create a new document indexing pipeline.
    pub fn new(db: &'a mut DB, embedder: &'a E, config: PipelineConfig) -> Self {
        Self {
            db,
            embedder,
            config,
        }
    }

    /// Run the indexing pipeline and return statistics.
    pub fn run(&mut self) -> Result<IndexStats> {
        let mut stats = IndexStats::default();

        // Step 1: Discover documents
        let patterns: Vec<&str> = self.config.patterns.iter().map(|s| s.as_str()).collect();
        let discovery_result = discover_documents(&self.config.base_path, &patterns)?;

        stats.total_discovered = discovery_result.files.len();

        // Add discovery errors to stats
        for err in discovery_result.errors {
            stats.errors.push(IndexError {
                path: PathBuf::from(&err.pattern),
                message: err.message,
            });
        }

        // Step 2: Ensure collection exists
        let dimension = self.embedder.dimension();
        if !self.db.collection_exists(&self.config.collection_name)? {
            self.db
                .create_collection(&self.config.collection_name, dimension, Distance::Cosine)?;
        }

        // Step 3: Get existing document IDs for cleanup later
        let existing_ids: HashSet<String> = self
            .db
            .list_point_ids(&self.config.collection_name)?
            .into_iter()
            .collect();
        let mut processed_ids: HashSet<String> = HashSet::new();

        // Step 4: Process each document
        let progress = if self.config.show_progress {
            let pb = ProgressBar::new(discovery_result.files.len() as u64);
            pb.set_style(
                ProgressStyle::default_bar()
                    .template("[{elapsed_precise}] {bar:40.cyan/blue} {pos}/{len} {msg}")
                    .unwrap()
                    .progress_chars("=>-"),
            );
            Some(pb)
        } else {
            None
        };

        for file_path in &discovery_result.files {
            if let Some(pb) = &progress {
                pb.set_message(format!(
                    "{}",
                    file_path.file_name().unwrap_or_default().to_string_lossy()
                ));
            }

            match self.process_document(file_path) {
                Ok(result) => {
                    processed_ids.insert(result.doc_id);
                    match result.status {
                        ProcessStatus::New => stats.indexed += 1,
                        ProcessStatus::Updated => stats.updated += 1,
                        ProcessStatus::Skipped => stats.skipped += 1,
                    }
                }
                Err(e) => {
                    stats.failed += 1;
                    stats.errors.push(IndexError {
                        path: file_path.clone(),
                        message: e.to_string(),
                    });
                }
            }

            if let Some(pb) = &progress {
                pb.inc(1);
            }
        }

        if let Some(pb) = &progress {
            pb.finish_and_clear();
        }

        // Step 5: Delete documents that no longer exist on disk
        let orphaned_ids: Vec<String> = existing_ids.difference(&processed_ids).cloned().collect();

        for id in &orphaned_ids {
            if let Err(e) = self.db.delete_point(&self.config.collection_name, id) {
                stats.errors.push(IndexError {
                    path: PathBuf::from(id),
                    message: format!("Failed to delete orphaned document: {}", e),
                });
            } else {
                stats.deleted += 1;
            }
        }

        Ok(stats)
    }

    /// Process a single document and store it in the vector database.
    /// Returns the document ID and processing status.
    fn process_document(&mut self, path: &Path) -> Result<ProcessResult> {
        // Read file content
        let content = fs::read_to_string(path)?;

        // Parse front matter
        let parsed = parse_document(&content)?;

        // Prepare embedding text
        let embedding_text = prepare_embedding_text(
            &parsed.front_matter,
            &parsed.content,
            &self.config.embedding_config,
        );

        // Skip empty documents
        if embedding_text.is_empty() {
            return Err(color_eyre::eyre::eyre!(
                "Document is empty after processing"
            ));
        }

        // Generate content hash for change detection
        let content_hash = Self::hash_content(&content);

        // Generate document ID from path and content hash
        let doc_id = Self::generate_doc_id(path, &content_hash);

        // Check if there's an existing document for this path
        let path_str = path.to_string_lossy().to_string();
        let existing_doc = self.find_doc_by_path(&path_str)?;

        let status = match existing_doc {
            Some((existing_id, existing_hash)) => {
                if existing_hash == content_hash {
                    // Content unchanged, skip
                    return Ok(ProcessResult {
                        doc_id: existing_id,
                        status: ProcessStatus::Skipped,
                    });
                }
                // Content changed - delete old document
                self.db
                    .delete_point(&self.config.collection_name, &existing_id)?;
                ProcessStatus::Updated
            }
            None => ProcessStatus::New,
        };

        // Generate embedding
        let embedding = self.embedder.embed(&embedding_text)?;

        // Get file metadata
        let modified_time = fs::metadata(path)?
            .modified()
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64);

        // Extract title with fallback chain:
        // 1. Front matter title
        // 2. First H1 header from content
        // 3. File name (without extension)
        let title = parsed
            .front_matter
            .title
            .clone()
            .or_else(|| extract_title_from_content(&parsed.content))
            .unwrap_or_else(|| extract_title_from_path(path));

        // Create payload with metadata (including explicit document_id)
        let payload = json!({
            "document_id": doc_id,
            "path": path_str,
            "content_hash": content_hash,
            "title": title,
            "description": parsed.front_matter.description,
            "tags": parsed.front_matter.tags,
            "date": parsed.front_matter.date,
            "status": parsed.front_matter.status,
            "author": parsed.front_matter.author,
            "content": parsed.content,
            "modified_at": modified_time,
            "format": format!("{:?}", parsed.format),
        });

        // Create and store point
        let point = Point::with_payload(&doc_id, embedding, payload);
        self.db.upsert_point(&self.config.collection_name, point)?;

        Ok(ProcessResult { doc_id, status })
    }

    /// Generate a SHA256 hash of content (first 16 hex characters).
    fn hash_content(content: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(content.as_bytes());
        let result = hasher.finalize();
        format!("{:x}", result)[..16].to_string()
    }

    /// Generate document ID from path and content hash.
    /// Format: <path_slug>_<content_hash_prefix>
    fn generate_doc_id(path: &Path, content_hash: &str) -> String {
        let path_slug = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
            .take(32)
            .collect::<String>()
            .to_lowercase();

        format!("{}_{}", path_slug, &content_hash[..8])
    }

    /// Find a document by its path, returning (id, content_hash) if found.
    fn find_doc_by_path(&self, path: &str) -> Result<Option<(String, String)>> {
        let ids = self.db.list_point_ids(&self.config.collection_name)?;
        for id in ids {
            if let Some(point) = self.db.get_point(&self.config.collection_name, &id)?
                && let Some(payload) = &point.payload
                && payload.get("path").and_then(|v| v.as_str()) == Some(path)
            {
                let hash = payload
                    .get("content_hash")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                return Ok(Some((id, hash)));
            }
        }
        Ok(None)
    }
}

/// Index documents using a simple function interface.
pub fn index_documents<DB: VectorDB + ?Sized, E: EmbeddingProvider>(
    db: &mut DB,
    embedder: &E,
    base_path: &Path,
    patterns: &[String],
    collection_name: &str,
    show_progress: bool,
) -> Result<IndexStats> {
    let config = PipelineConfig {
        base_path: base_path.to_path_buf(),
        patterns: patterns.to_vec(),
        collection_name: collection_name.to_string(),
        embedding_config: EmbeddingTextConfig::default(),
        show_progress,
    };

    let mut pipeline = DocumentPipeline::new(db, embedder, config);
    pipeline.run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;
    use tempfile::TempDir;

    // Mock embedder for testing
    struct MockEmbedder {
        dimension: usize,
    }

    impl EmbeddingProvider for MockEmbedder {
        fn new(_config: crate::embeddings::ProviderConfig) -> Result<Self> {
            Ok(Self { dimension: 384 })
        }

        fn dimension(&self) -> usize {
            self.dimension
        }

        fn embed(&self, _text: &str) -> Result<Vec<f32>> {
            Ok(vec![0.1; self.dimension])
        }

        fn info(&self) -> crate::embeddings::ProviderInfo {
            crate::embeddings::ProviderInfo {
                name: "mock".to_string(),
                model: "mock-model".to_string(),
                dimension: self.dimension,
                provider_type: crate::embeddings::ProviderType::Local,
                max_batch_size: None,
            }
        }

        fn health_check(&self) -> Result<bool> {
            Ok(true)
        }
    }

    fn create_test_doc(dir: &Path, name: &str, content: &str) -> Result<PathBuf> {
        let path = dir.join(name);
        let mut file = File::create(&path)?;
        file.write_all(content.as_bytes())?;
        Ok(path)
    }

    #[test]
    fn test_pipeline_indexes_documents() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");

        // Create test documents
        create_test_doc(
            temp_dir.path(),
            "doc1.md",
            r#"---
title: Test Document 1
tags:
  - rust
  - testing
---
# Content 1

This is test content."#,
        )
        .unwrap();

        create_test_doc(
            temp_dir.path(),
            "doc2.md",
            r#"---
title: Test Document 2
---
# Content 2

More test content."#,
        )
        .unwrap();

        // Initialize database and embedder
        let mut db = crate::vectordb::SqliteBackend::new(db_path.to_str().unwrap()).unwrap();
        let embedder = MockEmbedder { dimension: 384 };

        // Run pipeline
        let stats = index_documents(
            &mut db,
            &embedder,
            temp_dir.path(),
            &["*.md".to_string()],
            "test_docs",
            false,
        )
        .unwrap();

        assert_eq!(stats.total_discovered, 2);
        assert_eq!(stats.indexed, 2);
        assert_eq!(stats.updated, 0);
        assert_eq!(stats.failed, 0);
        assert!(stats.errors.is_empty());

        // Verify documents are in database
        assert_eq!(db.count_points("test_docs").unwrap(), 2);
    }

    #[test]
    fn test_pipeline_skips_unchanged() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");

        create_test_doc(temp_dir.path(), "doc.md", "# Test\nContent").unwrap();

        let mut db = crate::vectordb::SqliteBackend::new(db_path.to_str().unwrap()).unwrap();
        let embedder = MockEmbedder { dimension: 384 };

        // First run
        let stats1 = index_documents(
            &mut db,
            &embedder,
            temp_dir.path(),
            &["*.md".to_string()],
            "test_docs",
            false,
        )
        .unwrap();

        assert_eq!(stats1.indexed, 1);
        assert_eq!(stats1.skipped, 0);

        // Second run (should skip - content unchanged)
        let stats2 = index_documents(
            &mut db,
            &embedder,
            temp_dir.path(),
            &["*.md".to_string()],
            "test_docs",
            false,
        )
        .unwrap();

        assert_eq!(stats2.indexed, 0);
        assert_eq!(stats2.skipped, 1);

        // Still only 1 document
        assert_eq!(db.count_points("test_docs").unwrap(), 1);
    }

    #[test]
    fn test_pipeline_updates_changed_content() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");

        let doc_path = create_test_doc(temp_dir.path(), "doc.md", "# Test\nContent v1").unwrap();

        let mut db = crate::vectordb::SqliteBackend::new(db_path.to_str().unwrap()).unwrap();
        let embedder = MockEmbedder { dimension: 384 };

        // First run
        let stats1 = index_documents(
            &mut db,
            &embedder,
            temp_dir.path(),
            &["*.md".to_string()],
            "test_docs",
            false,
        )
        .unwrap();

        assert_eq!(stats1.indexed, 1);
        assert_eq!(stats1.updated, 0);

        // Modify the document
        std::fs::write(&doc_path, "# Test\nContent v2 - modified").unwrap();

        // Second run (should update - content changed)
        let stats2 = index_documents(
            &mut db,
            &embedder,
            temp_dir.path(),
            &["*.md".to_string()],
            "test_docs",
            false,
        )
        .unwrap();

        assert_eq!(stats2.indexed, 0);
        assert_eq!(stats2.updated, 1);

        // Still only 1 document (old one deleted, new one added)
        assert_eq!(db.count_points("test_docs").unwrap(), 1);
    }

    #[test]
    fn test_pipeline_handles_no_documents() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");

        let mut db = crate::vectordb::SqliteBackend::new(db_path.to_str().unwrap()).unwrap();
        let embedder = MockEmbedder { dimension: 384 };

        let stats = index_documents(
            &mut db,
            &embedder,
            temp_dir.path(),
            &["*.md".to_string()],
            "test_docs",
            false,
        )
        .unwrap();

        assert_eq!(stats.total_discovered, 0);
        assert_eq!(stats.indexed, 0);
    }

    #[test]
    fn test_pipeline_handles_empty_document() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");

        create_test_doc(temp_dir.path(), "empty.md", "").unwrap();

        let mut db = crate::vectordb::SqliteBackend::new(db_path.to_str().unwrap()).unwrap();
        let embedder = MockEmbedder { dimension: 384 };

        let stats = index_documents(
            &mut db,
            &embedder,
            temp_dir.path(),
            &["*.md".to_string()],
            "test_docs",
            false,
        )
        .unwrap();

        assert_eq!(stats.total_discovered, 1);
        assert_eq!(stats.indexed, 0);
        assert_eq!(stats.failed, 1);
        assert!(!stats.errors.is_empty());
    }

    #[test]
    fn test_pipeline_stores_metadata() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");

        create_test_doc(
            temp_dir.path(),
            "doc.md",
            r#"---
title: Metadata Test
description: A document with metadata
tags:
  - meta
  - test
author: Test Author
---
Content here."#,
        )
        .unwrap();

        let mut db = crate::vectordb::SqliteBackend::new(db_path.to_str().unwrap()).unwrap();
        let embedder = MockEmbedder { dimension: 384 };

        index_documents(
            &mut db,
            &embedder,
            temp_dir.path(),
            &["*.md".to_string()],
            "test_docs",
            false,
        )
        .unwrap();

        // Get the stored point by listing IDs first
        let ids = db.list_point_ids("test_docs").unwrap();
        assert_eq!(ids.len(), 1);

        let point = db.get_point("test_docs", &ids[0]).unwrap().unwrap();
        let payload = point.payload.unwrap();

        assert_eq!(payload["title"], "Metadata Test");
        assert_eq!(payload["description"], "A document with metadata");
        assert_eq!(payload["author"], "Test Author");
        assert_eq!(payload["tags"], json!(["meta", "test"]));
        // Verify document_id is stored in payload
        assert!(payload["document_id"].as_str().unwrap().starts_with("doc_"));
        // Verify content_hash is stored
        assert!(payload["content_hash"].as_str().is_some());
    }

    #[test]
    fn test_pipeline_deletes_removed_documents() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");

        let doc_path = create_test_doc(temp_dir.path(), "doc.md", "# Test\nContent").unwrap();

        let mut db = crate::vectordb::SqliteBackend::new(db_path.to_str().unwrap()).unwrap();
        let embedder = MockEmbedder { dimension: 384 };

        // First run - index the document
        let stats1 = index_documents(
            &mut db,
            &embedder,
            temp_dir.path(),
            &["*.md".to_string()],
            "test_docs",
            false,
        )
        .unwrap();

        assert_eq!(stats1.indexed, 1);
        assert_eq!(db.count_points("test_docs").unwrap(), 1);

        // Delete the document from disk
        std::fs::remove_file(&doc_path).unwrap();

        // Second run - should delete from index
        let stats2 = index_documents(
            &mut db,
            &embedder,
            temp_dir.path(),
            &["*.md".to_string()],
            "test_docs",
            false,
        )
        .unwrap();

        assert_eq!(stats2.deleted, 1);
        assert_eq!(stats2.indexed, 0);
        assert_eq!(db.count_points("test_docs").unwrap(), 0);
    }

    #[test]
    fn test_generate_doc_id() {
        let id = DocumentPipeline::<crate::vectordb::SqliteBackend, MockEmbedder>::generate_doc_id(
            Path::new("/path/to/my-document.md"),
            "abc123def456ghij",
        );
        assert_eq!(id, "my-document_abc123de");
    }

    #[test]
    fn test_hash_content() {
        let hash1 = DocumentPipeline::<crate::vectordb::SqliteBackend, MockEmbedder>::hash_content(
            "hello world",
        );
        let hash2 = DocumentPipeline::<crate::vectordb::SqliteBackend, MockEmbedder>::hash_content(
            "hello world",
        );
        let hash3 = DocumentPipeline::<crate::vectordb::SqliteBackend, MockEmbedder>::hash_content(
            "hello world!",
        );

        // Same content should produce same hash
        assert_eq!(hash1, hash2);
        // Different content should produce different hash
        assert_ne!(hash1, hash3);
        // Hash should be 16 characters
        assert_eq!(hash1.len(), 16);
    }
}
