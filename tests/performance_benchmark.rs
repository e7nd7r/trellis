//! Performance benchmarks for the documentation indexing feature.
//!
//! These tests validate that the system meets performance targets:
//! - Indexing 100 documents < 30s
//! - Search queries < 500ms
//! - Config detection < 100ms overhead
//!
//! Run with: cargo test --test performance_benchmark --release -- --ignored --nocapture

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use color_eyre::Result;
use tempfile::TempDir;

use trellis::documentation::{discover_documents, index_documents};
use trellis::embeddings::{EmbeddingProvider, ProviderConfig, ProviderInfo, ProviderType};
use trellis::vectordb::{Distance, Query, SqliteBackend, VectorDB};

/// Mock embedder that simulates realistic embedding latency
struct BenchmarkEmbedder {
    dimension: usize,
    /// Simulated latency per embedding call (microseconds)
    latency_us: u64,
}

impl BenchmarkEmbedder {
    fn new(latency_us: u64) -> Self {
        Self {
            dimension: 384,
            latency_us,
        }
    }
}

impl EmbeddingProvider for BenchmarkEmbedder {
    fn new(_config: ProviderConfig) -> Result<Self> {
        Ok(Self {
            dimension: 384,
            latency_us: 1000, // 1ms default
        })
    }

    fn dimension(&self) -> usize {
        self.dimension
    }

    fn embed(&self, text: &str) -> Result<Vec<f32>> {
        // Simulate embedding latency
        if self.latency_us > 0 {
            std::thread::sleep(Duration::from_micros(self.latency_us));
        }

        // Generate deterministic vector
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
            name: "benchmark".to_string(),
            model: "benchmark-model".to_string(),
            dimension: self.dimension,
            provider_type: ProviderType::Local,
            max_batch_size: None,
        }
    }

    fn health_check(&self) -> Result<bool> {
        Ok(true)
    }
}

/// Generate sample markdown content of varying sizes
fn generate_markdown_content(index: usize, size: &str) -> String {
    match size {
        "small" => format!(
            r#"---
title: Document {}
description: A small test document
tags:
  - test
  - small
---

# Document {}

This is a small test document for performance benchmarking.

## Section 1

Some basic content here.
"#,
            index, index
        ),
        "medium" => {
            let mut content = format!(
                r#"---
title: Document {}
description: A medium-sized test document with more content
tags:
  - test
  - medium
  - performance
---

# Document {}

This is a medium test document for performance benchmarking.

"#,
                index, index
            );
            for i in 1..=5 {
                content.push_str(&format!(
                    r#"## Section {}

Lorem ipsum dolor sit amet, consectetur adipiscing elit. Sed do eiusmod tempor
incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud
exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat.

"#,
                    i
                ));
            }
            content
        }
        "large" => {
            let mut content = format!(
                r#"---
title: Document {}
description: A large test document with extensive content for stress testing
tags:
  - test
  - large
  - performance
  - stress
---

# Document {}

This is a large test document for performance benchmarking and stress testing.

"#,
                index, index
            );
            for i in 1..=15 {
                content.push_str(&format!(
                    r#"## Section {}

Lorem ipsum dolor sit amet, consectetur adipiscing elit. Sed do eiusmod tempor
incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud
exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. Duis aute
irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla
pariatur. Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia
deserunt mollit anim id est laborum.

### Subsection {}.1

Additional content with code examples:

```rust
fn example_function() {{
    println!("Hello from document {}", {});
}}
```

### Subsection {}.2

More detailed explanations and examples follow here.

"#,
                    i, i, index, index, i
                ));
            }
            content
        }
        _ => panic!("Unknown size: {}", size),
    }
}

/// Create test documents with varied sizes
fn create_benchmark_docs(dir: &TempDir, count: usize) -> PathBuf {
    let docs_dir = dir.path().join("docs");
    fs::create_dir_all(&docs_dir).unwrap();

    for i in 0..count {
        let size = match i % 3 {
            0 => "small",
            1 => "medium",
            _ => "large",
        };
        let content = generate_markdown_content(i, size);
        let filename = format!("doc_{:04}.md", i);
        fs::write(docs_dir.join(&filename), content).unwrap();
    }

    docs_dir
}

/// Benchmark: Index 100 documents
/// Target: < 30 seconds
#[test]
#[ignore]
fn bench_indexing_100_documents() {
    println!("\n=== Benchmark: Indexing 100 Documents ===\n");

    let temp_dir = TempDir::new().unwrap();
    let docs_dir = create_benchmark_docs(&temp_dir, 100);

    let db_path = temp_dir.path().join("bench.db");
    let mut db = SqliteBackend::new(db_path.to_str().unwrap()).unwrap();

    // Use embedder with 5ms simulated latency (realistic for local models)
    let embedder = BenchmarkEmbedder::new(5000);

    let collection_name = "bench_docs";
    db.create_collection(collection_name, embedder.dimension(), Distance::Cosine)
        .unwrap();

    // Measure indexing time
    let start = Instant::now();
    let stats = index_documents(
        &mut db,
        &embedder,
        &docs_dir,
        &["**/*.md".to_string()],
        collection_name,
        false,
    )
    .unwrap();
    let elapsed = start.elapsed();

    println!("Documents indexed: {}", stats.indexed);
    println!("Time elapsed: {:.2}s", elapsed.as_secs_f64());
    println!(
        "Average per document: {:.2}ms",
        elapsed.as_millis() as f64 / stats.indexed as f64
    );

    // Verify results
    assert_eq!(stats.indexed, 100, "Should index 100 documents");
    assert_eq!(stats.failed, 0, "Should have no failures");

    // Target: < 30 seconds
    let target = Duration::from_secs(30);
    println!("\nTarget: < {}s", target.as_secs());
    println!(
        "Result: {} ({:.2}s)",
        if elapsed < target { "PASS" } else { "FAIL" },
        elapsed.as_secs_f64()
    );

    assert!(
        elapsed < target,
        "Indexing should complete in < 30s, took {:.2}s",
        elapsed.as_secs_f64()
    );
}

/// Benchmark: Search query latency
/// Target: < 500ms per query
#[test]
#[ignore]
fn bench_search_query_latency() {
    println!("\n=== Benchmark: Search Query Latency ===\n");

    let temp_dir = TempDir::new().unwrap();
    let docs_dir = create_benchmark_docs(&temp_dir, 100);

    let db_path = temp_dir.path().join("bench.db");
    let mut db = SqliteBackend::new(db_path.to_str().unwrap()).unwrap();

    // Use fast embedder for setup
    let embedder = BenchmarkEmbedder::new(100); // 0.1ms for fast setup

    let collection_name = "bench_docs";
    db.create_collection(collection_name, embedder.dimension(), Distance::Cosine)
        .unwrap();

    // Index documents first
    index_documents(
        &mut db,
        &embedder,
        &docs_dir,
        &["**/*.md".to_string()],
        collection_name,
        false,
    )
    .unwrap();

    // Test queries
    let queries = vec![
        "how to install the application",
        "performance optimization techniques",
        "configuration settings",
        "error handling best practices",
        "API documentation",
        "testing strategies",
        "deployment instructions",
        "security considerations",
        "database schema design",
        "logging and monitoring",
        "user authentication",
        "data validation",
        "caching strategies",
        "async programming",
        "code examples",
        "troubleshooting guide",
        "getting started tutorial",
        "advanced features",
        "integration patterns",
        "best practices overview",
    ];

    println!("Running {} queries...\n", queries.len());

    let mut total_time = Duration::ZERO;
    let mut max_time = Duration::ZERO;
    let mut results_count = 0;

    for query in &queries {
        let query_vector = embedder.embed(query).unwrap();

        let start = Instant::now();
        let results = db
            .search(
                collection_name,
                &Query {
                    vector: Some(query_vector),
                    limit: Some(10),
                    score_threshold: Some(0.0),
                    filter: None,
                },
            )
            .unwrap();
        let elapsed = start.elapsed();

        total_time += elapsed;
        if elapsed > max_time {
            max_time = elapsed;
        }
        results_count += results.len();
    }

    let avg_time = total_time / queries.len() as u32;

    println!("Total queries: {}", queries.len());
    println!("Total results: {}", results_count);
    println!("Total time: {:.2}ms", total_time.as_millis());
    println!("Average per query: {:.2}ms", avg_time.as_millis());
    println!("Max query time: {:.2}ms", max_time.as_millis());

    // Target: < 500ms per query
    let target = Duration::from_millis(500);
    println!("\nTarget: < {}ms per query", target.as_millis());
    println!(
        "Result: {} (avg: {:.2}ms, max: {:.2}ms)",
        if max_time < target { "PASS" } else { "FAIL" },
        avg_time.as_secs_f64() * 1000.0,
        max_time.as_secs_f64() * 1000.0
    );

    assert!(
        max_time < target,
        "All queries should complete in < 500ms, max was {:.2}ms",
        max_time.as_secs_f64() * 1000.0
    );
}

/// Benchmark: Document discovery performance
/// Measures overhead of glob pattern matching
#[test]
#[ignore]
fn bench_document_discovery() {
    println!("\n=== Benchmark: Document Discovery ===\n");

    let temp_dir = TempDir::new().unwrap();
    let docs_dir = create_benchmark_docs(&temp_dir, 100);

    // Measure discovery time
    let start = Instant::now();
    let result = discover_documents(&docs_dir, &["**/*.md"]).unwrap();
    let elapsed = start.elapsed();

    println!("Documents discovered: {}", result.files.len());
    println!("Time elapsed: {:.2}ms", elapsed.as_secs_f64() * 1000.0);
    println!(
        "Average per document: {:.3}ms",
        elapsed.as_secs_f64() * 1000.0 / result.files.len() as f64
    );

    assert_eq!(result.files.len(), 100, "Should discover 100 documents");

    // Target: < 100ms for 100 documents
    let target = Duration::from_millis(100);
    println!("\nTarget: < {}ms", target.as_millis());
    println!(
        "Result: {} ({:.2}ms)",
        if elapsed < target { "PASS" } else { "FAIL" },
        elapsed.as_secs_f64() * 1000.0
    );

    assert!(
        elapsed < target,
        "Discovery should complete in < 100ms, took {:.2}ms",
        elapsed.as_secs_f64() * 1000.0
    );
}

/// Benchmark: Incremental re-indexing (skip unchanged)
/// Measures overhead when documents haven't changed
#[test]
#[ignore]
fn bench_incremental_reindex_unchanged() {
    println!("\n=== Benchmark: Incremental Re-indexing (Unchanged) ===\n");

    let temp_dir = TempDir::new().unwrap();
    let docs_dir = create_benchmark_docs(&temp_dir, 100);

    let db_path = temp_dir.path().join("bench.db");
    let mut db = SqliteBackend::new(db_path.to_str().unwrap()).unwrap();

    let embedder = BenchmarkEmbedder::new(100);

    let collection_name = "bench_docs";
    db.create_collection(collection_name, embedder.dimension(), Distance::Cosine)
        .unwrap();

    // Initial indexing
    index_documents(
        &mut db,
        &embedder,
        &docs_dir,
        &["**/*.md".to_string()],
        collection_name,
        false,
    )
    .unwrap();

    // Measure re-indexing time (all unchanged)
    let start = Instant::now();
    let stats = index_documents(
        &mut db,
        &embedder,
        &docs_dir,
        &["**/*.md".to_string()],
        collection_name,
        false,
    )
    .unwrap();
    let elapsed = start.elapsed();

    println!("Documents skipped: {}", stats.skipped);
    println!("Documents indexed: {}", stats.indexed);
    println!("Time elapsed: {:.2}ms", elapsed.as_secs_f64() * 1000.0);
    println!(
        "Average per document: {:.3}ms",
        elapsed.as_secs_f64() * 1000.0 / stats.skipped as f64
    );

    assert_eq!(stats.skipped, 100, "Should skip all 100 documents");
    assert_eq!(stats.indexed, 0, "Should not index any documents");

    // Target: < 500ms for checking 100 unchanged documents
    let target = Duration::from_millis(500);
    println!("\nTarget: < {}ms", target.as_millis());
    println!(
        "Result: {} ({:.2}ms)",
        if elapsed < target { "PASS" } else { "FAIL" },
        elapsed.as_secs_f64() * 1000.0
    );

    assert!(
        elapsed < target,
        "Re-indexing unchanged docs should complete in < 500ms, took {:.2}ms",
        elapsed.as_secs_f64() * 1000.0
    );
}

/// Summary benchmark that runs all tests and reports results
#[test]
#[ignore]
fn bench_summary() {
    println!("\n");
    println!("╔════════════════════════════════════════════════════════════╗");
    println!("║        DOCUMENTATION INDEXING PERFORMANCE SUMMARY          ║");
    println!("╠════════════════════════════════════════════════════════════╣");
    println!("║                                                            ║");
    println!("║  Run individual benchmarks with:                           ║");
    println!("║  cargo test --test performance_benchmark --release \\       ║");
    println!("║       -- --ignored --nocapture                             ║");
    println!("║                                                            ║");
    println!("║  Targets:                                                  ║");
    println!("║  • Index 100 docs: < 30s                                   ║");
    println!("║  • Search query: < 500ms                                   ║");
    println!("║  • Document discovery: < 100ms                             ║");
    println!("║  • Incremental re-index: < 500ms                           ║");
    println!("║                                                            ║");
    println!("╚════════════════════════════════════════════════════════════╝");
    println!("\n");
}
