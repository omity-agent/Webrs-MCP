use crate::{Result, error::AppError};
use futures::future::join_all;
use std::collections::HashMap;
pub(crate) fn expand<Item>(
    expected: usize,
    response: Result<Vec<Result<Item>>>,
) -> Vec<Result<Item>>
where
    Item: Clone,
{
    match response {
        Ok(results) if results.len() == expected => results,
        Ok(_) => vec![
            Err(AppError::internal(
                "Reader batch response count did not match requested URLs"
            ));
            expected
        ],
        Err(error) => vec![Err(error); expected],
    }
}
pub(super) async fn batches<'urls, Request, Pending>(
    urls: &'urls [String],
    max_urls: usize,
    request: Request,
) -> Result<Vec<Result<String>>>
where
    Request: Fn(&'urls [String]) -> Pending,
    Pending: Future<Output = Result<Vec<Result<String>>>>,
{
    if max_urls == 0 {
        return Err(AppError::config("Reader batch size must be positive."));
    }
    let pending = urls
        .chunks(max_urls)
        .map(|batch| async { expand(batch.len(), request(batch).await) });
    Ok(join_all(pending).await.into_iter().flatten().collect())
}
pub(super) fn ordered(
    urls: &[String],
    entries: impl IntoIterator<Item = (String, Result<String>)>,
    provider: &str,
) -> Result<Vec<Result<String>>> {
    let mut results = urls
        .iter()
        .map(|url| (url.as_str(), None))
        .collect::<HashMap<_, _>>();
    for (url, result) in entries {
        let slot = results.get_mut(url.as_str()).ok_or_else(|| {
            AppError::upstream(format!("{provider} returned an unrequested URL: {url}."))
        })?;
        if slot.replace(result).is_some() {
            return Err(AppError::upstream(format!(
                "{provider} returned duplicate results for {url}."
            )));
        }
    }
    Ok(urls
        .iter()
        .map(|url| {
            results
                .get(url.as_str())
                .cloned()
                .flatten()
                .unwrap_or_else(|| {
                    Err(AppError::upstream(format!(
                        "{provider} returned no content for the requested URL: {url}.",
                    )))
                })
        })
        .collect())
}
