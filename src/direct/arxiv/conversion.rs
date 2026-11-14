use crate::{Result, config::ArxivConfig, error::AppError};
use std::process::Stdio;
use tokio::{
    io::{AsyncRead, AsyncReadExt as _, AsyncWriteExt as _},
    process::Command,
};
pub(super) async fn pandoc(source: &str, config: &ArxivConfig) -> Result<String> {
    let mut child = Command::new(&config.pandoc)
        .args([
            "--from=latex",
            "--to=gfm",
            "--wrap=none",
            "--sandbox",
            "--fail-if-warnings",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| AppError::internal(format!("Could not start Pandoc: {error}")))?;
    let mut input = child
        .stdin
        .take()
        .ok_or_else(|| AppError::internal("Pandoc stdin was missing"))?;
    let output = child
        .stdout
        .take()
        .ok_or_else(|| AppError::internal("Pandoc stdout was missing"))?;
    let errors = child
        .stderr
        .take()
        .ok_or_else(|| AppError::internal("Pandoc stderr was missing"))?;
    let write = async move {
        input
            .write_all(source.as_bytes())
            .await
            .map_err(|error| process_error(&error))?;
        input
            .shutdown()
            .await
            .map_err(|error| process_error(&error))?;
        drop(input);
        Ok(())
    };
    let ((), stdout, stderr, status) = tokio::try_join!(
        write,
        read_limited(output, config.max_output_bytes),
        read_limited(errors, config.max_output_bytes),
        async { child.wait().await.map_err(|error| process_error(&error)) },
    )?;
    if !status.success() {
        return Err(AppError::upstream(format!(
            "Pandoc conversion failed ({status}): {}",
            String::from_utf8_lossy(&stderr).trim()
        )));
    }
    let markdown = String::from_utf8(stdout)
        .map_err(|error| AppError::upstream(format!("Pandoc returned invalid UTF-8: {error}")))?;
    if markdown.trim().is_empty() {
        return Err(AppError::upstream("Pandoc returned empty Markdown."));
    }
    Ok(markdown)
}
async fn read_limited(reader: impl AsyncRead + Unpin, max_bytes: usize) -> Result<Vec<u8>> {
    let max_length = u64::try_from(max_bytes)
        .map_err(|error| AppError::config(format!("arxiv.max_output_bytes: {error}")))?;
    let limit = max_length
        .checked_add(1)
        .ok_or_else(|| AppError::config("arxiv.max_output_bytes is too large"))?;
    let mut output = Vec::new();
    reader
        .take(limit)
        .read_to_end(&mut output)
        .await
        .map_err(|error| process_error(&error))?;
    if output.len() > max_bytes {
        return Err(AppError::upstream("Pandoc output exceeds the byte limit."));
    }
    Ok(output)
}
fn process_error(error: &std::io::Error) -> AppError {
    AppError::internal(format!("Pandoc process failed: {error}"))
}
