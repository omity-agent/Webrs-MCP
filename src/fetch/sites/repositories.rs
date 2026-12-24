use crate::{
    Result, fail,
    fetch::{mime, plain},
    http::Web,
};

fn raw(host: &str, path: &[&str]) -> Result<String> {
    let unsupported = || fail("Unsupported repository path");
    if host == "raw.githubusercontent.com" {
        return Ok(format!("https://{host}/{}", path.join("/")));
    }
    let (base, tail, default_branch) = match host {
        "github.com" | "bitbucket.org" => {
            let (&[owner, repo], tail) = path.split_first_chunk().ok_or_else(unsupported)?;
            let base = if host == "github.com" {
                format!("https://raw.githubusercontent.com/{owner}/{repo}")
            } else {
                format!("https://{host}/{owner}/{repo}/raw")
            };
            (base, tail, "HEAD")
        }
        "gitlab.com" => {
            let split = path
                .iter()
                .position(|part| *part == "-")
                .unwrap_or(path.len());
            let (repo, tail) = path.split_at(split);
            (
                format!("https://{host}/{}/-/raw", repo.join("/")),
                tail.strip_prefix(&["-"]).unwrap_or(tail),
                "HEAD",
            )
        }
        "huggingface.co" => {
            let split = path
                .iter()
                .position(|part| matches!(*part, "blob" | "resolve" | "tree"))
                .unwrap_or(path.len());
            let (repo, tail) = path.split_at(split);
            (
                format!("https://{host}/{}/resolve", repo.join("/")),
                tail,
                "main",
            )
        }
        _ => return Err(unsupported()),
    };
    if tail.is_empty() || tail == ["src"] {
        return Ok(format!("{base}/{default_branch}/README.md"));
    }
    let (&[action, branch], rest) = tail.split_first_chunk().ok_or_else(unsupported)?;
    let file = rest.join("/");
    match action {
        "blob" | "resolve" | "raw" | "src" | "tree" if rest.is_empty() => {
            Ok(format!("{base}/{branch}/README.md"))
        }
        "blob" | "resolve" | "raw" | "src" => Ok(format!("{base}/{branch}/{file}")),
        "tree" => Ok(format!("{base}/{branch}/{file}/README.md")),
        _ => Err(unsupported()),
    }
}

pub(super) async fn read(web: &Web, host: &str, path: &[&str]) -> Result<String> {
    let target = raw(host, path)?;
    let response = web.get(&target).await?;
    if mime(&response).eq_ignore_ascii_case("text/html") {
        return Err(fail("Not a raw file"));
    }
    plain(web, response).await
}
