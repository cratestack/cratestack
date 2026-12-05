//! REST client codegen (`transport rest`). Top-level `client::Client`
//! plus a per-model `<Model>Client` (in [`model`]) and a
//! `ProceduresClient`. All requests flow through
//! `CratestackClient::{get,post,patch,delete}`; codec is generic
//! (defaults to CBOR).

mod model;
mod procedure;

use std::collections::BTreeSet;

use cratestack_core::{Model, Procedure};
use quote::quote;

use super::procedures_trait::{Transport, generate_procedures_trait};
use crate::client::computed_params::{
    generate_model_computed_params_struct, model_computed_params_ident,
};
use crate::shared::{ident, pluralize, to_snake_case};

use model::generate_generated_model_client;
use procedure::generate_generated_procedure_client_method;

pub(super) fn generate_generated_client_module(
    models: &[Model],
    procedures: &[Procedure],
    subscription_methods: &[proc_macro2::TokenStream],
    bearing: &BTreeSet<String>,
) -> Result<proc_macro2::TokenStream, String> {
    let mut model_accessors = Vec::new();
    for model in models {
        if let Some(computed_params_struct) = generate_model_computed_params_struct(model) {
            model_accessors.push(computed_params_struct);
        }
        let computed_params_ident = model_computed_params_ident(model);
        model_accessors.push(generate_generated_model_client(
            model,
            bearing,
            computed_params_ident.as_ref(),
        )?);
    }
    let model_client_accessors = models
        .iter()
        .map(|model| {
            let method_ident = ident(&pluralize(&to_snake_case(&model.name)));
            let client_ident = ident(&format!("{}Client", model.name));
            quote! {
                pub fn #method_ident(&self) -> #client_ident<C> {
                    #client_ident::new(self.runtime.clone())
                }
            }
        })
        .collect::<Vec<_>>();
    let mut procedure_methods = Vec::new();
    let mut procedure_sigs = Vec::new();
    for procedure in procedures {
        let (tokens, sig) = generate_generated_procedure_client_method(procedure, bearing)?;
        procedure_methods.push(tokens);
        procedure_sigs.push(sig);
    }
    let procedures_trait = generate_procedures_trait(
        &procedure_sigs,
        &Transport {
            error: quote! { ::cratestack::client_rust::ClientError },
            extra_args: quote! { , &[] },
        },
    );

    let compact_ctor = super::compact_ctor::compact_constructor();
    Ok(quote! {
        pub mod client {
            #[derive(Clone)]
            pub struct Client<C = ::cratestack::client_rust::CborCodec>
            where
                C: ::cratestack::client_rust::HttpClientCodec,
            {
                runtime: ::cratestack::client_rust::CratestackClient<C>,
            }

            impl<C> Client<C>
            where
                C: ::cratestack::client_rust::HttpClientCodec,
            {
                pub fn new(runtime: ::cratestack::client_rust::CratestackClient<C>) -> Self {
                    // Issue #178: stamp this schema's SHA-256 onto the
                    // client automatically so every request carries
                    // `x-cratestack-schema-sha` — the schema author's own
                    // `CratestackClient::cbor(config)` call site needs no
                    // changes.
                    Self {
                        runtime: runtime
                            .with_schema_sha(super::SCHEMA_SHA256)
                            .with_contracts(super::OP_CONTRACTS),
                    }
                }

                #compact_ctor
                pub fn runtime(&self) -> &::cratestack::client_rust::CratestackClient<C> {
                    &self.runtime
                }

                #(#model_client_accessors)*

                pub fn procedures(&self) -> ProceduresClient<C> {
                    ProceduresClient::new(self.runtime.clone())
                }
            }

            #(#model_accessors)*

            #[derive(Clone)]
            pub struct ProceduresClient<C = ::cratestack::client_rust::CborCodec>
            where
                C: ::cratestack::client_rust::HttpClientCodec,
            {
                runtime: ::cratestack::client_rust::CratestackClient<C>,
            }

            impl<C> ProceduresClient<C>
            where
                C: ::cratestack::client_rust::HttpClientCodec,
            {
                fn new(runtime: ::cratestack::client_rust::CratestackClient<C>) -> Self {
                    Self { runtime }
                }

                #(#procedure_methods)*

                #(#subscription_methods)*
            }

            #procedures_trait
        }
    })
}
