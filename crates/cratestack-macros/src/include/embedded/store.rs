//! The `store` module `include_embedded_schema!` emits (cratestack#1382):
//! `bootstrap`, `open` and their `_or_reset` forms, so an application never
//! runs the generated DDL itself. The runtime half, the transaction and the
//! digest check, is `cratestack_rusqlite::bootstrap`; this only supplies the
//! statements and the digest.
//!
//! Indexes come from `cratestack_migrate::project`, the same projection
//! `cratestack migrate` uses, so a field `@unique`, `@@unique` and `@@index`
//! (partial `where:` included) get the names a migration would give them.
//! `using:` and `opclass:` are Postgres-only and dropped, as the SQLite
//! migration emitter drops them.

use crate::shared::to_snake_case;
use cratestack_core::Schema;
use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use crate::shared::schema_lit;

pub(super) fn generate_store_module(schema: &Schema) -> TokenStream {
    let tables = schema.models.iter().map(|model| {
        let descriptor = format_ident!("{}_MODEL", to_snake_case(&model.name).to_uppercase());
        quote! { ::cratestack::rusqlite_backend::ddl::create_table_sql(&super::models::#descriptor) }
    });
    let indexes = index_statements(schema).into_iter().map(|sql| {
        let sql = schema_lit(&sql);
        quote! { #sql.to_owned() }
    });
    quote! {
        /// Creates, checks and opens the store without application SQL.
        pub mod store {
            use ::cratestack::rusqlite_backend::bootstrap as runtime;

            pub use runtime::{BootstrapError, BootstrapOutcome, BootstrapPlan};

            /// This schema's tables and indexes, and the digest a store must carry.
            pub fn plan() -> BootstrapPlan {
                BootstrapPlan {
                    schema_sha256: super::SCHEMA_SHA256,
                    statements: vec![#(#tables,)* #(#indexes,)*],
                }
            }

            /// Create the schema, or confirm the store holds it; a different
            /// digest is `BootstrapError::SchemaMismatch`. One transaction.
            pub fn bootstrap(
                conn: &mut ::cratestack::rusqlite::Connection,
            ) -> Result<BootstrapOutcome, BootstrapError> {
                runtime::bootstrap(conn, &plan())
            }

            /// [`bootstrap`], but a different digest wipes the database and re-creates it.
            pub fn bootstrap_or_reset(
                conn: &mut ::cratestack::rusqlite::Connection,
            ) -> Result<BootstrapOutcome, BootstrapError> {
                runtime::bootstrap_or_reset(conn, &plan())
            }

            /// Open the store at `path` and [`bootstrap`] it.
            pub fn open(
                path: impl AsRef<::std::path::Path>,
            ) -> Result<::cratestack::RusqliteRuntime, BootstrapError> {
                runtime::open(path, &plan())
            }

            /// Open the store at `path` and [`bootstrap_or_reset`] it.
            pub fn open_or_reset(
                path: impl AsRef<::std::path::Path>,
            ) -> Result<::cratestack::RusqliteRuntime, BootstrapError> {
                runtime::open_or_reset(path, &plan())
            }
        }
    }
}

/// One `CREATE [UNIQUE] INDEX IF NOT EXISTS` per projected index, in model
/// then declaration order.
fn index_statements(schema: &Schema) -> Vec<String> {
    let projection = cratestack_migrate::project(schema);
    let mut statements = Vec::new();
    for model in &schema.models {
        let Some(table) = projection.tables.get(&model.sql_table_name()) else {
            continue;
        };
        for index in &table.indexes {
            let unique = if index.unique { "UNIQUE " } else { "" };
            let filter = index
                .where_predicate
                .as_deref()
                .map(|predicate| format!(" WHERE {predicate}"))
                .unwrap_or_default();
            statements.push(format!(
                "CREATE {unique}INDEX IF NOT EXISTS {} ON {} ({}){filter}",
                index.name,
                index.table,
                index.columns.join(", "),
            ));
        }
    }
    statements
}
