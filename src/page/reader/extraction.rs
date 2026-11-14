use super::results::ordered;
use crate::{
    Result, config::AppConfig, error::AppError, net::SecureHttpClient, provider::Credentials,
};
use serde::{Deserialize, Serialize};
#[derive(Serialize)]
struct Payload<'request> {
    urls: &'request [String],
    mode: &'request str,
    format: &'request str,
    max_age_seconds: u32,
    timeout: u32,
}
#[derive(Deserialize)]
struct Response {
    code: i64,
    msg: String,
    data: Option<Data>,
}
#[derive(Deserialize)]
struct Data {
    results: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    url: String,
    status: String,
    full_content: Option<String>,
    error_message: Option<String>,
}
pub(super) async fn read(
    http: &SecureHttpClient,
    config: &AppConfig,
    urls: &[String],
    credentials: &Credentials,
) -> Result<Vec<Result<String>>> {
    let settings = &config.fetch.octen;
    let payload = Payload {
        urls,
        mode: &settings.mode,
        format: &settings.format,
        max_age_seconds: settings.max_age_seconds,
        timeout: settings.timeout_seconds,
    };
    let response = http
        .post_json_checked(
            &settings.endpoint,
            credentials.headers()?,
            &payload,
            config.http.timeout_seconds,
            "Octen Extract",
        )
        .await?;
    let decoded: Response = sonic_rs::from_slice(&response.body).map_err(|error| {
        AppError::upstream(format!("Octen Extract returned malformed JSON: {error}"))
    })?;
    if decoded.code != 0 {
        return Err(AppError::upstream(format!(
            "Octen Extract returned code {}: {}",
            decoded.code, decoded.msg
        )));
    }
    let data = decoded
        .data
        .ok_or_else(|| AppError::upstream("Octen Extract success response is missing data."))?;
    let entries = data.results.into_iter().map(|entry| {
        let result = match entry.status.as_str() {
            "success" => entry.full_content.ok_or_else(|| {
                AppError::upstream(format!(
                    "Octen Extract returned no content for {}.",
                    entry.url
                ))
            }),
            "failed" => Err(AppError::upstream(format!(
                "Octen could not fetch {}: {}.",
                entry.url,
                entry
                    .error_message
                    .as_deref()
                    .unwrap_or("No error details provided")
            ))),
            other => Err(AppError::upstream(format!(
                "Octen Extract returned unknown status: {other}."
            ))),
        };
        (entry.url, result)
    });
    ordered(urls, entries, "Octen Extract")
}
