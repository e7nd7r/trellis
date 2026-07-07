use std::fs;
use std::path::Path;

use color_eyre::Result;
use indicatif::{ProgressBar, ProgressStyle};
use tabled::{Table, Tabled};

use super::OutputFormat;
use crate::config::{AppConfig, ConfigManager};
use crate::documentation::index_documents;
use crate::embeddings::{
    Embedder, EmbeddingProvider, fastembed::FastEmbedBackend, ollama::OllamaBackend,
    voyage::VoyageBackend,
};
use crate::models::{BoardContext, create_card_payload, create_searchable_text};
use crate::project_config::{ContentType, EmbeddingConfig, ProjectConfigManager};
use crate::trello::{TrelloClient, get_board_cards, get_lists};
use crate::vectordb::Point;

pub async fn handle_project_index(
    config: &AppConfig,
    board_filter: Option<&[String]>,
) -> Result<()> {
    // Load project configuration
    let project_manager = ProjectConfigManager::new()?;
    let project_config = project_manager.load()?;

    println!("Project: {}", project_config.name);
    if let Some(desc) = &project_config.description {
        println!("Description: {}", desc);
    }

    // Filter boards based on provided board IDs
    let boards_to_index: Vec<_> = if let Some(filter) = board_filter {
        // Validate that all provided board IDs are configured
        for board_id in filter {
            if project_config.get_board(board_id).is_none() {
                return Err(color_eyre::eyre::eyre!(
                    "Board '{}' is not configured in trello-project.toml. Available boards: {}",
                    board_id,
                    project_config
                        .get_boards()
                        .iter()
                        .map(|b| format!("{} ({})", b.name, b.id))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
        }
        project_config
            .get_boards()
            .iter()
            .filter(|b| filter.contains(&b.id))
            .cloned()
            .collect()
    } else {
        project_config.get_boards().to_vec()
    };

    println!(
        "Boards to index: {}",
        boards_to_index
            .iter()
            .map(|b| b.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!();

    // Authenticate with Trello
    let config_manager = ConfigManager::new()?;
    let auth = config_manager
        .get_credentials()?
        .ok_or_else(|| color_eyre::eyre::eyre!("Not authenticated. Run: trellis auth"))?;

    let client = TrelloClient::new(
        config.consumer_key.clone(),
        config.consumer_secret.clone(),
        auth,
    );

    // Initialize embedding provider based on config
    println!("Initializing embedding provider...");
    let provider_config = project_config.embedding.to_provider_config()?;

    // Create embedder using dynamic dispatch based on provider type
    match &project_config.embedding {
        EmbeddingConfig::FastEmbed { .. } => {
            let backend = FastEmbedBackend::new(provider_config)?;
            let embedder = Embedder::new(backend);
            println!(
                "Using FastEmbed model: {} (dimension: {})",
                embedder.info().model,
                embedder.dimension()
            );

            // Index each board
            for board in &boards_to_index {
                index_board_with_embedder(
                    &client,
                    &board.id,
                    &board.name,
                    &embedder,
                    &project_manager,
                )
                .await?;
            }
        }
        EmbeddingConfig::Ollama {
            base_url, model, ..
        } => {
            let backend = OllamaBackend::new(provider_config)?;
            let embedder = Embedder::new(backend);

            // Health check
            if !embedder.health_check()? {
                return Err(color_eyre::eyre::eyre!(
                    "Ollama server not responding at {}. Make sure Ollama is running.",
                    base_url
                ));
            }

            println!(
                "Using Ollama model: {} at {} (dimension: {})",
                model,
                base_url,
                embedder.dimension()
            );

            // Index each board
            for board in &boards_to_index {
                index_board_with_embedder(
                    &client,
                    &board.id,
                    &board.name,
                    &embedder,
                    &project_manager,
                )
                .await?;
            }
        }
        EmbeddingConfig::Voyage { model, .. } => {
            let backend = VoyageBackend::new(provider_config)?;
            let embedder = Embedder::new(backend);
            println!(
                "Using Voyage AI model: {} (dimension: {})",
                model,
                embedder.dimension()
            );

            // Index each board
            for board in &boards_to_index {
                index_board_with_embedder(
                    &client,
                    &board.id,
                    &board.name,
                    &embedder,
                    &project_manager,
                )
                .await?;
            }
        }
    };

    // Index documentation collections if configured
    let doc_collections: Vec<_> = project_config
        .collections
        .iter()
        .filter(|c| c.content_type == ContentType::Documentation)
        .collect();

    if !doc_collections.is_empty() {
        println!();
        println!("Indexing documentation collections...");

        for collection in doc_collections {
            println!();
            println!("Collection: {}", collection.name);

            // Get source and patterns - source is required
            let source = collection.source.clone().ok_or_else(|| {
                color_eyre::eyre::eyre!(
                    "Collection '{}' is missing required 'source' field in trello-project.toml",
                    collection.name
                )
            })?;
            let patterns = collection
                .patterns
                .clone()
                .unwrap_or_else(|| vec!["**/*.md".to_string()]);

            println!("  Source: {}", source);
            println!("  Patterns: {}", patterns.join(", "));

            // Get embedding provider for this collection
            let collection_provider_config = project_config.get_collection_embedding(collection)?;

            // Initialize database
            let mut db = Box::<dyn crate::vectordb::VectorDB>::try_from(&project_config)?;

            // Index based on provider type
            let stats = match &collection_provider_config {
                EmbeddingConfig::FastEmbed { .. } => {
                    let backend =
                        FastEmbedBackend::new(collection_provider_config.to_provider_config()?)?;
                    let embedder = Embedder::new(backend);

                    // Create collection if needed
                    if !db.collection_exists(&collection.name)? {
                        db.create_collection(
                            &collection.name,
                            embedder.dimension(),
                            project_config.vectordb.distance(),
                        )?;
                    }

                    // Index from source path
                    let base_path = Path::new(&source);
                    index_documents(
                        db.as_mut(),
                        &embedder,
                        base_path,
                        &patterns,
                        &collection.name,
                        true,
                    )?
                }
                EmbeddingConfig::Ollama { base_url, .. } => {
                    let backend =
                        OllamaBackend::new(collection_provider_config.to_provider_config()?)?;
                    let embedder = Embedder::new(backend);

                    if !embedder.health_check()? {
                        return Err(color_eyre::eyre::eyre!(
                            "Ollama server not responding at {}",
                            base_url
                        ));
                    }

                    if !db.collection_exists(&collection.name)? {
                        db.create_collection(
                            &collection.name,
                            embedder.dimension(),
                            project_config.vectordb.distance(),
                        )?;
                    }

                    let base_path = Path::new(&source);
                    index_documents(
                        db.as_mut(),
                        &embedder,
                        base_path,
                        &patterns,
                        &collection.name,
                        true,
                    )?
                }
                EmbeddingConfig::Voyage { .. } => {
                    let backend =
                        VoyageBackend::new(collection_provider_config.to_provider_config()?)?;
                    let embedder = Embedder::new(backend);

                    if !db.collection_exists(&collection.name)? {
                        db.create_collection(
                            &collection.name,
                            embedder.dimension(),
                            project_config.vectordb.distance(),
                        )?;
                    }

                    let base_path = Path::new(&source);
                    index_documents(
                        db.as_mut(),
                        &embedder,
                        base_path,
                        &patterns,
                        &collection.name,
                        true,
                    )?
                }
            };

            // Mark collection as reindexed
            let config_hash = project_config.calculate_collection_hash(collection)?;
            db.mark_reindexed(&collection.name, &config_hash)?;

            // Display stats
            println!(
                "  ✓ {} indexed, {} updated, {} skipped, {} deleted",
                stats.indexed, stats.updated, stats.skipped, stats.deleted
            );
            if stats.failed > 0 {
                println!("  ⚠ {} failed", stats.failed);
            }
        }
    }

    // Cleanup orphaned board collections (only when indexing all boards)
    if board_filter.is_none() {
        let db = Box::<dyn crate::vectordb::VectorDB>::try_from(&project_config)?;
        let all_collections = db.list_collections()?;

        let configured_board_ids: std::collections::HashSet<_> = project_config
            .get_boards()
            .iter()
            .map(|b| ProjectConfigManager::board_collection_name(&b.id))
            .collect();

        let mut orphaned: Vec<String> = Vec::new();
        for collection in all_collections {
            if collection.starts_with("board_") && !configured_board_ids.contains(&collection) {
                orphaned.push(collection);
            }
        }

        if !orphaned.is_empty() {
            println!();
            println!(
                "Cleaning up {} orphaned board collection(s)...",
                orphaned.len()
            );
            let mut db = db;
            for collection in &orphaned {
                if db.delete_collection(collection)? {
                    println!("  ✓ Removed: {}", collection);
                }
            }
        }
    }

    println!();
    println!("All collections indexed successfully.");

    Ok(())
}

async fn index_board_with_embedder<P: EmbeddingProvider>(
    client: &TrelloClient,
    board_id: &str,
    board_name: &str,
    embedder: &Embedder<P>,
    project_manager: &ProjectConfigManager,
) -> Result<()> {
    println!();
    println!("Board: {} ({})", board_name, board_id);

    // Fetch cards from this board
    let spinner = ProgressBar::new_spinner();
    spinner.set_style(
        ProgressStyle::default_spinner()
            .template("{spinner:.green} {msg}")
            .unwrap(),
    );
    spinner.set_message("Loading cards and lists...");
    spinner.enable_steady_tick(std::time::Duration::from_millis(100));

    let cards = get_board_cards(client, board_id).await?;
    let lists = get_lists(client, board_id).await?;
    spinner.finish_and_clear();

    // Create board context for enriched payloads
    let context = BoardContext::new(board_name.to_string(), &lists);

    if cards.is_empty() {
        println!("  No cards found in board");
        return Ok(());
    }

    println!("  Found {} cards", cards.len());

    // Load project config
    let project_config = project_manager.load()?;

    // Initialize vector database from config
    let mut db = Box::<dyn crate::vectordb::VectorDB>::try_from(&project_config)?;
    // Use board-specific collection naming
    let collection_name = ProjectConfigManager::board_collection_name(board_id);
    let distance = project_config.vectordb.distance();

    // Create collection if it doesn't exist
    if !db.collection_exists(&collection_name)? {
        println!("  Creating collection '{}'...", collection_name);
        db.create_collection(&collection_name, embedder.dimension(), distance)?;
    }

    // Process cards
    let progress = ProgressBar::new(cards.len() as u64);
    progress.set_style(
        ProgressStyle::default_bar()
            .template("  [{elapsed_precise}] {bar:40.cyan/blue} {pos}/{len}")
            .unwrap()
            .progress_chars("=>-"),
    );

    let mut indexed = 0;
    let mut updated = 0;

    for card in &cards {
        // Check if card already exists
        let existing = db.get_point(&collection_name, &card.id)?;

        // Create searchable text from card
        let searchable_text = create_searchable_text(card);

        // Generate embedding
        let embedding = embedder.embed(&searchable_text)?;

        // Create payload using shared model function
        let payload = create_card_payload(card, Some(&context));

        // Create point
        let point = Point::with_payload(&card.id, embedding, payload);

        // Upsert point
        db.upsert_point(&collection_name, point)?;

        if existing.is_some() {
            updated += 1;
        } else {
            indexed += 1;
        }

        progress.inc(1);
    }

    progress.finish_and_clear();

    // Mark collection as successfully reindexed with current config hash
    let config_hash = project_config.calculate_default_hash();
    db.mark_reindexed(&collection_name, &config_hash)?;

    println!(
        "  ✓ {} indexed, {} updated, {} total",
        indexed,
        updated,
        db.count_points(&collection_name)?
    );

    Ok(())
}

pub async fn handle_project_status(_config: &AppConfig) -> Result<()> {
    // Load project configuration
    let project_manager = ProjectConfigManager::new()?;
    let project_config = project_manager.load()?;

    println!("Project: {}", project_config.name);
    if let Some(desc) = &project_config.description {
        println!("Description: {}", desc);
    }
    println!(
        "Boards: {}",
        project_config
            .get_boards()
            .iter()
            .map(|b| b.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!(
        "Vector DB Engine: {}",
        project_config.vectordb.engine_name()
    );
    println!();

    // Initialize database
    let db = match Box::<dyn crate::vectordb::VectorDB>::try_from(&project_config) {
        Ok(db) => db,
        Err(_) => {
            println!("No indexed data found. Run 'trellis project index' to index cards.");
            return Ok(());
        }
    };

    // Gather all collections: board collections + configured documentation collections
    #[derive(Tabled)]
    struct CollectionStatus {
        #[tabled(rename = "Status")]
        status_icon: String,
        #[tabled(rename = "Collection")]
        name: String,
        #[tabled(rename = "Type")]
        content_type: String,
        #[tabled(rename = "Items")]
        items: String,
        #[tabled(rename = "Dimension")]
        dimension: String,
        #[tabled(rename = "Embedding")]
        embedding: String,
    }

    let mut collection_rows = Vec::new();
    let mut needs_reindex = false;

    // Check each board's collection
    for board in project_config.get_boards() {
        let collection_name = ProjectConfigManager::board_collection_name(&board.id);

        if db.collection_exists(&collection_name)? {
            if let Some(info) = db.collection_info(&collection_name)? {
                let current_hash = project_config.calculate_default_hash();
                let hash_matches = info.embedding_config_hash == current_hash;
                let collection_needs_reindex = info.needs_reindex || !hash_matches;

                if collection_needs_reindex {
                    needs_reindex = true;
                }

                collection_rows.push(CollectionStatus {
                    status_icon: if collection_needs_reindex {
                        "⚠️".to_string()
                    } else {
                        "✓".to_string()
                    },
                    name: format!("{} ({})", board.name, collection_name),
                    content_type: "Trello".to_string(),
                    items: info.points_count.to_string(),
                    dimension: info.dimension.to_string(),
                    embedding: format!(
                        "{:?}/{}",
                        project_config.embedding.provider_type(),
                        project_config.embedding.model_name()
                    ),
                });
            }
        } else {
            needs_reindex = true;
            collection_rows.push(CollectionStatus {
                status_icon: "⚠️".to_string(),
                name: format!("{} ({})", board.name, collection_name),
                content_type: "Trello".to_string(),
                items: "-".to_string(),
                dimension: "-".to_string(),
                embedding: format!(
                    "{:?}/{}",
                    project_config.embedding.provider_type(),
                    project_config.embedding.model_name()
                ),
            });
        }
    }

    // Check documentation collections
    for collection in &project_config.collections {
        if collection.content_type != ContentType::Documentation {
            continue;
        }

        let embedding_config = project_config.get_collection_embedding(collection)?;

        if db.collection_exists(&collection.name)? {
            if let Some(info) = db.collection_info(&collection.name)? {
                let current_hash = project_config.calculate_collection_hash(collection)?;
                let hash_matches = info.embedding_config_hash == current_hash;
                let collection_needs_reindex = info.needs_reindex || !hash_matches;

                if collection_needs_reindex {
                    needs_reindex = true;
                }

                collection_rows.push(CollectionStatus {
                    status_icon: if collection_needs_reindex {
                        "⚠️".to_string()
                    } else {
                        "✓".to_string()
                    },
                    name: collection.name.clone(),
                    content_type: "Documentation".to_string(),
                    items: info.points_count.to_string(),
                    dimension: info.dimension.to_string(),
                    embedding: format!(
                        "{:?}/{}",
                        embedding_config.provider_type(),
                        embedding_config.model_name()
                    ),
                });
            }
        } else {
            needs_reindex = true;
            collection_rows.push(CollectionStatus {
                status_icon: "⚠️".to_string(),
                name: collection.name.clone(),
                content_type: "Documentation".to_string(),
                items: "-".to_string(),
                dimension: "-".to_string(),
                embedding: format!(
                    "{:?}/{}",
                    embedding_config.provider_type(),
                    embedding_config.model_name()
                ),
            });
        }
    }

    if collection_rows.is_empty() {
        println!("No collections configured.");
        return Ok(());
    }

    println!("Collections:");
    println!();
    let table = Table::new(&collection_rows).to_string();
    println!("{}", table);

    if needs_reindex {
        println!();
        println!("Run 'trellis project index' to update collections marked with ⚠️");
    }

    Ok(())
}

pub async fn handle_project_roadmap(
    config: &AppConfig,
    format: &OutputFormat,
    output: Option<&str>,
) -> Result<()> {
    // Generate roadmap using shared logic
    let result =
        crate::roadmap::generate_roadmap(&config.consumer_key, &config.consumer_secret).await?;

    // Format output based on requested format
    let output_str = match format {
        OutputFormat::Table => {
            // Table format not supported for roadmap, fall back to YAML
            eprintln!("Note: Table format is not supported for roadmap output, using YAML.");
            serde_yaml::to_string(&result.roadmap)?
        }
        OutputFormat::Json => serde_json::to_string_pretty(&result.roadmap)?,
        OutputFormat::Yaml => serde_yaml::to_string(&result.roadmap)?,
    };

    // Write to file or stdout
    if let Some(path) = output {
        fs::write(path, &output_str)?;
        println!("Roadmap written to: {}", path);
    } else {
        println!("{}", output_str);
    }

    // Print stats to stderr so they don't interfere with piped output
    eprintln!();
    eprintln!(
        "Stats: {} cards total ({} initiatives, {} epics, {} features, {} tasks, {} chores, {} docs, {} uncategorized)",
        result.stats.total_cards,
        result.stats.initiatives,
        result.stats.epics,
        result.stats.features,
        result.stats.tasks,
        result.stats.chores,
        result.stats.docs,
        result.stats.uncategorized
    );

    Ok(())
}
