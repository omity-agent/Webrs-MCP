use crate::{
    Result,
    config::AppConfig,
    error::AppError,
    net::SecureHttpClient,
    provider::{Credentials, backoff},
};
use reqwest::header::HeaderValue;
use serde::Deserialize;
use url::Url;
#[derive(Deserialize)]
struct Response {
    content: String,
    truncated: Option<bool>,
}
pub(super) async fn read(
    http: &SecureHttpClient,
    config: &AppConfig,
    url: &str,
    credentials: &Credentials,
) -> Result<String> {
    let settings = &config.fetch.keenable;
    let base = if credentials.api_key().is_some() {
        &settings.endpoint
    } else {
        &settings.public_endpoint
    };
    let mut endpoint = Url::parse(base)
        .map_err(|error| AppError::config(format!("Invalid Keenable fetch endpoint: {error}")))?;
    endpoint
        .query_pairs_mut()
        .append_pair("url", url)
        .append_pair("max_chars", &settings.max_chars.to_string())
        .append_pair("live", if settings.live { "true" } else { "false" });
    let mut headers = credentials.headers()?;
    headers.insert(
        "x-keenable-title",
        HeaderValue::from_str(&config.keenable.app_title)
            .map_err(|error| AppError::config(format!("keenable.app_title: {error}")))?,
    );
    let body = backoff::send(
        || {
            http.get_api(
                endpoint.as_str(),
                headers.clone(),
                config.http.timeout_seconds,
            )
        },
        config.http.timeout_seconds,
        config.keenable.max_retries,
        "fetch",
    )
    .await?;
    let response: Response = sonic_rs::from_slice(&body).map_err(|error| {
        AppError::upstream(format!("Keenable Fetch returned malformed JSON: {error}"))
    })?;
    if response.truncated == Some(true) {
        return Err(AppError::upstream(format!(
            "Keenable truncated {url}; increase fetch.keenable.max_chars to retrieve the full page.",
        )));
    }
    Ok(response.content)
}
