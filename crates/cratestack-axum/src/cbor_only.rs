//! [`CborOnlyLayer`]: a service that has decided "CBOR only, no JSON
//! anywhere" (cratestack#1380) puts this layer outermost, and no refusal
//! from anything behind it can be JSON.
//!
//! The layers in this crate ([`crate::ratelimit`], [`crate::idempotency`],
//! [`crate::envelope_layer`], [`crate::compact_layer`]) and the generated
//! router each build their own refusals, and each negotiates the body's codec
//! from the request's `Accept`: a layer wrapped around a router cannot see
//! the router's codec. Rather than thread a flag through every one of them,
//! this layer closes the one door they all use. It
//!
//! - refuses a request body declared JSON (`415`),
//! - refuses an `Accept` that names only JSON (`406`),
//! - removes JSON from an `Accept` that also names something else, so no
//!   layer behind it can select it,
//! - refuses the WebSocket `codec=json` query and a JSON-only subprotocol
//!   offer (`406`).
//!
//! Its own refusals are CBOR [`RpcErrorBody`]s. Put it **outermost**, outside
//! every other layer, or a layer outside it can still answer in JSON. The
//! generated `rpc_router` of a `transport rpc cbor_only` schema applies it
//! to the router itself, which covers the router's own refusals; the layers a
//! service stacks around that router are the service's to put it outside of.

mod guard;
mod service;

pub use service::{CborOnlyLayer, CborOnlyService};

#[cfg(test)]
mod tests;
