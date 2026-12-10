//! The policy-literal half of `cratestack check`.
//!
//! The macros refuse a policy string literal holding `&&`, `||`, `==`, `!=`,
//! a parenthesis, a backslash or a quote of the other kind, and a literal that
//! is never closed (cratestack#1392). The parser cannot say so itself:
//! `cratestack-parser` is L0 and the policy reader is `cratestack-policy`, L1
//! (docs/adr/layers.toml). So `check` reads every `@@allow`/`@@deny` and
//! `@allow`/`@deny` with the macros' own reader, [`parse_policy_ast`], and
//! reports its message unchanged.

use cratestack_core::Attribute;
use cratestack_parser::{LoadedSchema, SchemaError};
use cratestack_policy::{model_rule_expression, parse_policy_ast, procedure_rule_expression};

/// Every action a model rule may name; a rule on any of them is generated.
const MODEL_ACTIONS: &[&str] = &[
    "all", "read", "list", "detail", "create", "update", "delete",
];

/// The first policy expression of `loaded` the macros would refuse, as an
/// error at its attribute. Spelling is the parser's concern and has passed.
pub(super) fn refused_policy_expression(loaded: &LoadedSchema) -> Result<(), SchemaError> {
    let schema = &loaded.schema;
    let model_like = schema
        .models
        .iter()
        .map(|model| &model.attributes)
        .chain(schema.views.iter().map(|view| &view.attributes));
    for attributes in model_like {
        for attribute in attributes {
            let expressions = ["@@allow", "@@deny"].into_iter().filter_map(|directive| {
                model_rule_expression(&attribute.raw, directive, MODEL_ACTIONS)
            });
            check(loaded, attribute, expressions)?;
        }
    }
    let procedure_like = schema
        .procedures
        .iter()
        .chain(&schema.subscription_procedures)
        .map(|procedure| &procedure.attributes)
        .chain(schema.queries.iter().map(|query| &query.attributes));
    for attributes in procedure_like {
        for attribute in attributes {
            let expressions = ["@allow", "@deny"]
                .into_iter()
                .filter_map(|directive| procedure_rule_expression(&attribute.raw, directive));
            check(loaded, attribute, expressions)?;
        }
    }
    Ok(())
}

fn check<'a>(
    loaded: &LoadedSchema,
    attribute: &Attribute,
    expressions: impl Iterator<Item = Result<&'a str, String>>,
) -> Result<(), SchemaError> {
    for expression in expressions.flatten() {
        parse_policy_ast(expression)
            .map_err(|message| loaded.error_at(message, &attribute.span))?;
    }
    Ok(())
}
