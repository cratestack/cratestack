//! The per-frame step of `POST /rpc/batch`, shared by the array form and
//! the cbor-seq form (cratestack#1000) so a frame behaves identically in
//! both: encode its `input`, re-enter `rpc_dispatch_inner` (the path a
//! unary call takes), and fold the response into one `RpcResponseFrame`.

use quote::quote;

pub(super) fn build_frame_fn() -> proc_macro2::TokenStream {
    quote! {
        async fn rpc_batch_frame<R, CR, C, Auth>(
            state: RpcRouterState<R, CR, C, Auth>,
            headers: ::cratestack::axum::http::HeaderMap,
            client_ip_ctx: ClientIpContext,
            frame: ::cratestack::rpc::RpcRequest,
        ) -> ::cratestack::rpc::RpcResponseFrame
        where
            R: super::procedures::ProcedureRegistry,
            CR: super::computed::ComputedFieldResolver,
            C: HttpTransport,
            Auth: ::cratestack::AuthProvider,
        {
            // Re-encode the frame's opaque `input` (an `RpcFrameValue`,
            // which keeps CBOR byte strings) back to codec bytes so we
            // can route it through the same dispatcher as unary.
            let input_bytes = match ::cratestack::__private::encode_rpc_value(
                &state.codec, &headers, &frame.input,
            ).await {
                Ok(bytes) => bytes,
                Err(error) => {
                    return ::cratestack::rpc::RpcResponseFrame::err(frame.id, &error);
                }
            };
            let codec = state.codec.clone();
            let response = rpc_dispatch_inner(
                state,
                headers.clone(),
                &frame.op,
                ::cratestack::axum::body::Bytes::from(input_bytes),
                client_ip_ctx,
            ).await;
            ::cratestack::rpc::response_to_frame(frame.id, response, &codec, &headers).await
        }
    }
}
