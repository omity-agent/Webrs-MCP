use super::{PageTarget, ToolService, storage::Invocation};
use crate::{
    Result,
    error::AppError,
    page::{PageContent, reader::ReaderCredentials},
    warnings::Warnings,
};
use futures::future::join_all;
pub(super) async fn materialize(
    service: &ToolService,
    invocation: &Invocation,
    targets: Vec<PageTarget>,
    credentials: Option<&ReaderCredentials>,
    warnings: &mut Warnings,
) -> Result<()> {
    invocation
        .prepare(targets.iter().map(|target| &target.directory))
        .await?;
    let pending = targets
        .iter()
        .enumerate()
        .filter(|entry| !invocation.is_cached(&entry.1.url))
        .map(|entry| (entry.0, entry.1.url.clone()))
        .collect::<Vec<_>>();
    let urls = pending
        .iter()
        .map(|entry| entry.1.clone())
        .collect::<Vec<_>>();
    let fetched = service
        .runtime
        .page_fetcher
        .fetch_many_partial(&urls, credentials)
        .await;
    let mut pages: Vec<Option<Result<PageContent>>> = vec![None; targets.len()];
    for (entry, fetched_page) in pending.into_iter().zip(fetched) {
        if let Ok(page) = fetched_page.as_ref() {
            warnings.extend(page.warnings.iter().cloned());
        }
        let slot = pages
            .get_mut(entry.0)
            .ok_or_else(|| AppError::internal("pending page index was out of bounds"))?;
        *slot = Some(fetched_page);
    }
    let writes = targets.iter().zip(pages).map(|(target, page)| async move {
        let result = match page {
            Some(Ok(fetched_page)) => {
                invocation
                    .write_page(&target.directory, &target.url, &fetched_page)
                    .await
            }
            Some(Err(error)) => Err(error),
            None => invocation.copy_cached(&target.directory, &target.url).await,
        };
        match result {
            Ok(()) => Ok(None),
            Err(error) => Ok(Some(format!(
                "{}: {}",
                target.label,
                error.into_tool_error()?
            ))),
        }
    });
    let errors = join_all(writes)
        .await
        .into_iter()
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(AppError::client(errors.join("\n")))
    }
}
