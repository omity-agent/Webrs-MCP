use crate::{Result, error::AppError};
use chrono::{DateTime, Days, Utc};
use url::Url;
pub(super) fn domain(value: &str) -> Result<String> {
    let trimmed = value.trim_matches(['"', '\'']);
    let input = if trimmed.contains("://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = Url::parse(&input)
        .map_err(|error| AppError::client(format!("Invalid search domain: {error}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AppError::client(
            "Search domains require HTTP or HTTPS URLs.",
        ));
    }
    if !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(AppError::client(
            "Invalid site: filter; use a hostname or domain path.",
        ));
    }
    let host = parsed
        .host_str()
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| AppError::client("Search domain has no hostname."))?;
    Ok(format!("{host}{}", parsed.path().trim_end_matches('/')))
}
pub(super) fn host_only(domain: &str) -> bool {
    !domain.contains(['/', '*', ':'])
}
pub(super) fn since(recency: Option<u64>) -> Result<Option<DateTime<Utc>>> {
    recency
        .map(|days| {
            Utc::now().checked_sub_days(Days::new(days)).ok_or_else(|| {
                AppError::client("Search recency is outside the supported date range.")
            })
        })
        .transpose()
}
