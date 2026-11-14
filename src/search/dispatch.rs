use super::{SearchCredentials, exa, instant, keenable, octen, serp};
use crate::{
    Result,
    config::{AppConfig, KeenableConfig, SearchConfig},
    error::AppError,
    models::{SearchQueryRequest, SearchResult},
    net::SecureHttpClient,
    provider::{Provider, backoff},
    warnings::Warnings,
};
use bytes::Bytes;
use futures::future::try_join_all;
use reqwest::header::{HeaderMap, HeaderValue};
use serde::Serialize;
#[derive(Clone)]
pub struct SearchClient {
    config: SearchConfig,
    keenable: KeenableConfig,
    timeout_seconds: f64,
    http: SecureHttpClient,
}
pub struct SearchBatch {
    pub groups: Vec<Vec<SearchResult>>,
    pub warnings: Warnings,
}
impl SearchClient {
    #[inline]
    #[must_use]
    pub fn new(config: &AppConfig, http: SecureHttpClient) -> Self {
        Self {
            config: config.search.clone(),
            keenable: config.keenable.clone(),
            timeout_seconds: config.http.timeout_seconds,
            http,
        }
    }
    pub async fn search_many(
        &self,
        requests: &[SearchQueryRequest],
        credentials: &SearchCredentials,
        include_highlights: bool,
    ) -> Result<SearchBatch> {
        let headers = self.headers(credentials, include_highlights)?;
        let pending = requests.iter().map(|request| {
            self.search_one(request, credentials, headers.clone(), include_highlights)
        });
        let responses = try_join_all(pending).await?;
        let mut batch = SearchBatch {
            groups: Vec::with_capacity(responses.len()),
            warnings: Warnings::new(),
        };
        for (index, (results, warnings)) in responses.into_iter().enumerate() {
            batch.groups.push(results);
            batch.warnings.extend(
                warnings
                    .into_iter()
                    .map(|warning| format!("requests[{index}]: {warning}")),
            );
        }
        Ok(batch)
    }
    fn headers(
        &self,
        credentials: &SearchCredentials,
        include_highlights: bool,
    ) -> Result<HeaderMap> {
        let mut headers = credentials.headers()?;
        if credentials.provider() == Provider::Keenable {
            let title = HeaderValue::from_str(&self.keenable.app_title)
                .map_err(|error| AppError::config(format!("keenable.app_title: {error}")))?;
            headers.insert("x-keenable-title", title);
        }
        if include_highlights && credentials.provider() == Provider::Exa {
            let beta = HeaderValue::from_str(&self.config.exa.dynamic_highlights_beta).map_err(
                |error| AppError::config(format!("search.exa.dynamic_highlights_beta: {error}")),
            )?;
            headers.insert("exa-beta", beta);
        }
        Ok(headers)
    }
    async fn search_one(
        &self,
        request: &SearchQueryRequest,
        credentials: &SearchCredentials,
        headers: HeaderMap,
        include_highlights: bool,
    ) -> Result<(Vec<SearchResult>, Warnings)> {
        match credentials.provider() {
            Provider::Exa => {
                let payload = exa::payload(&self.config, request, include_highlights)?;
                let body = self
                    .send(&self.config.exa.endpoint, headers, &payload, "Exa")
                    .await?;
                Ok((exa::decode(&body)?, Warnings::new()))
            }
            Provider::Octen => {
                let payload = octen::payload(&self.config, request, include_highlights)?;
                let body = self
                    .send(&self.config.octen.endpoint, headers, &payload, "Octen")
                    .await?;
                octen::decode(&body)
            }
            Provider::Keenable => {
                let payload = keenable::payload(&self.config, request)?;
                let config = &self.config.keenable;
                let endpoint = if credentials.api_key().is_some() {
                    &config.endpoint
                } else {
                    &config.public_endpoint
                };
                let body = backoff::send(
                    || {
                        self.http.post_json(
                            endpoint,
                            headers.clone(),
                            &payload,
                            self.timeout_seconds,
                        )
                    },
                    self.timeout_seconds,
                    self.keenable.max_retries,
                    "search",
                )
                .await?;
                Ok((keenable::decode(&body)?, Warnings::new()))
            }
            Provider::Jina => {
                let payload = serp::payload(&self.config, request)?;
                let mut request_headers = headers;
                if !include_highlights {
                    request_headers
                        .insert("x-respond-with", HeaderValue::from_static("no-content"));
                }
                let body = self
                    .send(
                        &self.config.jina.endpoint,
                        request_headers,
                        &payload,
                        "Jina",
                    )
                    .await?;
                Ok((serp::decode(&body, include_highlights)?, Warnings::new()))
            }
            Provider::Tinyfish => {
                instant::search(
                    &self.http,
                    &self.config,
                    request,
                    headers,
                    self.timeout_seconds,
                    include_highlights,
                )
                .await
            }
        }
        .map(|(results, mut warnings)| {
            if let Some(category) = request.category.as_ref()
                && !credentials.provider().accepts_category(category)
            {
                warnings.push(format!(
                    "{} does not support category '{}'; the filter was ignored.",
                    credentials.provider_name(),
                    category.as_str(),
                ));
            }
            (results, warnings)
        })
    }
    async fn send<Payload>(
        &self,
        endpoint: &str,
        headers: HeaderMap,
        payload: &Payload,
        provider: &str,
    ) -> Result<Bytes>
    where
        Payload: Serialize + Sync,
    {
        let response = self
            .http
            .post_json_checked(endpoint, headers, payload, self.timeout_seconds, provider)
            .await?;
        Ok(response.body)
    }
}
