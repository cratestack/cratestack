//! The envelope layer against hand-built routers. The toy envelope's tests
//! need only the `envelope` feature (they prove the layer works with no
//! COSE crate at all); the rest use the COSE envelope and the published test
//! keys of `cratestack-cose/tests/vectors/keys.json` (never use them
//! elsewhere). Generated routers, the rate limiter and the idempotency
//! layer are exercised in `cratestack-api/tests/cose_*.rs`.

mod adversarial_envelope;
mod fixtures;
mod fixtures_routes;
mod hostile;
mod support;
mod toy;
#[cfg(feature = "cose")]
mod zero_copy;

#[cfg(feature = "cose")]
mod adversarial;
#[cfg(feature = "cose")]
mod batch_policy;
#[cfg(feature = "cose")]
mod batch_signed;
#[cfg(feature = "cose")]
mod bound_headers;
#[cfg(feature = "cose")]
mod builder;
#[cfg(feature = "cose")]
mod cbor_only;
#[cfg(feature = "cose")]
mod chain;
#[cfg(feature = "cose")]
mod chain_attacks;
#[cfg(feature = "cose")]
mod chain_edges;
#[cfg(feature = "cose")]
mod chain_failing;
#[cfg(feature = "cose")]
mod chain_forgery;
#[cfg(feature = "cose")]
mod chain_support;
#[cfg(feature = "cose")]
mod chain_verify;
#[cfg(feature = "cose")]
mod composite;
#[cfg(feature = "cose")]
mod composite_refusals;
#[cfg(feature = "cose")]
mod composite_support;
#[cfg(feature = "cose")]
mod contracts;
#[cfg(feature = "cose")]
mod contracts_counting;
#[cfg(feature = "cose")]
mod contracts_history;
#[cfg(feature = "cose")]
mod contracts_support;
#[cfg(feature = "cose")]
mod cose_support;
#[cfg(feature = "cose")]
mod fail_closed;
#[cfg(feature = "cose")]
mod mounts;
#[cfg(feature = "cose")]
mod off_mode;
#[cfg(feature = "cose")]
mod optional;
#[cfg(feature = "cose")]
mod optional_signed;
#[cfg(feature = "cose")]
mod payload_types;
#[cfg(feature = "cose")]
mod payload_types_builder;
#[cfg(feature = "cose")]
mod payload_types_charset;
#[cfg(feature = "cose")]
mod payload_types_compact;
#[cfg(feature = "cose")]
mod payload_types_compat;
#[cfg(feature = "cose")]
mod payload_types_optional;
#[cfg(feature = "cose")]
mod payload_types_reads;
#[cfg(feature = "cose")]
mod payload_types_reads_checked;
#[cfg(feature = "cose")]
mod payload_types_refusals;
#[cfg(feature = "cose")]
mod payload_types_rpc;
#[cfg(feature = "cose")]
mod payload_types_support;
#[cfg(feature = "cose")]
mod plugins;
#[cfg(feature = "cose")]
mod required_rest;
#[cfg(feature = "cose")]
mod required_rest_errors;
#[cfg(feature = "cose")]
mod required_rpc;
#[cfg(feature = "cose")]
mod resume;
#[cfg(feature = "cose")]
mod resume_refusals;
#[cfg(feature = "cose")]
mod resume_support;
#[cfg(feature = "cose")]
mod resume_verify;
#[cfg(feature = "cose")]
mod resume_world;
#[cfg(feature = "cose")]
mod rpc_head;
#[cfg(feature = "cose")]
mod rpc_modes;
#[cfg(feature = "cose")]
mod rpc_rules;
#[cfg(feature = "cose")]
mod sealed_reply;
#[cfg(feature = "cose")]
mod signed_subscription;
#[cfg(feature = "cose")]
mod signed_subscription_chain;
#[cfg(feature = "cose")]
mod signed_subscription_chain_attacks;
#[cfg(feature = "cose")]
mod signed_subscription_exits;
#[cfg(feature = "cose")]
mod signed_subscription_lifetime;
#[cfg(feature = "cose")]
mod signed_subscription_refusals;
#[cfg(feature = "cose")]
mod signed_subscription_rest;
#[cfg(feature = "cose")]
mod signed_subscription_support;
#[cfg(feature = "cose")]
mod streams;
#[cfg(feature = "cose")]
mod subscription_frames;
