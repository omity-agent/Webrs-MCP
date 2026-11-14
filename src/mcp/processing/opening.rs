use super::BlockingPool;
use crate::{
    Result,
    error::AppError,
    models::{ChunkSelection, OpenRequest, OpenResponse, OpenResult},
    page::{PageContent, TokenChunker, open_page},
    warnings::Warnings,
};
use futures::{StreamExt as _, TryStreamExt as _, stream};
pub(crate) async fn open_pages(
    requests: &[OpenRequest],
    pages: Vec<Result<PageContent>>,
    chunker: TokenChunker,
    pool: &BlockingPool,
    mut warnings: Warnings,
) -> Result<OpenResponse> {
    let mut fetched_pages = pages.into_iter();
    let max_concurrent_tasks = chunker.max_concurrent_tasks();
    let tasks = requests.iter().cloned().enumerate().map(
        |(request_index, request): (usize, OpenRequest)| {
            let fetched = fetched_pages
                .next()
                .unwrap_or_else(|| Err(AppError::internal("page fetch result was missing")));
            let page_chunker = chunker.clone();
            let selection = request.selection;
            let task_url = request.url;
            async move {
                if selection.is_none() {
                    return process_open_result(
                        task_url,
                        fetched,
                        selection,
                        request_index,
                        &page_chunker,
                    );
                }
                pool.run(move || {
                    process_open_result(task_url, fetched, selection, request_index, &page_chunker)
                })
                .await
            }
        },
    );
    let joined = stream::iter(tasks)
        .buffered(max_concurrent_tasks)
        .try_collect::<Vec<_>>()
        .await?;
    let mut results = Vec::with_capacity(joined.len());
    for (result, page_warnings) in joined {
        results.push(result);
        warnings.append(page_warnings);
    }
    Ok(OpenResponse {
        results,
        warning: warnings.into_option(),
    })
}
fn process_open_result(
    url: String,
    fetched: Result<PageContent>,
    selection: Option<ChunkSelection>,
    request_index: usize,
    chunker: &TokenChunker,
) -> Result<(OpenResult, Warnings)> {
    let mut warnings = Warnings::new();
    let content = match fetched {
        Ok(content) => content,
        Err(error) => {
            return Ok((
                OpenResult::Failure {
                    url,
                    error: error.into_tool_error()?,
                },
                warnings,
            ));
        }
    };
    let page = open_page(&content, selection, request_index, chunker, &mut warnings)?;
    Ok((OpenResult::Success { url, page }, warnings))
}
