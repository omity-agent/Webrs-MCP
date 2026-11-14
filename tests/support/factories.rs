use alloc::sync::Arc;
use web_rs::{
    config::AppConfig,
    net::{SecureHttpClient, secure_client},
    page::{PageFetcher, reader::PageReader},
    search::SearchClient,
};
pub(crate) trait TestConfig {
    fn http_client(&self) -> SecureHttpClient;
    fn page_fetcher(&self) -> PageFetcher;
    fn page_reader(&self) -> PageReader;
    fn search_client(&self) -> SearchClient;
}
impl TestConfig for AppConfig {
    fn http_client(&self) -> SecureHttpClient {
        secure_client(&self.http, &self.ssrf).unwrap()
    }
    fn page_fetcher(&self) -> PageFetcher {
        PageFetcher::new(Arc::new(self.clone()), self.http_client())
    }
    fn page_reader(&self) -> PageReader {
        PageReader::new(Arc::new(self.clone()), self.http_client())
    }
    fn search_client(&self) -> SearchClient {
        SearchClient::new(self, self.http_client())
    }
}
