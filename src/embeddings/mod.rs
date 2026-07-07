pub mod fastembed;
pub mod ollama;
pub mod types;
pub mod voyage;

pub use types::{
    FastEmbedConfig, FastEmbedModel, OllamaConfig, OpenAIConfig, ProviderConfig, ProviderInfo,
    ProviderType, VoyageConfig,
};

use color_eyre::Result;

pub trait EmbeddingProvider: Send + Sync {
    fn new(config: ProviderConfig) -> Result<Self>
    where
        Self: Sized;

    fn dimension(&self) -> usize;

    fn embed(&self, text: &str) -> Result<Vec<f32>>;

    fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        texts.iter().map(|text| self.embed(text)).collect()
    }

    fn info(&self) -> ProviderInfo;

    fn health_check(&self) -> Result<bool>;
}

pub struct Embedder<P: EmbeddingProvider> {
    provider: P,
}

impl<P: EmbeddingProvider> Embedder<P> {
    pub fn new(provider: P) -> Self {
        Self { provider }
    }

    pub fn embed(&self, text: &str) -> Result<Vec<f32>> {
        self.provider.embed(text)
    }

    pub fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        self.provider.embed_batch(texts)
    }

    pub fn dimension(&self) -> usize {
        self.provider.dimension()
    }

    pub fn info(&self) -> ProviderInfo {
        self.provider.info()
    }

    pub fn health_check(&self) -> Result<bool> {
        self.provider.health_check()
    }
}

impl<P: EmbeddingProvider> EmbeddingProvider for Embedder<P> {
    fn new(_config: ProviderConfig) -> Result<Self>
    where
        Self: Sized,
    {
        unimplemented!("Use Embedder::new(provider) instead")
    }

    fn dimension(&self) -> usize {
        self.provider.dimension()
    }

    fn embed(&self, text: &str) -> Result<Vec<f32>> {
        self.provider.embed(text)
    }

    fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        self.provider.embed_batch(texts)
    }

    fn info(&self) -> ProviderInfo {
        self.provider.info()
    }

    fn health_check(&self) -> Result<bool> {
        self.provider.health_check()
    }
}
