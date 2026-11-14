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
