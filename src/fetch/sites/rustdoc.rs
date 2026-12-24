use std::io;

use error_stack::ResultExt as _;
use sonic_rs::{JsonContainerTrait as _, JsonValueTrait as _, Value};

use super::archive::decompress;
use crate::{Result, fail, http::Web};

fn find(data: &Value, path: &[&str]) -> Result<String> {
    let Some((file, modules)) = path.split_last() else {
        return Ok(data
            .get("root")
            .ok_or_else(|| fail("Missing crate root"))?
            .to_string());
    };
    let mut expected = modules.to_vec();
    if *file != "index.html" {
        let item = file
            .trim_end_matches(".html")
            .split_once('.')
            .map_or(*file, |(_, name)| name);
        expected.push(item);
    }
    let paths = data
        .get("paths")
        .ok_or_else(|| fail("Missing Rustdoc paths"))?;
    for (id, entry) in paths.as_object().ok_or_else(|| fail("Invalid paths"))? {
        if entry.get("crate_id").as_u64() != Some(0) {
            continue;
        }
        if let Some(parts) = entry.get("path").as_array()
            && parts
                .iter()
                .skip(1)
                .filter_map(Value::as_str)
                .eq(expected.iter().copied())
        {
            return Ok(id.to_owned());
        }
    }
    Err(fail("Missing Rustdoc item"))
}

fn children<'doc>(index: &'doc Value, inner: &Value) -> Vec<&'doc Value> {
    let mut members = Vec::new();
    for key in ["items", "impls"] {
        if let Some(ids) = inner.get(key).as_array() {
            for id in ids {
                if let Some(item) = index.get(id.to_string().as_str()) {
                    if key == "items" {
                        members.push(item);
                    } else if let Some(implementation) = item.get("inner").get("impl")
                        && implementation.get("trait").is_null()
                    {
                        members.extend(children(index, implementation));
                    }
                }
            }
        }
    }
    members
}

fn render_item(data: &Value, path: &[&str]) -> Result<String> {
    let id = find(data, path)?;
    let index = data
        .get("index")
        .ok_or_else(|| fail("Missing Rustdoc index"))?;
    let item = index
        .get(id.as_str())
        .ok_or_else(|| fail("Missing documentation"))?;
    let name = item
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| fail("Unnamed item"))?;
    let doc = item.get("docs").and_then(Value::as_str).unwrap_or_default();
    let mut sections = vec![format!("# `{name}`\n\n{doc}")];
    if let Some(details) = item.get("inner").as_object() {
        for (_, inner) in details {
            for child in children(index, inner) {
                if let Some(label) = child.get("name").as_str() {
                    let description = child
                        .get("docs")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    sections.push(format!("## `{label}`\n\n{description}"));
                }
            }
        }
    }
    Ok(sections.join("\n\n"))
}

pub(super) async fn render(web: &Web, path: &[&str]) -> Result<String> {
    let route = path.strip_prefix(&["crate"]).unwrap_or(path);
    let Some((name, tail)) = route.split_first() else {
        return Err(fail("Missing crate name"));
    };
    let version = tail.first().copied().unwrap_or("latest");
    let subpath = tail.get(2..).unwrap_or_default();
    let response = web
        .get(&format!("https://docs.rs/crate/{name}/{version}/json.gz"))
        .await?;
    let bytes = web.bytes(response).await?;
    let json = decompress(&bytes, web.limits.archive_bytes)?;
    let data =
        sonic_rs::from_slice(&json).change_context(io::Error::other("Decoding Rustdoc JSON"))?;
    render_item(&data, subpath)
}
