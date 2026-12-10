//! REST `ProceduresClient` method emission, split out of `client/rest.rs`
//! per the repo's 200-LoC file convention (the same split `client::rpc`
//! makes with its `procedure` submodule).

use std::collections::BTreeSet;

use cratestack_core::Procedure;
use quote::quote;

use crate::client::procedures_trait::ProcedureSig;
use crate::computed::{ProcedureOutputComposition, procedure_output_composition};
use crate::procedure::{procedure_client_bytes_wire_tokens, procedure_client_output_item_tokens};
use crate::shared::{ident, to_snake_case};

/// `bearing`-driven output type: a procedure whose return type reaches a
/// computed-bearing owner (`procedure_output_composition`, `None` for
/// every procedure today except the ones this feature added coverage
/// for) decodes into the sibling `super::wire::<Owner>` struct instead of
/// `super::procedures::<name>::Output` — that `Output` alias is the
/// procedure's own server-side return type (`generate_procedure_module`),
/// which composition resolves computed fields *into* before encoding but
/// whose Rust type never carried them (`docs/design/computed-fields.md`'s
/// "Exclusions" section). Every other procedure keeps the exact tokens
/// this function emitted before `@computed` existed.
pub(super) fn generate_generated_procedure_client_method(
    procedure: &Procedure,
    bearing: &BTreeSet<String>,
) -> Result<(proc_macro2::TokenStream, ProcedureSig), String> {
    let method_ident = ident(&to_snake_case(&procedure.name));
    let module_ident = ident(&to_snake_case(&procedure.name));
    // Versioned (`@api_version`) procedures are mounted under their version
    // prefix; same derivation the server's router uses.
    let route_path = cratestack_core::procedure_route::procedure_rest_route_path(procedure);
    // A procedure route has no path parameters, so its template is its path.
    let runtime = quote! {
        self.runtime.at(::cratestack::client_rust::RouteRef::new(#route_path, &[]))
    };

    let (output_type, call) = match procedure_output_composition(&procedure.return_type, bearing) {
        Some(ProcedureOutputComposition::List { owner }) => {
            let owner_ident = ident(&owner);
            let item_type = quote! { super::wire::#owner_ident };
            (
                quote! { Vec<#item_type> },
                quote! { #runtime.post_list::<_, #item_type>(#route_path, args, headers).await },
            )
        }
        Some(ProcedureOutputComposition::Unary { owner, optional }) => {
            let owner_ident = ident(&owner);
            let base = quote! { super::wire::#owner_ident };
            let output_type = if optional {
                quote! { Option<#base> }
            } else {
                base
            };
            (
                output_type,
                quote! { #runtime.post(#route_path, args, headers).await },
            )
        }
        Some(ProcedureOutputComposition::Page { owner }) => {
            let owner_ident = ident(&owner);
            (
                quote! { ::cratestack::Page<super::wire::#owner_ident> },
                quote! { #runtime.post(#route_path, args, headers).await },
            )
        }
        None => {
            let bytes_wire = procedure_client_bytes_wire_tokens(&procedure.return_type);
            let call = if matches!(
                procedure.return_type.arity,
                cratestack_core::TypeArity::List
            ) {
                match bytes_wire {
                    // A bare `Bytes[]`: each item reads through the lenient
                    // wire type, so a byte string and an integer array both
                    // decode (cratestack#1427).
                    Some(wire) => quote! {
                        #runtime
                            .post_list::<_, #wire>(#route_path, args, headers)
                            .await
                            .map(|items| items.into_iter().map(Into::into).collect())
                    },
                    None => {
                        let item_type = procedure_client_output_item_tokens(&procedure.return_type);
                        quote! { #runtime.post_list::<_, #item_type>(#route_path, args, headers).await }
                    }
                }
            } else if let Some(wire) = bytes_wire {
                quote! { #runtime.post::<_, #wire>(#route_path, args, headers).await.map(Into::into) }
            } else {
                quote! { #runtime.post(#route_path, args, headers).await }
            };
            (quote! { super::procedures::#module_ident::Output }, call)
        }
    };

    let sig = ProcedureSig {
        method: method_ident.clone(),
        module: module_ident.clone(),
        ok: output_type.clone(),
        stream_item: None,
    };
    let tokens = quote! {
        pub async fn #method_ident(
            &self,
            args: &super::procedures::#module_ident::Args,
            headers: &[::cratestack::client_rust::HeaderPair<'_>],
        ) -> Result<#output_type, ::cratestack::client_rust::ClientError> {
            #call
        }
    };
    Ok((tokens, sig))
}
