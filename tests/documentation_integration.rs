//! Integration tests for the documentation indexing feature.
//!
//! These tests verify end-to-end workflows including:
//! - Document discovery, parsing, and indexing
//! - Config change detection and re-indexing
//! - Backward compatibility with existing configs
//!
//! Tests using real embeddings are marked with `#[ignore]` and can be run with:
//! ```
//! cargo test --test documentation_integration -- --ignored
//! ```

use std::fs;
use std::path::PathBuf;

use color_eyre::Result;
use tempfile::TempDir;

use trellis::documentation::{discover_documents, index_documents};
use trellis::embeddings::{EmbeddingProvider, ProviderConfig, ProviderInfo, ProviderType};
use trellis::vectordb::{Distance, Query, SqliteBackend, VectorDB};

/// Mock embedder for fast tests without model downloads
struct MockEmbedder {
    dimension: usize,
}

impl MockEmbedder {
    fn new() -> Self {
        Self { dimension: 384 }
    }
}

impl EmbeddingProvider for MockEmbedder {
    fn new(_config: ProviderConfig) -> Result<Self> {
        Ok(Self { dimension: 384 })
    }

    fn dimension(&self) -> usize {
        self.dimension
    }

    fn embed(&self, text: &str) -> Result<Vec<f32>> {
        // Generate a deterministic but varied vector based on text content
        // This allows different documents to have different embeddings
        let hash = text
            .bytes()
            .fold(0u64, |acc, b| acc.wrapping_add(b as u64).wrapping_mul(31));
        let mut vec = vec![0.0f32; self.dimension];
        for (i, v) in vec.iter_mut().enumerate() {
            *v = ((hash.wrapping_add(i as u64) % 1000) as f32 / 1000.0) - 0.5;
        }
        Ok(vec)
    }

    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: "mock".to_string(),
            model: "mock-model".to_string(),
            dimension: self.dimension,
            provider_type: ProviderType::Local,
            max_batch_size: None,
        }
    }

    fn health_check(&self) -> Result<bool> {
        Ok(true)
    }
}

/// Helper to create a mock embedder for fast tests
fn create_mock_embedder() -> MockEmbedder {
    MockEmbedder::new()
}

/// Helper to create sample markdown files in a temp directory
fn create_sample_docs(dir: &TempDir) -> PathBuf {
    let docs_dir = dir.path().join("docs");
    fs::create_dir_all(&docs_dir).unwrap();

    // Create a simple markdown file
    fs::write(
        docs_dir.join("getting-started.md"),
        r#"---
title: Getting Started
description: A guide to getting started with the project
tags:
  - tutorial
  - beginner
---

# Getting Started

Welcome to the project! This guide will help you get up and running quickly.

## Installation

Run the following command to install:

```bash
cargo install myproject
```

## Configuration

Create a config file in your home directory.
"#,
    )
    .unwrap();

    // Create another markdown file
    fs::write(
        docs_dir.join("api-reference.md"),
        r#"---
title: API Reference
description: Complete API documentation
tags:
  - api
  - reference
---

# API Reference

This document contains the complete API reference.

## Endpoints

### GET /users

Returns a list of users.

### POST /users

Creates a new user.
"#,
    )
    .unwrap();

    // Create a nested file
    let advanced_dir = docs_dir.join("advanced");
    fs::create_dir_all(&advanced_dir).unwrap();

    fs::write(
        advanced_dir.join("performance.md"),
        r#"---
title: Performance Tuning
description: Advanced performance optimization guide
tags:
  - advanced
  - performance
---

# Performance Tuning

Learn how to optimize your application for maximum performance.

## Caching

Enable caching to reduce database queries.

## Indexing

Proper indexing is crucial for query performance.
"#,
    )
    .unwrap();

    docs_dir
}

#[test]
fn test_document_indexing_workflow() {
    // Setup: Create temp directory with sample docs
    let temp_dir = TempDir::new().unwrap();
    let docs_dir = create_sample_docs(&temp_dir);

    // Create temp database
    let db_path = temp_dir.path().join("test.db");
    let mut db = SqliteBackend::new(db_path.to_str().unwrap()).unwrap();

    // Create embedder
    let embedder = create_mock_embedder();

    // Create collection
    let collection_name = "test_docs";
    db.create_collection(collection_name, embedder.dimension(), Distance::Cosine)
        .unwrap();

    // Index documents
    let stats = index_documents(
        &mut db,
        &embedder,
        &docs_dir,
        &["**/*.md".to_string()],
        collection_name,
        false,
    )
    .unwrap();

    // Verify indexing results
    assert_eq!(stats.indexed, 3, "Should index 3 documents");
    assert_eq!(stats.failed, 0, "Should have no failures");
    assert_eq!(stats.total_discovered, 3, "Should discover 3 documents");

    // Verify documents are in database
    let count = db.count_points(collection_name).unwrap();
    assert_eq!(count, 3, "Database should have 3 points");

    // Verify we can search (with mock embedder, just verify search works)
    let query_text = "how to install the project";
    let query_vector = embedder.embed(query_text).unwrap();
    let results = db
        .search(
            collection_name,
            &Query {
                vector: Some(query_vector),
                limit: Some(3),
                score_threshold: Some(0.0),
                filter: None,
            },
        )
        .unwrap();

    assert!(!results.is_empty(), "Search should return results");
}

#[test]
fn test_incremental_indexing_skips_unchanged() {
    let temp_dir = TempDir::new().unwrap();
    let docs_dir = create_sample_docs(&temp_dir);

    let db_path = temp_dir.path().join("test.db");
    let mut db = SqliteBackend::new(db_path.to_str().unwrap()).unwrap();
    let embedder = create_mock_embedder();

    let collection_name = "test_docs";
    db.create_collection(collection_name, embedder.dimension(), Distance::Cosine)
        .unwrap();

    // First indexing
    let stats1 = index_documents(
        &mut db,
        &embedder,
        &docs_dir,
        &["**/*.md".to_string()],
        collection_name,
        false,
    )
    .unwrap();

    assert_eq!(stats1.indexed, 3);
    assert_eq!(stats1.skipped, 0);

    // Second indexing - should skip all unchanged
    let stats2 = index_documents(
        &mut db,
        &embedder,
        &docs_dir,
        &["**/*.md".to_string()],
        collection_name,
        false,
    )
    .unwrap();

    assert_eq!(stats2.indexed, 0, "Should not index any new docs");
    assert_eq!(stats2.skipped, 3, "Should skip all 3 unchanged docs");
    assert_eq!(stats2.updated, 0, "Should not update any docs");
}

#[test]
fn test_incremental_indexing_updates_changed() {
    let temp_dir = TempDir::new().unwrap();
    let docs_dir = create_sample_docs(&temp_dir);

    let db_path = temp_dir.path().join("test.db");
    let mut db = SqliteBackend::new(db_path.to_str().unwrap()).unwrap();
    let embedder = create_mock_embedder();

    let collection_name = "test_docs";
    db.create_collection(collection_name, embedder.dimension(), Distance::Cosine)
        .unwrap();

    // First indexing
    let stats1 = index_documents(
        &mut db,
        &embedder,
        &docs_dir,
        &["**/*.md".to_string()],
        collection_name,
        false,
    )
    .unwrap();

    assert_eq!(stats1.indexed, 3);

    // Modify one file
    fs::write(
        docs_dir.join("getting-started.md"),
        r#"---
title: Getting Started
description: Updated guide with new content
tags:
  - tutorial
  - beginner
  - updated
---

# Getting Started - Updated

This is completely new content that was updated.

## New Installation Method

Use the new installer script.
"#,
    )
    .unwrap();

    // Re-index - should detect the change
    let stats2 = index_documents(
        &mut db,
        &embedder,
        &docs_dir,
        &["**/*.md".to_string()],
        collection_name,
        false,
    )
    .unwrap();

    assert_eq!(stats2.indexed, 0, "Should not index new docs");
    assert_eq!(stats2.skipped, 2, "Should skip 2 unchanged docs");
    assert_eq!(stats2.updated, 1, "Should update 1 changed doc");

    // Verify total count is still 3
    let count = db.count_points(collection_name).unwrap();
    assert_eq!(count, 3);
}

#[test]
fn test_document_deletion_detection() {
    let temp_dir = TempDir::new().unwrap();
    let docs_dir = create_sample_docs(&temp_dir);

    let db_path = temp_dir.path().join("test.db");
    let mut db = SqliteBackend::new(db_path.to_str().unwrap()).unwrap();
    let embedder = create_mock_embedder();

    let collection_name = "test_docs";
    db.create_collection(collection_name, embedder.dimension(), Distance::Cosine)
        .unwrap();

    // First indexing
    let stats1 = index_documents(
        &mut db,
        &embedder,
        &docs_dir,
        &["**/*.md".to_string()],
        collection_name,
        false,
    )
    .unwrap();

    assert_eq!(stats1.indexed, 3);

    // Delete one file
    fs::remove_file(docs_dir.join("api-reference.md")).unwrap();

    // Re-index - should detect the deletion
    let stats2 = index_documents(
        &mut db,
        &embedder,
        &docs_dir,
        &["**/*.md".to_string()],
        collection_name,
        false,
    )
    .unwrap();

    assert_eq!(stats2.deleted, 1, "Should detect 1 deleted doc");
    assert_eq!(stats2.skipped, 2, "Should skip 2 remaining docs");

    // Verify total count is now 2
    let count = db.count_points(collection_name).unwrap();
    assert_eq!(count, 2);
}

#[test]
fn test_document_discovery_patterns() {
    let temp_dir = TempDir::new().unwrap();
    let docs_dir = create_sample_docs(&temp_dir);

    // Test discovery with specific patterns
    let result = discover_documents(&docs_dir, &["*.md"]).unwrap();
    assert_eq!(
        result.files.len(),
        2,
        "Should find 2 files in root with *.md"
    );

    let result = discover_documents(&docs_dir, &["**/*.md"]).unwrap();
    assert_eq!(
        result.files.len(),
        3,
        "Should find 3 files with recursive **/*.md"
    );

    let result = discover_documents(&docs_dir, &["advanced/*.md"]).unwrap();
    assert_eq!(
        result.files.len(),
        1,
        "Should find 1 file in advanced directory"
    );
}

/// Test semantic search relevance with real embeddings.
/// This test is ignored by default because it requires downloading the model.
/// Run with: cargo test --test documentation_integration -- --ignored
#[test]
#[ignore]
fn test_semantic_search_relevance_real_embeddings() {
    use trellis::embeddings::fastembed::FastEmbedBackend;
    use trellis::embeddings::{FastEmbedConfig, FastEmbedModel};

    let temp_dir = TempDir::new().unwrap();
    let docs_dir = create_sample_docs(&temp_dir);

    let db_path = temp_dir.path().join("test.db");
    let mut db = SqliteBackend::new(db_path.to_str().unwrap()).unwrap();

    // Use real embedder
    let embedder = FastEmbedBackend::new(ProviderConfig::FastEmbed(FastEmbedConfig {
        model: FastEmbedModel::BGESmallENV15,
        show_download_progress: false,
        cache_dir: None,
    }))
    .expect("Failed to create embedder");

    let collection_name = "test_docs";
    db.create_collection(collection_name, embedder.dimension(), Distance::Cosine)
        .unwrap();

    index_documents(
        &mut db,
        &embedder,
        &docs_dir,
        &["**/*.md".to_string()],
        collection_name,
        false,
    )
    .unwrap();

    // Test various semantic queries
    let test_cases = vec![
        ("API endpoints for users", "API Reference"),
        ("how to optimize performance", "Performance Tuning"),
        ("installation instructions", "Getting Started"),
        ("caching and indexing", "Performance Tuning"),
    ];

    for (query, expected_title) in test_cases {
        let query_vector = embedder.embed(query).unwrap();
        let results = db
            .search(
                collection_name,
                &Query {
                    vector: Some(query_vector),
                    limit: Some(1),
                    score_threshold: Some(0.0),
                    filter: None,
                },
            )
            .unwrap();

        assert!(
            !results.is_empty(),
            "Query '{}' should return results",
            query
        );

        let top_result = &results[0];
        let payload = top_result.point.payload.as_ref().unwrap();
        let title = payload.get("title").and_then(|v| v.as_str()).unwrap_or("");
        assert_eq!(
            title, expected_title,
            "Query '{}' should return '{}', got '{}'",
            query, expected_title, title
        );
    }
}

#[test]
fn test_empty_directory_handling() {
    let temp_dir = TempDir::new().unwrap();
    let empty_dir = temp_dir.path().join("empty");
    fs::create_dir_all(&empty_dir).unwrap();

    let db_path = temp_dir.path().join("test.db");
    let mut db = SqliteBackend::new(db_path.to_str().unwrap()).unwrap();
    let embedder = create_mock_embedder();

    let collection_name = "test_docs";
    db.create_collection(collection_name, embedder.dimension(), Distance::Cosine)
        .unwrap();

    // Should handle empty directory gracefully
    let stats = index_documents(
        &mut db,
        &embedder,
        &empty_dir,
        &["**/*.md".to_string()],
        collection_name,
        false,
    )
    .unwrap();

    assert_eq!(stats.indexed, 0);
    assert_eq!(stats.total_discovered, 0);
    assert_eq!(stats.failed, 0);
}

#[test]
fn test_document_with_no_front_matter() {
    let temp_dir = TempDir::new().unwrap();
    let docs_dir = temp_dir.path().join("docs");
    fs::create_dir_all(&docs_dir).unwrap();

    // Create a markdown file without front matter
    fs::write(
        docs_dir.join("plain.md"),
        r#"# Plain Document

This document has no front matter.

## Section

Just plain content.
"#,
    )
    .unwrap();

    let db_path = temp_dir.path().join("test.db");
    let mut db = SqliteBackend::new(db_path.to_str().unwrap()).unwrap();
    let embedder = create_mock_embedder();

    let collection_name = "test_docs";
    db.create_collection(collection_name, embedder.dimension(), Distance::Cosine)
        .unwrap();

    // Should index successfully even without front matter
    let stats = index_documents(
        &mut db,
        &embedder,
        &docs_dir,
        &["**/*.md".to_string()],
        collection_name,
        false,
    )
    .unwrap();

    assert_eq!(stats.indexed, 1);
    assert_eq!(stats.failed, 0);
}
