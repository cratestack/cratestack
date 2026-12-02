//! What the server says about itself: the versions it speaks, the
//! `serverInfo` it reports, `get_info`'s config, and the three methods whose
//! answer is that config, a constant or a refusal: `server/discover`,
//! `completion/complete` and a legacy `initialize`. Split from `server.rs`
//! for the file-length ceiling.
//!
//! Neither answer depends on who asks, and `rmcp`'s own defaults would
//! serve both whoever did. Both resolve the caller anyway (maintainer
//! decision on cratestack#1040), so that over Streamable HTTP no method
//! answers a request that reached the handler without the guard's caller:
//! each fails closed with `-32603`, like `tools/list` and `tools/call`.
//! Over stdio the caller is fixed and the check always passes.
//!
//! `discovered` and `completed` take the request's extensions rather than a
//! `RequestContext`, as `resources::listed` does, because `rmcp` does not
//! let a test build one. The `ServerHandler` overrides in `server.rs` are
//! their only callers; `rmcp` reaches those through its generic
//! `handle_request` dispatch, on stdio and on both Streamable HTTP paths.

use std::borrow::Cow;

use rmcp::model::{
    CompleteResult, DiscoverResult, Extensions, Implementation, InitializeRequestParams,
    InitializeResult, ProtocolVersion, ResourcesCapability, ServerCapabilities, ServerConfig,
};
use rmcp::{ErrorData, ServerHandler};

use super::McpServer;
use crate::table::McpTools;

/// The versions [`ServerHandler::supported_protocol_versions`] returns:
/// 2025-11-25, whose `initialize` is answered, and 2026-07-28. No older one. A `static` because the trait wants a `'static` slice.
pub(crate) static SUPPORTED: [ProtocolVersion; 2] =
    [ProtocolVersion::V_2025_11_25, ProtocolVersion::V_2026_07_28];

impl<T: McpTools> McpServer<T> {
    /// The `serverInfo` `server/discover` reports. Defaults to this crate's
    /// own name and version.
    pub fn with_implementation(mut self, name: &str, version: &str) -> Self {
        self.implementation = Implementation::new(name, version);
        self
    }

    /// `get_info`'s answer.
    pub(super) fn config(&self) -> ServerConfig {
        let mut capabilities = ServerCapabilities::builder().enable_tools().build();
        // Only a table with resources advertises them (cratestack#1040).
        if !self.tools.resources().is_empty() {
            capabilities.resources = Some(ResourcesCapability::default());
        }
        let mut config = ServerConfig::new(capabilities);
        config.protocol_version = ProtocolVersion::V_2026_07_28;
        config.server_info = self.implementation.clone();
        config
    }

    /// Exactly `rmcp`'s default `ServerHandler::discover` (3.4.1,
    /// `handler/server.rs`), behind the caller check.
    pub(super) fn discovered(&self, extensions: &Extensions) -> Result<DiscoverResult, ErrorData> {
        self.caller.resolve_from(extensions)?;
        let versions = Cow::into_owned(self.supported_protocol_versions());
        Ok(DiscoverResult::from_server_info(versions, self.get_info()))
    }

    /// An `initialize`, behind the caller check (maintainer decision on
    /// cratestack#1033, answering #1068's question; widened to 2025-11-25 by
    /// the owner, 2026-12-02). A request without the guard's caller is
    /// refused like any other method, `-32603`, so `serverInfo` and the
    /// capabilities are never answered below the guard. With the caller, 2025-11-25 is
    /// agreed and any other version is `-32022` with the list. Over stdio
    /// the caller is fixed. `rmcp`'s default also records the peer's
    /// `clientInfo`; nothing is recorded for a refusal.
    pub(super) fn initialized(
        &self,
        extensions: &Extensions,
        request: &InitializeRequestParams,
    ) -> Result<InitializeResult, ErrorData> {
        self.caller.resolve_from(extensions)?;
        // `rmcp` would agree on the newest supported version with a
        // handshake when the client asks for an older one (a fallback it
        // designed for pinned clients). This server answers the one version
        // it serves with `initialize`, or says which exist.
        if !SUPPORTED.contains(&request.protocol_version) {
            return Err(ErrorData::unsupported_protocol_version(
                request.protocol_version.clone(),
                &SUPPORTED,
            ));
        }
        self.negotiate_initialize(request)
    }

    /// Nothing here is completed (no prompts, and no resource template
    /// variable offers values), so the answer is `rmcp`'s default, an empty
    /// list, behind the caller check.
    pub(super) fn completed(&self, extensions: &Extensions) -> Result<CompleteResult, ErrorData> {
        self.caller.resolve_from(extensions)?;
        Ok(CompleteResult::default())
    }
}
