use crate::{
    VERSION,
    error::AppError,
    mcp::tools::{ToolOutput, ToolService},
};
use axum::http::HeaderMap;
use rmcp::{
    ErrorData as McpError, ServerHandler,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
        JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig,
        Tool,
    },
    service::{MaybeSendFuture, RequestContext, RoleServer},
};
use sonic_rs::Value;
#[expect(
    clippy::missing_trait_methods,
    reason = "RMCP defaults are intentionally used for protocol hooks this tools-only server does not advertise."
)]
impl ServerHandler for ToolService {
    #[inline]
    fn get_info(&self) -> ServerConfig {
        let server = &self.config().server;
        let capabilities = ServerCapabilities::builder().enable_tools().build();
        ServerConfig::new(capabilities)
            .with_server_info(Implementation::new(server.name.clone(), VERSION))
            .with_instructions(server.instructions.clone())
    }
    #[inline]
    fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ListToolsResult, McpError>> + MaybeSendFuture + '_ {
        let mut result = ListToolsResult::with_all_items(self.tool_definitions());
        if context
            .protocol_version()
            .is_some_and(|version| !version.has_initialize())
        {
            let cache = &self.config().protocol.tools_list_cache;
            result = result
                .with_ttl_ms(cache.ttl_ms)
                .with_cache_scope(cache.scope);
        }
        core::future::ready(Ok(result))
    }
    #[inline]
    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.tool(name)
    }
    #[inline]
    #[expect(
        clippy::manual_async_fn,
        reason = "The trait requires return-position futures with MaybeSendFuture bounds."
    )]
    fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<CallToolResponse, McpError>> + MaybeSendFuture + '_ {
        async move {
            let tool_name = request.name.as_ref();
            if !self.has_tool(tool_name) {
                return Err(McpError::invalid_params(
                    format!("Unknown tool: {tool_name}"),
                    None,
                ));
            }
            let empty_headers = HeaderMap::new();
            let headers = request_headers(&context).unwrap_or(&empty_headers);
            let arguments = sonic_arguments(request.arguments)?;
            match self.call(tool_name, arguments, headers).await {
                Ok(output) => tool_result(&output).map(Into::into),
                Err(error) => tool_failure(error).map(Into::into),
            }
        }
    }
}
fn request_headers(context: &RequestContext<RoleServer>) -> Option<&HeaderMap> {
    context
        .extensions
        .get::<http::request::Parts>()
        .map(|parts| &parts.headers)
}
fn sonic_arguments(arguments: Option<JsonObject>) -> Result<Option<Value>, McpError> {
    let Some(raw_arguments) = arguments else {
        return Ok(None);
    };
    sonic_rs::to_value(&rmcp::serde_json::Value::Object(raw_arguments))
        .map(Some)
        .map_err(|error| {
            McpError::internal_error(format!("failed to read arguments: {error}"), None)
        })
}
pub(crate) fn tool_result(output: &ToolOutput) -> Result<CallToolResult, McpError> {
    let mut result = CallToolResult::success(vec![ContentBlock::text(output.standard_text())]);
    result.structured_content = Some(output.structured().map_err(to_mcp_error)?);
    Ok(result)
}
fn tool_failure(error: AppError) -> Result<CallToolResult, McpError> {
    let message = error.into_tool_error().map_err(to_mcp_error)?;
    Ok(CallToolResult::error(vec![ContentBlock::text(message)]))
}
fn to_mcp_error(error: AppError) -> McpError {
    match error {
        AppError::Client(message) => McpError::invalid_params(message, None),
        AppError::Config(message) | AppError::Upstream(message) => {
            McpError::internal_error(message, None)
        }
        AppError::Internal(_) => McpError::internal_error(
            "Unexpected server error. Retry the request or contact the service operator.",
            None,
        ),
    }
}
