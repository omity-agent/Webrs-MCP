use crate::assertions::JsonProbe as _;
use crate::{
    envelope::{STATELESS, initialize, request},
    rpc::Endpoint,
    upstream::Upstream,
};
use rmcp::{
    model::ProtocolVersion,
    serde_json::{Value, json},
};
use web_rs::VERSION;
fn assert_strict_output(root: &Value) {
    let mut pending = vec![root];
    while let Some(value) = pending.pop() {
        if let Some(object) = value.as_object() {
            for forbidden in ["$defs", "$ref"] {
                assert!(!object.contains_key(forbidden), "{forbidden}: {root}");
            }
            if object.contains_key("type") || object.contains_key("anyOf") {
                for metadata in ["title", "description"] {
                    assert!(!object.contains_key(metadata), "{metadata}: {root}");
                }
            }
            if object.get("type").and_then(Value::as_str) == Some("object") {
                assert_eq!(value.at("/additionalProperties"), &json!(false), "{root}");
            }
            pending.extend(object.values());
        } else if let Some(array) = value.as_array() {
            pending.extend(array);
        }
    }
}
#[tokio::test]
async fn discovery_and_tool_schemas_follow_configuration_in_json_and_sse_without_version_leaks() {
    for (json_response, chunking) in [(true, true), (false, true), (true, false), (false, false)] {
        let upstream = Upstream::json(&json!({"results": []})).await;
        let mut settings = upstream.server.settings();
        settings.providers.search = web_rs::provider::Provider::Keenable;
        settings.server.json_response = json_response;
        settings.chunking.enabled = chunking;
        settings.server.name = "configured-web".to_owned();
        settings.tools.search_query = "lookup".to_owned();
        settings.tools.open = "browse".to_owned();
        settings.tools.find = "scan".to_owned();
        settings.protocol.tools_list_cache.ttl_ms = 72_000;
        let endpoint = Endpoint::configured(settings).await;
        let discover = request(STATELESS, "server/discover", json!({}));
        let info = endpoint.accept(endpoint.post(&discover, STATELESS)).await;
        info.includes(json!({"result": {
            "supportedVersions": ProtocolVersion::KNOWN_VERSIONS,
            "_meta": {"io.modelcontextprotocol/serverInfo": {
                "name": "configured-web", "version": VERSION
            }}
        }}));
        let modern = request(STATELESS, "tools/list", json!({}));
        let stateless = endpoint.accept(endpoint.post(&modern, STATELESS)).await;
        stateless.includes(json!({"result": {"ttlMs": 72_000_u64, "cacheScope": "private"}}));
        for version in ProtocolVersion::KNOWN_VERSIONS {
            let revision = version.as_str();
            if version.has_initialize() {
                let initialized = endpoint
                    .accept(endpoint.post(&initialize(revision), revision))
                    .await;
                assert_eq!(initialized.at("/result/protocolVersion"), &json!(version));
            }
            let listed = endpoint
                .accept(endpoint.post(&request(revision, "tools/list", json!({})), revision))
                .await;
            assert_eq!(listed.at("/result/tools"), stateless.at("/result/tools"));
            for field in ["ttlMs", "cacheScope", "resultType"] {
                assert_eq!(
                    listed.at("/result").get(field).is_none(),
                    version.has_initialize()
                );
            }
            let params = json!({"name": "lookup", "arguments": {"requests": [{"q": "topic"}]}});
            let called = endpoint
                .accept(endpoint.post(&request(revision, "tools/call", params), revision))
                .await;
            called.includes(
                json!({"result": {"isError": false, "structuredContent": {"results": []}}}),
            );
        }
        let without_header = endpoint
            .client
            .post(format!("{}/mcp", endpoint.server.address))
            .header("accept", "application/json, text/event-stream")
            .json(&request(
                ProtocolVersion::LATEST_WITH_INITIALIZE.as_str(),
                "tools/list",
                json!({}),
            ));
        let headerless = endpoint.accept(without_header).await;
        assert_eq!(
            headerless.at("/result/tools"),
            stateless.at("/result/tools")
        );
        assert!(headerless.pointer("/result/ttlMs").is_none());
        assert_eq!(
            upstream.requests.lock().await.len(),
            ProtocolVersion::KNOWN_VERSIONS.len()
        );
        let tools = stateless.list("/result/tools");
        assert_eq!(
            tools
                .iter()
                .map(|tool| tool.text("/name"))
                .collect::<Vec<_>>(),
            ["lookup", "browse", "scan"]
        );
        for (tool, path) in tools.iter().zip([
            "/properties/results/items/properties/highlight/type",
            "/properties/results/items/anyOf/0/properties/page/properties/content/type",
            "/properties/pages/items/properties/matches/items/properties/snippet/type",
        ]) {
            assert!(tool.pointer("/inputSchema/properties/requests").is_some());
            let schema = tool.get("outputSchema").unwrap();
            assert_eq!(schema.pointer(path), Some(&json!("string")));
            assert_strict_output(schema);
            if tool.get("name") != Some(&json!("lookup")) {
                let encoded = sonic_rs::to_string(schema).unwrap();
                for field in ["\"chunk\"", "\"total_chunks\""] {
                    assert_eq!(encoded.contains(field), chunking, "{schema}");
                }
            }
            if tool.get("name") == Some(&json!("browse")) {
                let input = sonic_rs::to_string(tool.get("inputSchema").unwrap()).unwrap();
                assert_eq!(input.contains("\"chunk\""), chunking, "{input}");
            }
        }
        let properties =
            stateless.at("/result/tools/0/inputSchema/properties/requests/items/properties");
        for field in ["category", "domains", "include_domains", "exclude_domains"] {
            assert!(properties.get(field).is_none());
        }
    }
}
