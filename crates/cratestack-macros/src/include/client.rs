//! `include_client_schema!` composer — emits the HTTP client surface: model/input/procedure
//! stubs for talking to a server over the wire. No DB at all.

mod input_structs;

use std::collections::BTreeSet;

use proc_macro::TokenStream;
use quote::quote;
use syn::LitStr;

use crate::client::generate_client_module_with;
use crate::model::{
    generate_client_field_module, generate_client_model_struct, generate_find_many_types,
};
use crate::procedure::generate_client_procedure_module;
use crate::shared::decimal_backend::{DecimalBackend, with_decimal_backend};
use crate::shared::schema_lit;
use crate::types::{generate_client_enum_type, generate_client_type_struct};

use super::decimal_arg::resolve_decimal_backend;
use super::parse::{compile_error, parse_schema_literal};
use input_structs::client_input_structs;

pub(super) fn compose_client_schema(
    schema_path: &LitStr,
    decimal: Option<DecimalBackend>,
) -> TokenStream {
    let super::parse::SchemaLiteral {
        relative: schema_relative,
        resolved,
        schema,
        sha: schema_sha_consts,
        files: included_files,
    } = match parse_schema_literal(schema_path) {
        Ok(module) => module,
        Err(error) => return error,
    };
    if let Err(error) =
        super::extension_gate::guard_client_declared_extensions(schema_path, &schema)
    {
        return error;
    }
    let decimal_backend = match resolve_decimal_backend(schema_path, &schema, decimal) {
        Ok(backend) => backend,
        Err(error) => return error,
    };

    // Scoped this widely for the decimal backend — see `include::embedded`.
    with_decimal_backend(decimal_backend, move || {
        let resolved_literal = resolved.display().to_string();
        let schema_files = super::schema_files::schema_files_const(&included_files);

        let model_names = schema.models.iter().map(|model| schema_lit(&model.name));
        let model_name_set = schema
            .models
            .iter()
            .map(|model| model.name.as_str())
            .collect::<BTreeSet<_>>();
        let type_names = schema.types.iter().map(|ty| schema_lit(&ty.name));
        let enum_names = schema
            .enums
            .iter()
            .map(|enum_decl| schema_lit(&enum_decl.name));
        let enum_name_set = crate::shared::enum_name_set(&schema.enums);
        let procedure_names = schema
            .procedures
            .iter()
            .map(|procedure| schema_lit(&procedure.name));
        let type_structs = schema.types.iter().map(generate_client_type_struct);
        let enum_types = schema.enums.iter().map(generate_client_enum_type);
        let model_structs = schema
            .models
            .iter()
            .map(|model| generate_client_model_struct(model, &model_name_set, &enum_name_set));
        // `Create<M>Input`/`Update<M>Input`, each filtered against
        // `@@internal(...)` — see `input_structs`'s module doc
        // (cratestack#743) for why this composer has to filter where
        // `include_server_schema!`'s doesn't.
        let (create_input_structs, update_input_structs) =
            client_input_structs(&schema, &model_name_set, &enum_name_set);
        // `<Model>Where`/`<Model>SortField`/`<Model>OrderByClause`/
        // `<Model>FindManyInput` — the types a `FindMany<Model>` procedure
        // argument needs (issue #371's redesign). No `build_<model>_query_
        // from_find_many` here: that entry point needs a live `Cratestack`
        // DB handle and query builder, neither of which a pure HTTP client
        // has — see `generate_find_many_types`'s doc.
        let find_many_input_structs = schema
            .models
            .iter()
            .map(|model| generate_find_many_types(model, &model_name_set, &enum_name_set));
        // Client field modules: same surface as server field modules minus
        // emissions that hard-reference `*_MODEL` descriptors (which the
        // client composer doesn't emit). See `FieldModuleKind::Client`.
        let field_modules = match schema
            .models
            .iter()
            .map(|model| generate_client_field_module(model, &model_name_set, &schema.models))
            .collect::<Result<Vec<_>, String>>()
        {
            Ok(field_modules) => field_modules,
            Err(error) => {
                return compile_error(schema_path, error);
            }
        };
        let procedure_modules = match schema
            .procedures
            .iter()
            .chain(&schema.subscription_procedures)
            .map(|procedure| {
                generate_client_procedure_module(procedure, &schema.types, &enum_name_set)
            })
            .collect::<Result<Vec<_>, String>>()
        {
            Ok(modules) => modules,
            Err(error) => {
                return compile_error(schema_path, error);
            }
        };
        let generated_client_module = match generate_client_module_with(
            &schema.models,
            &schema.procedures,
            &schema.subscription_procedures,
            schema.transport,
            &BTreeSet::new(),
            schema.cbor_only,
        ) {
            Ok(module) => module,
            Err(error) => return compile_error(schema_path, error),
        };

        let key_tables = super::client_key_tables::emit(&schema);
        let packed_shapes = super::packed_shapes::emit_client(&schema);
        let expanded = quote! {
            pub mod cratestack_schema {
                pub const SCHEMA_PATH: &str = #schema_relative;
                pub const SCHEMA_SOURCE: &str = include_str!(#resolved_literal);
                #schema_files
                /// Hex-encoded SHA-256 of `SCHEMA_SOURCE`'s raw bytes, computed
                /// once at macro-expansion time. Not cryptographic-strength
                /// integrity — it's a drift-detection fingerprint: the generated
                /// `client::Client::new` below stamps it onto every
                /// `CratestackClient` it wraps, so it rides along as the
                /// `x-cratestack-schema-sha` header on every request; the
                /// server-side counterpart `tracing::warn!`s on mismatch, never
                /// rejects. See issue #178.
                #schema_sha_consts
                #key_tables
                #packed_shapes
                pub const MODELS: &[&str] = &[#(#model_names),*];
                pub const TYPES: &[&str] = &[#(#type_names),*];
                pub const ENUMS: &[&str] = &[#(#enum_names),*];
                pub const PROCEDURES: &[&str] = &[#(#procedure_names),*];

                pub const MODEL_COUNT: usize = MODELS.len();
                pub const TYPE_COUNT: usize = TYPES.len();
                pub const ENUM_COUNT: usize = ENUMS.len();
                pub const PROCEDURE_COUNT: usize = PROCEDURES.len();

                pub mod types {
                    use ::cratestack::serde;

                    #(#enum_types)*
                    #(#type_structs)*
                }

                pub use types::*;

                pub mod models {
                    use ::cratestack::serde;

                    #(#model_structs)*
                }

                pub use models::*;

                #(#field_modules)*

                pub mod inputs {
                    use ::cratestack::serde;

                    #(#create_input_structs)*
                    #(#update_input_structs)*
                    #(#find_many_input_structs)*
                }

                pub use inputs::*;

                #generated_client_module

                pub mod procedures {
                    use ::cratestack::serde;

                    #(#procedure_modules)*
                }
            }
        };

        expanded.into()
    })
}
