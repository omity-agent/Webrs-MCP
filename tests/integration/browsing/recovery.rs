use super::manuscripts::{MAIN, gzip, packed, settings};
use crate::{
    assertions::JsonProbe as _, factories::TestConfig as _, listener::LocalServer,
    upstream::Upstream,
};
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
    for case in 0_u8..11_u8 {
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
            9 => Bytes::from_static(
                b"\\documentclass{article}\n\\begin{document}\nA researcher\xd5s \xd2result\xd3.\n\\end{document}",
            ),
            10 => packed(&[("main.tex", b"\\documentclass{article}\n\0binary".as_slice())]),
            _ => gzip(single.as_bytes()),
        };
        let source_bytes = source.len();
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
            9 => config.arxiv.max_unpacked_bytes = source_bytes,
            _ => {}
        }
        let original = format!("{}/pdf/2502.12345v3.pdf?download=1", server.address);
        let page = config
            .page_fetcher()
            .fetch(
                &original,
                Some(&ReaderCredentials::new(
                    Provider::Jina,
                    Some("key".to_owned()),
                )),
            )
            .await
            .unwrap();
        assert_eq!(page.url, original);
        assert_eq!(page.source, PageSource::Reader, "case {case}");
        assert_eq!(page.markdown.as_ref(), "# HTML", "case {case}");
        assert_eq!(page.warnings.len(), 1, "case {case}");
        if case == 9 {
            assert!(
                page.warnings
                    .join("\n")
                    .contains("Decoded arXiv source exceeds")
            );
        }
        let requests = upstream.requests.lock().await.clone();
        assert_eq!(requests.len(), 1);
        let expected = format!("{}/html/2502.12345v3", server.address);
        assert_eq!(requests.first().unwrap().body.text("/url"), expected);
    }
}
