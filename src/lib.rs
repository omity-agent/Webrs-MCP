extern crate alloc;

mod filters;
pub mod results;
use results::Hit;

use clap::ValueEnum;
use error_stack::Report;
use sonic_rs::{JsonValueTrait as _, Value, json};
use std::io;
pub type Failure = Report<io::Error>;
pub type Result<T> = core::result::Result<T, Failure>;

#[inline]
pub fn fail<Message>(message: Message) -> Failure
where
    Message: Into<String>,
{
    Report::new(io::Error::other(message.into()))
}

#[derive(Clone, Copy, ValueEnum, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Provider {
    Octen,
    Keenable,
    Exa,
    Firecrawl,
    Tinyfish,
}

#[inline]
pub fn field<'data>(value: &'data Value, name: &str) -> Result<&'data str> {
    value
        .get(name)
        .ok_or_else(|| fail(format!("Missing {name}")))?
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| fail(format!("Missing or empty {name}")))
}
pub struct Extraction {
    pub endpoint: &'static str,
    pub body: Value,
    pub key: &'static str,
}

impl Provider {
    #[must_use]
    #[inline]
    pub fn extraction(self, url: &str) -> Extraction {
        let (endpoint, body, key) = match self {
            Self::Octen => (
                "https://api.octen.ai/extract",
                json!({"urls":[url],"format":"markdown"}),
                "full_content",
            ),
            Self::Keenable => (
                "https://api.keenable.ai/v1/fetch",
                json!({"urls":[url]}),
                "content",
            ),
            Self::Exa => (
                "https://api.exa.ai/contents",
                json!({"urls":[url],"text":true}),
                "text",
            ),
            Self::Firecrawl => (
                "https://api.firecrawl.dev/v2/scrape",
                json!({"url":url,"formats":["markdown"]}),
                "markdown",
            ),
            Self::Tinyfish => (
                "https://api.fetch.tinyfish.ai",
                json!({"urls":[url],"format":"markdown"}),
                "text",
            ),
        };
        Extraction {
            endpoint,
            body,
            key,
        }
    }
    #[inline]
    pub fn search_request(
        self,
        query: &str,
        count: usize,
        page: u8,
    ) -> Result<(&'static str, Value)> {
        if query.trim().is_empty() {
            return Err(fail("Empty query"));
        }
        Ok(filters::Query::new(self, query)?.payload(self, count, page))
    }
    #[inline]
    pub fn search_results(self, response: &Value, count: usize) -> Result<Vec<Hit>> {
        results::rows(self, response)?
            .iter()
            .take(count)
            .map(|row| results::hit(self, row))
            .collect()
    }
}

impl Extraction {
    #[inline]
    pub fn content(&self, response: &Value) -> Result<String> {
        let data = response.get("data").unwrap_or(response);
        let document = if self.key == "markdown" {
            data
        } else {
            data.get("results")
                .ok_or_else(|| fail("Missing fetch results"))?
                .get(0)
                .ok_or_else(|| fail("Empty fetch results"))?
        };
        if let Some(reason) = document
            .get("error_message")
            .or_else(|| document.get("error"))
            .as_str()
        {
            return Err(fail(reason));
        }
        field(document, self.key).map(str::to_owned)
    }
}
