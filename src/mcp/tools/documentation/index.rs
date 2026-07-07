//! Documentation indexing MCP tool
//!
//! Provides the `index_documentation` tool for indexing documentation files
//! from configured sources into the vector database.

use std::path::PathBuf;

use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, Content};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::documentation::index_documents;
use crate::embeddings::EmbeddingProvider;
use crate::embeddings::fastembed::FastEmbedBackend;
use crate::embeddings::ollama::OllamaBackend;
use crate::embeddings::voyage::VoyageBackend;
use crate::mcp::server::TrelloMcpServer;
use crate::project_config::{ContentType, EmbeddingConfig, ProjectConfigManager};
use crate::vectordb::VectorDB;

use super::internal_error;

/// Parameters for indexing documentation
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct IndexDocumentationParams {
    /// Base path for documentation files (defaults to current directory)
    #[serde(default)]
    pub base_path: Option<String>,

    /// Glob patterns to match documentation files (defaults to ["**/*.md"])
    #[serde(default)]
    pub patterns: Option<Vec<String>>,

    /// Collection name for storing indexed documents (defaults to "documentation")
    #[serde(default)]
    pub collection_name: Option<String>,

    /// Force re-indexing even if documents haven't changed
    #[serde(default)]
    pub force_reindex: Option<bool>,
}

/// Index documentation files into the vector database
pub async fn index_documentation(
    _server: &TrelloMcpServer,
    arguments: serde_json::Value,
) -> Result<CallToolResult, McpError> {
    // Parse parameters
    let params: IndexDocumentationParams =
        serde_json::from_value(arguments).unwrap_or(IndexDocumentationParams {
            base_path: None,
            patterns: None,
            collection_name: None,
            force_reindex: None,
        });

    // Load project configuration
    let project_manager = ProjectConfigManager::new()
        .map_err(|e| internal_error(format!("Failed to load project config: {}", e)))?;
    let project_config = project_manager
        .load()
        .map_err(|e| internal_error(format!("Failed to load project config: {}", e)))?;

    // Determine collection name first (needed for config lookup)
    let collection_name = params
        .collection_name
        .clone()
        .unwrap_or_else(|| "documentation".to_string());

    // Try to find matching collection config
    let collection_config = project_config
        .collections
        .iter()
        .find(|c| c.name == collection_name && c.content_type == ContentType::Documentation);

    // Get project root for resolving relative paths
    let project_root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    // Determine base path: explicit param > collection config (source is required if collection exists)
    let base_path = if let Some(path) = params.base_path {
        PathBuf::from(path)
    } else if let Some(config) = collection_config {
        let source = config.source.as_ref().ok_or_else(|| {
            internal_error(format!(
                "Collection '{}' is missing required 'source' field in trello-project.toml",
                collection_name
            ))
        })?;
        project_root.join(source)
    } else {
        return Err(internal_error(format!(
            "Collection '{}' not found in trello-project.toml. Add a [[collections]] entry with name, source, and content_type.",
            collection_name
        )));
    };

    // Determine patterns: explicit param > collection config > default
    let patterns = if let Some(p) = params.patterns {
        p
    } else if let Some(config) = collection_config {
        config
            .patterns
            .clone()
            .unwrap_or_else(|| vec!["**/*.md".to_string()])
    } else {
        vec!["**/*.md".to_string()]
    };

    // Get embedding config: collection-specific or global default
    let embedding_config = if let Some(config) = collection_config {
        project_config
            .get_collection_embedding(config)
            .map_err(|e| {
                internal_error(format!("Failed to get collection embedding config: {}", e))
            })?
    } else {
        project_config.embedding.clone()
    };

    // Initialize vector database
    let mut db = Box::<dyn VectorDB>::try_from(&project_config)
        .map_err(|e| internal_error(format!("Failed to create database: {}", e)))?;

    // Run indexing with the appropriate embedder based on provider type
    let (stats, dimension, provider_type) = match &embedding_config {
        EmbeddingConfig::FastEmbed { .. } => {
            let provider_config = embedding_config
                .to_provider_config()
                .map_err(|e| internal_error(format!("Failed to create embedding config: {}", e)))?;
            let embedder = FastEmbedBackend::new(provider_config)
                .map_err(|e| internal_error(format!("Failed to initialize FastEmbed: {}", e)))?;
            let dim = embedder.dimension();
            let stats = index_documents(
                db.as_mut(),
                &embedder,
                &base_path,
                &patterns,
                &collection_name,
                false,
            )
            .map_err(|e| internal_error(format!("Indexing failed: {}", e)))?;
            (stats, dim, "fastembed")
        }
        EmbeddingConfig::Ollama { base_url, .. } => {
            let provider_config = embedding_config
                .to_provider_config()
                .map_err(|e| internal_error(format!("Failed to create embedding config: {}", e)))?;
            let embedder = OllamaBackend::new(provider_config)
                .map_err(|e| internal_error(format!("Failed to initialize Ollama: {}", e)))?;

            // Health check for Ollama
            if !embedder.health_check().unwrap_or(false) {
                return Err(internal_error(format!(
                    "Ollama server not responding at {}",
                    base_url
                )));
            }

            let dim = embedder.dimension();
            let stats = index_documents(
                db.as_mut(),
                &embedder,
                &base_path,
                &patterns,
                &collection_name,
                false,
            )
            .map_err(|e| internal_error(format!("Indexing failed: {}", e)))?;
            (stats, dim, "ollama")
        }
        EmbeddingConfig::Voyage { .. } => {
            let provider_config = embedding_config
                .to_provider_config()
                .map_err(|e| internal_error(format!("Failed to create embedding config: {}", e)))?;
            let embedder = VoyageBackend::new(provider_config)
                .map_err(|e| internal_error(format!("Failed to initialize Voyage: {}", e)))?;
            let dim = embedder.dimension();
            let stats = index_documents(
                db.as_mut(),
                &embedder,
                &base_path,
                &patterns,
                &collection_name,
                false,
            )
            .map_err(|e| internal_error(format!("Indexing failed: {}", e)))?;
            (stats, dim, "voyage")
        }
    };

    // Build result
    let result = serde_json::json!({
        "status": "success",
        "base_path": base_path.to_string_lossy(),
        "patterns": patterns,
        "collection_name": collection_name,
        "statistics": {
            "total_discovered": stats.total_discovered,
            "indexed": stats.indexed,
            "updated": stats.updated,
            "skipped": stats.skipped,
            "deleted": stats.deleted,
            "failed": stats.failed,
        },
        "errors": stats.errors.iter().map(|e| {
            serde_json::json!({
                "path": e.path.to_string_lossy(),
                "message": e.message,
            })
        }).collect::<Vec<_>>(),
        "embedding": {
            "provider": provider_type,
            "dimension": dimension,
        },
    });

    Ok(CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(&result).map_err(|e| internal_error(e.to_string()))?,
    )]))
}
