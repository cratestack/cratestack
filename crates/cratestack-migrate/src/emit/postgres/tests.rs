//! Shared helpers + integration tests for the Postgres emitter, split
//! by topic into sibling submodules to stay under the 200-LoC budget.

mod arrays;
mod bigint;
mod checks;
mod columns;
mod create;
mod default_functions;
mod default_markers;
mod enum_ordinals;
mod enums;
mod extensions;
mod generation;
mod indexes;
mod literal_defaults;
mod not_valid;
mod partial_index;
mod pluralization_rename;
mod postgis;
mod primary_key;
mod relation_actions;
mod relations;
mod renames;
mod small_ints;
mod storage_map;
mod uniques;
mod uuidv7;
mod views;

use cratestack_core::Schema;
use cratestack_parser::parse_schema;

pub(super) fn schema(source: &str) -> Schema {
    parse_schema(source).expect("schema should parse")
}

pub(super) fn with_models(models: &str) -> String {
    format!(
        r#"
datasource db {{
  provider = "postgresql"
  url = env("DATABASE_URL")
}}
{models}
"#
    )
}
