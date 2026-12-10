//! CRUD input structs (`Create{Model}Input`, `Update{Model}Input`)
//! plus the upsert impl for client-supplied PKs. Server variants get
//! `sql_values()`/`validate()` impls; client variants are bare structs.

use std::collections::BTreeSet;

use cratestack_core::{Field, Model};
use quote::quote;

use crate::builder::{generate_builder, model_builder_fields};
use crate::shared::{
    create_sql_value, generated_doc_attr, ident, is_generated_on_create, is_primary_key,
    is_readonly_field, is_server_only_field, is_version_field, scalar_model_fields,
    sql_value_tokens, update_sql_value,
};
use crate::validators::generate_input_validate_body;

use super::create_fields::{CreateField, embedded_create_fields};
use super::struct_only::struct_field_definition;

/// Which composer a create input is generated for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InputRole {
    Server,
    /// `include_embedded_schema!` (cratestack#1234): nothing fills an
    /// `auth()` default, so the field is required; a `dbgenerated()` or
    /// registered-function default is the database's, so the field is an
    /// `Option` the runtime binds when it is set.
    Embedded,
}

fn create_input_fields<'a>(model: &'a Model, model_names: &BTreeSet<&str>) -> Vec<&'a Field> {
    scalar_model_fields(model, model_names)
        .into_iter()
        .filter(|f| !is_generated_on_create(f) && !is_readonly_field(f))
        .filter(|f| !is_server_only_field(f) && !is_version_field(f))
        .collect()
}

fn update_input_fields<'a>(model: &'a Model, model_names: &BTreeSet<&str>) -> Vec<&'a Field> {
    scalar_model_fields(model, model_names)
        .into_iter()
        .filter(|f| !is_primary_key(f) && !is_readonly_field(f))
        .filter(|f| !is_server_only_field(f) && !is_version_field(f))
        .collect()
}

fn validate_impl_tokens(fields: &[&Field], partial: bool) -> proc_macro2::TokenStream {
    let Some(body) = generate_input_validate_body(fields, partial) else {
        return quote! {};
    };
    quote! {
        fn validate(&self) -> ::std::result::Result<(), ::cratestack::CratestackError> {
            #body
        }
    }
}

pub(crate) fn generate_create_input_struct(
    model: &Model,
    model_names: &BTreeSet<&str>,
    enum_names: &BTreeSet<&str>,
    role: InputRole,
) -> proc_macro2::TokenStream {
    let input_ident = ident(&format!("Create{}Input", model.name));
    let docs = generated_doc_attr(format!("Generated create input for `{}`.", model.name));
    let create_fields = match role {
        InputRole::Server => create_input_fields(model, model_names)
            .into_iter()
            .map(CreateField::bound)
            .collect(),
        InputRole::Embedded => embedded_create_fields(model, model_names),
    };
    let fields: Vec<&Field> = create_fields.iter().map(|field| &field.field).collect();
    let definitions = fields
        .iter()
        .map(|field| struct_field_definition(field, false, enum_names));
    let sql_values = create_fields
        .iter()
        .filter(|field| !field.deferred)
        .map(|field| create_sql_value(&field.field, enum_names));
    let deferred_values: Vec<_> = create_fields
        .iter()
        .filter(|field| field.deferred)
        .map(|field| update_sql_value(&field.required(), enum_names))
        .collect();
    // A database-filled field is bound only when set.
    let sql_values_body = if deferred_values.is_empty() {
        quote! { vec![#(#sql_values),*] }
    } else {
        quote! {
            let mut values = vec![#(#sql_values),*];
            #(#deferred_values)*
            values
        }
    };
    let model_ident = ident(&model.name);
    let validate_impl = validate_impl_tokens(&fields, false);
    let builder = generate_builder(
        &input_ident,
        &model_builder_fields(fields.iter().copied(), false, enum_names),
    );

    quote! {
        #docs
        #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
        pub struct #input_ident {
            #(#definitions)*
        }

        #builder

        impl ::cratestack::CreateModelInput<super::models::#model_ident> for #input_ident {
            fn sql_values(&self) -> Vec<::cratestack::SqlColumnValue> {
                #sql_values_body
            }
            #validate_impl
        }
    }
}

pub(crate) fn generate_client_create_input_struct(
    model: &Model,
    model_names: &BTreeSet<&str>,
    enum_names: &BTreeSet<&str>,
) -> proc_macro2::TokenStream {
    let input_ident = ident(&format!("Create{}Input", model.name));
    let docs = generated_doc_attr(format!("Generated create input for `{}`.", model.name));
    let fields = create_input_fields(model, model_names);
    let definitions = fields
        .iter()
        .map(|field| struct_field_definition(field, false, enum_names));
    let builder = generate_builder(
        &input_ident,
        &model_builder_fields(fields.iter().copied(), false, enum_names),
    );

    quote! {
        #docs
        #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
        pub struct #input_ident {
            #(#definitions)*
        }

        #builder
    }
}

pub(crate) fn generate_update_input_struct(
    model: &Model,
    model_names: &BTreeSet<&str>,
    enum_names: &BTreeSet<&str>,
) -> proc_macro2::TokenStream {
    let input_ident = ident(&format!("Update{}Input", model.name));
    let docs = generated_doc_attr(format!("Generated update input for `{}`.", model.name));
    let fields = update_input_fields(model, model_names);
    let definitions = fields
        .iter()
        .map(|field| struct_field_definition(field, true, enum_names));
    let sql_values = fields
        .iter()
        .map(|field| update_sql_value(field, enum_names));
    let model_ident = ident(&model.name);
    let validate_impl = validate_impl_tokens(&fields, true);
    let builder = generate_builder(
        &input_ident,
        &model_builder_fields(fields.iter().copied(), true, enum_names),
    );

    quote! {
        #docs
        #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
        pub struct #input_ident {
            #(#definitions)*
        }

        #builder

        impl ::cratestack::UpdateModelInput<super::models::#model_ident> for #input_ident {
            fn sql_values(&self) -> Vec<::cratestack::SqlColumnValue> {
                let mut values = Vec::new();
                #(#sql_values)*
                values
            }
            #validate_impl
        }
    }
}

/// Emit `impl UpsertModelInput<M> for Create{Model}Input` for models
/// whose primary key is client-supplied. Server-generated PKs get no
/// upsert impl — calling `.upsert(...)` is a compile error.
pub(crate) fn generate_upsert_input_struct(
    model: &Model,
    _model_names: &BTreeSet<&str>,
    enum_names: &BTreeSet<&str>,
) -> proc_macro2::TokenStream {
    // Server-generated PK → no upsert impl; v1 doesn't support
    // unique-key conflict targets yet.
    // `@@id([a, b])`: the key parts are ordinary create-input fields; the
    // upsert looks each up by column, so `primary_key_value` only has to
    // return something typed (the first part).
    let composite = crate::shared::composite_key::composite_key_fields(model);
    let Some(primary_key) = composite
        .as_ref()
        .and_then(|fields| fields.first().copied())
        .or_else(|| model.fields.iter().find(|f| is_primary_key(f)))
    else {
        return quote! {};
    };
    if is_generated_on_create(primary_key) {
        return quote! {};
    }

    let input_ident = ident(&format!("Create{}Input", model.name));
    let model_ident = ident(&model.name);
    let pk_field_ident = ident(&primary_key.name);
    let pk_value = sql_value_tokens(
        quote! { self.#pk_field_ident.clone() },
        &primary_key.ty,
        enum_names,
    );

    // sql_values()/validate() defer to CreateModelInput on the same
    // struct (keeps validators in one place); fully qualified to
    // disambiguate when both traits are in scope.
    quote! {
        impl ::cratestack::UpsertModelInput<super::models::#model_ident> for #input_ident {
            fn sql_values(&self) -> Vec<::cratestack::SqlColumnValue> {
                <Self as ::cratestack::CreateModelInput<super::models::#model_ident>>::sql_values(self)
            }

            fn primary_key_value(&self) -> ::cratestack::SqlValue {
                #pk_value
            }

            fn validate(&self) -> ::std::result::Result<(), ::cratestack::CratestackError> {
                <Self as ::cratestack::CreateModelInput<super::models::#model_ident>>::validate(self)
            }
        }
    }
}

pub(crate) fn generate_client_update_input_struct(
    model: &Model,
    model_names: &BTreeSet<&str>,
    enum_names: &BTreeSet<&str>,
) -> proc_macro2::TokenStream {
    let input_ident = ident(&format!("Update{}Input", model.name));
    let docs = generated_doc_attr(format!("Generated update input for `{}`.", model.name));
    let fields = update_input_fields(model, model_names);
    let definitions = fields
        .iter()
        .map(|field| struct_field_definition(field, true, enum_names));
    let builder = generate_builder(
        &input_ident,
        &model_builder_fields(fields.iter().copied(), true, enum_names),
    );

    quote! {
        #docs
        #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
        pub struct #input_ident {
            #(#definitions)*
        }

        #builder
    }
}
