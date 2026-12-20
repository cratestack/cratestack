//! The packed answer: in a schema that switches packed on
//! (`transport rpc packed`), every operation whose answer holds a list says
//! `@share` or `@no_share` (`@@share` or `@@no_share` on a model), and the
//! check names all that do not in one run. No default, no list of exceptions.
//! Without the switch nothing is demanded.
//!
//! Which answers hold a list: a procedure that returns `T[]` (also of plain
//! values), a `@stream`, a `Page<T>` or `CursorPage<T>`, or any answer with a
//! list of structs inside, at any depth; a subscription only for a list inside
//! one event; a model for its `list`, and for `get` and `subscribe` when a
//! to-many relation can be included (also behind other relations). A list of
//! plain values inside an answer has no bits for equal values and demands
//! nothing. The arguments of an operation demand nothing: they come from one
//! person. Also refused: both answers on one operation, and `@share` where no
//! list stands (it would have no effect). `@no_share` is allowed anywhere.

use std::collections::BTreeSet;

use cratestack_core::{Attribute, Model, ModelVerb, Procedure, Schema};

use crate::diagnostics::{SchemaError, span_error};

mod walk;

use self::walk::Walk;

const WHICH: &str = "\n  @share     all rows belong to the caller, and nobody else can choose a value in them\n  @no_share  everything else, and when you are not sure";
const WHICH_MODEL: &str = "\n  @@share     all rows belong to the caller, and nobody else can choose a value in them\n  @@no_share  everything else, and when you are not sure";

fn has(attributes: &[Attribute], raw: &str) -> bool {
    attributes.iter().any(|a| a.raw == raw)
}

/// The line of the `transport` line that says `packed`, when the source is known.
fn switch_line(source: &str) -> Option<usize> {
    source
        .lines()
        .position(|l| {
            let l = l.trim();
            l.starts_with("transport ") && l.split_whitespace().any(|w| w == "packed")
        })
        .map(|index| index + 1)
}

fn procedure(
    walk: &Walk<'_>,
    p: &Procedure,
    event: bool,
    line: &str,
    errors: &mut Vec<SchemaError>,
) {
    let (share, no_share) = (
        has(&p.attributes, "@share"),
        has(&p.attributes, "@no_share"),
    );
    let answer = walk.answer_list(&p.return_type, event);
    let kind = if event {
        "subscription procedure"
    } else {
        "procedure"
    };
    let mut push = |message: String| errors.push(span_error(message, p.name_span));
    if share && no_share {
        push(format!(
            "{kind} `{}` says both `@share` and `@no_share`. Keep one.",
            p.name
        ));
    } else if share && answer.is_none() {
        push(format!(
            "{kind} `{}` returns no list, so `@share` has no effect. Remove it.",
            p.name
        ));
    } else if !share
        && !no_share
        && let Some(why) = answer
    {
        let message = if why.starts_with("holds") {
            let whose = if event {
                "the events of"
            } else {
                "the answer of"
            };
            format!(
                "packed is switched on{line}: {whose} {kind} `{}` {why}. It must say `@share` or `@no_share`.{WHICH}",
                p.name
            )
        } else {
            format!(
                "packed is switched on{line}, so `{}` must say `@share` or `@no_share`: {why}.{WHICH}",
                p.name
            )
        };
        push(message);
    }
}

fn model(walk: &Walk<'_>, m: &Model, line: &str, errors: &mut Vec<SchemaError>) {
    let verbs = cratestack_core::model_verbs(m);
    let relation = walk.relation_list(m, "", &mut BTreeSet::new());
    let mut where_ = Vec::new();
    if verbs.contains(&ModelVerb::List) {
        where_.push("`list`".to_owned());
    }
    if let Some(path) = &relation {
        for verb in [ModelVerb::Get, ModelVerb::Subscribe] {
            if verbs.contains(&verb) {
                where_.push(format!("`{}` at `{path}`", verb.as_str()));
            }
        }
    }
    let (share, no_share) = (
        has(&m.attributes, "@@share"),
        has(&m.attributes, "@@no_share"),
    );
    let mut push = |message: String| errors.push(span_error(message, m.name_span));
    if share && no_share {
        push(format!(
            "model `{}` says both `@@share` and `@@no_share`. Keep one.",
            m.name
        ));
    } else if share && where_.is_empty() {
        push(format!(
            "model `{}` answers no list, so `@@share` has no effect. Remove it.",
            m.name
        ));
    } else if !share && !no_share && !where_.is_empty() {
        push(format!(
            "packed is switched on{line}: model `{}` answers lists ({}). It must say `@@share` or `@@no_share`.{WHICH_MODEL}",
            m.name,
            where_.join("; ")
        ));
    }
}

pub(super) fn validate_share_demand(schema: &Schema, source: &str, errors: &mut Vec<SchemaError>) {
    if !schema.packed {
        return;
    }
    let line = switch_line(source)
        .map(|n| format!(" (line {n})"))
        .unwrap_or_default();
    let walk = Walk { schema };
    for p in &schema.procedures {
        procedure(&walk, p, false, &line, errors);
    }
    for p in &schema.subscription_procedures {
        procedure(&walk, p, true, &line, errors);
    }
    for m in &schema.models {
        model(&walk, m, &line, errors);
    }
}
