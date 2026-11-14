use super::{PageContent, PageFetcher, PageSource, targets::direct_fetch_targets};
use crate::{
    Result,
    direct::{
        DirectFetchTarget, SharedProbeFetch, arxiv::Paper, fetch_direct_text, shared_probe_fetch,
    },
    warnings::Warnings,
};
use futures::{StreamExt as _, stream::FuturesUnordered};
use std::collections::HashMap;
use tracing::warn;
pub(super) enum DirectAttempt {
    Content(PageContent),
    Reader { url: String, warnings: Warnings },
}
impl PageFetcher {
    pub(super) async fn fetch_direct(&self, url: &str) -> Result<DirectAttempt> {
        if let Some(paper) = Paper::parse(url, &self.config.arxiv) {
            return self.fetch_arxiv(url, &paper).await;
        }
        let resolved = self
            .http
            .resolve_url(url, self.config.http.direct_fetch_timeout_seconds)
            .await?;
        if let Some(paper) = Paper::parse(resolved.as_str(), &self.config.arxiv) {
            return self.fetch_arxiv(url, &paper).await;
        }
        let targets = direct_fetch_targets(resolved.as_str(), &self.config.direct_fetch);
        let probes = self.shared_probe_fetches(&targets);
        let mut attempts = targets
            .into_iter()
            .map(|target| {
                let request_url = target.request_url.clone();
                let probe_fetch = target
                    .similarity_probe_url
                    .as_ref()
                    .and_then(|probe_url| probes.get(probe_url).cloned());
                async move {
                    let result = fetch_direct_text(
                        &self.http,
                        &target,
                        &self.config.direct_fetch,
                        &self.config.http,
                        probe_fetch,
                    )
                    .await;
                    (request_url, result)
                }
            })
            .collect::<FuturesUnordered<_>>();
        let mut errors = Vec::new();
        while let Some((request_url, result)) = attempts.next().await {
            match result {
                Ok(markdown) => {
                    return self
                        .page_content(url, resolved.as_str(), PageSource::Direct, &markdown)
                        .map(DirectAttempt::Content);
                }
                Err(error) => errors.push((request_url, error)),
            }
        }
        for (request_url, error) in errors {
            warn!(
                "Direct fetch failed for {}: {}",
                request_url,
                error.client_message()
            );
        }
        Ok(DirectAttempt::Reader {
            url: url.to_owned(),
            warnings: Warnings::new(),
        })
    }
    async fn fetch_arxiv(&self, url: &str, paper: &Paper) -> Result<DirectAttempt> {
        match self
            .arxiv
            .convert(paper, &self.http, &self.config.arxiv)
            .await
        {
            Ok(markdown) => self
                .page_content(url, url, PageSource::Direct, &markdown)
                .map(DirectAttempt::Content),
            Err(error) => {
                let mut warnings = Warnings::new();
                warnings.push(format!(
                    "arXiv LaTeX conversion failed for {url}: {}; using the HTML reader.",
                    error.client_message()
                ));
                Ok(DirectAttempt::Reader {
                    url: paper.html_url(&self.config.arxiv),
                    warnings,
                })
            }
        }
    }
    fn shared_probe_fetches(
        &self,
        targets: &[DirectFetchTarget],
    ) -> HashMap<String, SharedProbeFetch> {
        let mut probes = HashMap::new();
        for target in targets {
            let Some(probe_url) = target.similarity_probe_url.as_deref() else {
                continue;
            };
            if probes.contains_key(probe_url) {
                continue;
            }
            let probe = shared_probe_fetch(
                self.http.clone(),
                probe_url.to_owned(),
                target,
                &self.config.direct_fetch,
                &self.config.http,
            );
            probes.insert(probe_url.to_owned(), probe);
        }
        probes
    }
}
