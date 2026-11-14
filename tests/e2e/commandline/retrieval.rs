use crate::assertions::JsonProbe as _;
use crate::{
    listener::LocalServer,
    process::{
        PAGE, assert_success, invoke, invoke_with_env, renamed_settings, settings_file, stdout,
    },
};
use axum::{
    Json, Router,
    routing::{get, post},
};
use rmcp::serde_json::{Value, json};
#[tokio::test]
async fn configured_open_delivers_full_local_content_in_json_and_xml() {
    let server = LocalServer::start(Router::new().route(
        "/page",
        get(|| async { ([("content-type", "text/markdown")], PAGE) }),
    ))
    .await;
    let mut settings = renamed_settings();
    settings.chunking.chunk_tokens = 2;
    let file = settings_file(&settings);
    let url = format!("{}/page", server.address);
    for format in ["json", "agent"] {
        let opened = invoke(file.path(), &["browse", &url, "--format", format]).await;
        assert_success(&opened);
        if format == "json" {
            let response: Value = sonic_rs::from_str(stdout(&opened)).unwrap();
            assert_eq!(
                response,
                json!({ "results": [{ "url": url, "page": { "content": PAGE } }] })
            );
        } else {
            assert_eq!(
                stdout(&opened),
                format!(
                    "<0>\n<URL>\n{url}\n</URL>\n<PAGE>\n<CONTENT>\n{PAGE}\n</CONTENT>\n</PAGE>\n</0>\n"
                )
            );
        }
    }
    assert!(
        server
            .visits
            .lock()
            .await
            .iter()
            .all(|visit| !visit.headers.contains_key("range"))
    );
}
#[tokio::test]
async fn providers_use_environment_keys_and_search_defaults_to_keyless_keenable() {
    let server = LocalServer::start(
        Router::new()
            .route(
                "/api",
                post(|| async {
                    Json(
                        json!({"results": [], "code": 0_i64, "msg": "ok", "data": {"results": []}}),
                    )
                }),
            )
            .route(
                "/jina",
                post(|| async { Json(json!({ "data": { "content": PAGE } })) }),
            )
            .route(
                "/tinyfish",
                post(|Json(body): Json<Value>| async move {
                    Json(json!({
                        "results": [{ "url": body.at("/urls/0"), "text": PAGE }],
                        "errors": []
                    }))
                }),
            ),
    )
    .await;
    let mut settings = server.settings();
    settings.tools = renamed_settings().tools;
    settings.jina.endpoint = format!("{}/jina", server.address);
    settings.tinyfish.endpoint = format!("{}/tinyfish", server.address);
    let file = settings_file(&settings);
    let url = format!("{}/missing", server.address);
    for environment in [vec![], vec![("KEENABLE_API_KEY", "search-key")]] {
        let output = invoke_with_env(
            file.path(),
            &["lookup", "topic", "--format", "json"],
            &environment,
        )
        .await;
        assert_success(&output);
    }
    let search_calls = server.visits.lock().await.clone();
    assert_eq!(search_calls.len(), 2);
    assert!(
        search_calls
            .first()
            .unwrap()
            .headers
            .get("x-api-key")
            .is_none()
    );
    assert_eq!(
        search_calls
            .last()
            .unwrap()
            .headers
            .get("x-api-key")
            .unwrap(),
        "search-key"
    );
    for provider in ["exa", "octen", "keenable"] {
        let output = invoke_with_env(
            file.path(),
            &[
                "--search-provider",
                provider,
                "lookup",
                "topic",
                "--format",
                "json",
            ],
            &[
                ("EXA_API_KEY", "exa-key"),
                ("OCTEN_API_KEY", "octen-key"),
                ("KEENABLE_API_KEY", "keenable-key"),
            ],
        )
        .await;
        assert_success(&output);
        let visits = server.visits.lock().await;
        assert_eq!(
            visits
                .last()
                .unwrap()
                .headers
                .get("x-api-key")
                .unwrap()
                .to_str()
                .unwrap(),
            format!("{provider}-key")
        );
    }
    for (provider, variable, route, header, expected) in [
        (
            "jina",
            "JINA_API_KEY",
            "/jina",
            "authorization",
            "Bearer reader-key",
        ),
        (
            "tinyfish",
            "TINYFISH_API_KEY",
            "/tinyfish",
            "x-api-key",
            "reader-key",
        ),
    ] {
        let output = invoke_with_env(
            file.path(),
            &[
                "browse",
                &url,
                "--format",
                "json",
                "--fetch-provider",
                provider,
            ],
            &[
                (variable, "reader-key"),
                ("EXA_API_KEY", "unused"),
                ("OCTEN_API_KEY", "unused"),
            ],
        )
        .await;
        assert_success(&output);
        let response: Value = sonic_rs::from_str(stdout(&output)).unwrap();
        assert_eq!(response.at("/results/0/page/content"), &json!(PAGE));
        let visits = server.visits.lock().await;
        let request = visits.iter().find(|visit| visit.uri == route).unwrap();
        assert_eq!(request.headers.get(header).unwrap(), expected);
        drop(visits);
    }
}
