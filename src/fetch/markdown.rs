use alloc::borrow::Cow;
use core::time::Duration;
use std::{collections::HashSet, io};

use error_stack::ResultExt as _;
use futures_util::future::join_all;
use reqwest::{Response, Url, header::ACCEPT};
use tracing::debug;
use uuid::Uuid;

use super::{direct, mime, text};
use crate::{Result, fail, http::Web};

fn variant(url: &Url, suffix: &str) -> Url {
    let mut target = url.clone();
    target.set_path(&format!("{}{suffix}", url.path().trim_end_matches('/')));
    target.set_fragment(None);
    target
}

async fn request(web: &Web, target: Url) -> Result<Response> {
    debug!("Probing {target}");
    web.client
        .get(target)
        .header(ACCEPT, "text/markdown")
        .timeout(Duration::from_secs(web.limits.probe_seconds))
        .send()
        .await
        .change_context(io::Error::other("Markdown probe failed"))
}

fn similar(left: &str, right: &str, limit: usize) -> f64 {
    let grams = |input: &str| -> HashSet<[u8; 4]> {
        input
            .as_bytes()
            .array_windows::<4>()
            .take(limit)
            .copied()
            .collect()
    };
    if left == right {
        return 1.0;
    }
    let a = grams(left);
    let b = grams(right);
    let total = a.len() + b.len();
    if total == 0 {
        return 0.0;
    }
    2.0 * f64::from(u32::try_from(a.intersection(&b).count()).unwrap())
        / f64::from(u32::try_from(total).unwrap())
}

async fn candidate(web: &Web, response: Response, negotiated: bool) -> Result<String> {
    let kind = mime(&response).to_ascii_lowercase();
    if !response.status().is_success()
        || !(kind == "text/markdown"
            || kind == "text/x-markdown"
            || negotiated
                && matches!(
                    kind.as_str(),
                    "" | "text/plain" | "application/octet-stream"
                ))
    {
        return Err(fail(format!("{} {kind}", response.status())));
    }
    text(web, response).await
}

async fn baseline(web: &Web, target: Url) -> Result<String> {
    let response = request(web, target).await?;
    if matches!(response.status().as_u16(), 404 | 410) {
        return Ok(String::new());
    }
    if !response.status().is_success() {
        return Err(fail(format!("Missing page check: {}", response.status())));
    }
    let bytes = web.bytes(response).await?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

enum Page {
    Direct(String),
    Markdown(Url, String),
}

async fn inspect(web: &Web, base: &Url, target: Url) -> Result<Page> {
    let response = request(web, target.clone()).await?;
    let location = response.url().clone();
    if location != target
        && location != *base
        && let Some(body) = direct(web, &location).await
    {
        return Ok(Page::Direct(body));
    }
    Ok(Page::Markdown(
        location,
        candidate(web, response, true).await?,
    ))
}

pub(super) async fn probe(
    web: &Web,
    url: &Url,
    ordinary: Option<Response>,
    threshold: f64,
) -> Option<String> {
    let missing = variant(url, &format!("/{}", Uuid::new_v4()));
    let variants = [
        url.clone(),
        variant(url, ".md"),
        variant(url, "/index.md"),
        variant(url, "/llm.txt"),
    ];
    let requests = join_all(variants.into_iter().map(|target| inspect(web, url, target)));
    let native = async {
        let page = ordinary?;
        Some(
            candidate(web, page, false)
                .await
                .map(|body| Page::Markdown(url.clone(), body)),
        )
    };
    let (pages, control, original) = tokio::join!(requests, baseline(web, missing.clone()), native);
    let mut found = Vec::new();
    for page in original.into_iter().chain(pages) {
        match page {
            Ok(Page::Direct(body)) => return Some(body),
            Ok(Page::Markdown(location, body)) => found.push((location, body)),
            Err(reason) => debug!("Rejected Markdown: {reason:?}"),
        }
    }
    let missing_body = match control {
        Ok(body) => body.replace(missing.path(), "<path>"),
        Err(reason) => {
            debug!("No reliable missing-page baseline: {reason:?}");
            return None;
        }
    };
    for (location, body) in found {
        if !missing_body.is_empty() {
            let normalized = if location.path() == "/" {
                Cow::Borrowed(body.as_str())
            } else {
                Cow::Owned(body.replace(location.path(), "<path>"))
            };
            let score = similar(&normalized, &missing_body, web.limits.comparison_bytes);
            debug!("{location}: soft 404 similarity {score:.3}");
            if score > threshold {
                continue;
            }
        }
        return Some(body);
    }
    None
}
