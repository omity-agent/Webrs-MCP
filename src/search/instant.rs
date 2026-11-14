use super::{filters, normalize_highlight, operators::QueryFilters};
use crate::{
    Result,
    config::SearchConfig,
    error::{AppError, http_service_error},
    models::{SearchCategory, SearchQueryRequest, SearchResult},
    net::SecureHttpClient,
    warnings::Warnings,
};
use reqwest::header::HeaderMap;
use serde::Deserialize;
use url::Url;
#[derive(Deserialize)]
struct Response {
    results: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    title: Option<String>,
    url: String,
    snippet: Option<String>,
    date: Option<String>,
}
pub(super) async fn search(
    http: &SecureHttpClient,
    config: &SearchConfig,
    request: &SearchQueryRequest,
    headers: HeaderMap,
    timeout_seconds: f64,
    include_highlights: bool,
) -> Result<(Vec<SearchResult>, Warnings)> {
    let extracted = QueryFilters::parse(&request.q)?;
    let parsed = if extracted
        .include
        .iter()
        .chain(&extracted.exclude)
        .all(|domain| filters::host_only(domain))
    {
        extracted
    } else {
        QueryFilters::plain(&request.q)
    };
    let mut warnings = Warnings::new();
    let domain_type = match request.category {
        Some(SearchCategory::News) => "news",
        Some(SearchCategory::ResearchPaper) => "research_paper",
        None | Some(_) => "web",
    };
    let mut endpoint = Url::parse(&config.tinyfish.endpoint)
        .map_err(|error| AppError::config(format!("search.tinyfish.endpoint: {error}")))?;
    {
        let mut pairs = endpoint.query_pairs_mut();
        pairs
            .append_pair("query", &parsed.query)
            .append_pair("domain_type", domain_type);
        if !parsed.include.is_empty() {
            pairs.append_pair("include_domains", &parsed.include.join(","));
        }
        if !parsed.exclude.is_empty() {
            pairs.append_pair("exclude_domains", &parsed.exclude.join(","));
        }
        if domain_type == "research_paper" && request.recency.is_some() {
            warnings.push(
                "TinyFish research paper search does not support recency; the filter was ignored.",
            );
        } else if let Some(since) = filters::since(request.recency)? {
            pairs.append_pair("after_date", &since.date_naive().to_string());
        }
    }
    let response = http
        .get_api(endpoint.as_str(), headers, timeout_seconds)
        .await?;
    if !response.status.is_success() {
        return Err(http_service_error(
            "TinyFish Search",
            response.status.as_u16(),
        ));
    }
    let payload: Response = sonic_rs::from_slice(&response.body).map_err(|error| {
        AppError::upstream(format!("TinyFish Search returned malformed JSON: {error}"))
    })?;
    let count = usize::try_from(config.num_results)
        .map_err(|error| AppError::config(format!("search.num_results: {error}")))?;
    let results = payload
        .results
        .into_iter()
        .take(count)
        .map(|entry| SearchResult {
            title: entry.title,
            date: entry.date,
            url: entry.url,
            highlight: if include_highlights {
                normalize_highlight(entry.snippet.as_deref().unwrap_or_default())
            } else {
                String::new()
            },
        })
        .collect();
    Ok((results, warnings))
}
