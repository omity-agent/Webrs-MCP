use core::time::Duration;
use std::io;

use error_stack::ResultExt as _;
use reqwest::{Client, RequestBuilder, Response, redirect::Policy};
use serde::Deserialize;
use sonic_rs::Value;
use tracing::debug;
pub(crate) use webrs::field;

use crate::{Result, fail};

#[derive(Deserialize)]
pub(crate) struct Limits {
    pub(crate) request_seconds: u64,
    pub(crate) probe_seconds: u64,
    pub(crate) comparison_bytes: usize,
    pub(crate) pandoc_seconds: u64,
    pub(crate) response_bytes: usize,
    pub(crate) archive_bytes: u64,
    pub(crate) redirects: usize,
}

pub(crate) struct Web {
    pub(crate) client: Client,
    pub(crate) api: Client,
    pub(crate) limits: Limits,
}

impl Web {
    pub(crate) fn new() -> Result<Self> {
        let limits: Limits = serde_saphyr::from_str(include_str!("../config/limits.yaml"))
            .change_context(io::Error::other("Invalid limits"))?;
        let client = |policy| {
            Client::builder()
                .user_agent(concat!("Webrs/", env!("CARGO_PKG_VERSION")))
                .timeout(Duration::from_secs(limits.request_seconds))
                .redirect(policy)
                .build()
                .change_context(io::Error::other("Creating HTTP client"))
        };
        Ok(Self {
            client: client(Policy::limited(limits.redirects))?,
            api: client(Policy::none())?,
            limits,
        })
    }

    pub(crate) async fn bytes(&self, mut response: Response) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .change_context(io::Error::other("Reading HTTP body"))?
        {
            if chunk.len() > self.limits.response_bytes - bytes.len() {
                return Err(fail("Response too large"));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }

    pub(crate) async fn get(&self, url: &str) -> Result<Response> {
        debug!("GET {url}");
        send(self.client.get(url)).await
    }

    pub(crate) async fn json(&self, request: RequestBuilder) -> Result<Value> {
        let bytes = self.bytes(send(request).await?).await?;
        sonic_rs::from_slice(&bytes).change_context(io::Error::other("Decoding JSON response"))
    }

    pub(crate) async fn lookup(&self, url: &str) -> Result<Value> {
        debug!("GET {url}");
        self.json(self.client.get(url)).await
    }
}

pub(crate) async fn send(request: RequestBuilder) -> Result<Response> {
    let response = request
        .send()
        .await
        .change_context(io::Error::other("Sending request"))?;
    debug!("{} {}", response.status(), response.url());
    if !response.status().is_success() {
        return Err(fail(format!(
            "HTTP {} from {}",
            response.status(),
            response.url()
        )));
    }
    Ok(response)
}
