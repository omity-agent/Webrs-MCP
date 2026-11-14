use super::validation;
use crate::{Result, error::AppError};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FetchConfig {
    pub exa: ContentsConfig,
    pub octen: ExtractConfig,
    pub keenable: IndexedFetchConfig,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ContentsConfig {
    pub endpoint: String,
    pub max_urls_per_request: usize,
    pub max_age_hours: i32,
    pub livecrawl_timeout: u32,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExtractConfig {
    pub endpoint: String,
    pub max_urls_per_request: usize,
    pub mode: String,
    pub format: String,
    pub max_age_seconds: u32,
    pub timeout_seconds: u32,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct IndexedFetchConfig {
    pub endpoint: String,
    pub public_endpoint: String,
    pub max_chars: u32,
    pub live: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ArxivConfig {
    pub hosts: Vec<String>,
    pub source_url_prefix: String,
    pub html_url_prefix: String,
    pub pandoc: String,
    pub timeout_seconds: f64,
    pub max_concurrent_conversions: usize,
    pub max_source_bytes: usize,
    pub max_unpacked_bytes: usize,
    pub max_output_bytes: usize,
    pub max_files: usize,
    pub max_include_depth: usize,
}
impl ArxivConfig {
    pub(super) fn validate(&self) -> Result<()> {
        for (value, path) in [
            (&self.source_url_prefix, "arxiv.source_url_prefix"),
            (&self.html_url_prefix, "arxiv.html_url_prefix"),
        ] {
            validation::endpoint(value, path)?;
            if !value.ends_with('/') {
                return Err(AppError::config(format!("{path} must end with /")));
            }
        }
        if self.hosts.is_empty() || self.hosts.iter().any(|host| host.trim().is_empty()) {
            return Err(AppError::config("arxiv.hosts must contain nonempty hosts"));
        }
        if self.pandoc.trim().is_empty() {
            return Err(AppError::config("arxiv.pandoc must not be empty"));
        }
        validation::positive_float(self.timeout_seconds, "arxiv.timeout_seconds")?;
        validation::concurrency_limit(
            self.max_concurrent_conversions,
            "arxiv.max_concurrent_conversions",
        )?;
        for (value, path) in [
            (self.max_source_bytes, "arxiv.max_source_bytes"),
            (self.max_unpacked_bytes, "arxiv.max_unpacked_bytes"),
            (self.max_output_bytes, "arxiv.max_output_bytes"),
            (self.max_files, "arxiv.max_files"),
            (self.max_include_depth, "arxiv.max_include_depth"),
        ] {
            validation::positive(&value, path)?;
        }
        Ok(())
    }
}
impl FetchConfig {
    pub(super) fn validate(&self) -> Result<()> {
        validation::endpoint(&self.exa.endpoint, "fetch.exa.endpoint")?;
        validation::endpoint(&self.octen.endpoint, "fetch.octen.endpoint")?;
        validation::endpoint(&self.keenable.endpoint, "fetch.keenable.endpoint")?;
        validation::endpoint(
            &self.keenable.public_endpoint,
            "fetch.keenable.public_endpoint",
        )?;
        if !(1..=100).contains(&self.exa.max_urls_per_request)
            || !(-1_i32..=720_i32).contains(&self.exa.max_age_hours)
        {
            return Err(AppError::config(
                "fetch.exa requires max_urls_per_request in 1..=100 and max_age_hours in -1..=720.",
            ));
        }
        validation::positive(&self.exa.livecrawl_timeout, "fetch.exa.livecrawl_timeout")?;
        if !(1..=20).contains(&self.octen.max_urls_per_request)
            || !matches!(self.octen.mode.as_str(), "standard" | "advanced" | "auto")
            || !matches!(self.octen.format.as_str(), "markdown" | "text")
            || !(300..=31_536_000).contains(&self.octen.max_age_seconds)
            || !(1..=60).contains(&self.octen.timeout_seconds)
        {
            return Err(AppError::config(
                "fetch.octen requires max_urls_per_request in 1..=20, mode standard/advanced/auto, format markdown/text, max_age_seconds in 300..=31536000 and timeout_seconds in 1..=60.",
            ));
        }
        validation::positive(&self.keenable.max_chars, "fetch.keenable.max_chars")?;
        Ok(())
    }
}
