pub mod handler;
pub mod processing;
pub mod schemas;
pub mod server;
pub mod tools;
use crate::{Result, cli::WorkMode, config::AppConfig};
use rmcp::transport::{
    StreamableHttpServerConfig,
    streamable_http_server::{session::never::NeverSessionManager, tower::StreamableHttpService},
};
pub(crate) fn http_service(
    config: &AppConfig,
) -> Result<StreamableHttpService<tools::ToolService, NeverSessionManager>> {
    let tools = tools::ToolService::new(config.clone())?;
    let http_config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(config.server.json_response)
        .with_allowed_hosts(config.server.allowed_hosts.clone())
        .with_allowed_origins(config.server.allowed_origins.clone());
    Ok(StreamableHttpService::new(
        move || Ok(tools.clone()),
        NeverSessionManager::default().into(),
        http_config,
    ))
}
#[inline]
pub(crate) fn local_service(
    config: &AppConfig,
    mode: WorkMode,
    credentials: tools::ToolCredentials,
) -> Result<tools::ToolService> {
    let mut local_config = config.clone();
    local_config.ssrf.block_private_networks = false;
    local_config.ssrf.block_local_hostnames = false;
    tools::ToolService::new_with_credentials(local_config, credentials, mode)
}
