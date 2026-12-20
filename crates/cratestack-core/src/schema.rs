//! Schema IR — the parsed shape of a `.cstack` file. Every IR node
//! carries source-span back-pointers so consumers can map errors to
//! positions in the original text.

mod attribute_syntax;
pub mod attribute_text;
pub mod authn_attribute;
pub mod column_generation;
pub mod composite_key;
pub mod composite_unique;
pub mod computed_attribute;
pub mod default_functions;
pub mod default_literal;
pub mod default_markers;
mod default_sql;
pub mod device_auth_attribute;
pub mod device_auth_role;
pub mod enum_ordinal;
mod field_list;
pub mod frames_attribute;
pub mod index_attribute;
pub mod int_width;
pub mod internal_attribute;
pub mod mcp;
pub mod model;
mod packed;
pub mod positions;
pub mod postgres_version;
pub mod procedure;
pub mod query;
pub mod regex_literal;
pub mod registered_functions;
pub mod rename_attribute;
pub mod selection;
pub mod spatial;
mod sql_body;
pub mod sql_indexes;
pub mod sql_reserved_words;
pub mod storage_names;
pub mod stream_attribute;
pub mod topic;
mod type_ref_cursor;
pub mod view;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub use attribute_text::{
    PRIMARY_KEY_ATTRIBUTE, field_attribute_name, is_primary_key_attribute, is_relation_attribute,
};
pub use authn_attribute::{
    AUTHN_ATTRIBUTE, AUTHN_KEYS, AUTHN_MAX_AGE_LIMIT, ParsedAuthn, authn_attribute,
    parse_authn_attribute,
};
pub use column_generation::{IDENTITY_FORMS, IdentityKind, parse_generated, parse_identity};
pub use composite_key::parse_composite_id_attribute;
pub use composite_unique::{ParsedCompositeUnique, parse_composite_unique_attribute};
pub use computed_attribute::{
    ComputedParamsArg, computed_params_type_name, is_computed_attribute, is_computed_field,
    parse_computed_params_arg,
};
pub use device_auth_attribute::{
    DEVICE_AUTH_ATTRIBUTE, DEVICE_AUTH_KEYS, ParsedDeviceAuth, device_auth_attribute,
    is_device_auth, parse_device_auth_attribute, procedure_device_auth,
};
pub use device_auth_role::DeviceAuthRole;
pub use enum_ordinal::{
    ENUM_OPEN_ATTRIBUTE, ENUM_ORDINAL_MAX, ENUM_RESERVED_ATTRIBUTE, ReservedOrdinals,
};
pub use frames_attribute::{
    FRAMES_ATTRIBUTE, FRAMES_HEADER, FramesMode, SubscriptionFrames, is_frames_attribute,
    parse_frames_argument, parse_frames_attribute,
};
pub use index_attribute::{ParsedIndexAttribute, parse_index_attribute};
pub use int_width::{DB_INTEGER_ATTRIBUTE, DB_SMALLINT_ATTRIBUTE, IntWidth};
pub use internal_attribute::{INTERNAL_ACTIONS, model_internal_actions, parse_internal_attribute};
pub use mcp::{MCP_MAX_PAGE_SIZE, McpConfig, McpName, ModelMcpExposure, ProcedureMcpExposure};
pub use model::{
    Attribute, EnumDecl, EnumVariant, Field, MixinDecl, Model, TypeArity, TypeDecl, TypeRef,
};
pub use packed::PACKED_NOT_SERVED;
pub use positions::without_source_positions;
pub use procedure::{Procedure, ProcedureArg, ProcedureKind};
pub use query::{QUERY_SQL_ATTRIBUTE, Query, scan_sql_placeholders};
pub use rename_attribute::{RENAME_ARGUMENT_FORM, parse_rename_from, rename_marker_from};
pub use selection::SelectionQuery;
pub use spatial::{canonical_geometry_subtype, geometry_subtype_names};
pub use sql_indexes::{SqlIndex, model_sql_indexes};
pub use storage_names::{
    MAP_ARGUMENT_FORM, RESERVED_TABLE_PREFIXES, SQL_IDENTIFIER_MAX_BYTES, StorageNameKind,
    map_marker_name, parse_map_name, validate_sql_identifier,
};
pub use stream_attribute::{
    RESUME_HEADER, ResumableStreams, STREAM_ATTRIBUTE, StreamOptions, is_stream_attribute,
    parse_stream_attribute,
};
pub use topic::Topic;
pub use view::{View, ViewSource};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceSpan {
    pub start: usize,
    pub end: usize,
    pub line: usize,
}

/// Wire-shape the schema generates for. Picked once per schema (via
/// the top-level `transport rest|rpc` directive) so generated servers
/// and clients only carry one binding's worth of surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransportStyle {
    #[default]
    Rest,
    Rpc,
}

impl TransportStyle {
    pub const fn as_str(&self) -> &'static str {
        match self {
            TransportStyle::Rest => "rest",
            TransportStyle::Rpc => "rpc",
        }
    }
}

/// An opt-in framework/database capability a schema announces via a
/// top-level `extension <name> { }` block (cratestack#153). Declaring an
/// extension only unlocks schema-visible *syntax* for that capability
/// (e.g. `@no_rate_limit`, the `Vector(n)` scalar type) — it never gates
/// codegen or runtime behavior by itself; that's a separate, same-named
/// Cargo feature per consuming crate (cratestack#161, out of scope here).
///
/// This is a closed list by design, not an arbitrary-extension mechanism
/// — see `docs/design/extensions.md` §7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtensionKind {
    RateLimit,
    Pgvector,
    Postgis,
    /// The WebTransport subscription binding
    /// (`docs/design/subscriptions-websocket.md` §6a, §9).
    Webtransport,
    /// The WebSocket subscription binding
    /// (`docs/design/subscriptions-websocket.md` §6, §9, decision O4).
    Websocket,
}

impl ExtensionKind {
    /// Every recognized extension name, in a stable order — used to build
    /// clear "expected one of: ..." error messages.
    pub const ALL: [ExtensionKind; 5] = [
        ExtensionKind::RateLimit,
        ExtensionKind::Pgvector,
        ExtensionKind::Postgis,
        ExtensionKind::Webtransport,
        ExtensionKind::Websocket,
    ];

    pub const fn as_str(&self) -> &'static str {
        match self {
            ExtensionKind::RateLimit => "rate_limit",
            ExtensionKind::Pgvector => "pgvector",
            ExtensionKind::Postgis => "postgis",
            ExtensionKind::Webtransport => "webtransport",
            ExtensionKind::Websocket => "websocket",
        }
    }

    /// Parses the bare name written after `extension` in `.cstack` source
    /// (e.g. `rate_limit` in `extension rate_limit { }`). `None` for any
    /// name outside the closed, framework-maintained list.
    pub fn parse_name(name: &str) -> Option<Self> {
        ExtensionKind::ALL
            .into_iter()
            .find(|kind| kind.as_str() == name)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Schema {
    pub datasource: Option<Datasource>,
    pub auth: Option<AuthBlock>,
    /// Untyped top-level config blocks. Empty for every schema the parser
    /// produces today: `mcp { }` was the only block that ever landed here,
    /// and it is now [`Self::mcp`]. Kept so IR snapshots that carry the key
    /// still deserialize.
    pub config_blocks: Vec<ConfigBlock>,
    pub mixins: Vec<MixinDecl>,
    pub models: Vec<Model>,
    pub types: Vec<TypeDecl>,
    pub enums: Vec<EnumDecl>,
    pub procedures: Vec<Procedure>,
    #[serde(default)]
    pub views: Vec<View>,
    /// `query` blocks — declarative parameterized custom-SQL reads
    /// (cratestack#867). `#[serde(default)]` like `views` above so an IR
    /// snapshot produced before this field existed still deserializes.
    ///
    /// Deliberately a list of its own rather than a flag on `procedures`:
    /// every route/op-descriptor/client-stub emission site iterates
    /// `procedures` and `models`, so a list none of them looks at is what
    /// makes "no client surface" structural instead of a filter that can
    /// be forgotten at one of five sites (design §1/§5).
    #[serde(default)]
    pub queries: Vec<Query>,
    /// `subscription procedure` declarations
    /// (`docs/design/subscriptions-websocket.md` §3.2, slice S4). A list of
    /// their own, like [`Self::queries`]: every unary route, op descriptor
    /// and client stub iterates [`Self::procedures`], and none of them may
    /// emit a unary call for a subscription. A [`Procedure`] here has
    /// `kind == ProcedureKind::Query`, which means nothing for it.
    /// `skip_serializing_if` keeps a schema without any serializing exactly
    /// as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subscription_procedures: Vec<Procedure>,
    /// `topic` declarations (§3.4, slice S4): server-internal, no route.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub topics: Vec<Topic>,
    #[serde(default)]
    pub transport: TransportStyle,
    /// `transport rpc cbor_only`: the service speaks CBOR and nothing else.
    /// The generated router mounts no SSE route and answers every refusal in
    /// CBOR, and the generated clients never select SSE or a JSON socket.
    /// Only `transport rpc` can set it; the parser refuses it on `rest`.
    /// `skip_serializing_if` keeps a schema without it serializing, and
    /// hashing, exactly as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cbor_only: bool,
    /// `transport rpc packed` / `transport rest packed`: the schema switches
    /// packed on. Only the main file may write it, like the rest of the
    /// `transport` line. `cratestack check` then asks every operation that
    /// answers a list to say `@share` or `@no_share`. Nothing serves packed
    /// yet, so the macros and generators refuse such a schema
    /// ([`Schema::refuse_packed`]). Absent from a schema's digest unless set.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub packed: bool,
    /// Opt-in framework/database capabilities this schema declared via
    /// top-level `extension <name> { }` blocks (cratestack#153). Empty for
    /// every schema that declares none — no behavior change.
    #[serde(default)]
    pub declared_extensions: BTreeSet<ExtensionKind>,
    /// The top-level `mcp { }` block, typed (ADR 0002, cratestack#1036).
    /// It used to land in [`Self::config_blocks`] as raw text lines that
    /// nothing read; it no longer does, and the block's span for
    /// cratestack#993 is [`McpConfig::span`]. `skip_serializing_if` keeps a
    /// schema without MCP serializing exactly as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp: Option<McpConfig>,
}

impl Schema {
    pub fn summary(&self) -> OwnedSchemaSummary {
        OwnedSchemaSummary {
            mixins: self.mixins.iter().map(|mixin| mixin.name.clone()).collect(),
            models: self.models.iter().map(|model| model.name.clone()).collect(),
            types: self.types.iter().map(|ty| ty.name.clone()).collect(),
            enums: self
                .enums
                .iter()
                .map(|enum_decl| enum_decl.name.clone())
                .collect(),
            procedures: self
                .procedures
                .iter()
                .map(|procedure| procedure.name.clone())
                .collect(),
            views: self.views.iter().map(|view| view.name.clone()).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaSummary {
    pub mixins: &'static [&'static str],
    pub models: &'static [&'static str],
    pub types: &'static [&'static str],
    pub enums: &'static [&'static str],
    pub procedures: &'static [&'static str],
    pub views: &'static [&'static str],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedSchemaSummary {
    pub mixins: Vec<String>,
    pub models: Vec<String>,
    pub types: Vec<String>,
    pub enums: Vec<String>,
    pub procedures: Vec<String>,
    #[serde(default)]
    pub views: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Datasource {
    pub docs: Vec<String>,
    pub name: String,
    pub name_span: SourceSpan,
    pub entries: Vec<ConfigEntry>,
    pub span: SourceSpan,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuthBlock {
    pub docs: Vec<String>,
    pub name: String,
    pub name_span: SourceSpan,
    pub fields: Vec<Field>,
    pub span: SourceSpan,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfigBlock {
    pub docs: Vec<String>,
    pub name: String,
    pub entries: Vec<String>,
    pub span: SourceSpan,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfigEntry {
    pub key: String,
    pub value: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_kind_as_str() {
        assert_eq!(ExtensionKind::RateLimit.as_str(), "rate_limit");
        assert_eq!(ExtensionKind::Pgvector.as_str(), "pgvector");
        assert_eq!(ExtensionKind::Postgis.as_str(), "postgis");
        assert_eq!(ExtensionKind::Webtransport.as_str(), "webtransport");
        assert_eq!(ExtensionKind::Websocket.as_str(), "websocket");
    }

    #[test]
    fn extension_kind_parse_name() {
        assert_eq!(
            ExtensionKind::parse_name("rate_limit"),
            Some(ExtensionKind::RateLimit)
        );
        assert_eq!(
            ExtensionKind::parse_name("pgvector"),
            Some(ExtensionKind::Pgvector)
        );
        assert_eq!(
            ExtensionKind::parse_name("postgis"),
            Some(ExtensionKind::Postgis)
        );
        assert_eq!(
            ExtensionKind::parse_name("webtransport"),
            Some(ExtensionKind::Webtransport)
        );
        assert_eq!(ExtensionKind::parse_name("unknown"), None);
    }

    #[test]
    fn extension_kind_all_constant() {
        assert_eq!(ExtensionKind::ALL.len(), 5);
        assert!(ExtensionKind::ALL.contains(&ExtensionKind::Websocket));
        assert!(ExtensionKind::ALL.contains(&ExtensionKind::RateLimit));
        assert!(ExtensionKind::ALL.contains(&ExtensionKind::Pgvector));
        assert!(ExtensionKind::ALL.contains(&ExtensionKind::Postgis));
        assert!(ExtensionKind::ALL.contains(&ExtensionKind::Webtransport));
    }

    #[test]
    fn extension_kind_serde_roundtrip() {
        for kind in ExtensionKind::ALL.iter() {
            let json = serde_json::to_string(kind).unwrap();
            let deserialized: ExtensionKind = serde_json::from_str(&json).unwrap();
            assert_eq!(*kind, deserialized);
        }
    }
}
