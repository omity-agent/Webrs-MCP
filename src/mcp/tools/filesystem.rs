use super::{
    ToolOutput, ToolService,
    identity::{reader_credentials, search_credentials},
};
use crate::{
    Result,
    config::ToolKind,
    error::AppError,
    models::{FilesystemResponse, FilesystemSearchArguments},
    warnings::Warnings,
};
use axum::http::HeaderMap;
use persistence::materialize;
use sonic_rs::Value;
use std::path::PathBuf;
use storage::Invocation;
mod arguments;
mod persistence;
mod storage;
struct PageTarget {
    url: String,
    directory: PathBuf,
    label: String,
}
impl ToolService {
    pub(super) async fn filesystem_call(
        &self,
        kind: ToolKind,
        arguments: Option<Value>,
        headers: &HeaderMap,
    ) -> Result<ToolOutput> {
        let result = match kind {
            ToolKind::Search => self.filesystem_search(arguments, headers).await,
            ToolKind::Open => self.filesystem_open(arguments, headers).await,
            ToolKind::Find => Err(AppError::client(format!(
                "{} is unavailable in filesystem mode",
                self.config().tools.find
            ))),
        };
        let response = match result {
            Ok(response) => response,
            Err(error) => failure_response(error.into_tool_error()?),
        };
        Ok(ToolOutput::Filesystem(response))
    }
    async fn filesystem_search(
        &self,
        raw: Option<Value>,
        headers: &HeaderMap,
    ) -> Result<FilesystemResponse> {
        let arguments = arguments::search(raw)?;
        let invocation = Invocation::create(&arguments.output_path).await?;
        let mut warnings = Warnings::new();
        let result = self
            .search_into_invocation(arguments, headers, &invocation, &mut warnings)
            .await;
        let error = result.err().map(AppError::into_tool_error).transpose()?;
        let mut response = invocation.response(error);
        response.warning = warnings.join("\n");
        Ok(response)
    }
    async fn search_into_invocation(
        &self,
        arguments: FilesystemSearchArguments,
        headers: &HeaderMap,
        invocation: &Invocation,
        warnings: &mut Warnings,
    ) -> Result<()> {
        let request_directories = (0..arguments.requests.len())
            .map(|index| PathBuf::from(index.to_string()))
            .collect::<Vec<_>>();
        invocation.prepare(request_directories.iter()).await?;
        let search_key =
            search_credentials(headers, &self.config().headers, &self.credentials.search)?;
        let batch = self
            .runtime
            .search
            .search_many(&arguments.requests, &search_key, false)
            .await?;
        warnings.append(batch.warnings);
        let targets = batch
            .groups
            .into_iter()
            .enumerate()
            .flat_map(|(request_index, results)| {
                results
                    .into_iter()
                    .enumerate()
                    .map(move |(result_index, result)| PageTarget {
                        url: result.url,
                        directory: PathBuf::from(request_index.to_string())
                            .join(result_index.to_string()),
                        label: format!("requests[{request_index}].results[{result_index}]"),
                    })
            })
            .collect::<Vec<_>>();
        let credentials = reader_credentials(
            headers,
            &self.config().headers,
            self.credentials.reader.clone(),
        )?;
        materialize(self, invocation, targets, credentials.as_ref(), warnings).await
    }
    async fn filesystem_open(
        &self,
        raw: Option<Value>,
        headers: &HeaderMap,
    ) -> Result<FilesystemResponse> {
        let arguments = arguments::open(raw)?;
        let invocation = Invocation::create(&arguments.output_path).await?;
        let credentials = reader_credentials(
            headers,
            &self.config().headers,
            self.credentials.reader.clone(),
        )?;
        let targets = arguments
            .urls
            .into_iter()
            .enumerate()
            .map(|(index, url)| PageTarget {
                url,
                directory: PathBuf::from(index.to_string()),
                label: format!("urls[{index}]"),
            })
            .collect();
        let mut warnings = Warnings::new();
        let errors = materialize(
            self,
            &invocation,
            targets,
            credentials.as_ref(),
            &mut warnings,
        )
        .await
        .err()
        .map(AppError::into_tool_error)
        .transpose()?;
        let mut response = invocation.response(errors);
        response.warning = warnings.join("\n");
        Ok(response)
    }
}
const fn failure_response(error: String) -> FilesystemResponse {
    FilesystemResponse {
        output_path: String::new(),
        error,
        warning: String::new(),
    }
}
