use super::{decoding, expansion};
use crate::{Result, config::ArxivConfig, error::AppError};
use alloc::collections::BTreeMap;
use core::cmp::Reverse;
use flate2::read::MultiGzDecoder;
use std::{
    io::{Cursor, Read as _},
    path::Component,
};
pub(super) fn prepare(body: &[u8], config: &ArxivConfig) -> Result<String> {
    let unpacked = if body.starts_with(&[0x1f, 0x8b]) {
        let max_bytes = u64::try_from(config.max_unpacked_bytes)
            .map_err(|error| AppError::config(format!("arxiv.max_unpacked_bytes: {error}")))?;
        let limit = max_bytes
            .checked_add(1)
            .ok_or_else(|| AppError::config("arxiv.max_unpacked_bytes is too large"))?;
        let mut decoded = Vec::new();
        MultiGzDecoder::new(body)
            .take(limit)
            .read_to_end(&mut decoded)
            .map_err(|error| AppError::upstream(format!("Invalid arXiv gzip source: {error}")))?;
        decoded
    } else {
        body.to_vec()
    };
    if unpacked.len() > config.max_unpacked_bytes {
        return Err(AppError::upstream(
            "arXiv unpacked source exceeds the byte limit.",
        ));
    }
    let files = if content_inspector::inspect(&unpacked).is_text() {
        let source = decoding::text(&unpacked, "source.tex", config.max_unpacked_bytes)?;
        BTreeMap::from([("source.tex".to_owned(), source)])
    } else {
        read_archive(&unpacked, config)?
    };
    let main = main_file(&files)?;
    expansion::flatten(&main, &files, config)
}
fn read_archive(body: &[u8], config: &ArxivConfig) -> Result<BTreeMap<String, String>> {
    let mut archive = tar::Archive::new(Cursor::new(body));
    let entries = archive.entries().map_err(|error| archive_error(&error))?;
    let mut files = BTreeMap::new();
    let mut decoded_bytes = 0;
    let max_file_bytes = u64::try_from(config.max_unpacked_bytes)
        .map_err(|error| AppError::config(format!("arxiv.max_unpacked_bytes: {error}")))?;
    for (index, result) in entries.enumerate() {
        if index >= config.max_files {
            return Err(AppError::upstream(
                "arXiv source exceeds the file count limit.",
            ));
        }
        let mut entry = result.map_err(|error| archive_error(&error))?;
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            continue;
        }
        if !kind.is_file() {
            return Err(AppError::upstream(
                "arXiv source contains a non-regular file.",
            ));
        }
        let path = entry
            .path()
            .map_err(|error| archive_error(&error))?
            .into_owned();
        if path
            .components()
            .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
        {
            return Err(AppError::upstream(
                "arXiv source contains an unsafe file path.",
            ));
        }
        if !path.extension().is_some_and(|extension| {
            ["tex", "ltx", "latex", "sty", "cls", "bbl"]
                .iter()
                .any(|expected| extension.eq_ignore_ascii_case(expected))
        }) {
            continue;
        }
        if entry.size() > max_file_bytes {
            return Err(AppError::upstream(
                "arXiv source file exceeds the byte limit.",
            ));
        }
        let mut bytes = Vec::new();
        entry
            .read_to_end(&mut bytes)
            .map_err(|error| archive_error(&error))?;
        let name = path
            .components()
            .filter_map(|component| match component {
                Component::Normal(segment) => Some(segment.to_string_lossy().into_owned()),
                Component::Prefix(_)
                | Component::RootDir
                | Component::CurDir
                | Component::ParentDir => None,
            })
            .collect::<Vec<_>>()
            .join("/");
        let text = decoding::text(
            &bytes,
            &name,
            config.max_unpacked_bytes.saturating_sub(decoded_bytes),
        )?;
        decoded_bytes += text.len();
        if files.insert(name, text).is_some() {
            return Err(AppError::upstream(
                "arXiv source contains duplicate file paths.",
            ));
        }
    }
    Ok(files)
}
fn main_file(files: &BTreeMap<String, String>) -> Result<String> {
    const DOCUMENT_START: &str = "\\begin{document}";
    let candidates = files.iter().filter_map(|(name, text)| {
        let mut document = false;
        let mut class = false;
        for line in text.lines().map(str::trim_start) {
            document |= line.starts_with(DOCUMENT_START);
            class |= line.starts_with("\\documentclass") || line.starts_with("\\documentstyle");
        }
        (document || class).then_some(((document, class), name))
    });
    let mut ranked = candidates.collect::<Vec<_>>();
    ranked.sort_by_key(|entry| Reverse(entry.0));
    let Some(&(score, name)) = ranked.first() else {
        return Err(AppError::upstream(
            "arXiv source has no LaTeX main document.",
        ));
    };
    if ranked.get(1).is_some_and(|other| other.0 == score) {
        return Err(AppError::upstream(
            "arXiv source has multiple LaTeX main documents.",
        ));
    }
    Ok(name.clone())
}
fn archive_error(error: &std::io::Error) -> AppError {
    AppError::upstream(format!("Invalid arXiv source archive: {error}"))
}
