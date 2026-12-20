//! What the answers of a schema hold: where a list of structs stands inside a
//! value, which to-many relation a model's `get` can include, and why an
//! answer holds a list (`super`, the packed answer).

use std::collections::BTreeSet;

use cratestack_core::{Model, Schema, TypeArity, TypeRef, is_relation_attribute};

fn has(attributes: &[cratestack_core::Attribute], raw: &str) -> bool {
    attributes.iter().any(|a| a.raw == raw)
}

pub(super) struct Walk<'a> {
    pub(super) schema: &'a Schema,
}

impl Walk<'_> {
    fn is_struct(&self, name: &str) -> bool {
        self.schema.types.iter().any(|t| t.name == name)
            || self.schema.models.iter().any(|m| m.name == name)
    }

    /// Where a list of structs stands inside the value `name`, as a dotted path.
    pub(super) fn struct_list(
        &self,
        name: &str,
        path: &str,
        seen: &mut BTreeSet<String>,
    ) -> Option<String> {
        if !seen.insert(name.to_owned()) {
            return None;
        }
        let fields = self
            .schema
            .types
            .iter()
            .find(|t| t.name == name)
            .map(|t| &t.fields)
            .or_else(|| {
                self.schema
                    .models
                    .iter()
                    .find(|m| m.name == name)
                    .map(|m| &m.fields)
            })?;
        let found = fields.iter().find_map(|f| {
            // A model value holds its stored columns: a relation is another row.
            if f.attributes.iter().any(is_relation_attribute) || has(&f.attributes, "@server_only")
            {
                return None;
            }
            let here = if path.is_empty() {
                f.name.clone()
            } else {
                format!("{path}.{}", f.name)
            };
            if !self.is_struct(&f.ty.name) {
                return None;
            }
            if f.ty.arity == TypeArity::List {
                return Some(here);
            }
            self.struct_list(&f.ty.name, &here, seen)
        });
        seen.remove(name);
        found
    }

    /// Where a to-many relation can be included in a model's `get` or `subscribe`.
    pub(super) fn relation_list(
        &self,
        model: &Model,
        path: &str,
        seen: &mut BTreeSet<String>,
    ) -> Option<String> {
        if !seen.insert(model.name.clone()) {
            return None;
        }
        let found = model.fields.iter().find_map(|f| {
            if !f.attributes.iter().any(is_relation_attribute) {
                return None;
            }
            let here = if path.is_empty() {
                f.name.clone()
            } else {
                format!("{path}.{}", f.name)
            };
            if f.ty.arity == TypeArity::List {
                return Some(here);
            }
            let target = self.schema.models.iter().find(|m| m.name == f.ty.name)?;
            self.relation_list(target, &here, seen)
        });
        seen.remove(&model.name);
        found
    }

    /// Why the answer of `ty` holds a list, if it does.
    pub(super) fn answer_list(&self, ty: &TypeRef, event: bool) -> Option<String> {
        // A `@stream` returns a list, so it is the first case below.
        if !event {
            if ty.arity == TypeArity::List {
                return Some("it returns a list".to_owned());
            }
            if ty.is_page() {
                return Some("it returns a page".to_owned());
            }
        }
        let at = self.struct_list(&ty.name, "", &mut BTreeSet::new())?;
        Some(format!("holds a list at `{at}`"))
    }
}
