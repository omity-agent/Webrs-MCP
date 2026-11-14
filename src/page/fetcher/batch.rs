use super::attempt::DirectAttempt;
use super::{PageContent, PageFetcher, PageSource};
use crate::{
    Result,
    error::AppError,
    page::reader::{ReaderCredentials, results::expand},
};
use futures::future::join_all;
use std::collections::HashMap;
impl PageFetcher {
    #[expect(
        clippy::missing_inline_in_public_items,
        reason = "Batch page fetching coordinates direct HTTP attempts and optional remote reader calls."
    )]
    pub async fn fetch_many(
        &self,
        urls: &[String],
        credentials: Option<&ReaderCredentials>,
    ) -> Result<Vec<PageContent>> {
        self.fetch_many_partial(urls, credentials)
            .await
            .into_iter()
            .collect()
    }
    #[expect(
        clippy::missing_inline_in_public_items,
        reason = "Partial batch fetching coordinates independent async work and retains per-request errors."
    )]
    pub async fn fetch_many_partial(
        &self,
        urls: &[String],
        credentials: Option<&ReaderCredentials>,
    ) -> Vec<Result<PageContent>> {
        let batch = UrlBatch::new(urls);
        let unique_results = self
            .fetch_unique_many_partial(&batch.unique, credentials)
            .await;
        batch.expand(&unique_results)
    }
    #[expect(
        clippy::pattern_type_mismatch,
        reason = "Borrowing fallback URLs avoids cloning successful pages when selecting reader requests."
    )]
    async fn fetch_unique_many_partial(
        &self,
        urls: &[String],
        credentials: Option<&ReaderCredentials>,
    ) -> Vec<Result<PageContent>> {
        let direct_pages = join_all(urls.iter().map(|url| self.fetch_direct(url))).await;
        let missing_urls = direct_pages
            .iter()
            .filter_map(|result| match result {
                Ok(DirectAttempt::Reader { url, warnings: _ }) => Some(url.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        if missing_urls.is_empty() {
            return finish_direct_pages(direct_pages);
        }
        let reader_batch = UrlBatch::new(&missing_urls);
        let reader_results = match credentials {
            Some(access) => {
                self.reader
                    .read_markdown_many(&reader_batch.unique, access)
                    .await
            }
            None => Err(Self::missing_reader_credentials_error()),
        };
        let ordered = expand(reader_batch.unique.len(), reader_results);
        merge_reader_pages(self, urls, direct_pages, reader_batch.expand(&ordered))
    }
}
fn merge_reader_pages(
    fetcher: &PageFetcher,
    urls: &[String],
    direct_pages: Vec<Result<DirectAttempt>>,
    reader_results: Vec<Result<String>>,
) -> Vec<Result<PageContent>> {
    let mut reader_pages = reader_results.into_iter();
    direct_pages
        .into_iter()
        .zip(urls)
        .map(|(direct, original_url)| match direct {
            Ok(DirectAttempt::Content(page)) => Ok(page),
            Ok(DirectAttempt::Reader { url, warnings }) => {
                let markdown = reader_pages
                    .next()
                    .unwrap_or_else(|| Err(AppError::internal("page reader result was missing")))
                    .map_err(|error| reader_error(error, &warnings))?;
                let mut page =
                    fetcher.page_content(original_url, &url, PageSource::Reader, &markdown)?;
                page.warnings = warnings;
                Ok(page)
            }
            Err(error) => Err(error),
        })
        .collect()
}
fn reader_error(error: AppError, warnings: &crate::warnings::Warnings) -> AppError {
    if warnings.is_empty() {
        return error;
    }
    let context =
        |message: String| format!("{}\nHTML reader failed: {message}", warnings.join("\n"));
    match error {
        AppError::Client(message) => AppError::client(context(message)),
        AppError::Upstream(message) => AppError::upstream(context(message)),
        AppError::Config(message) => AppError::config(context(message)),
        AppError::Internal(message) => AppError::internal(context(message)),
    }
}
fn finish_direct_pages(direct_pages: Vec<Result<DirectAttempt>>) -> Vec<Result<PageContent>> {
    direct_pages
        .into_iter()
        .map(|result| match result? {
            DirectAttempt::Content(page) => Ok(page),
            DirectAttempt::Reader {
                url: _,
                warnings: _,
            } => Err(AppError::internal("page fetch result was missing")),
        })
        .collect()
}
struct UrlBatch {
    unique: Vec<String>,
    order: Vec<usize>,
}
impl UrlBatch {
    fn new(urls: &[String]) -> Self {
        let mut indexes = HashMap::with_capacity(urls.len());
        let mut unique = Vec::with_capacity(urls.len());
        let mut order = Vec::with_capacity(urls.len());
        for url in urls {
            let index = indexes.get(url.as_str()).copied().unwrap_or_else(|| {
                let next_index = unique.len();
                indexes.insert(url.as_str(), next_index);
                unique.push(url.clone());
                next_index
            });
            order.push(index);
        }
        Self { unique, order }
    }
    fn expand<Item>(&self, unique_results: &[Result<Item>]) -> Vec<Result<Item>>
    where
        Item: Clone,
    {
        self.order
            .iter()
            .map(|index| {
                unique_results.get(*index).cloned().unwrap_or_else(|| {
                    Err(AppError::internal("unique page fetch result was missing"))
                })
            })
            .collect()
    }
}
