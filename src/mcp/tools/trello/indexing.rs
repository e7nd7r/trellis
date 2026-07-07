//! Auto-indexing helper for write operations
//!
//! This module provides functionality to automatically index cards in the vector database
//! after they are created or updated in Trello.

use color_eyre::Result;

use crate::dto::Card;
use crate::embeddings::{
    Embedder, EmbeddingProvider, fastembed::FastEmbedBackend, ollama::OllamaBackend,
    voyage::VoyageBackend,
};
use crate::mcp::types::IndexingStatus;
use crate::models::{create_card_payload, create_searchable_text};
use crate::project_config::{EmbeddingConfig, ProjectConfigManager};
use crate::vectordb::{Point, VectorDB};

// Re-export BoardContext for callers that import from this module
pub use crate::models::BoardContext;

/// Auto-index a card after creation or update
///
/// This function:
/// 1. Loads the project configuration
/// 2. Initializes the appropriate embedding provider
/// 3. Generates an embedding for the card
/// 4. Stores/updates the point in the vector database (in the board-specific collection)
///
/// The optional `context` parameter provides board and list names for enriched payloads.
/// If not provided, list_name and board_name will be None in the payload.
///
/// Returns indexing status including card_id, success status, dimension, and provider.
pub async fn auto_index_card(
    card: &Card,
    context: Option<&BoardContext>,
) -> Result<IndexingStatus> {
    // Load project config
    let project_manager = ProjectConfigManager::new()?;
    let project_config = project_manager.load()?;

    // Initialize database
    let mut db = Box::<dyn VectorDB>::try_from(&project_config)?;
    // Use board-specific collection based on the card's board ID
    let collection_name = ProjectConfigManager::board_collection_name(&card.id_board);

    // Get provider config
    let provider_config = project_config.embedding.to_provider_config()?;

    // Create searchable text from card
    let searchable_text = create_searchable_text(card);

    // Initialize embedder and generate embedding based on provider type
    let (embedding, dimension, provider) = match &project_config.embedding {
        EmbeddingConfig::FastEmbed { .. } => {
            let backend = FastEmbedBackend::new(provider_config)?;
            let embedder = Embedder::new(backend);
            let embedding = embedder.embed(&searchable_text)?;
            let dimension = embedder.dimension();
            let provider = embedder.info().provider_type;
            (embedding, dimension, provider)
        }
        EmbeddingConfig::Ollama { .. } => {
            let backend = OllamaBackend::new(provider_config)?;
            let embedder = Embedder::new(backend);
            let embedding = embedder.embed(&searchable_text)?;
            let dimension = embedder.dimension();
            let provider = embedder.info().provider_type;
            (embedding, dimension, provider)
        }
        EmbeddingConfig::Voyage { .. } => {
            let backend = VoyageBackend::new(provider_config)?;
            let embedder = Embedder::new(backend);
            let embedding = embedder.embed(&searchable_text)?;
            let dimension = embedder.dimension();
            let provider = embedder.info().provider_type;
            (embedding, dimension, provider)
        }
    };

    // Create payload using shared model function
    let payload = create_card_payload(card, context);

    // Create point
    let point = Point::with_payload(&card.id, embedding, payload);

    // Ensure collection exists
    if !db.collection_exists(&collection_name)? {
        db.create_collection(
            &collection_name,
            dimension,
            project_config.vectordb.distance(),
        )?;
    }

    // Upsert point to vector database
    db.upsert_point(&collection_name, point)?;

    Ok(IndexingStatus {
        card_id: card.id.clone(),
        indexed: true,
        dimension,
        provider: provider.to_string(),
    })
}

/// Remove a card from all board collection indexes
///
/// This function searches all board collections and removes the card by ID.
/// Returns true if the card was found and removed from at least one collection.
pub async fn remove_card_from_index(card_id: &str) -> Result<bool> {
    // Load project config
    let project_manager = ProjectConfigManager::new()?;
    let project_config = project_manager.load()?;

    // Initialize database
    let mut db = Box::<dyn VectorDB>::try_from(&project_config)?;

    // Try to remove from all board collections
    let mut removed = false;
    for board in &project_config.boards {
        let collection_name = ProjectConfigManager::board_collection_name(&board.id);
        if db.collection_exists(&collection_name)? && db.delete_point(&collection_name, card_id)? {
            removed = true;
        }
    }

    Ok(removed)
}
