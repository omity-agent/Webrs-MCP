use alloc::collections::BTreeMap;
use core::time::Duration;
use std::path::Path;
use std::{
    io::{self, Read as _},
    process::Stdio,
};

use error_stack::ResultExt as _;
use flate2::read::GzDecoder;
use regex::Regex;
use tar::Archive;
use tokio::{io::AsyncWriteExt as _, process::Command, time::timeout};
use tracing::warn;

use crate::{Result, fail, http::Web};

pub(super) fn decompress(bytes: &[u8], limit: u64) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    GzDecoder::new(bytes)
        .take(limit + 1)
        .read_to_end(&mut data)?;
    if u64::try_from(data.len()).map_err(io::Error::other)? > limit {
        return Err(fail("Decompressed content too large"));
    }
    Ok(data)
}

fn source(bytes: &[u8], limit: u64) -> Result<String> {
    let expanded;
    let data = if bytes.starts_with(&[31, 139]) {
        expanded = decompress(bytes, limit)?;
        expanded.as_slice()
    } else {
        bytes
    };
    if data.starts_with(b"%PDF") {
        return Err(fail("arXiv supplied a PDF instead of source"));
    }
    if data.starts_with(b"\\") || !data.iter().take(512).any(|byte| *byte == 0) {
        return Ok(String::from_utf8_lossy(data).into_owned());
    }
    let mut files = BTreeMap::new();
    let mut remaining = limit;
    for item in Archive::new(data).entries()? {
        let mut entry = item?;
        let path = entry
            .path()?
            .to_string_lossy()
            .trim_start_matches("./")
            .to_owned();
        if !entry.header().entry_type().is_file()
            || !Path::new(&path)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("tex"))
        {
            continue;
        }
        remaining = remaining
            .checked_sub(entry.size())
            .ok_or_else(|| fail("TeX sources exceed size limit"))?;
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf)?;
        files.insert(path, String::from_utf8_lossy(&buf).into_owned());
    }
    let (name, main) = files
        .iter()
        .filter(|&(_, body)| body.contains("\\begin{document}"))
        .max_by_key(|&(path, body)| (path.ends_with("main.tex"), body.len()))
        .ok_or_else(|| fail("No main TeX document"))?;
    let prefix = name
        .rsplit_once('/')
        .map_or(String::new(), |(dir, _)| format!("{dir}/"));
    let pattern = Regex::new(r"\\(?:input|include)\s*\{([^}]+)\}")
        .change_context(io::Error::other("Invalid TeX input pattern"))?;
    let mut content = main.clone();
    for _ in 0..files.len() {
        if !pattern.is_match(&content) {
            break;
        }
        let mut next = String::new();
        let mut offset = 0;
        for capture in pattern.captures_iter(&content) {
            let (full, [input]) = capture.extract();
            let matched = capture.get(0).unwrap();
            let key = format!(
                "{prefix}{}.tex",
                input.trim_start_matches("./").trim_end_matches(".tex")
            );
            let sub = files.get(&key).map_or(full, String::as_str);
            next.push_str(content.get(offset..matched.start()).unwrap());
            next.push_str(sub);
            if u64::try_from(next.len()).map_err(io::Error::other)? > limit {
                return Err(fail("Expanded TeX exceeds limit"));
            }
            offset = matched.end();
        }
        next.push_str(content.get(offset..).unwrap());
        if next == content {
            break;
        }
        content = next;
    }
    Ok(content)
}

async fn convert(input: String) -> Result<String> {
    let mut child = Command::new("pandoc")
        .args(["--sandbox", "--from=latex", "--to=gfm", "--wrap=none"])
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| fail("Pandoc stdin unavailable"))?;
    let writer = async move {
        stdin.write_all(input.as_bytes()).await?;
        stdin.shutdown().await
    };
    let ((), output) = tokio::try_join!(writer, child.wait_with_output())?;
    let message = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        return Err(fail(format!("Pandoc {}: {message}", output.status)));
    }
    if !message.is_empty() {
        warn!("{message}");
    }
    String::from_utf8(output.stdout).change_context(io::Error::other("Invalid Pandoc output"))
}

pub(super) async fn paper(web: &Web, path: &[&str]) -> Result<String> {
    let Some((&("abs" | "pdf" | "src" | "html" | "e-print"), id)) = path.split_first() else {
        return Err(fail("Expected arXiv paper URL"));
    };
    let slug = id.join("/");
    let number = slug.trim_end_matches(".pdf");
    let response = web.get(&format!("https://arxiv.org/src/{number}")).await?;
    let bytes = web.bytes(response).await?;
    let latex = source(&bytes, web.limits.archive_bytes)?;
    timeout(
        Duration::from_secs(web.limits.pandoc_seconds),
        convert(latex),
    )
    .await
    .change_context(io::Error::other("Pandoc timeout"))?
}
