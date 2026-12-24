use alloc::collections::BTreeMap;
use std::io;

use error_stack::ResultExt as _;
use regex::Regex;
use sonic_rs::{Value, json};
use tracing::debug;

use super::Provider;
use crate::Result;

#[derive(Default)]
pub(super) struct Query {
    text: String,
    include: Vec<String>,
    exclude: Vec<String>,
}

impl Query {
    pub(super) fn new(provider: Provider, original: &str) -> Result<Self> {
        let tokens = Regex::new(r#"(?:[^\s"]|"(?:\\.|[^"\\])*")+"#)
            .change_context(io::Error::other("Invalid token pattern"))?;
        let mut words = Vec::<&str>::new();
        let mut parsed = Self::default();
        for token in tokens.find_iter(original).map(|m| m.as_str()) {
            if let Some((operator, domain)) = token.split_once(':')
                && operator.eq_ignore_ascii_case("site")
                && !domain.is_empty()
            {
                if words
                    .last()
                    .is_some_and(|word| word.eq_ignore_ascii_case("NOT"))
                {
                    words.pop();
                    parsed.exclude.push(domain.to_owned());
                } else {
                    parsed.include.push(domain.to_owned());
                }
            } else {
                words.push(token);
            }
        }
        let raw = words.is_empty()
            || (parsed.include.is_empty() && parsed.exclude.is_empty())
            || match provider {
                Provider::Keenable => parsed.include.len() > 1,
                Provider::Firecrawl => !parsed.include.is_empty() && !parsed.exclude.is_empty(),
                Provider::Octen | Provider::Exa | Provider::Tinyfish => false,
            };
        if raw {
            return Ok(Self {
                text: original.to_owned(),
                ..Self::default()
            });
        }
        parsed.text = words.join(" ");
        debug!(
            "Included: {:?}, excluded: {:?}",
            parsed.include, parsed.exclude
        );
        Ok(parsed)
    }

    pub(super) fn tinyfish(&self, page: u8) -> BTreeMap<&'static str, String> {
        let mut params = BTreeMap::from([("query", self.text.clone()), ("page", page.to_string())]);
        for (name, list) in [
            ("include_domains", &self.include),
            ("exclude_domains", &self.exclude),
        ] {
            if !list.is_empty() {
                params.insert(name, list.join(","));
            }
        }
        params
    }

    pub(super) fn payload(
        &self,
        provider: Provider,
        count: usize,
        page: u8,
    ) -> (&'static str, Value) {
        let (endpoint, limit, inc, exc) = match provider {
            Provider::Octen => (
                "https://api.octen.ai/search",
                "count",
                "include_domains",
                "exclude_domains",
            ),
            Provider::Keenable => (
                "https://api.keenable.ai/v1/search",
                "max_results",
                "site",
                "exclude_domains",
            ),
            Provider::Exa => (
                "https://api.exa.ai/search",
                "numResults",
                "includeDomains",
                "excludeDomains",
            ),
            Provider::Firecrawl => (
                "https://api.firecrawl.dev/v2/search",
                "limit",
                "includeDomains",
                "excludeDomains",
            ),
            Provider::Tinyfish => {
                return ("https://api.search.tinyfish.ai", json!(self.tinyfish(page)));
            }
        };
        let mut params = BTreeMap::from([("query", json!(self.text)), (limit, json!(count))]);
        if let Some(first) = self.include.first() {
            params.insert(
                inc,
                if provider == Provider::Keenable {
                    json!(first)
                } else {
                    json!(self.include)
                },
            );
        }
        if !self.exclude.is_empty() {
            params.insert(exc, json!(self.exclude));
        }
        if provider == Provider::Exa {
            params.insert("contents", json!({"highlights":true}));
        }
        (endpoint, json!(params))
    }
}
