//! The three functions that differ between a schema's SSE-capable subscribe
//! handlers and a `transport rpc cbor_only` schema's (cratestack#1380): how
//! the binding is negotiated, how a refusal is encoded, and how the opened
//! stream is served. Everything else in the handlers is shared.

use quote::quote;

pub(super) struct Flavor {
    pub(super) negotiate: proc_macro2::TokenStream,
    pub(super) error: proc_macro2::TokenStream,
    pub(super) serve: proc_macro2::TokenStream,
}

impl Flavor {
    pub(super) fn of(cbor_only: bool) -> Self {
        if cbor_only {
            Self {
                negotiate: quote! { ::cratestack::__private::negotiate_cbor_only_subscribe_binding },
                error: quote! { ::cratestack::__private::encode_cbor_only_subscribe_error },
                serve: quote! { ::cratestack::__private::serve_cbor_only_subscription },
            }
        } else {
            Self {
                negotiate: quote! { ::cratestack::__private::negotiate_subscribe_binding },
                error: quote! { ::cratestack::__private::encode_subscribe_error },
                serve: quote! { ::cratestack::__private::serve_subscription_admitted },
            }
        }
    }
}

/// The subscribe route and the guard layer of `rpc_router`. A schema marked
/// `transport rpc cbor_only` (cratestack#1380) is guarded by
/// `CborOnlyLayer` and, with no subscription op, mounts no subscribe route.
pub(super) fn router_parts(
    cbor_only: bool,
    no_subscriptions: bool,
) -> (proc_macro2::TokenStream, proc_macro2::TokenStream) {
    if cbor_only && no_subscriptions {
        return (quote! {}, cbor_only_layer());
    }
    let route = quote! {
        .route(
            ::cratestack::rpc::RPC_SUBSCRIBE_PATH,
            axum::routing::get(rpc_subscribe_dispatch).post(rpc_subscribe_post_dispatch),
        )
    };
    if cbor_only {
        (route, cbor_only_layer())
    } else {
        (route, quote! {})
    }
}

fn cbor_only_layer() -> proc_macro2::TokenStream {
    quote! { .layer(::cratestack::cbor_only::CborOnlyLayer::new()) }
}
