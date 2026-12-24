use core::convert::Infallible;
use http_body_util::Full;
use hyper::{
    Request, Response,
    body::{Bytes, Incoming},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::TokioIo;
use std::process::Output;
use tokio::{net::TcpListener, process::Command};

async fn respond(req: Request<Incoming>) -> Result<Response<Full<Bytes>>, Infallible> {
    let path = req.uri().path();
    let mut response = Response::builder();
    if path.starts_with("/reflected") {
        return Ok(response
            .header("content-type", "text/markdown")
            .body(Full::from(format!("Page not found: {path}")))
            .unwrap());
    }
    let (mime, body) = match path {
        "/jump" => {
            response = response.status(302).header("location", "/wiki/Target");
            ("text/html", "redirect")
        }
        "/w/api.php" if req.uri().query().unwrap().contains("page=Target") => (
            "application/json",
            r#"{"parse":{"wikitext":"== Source =="}}"#,
        ),
        "/guide.md" => ("text/markdown", "<!DOCTYPE html><html>not markdown</html>"),
        "/guide/index.md" => ("text/plain", "# Guide"),
        "/accept" if req.headers().get("accept").unwrap() == "text/markdown" => {
            ("text/markdown", "# Accept")
        }
        "/native" if req.headers().get("accept").unwrap() != "text/markdown" => {
            ("text/markdown", "# Native")
        }
        "/summary/llm.txt" => ("text/plain", "# Summary"),
        _ if path.starts_with("/missing") => (
            "text/markdown",
            "# Content missing, please return to the home page for assistance.",
        ),
        _ => {
            response = response.status(404);
            ("text/html", "<html>Not found</html>")
        }
    };
    Ok(response
        .header("content-type", mime)
        .body(Full::from(body))
        .unwrap())
}

async fn execute(path: &str) -> Output {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}{path}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            tokio::spawn(async move {
                http1::Builder::new()
                    .serve_connection(TokioIo::new(stream), service_fn(respond))
                    .await
                    .unwrap();
            });
        }
    });
    let output = Command::new(env!("CARGO_BIN_EXE_webrs"))
        .env_remove("WEBRS_PROVIDER")
        .env("NO_PROXY", "127.0.0.1")
        .args(["fetch", &url, "--log-level", "debug"])
        .output()
        .await
        .unwrap();
    server.abort();
    output
}

#[tokio::test]
async fn redirects_reenter_first_tier() {
    let output = execute("/jump").await;
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"== Source ==\n");
    assert!(!String::from_utf8_lossy(&output.stderr).contains("Probing"));
}

#[tokio::test]
async fn markdown_and_headers() {
    for (url, expected) in [
        ("/guide", "# Guide"),
        ("/summary", "# Summary"),
        ("/accept", "# Accept"),
        ("/native", "# Native"),
    ] {
        let output = execute(url).await;
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, format!("{expected}\n").as_bytes());
        assert!(String::from_utf8_lossy(&output.stderr).contains("DEBUG"));
    }
}

#[tokio::test]
async fn soft_not_found_requires_provider() {
    for path in ["/missing", "/reflected"] {
        let output = execute(path).await;
        assert!(!output.status.success());
        assert_eq!(output.stdout, b"");
        let log = String::from_utf8_lossy(&output.stderr);
        assert!(log.contains("WEBRS_PROVIDER") && log.contains("similarity"));
    }
}
