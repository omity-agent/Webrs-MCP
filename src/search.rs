mod dispatch;
mod exa;
mod filters;
mod instant;
mod keenable;
mod octen;
mod operators;
mod serp;
pub type SearchBatch = dispatch::SearchBatch;
pub type SearchClient = dispatch::SearchClient;
pub type SearchCredentials = crate::provider::Credentials;
fn normalize_highlight(highlight: &str) -> String {
    let mut normalized = String::with_capacity(highlight.len());
    let mut consecutive_line_feeds: u8 = 0;
    for character in highlight.chars() {
        if character == '\n' {
            if consecutive_line_feeds < 2 {
                consecutive_line_feeds += 1;
                normalized.push(character);
            }
        } else {
            consecutive_line_feeds = 0;
            normalized.push(character);
        }
    }
    normalized
}
