use crate::{Result, config::validation, error::AppError, provider::Provider};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct KeyNames {
    pub exa: String,
    pub octen: String,
    pub keenable: String,
    pub jina: String,
    pub tinyfish: String,
}
impl KeyNames {
    pub(super) fn validate_headers(&self) -> Result<()> {
        let mut seen = std::collections::HashSet::new();
        for provider in Provider::ALL {
            let name = provider.key_name(self);
            validation::header_name(name, &format!("{} API key header", provider.name()))?;
            if !seen.insert(name.to_ascii_lowercase()) {
                return Err(AppError::config(format!(
                    "API key header names must be distinct: {name}."
                )));
            }
        }
        Ok(())
    }
    pub(super) fn validate_environment(&self) -> Result<()> {
        let mut seen = std::collections::HashSet::new();
        for provider in Provider::ALL {
            let name = provider.key_name(self);
            if !name
                .bytes()
                .next()
                .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
                || !name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            {
                return Err(AppError::config(format!(
                    "{} API key environment variable must be a portable name.",
                    provider.name(),
                )));
            }
            if !seen.insert(name.to_ascii_uppercase()) {
                return Err(AppError::config(format!(
                    "{} duplicates another API key environment variable: {name}",
                    provider.name(),
                )));
            }
        }
        Ok(())
    }
}
