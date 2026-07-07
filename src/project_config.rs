use color_eyre::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

use crate::embeddings::types::{FastEmbedModel, ProviderConfig, ProviderType};
use crate::vectordb::{CollectionInfo, Distance, SqliteBackend, VectorDB};

impl TryFrom<&ProjectConfig> for Box<dyn VectorDB> {
    type Error = color_eyre::eyre::Error;

    fn try_from(config: &ProjectConfig) -> Result<Self> {
        match &config.vectordb {
            VectorDBConfig::Sqlite { .. } => {
                let db_path = config.vectordb.get_db_path(config.config_dir.as_deref())?;
                let backend = SqliteBackend::new(&db_path.to_string_lossy())?;
                Ok(Box::new(backend))
            }
            VectorDBConfig::Qdrant {
                url, api_key_env, ..
            } => {
                #[cfg(feature = "qdrant")]
                {
                    let api_key = api_key_env
                        .as_ref()
                        .and_then(|env_var| std::env::var(env_var).ok());
                    let namespace = sanitize_name(&config.name);
                    let backend = crate::vectordb::QdrantBackend::new(url, api_key, &namespace)?;
                    Ok(Box::new(backend))
                }
                #[cfg(not(feature = "qdrant"))]
                {
                    let _ = (url, api_key_env);
                    Err(color_eyre::eyre::eyre!(
                        "Qdrant support is not enabled. Rebuild with: cargo build --features qdrant"
                    ))
                }
            }
        }
    }
}

const PROJECT_CONFIG_FILE: &str = "trello-project.toml";

/// Project configuration stored in trello-project.toml
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectConfig {
    /// Name of the project
    pub name: String,

    /// Multiple boards configuration
    pub boards: Vec<BoardConfig>,

    /// Embedding configuration
    pub embedding: EmbeddingConfig,

    /// Vector database configuration
    pub vectordb: VectorDBConfig,

    /// Optional description
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    /// Optional collections for multi-collection support
    /// This field is optional for backward compatibility
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<CollectionConfig>,

    /// Timezone for date/time handling (e.g., "America/New_York", "Europe/London")
    /// Overrides user-level timezone setting
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,

    /// Directory containing the loaded `trello-project.toml`. Set by
    /// [`ProjectConfigManager::load`]; never serialized. Used to resolve
    /// relative paths (e.g. a SQLite db path) against the config file's
    /// location instead of the process working directory, so the tool works
    /// correctly from subdirectories and git worktrees.
    #[serde(skip)]
    pub config_dir: Option<PathBuf>,
}

/// Board configuration for multi-board support
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardConfig {
    /// Trello board ID
    pub id: String,

    /// Human-readable name for the board
    pub name: String,

    /// Optional description of the board's purpose
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl ProjectConfig {
    /// Get all configured boards
    pub fn get_boards(&self) -> &[BoardConfig] {
        &self.boards
    }

    /// Get a board by ID
    pub fn get_board(&self, board_id: &str) -> Option<&BoardConfig> {
        self.boards.iter().find(|b| b.id == board_id)
    }

    /// Get the first board (for backward compatibility during transition)
    /// Returns None if no boards are configured
    pub fn first_board(&self) -> Option<&BoardConfig> {
        self.boards.first()
    }

    /// Get the first board ID (for backward compatibility during transition)
    /// Panics if no boards are configured - use only when boards are required
    pub fn first_board_id(&self) -> &str {
        &self.boards[0].id
    }
}

/// Collection configuration for multi-collection support
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionConfig {
    /// Name of the collection
    pub name: String,

    /// Content type for this collection
    pub content_type: ContentType,

    /// Source directory for documentation collections (e.g., "./docs")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,

    /// Glob patterns to match files (e.g., ["**/*.md"])
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patterns: Option<Vec<String>>,

    /// Optional embedding provider override (uses ProjectConfig.embedding if None)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embedding_provider: Option<String>,

    /// Optional embedding model override (uses ProjectConfig.embedding if None)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embedding_model: Option<String>,

    /// Optional distance metric override (uses ProjectConfig.vectordb.distance if None)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance: Option<DistanceMetric>,
}

/// Content type for collections
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ContentType {
    /// Trello cards
    Trello,
    /// Documentation files
    Documentation,
    /// Custom content type
    Custom(String),
}

/// Embedding configuration options
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "lowercase")]
pub enum EmbeddingConfig {
    FastEmbed {
        model: String,
        #[serde(default = "default_show_progress")]
        show_download_progress: bool,
    },
    Ollama {
        base_url: String,
        model: String,
        #[serde(default = "default_timeout_secs")]
        timeout_secs: u64,
    },
    Voyage {
        model: String,
        api_key_env: String,
    },
}

fn default_show_progress() -> bool {
    true
}

fn default_timeout_secs() -> u64 {
    30
}

impl ProjectConfig {
    /// Get resolved embedding config for a collection
    /// If collection specifies custom embedding, use it; otherwise use default project embedding
    pub fn get_collection_embedding(
        &self,
        collection: &CollectionConfig,
    ) -> Result<EmbeddingConfig> {
        // If collection specifies custom embedding provider and model, use it
        if let (Some(provider), Some(model)) =
            (&collection.embedding_provider, &collection.embedding_model)
        {
            self.build_embedding_config(provider, model)
        } else {
            // Use default project embedding config
            Ok(self.embedding.clone())
        }
    }

    /// Build an EmbeddingConfig from provider and model strings
    fn build_embedding_config(&self, provider: &str, model: &str) -> Result<EmbeddingConfig> {
        match provider.to_lowercase().as_str() {
            "fastembed" => Ok(EmbeddingConfig::FastEmbed {
                model: model.to_string(),
                show_download_progress: true,
            }),
            "ollama" => {
                // For Ollama, we need a base_url, so we use the default project config if available
                if let EmbeddingConfig::Ollama {
                    base_url,
                    timeout_secs,
                    ..
                } = &self.embedding
                {
                    Ok(EmbeddingConfig::Ollama {
                        base_url: base_url.clone(),
                        model: model.to_string(),
                        timeout_secs: *timeout_secs,
                    })
                } else {
                    // Default Ollama base URL
                    Ok(EmbeddingConfig::Ollama {
                        base_url: "http://localhost:11434".to_string(),
                        model: model.to_string(),
                        timeout_secs: 30,
                    })
                }
            }
            "voyage" => {
                // For Voyage, we need an API key env var
                if let EmbeddingConfig::Voyage { api_key_env, .. } = &self.embedding {
                    Ok(EmbeddingConfig::Voyage {
                        model: model.to_string(),
                        api_key_env: api_key_env.clone(),
                    })
                } else {
                    // Default to VOYAGE_API_KEY
                    Ok(EmbeddingConfig::Voyage {
                        model: model.to_string(),
                        api_key_env: "VOYAGE_API_KEY".to_string(),
                    })
                }
            }
            _ => Err(color_eyre::eyre::eyre!(
                "Unknown embedding provider: {}. Supported providers: fastembed, ollama, voyage",
                provider
            )),
        }
    }

    /// Get resolved distance metric for a collection
    /// If collection specifies custom distance, use it; otherwise use default project distance
    pub fn get_collection_distance(&self, collection: &CollectionConfig) -> Distance {
        collection
            .distance
            .as_ref()
            .map(|d| d.clone().into())
            .unwrap_or_else(|| self.vectordb.distance())
    }

    /// Calculate SHA-256 hash for a collection's embedding configuration.
    /// This hash is used to detect when the embedding config changes and re-indexing is needed.
    /// The hash includes: embedding provider, model, and distance metric.
    pub fn calculate_collection_hash(&self, collection: &CollectionConfig) -> Result<String> {
        let embedding_config = self.get_collection_embedding(collection)?;
        let distance = self.get_collection_distance(collection);
        Ok(calculate_embedding_hash(&embedding_config, &distance))
    }

    /// Calculate hash for the default project embedding configuration.
    /// Used for collections that don't specify custom embedding settings.
    pub fn calculate_default_hash(&self) -> String {
        let distance = self.vectordb.distance();
        calculate_embedding_hash(&self.embedding, &distance)
    }
}

/// Calculate SHA-256 hash for an embedding configuration and distance metric.
/// Returns a hex-encoded hash string.
fn calculate_embedding_hash(config: &EmbeddingConfig, distance: &Distance) -> String {
    let mut hasher = Sha256::new();

    // Hash the embedding configuration based on provider type
    match config {
        EmbeddingConfig::FastEmbed { model, .. } => {
            hasher.update(b"fastembed:");
            hasher.update(model.as_bytes());
        }
        EmbeddingConfig::Ollama {
            base_url, model, ..
        } => {
            hasher.update(b"ollama:");
            hasher.update(base_url.as_bytes());
            hasher.update(b":");
            hasher.update(model.as_bytes());
        }
        EmbeddingConfig::Voyage { model, .. } => {
            hasher.update(b"voyage:");
            hasher.update(model.as_bytes());
        }
    }

    // Include distance metric in the hash
    hasher.update(b":distance:");
    match distance {
        Distance::Cosine => hasher.update(b"cosine"),
        Distance::Euclidean => hasher.update(b"euclidean"),
        Distance::Dot => hasher.update(b"dot"),
    }

    // Return hex-encoded hash
    format!("{:x}", hasher.finalize())
}

/// Information about a collection that has changed configuration
#[derive(Debug, Clone)]
pub struct CollectionChangeInfo {
    /// Name of the collection
    pub name: String,
    /// Old config hash stored in database
    pub old_hash: String,
    /// New config hash calculated from current config
    pub new_hash: String,
    /// Whether this is a new collection (not in database yet)
    pub is_new: bool,
}

impl CollectionChangeInfo {
    /// Create info for a collection with changed configuration
    pub fn changed(
        name: impl Into<String>,
        old_hash: impl Into<String>,
        new_hash: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            old_hash: old_hash.into(),
            new_hash: new_hash.into(),
            is_new: false,
        }
    }

    /// Create info for a new collection
    pub fn new_collection(name: impl Into<String>, hash: impl Into<String>) -> Self {
        let hash = hash.into();
        Self {
            name: name.into(),
            old_hash: String::new(),
            new_hash: hash,
            is_new: true,
        }
    }
}

/// Check for embedding configuration changes between the project config and database.
/// Returns a list of collections that need re-indexing.
///
/// For each board collection:
/// - If not in database: returns as new collection needing initial index
/// - If hash differs: returns as changed, sets needs_reindex = true in database
/// - If hash matches: no action needed
pub fn check_config_changes<DB: VectorDB + ?Sized>(
    config: &ProjectConfig,
    db: &mut DB,
) -> Result<Vec<CollectionChangeInfo>> {
    let mut changes = Vec::new();
    let current_hash = config.calculate_default_hash();

    // Check each board's collection
    for board in &config.boards {
        let collection_name = ProjectConfigManager::board_collection_name(&board.id);

        match db.collection_info(&collection_name)? {
            Some(info) => {
                if info.embedding_config_hash != current_hash {
                    // Hash changed - flag for re-indexing
                    changes.push(CollectionChangeInfo::changed(
                        &collection_name,
                        &info.embedding_config_hash,
                        &current_hash,
                    ));

                    // Update the database to flag needs_reindex
                    db.set_needs_reindex(&collection_name, true)?;
                    db.update_config_hash(&collection_name, &current_hash)?;
                }
            }
            None => {
                // New collection - needs initial indexing
                changes.push(CollectionChangeInfo::new_collection(
                    &collection_name,
                    &current_hash,
                ));
            }
        }
    }

    // Check additional documentation collections if defined
    for collection_config in &config.collections {
        let coll_hash = config.calculate_collection_hash(collection_config)?;

        match db.collection_info(&collection_config.name)? {
            Some(info) => {
                if info.embedding_config_hash != coll_hash {
                    // Hash changed - flag for re-indexing
                    changes.push(CollectionChangeInfo::changed(
                        &collection_config.name,
                        &info.embedding_config_hash,
                        &coll_hash,
                    ));

                    // Update the database to flag needs_reindex
                    db.set_needs_reindex(&collection_config.name, true)?;
                    db.update_config_hash(&collection_config.name, &coll_hash)?;
                }
            }
            None => {
                // New collection - needs initial indexing
                changes.push(CollectionChangeInfo::new_collection(
                    &collection_config.name,
                    &coll_hash,
                ));
            }
        }
    }

    Ok(changes)
}

/// Get collections that are flagged as needing re-indexing
pub fn get_collections_needing_reindex<DB: VectorDB + ?Sized>(
    db: &DB,
) -> Result<Vec<CollectionInfo>> {
    let collections = db.list_collections()?;
    let mut needing_reindex = Vec::new();

    for name in collections {
        if let Some(info) = db.collection_info(&name)?
            && info.needs_reindex
        {
            needing_reindex.push(info);
        }
    }

    Ok(needing_reindex)
}

impl EmbeddingConfig {
    /// Convert to ProviderConfig for use with embedding engine
    pub fn to_provider_config(&self) -> Result<ProviderConfig> {
        match self {
            EmbeddingConfig::FastEmbed {
                model,
                show_download_progress,
            } => {
                let fastembed_model = parse_fastembed_model(model)?;
                Ok(ProviderConfig::FastEmbed(
                    crate::embeddings::FastEmbedConfig {
                        model: fastembed_model,
                        show_download_progress: *show_download_progress,
                        cache_dir: None,
                    },
                ))
            }
            EmbeddingConfig::Ollama {
                base_url,
                model,
                timeout_secs,
            } => Ok(ProviderConfig::Ollama(crate::embeddings::OllamaConfig {
                base_url: base_url.clone(),
                model: model.clone(),
                timeout: std::time::Duration::from_secs(*timeout_secs),
            })),
            EmbeddingConfig::Voyage { model, api_key_env } => {
                let api_key = std::env::var(api_key_env).map_err(|_| {
                    color_eyre::eyre::eyre!(
                        "Environment variable '{}' not found for Voyage API key",
                        api_key_env
                    )
                })?;
                Ok(ProviderConfig::Voyage(crate::embeddings::VoyageConfig {
                    api_key,
                    model: model.clone(),
                    base_url: None,
                }))
            }
        }
    }

    pub fn provider_type(&self) -> ProviderType {
        match self {
            EmbeddingConfig::FastEmbed { .. } => ProviderType::Local,
            EmbeddingConfig::Ollama { .. } => ProviderType::SelfHosted,
            EmbeddingConfig::Voyage { .. } => ProviderType::Cloud,
        }
    }

    pub fn model_name(&self) -> &str {
        match self {
            EmbeddingConfig::FastEmbed { model, .. } => model,
            EmbeddingConfig::Ollama { model, .. } => model,
            EmbeddingConfig::Voyage { model, .. } => model,
        }
    }
}

/// Vector database configuration options
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "engine", rename_all = "lowercase")]
pub enum VectorDBConfig {
    Sqlite {
        path: String,
        #[serde(default = "default_distance")]
        distance: DistanceMetric,
    },
    Qdrant {
        url: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        api_key_env: Option<String>,
        #[serde(default = "default_distance")]
        distance: DistanceMetric,
    },
}

/// Distance metric configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DistanceMetric {
    Cosine,
    Euclidean,
    Dot,
}

fn default_distance() -> DistanceMetric {
    DistanceMetric::Cosine
}

impl From<DistanceMetric> for Distance {
    fn from(metric: DistanceMetric) -> Self {
        match metric {
            DistanceMetric::Cosine => Distance::Cosine,
            DistanceMetric::Euclidean => Distance::Euclidean,
            DistanceMetric::Dot => Distance::Dot,
        }
    }
}

impl VectorDBConfig {
    /// Get the resolved database path (SQLite only).
    ///
    /// A relative `path` is resolved against `base_dir` (the directory of the
    /// loaded `trello-project.toml`) when provided, so the db location is stable
    /// regardless of the process working directory (subdirectories, git
    /// worktrees). Falls back to the current directory only when `base_dir` is
    /// unknown (e.g. a `ProjectConfig` built without going through `load`).
    pub fn get_db_path(&self, base_dir: Option<&Path>) -> Result<PathBuf> {
        match self {
            VectorDBConfig::Sqlite { path, .. } => {
                if Path::new(path).is_absolute() {
                    Ok(PathBuf::from(path))
                } else {
                    let base = match base_dir {
                        Some(dir) => dir.to_path_buf(),
                        None => std::env::current_dir()?,
                    };
                    Ok(base.join(path))
                }
            }
            VectorDBConfig::Qdrant { .. } => Err(color_eyre::eyre::eyre!(
                "Qdrant backend does not use a local database path"
            )),
        }
    }

    /// Get the distance metric
    pub fn distance(&self) -> Distance {
        match self {
            VectorDBConfig::Sqlite { distance, .. } | VectorDBConfig::Qdrant { distance, .. } => {
                (*distance).clone().into()
            }
        }
    }

    /// Get a user-friendly description of the engine
    pub fn engine_name(&self) -> &'static str {
        match self {
            VectorDBConfig::Sqlite { .. } => "SQLite (sqlite-vec)",
            VectorDBConfig::Qdrant { .. } => "Qdrant",
        }
    }
}

/// Parse FastEmbed model string to enum
fn parse_fastembed_model(model: &str) -> Result<FastEmbedModel> {
    match model.to_lowercase().as_str() {
        "bge-small-en-v1.5" => Ok(FastEmbedModel::BGESmallENV15),
        "bge-small-en-v1.5-q" => Ok(FastEmbedModel::BGESmallENV15Q),
        "bge-base-en-v1.5" => Ok(FastEmbedModel::BGEBaseENV15),
        "bge-base-en-v1.5-q" => Ok(FastEmbedModel::BGEBaseENV15Q),
        "bge-large-en-v1.5" => Ok(FastEmbedModel::BGELargeENV15),
        "all-minilm-l6-v2" => Ok(FastEmbedModel::AllMiniLML6V2),
        "all-minilm-l12-v2" => Ok(FastEmbedModel::AllMiniLML12V2),
        "nomic-embed-text-v1" => Ok(FastEmbedModel::NomicEmbedTextV1),
        "nomic-embed-text-v1.5" => Ok(FastEmbedModel::NomicEmbedTextV15),
        "multilingual-e5-large" => Ok(FastEmbedModel::MultilingualE5Large),
        _ => Err(color_eyre::eyre::eyre!(
            "Unknown FastEmbed model: {}. Available models: bge-small-en-v1.5, bge-small-en-v1.5-q, bge-base-en-v1.5, bge-base-en-v1.5-q, bge-large-en-v1.5, all-minilm-l6-v2, all-minilm-l12-v2, nomic-embed-text-v1, nomic-embed-text-v1.5, multilingual-e5-large",
            model
        )),
    }
}

pub struct ProjectConfigManager {
    config_path: PathBuf,
}

impl ProjectConfigManager {
    /// Create a new manager, discovering the project config by walking up from
    /// the current directory.
    ///
    /// This finds `trello-project.toml` whether invoked from the project root, a
    /// subdirectory, or a git worktree (the worktree root holds the committed
    /// config). If none is found upward, falls back to the current directory so
    /// the existing "not found" error/behaviour is preserved.
    pub fn new() -> Result<Self> {
        let start = std::env::current_dir()?;
        let config_path =
            Self::discover_config(&start).unwrap_or_else(|| start.join(PROJECT_CONFIG_FILE));
        Ok(Self { config_path })
    }

    /// Walk up the directory tree from `start` looking for `trello-project.toml`.
    fn discover_config(start: &Path) -> Option<PathBuf> {
        let mut dir: Option<&Path> = Some(start);
        while let Some(d) = dir {
            let candidate = d.join(PROJECT_CONFIG_FILE);
            if candidate.is_file() {
                return Some(candidate);
            }
            dir = d.parent();
        }
        None
    }

    /// Create a manager with a specific directory
    pub fn with_dir(dir: impl AsRef<Path>) -> Result<Self> {
        let config_path = dir.as_ref().join(PROJECT_CONFIG_FILE);
        Ok(Self { config_path })
    }

    /// Load project configuration
    pub fn load(&self) -> Result<ProjectConfig> {
        if !self.config_path.exists() {
            return Err(color_eyre::eyre::eyre!(
                "Project configuration not found at: {}\n\nCreate a {} file with your project settings.",
                self.config_path.display(),
                PROJECT_CONFIG_FILE
            ));
        }

        let content = std::fs::read_to_string(&self.config_path)?;
        let mut config: ProjectConfig = toml::from_str(&content)?;
        config.config_dir = self.config_path.parent().map(Path::to_path_buf);
        Ok(config)
    }

    /// Save project configuration
    pub fn save(&self, config: &ProjectConfig) -> Result<()> {
        let content = toml::to_string_pretty(config)?;
        std::fs::write(&self.config_path, content)?;
        Ok(())
    }

    /// Check if config exists
    pub fn exists(&self) -> bool {
        self.config_path.exists()
    }

    /// Get config file path
    pub fn config_path(&self) -> &Path {
        &self.config_path
    }

    /// Get the collection name for a specific board
    /// Returns the collection name in the format "board_{board_id}"
    pub fn board_collection_name(board_id: &str) -> String {
        format!("board_{}", board_id)
    }

    /// Get the collection name for this project (deprecated, use board_collection_name instead)
    #[deprecated(note = "Use board_collection_name instead for per-board collections")]
    pub fn collection_name(config: &ProjectConfig) -> String {
        format!("project_{}", sanitize_name(&config.name))
    }
}

/// Sanitize project name for use in collection names
fn sanitize_name(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vectordb::SqliteBackend;

    #[test]
    fn test_sanitize_name() {
        assert_eq!(sanitize_name("My Project"), "my_project");
        assert_eq!(sanitize_name("Project-123"), "project_123");
        assert_eq!(sanitize_name("UPPERCASE"), "uppercase");
    }

    fn test_board() -> BoardConfig {
        BoardConfig {
            id: "abc123".to_string(),
            name: "Test Board".to_string(),
            description: None,
        }
    }

    #[test]
    fn test_board_collection_name() {
        assert_eq!(
            ProjectConfigManager::board_collection_name("abc123def456"),
            "board_abc123def456"
        );
        assert_eq!(
            ProjectConfigManager::board_collection_name("692d0e2fbbb6b18c34fe2491"),
            "board_692d0e2fbbb6b18c34fe2491"
        );
    }

    #[test]
    #[allow(deprecated)]
    fn test_collection_name_deprecated() {
        let config = ProjectConfig {
            config_dir: None,
            name: "Test Project".to_string(),
            boards: vec![test_board()],
            embedding: EmbeddingConfig::FastEmbed {
                model: "bge-small-en-v1.5-q".to_string(),
                show_download_progress: true,
            },
            vectordb: VectorDBConfig::Sqlite {
                path: "test.db".to_string(),
                distance: DistanceMetric::Cosine,
            },
            description: None,
            collections: vec![],
            timezone: None,
        };

        assert_eq!(
            ProjectConfigManager::collection_name(&config),
            "project_test_project"
        );
    }

    #[test]
    fn test_parse_fastembed_model() {
        assert!(matches!(
            parse_fastembed_model("bge-small-en-v1.5"),
            Ok(FastEmbedModel::BGESmallENV15)
        ));
        assert!(matches!(
            parse_fastembed_model("BGE-SMALL-EN-V1.5-Q"),
            Ok(FastEmbedModel::BGESmallENV15Q)
        ));
        assert!(parse_fastembed_model("invalid-model").is_err());
    }

    #[test]
    fn test_deserialize_fastembed_config() {
        let toml = r#"
name = "My Project"
description = "Test project"

[[boards]]
id = "abc123"
name = "Development"

[embedding]
provider = "fastembed"
model = "bge-small-en-v1.5-q"
show_download_progress = false

[vectordb]
engine = "sqlite"
path = ".trello-vectors.db"
distance = "cosine"
"#;

        let config: ProjectConfig = toml::from_str(toml).unwrap();
        assert_eq!(config.name, "My Project");
        assert_eq!(config.boards.len(), 1);
        assert_eq!(config.boards[0].id, "abc123");
        assert_eq!(config.boards[0].name, "Development");
        assert!(matches!(
            config.embedding,
            EmbeddingConfig::FastEmbed { .. }
        ));
        assert!(matches!(config.vectordb, VectorDBConfig::Sqlite { .. }));
    }

    #[test]
    fn test_deserialize_ollama_config() {
        let toml = r#"
name = "My Project"

[[boards]]
id = "abc123"
name = "Dev Board"

[embedding]
provider = "ollama"
base_url = "http://localhost:11434"
model = "mxbai-embed-large"
timeout_secs = 60

[vectordb]
engine = "sqlite"
path = "vectors.db"
"#;

        let config: ProjectConfig = toml::from_str(toml).unwrap();
        assert!(matches!(config.embedding, EmbeddingConfig::Ollama { .. }));
        if let EmbeddingConfig::Ollama { timeout_secs, .. } = config.embedding {
            assert_eq!(timeout_secs, 60);
        }
    }

    #[test]
    fn test_deserialize_voyage_config() {
        let toml = r#"
name = "My Project"

[[boards]]
id = "abc123"
name = "Dev Board"

[embedding]
provider = "voyage"
model = "voyage-2"
api_key_env = "VOYAGE_API_KEY"

[vectordb]
engine = "sqlite"
path = "vectors.db"
"#;

        let config: ProjectConfig = toml::from_str(toml).unwrap();
        assert!(matches!(config.embedding, EmbeddingConfig::Voyage { .. }));
    }

    #[test]
    fn test_distance_metric_conversion() {
        let metric = DistanceMetric::Cosine;
        let distance: Distance = metric.into();
        assert!(matches!(distance, Distance::Cosine));

        let metric = DistanceMetric::Euclidean;
        let distance: Distance = metric.into();
        assert!(matches!(distance, Distance::Euclidean));

        let metric = DistanceMetric::Dot;
        let distance: Distance = metric.into();
        assert!(matches!(distance, Distance::Dot));
    }

    #[test]
    fn test_vectordb_default_distance() {
        let toml = r#"
name = "Test"

[[boards]]
id = "123"
name = "Test Board"

[embedding]
provider = "fastembed"
model = "bge-small-en-v1.5"

[vectordb]
engine = "sqlite"
path = "test.db"
"#;

        let config: ProjectConfig = toml::from_str(toml).unwrap();
        match config.vectordb {
            VectorDBConfig::Sqlite { distance, .. } => {
                assert!(matches!(distance, DistanceMetric::Cosine));
            }
            _ => panic!("Expected Sqlite config"),
        }
    }

    #[test]
    fn test_config_without_collections() {
        // Test that config files without collections field still work
        let toml = r#"
name = "My Project"

[[boards]]
id = "abc123"
name = "Dev Board"

[embedding]
provider = "fastembed"
model = "bge-small-en-v1.5-q"

[vectordb]
engine = "sqlite"
path = "test.db"
"#;

        let config: ProjectConfig = toml::from_str(toml).unwrap();
        assert_eq!(config.name, "My Project");
        assert_eq!(config.collections.len(), 0);
    }

    #[test]
    fn test_collections_with_defaults() {
        let toml = r#"
name = "My Project"

[[boards]]
id = "abc123"
name = "Dev Board"

[embedding]
provider = "fastembed"
model = "bge-small-en-v1.5-q"

[vectordb]
engine = "sqlite"
path = "test.db"

[[collections]]
name = "trello-cards"
content_type = "trello"

[[collections]]
name = "documentation"
content_type = "documentation"
source = "docs/"
patterns = ["**/*.md"]
"#;

        let config: ProjectConfig = toml::from_str(toml).unwrap();
        assert_eq!(config.collections.len(), 2);
        assert_eq!(config.collections[0].name, "trello-cards");
        assert_eq!(config.collections[0].content_type, ContentType::Trello);
        assert_eq!(config.collections[1].name, "documentation");
        assert_eq!(
            config.collections[1].content_type,
            ContentType::Documentation
        );
        assert_eq!(config.collections[1].source, Some("docs/".to_string()));
        assert_eq!(
            config.collections[1].patterns,
            Some(vec!["**/*.md".to_string()])
        );
    }

    #[test]
    fn test_collection_with_custom_embedding() {
        let toml = r#"
name = "My Project"

[[boards]]
id = "abc123"
name = "Dev Board"

[embedding]
provider = "fastembed"
model = "bge-small-en-v1.5-q"

[vectordb]
engine = "sqlite"
path = "test.db"

[[collections]]
name = "documentation"
content_type = "documentation"
source = "docs/"
embedding_provider = "fastembed"
embedding_model = "bge-base-en-v1.5"
distance = "cosine"
"#;

        let config: ProjectConfig = toml::from_str(toml).unwrap();
        assert_eq!(config.collections.len(), 1);

        let collection = &config.collections[0];
        assert_eq!(collection.embedding_provider, Some("fastembed".to_string()));
        assert_eq!(
            collection.embedding_model,
            Some("bge-base-en-v1.5".to_string())
        );
        assert!(matches!(collection.distance, Some(DistanceMetric::Cosine)));
    }

    #[test]
    fn test_get_collection_embedding_default() {
        let config = ProjectConfig {
            config_dir: None,
            name: "Test".to_string(),
            boards: vec![test_board()],
            embedding: EmbeddingConfig::FastEmbed {
                model: "bge-small-en-v1.5-q".to_string(),
                show_download_progress: true,
            },
            vectordb: VectorDBConfig::Sqlite {
                path: "test.db".to_string(),
                distance: DistanceMetric::Cosine,
            },
            description: None,
            collections: vec![],
            timezone: None,
        };

        let collection = CollectionConfig {
            name: "test-collection".to_string(),
            content_type: ContentType::Documentation,
            source: None,
            patterns: None,
            embedding_provider: None,
            embedding_model: None,
            distance: None,
        };

        let embedding = config.get_collection_embedding(&collection).unwrap();
        assert!(matches!(embedding, EmbeddingConfig::FastEmbed { .. }));
    }

    #[test]
    fn test_get_collection_embedding_custom() {
        let config = ProjectConfig {
            config_dir: None,
            name: "Test".to_string(),
            boards: vec![test_board()],
            embedding: EmbeddingConfig::FastEmbed {
                model: "bge-small-en-v1.5-q".to_string(),
                show_download_progress: true,
            },
            vectordb: VectorDBConfig::Sqlite {
                path: "test.db".to_string(),
                distance: DistanceMetric::Cosine,
            },
            description: None,
            collections: vec![],
            timezone: None,
        };

        let collection = CollectionConfig {
            name: "test-collection".to_string(),
            content_type: ContentType::Documentation,
            source: None,
            patterns: None,
            embedding_provider: Some("fastembed".to_string()),
            embedding_model: Some("bge-base-en-v1.5".to_string()),
            distance: None,
        };

        let embedding = config.get_collection_embedding(&collection).unwrap();
        if let EmbeddingConfig::FastEmbed { model, .. } = embedding {
            assert_eq!(model, "bge-base-en-v1.5");
        } else {
            panic!("Expected FastEmbed config");
        }
    }

    #[test]
    fn test_get_collection_distance_default() {
        let config = ProjectConfig {
            config_dir: None,
            name: "Test".to_string(),
            boards: vec![test_board()],
            embedding: EmbeddingConfig::FastEmbed {
                model: "bge-small-en-v1.5-q".to_string(),
                show_download_progress: true,
            },
            vectordb: VectorDBConfig::Sqlite {
                path: "test.db".to_string(),
                distance: DistanceMetric::Cosine,
            },
            description: None,
            collections: vec![],
            timezone: None,
        };

        let collection = CollectionConfig {
            name: "test-collection".to_string(),
            content_type: ContentType::Documentation,
            source: None,
            patterns: None,
            embedding_provider: None,
            embedding_model: None,
            distance: None,
        };

        let distance = config.get_collection_distance(&collection);
        assert!(matches!(distance, Distance::Cosine));
    }

    #[test]
    fn test_get_collection_distance_custom() {
        let config = ProjectConfig {
            config_dir: None,
            name: "Test".to_string(),
            boards: vec![test_board()],
            embedding: EmbeddingConfig::FastEmbed {
                model: "bge-small-en-v1.5-q".to_string(),
                show_download_progress: true,
            },
            vectordb: VectorDBConfig::Sqlite {
                path: "test.db".to_string(),
                distance: DistanceMetric::Cosine,
            },
            description: None,
            collections: vec![],
            timezone: None,
        };

        let collection = CollectionConfig {
            name: "test-collection".to_string(),
            content_type: ContentType::Documentation,
            source: None,
            patterns: None,
            embedding_provider: None,
            embedding_model: None,
            distance: Some(DistanceMetric::Euclidean),
        };

        let distance = config.get_collection_distance(&collection);
        assert!(matches!(distance, Distance::Euclidean));
    }

    #[test]
    fn test_hash_same_config_produces_same_hash() {
        let config1 = EmbeddingConfig::FastEmbed {
            model: "bge-small-en-v1.5".to_string(),
            show_download_progress: true,
        };
        let config2 = EmbeddingConfig::FastEmbed {
            model: "bge-small-en-v1.5".to_string(),
            show_download_progress: false, // Different, but not included in hash
        };
        let distance = Distance::Cosine;

        let hash1 = calculate_embedding_hash(&config1, &distance);
        let hash2 = calculate_embedding_hash(&config2, &distance);

        assert_eq!(hash1, hash2);
        assert_eq!(hash1.len(), 64); // SHA-256 produces 64 hex characters
    }

    #[test]
    fn test_hash_different_model_produces_different_hash() {
        let config1 = EmbeddingConfig::FastEmbed {
            model: "bge-small-en-v1.5".to_string(),
            show_download_progress: true,
        };
        let config2 = EmbeddingConfig::FastEmbed {
            model: "bge-base-en-v1.5".to_string(),
            show_download_progress: true,
        };
        let distance = Distance::Cosine;

        let hash1 = calculate_embedding_hash(&config1, &distance);
        let hash2 = calculate_embedding_hash(&config2, &distance);

        assert_ne!(hash1, hash2);
    }

    #[test]
    fn test_hash_different_provider_produces_different_hash() {
        let fastembed = EmbeddingConfig::FastEmbed {
            model: "bge-small-en-v1.5".to_string(),
            show_download_progress: true,
        };
        let voyage = EmbeddingConfig::Voyage {
            model: "voyage-2".to_string(),
            api_key_env: "VOYAGE_API_KEY".to_string(),
        };
        let distance = Distance::Cosine;

        let hash1 = calculate_embedding_hash(&fastembed, &distance);
        let hash2 = calculate_embedding_hash(&voyage, &distance);

        assert_ne!(hash1, hash2);
    }

    #[test]
    fn test_hash_different_distance_produces_different_hash() {
        let config = EmbeddingConfig::FastEmbed {
            model: "bge-small-en-v1.5".to_string(),
            show_download_progress: true,
        };

        let hash_cosine = calculate_embedding_hash(&config, &Distance::Cosine);
        let hash_euclidean = calculate_embedding_hash(&config, &Distance::Euclidean);
        let hash_dot = calculate_embedding_hash(&config, &Distance::Dot);

        assert_ne!(hash_cosine, hash_euclidean);
        assert_ne!(hash_cosine, hash_dot);
        assert_ne!(hash_euclidean, hash_dot);
    }

    #[test]
    fn test_hash_ollama_includes_base_url() {
        let config1 = EmbeddingConfig::Ollama {
            base_url: "http://localhost:11434".to_string(),
            model: "mxbai-embed-large".to_string(),
            timeout_secs: 30,
        };
        let config2 = EmbeddingConfig::Ollama {
            base_url: "http://other-host:11434".to_string(),
            model: "mxbai-embed-large".to_string(),
            timeout_secs: 30,
        };
        let distance = Distance::Cosine;

        let hash1 = calculate_embedding_hash(&config1, &distance);
        let hash2 = calculate_embedding_hash(&config2, &distance);

        // Different base URLs should produce different hashes
        assert_ne!(hash1, hash2);
    }

    #[test]
    fn test_calculate_collection_hash() {
        let config = ProjectConfig {
            config_dir: None,
            name: "Test".to_string(),
            boards: vec![test_board()],
            embedding: EmbeddingConfig::FastEmbed {
                model: "bge-small-en-v1.5".to_string(),
                show_download_progress: true,
            },
            vectordb: VectorDBConfig::Sqlite {
                path: "test.db".to_string(),
                distance: DistanceMetric::Cosine,
            },
            description: None,
            collections: vec![],
            timezone: None,
        };

        // Collection using default embedding
        let collection_default = CollectionConfig {
            name: "test-collection".to_string(),
            content_type: ContentType::Documentation,
            source: None,
            patterns: None,
            embedding_provider: None,
            embedding_model: None,
            distance: None,
        };

        // Collection with custom embedding
        let collection_custom = CollectionConfig {
            name: "test-collection".to_string(),
            content_type: ContentType::Documentation,
            source: None,
            patterns: None,
            embedding_provider: Some("fastembed".to_string()),
            embedding_model: Some("bge-base-en-v1.5".to_string()),
            distance: None,
        };

        let hash_default = config
            .calculate_collection_hash(&collection_default)
            .unwrap();
        let hash_custom = config
            .calculate_collection_hash(&collection_custom)
            .unwrap();

        // Different embedding models should produce different hashes
        assert_ne!(hash_default, hash_custom);
    }

    #[test]
    fn test_calculate_default_hash() {
        let config = ProjectConfig {
            config_dir: None,
            name: "Test".to_string(),
            boards: vec![test_board()],
            embedding: EmbeddingConfig::FastEmbed {
                model: "bge-small-en-v1.5".to_string(),
                show_download_progress: true,
            },
            vectordb: VectorDBConfig::Sqlite {
                path: "test.db".to_string(),
                distance: DistanceMetric::Cosine,
            },
            description: None,
            collections: vec![],
            timezone: None,
        };

        let hash1 = config.calculate_default_hash();
        let hash2 = config.calculate_default_hash();

        // Same config should always produce same hash
        assert_eq!(hash1, hash2);
        assert_eq!(hash1.len(), 64);
    }

    #[test]
    fn test_hash_is_stable() {
        // Test that hash is deterministic across calls
        let config = EmbeddingConfig::FastEmbed {
            model: "bge-small-en-v1.5".to_string(),
            show_download_progress: true,
        };
        let distance = Distance::Cosine;

        let hashes: Vec<String> = (0..10)
            .map(|_| calculate_embedding_hash(&config, &distance))
            .collect();

        // All hashes should be identical
        assert!(hashes.windows(2).all(|w| w[0] == w[1]));
    }

    #[test]
    fn test_collection_change_info_changed() {
        let info = CollectionChangeInfo::changed("test", "old_hash", "new_hash");
        assert_eq!(info.name, "test");
        assert_eq!(info.old_hash, "old_hash");
        assert_eq!(info.new_hash, "new_hash");
        assert!(!info.is_new);
    }

    #[test]
    fn test_collection_change_info_new() {
        let info = CollectionChangeInfo::new_collection("test", "hash123");
        assert_eq!(info.name, "test");
        assert_eq!(info.old_hash, "");
        assert_eq!(info.new_hash, "hash123");
        assert!(info.is_new);
    }

    #[test]
    fn test_check_config_changes_new_collection() {
        let config = ProjectConfig {
            config_dir: None,
            name: "Test Project".to_string(),
            boards: vec![test_board()],
            embedding: EmbeddingConfig::FastEmbed {
                model: "bge-small-en-v1.5".to_string(),
                show_download_progress: true,
            },
            vectordb: VectorDBConfig::Sqlite {
                path: ":memory:".to_string(),
                distance: DistanceMetric::Cosine,
            },
            description: None,
            collections: vec![],
            timezone: None,
        };

        let mut db = SqliteBackend::new(":memory:").unwrap();

        // Should detect that the board collection doesn't exist yet
        let changes = check_config_changes(&config, &mut db).unwrap();

        assert_eq!(changes.len(), 1);
        assert!(changes[0].is_new);
        // Board ID from test_board() is "abc123"
        assert_eq!(changes[0].name, "board_abc123");
    }

    #[test]
    fn test_check_config_changes_no_changes() {
        let config = ProjectConfig {
            config_dir: None,
            name: "Test".to_string(),
            boards: vec![test_board()],
            embedding: EmbeddingConfig::FastEmbed {
                model: "bge-small-en-v1.5".to_string(),
                show_download_progress: true,
            },
            vectordb: VectorDBConfig::Sqlite {
                path: ":memory:".to_string(),
                distance: DistanceMetric::Cosine,
            },
            description: None,
            collections: vec![],
            timezone: None,
        };

        let mut db = SqliteBackend::new(":memory:").unwrap();
        // Use board collection name instead of project collection name
        let collection_name = ProjectConfigManager::board_collection_name(&config.boards[0].id);
        let hash = config.calculate_default_hash();

        // Create collection with matching hash
        db.create_collection(&collection_name, 384, Distance::Cosine)
            .unwrap();
        db.update_config_hash(&collection_name, &hash).unwrap();

        // Should detect no changes
        let changes = check_config_changes(&config, &mut db).unwrap();
        assert_eq!(changes.len(), 0);
    }

    #[test]
    fn test_check_config_changes_hash_changed() {
        let config = ProjectConfig {
            config_dir: None,
            name: "Test".to_string(),
            boards: vec![test_board()],
            embedding: EmbeddingConfig::FastEmbed {
                model: "bge-small-en-v1.5".to_string(),
                show_download_progress: true,
            },
            vectordb: VectorDBConfig::Sqlite {
                path: ":memory:".to_string(),
                distance: DistanceMetric::Cosine,
            },
            description: None,
            collections: vec![],
            timezone: None,
        };

        let mut db = SqliteBackend::new(":memory:").unwrap();
        // Use board collection name instead of project collection name
        let collection_name = ProjectConfigManager::board_collection_name(&config.boards[0].id);

        // Create collection with different hash (simulating old config)
        db.create_collection(&collection_name, 384, Distance::Cosine)
            .unwrap();
        db.update_config_hash(&collection_name, "old_different_hash")
            .unwrap();

        // Should detect the hash change
        let changes = check_config_changes(&config, &mut db).unwrap();

        assert_eq!(changes.len(), 1);
        assert!(!changes[0].is_new);
        assert_eq!(changes[0].old_hash, "old_different_hash");
        assert_eq!(changes[0].new_hash, config.calculate_default_hash());

        // Verify needs_reindex was set in database
        let info = db.collection_info(&collection_name).unwrap().unwrap();
        assert!(info.needs_reindex);
    }

    #[test]
    fn test_check_config_changes_with_additional_collections() {
        let config = ProjectConfig {
            config_dir: None,
            name: "Test".to_string(),
            boards: vec![test_board()],
            embedding: EmbeddingConfig::FastEmbed {
                model: "bge-small-en-v1.5".to_string(),
                show_download_progress: true,
            },
            vectordb: VectorDBConfig::Sqlite {
                path: ":memory:".to_string(),
                distance: DistanceMetric::Cosine,
            },
            description: None,
            collections: vec![CollectionConfig {
                name: "documentation".to_string(),
                content_type: ContentType::Documentation,
                source: Some("docs/".to_string()),
                patterns: Some(vec!["**/*.md".to_string()]),
                embedding_provider: None,
                embedding_model: None,
                distance: None,
            }],
            timezone: None,
        };

        let mut db = SqliteBackend::new(":memory:").unwrap();

        // Should detect both new collections: board collection + documentation collection
        let changes = check_config_changes(&config, &mut db).unwrap();

        assert_eq!(changes.len(), 2);
        assert!(changes.iter().all(|c| c.is_new));
        // Board ID from test_board() is "abc123"
        assert!(changes.iter().any(|c| c.name == "board_abc123"));
        assert!(changes.iter().any(|c| c.name == "documentation"));
    }

    #[test]
    fn test_multi_board_config() {
        let toml = r#"
name = "Company Workspace"

[[boards]]
id = "board_id_1"
name = "Development"
description = "Engineering tasks"

[[boards]]
id = "board_id_2"
name = "Marketing"
description = "Marketing campaigns"

[[boards]]
id = "board_id_3"
name = "Operations"

[embedding]
provider = "fastembed"
model = "bge-small-en-v1.5-q"

[vectordb]
engine = "sqlite"
path = "test.db"
"#;

        let config: ProjectConfig = toml::from_str(toml).unwrap();
        assert_eq!(config.name, "Company Workspace");
        assert_eq!(config.boards.len(), 3);

        assert_eq!(config.boards[0].id, "board_id_1");
        assert_eq!(config.boards[0].name, "Development");
        assert_eq!(
            config.boards[0].description,
            Some("Engineering tasks".to_string())
        );

        assert_eq!(config.boards[1].id, "board_id_2");
        assert_eq!(config.boards[1].name, "Marketing");

        assert_eq!(config.boards[2].id, "board_id_3");
        assert_eq!(config.boards[2].name, "Operations");
        assert_eq!(config.boards[2].description, None);
    }

    #[test]
    fn test_check_config_changes_multi_board() {
        let config = ProjectConfig {
            config_dir: None,
            name: "Multi-Board Project".to_string(),
            boards: vec![
                BoardConfig {
                    id: "board_1".to_string(),
                    name: "Development".to_string(),
                    description: None,
                },
                BoardConfig {
                    id: "board_2".to_string(),
                    name: "Marketing".to_string(),
                    description: None,
                },
                BoardConfig {
                    id: "board_3".to_string(),
                    name: "Operations".to_string(),
                    description: None,
                },
            ],
            embedding: EmbeddingConfig::FastEmbed {
                model: "bge-small-en-v1.5".to_string(),
                show_download_progress: true,
            },
            vectordb: VectorDBConfig::Sqlite {
                path: ":memory:".to_string(),
                distance: DistanceMetric::Cosine,
            },
            description: None,
            collections: vec![],
            timezone: None,
        };

        let mut db = SqliteBackend::new(":memory:").unwrap();

        // Should detect all three board collections as new
        let changes = check_config_changes(&config, &mut db).unwrap();

        assert_eq!(changes.len(), 3);
        assert!(changes.iter().all(|c| c.is_new));
        assert!(changes.iter().any(|c| c.name == "board_board_1"));
        assert!(changes.iter().any(|c| c.name == "board_board_2"));
        assert!(changes.iter().any(|c| c.name == "board_board_3"));
    }

    #[test]
    fn test_get_db_path_resolves_relative_against_base_dir() {
        let cfg = VectorDBConfig::Sqlite {
            path: "vectors.db".to_string(),
            distance: DistanceMetric::Cosine,
        };
        let base = Path::new("/tmp/project-root");

        // Relative path resolves against the provided base dir, not the CWD.
        assert_eq!(
            cfg.get_db_path(Some(base)).unwrap(),
            PathBuf::from("/tmp/project-root/vectors.db")
        );

        // Absolute path is returned unchanged regardless of base dir.
        let abs = VectorDBConfig::Sqlite {
            path: "/var/data/vectors.db".to_string(),
            distance: DistanceMetric::Cosine,
        };
        assert_eq!(
            abs.get_db_path(Some(base)).unwrap(),
            PathBuf::from("/var/data/vectors.db")
        );

        // No base dir -> falls back to the current directory (back-compat).
        let cwd = std::env::current_dir().unwrap();
        assert_eq!(cfg.get_db_path(None).unwrap(), cwd.join("vectors.db"));
    }

    #[test]
    fn test_discover_config_walks_up_to_project_root() {
        use tempfile::TempDir;

        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::write(root.join(PROJECT_CONFIG_FILE), "name = \"x\"\n").unwrap();
        let nested = root.join("a").join("b");
        std::fs::create_dir_all(&nested).unwrap();

        // From a nested subdir (e.g. a worktree subdir), discovery walks up
        // to the project-root config rather than only checking the CWD.
        assert_eq!(
            ProjectConfigManager::discover_config(&nested).unwrap(),
            root.join(PROJECT_CONFIG_FILE)
        );

        // No config anywhere up the tree -> None (caller falls back to CWD).
        let empty = TempDir::new().unwrap();
        assert!(ProjectConfigManager::discover_config(empty.path()).is_none());
    }
}
