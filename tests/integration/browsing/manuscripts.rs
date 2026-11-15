use crate::{factories::TestConfig as _, listener::LocalServer};
use axum::body::Bytes;
use flate2::{Compression, write::GzEncoder};
use std::io::Write as _;
use web_rs::{config::AppConfig, page::fetcher::PageSource};
pub(super) const MAIN: &str = "\\documentclass{article}\n\\begin{document}\n\\section{Results}\n\\input{sections/proof}\n% \\input{absent}\n\\end{document}";
pub(super) fn packed(files: &[(&str, impl AsRef<[u8]>)]) -> Bytes {
    let mut archive = tar::Builder::new(Vec::new());
    for entry in files {
        let bytes = entry.1.as_ref();
        let mut header = tar::Header::new_gnu();
        header.set_size(u64::try_from(bytes.len()).unwrap());
        header.set_mode(0o644);
        header.set_cksum();
        archive.append_data(&mut header, entry.0, bytes).unwrap();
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
        let server = LocalServer::document("/src/{*id}", "application/octet-stream", source).await;
        let urls = [
            "pdf/hep-th/9912345v2.pdf?download=1#page=2",
            "abs/2502.12345v3",
            "abs/2502.12345v3",
        ]
        .map(|path| format!("{}/{path}", server.address));
        let pages = settings(&server)
            .page_fetcher()
            .fetch_many(&urls, None)
            .await
            .unwrap();
        for (page, url) in pages.iter().zip(&urls) {
            assert_eq!(&page.url, url);
            assert_eq!(page.source, PageSource::Direct);
            for expected in [
                "# Results",
                "**Proof**",
                "$`x^2`$",
                "\\input{not-a-real-file}",
            ] {
                assert!(page.markdown.contains(expected), "{}", page.markdown);
            }
            assert!(page.warnings.is_empty());
        }
        let mut uris = server.uris().await;
        uris.sort();
        assert_eq!(uris, ["/src/2502.12345v3", "/src/hep-th/9912345v2"]);
    }
}
