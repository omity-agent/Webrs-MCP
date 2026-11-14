use super::TokenChunker;
use crate::{Result, error::AppError};
impl TokenChunker {
    #[expect(
        clippy::missing_inline_in_public_items,
        reason = "Snippet extraction performs tokenization and allocation."
    )]
    pub fn snippet_around_span(
        &self,
        text: &str,
        start: usize,
        end: usize,
        max_tokens: usize,
    ) -> Result<String> {
        let before_text = text.get(..start).ok_or_else(boundary_error)?;
        let match_text = text.get(start..end).ok_or_else(boundary_error)?;
        let after_text = text.get(end..).ok_or_else(boundary_error)?;
        let match_tokens = self.encoder.encode(match_text);
        if match_tokens.len() >= max_tokens {
            let selected = match_tokens.get(..max_tokens).ok_or_else(boundary_error)?;
            return self.decode_snippet(selected);
        }
        let before_tokens = self.encoder.encode(before_text);
        let after_tokens = self.encoder.encode(after_text);
        let remaining = max_tokens - match_tokens.len();
        #[expect(
            clippy::integer_division,
            reason = "The context budget is split evenly around the match."
        )]
        let initial_left = before_tokens.len().min(remaining / 2);
        let right_count = after_tokens.len().min(remaining - initial_left);
        let left_count = before_tokens.len().min(remaining - right_count);
        let left_start = before_tokens.len() - left_count;
        let mut selected = before_tokens
            .get(left_start..)
            .ok_or_else(boundary_error)?
            .to_vec();
        selected.extend_from_slice(&match_tokens);
        selected.extend_from_slice(after_tokens.get(..right_count).ok_or_else(boundary_error)?);
        self.decode_snippet(&selected)
    }
    fn decode_snippet(&self, tokens: &[u32]) -> Result<String> {
        let bytes = self.encoder.decode(tokens);
        let mut fragments = bytes
            .utf8_chunks()
            .filter(|chunk| !chunk.valid().is_empty());
        let complete = fragments.next().map_or("", |chunk| chunk.valid());
        if fragments.next().is_some() {
            return Err(AppError::internal(
                "Tokenizer produced invalid UTF-8 inside a snippet.",
            ));
        }
        Ok(complete.to_owned())
    }
}
fn boundary_error() -> AppError {
    AppError::internal("snippet range was outside the source text or tokenizer output")
}
