use crate::{
    assertions::JsonProbe as _,
    listener::LocalServer,
    upstream::{Upstream, query},
};
use alloc::sync::Arc;
use axum::{Json, Router, routing::post};
use core::{
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
use reqwest::StatusCode;
use rmcp::serde_json::json;
use web_rs::{
    net::secure_client,
    provider::Provider,
    search::{SearchClient, SearchCredentials},
};
#[tokio::test]
async fn keenable_selects_endpoint_authentication_and_maps_filters_and_snippets() {
    let upstream = Upstream::json(&json!({"results": [{
        "title": "Page", "url": "https://example.org/", "snippet": "one\n\n\ntext",
        "published_at": "2026-01-01T00:00:00Z"
    }]}))
    .await;
    for key in [None, Some("keen-key".to_owned())] {
        let mut settings = upstream.server.settings();
        if key.is_some() {
            settings.search.keenable.public_endpoint.push_str("/unused");
        } else {
            settings.search.keenable.endpoint.push_str("/unused");
        }
        let client = SearchClient::new(
            &settings,
            secure_client(&settings.http, &settings.ssrf).unwrap(),
        );
        let mut request = query("topic site:Example.org -site:ads.org");
        request.recency = Some(7);
        let batch = client
            .search_many(
                &[request],
                &SearchCredentials::new(Provider::Keenable, key.clone()),
                true,
            )
            .await
            .unwrap();
        assert!(batch.warnings.is_empty());
        let result = batch.groups.first().unwrap().first().unwrap();
        assert_eq!(result.highlight, "one\n\ntext");
        assert_eq!(result.date.as_deref(), Some("2026-01-01T00:00:00Z"));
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
        for (field, value) in [
            ("/query", json!("topic")),
            ("/site", json!("example.org")),
            ("/exclude_domains", json!(["ads.org"])),
            ("/max_results", json!(settings.search.num_results)),
            (
                "/snippet_max_length",
                json!(settings.search.keenable.snippet_max_length),
            ),
        ] {
            assert_eq!(captured.body.pointer(field), Some(&value));
        }
        chrono::DateTime::parse_from_rfc3339(captured.body.text("/published_after")).unwrap();
    }
}
#[tokio::test]
async fn keenable_rate_limit_waits_share_the_deadline_and_billing_errors_do_not_retry() {
    for (status, budget, attempts) in [
        (StatusCode::TOO_MANY_REQUESTS, 3.0_f64, 2),
        (StatusCode::TOO_MANY_REQUESTS, 0.05_f64, 1),
        (StatusCode::PAYMENT_REQUIRED, 3.0_f64, 1),
    ] {
        let counter = Arc::new(AtomicUsize::new(0));
        let recorded = Arc::clone(&counter);
        let server = LocalServer::start(Router::new().route("/api", post(move || {
            let initial = recorded.fetch_add(1, Ordering::SeqCst) == 0;
            async move {
                (if initial { status } else { StatusCode::OK }, [("retry-after", "1")],
                 Json(if initial { json!({"error": "Rejected", "code": "provider_code", "fix": "human action"}) } else { json!({"results": []}) }))
            }
        }))).await;
        let mut settings = server.settings();
        settings.http.timeout_seconds = budget;
        let client = SearchClient::new(
            &settings,
            secure_client(&settings.http, &settings.ssrf).unwrap(),
        );
        let started = tokio::time::Instant::now();
        let result = client
            .search_many(
                &[query("test")],
                &SearchCredentials::new(Provider::Keenable, Some("key".to_owned())),
                true,
            )
            .await;
        if attempts == 2 {
            assert!(result.is_ok());
            assert!(started.elapsed() >= Duration::from_secs(1));
        } else {
            let message = result.err().unwrap().client_message();
            assert!(
                message.contains(if status == StatusCode::PAYMENT_REQUIRED {
                    "Add credits"
                } else {
                    "timed out"
                }),
                "{message}"
            );
        }
        assert_eq!(counter.load(Ordering::SeqCst), attempts);
    }
}
