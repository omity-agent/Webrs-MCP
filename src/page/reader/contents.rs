use super::results::ordered;
use crate::{
    Result, config::AppConfig, error::AppError, net::SecureHttpClient, provider::Credentials,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Payload<'request> {
    urls: &'request [String],
    text: bool,
    max_age_hours: i32,
    livecrawl_timeout: u32,
}
#[derive(Deserialize)]
struct Response {
    results: Vec<Entry>,
    statuses: Vec<Outcome>,
}
#[derive(Deserialize)]
struct Entry {
    id: String,
    text: Option<String>,
}
#[derive(Deserialize)]
struct Outcome {
    id: String,
    status: String,
    error: Option<Failure>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Failure {
    tag: String,
    http_status_code: Option<u16>,
}
pub(super) async fn read(
    http: &SecureHttpClient,
    config: &AppConfig,
    urls: &[String],
    credentials: &Credentials,
) -> Result<Vec<Result<String>>> {
    let settings = &config.fetch.exa;
    let payload = Payload {
        urls,
        text: true,
        max_age_hours: settings.max_age_hours,
        livecrawl_timeout: settings.livecrawl_timeout,
    };
    let response = http
        .post_json_checked(
            &settings.endpoint,
            credentials.headers()?,
            &payload,
            config.http.timeout_seconds,
            "Exa Contents",
        )
        .await?;
    let decoded: Response = sonic_rs::from_slice(&response.body).map_err(|error| {
        AppError::upstream(format!("Exa Contents returned malformed JSON: {error}"))
    })?;
    let mut texts = HashMap::new();
    for entry in decoded.results {
        if texts.insert(entry.id, entry.text).is_some() {
            return Err(AppError::upstream(
                "Exa Contents returned duplicate document IDs.",
            ));
        }
    }
    let entries = decoded.statuses.into_iter().map(|status| {
        let result = match status.status.as_str() {
            "success" => texts.remove(&status.id).flatten().ok_or_else(|| {
                AppError::upstream(format!("Exa Contents returned no text for {}.", status.id))
            }),
            "error" => Err(AppError::upstream(format!(
                "Exa could not fetch {}: {}.",
                status.id,
                status.error.map_or_else(
                    || "No error details provided".to_owned(),
                    |error| match error.http_status_code {
                        Some(code) => format!("{} (HTTP {code})", error.tag),
                        None => error.tag,
                    }
                ),
            ))),
            other => Err(AppError::upstream(format!(
                "Exa Contents returned unknown status: {other}."
            ))),
        };
        (status.id, result)
    });
    ordered(urls, entries, "Exa Contents")
}
