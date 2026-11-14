use crate::{
    Result, config::AppConfig, error::AppError, net::SecureHttpClient, provider::Provider,
};
use alloc::sync::Arc;
use futures::future::join_all;
mod contents;
mod extraction;
mod indexed;
pub mod jina;
pub(crate) mod results;
pub mod tinyfish;
use jina::JinaReaderClient;
use tinyfish::TinyFishFetchClient;
pub type ReaderCredentials = crate::provider::Credentials;
#[derive(Clone)]
pub struct PageReader {
    config: Arc<AppConfig>,
    http: SecureHttpClient,
    jina: JinaReaderClient,
    tinyfish: TinyFishFetchClient,
}
impl PageReader {
    #[inline]
    #[must_use]
    pub fn new(config: Arc<AppConfig>, http: SecureHttpClient) -> Self {
        Self {
            jina: JinaReaderClient::new(Arc::clone(&config), http.clone()),
            tinyfish: TinyFishFetchClient::new(Arc::clone(&config), http.clone()),
            config,
            http,
        }
    }
    #[expect(
        clippy::missing_inline_in_public_items,
        reason = "Remote reader calls perform async HTTP I/O and are not inline candidates."
    )]
    pub async fn read_markdown(
        &self,
        url: &str,
        credentials: &ReaderCredentials,
    ) -> Result<String> {
        self.read_markdown_many(&[url.to_owned()], credentials)
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| AppError::internal("Reader returned no result for a single URL."))?
    }
    #[expect(
        clippy::missing_inline_in_public_items,
        reason = "Batch reader calls perform async HTTP I/O and are not inline candidates."
    )]
    pub async fn read_markdown_many(
        &self,
        urls: &[String],
        credentials: &ReaderCredentials,
    ) -> Result<Vec<Result<String>>> {
        match credentials.provider() {
            Provider::Jina => {
                let api_key = credentials.require_api_key()?;
                let reads = urls.iter().map(|url| self.jina.read_markdown(url, api_key));
                Ok(join_all(reads).await)
            }
            Provider::Tinyfish => {
                self.tinyfish
                    .read_markdown_many(urls, credentials.require_api_key()?)
                    .await
            }
            Provider::Keenable => Ok(join_all(
                urls.iter()
                    .map(|url| indexed::read(&self.http, &self.config, url, credentials)),
            )
            .await),
            Provider::Exa => {
                results::batches(urls, self.config.fetch.exa.max_urls_per_request, |batch| {
                    contents::read(&self.http, &self.config, batch, credentials)
                })
                .await
            }
            Provider::Octen => {
                results::batches(
                    urls,
                    self.config.fetch.octen.max_urls_per_request,
                    |batch| extraction::read(&self.http, &self.config, batch, credentials),
                )
                .await
            }
        }
    }
}
