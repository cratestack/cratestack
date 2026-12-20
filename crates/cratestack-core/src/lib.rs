//! `cratestack-core` — backend-agnostic primitives shared by every
//! crate in the framework: schema IR, audit + envelope primitives,
//! the `CratestackError` / `CratestackContext` / `Value` types, batch envelopes,
//! RPC wire shapes, and field-level validators.
//!
//! The public surface is intentionally flat at the crate root: every
//! type re-exports from a focused submodule below, so callers can
//! keep writing `cratestack_core::CratestackError` while the implementation
//! lives in `cratestack_core::error`. New code can opt into the
//! submodule paths directly.

pub mod audit;
pub mod authn;
pub mod backplane;
pub mod batch;
pub mod bigint;
pub mod builder;
pub mod chain;
pub mod client_contract;
pub mod codec;
pub mod compact;
pub mod composite_id;
pub mod context;
pub mod credential;
pub mod cuid;
pub mod cursor;
pub mod datetime;
pub mod decimal;
pub mod envelope;
pub mod error;
pub mod events;
pub mod find_many;
pub mod idempotency_record;
pub mod json;
pub mod lenient_bytes;
pub mod lenient_uuid;
pub mod limits;
pub mod log_throttle;
pub mod op_list;
pub mod page;
pub mod pascal_case;
pub mod patch;
pub mod procedure_route;
pub mod projection;
pub mod route_naming;
pub mod rpc;
pub mod rust_keywords;
pub mod schema;
pub mod schema_identity;
pub mod store;
pub mod subscription;
pub mod subscription_revocation;
pub mod subscription_wire;
pub mod transport;
pub mod validators;
pub mod value;
pub mod wire_bytes;
pub mod wire_shape;

/// Body bytes carried through the transport layer.
pub type CratestackBody = bytes::Bytes;

// Backwards-compatible re-exports so external crates keep using
// `cratestack_core::Type` rather than `cratestack_core::module::Type`.

pub use audit::{
    AuditActor, AuditEvent, AuditOperation, AuditSink, MulticastAuditSink, NoopAuditSink,
    TransactionIsolation,
};
pub use authn::{
    AuthnRequirement, STEP_UP_ERROR, STEP_UP_MESSAGE, Unmet, require_authn, require_authn_at,
};
pub use batch::{
    BATCH_MAX_ITEMS, BatchItemError, BatchItemResult, BatchItemStatus, BatchRequest, BatchResponse,
    BatchSummary, find_duplicate_position,
};
pub use bigint::{BigInt, ParseBigIntError};
pub use chain::{FirstSuccess, Or, first_success};
pub use codec::{
    Binding, BodyShape, BoundHeaders, CONTRACT_HEADER, CONTRACT_HEADER_VALUE_LEN,
    CONTRACT_SELECTOR_LEN, CONTRACT_UNSUPPORTED_CODE, CONTRACT_UNSUPPORTED_REST_CODE,
    COSE_SEQ_MEDIA_TYPE, ContractSelector, CratestackCodec, CratestackEnvelope,
    DEFAULT_PAYLOAD_MEDIA_TYPE, MAX_PAYLOAD_ACCEPT_ENTRIES, MAX_PAYLOAD_TYPE_LEN, NONCE_HEADER,
    NONCE_HEADER_VALUE_LEN, NoEnvelope, OpenedFrame, PAYLOAD_ACCEPT_HEADER, PAYLOAD_TYPE_HEADER,
    PAYLOAD_TYPE_NOT_ACCEPTABLE_CODE, PAYLOAD_TYPE_NOT_ACCEPTABLE_REST_CODE,
    PAYLOAD_TYPE_UNSUPPORTED_CODE, PAYLOAD_TYPE_UNSUPPORTED_REST_CODE, PathParams,
    REQUEST_NONCE_LEN, RequestDigest, RequestKind, RequestNonce, ResponseBinding, ResumeCursors,
    ResumeFrom, ResumePoint, SealedItem, StreamCadence, StreamEnd, StreamOpener, StreamSealer,
    UNAUTHENTICATED, is_sealable_payload_type, parse_payload_accept, parse_payload_type,
    payload_accept_header_value, request_digest, request_digest_unsigned,
};
pub use context::{
    AuthProvider, CachedAuthProvider, ClaimType, CratestackAuthIdentity, CratestackContext,
    CratestackContextBuilder, KeyRole, PrincipalContext, PrincipalFacet, RESERVED_CLAIMS,
    RequestContext, ReservedClaim, SystemContext, VerifiedSigner,
};
// `Decimal` only exists when EXACTLY ONE decimal backend feature is
// active; `RustDecimal`/`BigDecimal` each only exist under their own
// feature independently of the other; `DecimalValue` is unconditional —
// see `decimal`'s module doc (cratestack#505 Direction 2).
pub use backplane::{
    BackplaneFuture, BackplaneMessage, BackplaneReceiver, InProcessBackplane,
    SubscriptionBackplane, TopicHandle, model_event_channel, topic_channel,
};
pub use client_contract::{
    AcceptedContracts, BATCH_CONTRACT_KEY, CLIENT_CONTRACT_DOMAIN, ClientOp, ContractLock,
    Generation, Incompatible, LOCK_FORMAT, LockError, OP_CONTRACT_DOMAIN, OpContracts, OpTarget,
    Pruned, Verdict, bound_contracts, classify, client_contract_digest, client_ops, digest_hex,
    find_contract, is_resumable_stream, op_contract_digest, op_contract_digests, op_contract_json,
    op_keys, resumable_streams, subscription_frames,
};
pub use credential::Credential;
pub use cursor::{MAX_CURSOR_LEN, cursor_scalar, decode_cursor, encode_cursor};
pub use datetime::{DateTime, OutOfTimestampRange, ParseDateTimeError};
// `DateTime`'s engine, so a consumer names `jiff::SignedDuration` or
// `jiff::Timestamp` or `jiff::civil::DateTime` at the version `DateTime`
// converts to and from.
#[cfg(feature = "decimal-bigdecimal")]
pub use decimal::BigDecimal;
#[cfg(all(feature = "decimal-rust-decimal", not(feature = "decimal-bigdecimal")))]
pub use decimal::Decimal;
#[cfg(all(feature = "decimal-bigdecimal", not(feature = "decimal-rust-decimal")))]
pub use decimal::Decimal;
pub use decimal::DecimalValue;
#[cfg(feature = "decimal-rust-decimal")]
pub use decimal::RustDecimal;
pub use envelope::{
    DEFAULT_WINDOW, InMemoryNonceStore, InMemoryReplayWindowStore, KeyProvider, MAX_WINDOW,
    NonceStore, ReplayVerdict, ReplayWindowStore, StaticKeyProvider, WindowState, validate_window,
};
pub use error::{
    AbortOwnership, AuthRefusal, AuthRefusalKind, CratestackError, CratestackErrorResponse,
    DOMAIN_ERROR_HEADER, DOMAIN_ERROR_MEMBER, DbErrorInfo, DomainError, DomainErrorInvalid,
    ErrorDetails, MAX_DOMAIN_ERROR_BODY_BYTES, MAX_ERROR_DETAILS_BYTES, RESERVED_ENVELOPE_MEMBERS,
    StreamEndNotice, StreamEndReason, TransactionAbort, parse_cuid,
};
pub use events::{
    CratestackEventBus, CratestackEventEnvelope, CratestackEventFuture, ModelEvent, ModelEventKind,
    SubscriptionGuard, SubscriptionHandle, event_topic, parse_emit_attribute,
};
pub use find_many::FieldFilterInput;
pub use idempotency_record::{IdempotencyRecord, ReservationOutcome};
pub use jiff;
pub use json::Json;
pub use lenient_bytes::{
    LenientBytes, LenientOptionalBytes, deserialize_bytes, deserialize_bytes_list,
    deserialize_double_option_bytes, deserialize_optional_bytes, deserialize_optional_bytes_list,
};
pub use lenient_uuid::{
    LenientUuid, deserialize_double_option_uuid, deserialize_optional_uuid,
    deserialize_optional_uuid_filter, deserialize_optional_uuid_list, deserialize_uuid,
    deserialize_uuid_list,
};
pub use limits::{DEFAULT_BODY_LIMIT_BYTES, MAX_RESPONSE_REBUFFER_BYTES};
pub use op_list::{
    ModelOpIds, ModelVerb, detail_route_of, model_detail_route, model_list_route, model_op_key,
    model_subscribe_route, model_verbs, procedure_op_key, subscription_procedure_op_key,
};
pub use page::{CursorPage, CursorPageInput, MAX_LIST_LIMIT, Page, PageInfo, PageInput};
pub use patch::deserialize_double_option;
pub use projection::ProjectionDecoder;
pub use schema::{
    Attribute, AuthBlock, ComputedParamsArg, ConfigBlock, ConfigEntry, Datasource,
    ENUM_OPEN_ATTRIBUTE, ENUM_ORDINAL_MAX, ENUM_RESERVED_ATTRIBUTE, EnumDecl, EnumVariant,
    ExtensionKind, FRAMES_ATTRIBUTE, FRAMES_HEADER, Field, FramesMode, INTERNAL_ACTIONS,
    MCP_MAX_PAGE_SIZE, McpConfig, McpName, MixinDecl, Model, ModelMcpExposure, OwnedSchemaSummary,
    PRIMARY_KEY_ATTRIBUTE, ParsedCompositeUnique, ParsedIndexAttribute, Procedure, ProcedureArg,
    ProcedureKind, ProcedureMcpExposure, QUERY_SQL_ATTRIBUTE, Query, ReservedOrdinals, Schema,
    SchemaSummary, SelectionQuery, SourceSpan, SqlIndex, SubscriptionFrames, Topic, TransportStyle,
    TypeArity, TypeDecl, TypeRef, View, ViewSource, canonical_geometry_subtype,
    computed_params_type_name, field_attribute_name, geometry_subtype_names, is_computed_attribute,
    is_computed_field, is_frames_attribute, is_primary_key_attribute, is_relation_attribute,
    model_internal_actions, model_sql_indexes, parse_composite_id_attribute,
    parse_composite_unique_attribute, parse_computed_params_arg, parse_frames_argument,
    parse_frames_attribute, parse_index_attribute, parse_internal_attribute, scan_sql_placeholders,
};
pub use schema_identity::{schema_digest, schema_digest_hex};
pub use store::{
    BoundedOutcome, BucketBudget, Charged, ClientStateStore, ConsumeRequest, IdempotencyStore,
    InMemoryStateStore, JsonFileStateStore, MAX_TTL_SECS, PersistedClientState, RateLimitConfig,
    RateLimitDecision, RateLimitStore, RequestJournalEntry, bucket_ttl_secs, scope_ttl_secs,
};
pub use store::{Enqueued, OfflineQueueStore, QueueItem, QueueStatus, QueuedRequest};
pub use subscription::{SubscriptionDispatcher, SubscriptionOpen, SubscriptionStream};
pub use subscription_revocation::{
    DEFAULT_MAX_TOMBSTONES, REVOCATION_CHANNEL, ResyncPolicy, RevocationKey, RevocationKeysFn,
    RevocationWatch, StreamRevocations, default_revocation_keys,
};
pub use transport::{
    OpDescriptor, OpKind, RouteTransportCapabilities, RouteTransportDescriptor, canonical_query,
    canonical_request_string,
};
// `validate_range_decimal` is generic over `DecimalValue`, so it is unconditional.
pub use validators::{
    FieldPath, ValidateFields, validate_email, validate_iso4217, validate_length,
    validate_length_bytes, validate_range_decimal, validate_range_i64, validate_uri,
};
pub use value::Value;
pub use wire_bytes::{BytesShape, WireBytes, serialize_bytes_shape};
pub use wire_shape::{WIRE_SHAPE_DOMAIN, WireShape, WireShapeError, wire_shape, wire_shapes};
