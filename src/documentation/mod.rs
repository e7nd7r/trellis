mod discovery;
mod front_matter;
mod indexing;
mod pipeline;

pub use discovery::{DiscoveryError, DiscoveryResult, discover_documents, discover_from_sources};
pub use front_matter::{
    FrontMatter, ParsedDocument, extract_title_from_content, extract_title_from_path,
    parse_document,
};
pub use indexing::{EmbeddingTextConfig, prepare_embedding_text, prepare_embedding_text_default};
pub use pipeline::{DocumentPipeline, IndexError, IndexStats, PipelineConfig, index_documents};
