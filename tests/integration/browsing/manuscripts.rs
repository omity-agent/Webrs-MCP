use crate::{listener::LocalServer, upstream::Upstream};
use alloc::sync::Arc;
use axum::{Router, body::Bytes, routing::get};
use flate2::{Compression, write::GzEncoder};
use rmcp::serde_json::json;
use std::io::Write as _;
use web_rs::{
    config::AppConfig,
    net::secure_client,
    page::{PageFetcher, fetcher::PageSource, reader::ReaderCredentials},
    provider::Provider,
};
pub(super) const MAIN: &str = "\\documentclass{article}\n\\begin{document}\n\\section{Results}\n\\input{sections/proof}\n% \\input{absent}\n\\end{document}";
pub(super) fn packed(files: &[(&str, &str)]) -> Bytes {
    let mut archive = tar::Builder::new(Vec::new());
    for &(name, text) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(u64::try_from(text.len()).unwrap());
        header.set_mode(0o644);
        header.set_cksum();
        archive
            .append_data(&mut header, name, text.as_bytes())
            .unwrap();
    }
    Bytes::from(archive.into_inner().unwrap())
}
pub(super) fn gzip(bytes: &[u8]) -> Bytes {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).unwrap();
    Bytes::from(encoder.finish().unwrap())
}
pub(super) fn settings(server: &LocalServer) -> AppConfig {
    let mut config = server.settings();
    config.arxiv.hosts = vec!["127.0.0.1".to_owned()];
    config.arxiv.source_url_prefix = format!("{}/src/", server.address);
    config.arxiv.html_url_prefix = format!("{}/html/", server.address);
    config
}
pub(super) fn fetcher(config: AppConfig) -> PageFetcher {
    let http = secure_client(&config.http, &config.ssrf).unwrap();
    PageFetcher::new(Arc::new(config), http)
}
#[tokio::test]
async fn latex_archives_and_single_sources_convert_with_real_pandoc_and_keep_request_order() {
    let single = "\\documentclass{article}\n\\begin{document}\n\\section{Results}\n\\textbf{Proof} with $x^2$.\n\\begin{verbatim}\n\\input{not-a-real-file}\n\\end{verbatim}\n\\end{document}";
    let archive = packed(&[
        ("main.tex", MAIN),
        (
            "sections/proof.tex",
            "\\textbf{Proof} with $x^2$.\\input{../ending}\n\\begin{verbatim}\n\\input{not-a-real-file}\n\\end{verbatim}",
        ),
        ("ending.tex", "Complete."),
    ]);
    for source in [
        Bytes::from_static(single.as_bytes()),
        gzip(single.as_bytes()),
        archive.clone(),
        gzip(&archive),
    ] {
        let server = LocalServer::start(Router::new().route(
            "/src/{*id}",
            get(move || {
                let body = source.clone();
                async move { ([("content-type", "application/octet-stream")], body) }
            }),
        ))
        .await;
        let urls = [
            "pdf/hep-th/9912345v2.pdf?download=1#page=2",
            "abs/2502.12345v3",
            "abs/2502.12345v3",
        ]
        .map(|path| format!("{}/{path}", server.address));
        let pages = fetcher(settings(&server))
            .fetch_many(&urls, None)
            .await
            .unwrap();
        for (page, url) in pages.iter().zip(&urls) {
            assert_eq!(&page.url, url);
            assert_eq!(page.source, PageSource::Direct);
            assert!(page.markdown.contains("# Results"), "{}", page.markdown);
            assert!(page.markdown.contains("**Proof**"), "{}", page.markdown);
            assert!(page.markdown.contains("$`x^2`$"), "{}", page.markdown);
            assert!(
                page.markdown.contains("\\input{not-a-real-file}"),
                "{}",
                page.markdown
            );
            assert!(page.warnings.is_empty());
        }
        let mut uris = server.uris().await;
        uris.sort();
        assert_eq!(uris, ["/src/2502.12345v3", "/src/hep-th/9912345v2"]);
    }
}
#[tokio::test]
async fn source_failure_sends_html_to_every_reader_and_retains_original_urls() {
    for provider in [
        Provider::Jina,
        Provider::Tinyfish,
        Provider::Exa,
        Provider::Octen,
        Provider::Keenable,
    ] {
        let server = LocalServer::start(Router::new()).await;
        let mut config = settings(&server);
        let original = format!("{}/pdf/2502.12345v3.pdf?download=1", server.address);
        let html = format!("{}/html/2502.12345v3", server.address);
        let body = json!({
            "results": [{"id": html, "url": html, "text": "# HTML"}],
            "statuses": [{"id": html, "status": "success"}],
            "data": {"results": [{"url": html, "status": "success", "full_content": "# HTML"}]},
            "code": 0_i64, "msg": "", "errors": [], "content": "# HTML",
        });
        let upstream = Upstream::json(&body).await;
        let endpoint = format!("{}/api", upstream.server.address);
        config.jina.endpoint.clone_from(&endpoint);
        config.tinyfish.endpoint.clone_from(&endpoint);
        config.fetch.exa.endpoint.clone_from(&endpoint);
        config.fetch.octen.endpoint.clone_from(&endpoint);
        config.fetch.keenable.endpoint = endpoint;
        let reader = fetcher(config);
        let credentials = ReaderCredentials::new(provider, Some("key".to_owned()));
        let urls = [
            original.clone(),
            format!("{}/abs/2502.12345v3", server.address),
            original,
        ];
        let pages = reader.fetch_many(&urls, Some(&credentials)).await.unwrap();
        for (page, url) in pages.iter().zip(&urls) {
            assert_eq!(&page.url, url);
            assert_eq!(page.source, PageSource::Reader);
            assert_eq!(page.markdown.as_ref(), "# HTML");
            assert!(page.warnings.join("\n").contains("HTTP 404"));
        }
        let requests = upstream.requests.lock().await.clone();
        assert_eq!(requests.len(), 1);
        let captured = &requests.first().unwrap().body;
        let sent = captured
            .get("url")
            .and_then(|value| value.as_str())
            .or_else(|| captured.get("urls")?.as_array()?.first()?.as_str())
            .unwrap();
        assert_eq!(sent, html);
        assert_eq!(
            server.uris().await,
            ["/src/2502.12345v3", "/src/2502.12345v3"]
        );
    }
}
