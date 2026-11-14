use crate::{
    Result,
    config::AppConfig,
    error::AppError,
    net::SecureHttpClient,
    provider::{Credentials, Provider},
};
use alloc::sync::Arc;
use serde::Serialize;
mod response;
use response::{extract_markdowns, service_error};
#[derive(Clone)]
pub struct TinyFishFetchClient {
    config: Arc<AppConfig>,
    http: SecureHttpClient,
}
#[derive(Serialize)]
struct TinyFishPayload<'request> {
    urls: Vec<&'request str>,
    format: &'request str,
    per_url_timeout_ms: u64,
}
impl TinyFishFetchClient {
    #[inline]
    #[must_use]
    pub const fn new(config: Arc<AppConfig>, http: SecureHttpClient) -> Self {
        Self { config, http }
    }
    #[expect(
        clippy::missing_inline_in_public_items,
        reason = "TinyFish reads perform async HTTP I/O and are not inline candidates."
    )]
    pub async fn read_markdown(&self, url: &str, api_key: &str) -> Result<String> {
        let urls = [url.to_owned()];
        self.read_markdown_many(&urls, api_key)
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| AppError::internal("TinyFish batch response was empty"))?
    }
    #[expect(
        clippy::missing_inline_in_public_items,
        reason = "TinyFish batch reads perform async HTTP I/O and are not inline candidates."
    )]
    pub async fn read_markdown_many(
        &self,
        urls: &[String],
        api_key: &str,
    ) -> Result<Vec<Result<String>>> {
        super::results::batches(urls, self.config.tinyfish.max_urls_per_request, |batch| {
            self.request_batch(batch, api_key)
        })
        .await
    }
    async fn request_batch(&self, urls: &[String], api_key: &str) -> Result<Vec<Result<String>>> {
        let headers = Credentials::new(Provider::Tinyfish, Some(api_key.to_owned())).headers()?;
        let payload = TinyFishPayload {
            urls: urls.iter().map(String::as_str).collect(),
            format: &self.config.tinyfish.format,
            per_url_timeout_ms: self.config.tinyfish.per_url_timeout_ms,
        };
        let response = self
            .http
            .post_json(
                &self.config.tinyfish.endpoint,
                headers,
                &payload,
                self.config.http.timeout_seconds,
            )
            .await?;
        if !response.status.is_success() {
            return Err(service_error(response.status.as_u16(), &response.body));
        }
        extract_markdowns(urls, &response.body)
    }
}
