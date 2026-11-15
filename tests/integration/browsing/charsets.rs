use super::manuscripts::{gzip, packed, settings};
use crate::{factories::TestConfig as _, listener::LocalServer};
use axum::body::Bytes;
use web_rs::page::fetcher::PageSource;

#[tokio::test]
async fn non_utf8_latex_preserves_punctuation_in_plain_and_archived_sources() {
    let main = b"\\documentclass{article}\n\\begin{document}\n\\section{Results}\nA researcher\xd5s \xd2result\xd3 follows from the experiment.\n\\end{document}";
    let archive = packed(&[("main.tex", main.as_slice())]);
    let mixed = packed(&[
        ("main.tex", b"\xef\xbb\xbf\\documentclass{article}\n\\begin{document}\n\\input{sections/result}\n\\end{document}".as_slice()),
        ("sections/result.tex", b"A researcher\xd5s \xd2result\xd3 follows from the experiment.".as_slice()),
    ]);
    for source in [
        Bytes::from_static(main),
        gzip(main),
        archive.clone(),
        gzip(&archive),
        mixed.clone(),
        gzip(&mixed),
    ] {
        let server = LocalServer::document("/src/{*id}", "application/octet-stream", source).await;
        let page = settings(&server)
            .page_fetcher()
            .fetch(&format!("{}/abs/2502.12345", server.address), None)
            .await
            .unwrap();
        assert_eq!(page.source, PageSource::Direct);
        assert!(
            page.markdown.contains("researcher’s “result”"),
            "{}",
            page.markdown
        );
        assert!(page.warnings.is_empty());
    }
}
