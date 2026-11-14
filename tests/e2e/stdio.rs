use crate::assertions::JsonProbe as _;
use crate::{
    envelope::{HANDSHAKE, STATELESS, initialize, request},
    listener::LocalServer,
    process::{PAGE, Process, renamed_settings, settings_file},
};
use rmcp::{
    model::ProtocolVersion,
    serde_json::{Value, json},
};
use std::path::{Path, PathBuf};
#[tokio::test]
async fn stdio_negotiation_and_stateless_metadata_keep_the_process_usable_until_eof() {
    let file = settings_file(&renamed_settings());
    for version in ProtocolVersion::KNOWN_VERSIONS
        .iter()
        .filter(|version| version.has_initialize())
    {
        let mut handshake = Process::start(&file, "response");
        let initialized = handshake.call(&initialize(version.as_str())).await;
        assert_eq!(initialized.at("/result/protocolVersion"), &json!(version));
        handshake
            .send(&json ! ({ "jsonrpc" : "2.0" , "method" : "notifications/initialized" }))
            .await;
        let listed = handshake
            .call(&request(version.as_str(), "tools/list", json!({})))
            .await;
        assert_eq!(tool_names(&listed), ["lookup", "browse", "scan"]);
        let called = handshake.call(&request(version.as_str(), "tools/call", json!({
            "name": "scan", "arguments": {"requests": [{"url": "https://example.org/", "pattern": "["}]}
        }))).await;
        assert_eq!(called.at("/result/isError"), &json!(true));
        assert!(called.text("/result/content/0/text").contains("pattern"));
        handshake.close().await;
    }
    let mut stateless = Process::start(&file, "response");
    let discovered = stateless
        .call(&request(STATELESS, "server/discover", json!({})))
        .await;
    assert_eq!(
        discovered.at("/result/supportedVersions"),
        &json!(ProtocolVersion::KNOWN_VERSIONS)
    );
    let missing = stateless
        .call(&request(HANDSHAKE, "tools/list", json!({})))
        .await;
    assert_eq!(missing.at("/error/code"), &json!(-32602_i64));
    let recovered = stateless
        .call(&request(STATELESS, "tools/list", json!({})))
        .await;
    assert_eq!(tool_names(&recovered), ["lookup", "browse", "scan"]);
    stateless.close().await;
}
#[tokio::test]
async fn filesystem_process_isolates_invocations_and_reuses_cached_pages_after_the_origin_stops() {
    let server = LocalServer::document("/page", "text/markdown", PAGE).await;
    let mut settings = renamed_settings();
    settings.providers.fetch = web_rs::provider::Provider::Jina;
    assert!(settings.ssrf.block_private_networks && settings.ssrf.block_local_hostnames);
    let file = settings_file(&settings);
    let directory = tempfile::tempdir().unwrap();
    let url = format!("{}/page", server.address);
    let missing = format!("{}/missing", server.address);
    let mut process = Process::start(&file, "filesystem");
    let listed = process
        .call(&request(STATELESS, "tools/list", json!({})))
        .await;
    assert_eq!(tool_names(&listed), ["lookup", "browse"]);
    let first = process . call (& request (STATELESS , "tools/call" , json ! ({ "name" : "browse" , "arguments" : { "output_path" : directory . path () . to_str () . unwrap () , "urls" : [url , url , missing] } }))) . await ;
    let first_path = output_path(&first, directory.path());
    assert!(
        first
            .text("/result/structuredContent/error")
            .starts_with("urls[2]: Missing Jina API key."),
        "{first}"
    );
    for index in ["0", "1"] {
        assert_saved(&first_path.join(index), &url).await;
    }
    assert!(!sonic_rs::to_string(&first).unwrap().contains(PAGE));
    drop(server);
    let second = process . call (& request (STATELESS , "tools/call" , json ! ({ "name" : "browse" , "arguments" : { "output_path" : directory . path () . to_str () . unwrap () , "urls" : [url] } }))) . await ;
    assert_eq!(second.at("/result/structuredContent/error"), &json!(""));
    let second_path = output_path(&second, directory.path());
    assert_ne!(first_path, second_path);
    assert_saved(&second_path.join("0"), &url).await;
    assert_saved(&first_path.join("0"), &url).await;
    let rejected = process . call (& request (STATELESS , "tools/call" , json ! ({ "name" : "browse" , "arguments" : { "output_path" : directory . path () . to_str () . unwrap () , "urls" : ["file:///secret"] } }))) . await ;
    assert!(
        rejected
            .text("/result/structuredContent/error")
            .contains("HTTP or HTTPS")
    );
    process.close().await;
}
fn tool_names(reply: &Value) -> Vec<&str> {
    reply
        .list("/result/tools")
        .iter()
        .map(|tool| tool.text("/name"))
        .collect()
}
fn output_path(reply: &Value, root: &Path) -> PathBuf {
    let result = reply.at("/result/structuredContent");
    assert_eq!(result.as_object().unwrap().len(), 3);
    let path = result.text("/output_path");
    assert!(!path.contains('\\'));
    let directory = PathBuf::from(path);
    assert!(directory.is_absolute() && directory.parent() == Some(root));
    directory
}
async fn assert_saved(directory: &Path, url: &str) {
    for (name, expected) in [("content.txt", PAGE), (".url.txt", url)] {
        let content = tokio::fs::read_to_string(directory.join(name))
            .await
            .unwrap();
        assert_eq!(content, expected);
    }
}
