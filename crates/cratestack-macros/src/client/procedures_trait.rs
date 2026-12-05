//! The `client::Procedures` trait and its `FakeProcedures` test double,
//! emitted for both transports (ADR 0025 §2). A consumer codes against the
//! trait (`Arc<dyn client::Procedures>`) and swaps the fake in for tests; the
//! real `ProceduresClient` implements the trait by calling its own inherent
//! methods, which stay as they were (`.queue(&mut batch)` keeps working).
//!
//! Only plain calls are on the trait. REST methods take per-call `headers`;
//! the trait passes none, and a caller that needs them uses the inherent
//! method. RPC has no per-call parameters. Subscriptions are not on the
//! trait. The trait is `Send + Sync` natively and neither on `wasm32`, the
//! same split as `RequestAuthorizer`.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::Ident;

/// One procedure as the trait sees it.
pub(super) struct ProcedureSig {
    pub method: Ident,
    pub module: Ident,
    /// `T` of the method's `Result<T, _>`: what the inherent method yields.
    pub ok: TokenStream,
    /// `Some(item)` when `ok` is `RpcStream<item>`; the fake then takes a
    /// `Vec<item>` and replays it through the stream.
    pub stream_item: Option<TokenStream>,
}

/// Which transport's inherent methods the real impl delegates to.
pub(super) struct Transport {
    /// The error type of every method.
    pub error: TokenStream,
    /// Extra arguments the inherent method takes after `args`.
    pub extra_args: TokenStream,
}

pub(super) fn generate_procedures_trait(
    sigs: &[ProcedureSig],
    transport: &Transport,
) -> TokenStream {
    let error = &transport.error;
    let extra = &transport.extra_args;
    let trait_methods = sigs.iter().map(|sig| {
        let (method, module, ok) = (&sig.method, &sig.module, &sig.ok);
        quote! {
            async fn #method(&self, args: &super::procedures::#module::Args)
                -> Result<#ok, #error>;
        }
    });
    let real_methods = sigs.iter().map(|sig| {
        let (method, module, ok) = (&sig.method, &sig.module, &sig.ok);
        quote! {
            async fn #method(&self, args: &super::procedures::#module::Args)
                -> Result<#ok, #error>
            {
                ProceduresClient::#method(self, args #extra).await
            }
        }
    });
    let fields = sigs.iter().map(|sig| {
        let (method, module) = (&sig.method, &sig.module);
        let handled = handler_ok(sig);
        quote! {
            #method: Option<::std::sync::Arc<
                dyn Fn(&super::procedures::#module::Args) -> Result<#handled, #error>
                    + Send + Sync
            >>,
        }
    });
    let setters = sigs.iter().map(|sig| {
        let (method, module) = (&sig.method, &sig.module);
        let setter = format_ident!("on_{}", method);
        let handled = handler_ok(sig);
        quote! {
            /// Answer calls to this procedure with `handler`.
            pub fn #setter(
                mut self,
                handler: impl Fn(&super::procedures::#module::Args) -> Result<#handled, #error>
                    + Send + Sync + 'static,
            ) -> Self {
                self.#method = Some(::std::sync::Arc::new(handler));
                self
            }
        }
    });
    let fake_methods = sigs.iter().map(|sig| {
        let (method, module, ok) = (&sig.method, &sig.module, &sig.ok);
        let name = method.to_string();
        let found = if sig.stream_item.is_some() {
            quote! { Ok(::cratestack::client_rust::replay_stream(handler(args)?)) }
        } else {
            quote! { handler(args) }
        };
        quote! {
            async fn #method(&self, args: &super::procedures::#module::Args)
                -> Result<#ok, #error>
            {
                match &self.#method {
                    Some(handler) => #found,
                    None => Err(#error::unimplemented(#name)),
                }
            }
        }
    });
    let attr = quote! { ::cratestack::client_rust::async_trait::async_trait };
    let impl_attrs = quote! {
        #[cfg_attr(not(target_arch = "wasm32"), #attr)]
        #[cfg_attr(target_arch = "wasm32", #attr(?Send))]
    };
    let trait_methods: Vec<_> = trait_methods.collect();
    quote! {
        /// Every procedure of the schema as one trait: code against
        /// `Arc<dyn Procedures>` and use [`FakeProcedures`] in tests.
        #[cfg(not(target_arch = "wasm32"))]
        #[#attr]
        pub trait Procedures: Send + Sync { #(#trait_methods)* }

        /// Every procedure of the schema as one trait (the `wasm32` half:
        /// no `Send` or `Sync`, since a browser `fetch` future is neither).
        #[cfg(target_arch = "wasm32")]
        #[#attr(?Send)]
        pub trait Procedures { #(#trait_methods)* }

        #impl_attrs
        impl<C> Procedures for ProceduresClient<C>
        where
            C: ::cratestack::client_rust::HttpClientCodec + Clone + Send + Sync + 'static,
        {
            #(#real_methods)*
        }

        /// A [`Procedures`] for tests: one optional handler per procedure.
        /// A procedure without a handler returns the `unimplemented` error.
        #[derive(Default, Clone)]
        #[allow(clippy::type_complexity)]
        pub struct FakeProcedures { #(#fields)* }

        impl FakeProcedures {
            pub fn new() -> Self {
                Self::default()
            }

            #(#setters)*
        }

        #impl_attrs
        impl Procedures for FakeProcedures { #(#fake_methods)* }
    }
}

/// The `Ok` type a fake handler returns: the items of a stream, else the output.
fn handler_ok(sig: &ProcedureSig) -> TokenStream {
    match &sig.stream_item {
        Some(item) => quote! { Vec<#item> },
        None => sig.ok.clone(),
    }
}

#[cfg(test)]
mod tests;
