use webrs::Provider;

use std::{env, io};

use clap::ValueEnum as _;
use error_stack::ResultExt as _;
use reqwest::{
    RequestBuilder,
    header::{CONTENT_TYPE, HeaderValue},
};
use sonic_rs::{JsonValueTrait as _, Value};
use tracing::{debug, info};

use crate::{Result, fail, http::Web};

struct Account {
    provider: Provider,
    secret: HeaderValue,
}

impl Account {
    fn load() -> Result<Self> {
        let name = env::var("WEBRS_PROVIDER").change_context(io::Error::other(
            "Set WEBRS_PROVIDER to octen, keenable, exa, firecrawl or tinyfish",
        ))?;
        let provider = Provider::from_str(&name, true).map_err(fail)?;
        let variable = format!("{}_API_KEY", name.to_ascii_uppercase());
        let key =
            env::var(&variable).change_context(io::Error::other(format!("Set {variable}")))?;
        if key.trim().is_empty() {
            return Err(fail(format!("Empty {variable}")));
        }
        let credential = if provider == Provider::Firecrawl {
            format!("Bearer {key}")
        } else {
            key
        };
        let mut secret = HeaderValue::from_str(&credential)
            .change_context(io::Error::other("Invalid API key"))?;
        secret.set_sensitive(true);
        info!("Using {provider:?}");
        Ok(Self { provider, secret })
    }

    fn auth(&self, request: RequestBuilder) -> RequestBuilder {
        if self.provider == Provider::Firecrawl {
            request.header("authorization", self.secret.clone())
        } else {
            request.header("x-api-key", self.secret.clone())
        }
    }

    async fn post(&self, web: &Web, url: &str, body: &Value) -> Result<Value> {
        debug!("POST {url}");
        let payload =
            sonic_rs::to_vec(body).change_context(io::Error::other("Encoding API request"))?;
        let response = web
            .json(
                self.auth(web.api.post(url))
                    .header(CONTENT_TYPE, "application/json")
                    .body(payload),
            )
            .await?;
        if response.get("success").as_bool() == Some(false)
            || response.get("code").as_i64().is_some_and(|code| code != 0)
        {
            return Err(fail(format!(
                "Provider rejected request: {}",
                response
                    .get("msg")
                    .or_else(|| response.get("error"))
                    .as_str()
                    .unwrap_or("unknown error")
            )));
        }
        Ok(response)
    }
}

pub(crate) async fn fetch(web: &Web, url: &str) -> Result<String> {
    let account = Account::load()?;
    let plan = account.provider.extraction(url);
    let response = account.post(web, plan.endpoint, &plan.body).await?;
    plan.content(&response)
}

pub(crate) async fn search(web: &Web, query: &str, count: usize) -> Result<String> {
    let account = Account::load()?;
    let provider = account.provider;
    let mut hits = Vec::new();
    for page in 0..=10 {
        let (endpoint, body) = provider.search_request(query, count, page)?;
        let response = if provider == Provider::Tinyfish {
            debug!("TinySearch page {page}");
            let request = web.api.get(endpoint).query(&body);
            web.json(account.auth(request)).await?
        } else {
            account.post(web, endpoint, &body).await?
        };
        let batch = provider.search_results(&response, count - hits.len())?;
        if batch.is_empty() {
            break;
        }
        hits.extend(batch);
        if hits.len() == count || provider != Provider::Tinyfish {
            break;
        }
    }
    sonic_rs::to_string(&hits).change_context(io::Error::other("Encoding results"))
}
