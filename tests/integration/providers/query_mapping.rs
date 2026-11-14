use crate::assertions::JsonProbe as _;
use crate::factories::TestConfig as _;
use crate::upstream::{Upstream, query};
use assert_json_diff::assert_json_include;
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
    assert_json_include!(actual: result, expected: json!({
        "title": "Page", "date": "2026-01-01T00:00:00Z", "highlight": "Useful\n\ntext"
    }));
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
    assert_json_include!(actual: captured.body, expected: json!({
        "query": "你好 search", "count": search.num_results,
        "include_domains": ["example.org"], "exclude_domains": ["ads.org"],
        "time_basis": "published", "highlight": {
            "enable": true, "max_tokens": octen.highlights_max_tokens
        },
        "full_content": {"enable": false}, "format": octen.format, "safesearch": octen.safesearch
    }));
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
    let client = settings.search_client();
    let mut request =
        query("exa \"site:literal\" (site:EXAMPLE.org OR site:other.org) -site:ads.org");
    request.category = Some(SearchCategory::News);
    request.recency = Some(1);
    let key = SearchCredentials::new(Provider::Exa, Some("exa-key".to_owned()));
    let batch = client.search_many(&[request], &key, true).await.unwrap();
    assert_eq!(batch.warnings, Vec::<String>::new());
    let first = batch.groups.first().unwrap().first().unwrap();
    assert_json_include!(actual: first, expected: json!({
        "title": "Exa", "date": "2026-01-01", "url": "https://example.org/",
        "highlight": "first\n\nsecond"
    }));
    let captured = upstream.requests.lock().await.first().unwrap().clone();
    assert_eq!(captured.headers.get("x-api-key").unwrap(), "exa-key");
    assert_eq!(
        captured.headers.get("exa-beta").unwrap(),
        settings.search.exa.dynamic_highlights_beta.as_str()
    );
    let search = upstream.server.settings().search;
    assert_json_include!(actual: captured.body, expected: json!({
        "query": "exa \"site:literal\"", "type": "deep", "numResults": search.num_results,
        "category": "news", "includeDomains": ["example.org", "other.org"],
        "excludeDomains": ["ads.org"], "contents": {
            "highlights": {"dynamic": true}, "maxAgeHours": search.exa.max_age_hours,
            "livecrawlTimeout": search.exa.livecrawl_timeout
        }
    }));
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
