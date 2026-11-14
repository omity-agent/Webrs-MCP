use crate::{
    Result,
    error::AppError,
    net::{FetchResponse, SecureHttpClient},
};
use bytes::Bytes;
use core::time::Duration;
use reqwest::{
    StatusCode,
    header::{HeaderMap, RETRY_AFTER},
};
use serde::{Deserialize, Serialize};
use tokio::time::{sleep, timeout};
#[derive(Deserialize)]
struct Failure {
    error: String,
    code: Option<String>,
    message: Option<String>,
    fix: Option<String>,
    request_id: Option<String>,
}
pub(super) async fn send<Payload>(
    http: &SecureHttpClient,
    endpoint: &str,
    headers: HeaderMap,
    payload: &Payload,
    timeout_seconds: f64,
    max_retries: u32,
) -> Result<Bytes>
where
    Payload: Serialize + Sync,
{
    let budget = Duration::try_from_secs_f64(timeout_seconds)
        .map_err(|error| AppError::config(format!("HTTP timeout is invalid: {error}")))?;
    timeout(budget, async {
        let mut retries = 0;
        loop {
            let response = http
                .post_json(endpoint, headers.clone(), payload, timeout_seconds)
                .await?;
            if response.status.is_success() {
                return Ok(response.body);
            }
            if response.status != StatusCode::TOO_MANY_REQUESTS || retries == max_retries {
                return Err(failure(&response));
            }
            let retry_after = response.headers.get(RETRY_AFTER).ok_or_else(|| {
                AppError::upstream(format!(
                    "{} Missing Retry-After header; automatic retry stopped.",
                    failure(&response)
                ))
            })?;
            let seconds = retry_after
                .to_str()
                .map_err(|error| {
                    AppError::upstream(format!("Keenable returned invalid Retry-After: {error}"))
                })?
                .parse::<u64>()
                .map_err(|error| {
                    AppError::upstream(format!("Keenable returned invalid Retry-After: {error}"))
                })?;
            retries += 1;
            tracing::warn!(
                retries,
                seconds,
                "Keenable rate limit reached; waiting before retry"
            );
            sleep(Duration::from_secs(seconds)).await;
        }
    })
    .await
    .map_err(|_elapsed| {
        AppError::upstream("Keenable search timed out, including rate-limit waits. Retry later.")
    })?
}
fn failure(response: &FetchResponse) -> AppError {
    let details = match sonic_rs::from_slice::<Failure>(&response.body) {
        Ok(error) => [
            Some(error.error),
            error.code,
            error.message,
            error.fix,
            error.request_id.map(|id| format!("request_id: {id}")),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("; "),
        Err(error) => format!("Malformed error JSON: {error}"),
    };
    let action = if response.status == StatusCode::PAYMENT_REQUIRED {
        " Add credits before retrying."
    } else {
        ""
    };
    AppError::upstream(format!(
        "Keenable returned HTTP {}.{action} {details}",
        response.status.as_u16()
    ))
}
