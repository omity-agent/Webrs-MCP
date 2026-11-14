use crate::{
    Result,
    config::EnvironmentConfig,
    error::AppError,
    mcp::tools::ToolCredentials,
    provider::{Credentials, ProviderSelection},
};
pub(super) fn credentials(
    config: &EnvironmentConfig,
    providers: ProviderSelection,
) -> Result<ToolCredentials> {
    Ok(ToolCredentials {
        search: Credentials::new(
            providers.search,
            api_key(providers.search.key_name(config))?,
        ),
        reader: Some(Credentials::new(
            providers.fetch,
            api_key(providers.fetch.key_name(config))?,
        )),
    })
}
fn api_key(name: &str) -> Result<Option<String>> {
    match std::env::var(name) {
        Ok(key) if key.trim().is_empty() => Err(AppError::config(format!(
            "API key {name} must not be empty."
        ))),
        Ok(key) => Ok(Some(key)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(_)) => Err(AppError::config(format!(
            "API key {name} is not valid Unicode."
        ))),
    }
}
