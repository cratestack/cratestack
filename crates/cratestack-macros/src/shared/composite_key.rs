//! `@@id([a, b, ...])` models: the generated `<Model>Key` struct that is
//! their `PK` type parameter.
//!
//! A struct, not a tuple, for two reasons. The key must implement
//! `PgKey`, which a tuple cannot do without overlapping the blanket
//! scalar impl; and named fields make a missing or misspelled key part a
//! compile error instead of a transposed `(Uuid, i64)`.

use cratestack_core::{Field, Model};
use proc_macro2::TokenStream;
use quote::quote;

use super::{ident, rust_type_tokens};

/// The key fields of a composite-`@@id` model, in declaration order.
pub(crate) fn composite_key_fields(model: &Model) -> Option<Vec<&Field>> {
    let names = cratestack_core::composite_id::composite_id_field_names(model)?;
    names
        .iter()
        .map(|name| model.fields.iter().find(|field| &field.name == name))
        .collect()
}

fn key_ident(model: &Model) -> syn::Ident {
    ident(&format!("{}Key", model.name))
}

/// The `PK` type of `model`: its scalar `@id` type, or `<models_path>::<Model>Key`.
/// `models_path` is how the call site reaches the `models` module
/// (`models`, `super::models`, ...).
pub(crate) fn primary_key_type(model: &Model, models_path: &TokenStream) -> TokenStream {
    if composite_key_fields(model).is_some() {
        let key = key_ident(model);
        return quote! { #models_path::#key };
    }
    let primary_key = model
        .fields
        .iter()
        .find(|field| field.is_primary_key())
        .expect("validated model must have primary key");
    rust_type_tokens(&primary_key.ty)
}

/// Which runtime's key-binding trait the key struct implements. Exactly one
/// per composer, so no code crosses between the facades.
#[derive(Clone, Copy)]
pub(crate) enum KeyBackend {
    /// `include_server_schema!(.., db = Postgres)`: `PgKey`.
    Postgres,
    /// `include_embedded_schema!`: `SqliteKey`.
    Sqlite,
}

/// The key struct, its constructors, and its `PgKey` / `SqliteKey` impl.
/// Emitted inside `pub mod models`, next to the model struct.
pub(crate) fn generate_composite_key_type(model: &Model, backend: KeyBackend) -> TokenStream {
    let Some(fields) = composite_key_fields(model) else {
        return quote! {};
    };
    let key = key_ident(model);
    let doc = format!(
        "The `@@id` key of `{}`: pass it to `find_unique`, `update`, `delete`.",
        model.name
    );
    let names: Vec<_> = fields.iter().map(|f| ident(&f.name)).collect();
    let types: Vec<_> = fields.iter().map(|f| rust_type_tokens(&f.ty)).collect();
    let key_impl = match backend {
        KeyBackend::Postgres => pg_key_impl(&key, &names),
        KeyBackend::Sqlite => sqlite_key_impl(&key, &names),
    };
    quote! {
        #[doc = #doc]
        #[derive(Debug, Clone, PartialEq)]
        pub struct #key {
            #(pub #names: #types,)*
        }

        impl #key {
            pub fn new(#(#names: #types),*) -> Self {
                Self { #(#names),* }
            }
        }

        impl ::std::convert::From<(#(#types,)*)> for #key {
            fn from(( #(#names,)* ): (#(#types,)*)) -> Self {
                Self { #(#names),* }
            }
        }

        #key_impl
    }
}

fn pg_key_impl(key: &syn::Ident, names: &[syn::Ident]) -> TokenStream {
    let binds = names.iter().enumerate().map(|(index, name)| {
        let separator = if index == 0 {
            quote! {}
        } else {
            quote! { query.push(" AND "); }
        };
        quote! {
            #separator
            query.push(columns[#index]).push(" = ");
            query.push_bind(self.#name);
        }
    });
    let arity = names.len();
    quote! {
        impl ::cratestack::PgKey for #key {
            fn push_match(
                self,
                query: &mut ::cratestack::sqlx::QueryBuilder<::cratestack::sqlx::Postgres>,
                columns: &[&str],
            ) {
                debug_assert_eq!(columns.len(), #arity);
                #(#binds)*
            }
        }
    }
}

fn sqlite_key_impl(key: &syn::Ident, names: &[syn::Ident]) -> TokenStream {
    quote! {
        impl ::cratestack::SqliteKey for #key {
            fn into_key_values(self) -> ::std::vec::Vec<::cratestack::SqlValue> {
                ::std::vec![#(::cratestack::IntoSqlValue::into_sql_value(self.#names)),*]
            }
        }
    }
}

/// What `ModelDescriptor` emission needs of the key: its `PK` type, the
/// `primary_key` column (the first one, for a composite key), and the
/// `.with_composite_key(..)` call, if any.
pub(crate) fn descriptor_key_parts(model: &Model) -> (TokenStream, String, Option<TokenStream>) {
    let pk_type = primary_key_type(model, &quote! { self });
    match composite_key_fields(model) {
        Some(fields) => {
            let columns: Vec<_> = fields.iter().map(|f| f.sql_column_name()).collect();
            let call = quote! { .with_composite_key(&[#(#columns),*]) };
            (pk_type, columns[0].clone(), Some(call))
        }
        None => {
            let column = model
                .fields
                .iter()
                .find(|field| field.is_primary_key())
                .expect("validated model must have primary key")
                .sql_column_name();
            (pk_type, column, None)
        }
    }
}
