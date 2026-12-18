//! The plain indexes a model's `@unique`, `@@unique` and `@@index` imply:
//! name, table, columns, uniqueness and partial predicate.
//!
//! This is the one place the index naming convention and the projected-column
//! rules live for a consumer that must not depend on `cratestack-migrate`
//! (the macros emit the embedded `store` module's `CREATE INDEX` statements
//! from it; ADR 0014 forbids a tool dependency there). `cratestack-migrate`
//! keeps its richer IR (`using`, `opclass`, diffing); a parity test there
//! asserts both agree on every index this returns.

use std::collections::HashSet;

use super::composite_key::parse_composite_id_attribute;
use super::composite_unique::parse_composite_unique_attribute;
use super::computed_attribute::is_computed_field;
use super::index_attribute::parse_index_attribute;
use super::model::{Field, Model};
use crate::route_naming::to_snake_case;

/// One index a model implies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlIndex {
    pub name: String,
    pub table: String,
    pub columns: Vec<String>,
    pub unique: bool,
    /// A partial index's `where:` predicate, verbatim.
    pub where_predicate: Option<String>,
}

fn has_attribute(field: &Field, bare: &str) -> bool {
    let call = format!("{bare}(");
    field
        .attributes
        .iter()
        .any(|attribute| attribute.raw == bare || attribute.raw.starts_with(&call))
}

fn column_of(model: &Model, field: &str) -> String {
    model
        .sql_column_of(field)
        .unwrap_or_else(|| to_snake_case(field))
}

/// Every index of `model`, in declaration order: field-level `@unique`, then
/// `@@unique`, then `@@index`. A malformed attribute, or one naming a field
/// that is not stored, is skipped (`cratestack check` is the gate for those).
pub fn model_sql_indexes(model: &Model) -> Vec<SqlIndex> {
    let table = model.sql_table_name();
    let composite_id: HashSet<String> = model
        .attributes
        .iter()
        .find(|attribute| attribute.raw.starts_with("@@id("))
        .and_then(|attribute| parse_composite_id_attribute(&attribute.raw).ok())
        .map(|fields| fields.into_iter().collect())
        .unwrap_or_default();

    let mut projected: HashSet<String> = HashSet::new();
    let mut indexes = Vec::new();
    for field in &model.fields {
        if has_attribute(field, "@relation") || is_computed_field(field) {
            continue;
        }
        let column = field.sql_column_name();
        let primary_key = field.is_primary_key() || composite_id.contains(field.name.as_str());
        if has_attribute(field, "@unique") && !primary_key {
            indexes.push(SqlIndex {
                name: format!("{table}_{column}_key"),
                table: table.clone(),
                columns: vec![column.clone()],
                unique: true,
                where_predicate: None,
            });
        }
        projected.insert(column);
    }

    // Every `@@unique` before every `@@index`, as the migration projection lists them.
    for prefix in ["@@unique(", "@@index("] {
        for attribute in &model.attributes {
            if !attribute.raw.starts_with(prefix) {
                continue;
            }
            let (fields, unique, using, where_predicate) = if attribute.raw.starts_with("@@unique(")
            {
                match parse_composite_unique_attribute(&attribute.raw) {
                    Ok(p) => (p.fields, true, None, p.where_predicate),
                    Err(_) => continue,
                }
            } else if attribute.raw.starts_with("@@index(") {
                match parse_index_attribute(&attribute.raw) {
                    Ok(p) => (p.fields, false, p.using, p.where_predicate),
                    Err(_) => continue,
                }
            } else {
                continue;
            };
            let columns: Vec<String> = fields.iter().map(|f| column_of(model, f)).collect();
            if !columns.iter().all(|c| projected.contains(c)) {
                continue;
            }
            let joined = columns.join("_");
            let name = match (unique, using) {
                (true, _) => format!("{table}_{joined}_key"),
                (false, Some(using)) => format!("{table}_{joined}_{using}_idx"),
                (false, None) => format!("{table}_{joined}_idx"),
            };
            indexes.push(SqlIndex {
                name,
                table: table.clone(),
                columns,
                unique,
                where_predicate,
            });
        }
    }
    indexes
}
