use super::{filters, normalize_highlight, operators::QueryFilters};
use crate::{
    Result,
    config::SearchConfig,
    error::AppError,
    models::{SearchQueryRequest, SearchResult},
};
use chrono::SecondsFormat;
use serde::{Deserialize, Serialize};
#[derive(Serialize)]
pub(super) struct KeenablePayload<'request> {
    query: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    site: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    exclude_domains: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    published_after: Option<String>,
    max_results: u32,
    mode: &'request str,
    snippet_max_length: u32,
    disable_cards: bool,
    safety_mode: &'request str,
}
#[derive(Deserialize)]
struct Response {
    results: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    title: String,
    url: String,
    snippet: Option<String>,
    published_at: Option<String>,
}
pub(super) fn payload<'request>(
    config: &'request SearchConfig,
    request: &SearchQueryRequest,
) -> Result<KeenablePayload<'request>> {
    if !(1..=50).contains(&config.num_results) {
        return Err(AppError::client(
            "Keenable requires search.num_results between 1 and 50.",
        ));
    }
    let extracted = QueryFilters::parse(&request.q)?;
    let parsed = if extracted
        .exclude
        .iter()
        .all(|domain| filters::host_only(domain))
    {
        extracted
    } else {
        QueryFilters::plain(&request.q)
    };
    if parsed.exclude.len() > 1000 {
        return Err(AppError::client(
            "Keenable accepts at most 1000 excluded domains.",
        ));
    }
    let site = if parsed.include.len() == 1 {
        parsed.include.first().cloned()
    } else {
        None
    };
    let query = if parsed.include.len() > 1 {
        let operators = parsed
            .include
            .iter()
            .map(|domain| format!("site:{domain}"))
            .collect::<Vec<_>>()
            .join(" OR ");
        format!("({}) ({operators})", parsed.query)
    } else {
        parsed.query
    };
    Ok(KeenablePayload {
        query,
        site,
        exclude_domains: parsed.exclude,
        published_after: filters::since(request.recency)?
            .map(|date| date.to_rfc3339_opts(SecondsFormat::Secs, true)),
        max_results: config.num_results,
        mode: &config.keenable.mode,
        snippet_max_length: config.keenable.snippet_max_length,
        disable_cards: config.keenable.disable_cards,
        safety_mode: &config.keenable.safety_mode,
    })
}
pub(super) fn decode(body: &[u8]) -> Result<Vec<SearchResult>> {
    let response: Response = sonic_rs::from_slice(body).map_err(|error| {
        AppError::upstream(format!("Keenable returned malformed JSON: {error}"))
    })?;
    Ok(response
        .results
        .into_iter()
        .map(|entry| SearchResult {
            title: Some(entry.title),
            date: entry.published_at,
            url: entry.url,
            highlight: normalize_highlight(entry.snippet.as_deref().unwrap_or_default()),
        })
        .collect())
}
