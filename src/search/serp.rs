use super::{filters, normalize_highlight};
use crate::{
    Result,
    config::SearchConfig,
    error::AppError,
    models::{SearchCategory, SearchQueryRequest, SearchResult},
};
use serde::{Deserialize, Serialize};
#[derive(Serialize)]
pub(super) struct SerpPayload {
    q: String,
    num: u32,
    #[serde(rename = "type")]
    result_type: &'static str,
}
#[derive(Deserialize)]
struct Response {
    code: u16,
    data: Option<Vec<Entry>>,
    message: Option<String>,
}
#[derive(Deserialize)]
struct Entry {
    title: Option<String>,
    url: String,
    description: Option<String>,
    content: Option<String>,
}
pub(super) fn payload(config: &SearchConfig, request: &SearchQueryRequest) -> Result<SerpPayload> {
    if config.num_results > 20 {
        return Err(AppError::client("Jina supports at most 20 search results."));
    }
    let q = filters::since(request.recency)?.map_or_else(
        || request.q.clone(),
        |since| format!("{} after:{}", request.q, since.date_naive()),
    );
    Ok(SerpPayload {
        q,
        num: config.num_results,
        result_type: if matches!(request.category, Some(SearchCategory::News)) {
            "news"
        } else {
            "web"
        },
    })
}
pub(super) fn decode(body: &[u8], include_highlights: bool) -> Result<Vec<SearchResult>> {
    let response: Response = sonic_rs::from_slice(body)
        .map_err(|error| AppError::upstream(format!("Jina returned malformed JSON: {error}")))?;
    if response.code != 200 {
        return Err(AppError::upstream(format!(
            "Jina returned code {}: {}",
            response.code,
            response
                .message
                .as_deref()
                .unwrap_or("No error details provided"),
        )));
    }
    let entries = response
        .data
        .ok_or_else(|| AppError::upstream("Jina search response is missing data."))?;
    Ok(entries
        .into_iter()
        .map(|entry| SearchResult {
            title: entry.title,
            date: None,
            url: entry.url,
            highlight: if include_highlights {
                normalize_highlight(
                    &entry
                        .description
                        .filter(|text| !text.is_empty())
                        .or(entry.content)
                        .unwrap_or_default(),
                )
            } else {
                String::new()
            },
        })
        .collect())
}
