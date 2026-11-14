use super::Provider;
use crate::{Result, error::AppError};
use core::fmt;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue};
#[derive(Clone, Eq, PartialEq)]
pub struct Credentials {
    provider: Provider,
    api_key: Option<String>,
}
impl Credentials {
    #[inline]
    #[must_use]
    pub const fn new(provider: Provider, api_key: Option<String>) -> Self {
        Self { provider, api_key }
    }
    #[inline]
    #[must_use]
    pub const fn provider(&self) -> Provider {
        self.provider
    }
    #[inline]
    #[must_use]
    pub fn api_key(&self) -> Option<&str> {
        self.api_key.as_deref()
    }
    #[inline]
    #[must_use]
    pub const fn supports_category(&self) -> bool {
        self.provider.supports_category()
    }
    #[inline]
    #[must_use]
    pub const fn provider_name(&self) -> &'static str {
        self.provider.name()
    }
    #[inline]
    pub fn require_api_key(&self) -> Result<&str> {
        self.api_key().filter(|key| !key.trim().is_empty()).ok_or_else(|| {
            AppError::client(format!(
                "Missing {} API key. Set the selected provider's environment variable for CLI/stdio or its API key request header for HTTP MCP.",
                self.provider_name()
            ))
        })
    }
    #[inline]
    pub fn headers(&self) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        let optional_key = if self.provider == Provider::Keenable {
            self.api_key()
        } else {
            Some(self.require_api_key()?)
        };
        if let Some(key) = optional_key {
            if key.trim().is_empty() {
                return Err(AppError::client(format!(
                    "{} API key must not be empty.",
                    self.provider_name()
                )));
            }
            let text = if self.provider == Provider::Jina {
                format!("Bearer {key}")
            } else {
                key.to_owned()
            };
            let mut value = HeaderValue::from_str(&text).map_err(|error| {
                AppError::client(format!(
                    "Invalid {} API key header: {error}",
                    self.provider_name()
                ))
            })?;
            value.set_sensitive(true);
            headers.insert(
                if self.provider == Provider::Jina {
                    AUTHORIZATION
                } else {
                    http::header::HeaderName::from_static("x-api-key")
                },
                value,
            );
        }
        Ok(headers)
    }
}
impl fmt::Debug for Credentials {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credentials")
            .field("provider", &self.provider)
            .field("has_api_key", &self.api_key.is_some())
            .finish()
    }
}
