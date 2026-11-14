use super::validation;
use crate::{Result, error::AppError};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SearchConfig {
    pub num_results: u32,
    pub exa: ExaConfig,
    pub octen: OctenConfig,
    pub keenable: KeenableConfig,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExaConfig {
    pub endpoint: String,
    #[serde(rename = "type")]
    pub search_type: String,
    pub dynamic_highlights_beta: String,
    pub max_age_hours: u64,
    pub livecrawl_timeout: u32,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OctenConfig {
    pub endpoint: String,
    pub highlights_max_tokens: u32,
    pub format: String,
    pub safesearch: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct KeenableConfig {
    pub endpoint: String,
    pub public_endpoint: String,
    pub app_title: String,
    pub mode: String,
    pub snippet_max_length: u32,
    pub disable_cards: bool,
    pub safety_mode: String,
    pub max_retries: u32,
}
impl SearchConfig {
    pub(super) fn validate(&self) -> Result<()> {
        if !(1..=100).contains(&self.num_results) {
            return Err(AppError::config(
                "search.num_results must be between 1 and 100",
            ));
        }
        validation::endpoint(&self.exa.endpoint, "search.exa.endpoint")?;
        if self.exa.dynamic_highlights_beta.trim().is_empty() {
            return Err(AppError::config(
                "search.exa.dynamic_highlights_beta must not be empty",
            ));
        }
        validation::header_value(
            &self.exa.dynamic_highlights_beta,
            "search.exa.dynamic_highlights_beta",
        )?;
        validation::positive(&self.exa.livecrawl_timeout, "search.exa.livecrawl_timeout")?;
        validation::endpoint(&self.octen.endpoint, "search.octen.endpoint")?;
        if !(100..=20_000).contains(&self.octen.highlights_max_tokens) {
            return Err(AppError::config(
                "search.octen.highlights_max_tokens must be between 100 and 20000",
            ));
        }
        if !matches!(self.octen.format.as_str(), "text" | "markdown") {
            return Err(AppError::config(
                "search.octen.format must be text or markdown",
            ));
        }
        if !matches!(self.octen.safesearch.as_str(), "strict" | "off") {
            return Err(AppError::config(
                "search.octen.safesearch must be strict or off",
            ));
        }
        self.keenable.validate()?;
        Ok(())
    }
}
impl KeenableConfig {
    fn validate(&self) -> Result<()> {
        validation::endpoint(&self.endpoint, "search.keenable.endpoint")?;
        validation::endpoint(&self.public_endpoint, "search.keenable.public_endpoint")?;
        if self.app_title.trim().is_empty() {
            return Err(AppError::config(
                "search.keenable.app_title must not be empty",
            ));
        }
        validation::header_value(&self.app_title, "search.keenable.app_title")?;
        if !matches!(self.mode.as_str(), "pro" | "realtime") {
            return Err(AppError::config(
                "search.keenable.mode must be pro or realtime",
            ));
        }
        if !(180..=10_000).contains(&self.snippet_max_length) {
            return Err(AppError::config(
                "search.keenable.snippet_max_length must be between 180 and 10000",
            ));
        }
        if !matches!(self.safety_mode.as_str(), "off" | "moderate" | "strict") {
            return Err(AppError::config(
                "search.keenable.safety_mode must be off, moderate or strict",
            ));
        }
        if self.disable_cards && self.safety_mode != "off" {
            return Err(AppError::config(
                "search.keenable.disable_cards requires safety_mode off",
            ));
        }
        Ok(())
    }
}
