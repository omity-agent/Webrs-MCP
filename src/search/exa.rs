use super::{filters, normalize_highlight, operators::QueryFilters};
use crate::{
    Result,
    config::SearchConfig,
    error::AppError,
    models::{SearchCategory, SearchQueryRequest, SearchResult},
};
use serde::{Deserialize, Serialize};
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ExaPayload<'request> {
    query: String,
    #[serde(rename = "type")]
    search_type: &'request str,
    num_results: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    include_domains: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    exclude_domains: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_published_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<&'request str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    contents: Option<Contents>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Contents {
    highlights: Highlights,
    max_age_hours: i32,
    livecrawl_timeout: u32,
}
#[derive(Serialize)]
struct Highlights {
    dynamic: bool,
}
#[derive(Deserialize)]
struct Response {
    results: Vec<Entry>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    title: Option<String>,
    published_date: Option<String>,
    url: String,
    highlights: Option<Vec<String>>,
}
pub(super) fn payload<'request>(
    config: &'request SearchConfig,
    request: &'request SearchQueryRequest,
    include_highlights: bool,
) -> Result<ExaPayload<'request>> {
    let parsed = QueryFilters::parse(&request.q)?;
    if parsed.include.len() > 1200 || parsed.exclude.len() > 1200 {
        return Err(AppError::client(
            "Exa accepts at most 1200 included or excluded domains.",
        ));
    }
    Ok(ExaPayload {
        query: parsed.query,
        search_type: &config.exa.search_type,
        num_results: config.num_results,
        include_domains: (!parsed.include.is_empty()).then_some(parsed.include),
        exclude_domains: (!parsed.exclude.is_empty()).then_some(parsed.exclude),
        start_published_date: filters::since(request.recency)?
            .map(|date| date.date_naive().to_string()),
        category: request.category.as_ref().map(SearchCategory::as_str),
        contents: include_highlights.then_some(Contents {
            highlights: Highlights { dynamic: true },
            max_age_hours: config.exa.max_age_hours,
            livecrawl_timeout: config.exa.livecrawl_timeout,
        }),
    })
}
pub(super) fn decode(body: &[u8]) -> Result<Vec<SearchResult>> {
    let response: Response = sonic_rs::from_slice(body)
        .map_err(|error| AppError::upstream(format!("Exa returned malformed JSON: {error}")))?;
    Ok(response
        .results
        .into_iter()
        .map(|entry| SearchResult {
            title: entry.title,
            date: entry.published_date,
            url: entry.url,
            highlight: normalize_highlight(&entry.highlights.unwrap_or_default().join("\n")),
        })
        .collect())
}
