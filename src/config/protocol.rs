use rmcp::model::CacheScope;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProtocolConfig {
    pub tools_list_cache: ToolListCacheConfig,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ToolListCacheConfig {
    pub ttl_ms: u64,
    pub scope: CacheScope,
}
impl ProtocolConfig {
    pub(super) fn validate(&self) -> crate::Result<()> {
        if self.tools_list_cache.scope != CacheScope::Private {
            return Err(crate::error::AppError::config(
                "protocol.tools_list_cache.scope must be private because search schemas depend on credentials",
            ));
        }
        Ok(())
    }
}
