use crate::{Result, error::AppError};
use std::collections::{HashMap, HashSet};
pub(super) fn ordered(
    urls: &[String],
    entries: impl IntoIterator<Item = (String, Result<String>)>,
    provider: &str,
) -> Result<Vec<Result<String>>> {
    let requested = urls.iter().map(String::as_str).collect::<HashSet<_>>();
    let mut results = HashMap::new();
    for (url, result) in entries {
        if !requested.contains(url.as_str()) {
            return Err(AppError::upstream(format!(
                "{provider} returned an unrequested URL: {url}."
            )));
        }
        if results.insert(url.clone(), result).is_some() {
            return Err(AppError::upstream(format!(
                "{provider} returned duplicate results for {url}."
            )));
        }
    }
    Ok(urls
        .iter()
        .map(|url| {
            results.get(url).cloned().unwrap_or_else(|| {
                Err(AppError::upstream(format!(
                    "{provider} returned no content for the requested URL: {url}.",
                )))
            })
        })
        .collect())
}
