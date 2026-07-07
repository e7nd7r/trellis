// Example: Integrating embeddings with vector database
// This demonstrates how to use the embeddings engine with the vector database
// to create a semantic search system.

use color_eyre::Result;
use serde_json::json;

// This example would be run with:
// cargo run --example embeddings_vectordb_integration

fn main() -> Result<()> {
    println!("Embeddings + Vector Database Integration Example");
    println!("=================================================\n");

    // Note: This is a demonstration of the API.
    // Actual execution requires the vector database to be fully set up.

    example_with_fastembed()?;
    example_with_ollama()?;
    example_with_voyage()?;

    Ok(())
}

fn example_with_fastembed() -> Result<()> {
    println!("1. FastEmbed + Vector Database");
    println!("-------------------------------");

    // In a real implementation, you would:
    /*
    use embeddings::{Embedder, FastEmbedBackend, ProviderConfig, FastEmbedConfig, FastEmbedModel};
    use vectordb::{SqliteBackend, VectorDB, Point, Query, Distance};

    // Create embedder
    let embed_config = ProviderConfig::FastEmbed(FastEmbedConfig {
        model: FastEmbedModel::BGESmallENV15Q,
        show_download_progress: true,
        cache_dir: None,
    });
    let backend = FastEmbedBackend::new(embed_config)?;
    let embedder = Embedder::new(backend);

    println!("Using {} model with {} dimensions",
        embedder.info().model,
        embedder.dimension()
    );

    // Create vector database
    let mut db = SqliteBackend::new("semantic_search.db")?;
    db.create_collection("documents", embedder.dimension(), Distance::Cosine)?;

    // Sample documents
    let documents = vec![
        ("doc_1", "Rust is a systems programming language focused on safety and performance"),
        ("doc_2", "Python is a high-level programming language known for its simplicity"),
        ("doc_3", "Vector databases enable semantic search using embeddings"),
        ("doc_4", "Machine learning models can understand natural language semantics"),
    ];

    // Embed and store all documents
    println!("\nStoring documents...");
    for (id, text) in &documents {
        let embedding = embedder.embed(text)?;
        let point = Point::with_payload(
            id,
            embedding,
            json!({"text": text}),
        );
        db.upsert_point("documents", point)?;
        println!("  ✓ Stored: {}", id);
    }

    // Perform semantic search
    let query_text = "programming language features";
    println!("\nSearching for: '{}'", query_text);

    let query_embedding = embedder.embed(query_text)?;
    let results = db.search("documents", &Query::new(query_embedding, 3))?;

    println!("\nTop 3 results:");
    for (i, result) in results.iter().enumerate() {
        println!("  {}. Score: {:.4}", i + 1, result.score);
        println!("     Text: {}", result.point.payload.as_ref().unwrap()["text"]);
    }
    */

    println!("  (FastEmbed backend would download model and generate embeddings locally)");
    println!("  Advantages: Free, private, no network after initial download\n");

    Ok(())
}

fn example_with_ollama() -> Result<()> {
    println!("2. Ollama + Vector Database");
    println!("---------------------------");

    // In a real implementation:
    /*
    use embeddings::{Embedder, OllamaBackend, ProviderConfig, OllamaConfig};
    use std::time::Duration;

    let config = ProviderConfig::Ollama(OllamaConfig {
        base_url: "http://localhost:11434".to_string(),
        model: "mxbai-embed-large".to_string(),
        timeout: Duration::from_secs(30),
    });

    let backend = OllamaBackend::new(config)?;
    let embedder = Embedder::new(backend);

    // Check if Ollama is running
    if !embedder.health_check()? {
        println!("⚠ Ollama server not running. Start with: ollama serve");
        return Ok(());
    }

    println!("✓ Ollama server is running");
    println!("Using {} model with {} dimensions",
        embedder.info().model,
        embedder.dimension()
    );

    // Same vector DB integration as FastEmbed example...
    */

    println!("  (Ollama backend would connect to local Ollama server)");
    println!("  Advantages: Self-hosted, GPU acceleration, flexible model choice\n");

    Ok(())
}

fn example_with_voyage() -> Result<()> {
    println!("3. Voyage AI + Vector Database");
    println!("------------------------------");

    // In a real implementation:
    /*
    use embeddings::{Embedder, VoyageBackend, ProviderConfig, VoyageConfig};

    let api_key = std::env::var("VOYAGE_API_KEY")
        .expect("VOYAGE_API_KEY environment variable not set");

    let config = ProviderConfig::Voyage(VoyageConfig {
        api_key,
        model: "voyage-2".to_string(),
        base_url: None,
    });

    let backend = VoyageBackend::new(config)?;
    let embedder = Embedder::new(backend);

    println!("Using {} model with {} dimensions",
        embedder.info().model,
        embedder.dimension()
    );

    // Batch embedding for better API efficiency
    let texts: Vec<&str> = documents.iter().map(|(_, text)| *text).collect();
    let embeddings = embedder.embed_batch(&texts)?;

    println!("Generated {} embeddings in one batch call", embeddings.len());

    // Store in vector database...
    */

    println!("  (Voyage AI backend would make API calls to Voyage's cloud service)");
    println!("  Advantages: High quality, Anthropic recommended, batch support\n");

    Ok(())
}
