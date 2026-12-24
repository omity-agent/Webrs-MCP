use sonic_rs::{JsonValueTrait as _, json};
use webrs::Provider;

#[test]
fn query_filters_and_limits() {
    let query = r#"rust "site:literal.test" site:docs.test NOT site:old.test"#;
    for (api, inc, exc, limit) in [
        (
            Provider::Octen,
            "include_domains",
            "exclude_domains",
            "count",
        ),
        (
            Provider::Exa,
            "includeDomains",
            "excludeDomains",
            "numResults",
        ),
        (Provider::Keenable, "site", "exclude_domains", "max_results"),
    ] {
        let (_, body) = api.search_request(query, 7, 0).unwrap();
        let expected = if api == Provider::Keenable {
            json!("docs.test")
        } else {
            json!(["docs.test"])
        };
        assert_eq!(body.get(inc), Some(&expected));
        assert_eq!(body.get(exc), Some(&json!(["old.test"])));
        assert_eq!(body.get(limit).as_u64(), Some(7));
        assert_eq!(
            body.get("query").as_str(),
            Some(r#"rust "site:literal.test""#)
        );
    }
    let (url, body) = Provider::Tinyfish.search_request(query, 7, 2).unwrap();
    let request = reqwest::Client::new()
        .get(url)
        .query(&body)
        .build()
        .unwrap();
    let params = request.url().query().unwrap();
    assert!(params.contains("page=2"));
    assert!(params.contains("include_domains=docs.test"));
    assert!(params.contains("exclude_domains=old.test"));
    let (_, only) = Provider::Firecrawl
        .search_request("cat site:docs.test", 7, 0)
        .unwrap();
    assert_eq!(
        only,
        json!({"query":"cat","limit":7_usize,"includeDomains":["docs.test"]})
    );
}

#[test]
fn unrepresentable_filters_stay_intact() {
    for (api, query) in [
        (Provider::Keenable, "rust  site:a.test site:b.test"),
        (Provider::Firecrawl, "cat site:b.test NOT site:c.test"),
    ] {
        let (_, body) = api.search_request(query, 2, 0).unwrap();
        assert_eq!(body.get("query").as_str(), Some(query));
        assert!(
            body.get("site").is_none()
                && body.get("includeDomains").is_none()
                && body.get("excludeDomains").is_none()
        );
    }
}

#[test]
fn five_response_schemas() {
    for (api, search, fetch) in [
        (
            Provider::Exa,
            json!({"results":[{"title":"T","url":"U","publishedDate":"D","highlights":["S"]},{}]}),
            json!({"results":[{"text":"article"}]}),
        ),
        (
            Provider::Keenable,
            json!({"results":[{"title":"T","url":"U","published_at":"D","snippet":"S"}]}),
            json!({"results":[{"content":"article"}]}),
        ),
        (
            Provider::Octen,
            json!({"data":{"results":[{"title":"T","url":"U","time_published":"D","highlight":"S"}]}}),
            json!({"data":{"results":[{"full_content":"article"}]}}),
        ),
        (
            Provider::Tinyfish,
            json!({"results":[{"title":"T","url":"U","date":"D","snippet":"S"}]}),
            json!({"results":[{"text":"article"}]}),
        ),
        (
            Provider::Firecrawl,
            json!({"data":{"web":[{"title":"T","url":"U","date":"D","description":"S"}]}}),
            json!({"data":{"markdown":"article"}}),
        ),
    ] {
        let hits = api.search_results(&search, 1).unwrap();
        assert_eq!(
            sonic_rs::to_string(&hits).unwrap(),
            r#"[{"title":"T","date":"D","url":"U","summary":"S"}]"#
        );
        assert_eq!(
            api.extraction("https://example.org")
                .content(&fetch)
                .unwrap(),
            "article"
        );
    }
}

#[test]
fn missing_dates_are_null_in_json() {
    let response = json!({"results":[{"title":"T","url":"U","snippet":"S"}]});
    let rows = Provider::Keenable.search_results(&response, 6).unwrap();
    assert_eq!(
        sonic_rs::to_string(&rows).unwrap(),
        r#"[{"title":"T","date":null,"url":"U","summary":"S"}]"#
    );
}
