use super::{TextChunk, TokenChunker};
use crate::{Result, error::AppError};
impl TokenChunker {
    #[expect(
        clippy::missing_inline_in_public_items,
        reason = "Splitting text allocates chunks and decodes token ranges."
    )]
    pub fn split(&self, text: &str) -> Result<Vec<TextChunk>> {
        let tokens = self.encoder.encode(text);
        if tokens.len() <= self.chunk_tokens {
            return Ok(vec![TextChunk {
                index: 0,
                content: text.to_owned(),
            }]);
        }
        let mut chunks = Vec::new();
        let mut start = 0;
        while start < tokens.len() {
            let limit = tokens.len().min(start.saturating_add(self.chunk_tokens));
            let window = tokens.get(start..limit).ok_or_else(range_error)?;
            let (content, consumed) = self.complete_prefix(window)?;
            let end = start + consumed;
            chunks.push(TextChunk {
                index: chunks.len(),
                content,
            });
            if end == tokens.len() {
                break;
            }
            let overlap_start = end.saturating_sub(self.overlap_tokens).max(start + 1);
            start = self.overlap_boundary(&tokens, overlap_start, end)?;
        }
        Ok(chunks)
    }
    fn complete_prefix(&self, tokens: &[u32]) -> Result<(String, usize)> {
        for end in (1..=tokens.len()).rev() {
            let prefix = tokens.get(..end).ok_or_else(range_error)?;
            match self.encoder.decode_to_string(prefix) {
                Ok(content) => return Ok((content, end)),
                Err(error) if error.utf8_error().error_len().is_none() => {}
                Err(error) => {
                    return Err(AppError::internal(format!("token decode failed: {error}")));
                }
            }
        }
        Err(AppError::config(
            "chunking.chunk_tokens is too small to fit a complete character.",
        ))
    }
    fn overlap_boundary(&self, tokens: &[u32], start: usize, end: usize) -> Result<usize> {
        for boundary in start..=end {
            let overlap = tokens.get(boundary..end).ok_or_else(range_error)?;
            if core::str::from_utf8(&self.encoder.decode(overlap)).is_ok() {
                return Ok(boundary);
            }
        }
        Err(range_error())
    }
}
fn range_error() -> AppError {
    AppError::internal("token chunk range was outside tokenizer output")
}
