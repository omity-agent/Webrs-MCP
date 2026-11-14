use crate::{
    assertions::JsonProbe as _,
    listener::LocalServer,
    upstream::{Upstream, query},
};
use alloc::sync::Arc;
use axum::{Json, Router, routing::post};
use rmcp::serde_json::{Value, json};
use web_rs::{
    models::SearchCategory,
    net::secure_client,
    page::reader::PageReader,
    provider::{Credentials, Provider},
};
#[tokio::test]
async fn jina_and_tinyfish_search_map_authentication_filters_and_snippets() {
    for provider in [Provider::Jina, Provider::Tinyfish] {
        let entry = json!({"title": "Page", "url": "https://example.org/", "description": "one\n\n\ntext", "snippet": "one\n\n\ntext"});
        let payload = if provider == Provider::Jina {
            json!({"code": 200_u16, "data": [entry]})
        } else {
            json!({"results": [entry]})
        };
        let upstream = Upstream::json(&payload).await;
        let mut request = query("topic site:example.org -site:ads.org");
        request.recency = Some(7);
        request.category = Some(SearchCategory::News);
        let batch = upstream
            .search_client()
            .search_many(
                &[request],
                &Credentials::new(provider, Some("secret-key".to_owned())),
                true,
            )
            .await
            .unwrap();
        assert_eq!(
            batch.groups.first().unwrap().first().unwrap().highlight,
            "one\n\ntext"
        );
        let captured = upstream.requests.lock().await.first().unwrap().clone();
        for field in ["location", "language", "country", "gl", "hl"] {
            assert!(captured.body.get(field).is_none(), "{provider:?}: {field}");
        }
        if provider == Provider::Jina {
            assert_eq!(
                captured.headers.get("authorization").unwrap(),
                "Bearer secret-key"
            );
            assert!(captured.body.text("/q").contains(" after:"));
            assert!(batch.warnings.is_empty());
            assert_eq!(captured.body.text("/type"), "news");
        } else {
            assert_eq!(captured.headers.get("x-api-key").unwrap(), "secret-key");
            for (field, expected) in [
                ("/query", "topic"),
                ("/include_domains", "example.org"),
                ("/exclude_domains", "ads.org"),
                ("/domain_type", "news"),
            ] {
                assert_eq!(captured.body.text(field), expected);
            }
            assert_eq!(captured.body.text("/after_date").len(), 10);
            assert!(batch.warnings.is_empty());
        }
    }
}
#[tokio::test]
async fn exa_and_octen_fetch_partition_batches_and_preserve_partial_failure_order() {
    let upstream = LocalServer::start(Router::new().route("/api", post(|Json(body): Json<Value>| async move {
        let urls = body.list("/urls");
        assert!(urls.len() <= 2);
        let statuses = urls.iter().map(|url| json!({"id": url, "status": if url.as_str().unwrap().ends_with("bad") { "error" } else { "success" }})).collect::<Vec<_>>();
        let entries = urls.iter().rev().map(|url| json!({"id": url, "url": url, "text": url, "full_content": url, "status": if url.as_str().unwrap().ends_with("bad") { "failed" } else { "success" }, "error_message": "blocked"})).collect::<Vec<_>>();
        Json(json!({"results": entries, "statuses": statuses, "code": 0_i64, "msg": "ok", "data": {"results": entries}}))
    }))).await;
    let urls = [
        "https://example.org/c",
        "https://example.org/bad",
        "https://example.org/a",
    ]
    .map(str::to_owned);
    for provider in [Provider::Exa, Provider::Octen] {
        let mut settings = upstream.settings();
        settings.fetch.exa.max_urls_per_request = 2;
        settings.fetch.octen.max_urls_per_request = 2;
        let reader = PageReader::new(
            Arc::new(settings.clone()),
            secure_client(&settings.http, &settings.ssrf).unwrap(),
        );
        let results = reader
            .read_markdown_many(&urls, &Credentials::new(provider, Some("key".to_owned())))
            .await
            .unwrap();
        assert_eq!(results.len(), urls.len());
        for (index, result) in results.iter().enumerate() {
            if index == 1 {
                assert!(result.is_err());
            } else {
                assert_eq!(result.as_ref().unwrap(), urls.get(index).unwrap());
            }
        }
    }
    assert_eq!(upstream.uris().await.len(), 4);
}
#[tokio::test]
async fn keenable_fetch_uses_public_or_keyed_get_and_rejects_truncation() {
    for truncated in [false, true] {
        let upstream = Upstream::json(&json!({"content": "# Page", "truncated": truncated})).await;
        for key in [None, Some("private-key".to_owned())] {
            let mut settings = upstream.server.settings();
            if key.is_some() {
                settings.fetch.keenable.public_endpoint.push_str("/unused");
            } else {
                settings.fetch.keenable.endpoint.push_str("/unused");
            }
            let reader = PageReader::new(
                Arc::new(settings.clone()),
                secure_client(&settings.http, &settings.ssrf).unwrap(),
            );
            let credentials = Credentials::new(Provider::Keenable, key.clone());
            assert!(!format!("{credentials:?}").contains("private-key"));
            let result = reader
                .read_markdown("https://example.org/page?x=1&y=2", &credentials)
                .await;
            if truncated {
                assert!(result.unwrap_err().client_message().contains("truncated"));
            } else {
                assert_eq!(result.unwrap(), "# Page");
            }
            let captured = upstream.requests.lock().await.last().unwrap().clone();
            assert_eq!(
                captured
                    .headers
                    .get("x-api-key")
                    .map(|value| value.to_str().unwrap()),
                key.as_deref()
            );
            assert_eq!(
                captured.headers.get("x-keenable-title").unwrap(),
                settings.keenable.app_title.as_str()
            );
            assert_eq!(
                captured.body.text("/url"),
                "https://example.org/page?x=1&y=2"
            );
        }
    }
}
