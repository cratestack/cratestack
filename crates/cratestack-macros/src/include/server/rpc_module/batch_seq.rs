//! `POST /rpc/batch` with `Content-Type: application/cbor-seq`
//! (cratestack#1000): authenticate the envelope once, then hand the body to
//! `serve_cbor_seq_batch`, which dispatches each frame as it arrives through
//! the same `rpc_batch_frame` the array form uses.

use quote::quote;

pub(super) fn build_seq_fn() -> proc_macro2::TokenStream {
    quote! {
        async fn rpc_batch_seq_dispatch<R, CR, C, Auth>(
            state: RpcRouterState<R, CR, C, Auth>,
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
            // A refusal of the batch itself is an ordinary error body: an
            // `Accept: application/cbor-seq` names no codec one could be
            // written in, so `rpc_dispatch_error` would answer 406.
            let mut error_headers = headers.clone();
            error_headers.insert(
                ::cratestack::axum::http::header::ACCEPT,
                ::cratestack::axum::http::HeaderValue::from_static(
                    "application/cbor, application/json;q=0.5",
                ),
            );
            // The body has not arrived, so the envelope is authenticated
            // against an empty one (as a subscription's `GET` is): a
            // provider whose verdict binds the body hash cannot verify a
            // streamed upload and refuses it here.
            let batch_request = request_context(
                "POST",
                ::cratestack::rpc::RPC_BATCH_PATH,
                None,
                &headers,
                &[],
                &client_ip_ctx.extensions,
            );
            let batch_ctx = match state.auth_provider.authenticate(&batch_request).await {
                Ok(ctx) => ::cratestack::enrich_context_from_envelope(ctx, &client_ip_ctx.extensions),
                Err(error) => {
                    let error: ::cratestack::CratestackError = error.into();
                    return rpc_dispatch_error(&state, &error_headers, error);
                }
            };
            let cached_auth = ::cratestack::CachedAuthProvider::new(batch_ctx);

            let frame_headers = ::cratestack::__private::cbor_frame_headers(&headers);
            let (db, registry, resolvers, codec) = (
                state.db.clone(),
                state.registry.clone(),
                state.resolvers.clone(),
                state.codec.clone(),
            );
            // The router's `DefaultBodyLimit` bounds the whole stream.
            let body = ::cratestack::axum::RequestExt::into_limited_body(request);
            let dispatch = move |frame: ::cratestack::rpc::RpcRequest| {
                let frame_state = RpcRouterState {
                    db: db.clone(),
                    registry: registry.clone(),
                    resolvers: resolvers.clone(),
                    codec: codec.clone(),
                    auth_provider: cached_auth.clone(),
                };
                rpc_batch_frame(frame_state, frame_headers.clone(), client_ip_ctx.clone(), frame)
            };
            match ::cratestack::__private::serve_cbor_seq_batch(&state.codec, body, dispatch) {
                Ok(response) => response,
                Err(error) => rpc_dispatch_error(&state, &error_headers, error),
            }
        }
    }
}
