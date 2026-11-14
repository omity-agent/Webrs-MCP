use crate::{
    Result,
    config::AppConfig,
    direct::{arxiv::Converter, sites::learn::markdown_body},
    error::AppError,
    net::SecureHttpClient,
    page::reader::{PageReader, ReaderCredentials},
    warnings::Warnings,
};
use alloc::sync::Arc;
mod attempt;
mod batch;
mod targets;
#[derive(Clone, Debug)]
pub struct PageContent {
    pub url: String,
    pub source: PageSource,
    pub markdown: Arc<str>,
    pub warnings: Warnings,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[expect(
    clippy::exhaustive_enums,
    reason = "Page sources are closed because callers branch on the configured readers."
)]
pub enum PageSource {
    Direct,
    Reader,
}
#[derive(Clone)]
pub struct PageFetcher {
    config: Arc<AppConfig>,
    http: SecureHttpClient,
    reader: PageReader,
    arxiv: Converter,
}
impl PageFetcher {
    #[inline]
    #[must_use]
    pub fn new(config: Arc<AppConfig>, http: SecureHttpClient) -> Self {
        let reader = PageReader::new(Arc::clone(&config), http.clone());
        let arxiv = Converter::new(&config.arxiv);
        Self {
            config,
            http,
            reader,
            arxiv,
        }
    }
    #[expect(
        clippy::missing_inline_in_public_items,
        reason = "Page fetching performs async network I/O and is not an inline candidate."
    )]
    pub async fn fetch(
        &self,
        url: &str,
        credentials: Option<&ReaderCredentials>,
    ) -> Result<PageContent> {
        self.fetch_many_partial(&[url.to_owned()], credentials)
            .await
            .into_iter()
            .next()
            .ok_or_else(|| AppError::internal("single page fetch result was missing"))?
    }
    fn page_content(
        &self,
        url: &str,
        source_url: &str,
        source: PageSource,
        markdown: &str,
    ) -> Result<PageContent> {
        let body = markdown_body(source_url, markdown, &self.config.direct_fetch)?;
        Ok(PageContent {
            url: url.to_owned(),
            source,
            markdown: body.into(),
            warnings: Warnings::new(),
        })
    }
    fn missing_reader_credentials_error() -> AppError {
        AppError::client(
            "Direct fetching did not produce content and no remote fetch provider was configured.",
        )
    }
}
