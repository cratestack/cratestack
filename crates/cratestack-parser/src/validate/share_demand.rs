//! The packed answer: in a schema that switches packed on
//! (`transport rpc packed`), every operation whose answer holds a list says
//! `@share` or `@no_share` (`@@share` or `@@no_share` on a model), and the
//! check names all that do not in one run. No default, no list of exceptions.
//! Without the switch nothing is demanded.
//!
//! **Where the lists are is the wire shape's to say, and nobody else's.** An
//! operation must answer when the shape this version derives for it holds a list
//! (`WireShape::answer_list`): the answer is a list (also of plain values), or a
//! list of structs or a to-many relation stands anywhere inside it, a `@computed`
//! field's included; a list of plain values inside an answer does not count. A
//! model answers for all its operations at once. `@share` where the shape holds
//! none would have no effect and is refused. The arguments of an operation ask
//! nothing: they come from one person. **No shape is never silence:** an
//! operation that has no shape (a model with a composite key, today the only
//! reason) is asked for an answer all the same, and the message says that it has
//! no packed shape yet and is answered in the other encodings only; where it
//! cannot be told whether its answer holds a list, it is asked. `@no_share` is
//! allowed anywhere.
//!
//! Both answers on one operation are refused with or without the switch.

use cratestack_core::{Attribute, Procedure, Schema};

use crate::diagnostics::{SchemaError, span_error};

mod answers;

use self::answers::{Answers, ModelAnswers, answers, switch_at};

const WHICH: &str = "\n  @share     all rows belong to the caller, and nobody else can choose a value in them\n  @no_share  everything else, and when you are not sure";
const WHICH_MODEL: &str = "\n  @@share     all rows belong to the caller, and nobody else can choose a value in them\n  @@no_share  everything else, and when you are not sure";

fn has(attributes: &[Attribute], raw: &str) -> bool {
    attributes.iter().any(|a| a.raw == raw)
}

fn procedure(
    p: &Procedure,
    event: bool,
    list: Option<&String>,
    unshaped: Option<&String>,
    at: &str,
    errors: &mut Vec<SchemaError>,
) {
    let (share, no_share) = (
        has(&p.attributes, "@share"),
        has(&p.attributes, "@no_share"),
    );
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
    } else if share && list.is_none() && unshaped.is_none() {
        push(format!(
            "{kind} `{}` returns no list, so `@share` has no effect. Remove it.",
            p.name
        ));
    } else if !share
        && !no_share
        && let Some(why) = unshaped
    {
        push(format!(
            "packed is switched on{at}: {kind} `{}` has no packed shape yet ({why}), so it is answered in the other encodings only, and it must say `@share` or `@no_share` all the same.{WHICH}",
            p.name
        ));
    } else if !share
        && !no_share
        && let Some(list) = list
    {
        let ask = "It must say `@share` or `@no_share`.";
        push(if list.is_empty() {
            format!(
                "packed is switched on{at}, so {kind} `{}` must say `@share` or `@no_share`: it returns a list.{WHICH}",
                p.name
            )
        } else {
            let whose = if event {
                "the events of"
            } else {
                "the answer of"
            };
            let verb = if event { "hold" } else { "holds" };
            format!(
                "packed is switched on{at}: {whose} {kind} `{}` {verb} a list at `{list}`. {ask}{WHICH}",
                p.name
            )
        });
    }
}

fn model(
    m: &cratestack_core::Model,
    held: Option<&ModelAnswers>,
    at: &str,
    errors: &mut Vec<SchemaError>,
) {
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
        return;
    }
    let none = ModelAnswers::default();
    let held = held.unwrap_or(&none);
    let verbs = held.verbs.as_slice();
    if let Some(why) = &held.unshaped {
        // No shape is never silence: where it cannot be told whether the answer
        // holds a list, it is asked all the same.
        if !share && !no_share {
            push(format!(
                "packed is switched on{at}: model `{}` has no packed shape yet ({why}), so it is answered in the other encodings only, and it must say `@@share` or `@@no_share` all the same.{WHICH_MODEL}",
                m.name
            ));
        }
    } else if verbs.is_empty() {
        if share && held.has_shape {
            push(format!(
                "model `{}` answers no list, so `@@share` has no effect. Remove it.",
                m.name
            ));
        }
    } else if !share && !no_share {
        let mut ordered = verbs.to_vec();
        ordered.sort();
        let listed: Vec<String> = ordered
            .iter()
            .map(|(verb, path)| match path.as_str() {
                "" => format!("`{}`", verb.as_str()),
                path => format!("`{}` at `{path}`", verb.as_str()),
            })
            .collect();
        push(format!(
            "packed is switched on{at}: model `{}` answers lists ({}). It must say `@@share` or `@@no_share`.{WHICH_MODEL}",
            m.name,
            listed.join("; ")
        ));
    }
}

pub(super) fn validate_share_demand(
    schema: &Schema,
    path: &str,
    source: &str,
    errors: &mut Vec<SchemaError>,
) {
    // Both answers on one operation are an error with or without the switch.
    let packed = schema.packed;
    let held = if packed {
        answers(schema)
    } else {
        Answers::default()
    };
    let at = if packed {
        switch_at(path, source)
    } else {
        String::new()
    };
    for (event, list) in [
        (false, &schema.procedures),
        (true, &schema.subscription_procedures),
    ] {
        for p in list {
            if packed {
                procedure(
                    p,
                    event,
                    held.procedures.get(&p.name),
                    held.unshaped_procedures.get(&p.name),
                    &at,
                    errors,
                );
            } else if has(&p.attributes, "@share") && has(&p.attributes, "@no_share") {
                procedure(p, event, None, None, &at, errors);
            }
        }
    }
    for m in &schema.models {
        if packed {
            model(m, held.models.get(&m.name), &at, errors);
        } else if has(&m.attributes, "@@share") && has(&m.attributes, "@@no_share") {
            model(m, None, &at, errors);
        }
    }
}
