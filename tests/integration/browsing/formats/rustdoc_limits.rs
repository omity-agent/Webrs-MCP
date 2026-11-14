use super::super::acceptance::receive_bounded;
use flate2::{Compression, write::GzEncoder};
use reqwest::StatusCode;
use rmcp::serde_json::json;
use std::io::Write as _;
use web_rs::direct::ResponseFormat;
#[tokio::test]
async fn rustdoc_decoding_honors_mime_case_and_the_decompressed_size_limit() {
    let mut document = sonic_rs::to_vec(&json!({
        "root": 1_u32, "includes_private": false, "paths": {}, "external_crates": {},
        "format_version": rustdoc_types::FORMAT_VERSION,
        "target": {"triple": "test-target", "target_features": []},
        "index": {"1": {
            "id": 1_u32, "crate_id": 0_u32, "name": "sample", "visibility": "public",
            "links": {}, "attrs": [],
            "inner": {"module": {"is_crate": true, "items": [], "is_stripped": false}}
        }}
    }))
    .unwrap();
    document.resize(4096, b' ');
    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    gzip.write_all(&document).unwrap();
    for (media_type, body) in [
        ("application/json", document.clone()),
        ("Application/JSON; charset=utf-8", document.clone()),
        ("application/gzip", gzip.finish().unwrap()),
        (
            "application/zstd",
            zstd::bulk::compress(&document, 0).unwrap(),
        ),
    ] {
        for limit in [document.len(), document.len() - 1] {
            let result = receive_bounded(
                ResponseFormat::RustdocJson,
                StatusCode::OK,
                Some(media_type),
                &body,
                Some(limit),
            )
            .await;
            if limit == document.len() {
                assert!(result.unwrap().contains("`sample`"), "{media_type}");
            } else {
                assert!(
                    result.unwrap_err().client_message().contains("byte limit"),
                    "{media_type}"
                );
            }
        }
    }
}
