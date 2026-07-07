use serde::Serialize;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone)]
pub enum ProviderConfig {
    FastEmbed(FastEmbedConfig),
    Ollama(OllamaConfig),
    Voyage(VoyageConfig),
    OpenAI(OpenAIConfig),
}

#[derive(Debug, Clone)]
pub struct FastEmbedConfig {
    pub model: FastEmbedModel,
    pub show_download_progress: bool,
    pub cache_dir: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct OllamaConfig {
    pub base_url: String,
    pub model: String,
    pub timeout: Duration,
}

#[derive(Debug, Clone)]
pub struct VoyageConfig {
    pub api_key: String,
    pub model: String,
    pub base_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct OpenAIConfig {
    pub api_key: String,
    pub model: String,
    pub base_url: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub enum FastEmbedModel {
    // BAAI BGE series
    BGESmallENV15,
    BGESmallENV15Q,
    BGEBaseENV15,
    BGEBaseENV15Q,
    BGELargeENV15,

    // Sentence Transformers
    AllMiniLML6V2,
    AllMiniLML12V2,

    // Nomic
    NomicEmbedTextV1,
    NomicEmbedTextV15,

    // Multilingual
    MultilingualE5Large,
}

impl FastEmbedModel {
    pub fn dimension(&self) -> usize {
        match self {
            Self::BGESmallENV15 | Self::BGESmallENV15Q => 384,
            Self::AllMiniLML6V2 | Self::AllMiniLML12V2 => 384,
            Self::BGEBaseENV15 | Self::BGEBaseENV15Q => 768,
            Self::NomicEmbedTextV1 | Self::NomicEmbedTextV15 => 768,
            Self::BGELargeENV15 | Self::MultilingualE5Large => 1024,
        }
    }

    pub fn to_fastembed_model(&self) -> fastembed::EmbeddingModel {
        match self {
            Self::BGESmallENV15 => fastembed::EmbeddingModel::BGESmallENV15,
            Self::BGESmallENV15Q => fastembed::EmbeddingModel::BGESmallENV15Q,
            Self::BGEBaseENV15 => fastembed::EmbeddingModel::BGEBaseENV15,
            Self::BGEBaseENV15Q => fastembed::EmbeddingModel::BGEBaseENV15Q,
            Self::BGELargeENV15 => fastembed::EmbeddingModel::BGELargeENV15,
            Self::AllMiniLML6V2 => fastembed::EmbeddingModel::AllMiniLML6V2,
            Self::AllMiniLML12V2 => fastembed::EmbeddingModel::AllMiniLML12V2,
            Self::NomicEmbedTextV1 => fastembed::EmbeddingModel::NomicEmbedTextV1,
            Self::NomicEmbedTextV15 => fastembed::EmbeddingModel::NomicEmbedTextV15,
            Self::MultilingualE5Large => fastembed::EmbeddingModel::MultilingualE5Large,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::BGESmallENV15 => "BGE-Small-EN-V1.5",
            Self::BGESmallENV15Q => "BGE-Small-EN-V1.5-Q",
            Self::BGEBaseENV15 => "BGE-Base-EN-V1.5",
            Self::BGEBaseENV15Q => "BGE-Base-EN-V1.5-Q",
            Self::BGELargeENV15 => "BGE-Large-EN-V1.5",
            Self::AllMiniLML6V2 => "All-MiniLM-L6-V2",
            Self::AllMiniLML12V2 => "All-MiniLM-L12-V2",
            Self::NomicEmbedTextV1 => "Nomic-Embed-Text-V1",
            Self::NomicEmbedTextV15 => "Nomic-Embed-Text-V1.5",
            Self::MultilingualE5Large => "Multilingual-E5-Large",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProviderInfo {
    pub name: String,
    pub model: String,
    pub dimension: usize,
    pub provider_type: ProviderType,
    pub max_batch_size: Option<usize>,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub enum ProviderType {
    Local,
    SelfHosted,
    Cloud,
}

impl std::fmt::Display for ProviderType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Local => write!(f, "Local"),
            Self::SelfHosted => write!(f, "Self-Hosted"),
            Self::Cloud => write!(f, "Cloud"),
        }
    }
}
