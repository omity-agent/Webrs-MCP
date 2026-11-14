use crate::{assertions::JsonProbe as _, channel, upstream::Upstream};
use bytes::Bytes;
use reqwest::StatusCode;
use rmcp::serde_json::json;
use web_rs::{
    cli::WorkMode,
    mcp::tools::{ToolCredentials, ToolService},
    provider::{Credentials, Provider},
};
#[tokio::test]
async fn provider_failures_use_only_protocol_errors_in_response_and_filesystem_modes() {
    let upstream = Upstream::start(
        StatusCode::SERVICE_UNAVAILABLE,
        "application/json",
        Bytes::from_static(b"{}"),
    )
    .await;
    let directory = tempfile::tempdir().unwrap();
    for mode in [WorkMode::Response, WorkMode::Filesystem] {
        let mut settings = upstream.server.settings();
        settings.providers.search = Provider::Exa;
        let credentials = ToolCredentials {
            search: Credentials::new(Provider::Exa, Some("key".to_owned())),
            reader: Some(Credentials::new(Provider::Keenable, None)),
        };
        let service = ToolService::new_with_credentials(settings, credentials, mode).unwrap();
        for tool in ["search_query", "open", "find"] {
            if mode == WorkMode::Filesystem && tool == "find" {
                continue;
            }
            let url = format!("{}/missing", upstream.server.address);
            let arguments = if mode == WorkMode::Filesystem && tool == "open" {
                json!({"output_path": directory.path(), "urls": [url]})
            } else if mode == WorkMode::Filesystem {
                json!({"output_path": directory.path(), "requests": [{"q": "topic"}]})
            } else if tool == "search_query" {
                json!({"requests": [{"q": "topic"}]})
            } else if tool == "open" {
                json!({"requests": [{"url": url, "chunk": 0_u64}]})
            } else {
                json!({"requests": [{"url": url, "pattern": "needle"}]})
            };
            let reply = channel::tool(service.clone(), tool, arguments).await;
            reply.includes(json!({"error": {"code": -32603_i64}}));
            assert!(reply.get("result").is_none(), "{reply}");
        }
    }
}
