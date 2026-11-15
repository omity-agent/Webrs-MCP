use crate::{Result, config::ArxivConfig, error::AppError, net::SecureHttpClient};
use alloc::sync::Arc;
use core::time::Duration;
use reqwest::header::{ACCEPT, HeaderMap, HeaderValue};
use tokio::sync::Semaphore;
mod archive;
mod conversion;
mod decoding;
mod expansion;
mod links;
pub(crate) use links::Paper;
#[derive(Clone)]
pub(crate) struct Converter {
    slots: Arc<Semaphore>,
}
impl Converter {
    pub(crate) fn new(config: &ArxivConfig) -> Self {
        Self {
            slots: Arc::new(Semaphore::new(config.max_concurrent_conversions)),
        }
    }
    pub(crate) async fn convert(
        &self,
        paper: &Paper,
        http: &SecureHttpClient,
        config: &ArxivConfig,
    ) -> Result<String> {
        let duration = Duration::try_from_secs_f64(config.timeout_seconds)
            .map_err(|error| AppError::config(format!("arxiv.timeout_seconds: {error}")))?;
        tokio::time::timeout(duration, self.run(paper, http, config))
            .await
            .map_err(|_elapsed| AppError::upstream("arXiv source conversion timed out."))?
    }
    async fn run(
        &self,
        paper: &Paper,
        http: &SecureHttpClient,
        config: &ArxivConfig,
    ) -> Result<String> {
        let permit = Arc::clone(&self.slots)
            .acquire_owned()
            .await
            .map_err(|error| AppError::internal(format!("arXiv converter closed: {error}")))?;
        let mut headers = HeaderMap::new();
        headers.insert(
            ACCEPT,
            HeaderValue::from_static(
                "application/x-eprint-tar,application/gzip,application/octet-stream,text/plain",
            ),
        );
        let response = http
            .get_with_body_limit(
                &paper.source_url(config),
                headers,
                config.timeout_seconds,
                config.max_source_bytes,
            )
            .await?;
        if !response.status.is_success() {
            return Err(AppError::upstream(format!(
                "arXiv source download returned HTTP {}.",
                response.status.as_u16()
            )));
        }
        let limits = config.clone();
        let (source, _permit) = tokio::task::spawn_blocking(move || {
            let source = archive::prepare(&response.body, &limits)?;
            Ok::<_, AppError>((source, permit))
        })
        .await
        .map_err(|error| {
            AppError::internal(format!("arXiv source preparation failed: {error}"))
        })??;
        conversion::pandoc(&source, config).await
    }
}
