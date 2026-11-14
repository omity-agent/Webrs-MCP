use crate::{Result, config::HeaderConfig, error::AppError, provider::Credentials};
use axum::http::HeaderMap;
pub(super) fn search_credentials(
    headers: &HeaderMap,
    config: &HeaderConfig,
    defaults: &Credentials,
) -> Result<Credentials> {
    let provider = defaults.provider();
    let provided_key = api_key_header(headers, provider.key_name(config))?;
    Ok(provided_key.map_or_else(
        || defaults.clone(),
        |key| Credentials::new(provider, Some(key)),
    ))
}
fn api_key_header(headers: &HeaderMap, name: &str) -> Result<Option<String>> {
    let mut values = headers.get_all(name).iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(AppError::client(format!(
            "Duplicate API key header: {name}."
        )));
    }
    let text = value
        .to_str()
        .map_err(|error| AppError::client(format!("Invalid {name} header: {error}")))?;
    if text.trim().is_empty() {
        return Err(AppError::client(format!("Empty API key header: {name}.")));
    }
    Ok(Some(text.to_owned()))
}
pub(super) fn reader_credentials(
    headers: &HeaderMap,
    config: &HeaderConfig,
    defaults: Option<Credentials>,
) -> Result<Option<Credentials>> {
    defaults
        .map(|credentials| search_credentials(headers, config, &credentials))
        .transpose()
}
