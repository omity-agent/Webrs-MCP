mod archive;
mod community;
mod packages;
mod registry;
mod repositories;
mod rustdoc;

use std::io;

use error_stack::ResultExt as _;
use percent_encoding::percent_decode_str;
use reqwest::{Url, header::ACCEPT};
use sonic_rs::JsonValueTrait as _;

use super::{mime, text};
use crate::{
    Result, fail,
    http::{Web, field, send},
};

pub(super) async fn read(web: &Web, url: &Url) -> Result<Option<String>> {
    let host = url
        .host_str()
        .unwrap_or_default()
        .trim_start_matches("www.");
    let parts = url.path().trim_matches('/').split('/').collect::<Vec<_>>();
    let path = parts.as_slice();
    let article = match host {
        "github.com"
        | "raw.githubusercontent.com"
        | "huggingface.co"
        | "gitlab.com"
        | "bitbucket.org" => repositories::read(web, host, path).await?,
        "learn.microsoft.com" => learn(web, url).await?,
        "arxiv.org" | "export.arxiv.org" => archive::paper(web, path).await?,
        "docs.rs" => rustdoc::render(web, path).await?,
        "pypi.org" | "npmjs.com" | "crates.io" => packages::render(web, host, path).await?,
        "stackoverflow.com" => community::question(web, path).await?,
        _ if url.path().starts_with("/wiki/")
            || url.path().ends_with("/index.php")
                && url.query_pairs().any(|(k, _)| k == "title") =>
        {
            wiki(web, url).await?
        }
        _ => return Ok(None),
    };
    Ok(Some(article))
}

async fn learn(web: &Web, url: &Url) -> Result<String> {
    let response = send(web.client.get(url.clone()).header(ACCEPT, "text/markdown")).await?;
    if !mime(&response).eq_ignore_ascii_case("text/markdown") {
        return Err(fail("Learn did not return Markdown"));
    }
    let body = text(web, response).await?;
    let clean = body.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    if let Some(rest) = clean.strip_prefix("---\n")
        && let Some((_, content)) = rest.split_once("\n---\n")
    {
        return Ok(content.trim_start().to_owned());
    }
    Ok(clean)
}

async fn wiki(web: &Web, url: &Url) -> Result<String> {
    let (title, script) = if let Some(slug) = url.path().strip_prefix("/wiki/") {
        let page = percent_decode_str(slug)
            .decode_utf8()
            .change_context(io::Error::other("Invalid page title"))?;
        let hostname = url.host_str().unwrap_or_default();
        let script = if hostname.ends_with(".fandom.com") {
            "/api.php"
        } else {
            "/w/api.php"
        };
        (page.into_owned(), script.to_owned())
    } else {
        let (_, name) = url
            .query_pairs()
            .find(|pair| pair.0 == "title")
            .ok_or_else(|| fail("Missing wiki title"))?;
        (
            name.into_owned(),
            url.path().replace("index.php", "api.php"),
        )
    };
    let mut endpoint = url.clone();
    endpoint.set_path(&script);
    endpoint.set_query(None);
    endpoint.set_fragment(None);
    let data = web
        .json(web.client.get(endpoint).query(&[
            ("action", "parse"),
            ("page", title.as_str()),
            ("prop", "wikitext"),
            ("format", "json"),
            ("formatversion", "2"),
            ("redirects", "1"),
        ]))
        .await?;
    let page = data.get("parse").ok_or_else(|| fail("Missing wiki page"))?;
    field(page, "wikitext").map(str::to_owned)
}
