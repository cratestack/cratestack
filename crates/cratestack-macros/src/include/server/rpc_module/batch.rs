//! `POST /rpc/batch` handler tokens — decodes a sequence of
//! `RpcRequest` frames, re-dispatches each through `rpc_dispatch_inner`,
//! and emits a sequence of `RpcResponseFrame`s in the same order.
//! Per-frame errors don't poison the batch; a malformed batch
//! envelope returns 400. See `docs/design/rpc-transport.md` §3.2.
//!
//! The frame count is capped at `BATCH_MAX_ITEMS` (cratestack#413) —
//! matching every other batch surface
//! (`crates/cratestack-sqlx/src/query/batch/validate.rs`,
//! `crates/cratestack-rusqlite/src/batch/support.rs`) — and checked
//! *before* the per-frame dispatch loop below, since each frame re-enters
//! the same policy + dispatch path unary calls use (`rpc_dispatch_inner`);
//! an unbounded frame count multiplies that full per-request cost by
//! however many frames a single body can hold.
//!
//! ## Authenticate the envelope once, not once per frame
//!
//! `rpc_dispatch_inner`'s per-op dispatch functions each independently
//! call `AuthProvider::authenticate` against a `CanonicalRequest` built
//! from `/rpc/<op_id>` and that op's own (here: re-encoded) frame body —
//! the identity that's actually correct for the real unary route those
//! functions were written for. Re-entering them once per batch frame
//! reused that unary-shaped identity unchanged, but the request a batch
//! client actually signs is the *whole* `POST /rpc/batch` call — one
//! method/path/body/signature covering every queued frame at once, per
//! `docs/design/rpc-transport.md` §5. Handing every frame's dispatch a
//! fabricated `/rpc/<op_id>` + single-frame body to authenticate against
//! is simply the wrong request for any `AuthProvider` whose verdict is
//! bound to the bytes it's given (a body-hash-bound request-signing
//! scheme, for instance) — and, independently, calling `authenticate()`
//! N times for one client-issued request breaks any provider that treats
//! a successful authentication as consuming a single-use nonce.
//!
//! So this handler authenticates the real envelope — `POST`,
//! `RPC_BATCH_PATH`, the untouched raw `body` this handler received —
//! exactly once, and hands every frame's dispatch a
//! [`::cratestack::CachedAuthProvider`] that already holds that one
//! verdict instead of re-deriving (and re-verifying) it per frame. The
//! per-op dispatch functions are untouched: `rpc_dispatch_inner` is
//! generic over its `Auth` parameter independently of the router's own,
//! so this only changes which concrete `AuthProvider` batch dispatch
//! hands them for the lifetime of one HTTP request.
//!
//! ## Two body shapes, one per-frame path
//!
//! A `Content-Type: application/cbor-seq` body (cratestack#1000) is read
//! incrementally by [`batch_seq`] instead of buffered; both shapes
//! dispatch each frame through the same `rpc_batch_frame` ([`batch_frame`]),
//! so a frame behaves identically in either. The streamed form
//! authenticates the envelope against an empty body, since the body has
//! not arrived (ADR 0005, "the cbor-seq batch upload").

use quote::quote;

use super::{batch_frame, batch_seq};

pub(super) fn build_batch_block() -> proc_macro2::TokenStream {
    let frame_fn = batch_frame::build_frame_fn();
    let seq_fn = batch_seq::build_seq_fn();
    quote! {
        #frame_fn
        #seq_fn

        async fn rpc_batch_dispatch<R, CR, C, Auth>(
            ::cratestack::axum::extract::State(state):
                ::cratestack::axum::extract::State<RpcRouterState<R, CR, C, Auth>>,
            headers: ::cratestack::axum::http::HeaderMap,
            client_ip_ctx: ClientIpContext,
            request: ::cratestack::axum::extract::Request,
        ) -> ::cratestack::axum::response::Response
        where
            R: super::procedures::ProcedureRegistry,
            CR: super::computed::ComputedFieldResolver,
            C: HttpTransport,
            Auth: ::cratestack::AuthProvider,
        {
            if headers.get(::cratestack::axum::http::header::CONTENT_TYPE).is_some()
                && headers.get("idempotency-key").is_some()
            {
                // A cbor-seq batch's refusal is an ordinary body (`batch_seq`).
                let mut error_headers = headers.clone();
                if ::cratestack::__private::is_cbor_seq_batch(&headers) {
                    error_headers.insert(
                        ::cratestack::axum::http::header::ACCEPT,
                        ::cratestack::axum::http::HeaderValue::from_static(
                            "application/cbor, application/json;q=0.5",
                        ),
                    );
                }
                return rpc_dispatch_error(
                    &state,
                    &error_headers,
                    ::cratestack::CratestackError::BadRequest(
                        "Idempotency-Key header is not supported on /rpc/batch; \
                         use the per-frame `idem` field instead".to_owned(),
                    ),
                );
            }

            if ::cratestack::__private::is_cbor_seq_batch(&headers) {
                return rpc_batch_seq_dispatch(state, headers, client_ip_ctx, request).await;
            }

            // The request body, bounded by the router's `DefaultBodyLimit`
            // exactly as the `Bytes` extractor this handler used to take.
            let body = match <::cratestack::axum::body::Bytes as
                ::cratestack::axum::extract::FromRequest<()>>::from_request(request, &()).await
            {
                Ok(body) => body,
                Err(rejection) => {
                    return ::cratestack::axum::response::IntoResponse::into_response(rejection);
                }
            };

            let frames: Vec<::cratestack::rpc::RpcRequest> =
                match ::cratestack::__private::decode_rpc_body(&state.codec, &headers, &body) {
                    Ok(frames) => frames,
                    Err(error) => return rpc_dispatch_error(&state, &headers, error),
                };

            // Reject an oversized batch before dispatching a single frame —
            // see this file's module doc. Message mirrors
            // `cratestack-sqlx`'s `validate_batch_size` wording so all
            // batch surfaces speak the same shape. Cheap and
            // signature-independent, so it still runs (and still rejects,
            // with zero `authenticate()` calls) before the envelope is
            // authenticated below.
            if frames.len() > ::cratestack::BATCH_MAX_ITEMS {
                let len = frames.len();
                return rpc_dispatch_error(
                    &state,
                    &headers,
                    ::cratestack::CratestackError::Validation(format!(
                        "batch size {len} exceeds maximum of {}",
                        ::cratestack::BATCH_MAX_ITEMS,
                    )),
                );
            }

            // Authenticate the real envelope exactly once — the actual
            // `POST /rpc/batch` request the client signed, untouched raw
            // body included — before dispatching a single frame. See this
            // file's module doc for why every frame must share this one
            // verdict rather than each re-deriving its own.
            let batch_request = request_context(
                "POST",
                ::cratestack::rpc::RPC_BATCH_PATH,
                None,
                &headers,
                body.as_ref(),
                &client_ip_ctx.extensions,
            );
            let batch_ctx = match state.auth_provider.authenticate(&batch_request).await {
                // The envelope's signer (cratestack#1006, D2): recorded, never an identity.
                Ok(ctx) => ::cratestack::enrich_context_from_envelope(ctx, &client_ip_ctx.extensions),
                Err(error) => {
                    let error: ::cratestack::CratestackError = error.into();
                    return rpc_dispatch_error(&state, &headers, error);
                }
            };
            let cached_auth = ::cratestack::CachedAuthProvider::new(batch_ctx);

            let mut responses: Vec<::cratestack::rpc::RpcResponseFrame> =
                Vec::with_capacity(frames.len());
            for frame in frames {
                // `auth_provider` is the envelope-level `cached_auth`, NOT
                // `state.auth_provider` — see this file's module doc.
                let frame_state = RpcRouterState {
                    db: state.db.clone(),
                    registry: state.registry.clone(),
                    resolvers: state.resolvers.clone(),
                    codec: state.codec.clone(),
                    auth_provider: cached_auth.clone(),
                };
                responses.push(
                    rpc_batch_frame(frame_state, headers.clone(), client_ip_ctx.clone(), frame)
                        .await,
                );
            }

            ::cratestack::encode_transport_result_with_status_for::<
                _,
                Vec<::cratestack::rpc::RpcResponseFrame>,
            >(
                &state.codec,
                &headers,
                &::cratestack::rpc::RPC_BINDING_CAPABILITIES,
                ::cratestack::axum::http::StatusCode::OK,
                Ok(responses),
            )
        }
    }
}
