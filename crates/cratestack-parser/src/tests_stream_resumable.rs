#![cfg(test)]
//! `@stream(resumable)` (cratestack#1019): the grammar of the argument and
//! the places it is refused.

use super::parse_schema;

const TYPES: &str = r#"
type TickerArgs {
  symbol String
}

type Tick {
  price Float
}
"#;

fn procedure(attributes: &str) -> String {
    format!("{TYPES}\nprocedure ticks(args: TickerArgs): Tick[]\n{attributes}\n")
}

fn refused(attributes: &str) -> String {
    parse_schema(&procedure(attributes))
        .expect_err("the schema should be refused")
        .to_string()
}

#[test]
fn resumable_parses_and_is_read_by_the_schema_helpers() {
    let schema = parse_schema(&procedure("  @stream(resumable)")).expect("parses");
    let ticks = &schema.procedures[0];
    assert!(ticks.is_stream());
    assert!(ticks.is_resumable_stream());
    assert_eq!(
        cratestack_core::resumable_streams(&schema),
        vec!["POST /$procs/ticks".to_owned()]
    );
}

#[test]
fn resumable_tolerates_inner_spaces() {
    let schema = parse_schema(&procedure("  @stream( resumable )")).expect("parses");
    assert!(schema.procedures[0].is_resumable_stream());
}

#[test]
fn a_bare_stream_is_a_stream_and_not_resumable() {
    let schema = parse_schema(&procedure("  @stream")).expect("parses");
    assert!(schema.procedures[0].is_stream());
    assert!(!schema.procedures[0].is_resumable_stream());
    assert!(cratestack_core::resumable_streams(&schema).is_empty());
}

#[test]
fn an_unknown_argument_is_refused_naming_the_valid_one() {
    let error = refused("  @stream(everything)");
    assert!(error.contains("not a stream option"), "{error}");
    assert!(error.contains("@stream(resumable)"), "{error}");
}

#[test]
fn the_planned_checkpoint_argument_is_refused_until_it_exists() {
    let error = refused("  @stream(checkpoint: 16)");
    assert!(error.contains("not supported yet"), "{error}");
}

#[test]
fn an_empty_argument_list_is_refused() {
    assert!(parse_schema(&procedure("  @stream()")).is_err());
}

#[test]
fn a_repeat_is_refused_whatever_the_spelling() {
    let error = refused("  @stream\n  @stream(resumable)");
    assert!(error.contains("more than one @stream"), "{error}");
}

#[test]
fn resumable_on_a_non_list_procedure_is_refused() {
    let source = format!("{TYPES}\nprocedure ping(args: TickerArgs): Tick\n  @stream(resumable)\n");
    let error = parse_schema(&source).unwrap_err().to_string();
    assert!(error.contains("does not return a list type"), "{error}");
}

#[test]
fn resumable_keeps_the_streams_other_refusals() {
    let error = refused("  @stream(resumable)\n  @isolation(\"serializable\")");
    assert!(error.contains("@isolation and @stream"), "{error}");
}

#[test]
fn a_misspelt_name_is_still_a_different_attribute() {
    let error = refused("  @streams(resumable)");
    assert!(error.contains("@stream"), "{error}");
}

#[test]
fn a_subscription_refuses_resumable_like_it_refuses_a_bare_stream() {
    let source = format!(
        "{TYPES}\nsubscription procedure ticks(args: TickerArgs): Tick\n  @stream(resumable)\n"
    );
    let error = parse_schema(&source).unwrap_err().to_string();
    assert!(error.contains("already a stream"), "{error}");
}
