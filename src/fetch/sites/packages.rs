use sonic_rs::JsonValueTrait as _;

use crate::{
    Result, fail,
    http::{Web, field},
};

pub(super) async fn render(web: &Web, host: &str, path: &[&str]) -> Result<String> {
    let (section, rest) = path
        .split_first()
        .ok_or_else(|| fail("Missing package name"))?;
    match (host, *section) {
        ("pypi.org", "project") => {
            let (name, version_path) = rest
                .split_first()
                .ok_or_else(|| fail("Missing PyPI project"))?;
            let slug = match *version_path {
                [] => name.to_string(),
                [release] => format!("{name}/{release}"),
                _ => return Err(fail("Invalid PyPI path")),
            };
            let data = web
                .lookup(&format!("https://pypi.org/pypi/{slug}/json"))
                .await?;
            let info = data
                .get("info")
                .ok_or_else(|| fail("Missing package info"))?;
            let description = field(info, "summary")?;
            let body = info
                .get("description")
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let version = field(info, "version")?;
            let python = info
                .get("requires_python")
                .as_str()
                .unwrap_or_default()
                .to_owned();
            Ok(format!(
                "# {name} {version}\n\n{description}\n\n`pip install {name}=={version}` · Python {python}\n\n{body}"
            ))
        }
        ("npmjs.com", "package") => {
            let size = if rest.first().is_some_and(|s| s.starts_with('@')) {
                2
            } else {
                1
            };
            let (package, tail) = rest
                .split_at_checked(size)
                .ok_or_else(|| fail("Missing npm name"))?;
            let name = package.join("%2F");
            let data = web
                .lookup(&format!("https://registry.npmjs.org/{name}"))
                .await?;
            let tags = data
                .get("dist-tags")
                .ok_or_else(|| fail("Missing npm tags"))?;
            let version = match *tail {
                [] => field(tags, "latest")?,
                ["v", release] => release,
                _ => return Err(fail("Invalid npm path")),
            };
            let versions = data
                .get("versions")
                .ok_or_else(|| fail("Missing npm versions"))?;
            let info = versions
                .get(version)
                .ok_or_else(|| fail("Unknown npm release"))?;
            let title = field(info, "name")?;
            let summary = info
                .get("description")
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let readme = data.get("readme").as_str().unwrap_or_default().to_owned();
            Ok(format!(
                "# {title} {version}\n\n{summary}\n\n`npm install {title}@{version}`\n\n{readme}"
            ))
        }
        ("crates.io", "crates") => {
            let (name, tail) = rest.split_first().ok_or_else(|| fail("Missing crate"))?;
            super::registry::render(web, name, tail.first().copied()).await
        }
        _ => Err(fail("Unsupported package URL")),
    }
}
