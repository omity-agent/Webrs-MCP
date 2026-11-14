use crate::assertions::JsonProbe as _;
use crate::upstream::{Upstream, query};
use rmcp::serde_json::{Value, json};
use web_rs::{models::SearchCategory, provider::Provider, search::SearchCredentials};
#[tokio::test]
async fn octen_maps_filters_results_and_warnings() {
    let upstream = Upstream :: json (& json ! ({ "code" : 0_i64 , "msg" : "success" , "request_id" : "test" , "data" : { "results" : [{ "title" : "Page" , "url" : "https://example.org/" , "highlight" : "Useful\n\n\ntext" , "time_published" : "2026-01-01T00:00:00Z" }] } , "meta" : { "warning" : "Partial coverage" } })) . await ;
    let client = upstream.search_client();
    let mut request = query("你好 search site:Example.org NOT site:ads.org");
    request.recency = Some(7);
    request.category = Some(SearchCategory::News);
    let before = chrono::Utc::now() - chrono::Days::new(7);
    let key = SearchCredentials::new(Provider::Octen, Some("octen-key".to_owned()));
    let batch = client.search_many(&[request], &key, true).await.unwrap();
    let result = batch.groups.first().unwrap().first().unwrap();
    assert_eq!(result.title.as_deref(), Some("Page"));
    assert_eq!(result.date.as_deref(), Some("2026-01-01T00:00:00Z"));
    assert_eq!(result.highlight, "Useful\n\ntext");
    for fragment in ["category", "Partial coverage"] {
        assert!(
            batch
                .warnings
                .iter()
                .any(|warning| warning.contains(fragment))
        );
    }
    let captured = upstream.requests.lock().await.first().unwrap().clone();
    assert_eq!(captured.headers.get("x-api-key").unwrap(), "octen-key");
    assert!(captured.headers.get("exa-beta").is_none());
    let search = upstream.server.settings().search;
    let octen = &search.octen;
    for (path, value) in [
        ("/query", json!("你好 search")),
        ("/count", json!(search.num_results)),
        ("/include_domains", json!(["example.org"])),
        ("/exclude_domains", json!(["ads.org"])),
        ("/time_basis", json!("published")),
        ("/highlight/enable", json!(true)),
        ("/highlight/max_tokens", json!(octen.highlights_max_tokens)),
        ("/full_content/enable", json!(false)),
        ("/format", json!(octen.format)),
        ("/safesearch", json!(octen.safesearch)),
    ] {
        assert_eq!(captured.body.pointer(path), Some(&value));
    }
    assert!(captured.body.get("category").is_none());
    let since = chrono::DateTime::parse_from_rfc3339(captured.body.text("/start_time")).unwrap();
    let after = chrono::Utc::now() - chrono::Days::new(7);
    assert!((before.timestamp()..=after.timestamp()).contains(&since.timestamp()));
    assert_url_only(&upstream, &key, "/highlight/enable", Some(json!(false))).await;
}
#[tokio::test]
async fn exa_requests_dynamic_highlights_and_preserves_result_contract() {
    let upstream = Upstream::json(&json!({"results": [{
        "title": "Exa",
        "url": "https://example.org/",
        "publishedDate": "2026-01-01",
        "highlights": ["first\n\n\n", "\nsecond"]
    }]}))
    .await;
    let mut settings = upstream.server.settings();
    settings.search.exa.dynamic_highlights_beta = "configured-dynamic-highlights".to_owned();
    let client = web_rs::search::SearchClient::new(
        &settings,
        web_rs::net::secure_client(&settings.http, &settings.ssrf).unwrap(),
    );
    let mut request =
        query("exa \"site:literal\" (site:EXAMPLE.org OR site:other.org) -site:ads.org");
    request.category = Some(SearchCategory::News);
    request.recency = Some(1);
    let key = SearchCredentials::new(Provider::Exa, Some("exa-key".to_owned()));
    let batch = client.search_many(&[request], &key, true).await.unwrap();
    assert_eq!(batch.warnings, Vec::<String>::new());
    let first = batch.groups.first().unwrap().first().unwrap();
    assert_eq!(first.title.as_deref(), Some("Exa"));
    assert_eq!(first.date.as_deref(), Some("2026-01-01"));
    assert_eq!(first.url, "https://example.org/");
    assert_eq!(first.highlight, "first\n\nsecond");
    let captured = upstream.requests.lock().await.first().unwrap().clone();
    assert_eq!(captured.headers.get("x-api-key").unwrap(), "exa-key");
    assert_eq!(
        captured.headers.get("exa-beta").unwrap(),
        settings.search.exa.dynamic_highlights_beta.as_str()
    );
    let search = upstream.server.settings().search;
    for (path, value) in [
        ("/query", json!("exa \"site:literal\"")),
        ("/type", json!("deep")),
        ("/numResults", json!(search.num_results)),
        ("/category", json!("news")),
        ("/includeDomains", json!(["example.org", "other.org"])),
        ("/excludeDomains", json!(["ads.org"])),
        (
            "/contents",
            json!({
                "highlights": {"dynamic": true},
                "maxAgeHours": search.exa.max_age_hours,
                "livecrawlTimeout": search.exa.livecrawl_timeout
            }),
        ),
    ] {
        assert_eq!(captured.body.pointer(path), Some(&value));
    }
    assert_eq!(captured.body.text("/startPublishedDate").len(), 10);
    assert_url_only(&upstream, &key, "/contents", None).await;
}
async fn assert_url_only(
    upstream: &Upstream,
    key: &SearchCredentials,
    path: &str,
    expected: Option<Value>,
) {
    let raw = "site:example.org OR ordinary";
    upstream
        .search_client()
        .search_many(&[query(raw)], key, false)
        .await
        .unwrap();
    let captured = upstream.requests.lock().await.last().unwrap().clone();
    assert_eq!(captured.body.text("/query"), raw);
    assert_eq!(captured.body.pointer(path), expected.as_ref());
    assert!(captured.headers.get("exa-beta").is_none());
    for field in [
        "includeDomains",
        "excludeDomains",
        "include_domains",
        "exclude_domains",
    ] {
        assert!(captured.body.get(field).is_none());
    }
}
