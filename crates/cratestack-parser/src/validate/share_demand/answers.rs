//! What the wire shapes say about the answers of a schema, and where the switch
//! stands (`super`, the packed answer).

use std::collections::BTreeMap;

use cratestack_core::{ModelVerb, OpTarget, Schema, client_ops, wire_shapes};

use crate::ANONYMOUS_SCHEMA;

/// ` (line 3 of `schema.cstack`)`: where the switch stands, when the source is known.
pub(super) fn switch_at(path: &str, source: &str) -> String {
    let line = source
        .lines()
        .position(|l| {
            let l = l.trim();
            l.starts_with("transport ") && l.split_whitespace().any(|w| w == "packed")
        })
        .map(|index| index + 1);
    match line {
        Some(n) if !path.is_empty() && path != ANONYMOUS_SCHEMA => {
            format!(" (line {n} of `{path}`)")
        }
        Some(n) => format!(" (line {n})"),
        None => String::new(),
    }
}

/// Where each declaration's answers hold a list, from the shapes.
#[derive(Default)]
pub(super) struct Answers {
    /// By procedure name: where the answer holds a list.
    pub(super) procedures: BTreeMap<String, String>,
    /// By model name: `(verb, where)` for each verb that answers a list, and
    /// whether any of its operations had a shape at all.
    pub(super) models: BTreeMap<String, (Vec<(ModelVerb, String)>, bool)>,
}

pub(super) fn answers(schema: &Schema) -> Answers {
    let shapes: BTreeMap<String, Option<String>> = wire_shapes(schema)
        .into_iter()
        .filter_map(|(key, shape)| shape.ok().map(|s| (key, s.answer_list)))
        .collect();
    let mut found = Answers::default();
    for op in client_ops(schema) {
        let Some(list) = shapes.get(&op.key) else {
            continue;
        };
        match op.target {
            OpTarget::Procedure(p) | OpTarget::SubscriptionProcedure(p) => {
                if let Some(at) = list {
                    found.procedures.insert(p.name.clone(), at.clone());
                }
            }
            OpTarget::Model(m, verb) => {
                let entry = found.models.entry(m.name.clone()).or_default();
                entry.1 = true;
                if let Some(at) = list {
                    entry.0.push((verb, at.clone()));
                }
            }
            _ => {}
        }
    }
    found
}
