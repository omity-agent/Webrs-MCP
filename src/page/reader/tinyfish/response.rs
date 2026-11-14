use super::super::results::ordered;
use crate::{Result, error::AppError, error::http_service_error};
use serde::Deserialize;
#[derive(Deserialize)]
struct TinyFishResponse {
    results: Vec<TinyFishResult>,
    errors: Vec<TinyFishPageError>,
}
#[derive(Deserialize)]
struct TinyFishResult {
    url: String,
    text: String,
}
#[derive(Deserialize)]
struct TinyFishPageError {
    url: String,
    error: String,
    status: Option<u16>,
}
#[derive(Deserialize)]
struct TinyFishServiceError {
    error: TinyFishServiceErrorDetails,
    request_id: Option<String>,
}
#[derive(Deserialize)]
struct TinyFishServiceErrorDetails {
    code: String,
    message: String,
}
pub(super) fn extract_markdowns(urls: &[String], body: &[u8]) -> Result<Vec<Result<String>>> {
    let payload = sonic_rs::from_slice::<TinyFishResponse>(body).map_err(|error| {
        AppError::upstream(format!(
            "TinyFish returned an unsupported response: {error}"
        ))
    })?;
    let results = payload
        .results
        .into_iter()
        .map(|result| (result.url, Ok(result.text)));
    let errors = payload
        .errors
        .into_iter()
        .map(|error| (error.url.clone(), Err(page_error(&error))));
    ordered(urls, results.chain(errors), "TinyFish")
}
pub(super) fn service_error(status: u16, body: &[u8]) -> AppError {
    let Ok(payload) = sonic_rs::from_slice::<TinyFishServiceError>(body) else {
        return http_service_error("TinyFish", status);
    };
    let request_id = payload
        .request_id
        .map_or_else(String::new, |value| format!(" Request ID: {value}."));
    let message = format!(
        "TinyFish returned HTTP {status}: {}: {}.{request_id}",
        payload.error.code,
        payload.error.message.trim_end_matches('.')
    );
    if status >= 500 || status == 429 {
        AppError::upstream(message)
    } else {
        AppError::client(message)
    }
}
fn page_error(error: &TinyFishPageError) -> AppError {
    let status = error
        .status
        .map_or_else(String::new, |value| format!(" with HTTP {value}"));
    AppError::client(format!(
        "TinyFish could not fetch {}: {}{}.",
        error.url, error.error, status
    ))
}
