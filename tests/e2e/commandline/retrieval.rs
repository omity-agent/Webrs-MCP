use crate::assertions::JsonProbe as _;
use crate::{
    listener::LocalServer,
    process::{
        PAGE, assert_success, invoke, invoke_with_env, renamed_settings, settings_file, stdout,
    },
};
use axum::{Json, Router, routing::post};
use rmcp::serde_json::{Value, json};
#[tokio::test]
async fn failed_open_reports_its_error_once_and_exits_unsuccessfully() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/unavailable", listener.local_addr().unwrap());
    drop(listener);
    let file = settings_file(&renamed_settings());
    for format in ["json", "agent"] {
        let output = invoke(file.path(), &["browse", &url, "--format", format]).await;
        assert!(!output.status.success());
        assert!(!String::from_utf8_lossy(&output.stderr).contains("web command failed"));
        if format == "json" {
            let response: Value = sonic_rs::from_str(stdout(&output)).unwrap();
            assert_ne!(response.text("/results/0/error"), "");
        } else {
            assert!(stdout(&output).contains("<ERROR>"));
        }
    }
}
#[tokio::test]
async fn configured_open_delivers_full_local_content_in_json_and_xml() {
    let server = LocalServer::document("/page", "text/markdown", PAGE).await;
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
    let keys = [
        ("EXA_API_KEY", "exa-key"),
        ("OCTEN_API_KEY", "octen-key"),
        ("KEENABLE_API_KEY", "keenable-key"),
    ];
    for (provider, expected) in [
        ("", None),
        ("", Some("keenable-key")),
        ("exa", Some("exa-key")),
        ("octen", Some("octen-key")),
        ("keenable", Some("keenable-key")),
    ] {
        let mut arguments = vec!["lookup", "topic", "--format", "json"];
        if !provider.is_empty() {
            arguments.extend(["--search-provider", provider]);
        }
        let environment = if expected.is_some() {
            keys.as_slice()
        } else {
            &[]
        };
        let output = invoke_with_env(file.path(), &arguments, environment).await;
        assert_success(&output);
        let visits = server.visits.lock().await;
        let sent = visits.last().unwrap().headers.get("x-api-key");
        assert_eq!(
            sent.map(axum::http::HeaderValue::as_bytes),
            expected.map(str::as_bytes)
        );
        drop(visits);
    }
    assert_eq!(server.visits.lock().await.len(), 5);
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
        response.includes(json!({"results": [{"page": {"content": PAGE}}]}));
        let visits = server.visits.lock().await;
        let request = visits.iter().find(|visit| visit.uri == route).unwrap();
        assert_eq!(request.headers.get(header).unwrap(), expected);
        drop(visits);
    }
}
