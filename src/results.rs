use serde::Serialize;
use sonic_rs::{JsonContainerTrait as _, JsonValueTrait as _, Value};

use super::Provider;
use crate::{Result, fail};

pub(super) fn rows(provider: Provider, response: &Value) -> Result<&[Value]> {
    let data = response.get("data").unwrap_or(response);
    let key = if provider == Provider::Firecrawl {
        "web"
    } else {
        "results"
    };
    let entries = data
        .get(key)
        .ok_or_else(|| fail(format!("Missing {key}")))?;
    let array = entries
        .as_array()
        .ok_or_else(|| fail("Expected a results array"))?;
    Ok(array)
}

#[derive(Serialize)]
pub struct Hit {
    title: Option<String>,
    date: Option<String>,
    url: String,
    summary: String,
}

pub(super) fn hit(provider: Provider, row: &Value) -> Result<Hit> {
    let (date, summary) = match provider {
        Provider::Octen => ("time_published", "highlight"),
        Provider::Keenable => ("published_at", "snippet"),
        Provider::Exa => ("publishedDate", "highlights"),
        Provider::Tinyfish => ("date", "snippet"),
        Provider::Firecrawl => ("date", "description"),
    };
    let excerpt = row.get(summary).as_array().map_or_else(
        || row.get(summary).as_str().unwrap_or_default().to_owned(),
        |lines| {
            lines
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n")
        },
    );
    Ok(Hit {
        title: row.get("title").as_str().map(str::to_owned),
        date: row.get(date).as_str().map(str::to_owned),
        url: crate::field(row, "url")?.to_owned(),
        summary: excerpt,
    })
}
