use crate::{Result, config::ChunkingConfig, error::AppError};
use core::num::NonZeroUsize;
use num_traits::ToPrimitive as _;
use tiktoken::CoreBpe;
mod partition;
mod snippets;
#[derive(Clone, Debug)]
pub struct TextChunk {
    pub index: usize,
    pub content: String,
}
#[derive(Clone)]
pub struct TokenChunker {
    encoder: &'static CoreBpe,
    chunk_tokens: usize,
    max_concurrent_tasks: NonZeroUsize,
    overlap_tokens: usize,
}
impl TokenChunker {
    #[inline]
    pub fn new(config: &ChunkingConfig) -> Result<Self> {
        let encoder = tiktoken::get_encoding(&config.tokenizer)
            .ok_or_else(|| AppError::config(format!("unknown tokenizer: {}", config.tokenizer)))?;
        let max_concurrent_tasks = NonZeroUsize::new(config.max_concurrent_tasks)
            .ok_or_else(|| AppError::config("chunking.max_concurrent_tasks must be positive"))?;
        Ok(Self {
            encoder,
            chunk_tokens: config.chunk_tokens,
            max_concurrent_tasks,
            overlap_tokens: overlap_tokens(config)?,
        })
    }
    #[inline]
    #[must_use]
    pub const fn max_concurrent_tasks(&self) -> usize {
        self.max_concurrent_tasks.get()
    }
    #[inline]
    #[must_use]
    pub fn count_tokens(&self, text: &str) -> usize {
        self.encoder.count(text)
    }
}
fn overlap_tokens(config: &ChunkingConfig) -> Result<usize> {
    let chunk_tokens = config
        .chunk_tokens
        .to_f64()
        .ok_or_else(|| AppError::config("chunking.chunk_tokens is too large"))?;
    (chunk_tokens * config.overlap_ratio)
        .floor()
        .to_usize()
        .ok_or_else(|| AppError::config("chunking.overlap_ratio produced too many tokens"))
}
