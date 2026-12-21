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

/// What the wire shapes say about the answers of one model.
#[derive(Default)]
pub(super) struct ModelAnswers {
    /// `(verb, where)` for each verb whose answer holds a list.
    pub(super) verbs: Vec<(ModelVerb, String)>,
    /// Whether any of its operations had a shape at all.
    pub(super) has_shape: bool,
    /// Why an operation of it has no shape, when one has none (a composite key).
    /// No shape is never silence: the model is asked all the same.
    pub(super) unshaped: Option<String>,
}

/// Where each declaration's answers hold a list, from the shapes.
#[derive(Default)]
pub(super) struct Answers {
    /// By procedure name: where the answer holds a list.
    pub(super) procedures: BTreeMap<String, String>,
    /// By procedure name: why it has no shape (none has today).
    pub(super) unshaped_procedures: BTreeMap<String, String>,
    pub(super) models: BTreeMap<String, ModelAnswers>,
}

pub(super) fn answers(schema: &Schema) -> Answers {
    let shapes: BTreeMap<String, Result<Option<String>, String>> = wire_shapes(schema)
        .into_iter()
        .map(|(key, shape)| (key, shape.map(|s| s.answer_list).map_err(|e| e.to_string())))
        .collect();
    let mut found = Answers::default();
    for op in client_ops(schema) {
        let Some(shape) = shapes.get(&op.key) else {
            continue;
        };
        match op.target {
            OpTarget::Procedure(p) | OpTarget::SubscriptionProcedure(p) => match shape {
                Ok(Some(at)) => {
                    found.procedures.insert(p.name.clone(), at.clone());
                }
                Ok(None) => {}
                Err(why) => {
                    found
                        .unshaped_procedures
                        .insert(p.name.clone(), why.clone());
                }
            },
            OpTarget::Model(m, verb) => {
                let entry = found.models.entry(m.name.clone()).or_default();
                match shape {
                    Ok(list) => {
                        entry.has_shape = true;
                        if let Some(at) = list {
                            entry.verbs.push((verb, at.clone()));
                        }
                    }
                    Err(why) => {
                        entry.unshaped.get_or_insert_with(|| why.clone());
                    }
                }
            }
            _ => {}
        }
    }
    found
}
