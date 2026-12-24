use core::time::Duration;
mod markdown;
mod sites;

use std::io;

use error_stack::ResultExt as _;
use reqwest::{Response, Url, header::CONTENT_TYPE};
use tracing::{debug, info, warn};

use crate::{Result, fail, http::Web, provider};

async fn direct(web: &Web, url: &Url) -> Option<String> {
    match sites::read(web, url).await {
        Ok(Some(body)) if !body.trim().is_empty() => {
            info!("Using site interface");
            Some(body)
        }
        Ok(Some(_)) => {
            warn!("Empty site response");
            None
        }
        Ok(None) => None,
        Err(reason) => {
            warn!("Site interface failed: {reason:?}");
            None
        }
    }
}

pub(crate) async fn read(web: &Web, mut url: Url, threshold: f64) -> Result<String> {
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(fail("Expected an HTTP(S) URL without credentials"));
    }
    if !(0.0_f64..=1.0_f64).contains(&threshold) {
        return Err(fail("Threshold must be between 0 and 1"));
    }
    if let Some(body) = direct(web, &url).await {
        return Ok(body);
    }
    let ordinary = web
        .client
        .get(url.clone())
        .timeout(Duration::from_secs(web.limits.probe_seconds))
        .send()
        .await;
    let response = match ordinary {
        Ok(page) => {
            if url != *page.url() {
                debug!("Redirected to {}", page.url());
                url = page.url().clone();
                if let Some(body) = direct(web, &url).await {
                    return Ok(body);
                }
            }
            Some(page)
        }
        Err(reason) => {
            debug!("Ordinary GET failed: {reason}");
            None
        }
    };
    if let Some(body) = markdown::probe(web, &url, response, threshold).await {
        info!("Using Markdown supplied by site");
        return Ok(body);
    }
    info!("No direct content; fetching via provider");
    provider::fetch(web, url.as_str()).await
}

fn mime(response: &Response) -> &str {
    response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .unwrap_or_default()
        .trim()
}

fn html(text: &str) -> bool {
    let start = text.trim_start_matches(['\u{feff}', ' ', '\t', '\r', '\n']);
    let prefix = start
        .chars()
        .take(1024)
        .collect::<String>()
        .to_ascii_lowercase();
    prefix.starts_with("<!doctype html")
        || prefix.starts_with("<html")
        || prefix.starts_with("<head>")
        || prefix.starts_with("<script")
        || prefix.starts_with("<meta ")
        || prefix.starts_with("<title>")
        || prefix.starts_with("<main")
        || prefix.starts_with("<div") && prefix.contains("</div>")
        || prefix.starts_with("<body")
        || prefix.starts_with("<!--") && prefix.contains("<html")
        || prefix.starts_with("<?xml") && prefix.contains("<html")
}

async fn plain(web: &Web, response: Response) -> Result<String> {
    let data = web.bytes(response).await?;
    let body = String::from_utf8(data).change_context(io::Error::other("Not UTF-8"))?;
    if body.trim().is_empty() || body.contains('\0') {
        return Err(fail("Empty or binary content"));
    }
    Ok(body)
}

async fn text(web: &Web, response: Response) -> Result<String> {
    let body = plain(web, response).await?;
    if html(&body) {
        return Err(fail("Unexpected HTML content"));
    }
    Ok(body)
}
