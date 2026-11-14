use crate::{
    Result,
    cli::{RuntimeCommand, RuntimeOptions, Transport, WorkMode, oneshot::Invocation},
    config::AppConfig,
    mcp::{
        self,
        handler::health,
        http_service,
        tools::{ToolCredentials, ToolOutput},
    },
};
use axum::{Router, routing::get};
use core::net::SocketAddr;
use rmcp::{serve_server, transport::stdio};
use std::{io::Write as _, process::ExitCode};
use tokio::net::TcpListener;
use tracing::info;
const STREAMABLE_HTTP_PATH: &str = "/mcp";
const HEALTH_PATH: &str = "/health";
#[expect(
    clippy::missing_inline_in_public_items,
    reason = "The async server entrypoint composes HTTP and stdio MCP services."
)]
pub async fn run(mut config: AppConfig, options: RuntimeOptions) -> anyhow::Result<ExitCode> {
    options.validate().map_err(anyhow::Error::from)?;
    match options.command {
        RuntimeCommand::Tool(invocation) => {
            config.chunking.enabled = false;
            run_command(config, options.credentials, invocation).await
        }
        RuntimeCommand::Mcp(mcp) => {
            config.chunking.enabled &= !mcp.no_chunking;
            match mcp.transport {
                Transport::Http => run_http(config, options.credentials).await,
                Transport::Stdio => run_stdio(config, mcp.mode, options.credentials).await,
            }?;
            Ok(ExitCode::SUCCESS)
        }
    }
}
async fn run_command(
    config: AppConfig,
    credentials: ToolCredentials,
    invocation: Invocation,
) -> anyhow::Result<ExitCode> {
    let result = async {
        let service = mcp::local_service(&config, WorkMode::Response, credentials)?;
        let (kind, arguments) = invocation.request.arguments()?;
        service
            .call(
                config.tools.name(kind),
                Some(arguments),
                &http::HeaderMap::new(),
            )
            .await
    }
    .await;
    let output =
        result.unwrap_or_else(|error| ToolOutput::command_error(&invocation.request, &error));
    writeln!(
        std::io::stdout().lock(),
        "{}",
        output.formatted(invocation.format)?
    )?;
    Ok(if output.failure().is_some() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}
async fn run_http(mut config: AppConfig, credentials: ToolCredentials) -> anyhow::Result<()> {
    config.providers.search = credentials.search.provider();
    if let Some(reader) = credentials.reader {
        config.providers.fetch = reader.provider();
    }
    let address = SocketAddr::new(config.server.host.parse()?, config.server.port);
    let router = router(config.clone()).map_err(anyhow::Error::from)?;
    let listener = TcpListener::bind(address).await?;
    info!("web MCP server listening on http://{address}{STREAMABLE_HTTP_PATH}");
    axum::serve(listener, router).await?;
    Ok(())
}
#[expect(
    clippy::missing_inline_in_public_items,
    reason = "The async server entrypoint performs MCP stdio I/O and is not an inline candidate."
)]
pub async fn run_stdio(
    config: AppConfig,
    mode: WorkMode,
    credentials: ToolCredentials,
) -> anyhow::Result<()> {
    let service = mcp::local_service(&config, mode, credentials)?;
    info!("web MCP server listening on stdio");
    let running = serve_server(service, stdio()).await?;
    let quit_reason = running.waiting().await?;
    info!(?quit_reason, "web MCP stdio server stopped");
    Ok(())
}
#[inline]
pub fn router(config: AppConfig) -> Result<Router> {
    let service = http_service(&config)?;
    Ok(Router::new()
        .route(HEALTH_PATH, get(health))
        .nest_service(STREAMABLE_HTTP_PATH, service)
        .with_state(config))
}
