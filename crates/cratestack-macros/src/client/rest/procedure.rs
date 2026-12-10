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

    // `Some(item)` for a list-returning procedure: it also gets a
    // `<name>_streamed` sibling (cratestack#999).
    let mut list_item = None;
    let (output_type, call) = match procedure_output_composition(&procedure.return_type, bearing) {
        Some(ProcedureOutputComposition::List { owner }) => {
            let owner_ident = ident(&owner);
            let item_type = quote! { super::wire::#owner_ident };
            list_item = Some(item_type.clone());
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
                    // A bare `Bytes[]` gets no `_streamed` sibling: its items
                    // need the lenient wire type above.
                    None => {
                        let item_type = procedure_client_output_item_tokens(&procedure.return_type);
                        list_item = Some(item_type.clone());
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
    let streamed = list_item.map(|item_type| {
        let streamed_ident = ident(&format!("{}_streamed", to_snake_case(&procedure.name)));
        quote! {
            #[doc = concat!(
                "Streaming sibling of [`Self::", stringify!(#method_ident), "`]: a bounded ",
                "`mpsc::Receiver` yielding each item as it arrives. Over `application/cbor-seq` ",
                "(a `@stream` procedure) the first item arrives before the server finishes; ",
                "a server that answers with a buffered body is read in full and replayed ",
                "item by item. A failure mid-stream is a terminal `Err` item."
            )]
            pub async fn #streamed_ident(
                &self,
                args: &super::procedures::#module_ident::Args,
                headers: &[::cratestack::client_rust::HeaderPair<'_>],
            ) -> Result<
                ::cratestack::client_rust::ClientStream<#item_type>,
                ::cratestack::client_rust::ClientError,
            > {
                #runtime.post_list_streamed::<_, #item_type>(#route_path, args, headers).await
            }
        }
    });
    let tokens = quote! {
        pub async fn #method_ident(
            &self,
            args: &super::procedures::#module_ident::Args,
            headers: &[::cratestack::client_rust::HeaderPair<'_>],
        ) -> Result<#output_type, ::cratestack::client_rust::ClientError> {
            #call
        }

        #streamed
    };
    Ok((tokens, sig))
}
