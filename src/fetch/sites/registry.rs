use std::{
    io::{self, Read as _},
    path::Path,
};

use error_stack::ResultExt as _;
use sonic_rs::{JsonContainerTrait as _, JsonValueTrait as _, Value};
use tar::Archive;
use tracing::warn;

use super::archive::decompress;
use crate::{
    Result, fail,
    http::{Web, field},
};

fn file(archive: &[u8], path: &Path) -> Result<Option<String>> {
    for item in Archive::new(archive).entries()? {
        let mut entry = item?;
        if entry.header().entry_type().is_file() && entry.path()?.as_ref() == path {
            let mut body = String::new();
            entry.read_to_string(&mut body)?;
            return Ok(Some(body));
        }
    }
    Ok(None)
}

fn readme(archive: &[u8], root: &Path) -> Result<Option<String>> {
    let manifest =
        file(archive, &root.join("Cargo.toml"))?.ok_or_else(|| fail("Missing crate manifest"))?;
    let document: toml::Table =
        toml::from_str(&manifest).change_context(io::Error::other("Parsing crate manifest"))?;
    let setting = document
        .get("package")
        .ok_or_else(|| fail("Missing package metadata"))?
        .get("readme");
    match setting {
        Some(&toml::Value::Boolean(false)) => Ok(None),
        Some(value) if value.is_str() => {
            let name = value.as_str().ok_or_else(|| fail("Invalid readme path"))?;
            let path = root.join(name);
            let body =
                file(archive, &path)?.ok_or_else(|| fail(format!("Missing README {name}")))?;
            Ok(Some(body))
        }
        Some(&toml::Value::Boolean(true)) | None => {
            for name in ["README.md", "README.txt", "README"] {
                if let Some(body) = file(archive, &root.join(name))? {
                    return Ok(Some(body));
                }
            }
            Ok(None)
        }
        Some(_) => Err(fail("Invalid package.readme")),
    }
}

pub(super) async fn render(web: &Web, name: &str, version: Option<&str>) -> Result<String> {
    let data = web
        .lookup(&format!("https://crates.io/api/v1/crates/{name}"))
        .await?;
    let info = data.get("crate").ok_or_else(|| fail("Missing crate"))?;
    let release = match version {
        Some(s) => s,
        None => field(info, "max_stable_version")?,
    };
    let versions = data
        .get("versions")
        .ok_or_else(|| fail("Missing releases"))?;
    let selected = versions
        .as_array()
        .ok_or_else(|| fail("Invalid releases"))?
        .iter()
        .find(|record| record.get("num").as_str() == Some(release))
        .ok_or_else(|| fail(format!("Unknown release {release}")))?;
    let canonical = field(selected, "crate")?;
    let download = field(selected, "dl_path")?;
    let response = web.get(&format!("https://crates.io{download}")).await?;
    let bytes = web.bytes(response).await?;
    let archive = decompress(&bytes, web.limits.archive_bytes)?;
    let root = format!("{canonical}-{release}");
    let description = selected
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mut sections = vec![format!(
        "# {canonical} {release}\n\n{description}\n\n`cargo add {canonical}@{release}`"
    )];
    if let Some(body) = readme(&archive, Path::new(&root))? {
        sections.push(body);
    } else {
        warn!("No README published for {root}");
    }
    if let Some(repo) = selected.get("repository").as_str() {
        sections.push(repo.to_owned());
    }
    Ok(sections.join("\n\n"))
}
