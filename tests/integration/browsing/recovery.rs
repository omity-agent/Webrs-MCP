use super::manuscripts::{MAIN, fetcher, gzip, packed, settings};
use crate::{listener::LocalServer, upstream::Upstream};
use axum::{Router, body::Bytes, routing::get};
use core::time::Duration;
use rmcp::serde_json::json;
use web_rs::{
    page::{fetcher::PageSource, reader::ReaderCredentials},
    provider::Provider,
};
#[tokio::test]
async fn invalid_sources_limits_and_missing_pandoc_use_html_without_partial_markdown() {
    let single = "\\documentclass{article}\n\\begin{document}\nValid text\n\\end{document}";
    for case in 0_u8..9_u8 {
        let source = match case {
            0 => packed(&[
                ("main.tex", MAIN),
                ("sections/proof.tex", "\\input{../main}"),
            ]),
            1 => packed(&[("main.tex", MAIN)]),
            2 => Bytes::from_static(b"%PDF-1.7\nbinary"),
            7 => Bytes::from_static(
                b"\\documentclass{article}\n\\begin{document}\n\\begin{itemize}\n\\item incomplete",
            ),
            _ => gzip(single.as_bytes()),
        };
        let server = LocalServer::start(Router::new().route(
            "/src/{*id}",
            get(move || {
                let body = source.clone();
                async move {
                    if case == 8 {
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                    ([("content-type", "application/octet-stream")], body)
                }
            }),
        ))
        .await;
        let upstream = Upstream::json(&json!({"content": "# HTML"})).await;
        let mut config = settings(&server);
        config.jina.endpoint = format!("{}/api", upstream.server.address);
        match case {
            3 => config.arxiv.pandoc = "missing-pandoc-for-integration-test".to_owned(),
            4 => config.arxiv.max_unpacked_bytes = 8,
            5 => config.arxiv.max_output_bytes = 1,
            6 => config.arxiv.max_source_bytes = 1,
            8 => config.arxiv.timeout_seconds = 0.02_f64,
            _ => {}
        }
        let page = fetcher(config)
            .fetch(
                &format!("{}/html/2502.12345", server.address),
                Some(&ReaderCredentials::new(
                    Provider::Jina,
                    Some("key".to_owned()),
                )),
            )
            .await
            .unwrap();
        assert_eq!(page.source, PageSource::Reader, "case {case}");
        assert_eq!(page.markdown.as_ref(), "# HTML", "case {case}");
        assert_eq!(page.warnings.len(), 1, "case {case}");
    }
}
